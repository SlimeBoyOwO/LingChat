//! 应用配置结构体、默认值和 store 读写逻辑。
//!
//! 设计原则：每个配置项的默认值仅在 `AppConfig::default()` 中定义一次，
//! 其他所有位置（serde、load()、build_config_tree）均引用该实现。

use std::sync::Arc;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Wry};
use tauri_plugin_store::{Store, StoreExt};

use super::keys;
use super::tts::TtsConfig;

// ========== Serde 默认值函数 ==========

fn default_true() -> bool {
    true
}
fn default_output_sec_lang() -> bool {
    true
}
fn default_consumers() -> u32 {
    3
}
fn default_enable_translate() -> bool {
    true
}
fn default_enable_time_sense() -> bool {
    true
}
fn default_clock_use_real_time() -> bool {
    true
}
fn default_enable_emotion_classifier() -> bool {
    true
}
fn default_memory_update_interval() -> u32 {
    250
}
fn default_memory_rag_timeout_ms() -> u32 {
    2000
}
fn default_memory_recent_window() -> u32 {
    30
}
fn default_memory_short_term_max_chars() -> u32 {
    500
}
fn default_memory_long_term_max_chars() -> u32 {
    2000
}
fn default_memory_user_info_max_chars() -> u32 {
    800
}
fn default_memory_promises_max_chars() -> u32 {
    800
}
fn default_disable_splash_animation() -> bool {
    false
}
fn default_auto_save_enabled() -> bool {
    true
}
fn default_auto_save_interval_secs() -> u32 {
    300
}
fn default_auto_compress_image() -> bool {
    true
}
/// 对话标识注入默认关闭：严格校验请求体的兼容端点可能因未知字段返回 400。
fn default_prompt_cache_key() -> bool {
    false
}
fn default_session_header() -> bool {
    false
}

pub const DEFAULT_LLM_TIMEOUT_SECS: u64 = 120;
pub const MIN_LLM_TIMEOUT_SECS: u64 = 10;
pub const MAX_LLM_TIMEOUT_SECS: u64 = 3600;
pub const MIN_AUTO_SAVE_INTERVAL_SECS: u32 = 30;
pub const MAX_AUTO_SAVE_INTERVAL_SECS: u32 = 3600;
pub const MIN_MEMORY_UPDATE_INTERVAL: u32 = 1;
pub const MAX_MEMORY_UPDATE_INTERVAL: u32 = 10_000;
pub const MAX_MEMORY_RECENT_WINDOW: u32 = 10_000;
pub const MAX_MEMORY_SECTION_CHARS: u32 = 1_000_000;

fn default_llm_timeout_secs() -> u64 {
    DEFAULT_LLM_TIMEOUT_SECS
}

