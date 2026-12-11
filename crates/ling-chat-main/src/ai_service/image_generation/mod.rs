//! 背景页面、聊天工具与摄影共用的图片生成服务。
//! 通过供应商接口编排生成、图片校验、背景落盘及场景注册。

pub mod album;
mod catalog;
mod factory;
mod http;
pub mod profiles;
mod provider;
mod providers;

use std::io::Cursor;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::ai_service::game_system::world_actions;
use crate::ai_service::tools::atomic_replace;
use crate::api::scene::{CreateSceneRequest, SceneInfo, create_scene};
use crate::utils::proxy::build_proxied_client;

pub use factory::list_providers;
pub use provider::{ImageModelCatalog, ImagePromptHints, ImageProviderInfo};
pub use providers::NovelAiSettings;

static GENERATION: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexImageBackground {
    #[default]
    Auto,
    Opaque,
    Transparent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageGenerationSettings {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    pub models_url: String,
    pub size: String,
    pub quality: String,
    pub codex_background: CodexImageBackground,
    /// Codex 详细生成参数（输出格式、压缩、审核与输入保真度），对照 GPT Image 官方文档。
    pub codex_output_format: String,
    pub codex_output_compression: Option<u8>,
    pub codex_moderation: String,
    pub codex_input_fidelity: String,
    pub timeout_secs: u64,
    pub novelai: NovelAiSettings,
}

/// 摄影 Agent 的拍摄配置；拍摄时覆盖到生图配置副本上，不回写。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotographySettings {
    pub prefix_tags: String,
    pub recent_window: usize,
    pub width: u32,
    pub height: u32,
    pub use_references: bool,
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
            use_screenshot: true,
        }
    }
}

impl PhotographySettings {
    fn normalize(&mut self) {
        self.prefix_tags = self.prefix_tags.trim().into();
        self.recent_window = self.recent_window.clamp(5, 100);
    }
}

impl Default for ImageGenerationSettings {
    fn default() -> Self {
        Self {
            provider: factory::DEFAULT_PROVIDER.into(),
            model: String::new(),
            base_url: String::new(),
            api_key: String::new(),
            models_url: String::new(),
            size: String::new(),
            quality: String::new(),
            codex_background: CodexImageBackground::default(),
            codex_output_format: String::new(),
            codex_output_compression: None,
            codex_moderation: String::new(),
            codex_input_fidelity: String::new(),
            timeout_secs: 300,
            novelai: NovelAiSettings::default(),
        }
    }
}

impl ImageGenerationSettings {
    pub fn normalize(&mut self) {
        self.provider = self.provider.trim().to_string();
        if self.provider.is_empty() {
            self.provider = factory::DEFAULT_PROVIDER.into();
        }
        self.model = self.model.trim().to_string();
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self.models_url = self.models_url.trim().to_string();
        self.size = self.size.trim().to_string();
        if self.provider == "codex" {
            let size = self.size.to_ascii_lowercase().replace('×', "x");
            if let Some((width, height)) = size.split_once('x')
                && let (Ok(width), Ok(height)) =
                    (width.trim().parse::<u32>(), height.trim().parse::<u32>())
            {
                self.size = format!("{width}x{height}");
            } else {
                self.size = size;
            }
        }
        self.quality = self.quality.trim().to_string();
        if self.provider == "codex" {
            self.codex_output_format = self.codex_output_format.trim().to_ascii_lowercase();
            if !matches!(self.codex_output_format.as_str(), "jpeg" | "webp") {
                self.codex_output_format.clear();
            }
            self.codex_output_compression = self
                .codex_output_compression
                .filter(|_| !self.codex_output_format.is_empty())
                .map(|value| value.min(100));
            self.codex_moderation = self.codex_moderation.trim().to_ascii_lowercase();
            if self.codex_moderation != "low" {
                self.codex_moderation.clear();
            }
            self.codex_input_fidelity = self.codex_input_fidelity.trim().to_ascii_lowercase();
            if !matches!(self.codex_input_fidelity.as_str(), "low" | "high") {
                self.codex_input_fidelity.clear();
            }
        }
        self.timeout_secs = self.timeout_secs.clamp(30, 900);
        self.novelai.normalize();
    }

