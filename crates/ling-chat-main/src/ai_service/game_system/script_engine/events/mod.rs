//! 剧本事件 trait、注册表与执行上下文。
//!
//! 替代 Python 版的 `BaseEvent` 抽象类 + `EventHandlerLoader` 自动发现。
//! Rust 没有 `importlib`，所以事件处理器通过 `register_event()` 自行注册，
//! 再由 `create_event()` 按 type 查找。

// 事件处理器子模块
pub mod achievement_event;
pub mod ai_dialogue_event;
pub mod ambient_event;
pub mod background_effect_event;
pub mod background_event;
pub mod chapter_end_event;
pub mod choice_event;
pub mod dialog_event;
pub mod free_dialogue_event;
pub mod input_event;
/// 由 scripts/generate-known-effects.mjs 生成，勿手改
pub mod known_effects;
pub mod modify_character_event;
pub mod music_event;
pub mod narration_event;
pub mod player_event;
pub mod present_pic_event;
pub mod set_variable_event;
pub mod sound_event;
pub mod weather_event;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use anyhow::Result;
use async_trait::async_trait;
use sea_orm::DatabaseConnection;
use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::ai_service::config::AIServiceConfig;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::llm::LlmClient;

// ============================================================
// ScriptContext —— 事件处理器所需的依赖打包
// ============================================================

/// 事件处理器在执行期间所需的全部依赖。
pub struct ScriptContext<'a> {
    pub db: &'a DatabaseConnection,
    pub data_dir: &'a Path,
    pub app: &'a AppHandle,
    /// 持有的 Arc——事件按需加锁。与 AIService 的锁解耦，
    /// 这样事件能安全地调用 MessageGenerator 而不会死锁。
    pub game_status: Arc<Mutex<GameStatus>>,
    pub config: &'a AIServiceConfig,

    /// `ai_dialogue` / `free_dialogue` / `chapter_end`(ai_judged) 用的 LLM 客户端，可能为空。
    pub llm: Option<&'a Arc<LlmClient>>,

    /// 是否运行在编辑器试玩中。试玩产出的 `ai:reply` 会带 `preview_gen`
    /// 标记，前端据此丢弃中止后迟到的流式回复（见 `ReplyResponse.preview_gen`）。
    /// 正式游玩显式置 `false`。
    pub is_preview: bool,
}

// ============================================================
// ScriptEvent trait
// ============================================================

/// 所有剧本事件处理器的统一 trait。
///
/// 每个处理器匹配一个 YAML `type:` 字符串，并实现 `execute()`。
/// 对 chapter_end 事件返回 `Ok(Some(下一章名))`；其余返回 `Ok(None)`。
///
/// # 与 Python 版的差异说明
///
/// Python 的 `SetVariableEvent` 重写了 `execute()` 而非 `_execute()`，
/// 导致它静默失效（基类 `process()` 调用的是 `_execute()`）。
/// Rust 用单一 `execute()` 方法——没有这个 bug。
#[async_trait]
pub trait ScriptEvent: Send {
    /// 执行本事件。对 chapter_end 事件返回 `Some(章节名)`。
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>>;

    /// 本处理器匹配的 YAML `type:` 字符串（如 `"dialogue"`、`"narration"`）。
    fn event_type() -> &'static str
    where
        Self: Sized;
}

// ============================================================
// 事件注册表
// ============================================================

pub type EventFactory = fn(event_data: Value) -> Box<dyn ScriptEvent>;

static REGISTRY: std::sync::LazyLock<RwLock<HashMap<&'static str, EventFactory>>> =
    std::sync::LazyLock::new(|| RwLock::new(HashMap::new()));

/// 在某个 YAML `type:` 字符串下注册一个事件处理器工厂。
/// 由每个事件模块在启动时调用。
pub fn register_event(event_type: &'static str, factory: EventFactory) {
    let mut registry = REGISTRY.write().expect("event registry poisoned");
    registry.insert(event_type, factory);
}

/// 按 YAML `type:` 字符串创建一个事件处理器实例。
/// `event_data` 是该事件的原始 YAML 字典。
/// 若该类型未注册处理器，返回 `None`。
pub fn create_event(event_type: &str, event_data: Value) -> Option<Box<dyn ScriptEvent>> {
    let registry = REGISTRY.read().expect("event registry poisoned");
    registry.get(event_type).map(|f| f(event_data))
}

/// 从事件 YAML 里读取 `duration`（事件间隔秒数）。
/// 各 handler 在 `from_event_data` 里调用，随后写入给前端的展示 payload。
/// 只接受数字；负数允许（由前端按「等玩家」处理），但 None 表示「没写」。
pub fn parse_duration(data: &Value) -> Option<f64> {
    data.get("duration").and_then(|v| v.as_f64())
}