// ========== AppConfig 结构体 ==========

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    // ---- LLM 高级选项 ----
    #[serde(default = "default_output_sec_lang")]
    pub llm_output_sec_lang: bool,
    #[serde(default = "default_consumers")]
    pub consumers: u32,
    #[serde(default)]
    pub no_emotion_limit_prompt: bool,
    #[serde(default = "default_llm_timeout_secs")]
    pub llm_timeout_secs: u64,
    /// 图片超过端点大小限制时是否自动压缩后再发送（作用于所有携带图片的 LLM 请求）。
    #[serde(default = "default_auto_compress_image")]
    pub auto_compress_image: bool,
    /// 是否在 LLM 请求体注入 `prompt_cache_key`（值为当前存档 ID `save-N`）。
    #[serde(default = "default_prompt_cache_key")]
    pub prompt_cache_key: bool,
    /// 是否在 LLM 请求头注入 `X-Session-ID`（值为当前存档 ID `save-N`）。
    #[serde(default = "default_session_header")]
    pub session_header: bool,

    // ---- 翻译 ----
    #[serde(default = "default_enable_translate")]
    pub enable_translate: bool,

    // ---- 对话增强 ----
    #[serde(default = "default_enable_time_sense")]
    pub enable_time_sense: bool,
    /// 游戏虚拟时钟：是否跟随设备真实时间。
    #[serde(default = "default_clock_use_real_time")]
    pub clock_use_real_time: bool,
    /// 真实时间关闭时，时间是否钉死在基准值。
    #[serde(default)]
    pub clock_fixed: bool,
    /// 自定义基准时刻（epoch 毫秒；0 = 未设）。
    #[serde(default)]
    pub clock_base_ms: i64,
    /// 基准生效的真实时刻（epoch 毫秒）。
    #[serde(default)]
    pub clock_anchor_ms: i64,
    #[serde(default = "default_enable_emotion_classifier")]
    pub enable_emotion_classifier: bool,
    /// 天气工具的手动城市（最高优先级；空 = 未配置）
    #[serde(default)]
    pub weather_city: String,
    /// 今日首次对话时是否注入天气提醒（剧本模式/编辑器试玩从不注入）。
    /// 默认关闭：平时天气只由模型按需调用 query_weather 感知，不做任何主动注入。
    #[serde(default)]
    pub weather_first_talk: bool,
    /// 自动同步现实天气到天气特效层（需配置 weather_city；手动或 AI 切换天气特效时自动关闭）。
    #[serde(default)]
    pub weather_auto_sync: bool,
    // ---- 自动切换（手动优先锁；用户手动设置后翻 false，设置页可改回） ----
    #[serde(default = "default_true")]
    pub clothes_auto_switch: bool,
    #[serde(default = "default_true")]
    pub effect_auto_switch: bool,

    // ---- 功能开关（记忆系统） ----
    #[serde(default = "default_true")]
    pub use_persistent_memory: bool,
    /// 独立控制历史检索，不改变原有摘要记忆的开关。
    #[serde(default = "default_true")]
    pub memory_rag_enabled: bool,
    /// 单次检索最多等待多久；超时后继续普通聊天。
    #[serde(default = "default_memory_rag_timeout_ms")]
    pub memory_rag_timeout_ms: u32,
    #[serde(default = "default_memory_update_interval")]
    pub memory_update_interval: u32,
    #[serde(default = "default_memory_recent_window")]
    pub memory_recent_window: u32,
    /// 记忆窗口内没有 user 消息时，是否在裁切后的首条 assistant 前注入一条 user「继续」。
    /// 默认开启：genai 不做消息规范化，Gemini 等 provider 要求首条为 user。
    #[serde(default = "default_true")]
    pub memory_inject_continue_user: bool,
    // 记忆段语义压缩目标（字符数，0 = 不限制）：超出后交给 LLM 重新压缩，不做字符截断
    #[serde(default = "default_memory_short_term_max_chars")]
    pub memory_short_term_max_chars: u32,
    #[serde(default = "default_memory_long_term_max_chars")]
    pub memory_long_term_max_chars: u32,
    #[serde(default = "default_memory_user_info_max_chars")]
    pub memory_user_info_max_chars: u32,
    #[serde(default = "default_memory_promises_max_chars")]
    pub memory_promises_max_chars: u32,

    // ---- 界面与显示 ----
    /// 是否关闭首次启动的开屏动画（LoadingTransition）。
    #[serde(default = "default_disable_splash_animation")]
    pub disable_splash_animation: bool,

    // ---- 自动存档 ----
    #[serde(default = "default_auto_save_enabled")]
    pub auto_save_enabled: bool,
    #[serde(default = "default_auto_save_interval_secs")]
    pub auto_save_interval_secs: u32,

    /// TTS 引擎配置（适配器 URL、音频格式等）
    #[serde(default)]
    pub tts: TtsConfig,
}

// ========== Default 实现（单一真相源） ==========

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            llm_output_sec_lang: default_output_sec_lang(),
            consumers: default_consumers(),
            no_emotion_limit_prompt: false,
            llm_timeout_secs: default_llm_timeout_secs(),
            auto_compress_image: default_auto_compress_image(),
            prompt_cache_key: default_prompt_cache_key(),
            session_header: default_session_header(),
            enable_translate: default_enable_translate(),
            enable_time_sense: default_enable_time_sense(),
            clock_use_real_time: default_clock_use_real_time(),
            clock_fixed: false,
            clock_base_ms: 0,
            clock_anchor_ms: 0,
            enable_emotion_classifier: default_enable_emotion_classifier(),
            weather_city: String::new(),
            weather_first_talk: false,
            weather_auto_sync: false,
            clothes_auto_switch: true,
            effect_auto_switch: true,
            use_persistent_memory: true,
            memory_rag_enabled: true,
            memory_rag_timeout_ms: default_memory_rag_timeout_ms(),
            memory_update_interval: default_memory_update_interval(),
            memory_recent_window: default_memory_recent_window(),
            memory_inject_continue_user: true,
            memory_short_term_max_chars: default_memory_short_term_max_chars(),
            memory_long_term_max_chars: default_memory_long_term_max_chars(),
            memory_user_info_max_chars: default_memory_user_info_max_chars(),
            memory_promises_max_chars: default_memory_promises_max_chars(),
            disable_splash_animation: default_disable_splash_animation(),
            auto_save_enabled: default_auto_save_enabled(),
            auto_save_interval_secs: default_auto_save_interval_secs(),
            tts: TtsConfig::default(),
        }
    }
}

