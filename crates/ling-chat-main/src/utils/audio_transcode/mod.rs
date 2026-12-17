//! 语音存储转码：把各 TTS 后端产出的 PCM 音频统一压成 Ogg Opus。
//!
//! 目标是省磁盘与省 IPC 流量：单句 3 秒的 44.1 kHz 单声道 WAV 约 265 KB，
//! 转成 32 kbps Opus 后约 12 KB。转码失败时调用方回退写原始字节，
//! 保证「出声」永远优先于「格式正确」。
//!
//! 编码参数固定：48 kHz、单声道、无约束 VBR、32 kbps、Voip（语音优化）。
//!
//! 对外入口：
//! - [`is_opus`]：按魔数判断字节是否已是 Ogg Opus。
//! - [`to_opus`]：WAV（8/16/24-bit PCM 或 IEEE float）→ Ogg Opus 字节。
//! - [`opus_to_wav16k`]：Ogg Opus → 16 kHz 单声道 16-bit WAV，投屏设备出口用。
//! - [`build_wav`]：PCM16 → WAV 容器。
//!
//! `encoder.rs` / `decoder.rs` 是 `opus_pure` 的唯一使用点，换编码器只需替换这两个文件。

use anyhow::Result;

mod decoder;
mod encoder;
mod pcm;
mod resample;

pub use decoder::opus_to_wav16k;
pub use pcm::build_wav;

/// Opus 只接受 8/12/16/24/48 kHz；语音取 48 kHz 以保留齿音与气息。
pub const TARGET_RATE: u32 = 48_000;
/// VBR 目标码率。单声道人声在 24–32 kbps 已接近透明。
pub const TARGET_BITRATE: u32 = 32_000;
/// 20 ms @ 48 kHz，语音合成的最优帧长。
pub const FRAME_SAMPLES: usize = 960;

/// 落盘使用的扩展名。
pub const OPUS_EXTENSION: &str = "opus";

/// 按文件头判断是否已是 Ogg Opus：`OggS` 页头 + 首包以 `OpusHead` 开头。
///
/// 页头 27 字节：magic(4) version(1) flags(1) granule(8) serial(4) sequence(4)
/// crc(4) 段数(1)，其后是各段的 lacing 值，再往后才是包体。
pub fn is_opus(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"OggS") || bytes.len() < 28 {
        return false;
    }
    // 首包必须从这一页开始（flags 的 continued 位为 0）。
    if bytes[5] & 0x01 != 0 {
        return false;
    }
    let packet_start = 27 + bytes[26] as usize;
    bytes.len() >= packet_start + 8 && bytes[packet_start..packet_start + 8] == *b"OpusHead"
}

