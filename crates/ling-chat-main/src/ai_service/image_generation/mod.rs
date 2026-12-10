//! 背景页面、聊天工具与摄影共用的图片生成服务。
//! 通过供应商接口编排生成、图片校验、背景落盘及场景注册。

pub mod album;
mod catalog;
mod codex_photography;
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

pub use codex_photography::CodexPhotographySettings;
pub use factory::list_providers;
pub use provider::{ImageModelCatalog, ImagePromptHints, ImageProviderInfo};
pub use providers::NovelAiSettings;

pub(crate) const CODEX_MAX_REFERENCES: usize = 5;
pub(crate) const CODEX_MAX_REFERENCE_BYTES: usize = 20 * 1024 * 1024;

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
    pub use_codex_references: bool,
    pub codex: CodexPhotographySettings,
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

impl PhotographySettings {
    fn normalize(&mut self) {
        self.prefix_tags = self.prefix_tags.trim().into();
        self.recent_window = self.recent_window.clamp(5, 100);
        self.codex.normalize();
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

#[derive(Clone, Default, Deserialize)]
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
    /// 摄影使用的角色立绘；由宿主准备为供应商所需的参考图。
    #[serde(skip)]
    pub character_references: Vec<Vec<u8>>,
    /// 逐角色的提示词（NovelAI V4 及以上的角色提示词）；只由宿主内部填写。
    #[serde(skip)]
    pub character_prompts: Vec<String>,
    #[serde(skip)]
    pub(crate) codex_photography: Option<CodexPhotographySettings>,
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
    let settings = profiles::load(app).settings_for(expected_id)?.clone();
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
        request.character_references.is_empty()
            || matches!(settings.provider.as_str(), "novelai" | "codex"),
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
    encode_png(&decode_image_pixels(bytes)?)
}

pub(crate) fn prepare_codex_portrait(bytes: &[u8], byte_budget: usize) -> Result<Vec<u8>> {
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

fn decode_image_pixels(bytes: &[u8]) -> Result<image::DynamicImage> {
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
    Ok(decoded)
}

fn encode_png(image: &image::DynamicImage) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    image.write_to(&mut output, image::ImageFormat::Png)?;
    ensure!(
        output.get_ref().len() <= http::MAX_RESPONSE_BYTES,
        "图片数据超过大小限制"
    );
    Ok(output.into_inner())
}
