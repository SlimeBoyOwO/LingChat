//! 图像处理通用工具：原生识图 / 旁白转述 / 文件分析共享的解码、缩放、JPEG 编码。
//!
//! 集中内联图片的端点硬限制（见 [`MAX_INLINE_IMAGE_BYTES`] / [`MAX_INLINE_IMAGE_EDGE`]）
//! 判断与兜底压缩，避免多处各写一套 clamp 逻辑导致阈值漂移。

use std::borrow::Cow;

use anyhow::{Result, anyhow};
use image::{DynamicImage, GenericImageView as _, ImageBuffer, ImageReader, Rgb};

/// 内联图片的端点硬限制（DeepSeek 等 OpenAI 兼容视觉端点）：
/// 单张内联图片解码后 ≤ 32 MiB、单边最长 8192 像素，超出会被服务端直接拒绝。
/// 原生识图当轮最多携带一张图，单边取 8192（单请求 ≥15 张时才降为 4096，不适用）。
pub const MAX_INLINE_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_INLINE_IMAGE_EDGE: u32 = 8192;

/// 解码前的防御性上限：拦截病态超大图，避免 `image` 解码时内存爆炸。
const DECODE_GUARD_EDGE: u32 = 16_384;

/// 仅读图片头获取宽高，不解码像素。
pub fn probe_dimensions(image_bytes: &[u8]) -> Result<(u32, u32)> {
    ImageReader::new(std::io::Cursor::new(image_bytes))
        .with_guessed_format()
        .map_err(|e| anyhow!("识别图片格式失败: {e}"))?
        .into_dimensions()
        .map_err(|e| anyhow!("读取图片尺寸失败: {e}"))
}

/// 解码图片（应用防御性尺寸上限）。
fn decode_guarded(image_bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(std::io::Cursor::new(image_bytes))
        .with_guessed_format()
        .map_err(|e| anyhow!("识别图片格式失败: {e}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(DECODE_GUARD_EDGE);
    limits.max_image_height = Some(DECODE_GUARD_EDGE);
    reader.limits(limits);
    reader.decode().map_err(|e| anyhow!("解码图片失败: {e}"))
}

/// 把 RGBA 压到白底返回 RGB（JPEG 无透明通道，避免半透明图转 JPEG 出黑底/花边）。
pub fn flatten_on_white(image: &DynamicImage) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    let rgba = image.to_rgba8();
    ImageBuffer::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let alpha = u16::from(a);
        // 线性加权：alpha=255 → 原色，alpha=0 → 白
        let blend =
            |c: u8| -> u8 { (((u16::from(c) * alpha) + (255 * (255 - alpha))) / 255) as u8 };
        Rgb([blend(r), blend(g), blend(b)])
    })
}

/// 一段图片字节 → 等比缩放到 `target_edge`（单边上限）以内并转 JPEG，透明通道压白。
pub fn recompress_jpeg(image_bytes: &[u8], target_edge: u32, jpeg_quality: u8) -> Result<Vec<u8>> {
    encode_jpeg_scaled(decode_guarded(image_bytes)?, target_edge, jpeg_quality)
}

/// 已经解码好的图 → 等比缩放到 `target_edge`（单边上限）以内并转 JPEG，透明通道压白。
/// 只缩不放：比上限小的图原样编码。
pub fn encode_jpeg_scaled(
    img: DynamicImage,
    target_edge: u32,
    jpeg_quality: u8,
) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let target_edge = target_edge.max(1);
    let resized = if w.max(h) > target_edge {
        img.resize(
            target_edge,
            target_edge,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let rgb = flatten_on_white(&resized);
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, jpeg_quality)
        .encode_image(&DynamicImage::ImageRgb8(rgb))
        .map_err(|e| anyhow!("JPEG 编码失败: {e}"))?;
    Ok(out.into_inner())
}

/// 是否超出内联端点硬限制（字节 或 单边像素）。探测尺寸失败时按「未超限」处理，
/// 交给请求端自行判定，避免在此因解析失败阻断正常图片。
pub fn is_over_inline_limits(image_bytes: &[u8]) -> bool {
    if image_bytes.len() > MAX_INLINE_IMAGE_BYTES {
        return true;
    }
    probe_dimensions(image_bytes)
        .map(|(w, h)| w.max(h) > MAX_INLINE_IMAGE_EDGE)
        .unwrap_or(false)
}

