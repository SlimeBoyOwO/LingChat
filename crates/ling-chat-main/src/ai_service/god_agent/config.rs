//! 上帝 Agent 配置。对标 Translator 的独立 LLM 配置模式。

use serde_json::Value as JsonValue;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

use crate::ai_service::llm::LlmClient;
use crate::ai_service::llm::provider_config::{
    LlmProviderConfig, LlmRoleAssignment, build_llm_client_from_provider, load_providers,
    load_role_assignment, resolve_vision_provider,
};
use crate::config::{self, keys};

// ============================================================
// GodAgentConfig
// ============================================================

/// 上帝 Agent 运行参数。
#[derive(Debug, Clone)]
pub struct GodAgentConfig {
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
            max_consecutive_npc,
            recent_window,
            affection_eval_interval,
            affection_enabled,
        }
    }
}

// ============================================================
// 分级与 LLM 构建
// ============================================================

/// 上帝 Agent 分级：初级求快（选人、工具推荐），中级求稳（好感度、记忆压缩、拍照构图、
/// 导演对话、后台导演任务默认档），高级处理插件指定的复杂任务（如建筑蓝图）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GodTier {
    Basic,
    Medium,
    Advanced,
}

impl GodTier {
    pub const ALL: [GodTier; 3] = [Self::Basic, Self::Medium, Self::Advanced];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "basic" => Some(Self::Basic),
            "medium" => Some(Self::Medium),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Basic => "初级",
            Self::Medium => "中级",
            Self::Advanced => "高级",
        }
    }

    pub fn thinking_key(self) -> &'static str {
        match self {
            Self::Basic => keys::GOD_AGENT_BASIC_THINKING,
            Self::Medium => keys::GOD_AGENT_MEDIUM_THINKING,
            Self::Advanced => keys::GOD_AGENT_ADVANCED_THINKING,
        }
    }

    /// 档位的深度思考开关：初级、中级默认关，高级默认开。
    pub fn thinking(self, app: &AppHandle) -> bool {
        app.store(config::STORE_FILE)
            .ok()
            .and_then(|store| store.get(self.thinking_key()))
            .and_then(|v| v.as_bool())
            .unwrap_or(self == Self::Advanced)
    }

    /// 本档及其上级的角色指派，按回退顺序排列。
    fn chain(self, assignment: &LlmRoleAssignment) -> Vec<&Option<String>> {
        let basic = &assignment.god_agent_basic_provider_id;
        let medium = &assignment.god_agent_medium_provider_id;
        let advanced = &assignment.god_agent_provider_id;
        match self {
            Self::Basic => vec![basic, medium, advanced],
            Self::Medium => vec![medium, advanced],
            Self::Advanced => vec![advanced],
        }
    }
}

/// 按档位构建上帝 Agent 的 LLM，深度思考按档位开关覆写。
pub fn resolve_god_agent_provider(app: &AppHandle, tier: GodTier) -> Option<LlmClient> {
    let Some(mut provider) = resolve_god_agent_provider_config(app, tier) else {
        tracing::warn!("{}上帝Agent 未找到可用 LLM", tier.label());
        return None;
    };
    provider.enable_thinking = tier.thinking(app);
    build_llm_client_from_provider(app, &provider)
}

/// 中级上帝 Agent 模型能直接看图时返回其 provider：原生多模态端点，且标记支持识图或同时被指派为识图模型。
pub fn god_agent_vision_provider(app: &AppHandle) -> Option<LlmProviderConfig> {
    resolve_god_agent_provider_config(app, GodTier::Medium).filter(|p| {
        p.is_native_multimodal_capable()
            && (p.support_vision || resolve_vision_provider(app).is_some_and(|v| v.id == p.id))
    })
}

/// 按「本档 → 上级档位 → 聊天主 LLM → 任一可用」的顺序选出上帝 Agent 的 provider。
pub fn resolve_god_agent_provider_config(
    app: &AppHandle,
    tier: GodTier,
) -> Option<LlmProviderConfig> {
    let assignment = load_role_assignment(app);
    let providers = load_providers(app);
    let find = |id: &String| providers.iter().find(|p| &p.id == id && p.is_usable());
    let label = tier.label();

    if let Some(p) = tier.chain(&assignment).into_iter().flatten().find_map(find) {
        tracing::info!("{label}上帝Agent 使用 LLM: {} ({})", p.label, p.id);
        return Some(p.clone());
    }
    if let Some(p) = assignment.chat_provider_id.as_ref().and_then(find) {
        tracing::info!(
            "{label}上帝Agent fallback 到聊天 LLM: {} ({})",
            p.label,
            p.id
        );
        return Some(p.clone());
    }
    let p = providers.iter().find(|p| p.is_usable())?;
    tracing::info!(
        "{label}上帝Agent 使用第一个可用 LLM: {} ({})",
        p.label,
        p.id
    );
    Some(p.clone())
}