/// 淡入淡出配置 —— music / ambient 共用，序列化为 payload 顶层三个字段：
/// `fade`（是否启用）、`fadeIn` / `fadeOut`（毫秒，缺省时前端用自己的默认时长）。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct FadeSpec {
    #[serde(rename = "fade")]
    pub enabled: bool,
    #[serde(rename = "fadeIn", skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<u32>,
    #[serde(rename = "fadeOut", skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<u32>,
}

impl Default for FadeSpec {
    fn default() -> Self {
        Self {
            enabled: true,
            fade_in: None,
            fade_out: None,
        }
    }
}

impl From<bool> for FadeSpec {
    fn from(enabled: bool) -> Self {
        Self {
            enabled,
            fade_in: None,
            fade_out: None,
        }
    }
}

/// 解析淡入淡出配置，兼容三种写法：
/// - 开关：`fade: true / false`（是否淡变），时长可另由顶层 `fadeIn` / `fadeOut` 指定
/// - 标量：`fade: 800`（启用，淡入淡出共用该毫秒数）
/// - 对象：`fade: {fadeIn: 800, fadeOut: 1200}`
/// 时长优先级：顶层 `fadeIn` / `fadeOut` > `fade` 对象里的同名键 > `fade` 标量。
/// 缺省或非法值按「启用 + 各播放器默认时长」处理。
pub fn parse_fade(data: &Value) -> FadeSpec {
    let raw = data.get("fade");
    let enabled = match raw {
        Some(v) if v.is_boolean() => v.as_bool().unwrap_or(true),
        _ => true,
    };
    let top_ms = |key: &str| data.get(key).and_then(|v| v.as_u64()).map(|v| v as u32);
    let obj_ms = |key: &str| {
        raw.and_then(|v| v.get(key))
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
    };
    let shared = raw.and_then(|v| v.as_u64()).map(|v| v as u32);
    FadeSpec {
        enabled,
        fade_in: top_ms("fadeIn").or_else(|| obj_ms("fadeIn")).or(shared),
        fade_out: top_ms("fadeOut").or_else(|| obj_ms("fadeOut")).or(shared),
    }
}

// ============================================================
// 共享辅助函数
// ============================================================

/// 对剧本变量求值一个条件表达式。
/// 用 JSON 值比较处理简单表达式，如 `flag == true`。
///
/// 这是一个简化的安全求值器（没有 `eval()`）。支持：
/// - 单独 `var_name`（对变量做真值判断）
/// - `var_name == value`（相等）
/// - `var_name != value`（不等）
///
/// 比较按值的字符串形式进行，所以 `flag == true` 既能匹配 `Value::Bool(true)`，
/// 也能匹配字符串 `"true"`。
///
/// # 未定义变量
///
/// 未定义变量视为「不持有任何值」，于是对任意 `v`，`x == v` 为假、`x != v` 为真。
/// 两者相互自洽——不要只改其中一个而不改另一个。
///
/// # 不支持的写法
///
/// `>`、`<`、`>=`、`<=`、`&&`、`||`、`!`、括号、算术运算**均未实现**。
/// `hp >= 5` 不会做任何比较：它会落到裸变量分支，去查一个字面名为 `"hp >= 5"`
/// 的变量，该变量永远不存在，故条件恒为假。
pub fn evaluate_condition(condition: &str, vars: &serde_json::Map<String, Value>) -> bool {
    let condition = condition.trim();
    if condition.is_empty() {
        return true;
    }

    // 先试 `!=`（更长的模式，优先匹配）
    if let Some((var, val)) = condition.split_once("!=") {
        let var = var.trim();
        let val = val.trim().trim_matches('"').trim_matches('\'');
        if let Some(current) = vars.get(var) {
            let current_str = match current {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            return current_str != val;
        }
        // 未定义变量不持有任何值，故与任何值都不相等。
        // 与下方 `==` 分支自洽——同一情况下那里返回 false。
        return true;
    }

    // 再试 `==`
    if let Some((var, val)) = condition.split_once("==") {
        let var = var.trim();
        let val = val.trim().trim_matches('"').trim_matches('\'');
        if let Some(current) = vars.get(var) {
            let current_str = match current {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            return current_str == val;
        }
        return false;
    }

    // 默认：当作布尔变量查找
    if let Some(current) = vars.get(condition) {
        match current {
            Value::Bool(b) => *b,
            Value::Null => false,
            _ => true, // non-null, non-bool → truthy
        }
    } else {
        false
    }
}
