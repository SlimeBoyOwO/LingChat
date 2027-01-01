//! 按协议组织图片供应商实现，供工厂创建对应适配器。

use anyhow::{Result, bail};
use serde::Deserialize;

use super::ImageGenerationSettings;

mod codex;
pub(super) mod novelai;
mod openai;

pub(super) use codex::{CodexImageProvider, CodexOutputOptions};
pub(super) use novelai::NovelAiProvider;
pub use novelai::NovelAiSettings;
pub(super) use openai::OpenAiImageProvider;

/// 背景弹窗的单次参数，只能覆盖当前协议允许的生成选项。
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageParameters {
    NovelAi(novelai::NovelAiParameters),
    Codex(codex::CodexParameters),
}

impl ImageParameters {
    pub(super) fn apply(self, settings: &mut ImageGenerationSettings) -> Result<()> {
        match (settings.provider.as_str(), self) {
            ("novelai", Self::NovelAi(params)) => params.apply(&mut settings.novelai),
            ("codex", Self::Codex(params)) => params.apply(settings),
            _ => bail!("生成参数与当前生图供应商不匹配，请确认后重试"),
        }
        settings.normalize();
        Ok(())
    }
}
