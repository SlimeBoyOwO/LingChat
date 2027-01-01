//! Multi-provider LLM configuration management.
//!
//! Replaces the old flat `llm.provider` / `llm.model` / ... keys with a list of named
//! provider configs, each assignable as the "chat" or "translate" model.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Wry};
use tauri_plugin_store::{Store, StoreExt};

use super::codex::model_config::load_client_versions;
use super::factory::create_codex_client;
use super::{LlmClient, LlmConfig, create_llm_client};
use crate::config::app_config::AppConfig;
use crate::config::{self, keys};

mod migration;
pub use migration::{migrate_if_needed, migrate_legacy_vision_keys};

// ============================================================
// Data types
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmProviderConfig {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub enable_thinking: bool,
    /// 推理深度（如 "low" / "high" / "max"），由支持 reasoning 的模型使用（如 Kimi Code K3 系列）。
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    /// Codex Fast Mode（1.5× 速度，额度消耗更快）；仅 provider = codex 时有意义。
    #[serde(default)]
    pub fast_mode: bool,
    /// 是否支持原生多模态识图（支持把图片直接发给该模型而不用旁白转述）。
    /// 需要该 provider 的协议能承载图片内容（OpenAI 兼容 image_url / Gemini 多模态）。
    #[serde(default)]
    pub support_vision: bool,
    /// 原生识图时是否压缩图片（默认 false：原图直发）。
    /// 开启后可进一步用 `vision_max_edge`/`vision_jpeg_quality` 控制压缩强度，
    /// 以节省多模态输入的 token 与上下文缓存占用。
    #[serde(default)]
    pub vision_compress: bool,
    /// 压缩时图片最大边长（像素），超宽图等比缩放。默认 2048。
    #[serde(default = "default_vision_max_edge")]
    pub vision_max_edge: u32,
    /// 压缩时 JPEG 编码质量（0-100）。默认 85。
    #[serde(default = "default_vision_jpeg_quality")]
    pub vision_jpeg_quality: u8,
    /// 列表分组：`llm` 为大模型，`media` 为视觉和音频模型。
    #[serde(default = "default_category")]
    pub category: String,
    /// 是否支持原生音频输入（音频直接附在对话请求里，不经音频模型转述）。
    #[serde(default)]
    pub support_audio: bool,
}

pub const CATEGORY_LLM: &str = "llm";
pub const CATEGORY_MEDIA: &str = "media";

fn default_category() -> String {
    CATEGORY_LLM.to_string()
}

/// 压缩设置默认值（防旧配置反序列化时字段缺失）。
fn default_vision_max_edge() -> u32 {
    2048
}
fn default_vision_jpeg_quality() -> u8 {
    85
}

impl LlmProviderConfig {
    /// 判断该 provider 是否可用于发起 LLM 请求。
    ///
    /// 允许 api_key 为空（本地模型 / 自托管 OpenAI 兼容服务无需密钥），
    /// 只要求 model 非空。
    pub fn is_usable(&self) -> bool {
        !self.model.is_empty()
    }

    /// 判断对话协议能否直接承载图片，包括 Codex 的 Responses 输入。
    /// minimax 走 genai Anthropic 通道，图片需 base64 内联（GenaiProvider 已按协议拆分）。
    pub fn is_native_multimodal_capable(&self) -> bool {
        matches!(
            self.provider.to_lowercase().as_str(),
            "openai" | "deepseek" | "lmstudio" | "gemini" | "codex" | "minimax"
        )
    }

    /// 对话协议能否承载音频输入：只有走 genai OpenAI 兼容 / Gemini 适配的类型。
    pub fn is_native_audio_capable(&self) -> bool {
        matches!(
            self.provider.to_lowercase().as_str(),
            "openai" | "lmstudio" | "gemini"
        )
    }

    /// 解析原生识图的图片压缩参数。
    ///
    /// 关闭压缩时返回「原图直发」配置；开启时返回用户指定的边长上限与 JPEG 质量
    /// （并做边界钳制，防止手滑填出非法值）。
    pub fn native_image_compress(&self) -> crate::utils::image::NativeImageCompress {
        let max_edge = self.vision_max_edge.clamp(64, 8192);
        // 质量只保留 1-100 的合法区间；0 视为未设置，用默认 85
        let quality = if (1..=100).contains(&self.vision_jpeg_quality) {
            self.vision_jpeg_quality
        } else {
            85
        };
        crate::utils::image::NativeImageCompress {
            enabled: self.vision_compress,
            max_edge,
            jpeg_quality: quality,
        }
    }

