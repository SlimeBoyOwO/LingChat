use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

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
            ensure!((30..=900).contains(&timeout), "Codex 拍摄超时须为 30–900 秒");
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
