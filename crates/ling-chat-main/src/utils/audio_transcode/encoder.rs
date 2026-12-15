//! PCM → Ogg Opus。全模块唯一使用 `opus_pure` 编码 API 的文件，换编码器只替换这里。

use anyhow::{Result, anyhow};
use opus_pure::{
    Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead, OpusTags, RateControl,
    Signal,
};

use super::TARGET_BITRATE;
use super::TARGET_RATE;
use super::pcm::MonoPcm;

/// 语音编码固定 20 ms 帧（48 kHz 下 960 采样）。
const FRAME: usize = 960;

/// 单声道 48 kHz PCM → 完整 Ogg Opus 容器字节。
///
/// 按 RFC 7845 做无间隙收尾：补 `pre_skip` 样点的静音把编码器延迟内的尾巴推出来，
/// 再用最后一包的 duration 声明音频真正的结束位置。两步都交给 `OpusHead::for_encoder`
/// 与 `write_packet_with_duration`，播放端不会开头缺音、也不会结尾被截。
pub fn encode_opus(pcm: MonoPcm) -> Result<Vec<u8>> {
    if pcm.rate != TARGET_RATE {
        return Err(anyhow!("编码前必须先重采样到 {TARGET_RATE} Hz"));
    }
    let total = pcm.samples.len();
    if total == 0 {
        return Err(anyhow!("没有可编码的采样"));
    }

    let mut encoder = OpusEncoder::new(TARGET_RATE as i32, 1, Application::Voip)
        .map_err(|e| anyhow!("创建 Opus 编码器失败: {e}"))?;
    encoder.bitrate_bps = TARGET_BITRATE as i32;
    encoder.rate_control = RateControl::Vbr;
    encoder.signal_type = Some(Signal::Voice);

    // pre-skip 取自编码器真实延迟，而非固定的 312。
    let head = OpusHead::for_encoder(&encoder, TARGET_RATE);
    let mut tags = OpusTags::new();
    tags.vendor = concat!("LingChat ", env!("CARGO_PKG_VERSION")).to_string();

    let lookahead = head.pre_skip as usize;
    let frames = total.saturating_add(lookahead).div_ceil(FRAME);
    let final_granule = u64::from(head.pre_skip) + total as u64;

    let mut writer = OggOpusWriter::with_tags(Vec::new(), head, tags)
        .map_err(|e| anyhow!("创建 Ogg 写入器失败: {e}"))?;

    let mut packet = vec![0u8; MAX_PACKET_BYTES];
    let mut block = vec![0.0f32; FRAME];

    for i in 0..frames {
        // 越过输入末尾的部分保持静音，正是用来冲出编码器延迟的补白。
        let start = i * FRAME;
        if start < total {
            let end = start.saturating_add(FRAME).min(total);
            let len = end - start;
            block[..len].copy_from_slice(&pcm.samples[start..end]);
            block[len..].fill(0.0);
        } else {
            // 尾部余数加 pre-skip 超过一帧时，最后一帧整体落在输入之外，整帧静音冲出延迟。
            block.fill(0.0);
        }

        let n = encoder
            .encode(&block, FRAME, &mut packet)
            .map_err(|e| anyhow!("Opus 编码失败: {e}"))?;
        if i + 1 == frames {
            let duration = final_granule.saturating_sub(writer.granule() as u64);
            let duration = duration.clamp(1, FRAME as u64) as u32;
            writer
                .write_packet_with_duration(&packet[..n], duration)
                .map_err(|e| anyhow!("写 Opus 包失败: {e}"))?;
        } else {
            writer
                .write_packet(&packet[..n])
                .map_err(|e| anyhow!("写 Opus 包失败: {e}"))?;
        }
    }

    writer.finish().map_err(|e| anyhow!("结束 Ogg 流失败: {e}"))
}
