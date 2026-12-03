//! 上帝 Agent 配置。对标 Translator 的独立 LLM 配置模式。

use serde_json::Value as JsonValue;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

use crate::ai_service::llm::LlmClient;
use crate::ai_service::llm::provider_config::{
    LlmProviderConfig, build_llm_client_from_provider, load_providers, load_role_assignment,
    resolve_vision_provider,
};
use crate::config::{self, keys};

// ============================================================
// GodAgentConfig
// ============================================================

/// 上帝 Agent 运行参数。
#[derive(Debug, Clone)]
pub struct GodAgentConfig {
    /// LLM provider ID；None 表示使用聊天主 LLM。
    pub provider_id: Option<String>,
    /// 连续 NPC 发言轮数上限（超过后强制返回玩家）。
    pub max_consecutive_npc: usize,
    /// 决策时参考的最近台词行数。
    pub recent_window: usize,
    /// 好感度评估间隔：每累计多少段真实对话评估一次。
    pub affection_eval_interval: usize,
    /// 好感度系统总开关：关闭后不评估、不写情感状态旁白台词。
    pub affection_enabled: bool,
}

impl Default for GodAgentConfig {
    fn default() -> Self {
        Self {
            provider_id: None,
            max_consecutive_npc: 3,
            recent_window: 20,
            affection_eval_interval: Self::DEFAULT_AFFECTION_EVAL_INTERVAL,
            affection_enabled: true,
        }
    }
}

impl GodAgentConfig {
    /// 好感度评估间隔的默认值：每累计多少段真实对话评估一次。
    pub const DEFAULT_AFFECTION_EVAL_INTERVAL: usize = 25;

    /// 从 store 读取 usize：save_settings 会把数字输入规范化成 JSON Number，
    /// 旧版本存的是字符串，两种形态都要认（Bool 一并兜住，防误存）。
    fn read_usize(store: &tauri_plugin_store::Store<tauri::Wry>, key: &str) -> Option<usize> {
        store.get(key).and_then(|v| match v {
            JsonValue::Number(n) => n.as_u64().map(|n| n as usize),
            JsonValue::String(s) => s.parse::<usize>().ok(),
            JsonValue::Bool(b) => Some(usize::from(u8::from(b))),
            _ => None,
        })
    }
    /// 从 Tauri store 加载配置。
    pub fn load(app: &AppHandle) -> Self {
        let Ok(store) = app.store(config::STORE_FILE) else {
            return Self::default();
        };

        let provider_id = store
            .get(keys::LLM_GOD_AGENT_PROVIDER_ID)
            .and_then(|v| v.as_str().map(|s| s.to_string()));

        let max_consecutive_npc = Self::read_usize(&store, keys::GOD_AGENT_MAX_CONSECUTIVE_NPC)
            .unwrap_or(3)
            .max(1);

        let recent_window = Self::read_usize(&store, keys::GOD_AGENT_RECENT_WINDOW)
            .unwrap_or(20)
            .max(5);

        let affection_eval_interval =
            Self::read_usize(&store, keys::GOD_AGENT_AFFECTION_EVAL_INTERVAL)
                .unwrap_or(Self::DEFAULT_AFFECTION_EVAL_INTERVAL)
                .max(1);

        let affection_enabled = store
            .get(keys::AFFECTION_ENABLED)
            .map(|v| match v {
                // save_settings 会把 "true"/"false" 规范化成 JSON Bool；
                // 旧版本存的是字符串，两种形态都要认。
                JsonValue::Bool(b) => b,
                JsonValue::String(s) => s == "true",
                _ => true,
            })
            .unwrap_or(true);

        Self {
            provider_id,
            max_consecutive_npc,
            recent_window,
            affection_eval_interval,
            affection_enabled,
        }
    }
}

// ============================================================
// LLM 构建
// ============================================================

/// 解析上帝 Agent 使用的 LLM provider，fallback 到聊天主 LLM。
pub fn resolve_god_agent_provider(app: &AppHandle) -> Option<LlmClient> {
    let Some(provider) = resolve_god_agent_provider_config(app) else {
        tracing::warn!("上帝Agent 未找到可用 LLM，多人对话功能将禁用");
        return None;
    };
    build_llm_client_from_provider(app, &provider)
}

/// 上帝 Agent 模型能直接看图时返回其 provider：原生多模态端点，且标记支持识图或同时被指派为识图模型。
pub fn god_agent_vision_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    resolve_god_agent_provider_config(app).filter(|p| {
        p.is_native_multimodal_capable()
            && (p.support_vision || resolve_vision_provider(app).is_some_and(|v| v.id == p.id))
    })
}

/// 按「专用配置 → 角色分配 → 聊天主 LLM → 任一可用」的顺序选出上帝 Agent 的 provider。
pub fn resolve_god_agent_provider_config(app: &AppHandle) -> Option<LlmProviderConfig> {
    let config = GodAgentConfig::load(app);
    let assignment = load_role_assignment(app);
    let providers = load_providers(app);
    let find = |id: &String| providers.iter().find(|p| &p.id == id && p.is_usable());

    if let Some(p) = config.provider_id.as_ref().and_then(find) {
        tracing::info!("上帝Agent 使用专用 LLM: {} ({})", p.label, p.id);
        return Some(p.clone());
    }
    if let Some(p) = assignment.god_agent_provider_id.as_ref().and_then(find) {
        tracing::info!("上帝Agent 使用角色分配的 LLM: {} ({})", p.label, p.id);
        return Some(p.clone());
    }
    if let Some(p) = assignment.chat_provider_id.as_ref().and_then(find) {
        tracing::info!("上帝Agent fallback 到聊天 LLM: {} ({})", p.label, p.id);
        return Some(p.clone());
    }
    let p = providers.iter().find(|p| p.is_usable())?;
    tracing::info!("上帝Agent 使用第一个可用 LLM: {} ({})", p.label, p.id);
    Some(p.clone())
}