/// VLM 内联请求前的统一钳制：未超限原样返回（保留 `mime`）；超限则缩放重编码为 JPEG。
/// 返回 `(bytes, mime)`，未改动时借用原字节避免拷贝。
/// `auto_compress` 为全局开关（对应 `llm.auto_compress_image`）：关闭时跳过整个检查，
/// 原样返回、由调用方按原始字节发送（超限可能被服务端拒绝）。
pub fn clamp_to_inline_limits<'a>(
    image_bytes: &'a [u8],
    mime: &'a str,
    auto_compress: bool,
) -> Result<(Cow<'a, [u8]>, Cow<'a, str>)> {
    if !auto_compress || !is_over_inline_limits(image_bytes) {
        return Ok((Cow::Borrowed(image_bytes), Cow::Borrowed(mime)));
    }
    // 字节超限（如高清大图）时目标边长更保守（4096），确保重编码后必然落回 32 MiB 内；
    // 仅单边超限时按端点上限缩放即可。
    let target_edge = if image_bytes.len() > MAX_INLINE_IMAGE_BYTES {
        4096
    } else {
        MAX_INLINE_IMAGE_EDGE
    };
    let bytes = recompress_jpeg(image_bytes, target_edge, 85)?;
    tracing::info!(
        "[Image] 内联图片超出端点限制（{} 字节），已重编码为 JPEG {} 字节。",
        image_bytes.len(),
        bytes.len()
    );
    Ok((Cow::Owned(bytes), Cow::Borrowed("image/jpeg")))
}

/// 从字节头部推断图片 MIME，供 data URL 使用（猜不出按 png 兜底）。
pub fn sniff_image_mime(image_bytes: &[u8]) -> &'static str {
    match image::guess_format(image_bytes) {
        Ok(image::ImageFormat::Jpeg) => "image/jpeg",
        Ok(image::ImageFormat::WebP) => "image/webp",
        Ok(image::ImageFormat::Gif) => "image/gif",
        _ => "image/png",
    }
}

/// 原生识图发送给对话模型的图片处理参数。
/// 默认不压缩、原图直发；`enabled` 为 true 时才做缩放 + JPEG 压缩。
#[derive(Clone, Copy, Debug)]
pub struct NativeImageCompress {
    /// 是否开启压缩。false = 原图直发（保留原始格式与分辨率）。
    pub enabled: bool,
    /// 压缩时图片最大边长（像素），超宽图等比缩放。
    pub max_edge: u32,
    /// 压缩时 JPEG 编码质量（0-100）。
    pub jpeg_quality: u8,
}

impl Default for NativeImageCompress {
    fn default() -> Self {
        Self {
            enabled: false,
            max_edge: 2048,
            jpeg_quality: 85,
        }
    }
}

/// 把任意图片字节转换为适合原生多模态识图的 `data:image/...;base64,...` data URL。
///
/// - 无法识别格式 / 尺寸非法返回 `None`（调用方自然回退到旁白转述）。
/// - `compress.enabled == false` 时原图直发：不解码重编码，仅识别格式并按原始字节
///   编码 base64。但图片超出端点硬限制且 `auto_compress` 开启时，仍强制压缩，避免
///   整条请求被服务端拒绝。`auto_compress`（全局开关 `llm.auto_compress_image`）关闭时
///   跳过该超限检查，超限图片按原样直发。
/// - `compress.enabled == true` 时统一转 JPEG、等比缩放到 `max_edge`（钳制到端点上限）、
///   透明通道压白底：既减小 base64 体积，也规避 WebP/PNG 在部分 OpenAI 兼容端点的兼容问题。
/// - 仅用于当轮请求，不写入长期记忆（配合 `GeneratorDeps::transient_image`）。
pub fn image_bytes_to_native_data_url(
    image_bytes: &[u8],
    compress: NativeImageCompress,
    auto_compress: bool,
) -> Option<String> {
    // 一次头部探测同时拿到格式与尺寸：格式供原图直发推断 MIME，尺寸判断是否超限。
    let reader = ImageReader::new(std::io::Cursor::new(image_bytes))
        .with_guessed_format()
        .ok()?;
    let detected_format = reader.format();
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let oversize = auto_compress
        && (image_bytes.len() > MAX_INLINE_IMAGE_BYTES || w.max(h) > MAX_INLINE_IMAGE_EDGE);

    if !compress.enabled && !oversize {
        let mime = match detected_format {
            Some(image::ImageFormat::Jpeg) => "jpeg",
            Some(image::ImageFormat::WebP) => "webp",
            Some(_) | None => "png",
        };
        let b64 = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, image_bytes);
        return Some(format!("data:image/{mime};base64,{b64}"));
    }
    if oversize && !compress.enabled {
        tracing::info!(
            "[Vision] 原图超出端点限制（{w}x{h}、{} 字节），强制压缩后直发对话模型。",
            image_bytes.len()
        );
    }

    let target_edge = compress.max_edge.min(MAX_INLINE_IMAGE_EDGE);
    let bytes = recompress_jpeg(image_bytes, target_edge, compress.jpeg_quality).ok()?;
    let b64 = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &bytes);
    Some(format!("data:image/jpeg;base64,{b64}"))
}