// ========== Store 读写辅助函数 ==========

fn get_string(store: &Store<Wry>, key: &str) -> Option<String> {
    store
        .get(key)
        .and_then(|v| v.as_str().map(|s| s.to_string()))
}

/// 从 settings store 读取字符串值（公开接口，供外部模块使用）。
pub fn get_setting_string(app: &AppHandle, key: &str) -> Option<String> {
    super::settings_store(app)
        .ok()
        .and_then(|store| get_string(&store, key))
}

fn get_bool(store: &Store<Wry>, key: &str, default: bool) -> bool {
    store.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn get_u32(store: &Store<Wry>, key: &str, default: u32) -> u32 {
    store
        .get(key)
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .unwrap_or(default)
}

fn get_i64(store: &Store<Wry>, key: &str, default: i64) -> i64 {
    store.get(key).and_then(|v| v.as_i64()).unwrap_or(default)
}

fn get_u32_in_range(store: &Store<Wry>, key: &str, default: u32, min: u32, max: u32) -> u32 {
    store
        .get(key)
        .and_then(|value| value.as_u64())
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (min..=max).contains(value))
        .unwrap_or(default)
}

fn get_u64_in_range(store: &Store<Wry>, key: &str, default: u64, min: u64, max: u64) -> u64 {
    store
        .get(key)
        .and_then(|v| v.as_u64())
        .filter(|value| (min..=max).contains(value))
        .unwrap_or(default)
}

/// 配置键改名的一次性搬运：把旧键的值迁到新键并删除旧键，保持老用户已落的状态不丢。
/// 新键已存在或旧键都不存在时不做任何写入，因此后续启动直接跳过。
fn migrate_renamed_keys(store: &Arc<Store<Wry>>) {
    const RENAMED: [(&str, &str); 3] = [
        ("features.ai_auto_clothes", keys::CLOTHES_AUTO_SWITCH),
        ("features.ai_auto_effect", keys::EFFECT_AUTO_SWITCH),
        ("log.llm_request_body", keys::LOG_LLM_CALL_LOG),
    ];

    let mut changed = false;
    for (old, new) in RENAMED {
        if store.has(new) {
            continue;
        }
        if let Some(value) = store.get(old) {
            store.set(new.to_string(), value);
            store.delete(old);
            changed = true;
        }
    }

    if changed {
        let _ = store.save();
    }
}

// ========== AppConfig 方法 ==========

