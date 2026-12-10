use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::photography::PhotoSubject;
use super::{GenerateImageRequest, decode_image_pixels, encode_png};

pub(super) const CODEX_MAX_REFERENCES: usize = 5;
pub(super) const CODEX_MAX_REFERENCE_BYTES: usize = 20 * 1024 * 1024;

const PORTRAIT_PROMPT: &str = "以各张立绘作为对应角色的身份、服装和画风参考，保留脸部特征、瞳色、发型发色、身形比例、配饰、服装轮廓与配色，以及角、翅膀、尾巴等辨识特征。沿用原立绘的线条和上色风格，描述明确要求换装时保留角色其余特征。没有参考图的角色按文字描绘。
根据画面描述独立设计身体朝向、动作、表情和取景，以本次指定的姿势与视线为准。动作没有写明时，从场景选择一个自然的瞬间，让人物有可信的重心和支撑，身体朝向、手势与视线呼应正在做的事。安静场景保留细微动作。";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexPhotoQuality {
    Auto,
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexPhotoBackground {
    #[default]
    Auto,
    Opaque,
    Transparent,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexPhotographySettings {
    pub size: String,
    pub quality: Option<CodexPhotoQuality>,
    pub background: CodexPhotoBackground,
    pub timeout_secs: Option<u64>,
}

impl CodexPhotographySettings {
    pub(super) fn normalize(&mut self) {
        self.size = self.size.trim().to_ascii_lowercase().replace('×', "x");
        if let Some((width, height)) = self.size.split_once('x')
            && let (Ok(width), Ok(height)) =
                (width.trim().parse::<u32>(), height.trim().parse::<u32>())
        {
            self.size = format!("{width}x{height}");
        }
    }

    pub(crate) fn validate(&self, model: &str) -> Result<()> {
        if let Some(timeout) = self.timeout_secs {
            ensure!(
                (30..=900).contains(&timeout),
                "Codex 拍摄超时须为 30–900 秒"
            );
        }
        if self.background == CodexPhotoBackground::Transparent {
            ensure!(
                !(model == "gpt-image-2" || model.starts_with("gpt-image-2-")),
                "当前 Codex 模型不支持透明背景，请选择自动或不透明"
            );
        }
        if matches!(self.size.as_str(), "" | "auto") {
            return Ok(());
        }
        let (width, height) = self
            .size
            .split_once('x')
            .and_then(|(width, height)| {
                Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
            })
            .context("请按宽度×高度填写 Codex 拍摄分辨率，例如 1536×864")?;
        let legacy_model = model == "chatgpt-image-latest"
            || (model.starts_with("gpt-image-")
                && matches!(model.split('-').nth(2), Some("1" | "1.5")));
        ensure!(
            !legacy_model || matches!((width, height), (1024, 1024) | (1024, 1536) | (1536, 1024)),
            "当前 Codex 模型只支持 1024×1024、1024×1536 和 1536×1024"
        );
        ensure!(
            width <= 3840
                && height <= 3840
                && width % 16 == 0
                && height % 16 == 0
                && width.max(height) <= 3 * width.min(height)
                && (655_360..=8_294_400).contains(&(width * height)),
            "Codex 拍摄分辨率两边须为不超过 3840 的 16 倍数，宽高比在 1:3 至 3:1，总像素须为 655,360 至 8,294,400"
        );
        Ok(())
    }
}

pub(super) async fn prepare_references(
    request: &mut GenerateImageRequest,
    subjects: &[PhotoSubject],
) -> Result<()> {
    let portraits: Vec<_> = subjects
        .iter()
        .filter_map(|subject| subject.portrait_path().ok().map(|path| (subject, path)))
        .take(CODEX_MAX_REFERENCES)
        .collect();
    if portraits.is_empty() {
        return Ok(());
    }

    let byte_budget = CODEX_MAX_REFERENCE_BYTES / portraits.len();
    let mut references = Vec::with_capacity(portraits.len());
    let mut assignments = String::new();
    for (index, (subject, path)) in portraits.into_iter().enumerate() {
        let name = &subject.name;
        let bytes = tokio::fs::read(path)
            .await
            .with_context(|| format!("读取 {name} 的参考立绘失败"))?;
        let image = tokio::task::spawn_blocking(move || prepare_portrait(&bytes, byte_budget))
            .await?
            .with_context(|| format!("处理 {name} 的参考立绘失败"))?;
        references.push(image);
        let number = index + 1;
        assignments.push_str(&format!("参考图 {number} 对应「{name}」。\n"));
    }
    let description = &request.prompt;
    request.prompt = format!("{assignments}\n{PORTRAIT_PROMPT}\n\n画面描述\n{description}");
    request.character_references = references;
    Ok(())
}

fn prepare_portrait(bytes: &[u8], byte_budget: usize) -> Result<Vec<u8>> {
    use image::imageops::FilterType::Lanczos3;

    let image = decode_image_pixels(bytes)?;
    let image = if image.width().max(image.height()) > 2048 {
        image.resize(2048, 2048, Lanczos3)
    } else {
        image
    };
    let png = encode_png(&image)?;
    if png.len() <= byte_budget {
        return Ok(png);
    }
    let smaller = image::DynamicImage::ImageRgba8(
        image
            .resize(image.width().min(960), image.height().min(960), Lanczos3)
            .into_rgba8(),
    );
    let png = encode_png(&smaller)?;
    ensure!(png.len() <= byte_budget, "Codex 角色参考图超过大小限制");
    Ok(png)
}
