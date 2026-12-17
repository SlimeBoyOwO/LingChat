//! 抗混叠低通 + 线性插值重采样。
//!
//! TTS 后端常见输出是 22.05 / 24 / 44.1 kHz，Opus 只接受 8/12/16/24/48 kHz，
//! 所以落盘前必须换算到 48 kHz。44.1 → 48 虽是升采样，但源镜像落在 22.05–24 kHz
//! 会折进目标带内，因此先做低通再插值。
//!
//! 语音在 32 kbps Opus 下带宽本就切到约 12 kHz，4 阶 Butterworth + 线性插值足够，
//! 不值得为此引入滤波器库。

/// 4 阶 Butterworth 拆成两个 biquad，阻尼系数取自 s 平面极点（Q = 1/0.7654、1/1.8478）。
const Q_STAGE_ONE: f32 = 1.0 / 0.765_4;
const Q_STAGE_TWO: f32 = 1.0 / 1.847_8;

/// 截止频率相对 Nyquist 的余量，避免过渡带恰好压在折返点上。
const CUTOFF_HEADROOM: f32 = 0.85;

/// 把单声道 PCM 重采样到 `target_rate`。已是目标采样率时原样返回。
pub fn resample_mono(samples: &[f32], rate: u32, target_rate: u32) -> Vec<f32> {
    if samples.is_empty() || rate == 0 || rate == target_rate {
        return samples.to_vec();
    }

    let nyquist_target = target_rate as f32 / 2.0;
    let cutoff = (rate as f32 / 2.0).min(nyquist_target) * CUTOFF_HEADROOM;
    let filtered = butterworth_lowpass_4(samples, rate as f32, cutoff);

    let ratio = rate as f64 / target_rate as f64;
    let out_frames = (((samples.len() as u64 * target_rate as u64 + rate as u64 / 2) / rate as u64)
        .max(1)) as usize;
    let mut out = Vec::with_capacity(out_frames);
    for i in 0..out_frames {
        let src = i as f64 * ratio;
        let idx = src.floor() as usize;
        let frac = (src - idx as f64) as f32;
        let a = filtered.get(idx).copied().unwrap_or(0.0);
        let b = filtered.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// 两个双二阶节级联的 4 阶 Butterworth 低通（RBJ  cookbook 系数，Direct Form I）。
fn butterworth_lowpass_4(samples: &[f32], rate: f32, cutoff: f32) -> Vec<f32> {
    if cutoff <= 0.0 || cutoff >= rate / 2.0 {
        return samples.to_vec();
    }
    let mut buf = samples.to_vec();
    apply_biquad_lowpass(&mut buf, rate, cutoff, Q_STAGE_ONE);
    apply_biquad_lowpass(&mut buf, rate, cutoff, Q_STAGE_TWO);
    buf
}

fn apply_biquad_lowpass(buf: &mut [f32], rate: f32, cutoff: f32, q: f32) {
    let w0 = 2.0 * std::f32::consts::PI * cutoff / rate;
    let (sin_w0, cos_w0) = (w0.sin(), w0.cos());
    let alpha = sin_w0 / (2.0 * q);

    let a0 = 1.0 + alpha;
    let b0 = (1.0 - cos_w0) / 2.0 / a0;
    let b1 = (1.0 - cos_w0) / a0;
    let b2 = b0;
    let a1 = -2.0 * cos_w0 / a0;
    let a2 = (1.0 - alpha) / a0;

    let mut x1 = 0.0f32;
    let mut x2 = 0.0f32;
    let mut y1 = 0.0f32;
    let mut y2 = 0.0f32;
    for v in buf.iter_mut() {
        let x0 = *v;
        let y = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y;
        *v = y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_is_passthrough() {
        let samples = vec![0.1f32, 0.2, 0.3];
        assert_eq!(resample_mono(&samples, 48_000, 48_000), samples);
    }

    #[test]
    fn upsamples_to_expected_length() {
        let samples = vec![0.0f32; 441];
        let out = resample_mono(&samples, 22_050, 48_000);
        assert!(
            (out.len() as i64 - 960).abs() <= 1,
            "实际长度 {}",
            out.len()
        );
    }

    #[test]
    fn attenuates_image_above_nyquist() {
        // 11 kHz 单音 @ 22.05 kHz：低通后幅度应明显下降（截止 9.37 kHz）。
        let rate = 22_050.0f32;
        let n = 2205;
        let samples: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * 11_000.0 * i as f32 / rate).sin())
            .collect();
        let filtered = butterworth_lowpass_4(&samples, rate, rate / 2.0 * 0.85);
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        let tail = &filtered[n / 2..];
        assert!(rms(tail) < rms(&samples[n / 2..]) * 0.5, "高频未被抑制");
    }
}
