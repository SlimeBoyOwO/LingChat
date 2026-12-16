//! Ogg Opus → 16 kHz 单声道 PCM16 WAV。全模块唯一使用 `opus_pure` 解码 API 的文件。
//!
//! 投屏设备端播放器只吃 PCM，落盘统一转 Opus 后，投屏的 `/voice/{file}` 出口
//! 靠这里把 Opus 解回 WAV。解码器内置重采样，直接请求 16 kHz 输出。

use std::io::Cursor;

use anyhow::{Result, anyhow};
use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};

use super::pcm::build_wav;

/// 投屏出口的采样率：与历史 WAV 归一化保持一致，设备端无需改动。
const DEVICE_RATE: i32 = 16_000;

/// Ogg Opus 字节 → 16 kHz 单声道 16-bit WAV。非 Ogg Opus 或解码失败时返回 Err。
pub fn opus_to_wav16k(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut reader =
        OggOpusReader::new(Cursor::new(bytes)).map_err(|e| anyhow!("Ogg Opus 解析失败: {e}"))?;
    let head = reader.head().clone();
    let channels = head.channel_count as usize;
    let mut decoder = head
        .decoder(DEVICE_RATE)
        .map_err(|e| anyhow!("创建 Opus 解码器失败: {e}"))?;
    // pre_skip（头部延迟）与末页 end-trim 都要去掉，否则开头缺音、结尾多出一帧静音。
    let mut trim = Trim::new(&head, DEVICE_RATE, channels)
        .map_err(|e| anyhow!("初始化 Opus 裁剪失败: {e}"))?;

    let mut block = vec![0.0f32; MAX_PACKET_SAMPLES * channels];
    let mut pcm: Vec<i16> = Vec::new();

    for packet in reader.packets() {
        let packet = packet.map_err(|e| anyhow!("读取 Opus 包失败: {e}"))?;
        let n = decoder
            .decode(&packet.data, MAX_PACKET_SAMPLES, &mut block)
            .map_err(|e| anyhow!("Opus 解码失败: {e}"))?;
        for &s in trim.keep(&packet, &block[..n * channels]) {
            pcm.push((s.clamp(-1.0, 1.0) * 32_767.0).round() as i16);
        }
    }

    if pcm.is_empty() {
        return Err(anyhow!("Opus 流没有可播放的采样"));
    }
    Ok(build_wav(&pcm, DEVICE_RATE as u32))
}
