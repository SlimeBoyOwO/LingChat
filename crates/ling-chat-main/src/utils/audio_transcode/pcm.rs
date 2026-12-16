//! WAV → 单声道 f32 PCM 解码，以及 PCM16 → WAV 容器封装。
//!
//! 输入覆盖 TTS 后端可能给出的常见形式：8/16/24/32-bit 整数 PCM 与 IEEE float，
//! 单声道或立体声（立体声按声道平均混音）。

use std::io::Cursor;

use anyhow::{Result, anyhow};
use hound::SampleFormat;

/// 解码后的单声道 PCM，采样取值范围 [-1, 1]。
pub struct MonoPcm {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// 读 WAV 字节并混成单声道 f32 PCM。非 WAV、无采样数据或声道 / 采样率非法时返回 Err。
pub fn read_pcm_mono(bytes: &[u8]) -> Result<MonoPcm> {
    let mut reader =
        hound::WavReader::new(Cursor::new(bytes)).map_err(|e| anyhow!("WAV 解析失败: {e}"))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err(anyhow!("WAV 声道数或采样率非法: {spec:?}"));
    }

    let frames = reader.duration() as usize;
    if frames == 0 {
        return Err(anyhow!("WAV 没有采样数据"));
    }

    let channels = spec.channels as usize;
    let samples = match spec.sample_format {
        SampleFormat::Float => mix_float(&mut reader, frames, channels)?,
        // 整数 PCM 满量程为 2^(bits-1)；8-bit 无符号格式由 hound 转成有符号。
        SampleFormat::Int => mix_int(&mut reader, frames, channels, spec.bits_per_sample)?,
    };

    Ok(MonoPcm {
        samples,
        rate: spec.sample_rate,
    })
}

fn mix_float(
    reader: &mut hound::WavReader<Cursor<&[u8]>>,
    frames: usize,
    channels: usize,
) -> Result<Vec<f32>> {
    let mut iter = reader.samples::<f32>();
    let mut mono = vec![0.0f32; frames];
    for v in mono.iter_mut() {
        let mut sum = 0.0f32;
        for _ in 0..channels {
            sum += take(&mut iter)?;
        }
        *v = sum / channels as f32;
    }
    Ok(mono)
}

fn mix_int(
    reader: &mut hound::WavReader<Cursor<&[u8]>>,
    frames: usize,
    channels: usize,
    bits: u16,
) -> Result<Vec<f32>> {
    let scale = 1.0f32 / (1i64 << (bits - 1)) as f32;
    let mut iter = reader.samples::<i32>();
    let mut mono = vec![0.0f32; frames];
    for v in mono.iter_mut() {
        let mut sum = 0.0f32;
        for _ in 0..channels {
            sum += take(&mut iter)? as f32;
        }
        *v = (sum / channels as f32) * scale;
    }
    Ok(mono)
}

fn take<S>(iter: &mut impl Iterator<Item = hound::Result<S>>) -> Result<S> {
    iter.next()
        .ok_or_else(|| anyhow!("WAV 采样数与头部不符"))?
        .map_err(|e| anyhow!("读取采样失败: {e}"))
}

/// 把单声道 PCM16 包成 16-bit PCM WAV。
///
/// 直接拼 canonical 44 字节头：hound 的 writer 消费自身后取不回底层 sink，
/// 而这里只需要一份内存字节，手写更短。
pub fn build_wav(pcm: &[i16], rate: u32) -> Vec<u8> {
    let data_len = pcm.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt 体长度
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // 单声道
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // 字节率
    out.extend_from_slice(&2u16.to_le_bytes()); // 块对齐
    out.extend_from_slice(&16u16.to_le_bytes()); // 位深
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for &s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}