    pub fn validate(&self) -> Result<()> {
        factory::create_image_provider(self)?.validate()
    }
}

pub fn prompt_hints(settings: &ImageGenerationSettings) -> ImagePromptHints {
    factory::create_image_provider(settings)
        .map(|provider| provider.prompt_hints())
        .unwrap_or_default()
}

pub async fn list_models(
    _app: &AppHandle,
    settings: &ImageGenerationSettings,
    refresh: bool,
) -> Result<ImageModelCatalog> {
    let provider = factory::create_image_provider(settings)?;
    let http = build_proxied_client(30).await?;
    provider.list_models(&http, refresh).await
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerateImageRequest {
    pub prompt: String,
    #[serde(default)]
    pub negative_prompt: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub apply_background: bool,
    #[serde(default)]
    pub reference_image: Option<String>,
    /// 单次生成参数覆盖；省略的字段沿用供应商配置（NovelAI）。
    #[serde(default)]
    pub parameters: Option<NovelAiParameters>,
    /// Codex 单次生成参数覆盖；省略的字段沿用供应商配置，不回写。
    #[serde(default)]
    pub codex_parameters: Option<CodexParameters>,
    /// 角色立绘参考（NovelAI 准确参考）；只由宿主内部填写，界面与聊天工具无法传入。
    #[serde(skip)]
    pub character_references: Vec<Vec<u8>>,
    /// 逐角色的提示词（NovelAI V4 及以上的角色提示词）；只由宿主内部填写。
    #[serde(skip)]
    pub character_prompts: Vec<String>,
}

/// 单次生成参数覆盖；省略的字段沿用供应商配置。
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct NovelAiParameters {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub steps: Option<u32>,
    pub scale: Option<f64>,
    pub sampler: Option<String>,
    pub seed: Option<u32>,
    pub cfg_rescale: Option<f64>,
    pub skip_cfg_above_sigma: Option<f64>,
    pub noise_schedule: Option<String>,
    pub sm: Option<bool>,
    pub sm_dyn: Option<bool>,
    pub strength: Option<f64>,
    pub noise: Option<f64>,
}

/// Codex 单次生成参数覆盖；省略的字段沿用供应商配置。
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct CodexParameters {
    pub size: Option<String>,
    pub quality: Option<String>,
    pub background: Option<CodexImageBackground>,
    pub output_format: Option<String>,
    pub output_compression: Option<u8>,
    pub moderation: Option<String>,
    pub input_fidelity: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct GeneratedImage {
    pub path: String,
    pub model: String,
    pub provider: String,
    pub scene: SceneInfo,
}

pub async fn generate(
    app: &AppHandle,
    request: GenerateImageRequest,
    expected_id: Option<&str>,
) -> Result<GeneratedImage> {
    let mut settings = profiles::load(app).settings_for(expected_id)?.clone();
    if settings.provider == "codex"
        && let Some(overrides) = &request.codex_parameters
    {
        if let Some(size) = &overrides.size {
            settings.size = size.clone();
        }
        if let Some(quality) = &overrides.quality {
            settings.quality = quality.clone();
        }
        if let Some(background) = overrides.background {
            settings.codex_background = background;
        }
        if let Some(format) = &overrides.output_format {
            settings.codex_output_format = format.clone();
        }
        if let Some(compression) = overrides.output_compression {
            settings.codex_output_compression = Some(compression);
        }
        if let Some(moderation) = &overrides.moderation {
            settings.codex_moderation = moderation.clone();
        }
        if let Some(fidelity) = &overrides.input_fidelity {
            settings.codex_input_fidelity = fidelity.clone();
        }
        settings.normalize();
        settings.validate()?;
    }
    let provider_id = settings.provider.clone();
    let (bytes, model) = render(settings, &request).await?;
    let file = format!("{}.png", Uuid::new_v4());
    let path = crate::api::backgrounds_dir().join(&file);
    atomic_replace(&path, &bytes).map_err(anyhow::Error::msg)?;
    let name = if request.name.trim().is_empty() {
        request.prompt.trim().chars().take(60).collect()
    } else {
        request.name.trim().chars().take(128).collect()
    };
    let scene = match create_scene(
        app.clone(),
        CreateSceneRequest {
            scene_name: name,
            scene_description: request.prompt,
            background: file,
            lighting: None,
        },
    )
    .await
    {
        Ok(scene) => scene,
        Err(error) => {
            let _ = std::fs::remove_file(&path);
            return Err(anyhow::anyhow!("注册生成图片失败：{error}"));
        },
    };
    if request.apply_background {
        world_actions::switch_scene(app, Some(scene.id.clone())).await;
    }
    crate::achievements::spawn_unlock(app, "scene_ai_generated");
    let result = GeneratedImage {
        path: path.to_string_lossy().into_owned(),
        model,
        provider: provider_id,
        scene,
    };
    let _ = app.emit("image-generation:completed", &result);
    Ok(result)
}

/// 按给定配置生成一张图片，返回校验后的 PNG 字节与实际模型；不落盘。
pub async fn render(
    settings: ImageGenerationSettings,
    request: &GenerateImageRequest,
) -> Result<(Vec<u8>, String)> {
    ensure!(!request.prompt.trim().is_empty(), "请输入图片描述");
    ensure!(request.prompt.chars().count() <= 32_000, "图片描述过长");
    ensure!(
        request.character_references.is_empty() || settings.provider == "novelai",
        "当前图片供应商不支持角色参考"
    );
    let _guard = GENERATION
        .try_lock()
        .map_err(|_| anyhow::anyhow!("已有图片正在生成，请稍后重试"))?;
    let provider = factory::create_image_provider(&settings)?;
    provider.validate()?;
    if let Some(negative) = request.negative_prompt.as_deref() {
        ensure!(
            provider.prompt_hints().negative_prompt.is_some(),
            "当前图片供应商不支持独立负向 tags"
        );
        ensure!(negative.chars().count() <= 32_000, "负向 tags 过长");
    }
    let reference = if let Some(encoded) = request.reference_image.as_deref() {
        let bytes = decode_image(encoded)?;
        Some(
            tokio::task::spawn_blocking(move || validate_image(&bytes))
                .await
                .context("参考图解码失败")??,
        )
    } else {
        None
    };
    let http = build_proxied_client(settings.timeout_secs).await?;
    let model = if settings.model.is_empty() {
        let catalog = provider
            .list_models(&http, false)
            .await
            .context("无法获取图片模型目录，请手动填写模型编号")?;
        ensure!(
            catalog.allow_automatic,
            "供应商没有确认图片输出能力，请先选择或填写生图模型编号"
        );
        catalog
            .models
            .into_iter()
            .next()
            .context("供应商未返回图片模型，请刷新模型列表或手动填写")?
    } else {
        settings.model.clone()
    };
    let payload = tokio::time::timeout(
        std::time::Duration::from_secs(settings.timeout_secs),
        provider.generate(&http, &model, request, reference.as_deref()),
    )
    .await
    .context("图片生成超时，请稍后检查供应商状态")??;
    let bytes = decode_image(&payload)?;
    let bytes = tokio::task::spawn_blocking(move || validate_image(&bytes))
        .await
        .context("图片解码任务失败")??;
    Ok((bytes, model))
}

fn decode_image(encoded: &str) -> Result<Vec<u8>> {
    ensure!(
        encoded.len() <= http::MAX_RESPONSE_BYTES,
        "图片数据超过大小限制"
    );
    let encoded = encoded.trim();
    let encoded = if encoded.starts_with("data:") {
        let (header, data) = encoded.split_once(',').context("图片 data URL 无效")?;
        ensure!(
            header.starts_with("data:image/") && header.ends_with(";base64"),
            "图片必须使用 Base64 图像格式"
        );
        data
    } else {
        encoded
    };
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .context("图片接口返回了无效 Base64 数据")
}

fn validate_image(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().context("供应商返回的内容不是有效图片")?;
    ensure!(
        u64::from(decoded.width()) * u64::from(decoded.height()) <= 32_000_000,
        "图片分辨率过大"
    );
    let mut output = Cursor::new(Vec::new());
    decoded.write_to(&mut output, image::ImageFormat::Png)?;
    ensure!(
        output.get_ref().len() <= http::MAX_RESPONSE_BYTES,
        "图片数据超过大小限制"
    );
    Ok(output.into_inner())
}