impl AppConfig {
    /// 从 settings.json 加载配置，缺失项回退到 `Self::default()`。
    pub fn load(app: &AppHandle) -> Result<Self> {
        let store = app
            .store(super::STORE_FILE)
            .context("Failed to open settings store")?;

        let default = Self::default();

        migrate_renamed_keys(&store);

        Ok(Self {
            llm_output_sec_lang: get_bool(
                &store,
                keys::LLM_OUTPUT_SEC_LANG,
                default.llm_output_sec_lang,
            ),
            consumers: get_u32(&store, keys::CONSUMERS, default.consumers),
            no_emotion_limit_prompt: get_bool(
                &store,
                keys::LLM_NO_EMOTION_LIMIT,
                default.no_emotion_limit_prompt,
            ),
            llm_timeout_secs: get_u64_in_range(
                &store,
                keys::LLM_TIMEOUT_SECS,
                default.llm_timeout_secs,
                MIN_LLM_TIMEOUT_SECS,
                MAX_LLM_TIMEOUT_SECS,
            ),
            auto_compress_image: get_bool(
                &store,
                keys::LLM_AUTO_COMPRESS_IMAGE,
                default.auto_compress_image,
            ),
            prompt_cache_key: get_bool(
                &store,
                keys::LLM_PROMPT_CACHE_KEY,
                default.prompt_cache_key,
            ),
            session_header: get_bool(&store, keys::LLM_SESSION_HEADER, default.session_header),
            enable_translate: get_bool(&store, keys::TRANSLATE_ENABLE, default.enable_translate),
            enable_time_sense: get_bool(&store, keys::ENABLE_TIME_SENSE, default.enable_time_sense),
            clock_use_real_time: get_bool(
                &store,
                keys::CLOCK_USE_REAL_TIME,
                default.clock_use_real_time,
            ),
            clock_fixed: get_bool(&store, keys::CLOCK_FIXED, default.clock_fixed),
            clock_base_ms: get_i64(&store, keys::CLOCK_BASE_MS, default.clock_base_ms),
            clock_anchor_ms: get_i64(&store, keys::CLOCK_ANCHOR_MS, default.clock_anchor_ms),
            enable_emotion_classifier: get_bool(
                &store,
                keys::ENABLE_EMOTION_CLASSIFIER,
                default.enable_emotion_classifier,
            ),
            weather_city: get_string(&store, keys::WEATHER_CITY).unwrap_or_default(),
            weather_first_talk: get_bool(
                &store,
                keys::WEATHER_FIRST_TALK,
                default.weather_first_talk,
            ),
            weather_auto_sync: get_bool(&store, keys::WEATHER_AUTO_SYNC, default.weather_auto_sync),
            clothes_auto_switch: get_bool(
                &store,
                keys::CLOTHES_AUTO_SWITCH,
                default.clothes_auto_switch,
            ),
            effect_auto_switch: get_bool(
                &store,
                keys::EFFECT_AUTO_SWITCH,
                default.effect_auto_switch,
            ),
            use_persistent_memory: get_bool(
                &store,
                keys::USE_PERSISTENT_MEMORY,
                default.use_persistent_memory,
            ),
            memory_rag_enabled: get_bool(
                &store,
                keys::MEMORY_RAG_ENABLED,
                default.memory_rag_enabled,
            ),
            memory_rag_timeout_ms: get_u32_in_range(
                &store,
                keys::MEMORY_RAG_TIMEOUT_MS,
                default.memory_rag_timeout_ms,
                100,
                10000,
            ),
            memory_update_interval: get_u32_in_range(
                &store,
                keys::MEMORY_UPDATE_INTERVAL,
                default.memory_update_interval,
                MIN_MEMORY_UPDATE_INTERVAL,
                MAX_MEMORY_UPDATE_INTERVAL,
            ),
            memory_recent_window: get_u32_in_range(
                &store,
                keys::MEMORY_RECENT_WINDOW,
                default.memory_recent_window,
                0,
                MAX_MEMORY_RECENT_WINDOW,
            ),
            memory_inject_continue_user: get_bool(
                &store,
                keys::MEMORY_INJECT_CONTINUE_USER,
                default.memory_inject_continue_user,
            ),
            memory_short_term_max_chars: get_u32_in_range(
                &store,
                keys::MEMORY_SHORT_TERM_MAX_CHARS,
                default.memory_short_term_max_chars,
                0,
                MAX_MEMORY_SECTION_CHARS,
            ),
            memory_long_term_max_chars: get_u32_in_range(
                &store,
                keys::MEMORY_LONG_TERM_MAX_CHARS,
                default.memory_long_term_max_chars,
                0,
                MAX_MEMORY_SECTION_CHARS,
            ),
            memory_user_info_max_chars: get_u32_in_range(
                &store,
                keys::MEMORY_USER_INFO_MAX_CHARS,
                default.memory_user_info_max_chars,
                0,
                MAX_MEMORY_SECTION_CHARS,
            ),
            memory_promises_max_chars: get_u32_in_range(
                &store,
                keys::MEMORY_PROMISES_MAX_CHARS,
                default.memory_promises_max_chars,
                0,
                MAX_MEMORY_SECTION_CHARS,
            ),
            disable_splash_animation: get_bool(
                &store,
                keys::DISABLE_SPLASH_ANIMATION,
                default.disable_splash_animation,
            ),
            auto_save_enabled: get_bool(&store, keys::AUTO_SAVE_ENABLED, default.auto_save_enabled),
            auto_save_interval_secs: get_u32_in_range(
                &store,
                keys::AUTO_SAVE_INTERVAL_SECS,
                default.auto_save_interval_secs,
                MIN_AUTO_SAVE_INTERVAL_SECS,
                MAX_AUTO_SAVE_INTERVAL_SECS,
            ),
            tts: TtsConfig::from_store(Some(&store)),
        })
    }

    /// 手动优先落锁：用户手动设置了服装/场景/特效时，关闭对应的 AI 自动切换
    /// 开关（写入 settings.json，设置页可见、可重新打开）。
    pub fn lock_auto_switch(app: &AppHandle, key: &str) {
        if let Ok(store) = app.store(super::STORE_FILE) {
            store.set(key.to_string(), serde_json::Value::Bool(false));
            let _ = store.save();
        }
    }
}