/// WAV（8/16/24/32-bit PCM 或 IEEE float，单声道或立体声）→ Ogg Opus 字节。
///
/// CPU 密集，调用方负责放到阻塞任务里。不受支持的输入返回 Err，由调用方回退写原始字节。
pub fn to_opus(bytes: &[u8]) -> Result<Vec<u8>> {
    let mono = pcm::read_pcm_mono(bytes)?;
    let samples = resample::resample_mono(&mono.samples, mono.rate, TARGET_RATE);
    encoder::encode_opus(pcm::MonoPcm {
        samples,
        rate: TARGET_RATE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use hound::{SampleFormat, WavSpec, WavWriter};

    /// hound 的 writer 消费自身后取不回底层 sink，测试用共享缓冲把字节捞回来。
    #[derive(Clone, Default)]
    struct SharedBuf(std::rc::Rc<std::cell::RefCell<std::io::Cursor<Vec<u8>>>>);

    impl std::io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            std::io::Write::write(&mut *self.0.borrow_mut(), buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            std::io::Write::flush(&mut *self.0.borrow_mut())
        }
    }

    impl std::io::Seek for SharedBuf {
        fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
            std::io::Seek::seek(&mut *self.0.borrow_mut(), pos)
        }
    }

    fn take_buf(buf: &SharedBuf) -> Vec<u8> {
        buf.0.borrow().get_ref().clone()
    }

    /// 用 hound 写一份单声道正弦 WAV 字节，覆盖 8/16/24-bit PCM 与 IEEE float。
    fn sine_wav(rate: u32, secs: f32, freq: f32, bits: u16) -> Vec<u8> {
        let n = (rate as f32 * secs) as usize;
        let wave =
            |i: usize| f32::sin(2.0 * std::f32::consts::PI * freq * (i as f32 / rate as f32));
        let buf = SharedBuf::default();
        let mut w = WavWriter::new(
            buf.clone(),
            WavSpec {
                channels: 1,
                sample_rate: rate,
                bits_per_sample: bits,
                sample_format: if bits == 32 {
                    SampleFormat::Float
                } else {
                    SampleFormat::Int
                },
            },
        )
        .unwrap();
        for i in 0..n {
            match bits {
                8 => w.write_sample((wave(i) * 100.0) as i32).unwrap(),
                16 => w.write_sample((wave(i) * 12_000.0) as i16).unwrap(),
                24 => w.write_sample((wave(i) * 2_000_000.0) as i32).unwrap(),
                _ => w.write_sample(wave(i) * 0.5).unwrap(),
            }
        }
        w.finalize().unwrap();
        take_buf(&buf)
    }

    /// 把单声道 WAV 的采样复制成两声道交错，用于验证混音。
    fn to_stereo(mono: &[u8]) -> Vec<u8> {
        let mut reader = hound::WavReader::new(std::io::Cursor::new(mono.to_vec())).unwrap();
        let rate = reader.spec().sample_rate;
        let samples: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        let buf = SharedBuf::default();
        let mut writer = WavWriter::new(
            buf.clone(),
            WavSpec {
                channels: 2,
                sample_rate: rate,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            },
        )
        .unwrap();
        for &s in &samples {
            writer.write_sample(s).unwrap();
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();
        take_buf(&buf)
    }

    fn decoded_wav16k(bytes: &[u8]) -> Vec<i16> {
        let mut r = hound::WavReader::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
        assert_eq!(r.spec().sample_rate, 16_000);
        assert_eq!(r.spec().channels, 1);
        r.samples::<i16>().map(|s| s.unwrap()).collect()
    }

    fn rms(samples: &[i16]) -> f64 {
        (samples
            .iter()
            .map(|&s| (s as f64) * (s as f64))
            .sum::<f64>()
            / samples.len() as f64)
            .sqrt()
    }

    fn roundtrip(wav: &[u8], expect_secs: f32) {
        let opus = to_opus(wav).expect("转码应成功");
        assert!(is_opus(&opus), "产物应为 Ogg Opus");
        let back = opus_to_wav16k(&opus).expect("应能解回 WAV");
        let samples = decoded_wav16k(&back);
        let secs = samples.len() as f32 / 16_000.0;
        assert!(
            (secs - expect_secs).abs() <= 0.02,
            "时长误差过大: {secs} vs {expect_secs}"
        );
        assert!(rms(&samples) > 100.0, "解码结果不应是静音");
    }

    #[test]
    fn roundtrip_at_each_sample_rate() {
        for (rate, secs) in [
            (44_100u32, 1.0),
            (22_050, 1.0),
            (48_000, 1.0),
            (24_000, 0.5),
        ] {
            roundtrip(&sine_wav(rate, secs, 440.0, 16), secs);
        }
    }

    #[test]
    fn roundtrip_at_each_bit_depth() {
        for bits in [8u16, 16, 24] {
            roundtrip(&sine_wav(44_100, 0.8, 440.0, bits), 0.8);
        }
        roundtrip(&sine_wav(44_100, 0.8, 440.0, 32), 0.8);
    }

    #[test]
    fn short_clip_survives_pre_skip_and_end_trim() {
        roundtrip(&sine_wav(44_100, 0.08, 440.0, 16), 0.08);
    }

    #[test]
    fn tail_remainder_past_frame_boundary_encodes() {
        // 0.035 s @ 48 kHz = 1680 采样 = 1 帧 + 720 余数；余数加 pre-skip(312)
        // 超过一帧，最后一帧从输入末尾之后开始，必须整帧补静音而不是越界切片。
        roundtrip(&sine_wav(48_000, 0.035, 440.0, 16), 0.035);
    }

    #[test]
    fn stereo_downmixes_to_mono() {
        roundtrip(&to_stereo(&sine_wav(44_100, 0.6, 440.0, 16)), 0.6);
    }

    #[test]
    fn invalid_input_returns_err_without_panic() {
        assert!(to_opus(&[]).is_err());
        assert!(to_opus(b"not audio at all").is_err());
        assert!(to_opus(&sine_wav(44_100, 1.0, 440.0, 16)[..60]).is_err());
        assert!(opus_to_wav16k(b"OggSgarbage").is_err());
    }

    #[test]
    fn compressed_size_matches_target_bitrate() {
        let wav = sine_wav(44_100, 3.0, 440.0, 16);
        let opus = to_opus(&wav).unwrap();
        assert!(wav.len() > 260_000, "3 秒 44.1k WAV 应约 265 KB");
        assert!(opus.len() <= 20_000, "Opus 产物过大: {} bytes", opus.len());
    }

    #[test]
    fn opus_magic_is_recognized() {
        let opus = to_opus(&sine_wav(44_100, 0.5, 440.0, 16)).unwrap();
        assert!(is_opus(&opus));
        assert!(!is_opus(&sine_wav(44_100, 0.5, 440.0, 16)));
    }
}