    pub fn to_llm_config(&self, timeout_secs: u64) -> LlmConfig {
        LlmConfig {
            provider: self.provider.clone(),
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            base_url: self.base_url.clone(),
            timeout_secs,
            temperature: self.temperature,
            top_p: self.top_p,
            enable_thinking: self.enable_thinking,
            reasoning_effort: self.reasoning_effort.clone(),
            fast_mode: self.fast_mode,
            support_vision: self.support_vision,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmRoleAssignment {
    #[serde(default)]
    pub chat_provider_id: Option<String>,
    #[serde(default)]
    pub translate_provider_id: Option<String>,
    #[serde(default)]
    pub god_agent_provider_id: Option<String>,
    #[serde(default)]
    pub god_agent_basic_provider_id: Option<String>,
    #[serde(default)]
    pub god_agent_medium_provider_id: Option<String>,
    #[serde(default)]
    pub vision_provider_id: Option<String>,
    #[serde(default)]
    pub audio_provider_id: Option<String>,
    /// 默认生图供应商，指向生图列表而非 LLM 列表。
    #[serde(default)]
    pub image_provider_id: Option<String>,
}

impl LlmRoleAssignment {
    /// 清掉所有指向该 LLM provider 的角色，返回是否有改动（生图角色不在此列）。
    pub fn clear_llm_provider(&mut self, id: &str) -> bool {
        let mut changed = false;
        for slot in [
            &mut self.chat_provider_id,
            &mut self.translate_provider_id,
            &mut self.god_agent_provider_id,
            &mut self.god_agent_basic_provider_id,
            &mut self.god_agent_medium_provider_id,
            &mut self.vision_provider_id,
            &mut self.audio_provider_id,
        ] {
            if slot.as_deref() == Some(id) {
                *slot = None;
                changed = true;
            }
        }
        changed
    }

    /// 与 settings.json 键一一对应的角色字段，load/save 共用。
    fn fields_mut(&mut self) -> [(&'static str, &mut Option<String>); 8] {
        [
            (keys::LLM_CHAT_PROVIDER_ID, &mut self.chat_provider_id),
            (
                keys::LLM_TRANSLATE_PROVIDER_ID,
                &mut self.translate_provider_id,
            ),
            (
                keys::LLM_GOD_AGENT_PROVIDER_ID,
                &mut self.god_agent_provider_id,
            ),
            (
                keys::LLM_GOD_AGENT_BASIC_PROVIDER_ID,
                &mut self.god_agent_basic_provider_id,
            ),
            (
                keys::LLM_GOD_AGENT_MEDIUM_PROVIDER_ID,
                &mut self.god_agent_medium_provider_id,
            ),
            (keys::LLM_VISION_PROVIDER_ID, &mut self.vision_provider_id),
            (keys::LLM_AUDIO_PROVIDER_ID, &mut self.audio_provider_id),
            (keys::LLM_IMAGE_PROVIDER_ID, &mut self.image_provider_id),
        ]
    }
}

// ============================================================
// Load / Save helpers
// ============================================================

pub fn load_providers(app: &AppHandle) -> Vec<LlmProviderConfig> {
    let Some(store) = app.store(config::STORE_FILE).ok() else {
        return Vec::new();
    };
    match store.get(keys::LLM_PROVIDERS) {
        Some(JsonValue::Array(arr)) => arr
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn save_providers(store: &Store<Wry>, providers: &[LlmProviderConfig]) -> anyhow::Result<()> {
    let arr: Vec<JsonValue> = providers
        .iter()
        .map(|p| serde_json::to_value(p).unwrap_or(JsonValue::Null))
        .collect();
    store.set(keys::LLM_PROVIDERS.to_string(), JsonValue::Array(arr));
    store.save().context("Failed to save settings store")?;
    Ok(())
}

pub fn load_role_assignment(app: &AppHandle) -> LlmRoleAssignment {
    let mut assignment = LlmRoleAssignment::default();
    let Some(store) = app.store(config::STORE_FILE).ok() else {
        return assignment;
    };
    for (key, slot) in assignment.fields_mut() {
        *slot = get_string_opt(&store, key);
    }
    assignment
}

pub fn save_role_assignment(app: &AppHandle, assignment: &LlmRoleAssignment) -> anyhow::Result<()> {
    let store = app
        .store(config::STORE_FILE)
        .context("Failed to open settings store")?;
    let mut assignment = assignment.clone();
    for (key, slot) in assignment.fields_mut() {
        store.set(key.to_string(), json_string_opt(slot.as_deref()));
    }
    store.save().context("Failed to save settings store")?;
    Ok(())
}

// ============================================================
// Resolution
// ============================================================

pub fn resolve_chat_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    let assignment = load_role_assignment(app);
    let providers = load_providers(app);
    assignment
        .chat_provider_id
        .and_then(|id| providers.into_iter().find(|p| p.id == id && p.is_usable()))
}

pub fn resolve_translate_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    let assignment = load_role_assignment(app);
    let providers = load_providers(app);

    // 1. Explicit translate provider
    if let Some(ref id) = assignment.translate_provider_id
        && let Some(p) = providers.iter().find(|p| p.id == *id)
        && p.is_usable()
    {
        tracing::info!("Using explicit translate provider: {} ({})", p.label, p.id);
        return Some(p.clone());
    }

    // 2. Fallback to chat provider
    if let Some(ref id) = assignment.chat_provider_id
        && let Some(p) = providers.iter().find(|p| p.id == *id)
        && p.is_usable()
    {
        tracing::info!(
            "Translate provider not set, falling back to chat provider: {} ({})",
            p.label,
            p.id
        );
        return Some(p.clone());
    }

    tracing::warn!("No usable LLM provider for translation");
    None
}

/// 解析视觉分析（截图理解）使用的 provider。
/// 优先使用「视觉模型」角色显式指定的 provider，缺省时跟随对话模型。
pub fn resolve_vision_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    let assignment = load_role_assignment(app);
    let providers = load_providers(app);

    // 1. Explicit vision provider
    if let Some(ref id) = assignment.vision_provider_id
        && let Some(p) = providers.iter().find(|p| p.id == *id)
        && p.is_usable()
    {
        tracing::info!("Using explicit vision provider: {} ({})", p.label, p.id);
        return Some(p.clone());
    }

    // 2. Fallback to chat provider
    if let Some(ref id) = assignment.chat_provider_id
        && let Some(p) = providers.iter().find(|p| p.id == *id)
        && p.is_usable()
    {
        tracing::info!(
            "Vision provider not set, falling back to chat provider: {} ({})",
            p.label,
            p.id
        );
        return Some(p.clone());
    }

    tracing::warn!("No usable LLM provider for vision analysis");
    None
}

/// 本轮识图是否走「原生多模态」：把图片直接附在对话请求里，跳过旁白转述。
pub fn native_vision_enabled(app: &AppHandle) -> bool {
    let Some(chat) = resolve_chat_provider(app) else {
        return false;
    };
    if !chat.is_native_multimodal_capable() {
        return false;
    }
    chat.support_vision || resolve_vision_provider(app).is_some_and(|v| v.id == chat.id)
}

/// 音频识别使用的 provider：只认显式指定，不回退（视觉模型通常听不懂音频）。
pub fn resolve_audio_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    let id = load_role_assignment(app).audio_provider_id?;
    load_providers(app)
        .into_iter()
        .find(|p| p.id == id && p.is_usable())
}

/// 本轮音频是否直接附在对话请求里（对话模型开启了原生音频输入）。
pub fn native_audio_enabled(app: &AppHandle) -> bool {
    resolve_chat_provider(app).is_some_and(|c| c.support_audio && c.is_native_audio_capable())
}

/// 已就绪配置的构建入口：模型名为空时跳过。在线拉取模型目录请走 build_llm_client_with_catalog_version。
pub fn build_llm_client_from_provider(
    app: &AppHandle,
    cfg: &LlmProviderConfig,
) -> Option<LlmClient> {
    if !cfg.is_usable() {
        tracing::warn!("Skipping unusable LLM provider: {} ({})", cfg.label, cfg.id);
        return None;
    }
    build_llm_client_with_catalog_version(app, cfg, None)
}

/// 构建 LLM 客户端，不校验模型名。模型目录命令（api::settings::list_llm_models）走这里：
/// 在线拉取正是为了填出模型名，先校验会让「自动获取」在用户还没选模型时直接失败。
pub(crate) fn build_llm_client_with_catalog_version(
    app: &AppHandle,
    cfg: &LlmProviderConfig,
    client_version: Option<String>,
) -> Option<LlmClient> {
    let timeout_secs = AppConfig::load(app).unwrap_or_default().llm_timeout_secs;
    let llm_config = cfg.to_llm_config(timeout_secs);
    let client = if cfg.provider.eq_ignore_ascii_case("codex") {
        let client_version = client_version.or_else(|| {
            let store = config::settings_store(app).ok()?;
            load_client_versions(&store).remove(&cfg.id)
        });
        create_codex_client(llm_config, client_version)
    } else {
        create_llm_client(llm_config)
    };
    match client {
        Ok(client) => Some(client),
        Err(e) => {
            tracing::error!("Failed to create LLM client for {}: {e}", cfg.label);
            None
        },
    }
}

// ============================================================
// Private helpers
// ============================================================

fn get_string_opt(store: &tauri_plugin_store::Store<tauri::Wry>, key: &str) -> Option<String> {
    store
        .get(key)
        .and_then(|v| v.as_str().map(|s| s.to_string()))
}

fn json_string_opt(s: Option<&str>) -> JsonValue {
    match s {
        Some(v) => JsonValue::String(v.to_string()),
        None => JsonValue::Null,
    }
}
