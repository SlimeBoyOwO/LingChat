//! 导演摄影的持久化设置与单次拍摄参数。

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::ai_service::image_generation::profiles::ImageProfiles;
use crate::ai_service::image_generation::{CodexImageBackground, ImageGenerationSettings};

/// 摄影 Agent 的拍摄配置；拍摄时覆盖到生图配置副本上，不回写。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotographySettings {
    pub prefix_tags: String,
    pub recent_window: usize,
    pub width: u32,
    pub height: u32,
    pub use_references: bool,
    pub(super) use_codex_references: bool,
    pub(super) codex: CodexPhotographySettings,
    /// 摄影 Agent 模型支持识图时，构图附带当前主窗口截图。
    pub use_screenshot: bool,
}

const DEFAULT_PHOTO_PREFIX: &str = r"0.5::artist:chen_bin::, year 2025, year 2026, 0.5::artist:tyomimas::, 0.5::blue_archive::, 0.6::artist:ominaeshi \(takenoko\)::, flat color, very aesthetic, best quality, masterpiece, absurdres,0.65::artist:ningenmame::, 0.2::artist:un_nm5sy::, 2::clean lineart::, cute, loli, kawaii, 0.3::zhibuji_loom, fuyukawa_kagari::, 0.44::chibi::, [[[[futaba969649]]]],阳光，丁达尔光效，电影级光效,high complexity,0.6::artist:umehara_sei::,amazing quality, 可爱,1.1::artist:yusano::,0.3::artist:sousouman::,";

impl Default for PhotographySettings {
    fn default() -> Self {
        Self {
            prefix_tags: DEFAULT_PHOTO_PREFIX.into(),
            recent_window: 30,
            width: 832,
            height: 1216,
            use_references: true,
            use_codex_references: true,
            codex: CodexPhotographySettings::default(),
            use_screenshot: true,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PhotographyChange {
    Photography {
        settings: PhotographySettings,
    },
    CodexPhotography {
        id: String,
        settings: CodexPhotographySettings,
    },
}

impl PhotographyChange {
    pub(crate) fn apply(self, library: &mut ImageProfiles) -> Result<()> {
        match self {
            Self::Photography { mut settings } => {
                settings.codex = library.photography.codex.clone();
                settings.normalize();
                library.photography = settings;
            },
            Self::CodexPhotography { id, mut settings } => {
                let profile = library
                    .active()
                    .filter(|profile| profile.id == id)
                    .context("摄影供应商已更改，请重新打开拍摄设置")?;
                settings.normalize();
                let mut effective = profile.settings.clone();
                settings.apply(&mut effective)?;
                effective.validate()?;
                library.photography.codex = settings;
            },
        }
        Ok(())
    }
}

impl PhotographySettings {
    pub(crate) fn normalize(&mut self) {
        self.prefix_tags = self.prefix_tags.trim().into();
        self.recent_window = self.recent_window.clamp(5, 100);
        self.codex.normalize();
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexPhotoQuality {
    Auto,
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexPhotographySettings {
    pub size: String,
    pub quality: Option<CodexPhotoQuality>,
    pub background: CodexImageBackground,
    pub timeout_secs: Option<u64>,
}

impl CodexPhotographySettings {
    fn normalize(&mut self) {
        self.size = self.size.trim().to_ascii_lowercase().replace('×', "x");
        if let Some((width, height)) = self.size.split_once('x')
            && let (Ok(width), Ok(height)) =
                (width.trim().parse::<u32>(), height.trim().parse::<u32>())
        {
            self.size = format!("{width}x{height}");
        }
    }

    pub(super) fn apply(&self, settings: &mut ImageGenerationSettings) -> Result<()> {
        ensure!(
            settings.provider == "codex",
            "摄影供应商已更改，请重新打开拍摄设置"
        );
        if let Some(timeout) = self.timeout_secs {
            ensure!(
                (30..=900).contains(&timeout),
                "Codex 拍摄超时须为 30–900 秒"
            );
            settings.timeout_secs = timeout;
        }
        if !self.size.is_empty() {
            settings.size.clone_from(&self.size);
        }
        if let Some(quality) = self.quality {
            settings.quality = match quality {
                CodexPhotoQuality::Auto => "auto",
                CodexPhotoQuality::Low => "low",
                CodexPhotoQuality::Medium => "medium",
                CodexPhotoQuality::High => "high",
            }
            .into();
        }
        if self.background != CodexImageBackground::Auto {
            settings.codex_background = self.background;
        }
        Ok(())
    }
}
