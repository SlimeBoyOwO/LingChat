//! Settings / LLM provider management Tauri commands.
//!
//! 这些命令原本位于 `config/mod.rs`，重构后移至 `api/` 层，
//! 遵循项目其他 API 模块的约定（command 在 api/，业务逻辑在 config/）。

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value as JsonValue;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::AppState;
use crate::ai_service::god_agent::capabilities::affection::AffectionConfig;
use crate::ai_service::god_agent::config::{GodAgentConfig, GodTier, resolve_god_agent_provider};
use crate::ai_service::god_agent::director::config::{
    MAX_DIRECTOR_TOOL_ROUNDS, MIN_DIRECTOR_TOOL_ROUNDS,
};
use crate::ai_service::llm::LlmModelInfo;
use crate::ai_service::llm::codex::model_config::{load_client_versions, set_client_version};
use crate::ai_service::llm::codex::normalize_client_version;
use crate::ai_service::llm::error::LlmErrorPayload;
use crate::ai_service::llm::provider_config::{
    LlmProviderConfig, LlmRoleAssignment, build_llm_client_from_provider,
    build_llm_client_with_catalog_version, load_providers, load_role_assignment,
    resolve_chat_provider, resolve_translate_provider, save_providers, save_role_assignment,
};
use crate::config::app_config::{
    MAX_AUTO_SAVE_INTERVAL_SECS, MAX_LLM_TIMEOUT_SECS, MAX_MEMORY_RECENT_WINDOW,
    MAX_MEMORY_SECTION_CHARS, MAX_MEMORY_UPDATE_INTERVAL, MIN_AUTO_SAVE_INTERVAL_SECS,
    MIN_LLM_TIMEOUT_SECS, MIN_MEMORY_UPDATE_INTERVAL,
};
use crate::config::proactive::{MAX_EXPECTED_INTERVAL_MINUTES, MIN_EXPECTED_INTERVAL_MINUTES};
use crate::config::{self, ConfigSetting, ConfigTree, keys};

// ========== Settings CRUD ==========

fn validate_u32_setting(
    values: &BTreeMap<String, String>,
    key: &str,
    label: &str,
    min: u32,
    max: u32,
) -> Result<(), String> {
    let Some(raw) = values.get(key) else {
        return Ok(());
    };
    let value = raw
        .parse::<u64>()
        .ok()
        .and_then(|number| u32::try_from(number).ok())
        .ok_or_else(|| format!("{label} 必须是 0–{max} 范围内的整数"))?;
    if !(min..=max).contains(&value) {
        return Err(format!("{label} 必须在 {min}–{max} 之间"));
    }
    Ok(())
}

#[tauri::command]
pub fn get_settings_tree(app: AppHandle) -> ConfigTree {
    config::build_config_tree(&app)
}

// 钦灵：TODO，这里的逻辑不应该放在API模块中
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    values: BTreeMap<String, String>,
) -> Result<String, String> {
    if let Some(value) = values.get(keys::LLM_TIMEOUT_SECS) {
        let timeout_secs = value
            .parse::<u64>()
            .map_err(|_| "LLM 请求空闲超时必须是整数".to_string())?;
        if !(MIN_LLM_TIMEOUT_SECS..=MAX_LLM_TIMEOUT_SECS).contains(&timeout_secs) {
            return Err(format!(
                "LLM 请求空闲超时必须在 {MIN_LLM_TIMEOUT_SECS}–{MAX_LLM_TIMEOUT_SECS} 秒之间"
            ));
        }
    }

    if let Some(raw) = values.get(keys::PROACTIVE_EXPECTED_INTERVAL_MINUTES) {
        let minutes = raw
            .parse::<f64>()
            .map_err(|_| "主动对话期望间隔必须是数字".to_string())?;
        if !(MIN_EXPECTED_INTERVAL_MINUTES..=MAX_EXPECTED_INTERVAL_MINUTES).contains(&minutes) {
            return Err(format!(
                "主动对话期望间隔必须在 {MIN_EXPECTED_INTERVAL_MINUTES}–{MAX_EXPECTED_INTERVAL_MINUTES} 分钟之间"
            ));
        }
    }

    validate_u32_setting(
        &values,
        keys::MEMORY_UPDATE_INTERVAL,
        "记忆压缩触发条数",
        MIN_MEMORY_UPDATE_INTERVAL,
        MAX_MEMORY_UPDATE_INTERVAL,
    )?;
    validate_u32_setting(
        &values,
        keys::AUTO_SAVE_INTERVAL_SECS,
        "自动存档间隔",
        MIN_AUTO_SAVE_INTERVAL_SECS,
        MAX_AUTO_SAVE_INTERVAL_SECS,
    )?;
    validate_u32_setting(
        &values,
        keys::MEMORY_RECENT_WINDOW,
        "记忆最近窗口",
        0,
        MAX_MEMORY_RECENT_WINDOW,
    )?;
    validate_u32_setting(
        &values,
        keys::GOD_AGENT_DIRECTOR_TOOL_ROUNDS,
        "导演工具调用轮数上限",
        MIN_DIRECTOR_TOOL_ROUNDS,
        MAX_DIRECTOR_TOOL_ROUNDS,
    )?;
    for (key, label) in [
        (keys::MEMORY_SHORT_TERM_MAX_CHARS, "短期记忆长度上限"),
        (keys::MEMORY_LONG_TERM_MAX_CHARS, "长期记忆长度上限"),
        (keys::MEMORY_USER_INFO_MAX_CHARS, "用户信息长度上限"),
        (keys::MEMORY_PROMISES_MAX_CHARS, "约定长度上限"),
    ] {
        validate_u32_setting(&values, key, label, 0, MAX_MEMORY_SECTION_CHARS)?;
    }

    let memory_settings_changed = values.keys().any(|key| {
        matches!(
            key.as_str(),
            keys::USE_PERSISTENT_MEMORY
                | keys::MEMORY_UPDATE_INTERVAL
                | keys::MEMORY_RECENT_WINDOW
                | keys::MEMORY_INJECT_CONTINUE_USER
                | keys::MEMORY_SHORT_TERM_MAX_CHARS
                | keys::MEMORY_LONG_TERM_MAX_CHARS
                | keys::MEMORY_USER_INFO_MAX_CHARS
                | keys::MEMORY_PROMISES_MAX_CHARS
        )
    });

    let god_agent_settings_changed = values
        .keys()
        .any(|key| matches!(key.as_str(), keys::GOD_AGENT_RECENT_WINDOW));
    let affection_settings_changed = values.keys().any(|key| {
        matches!(
            key.as_str(),
            keys::AFFECTION_ENABLED | keys::GOD_AGENT_AFFECTION_EVAL_INTERVAL
        )
    });

    let store = config::settings_store(&app).map_err(|e| e.to_string())?;

    for (key, value) in &values {
        let json_value = if value == "true" {
            JsonValue::Bool(true)
        } else if value == "false" {
            JsonValue::Bool(false)
        } else if let Ok(n) = value.parse::<i64>() {
            JsonValue::Number(n.into())
        } else if let Ok(n) = value.parse::<f64>() {
            if let Some(f) = serde_json::Number::from_f64(n) {
                JsonValue::Number(f)
            } else {
                JsonValue::String(value.clone())
            }
        } else {
            JsonValue::String(value.clone())
        };
        store.set(key.clone(), json_value);
    }

    store.save().map_err(|e| e.to_string())?;

    if god_agent_settings_changed {
        // 热更新运行中的上帝 Agent 配置，无需重启
        if let Some(god) = &state.god_agent {
            god.update_config(GodAgentConfig::load(&app));
        }
    }
    if affection_settings_changed {
        // 通知前端刷新好感度面板的挂载状态（FreeModeTools 据此显隐面板）
        use tauri::Emitter;
        let _ = app.emit(
            "affection:enabled-changed",
            AffectionConfig::load(&app).enabled,
        );
    }

    if values
        .get(keys::ENABLE_PROACTIVE_SYSTEM)
        .map(String::as_str)
        == Some("true")
    {
        crate::achievements::spawn_unlock(&app, "first_proactive");
    }

    if memory_settings_changed {
        // 配置已落盘，热更新到运行中的角色管理器，无需重启
        let config = crate::config::app_config::AppConfig::load(&app).unwrap_or_default();
        let service = state.ai_service.lock().await;
        let mut gs = service.game_status.lock().await;
        gs.role_manager.apply_memory_settings(
            config.use_persistent_memory,
            config.memory_update_interval,
            config.memory_recent_window,
            crate::ai_service::game_system::memory::persistent::MemorySectionLimits {
                short_term: config.memory_short_term_max_chars as usize,
                long_term: config.memory_long_term_max_chars as usize,
                user_info: config.memory_user_info_max_chars as usize,
                promises: config.memory_promises_max_chars as usize,
            },
            config.memory_inject_continue_user,
        );
    }

    Ok("配置已成功保存并已生效！".to_string())
}

#[tauri::command]
pub fn get_setting_by_key(app: AppHandle, key: String) -> Result<ConfigSetting, String> {
    let tree = config::build_config_tree(&app);
    for category in tree.values() {
        for sub in category.subcategories.values() {
            for setting in &sub.settings {
                if setting.key == key {
                    return Ok(setting.clone());
                }
            }
        }
    }
    Err(format!("Key '{}' not found", key))
}

#[tauri::command]
pub fn select_file(app: AppHandle) -> Result<Option<String>, String> {
    let file = app.dialog().file().blocking_pick_file();
    Ok(file.map(|f| f.to_string()))
}

// ========== LLM Multi-Provider Management ==========

#[derive(serde::Serialize)]
pub struct GodAgentThinking {
    pub basic: bool,
    pub medium: bool,
    pub advanced: bool,
}

#[derive(serde::Serialize)]
pub struct LlmProvidersResponse {
    pub providers: Vec<LlmProviderConfig>,
    #[serde(flatten)]
    pub roles: LlmRoleAssignment,
    pub god_agent_thinking: GodAgentThinking,
    pub codex_client_versions: BTreeMap<String, String>,
}

#[tauri::command]
pub fn list_llm_providers(app: AppHandle) -> LlmProvidersResponse {
    let providers = load_providers(&app);
    let assignment = load_role_assignment(&app);
    let codex_client_versions = config::settings_store(&app)
        .map(|store| load_client_versions(&store))
        .unwrap_or_default();
    LlmProvidersResponse {
        providers,
        roles: assignment,
        god_agent_thinking: GodAgentThinking {
            basic: GodTier::Basic.thinking(&app),
            medium: GodTier::Medium.thinking(&app),
            advanced: GodTier::Advanced.thinking(&app),
        },
        codex_client_versions,
    }
}

#[tauri::command]
pub fn save_llm_provider(
    app: AppHandle,
    provider: LlmProviderConfig,
    codex_client_version: Option<String>,
) -> Result<(), String> {
    let store = config::settings_store(&app).map_err(|e| e.to_string())?;
    let mut providers = load_providers(&app);

    let id = if provider.id.is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        provider.id.clone()
    };

    let mut updated = provider;
    updated.id = id.clone();
    if updated.provider.eq_ignore_ascii_case("codex") {
        if let Some(version) = codex_client_version.as_deref() {
            let version =
                normalize_client_version(Some(version)).map_err(|error| error.to_string())?;
            set_client_version(&store, &id, version);
        }
    } else {
        set_client_version(&store, &id, None);
    }

    if let Some(pos) = providers.iter().position(|p| p.id == id) {
        providers[pos] = updated;
    } else {
        providers.push(updated);
    }

    save_providers(&store, &providers).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_llm_provider(app: AppHandle, id: String) -> Result<(), String> {
    let store = config::settings_store(&app).map_err(|e| e.to_string())?;
    let mut providers = load_providers(&app);
    providers.retain(|p| p.id != id);
    set_client_version(&store, &id, None);
    save_providers(&store, &providers).map_err(|e| e.to_string())?;

    let mut assignment = load_role_assignment(&app);
    if assignment.clear_llm_provider(&id) {
        save_role_assignment(&app, &assignment).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub fn set_llm_role(
    app: AppHandle,
    role: String,
    provider_id: Option<String>,
) -> Result<(), String> {
    if let Some(ref pid) = provider_id {
        if !load_providers(&app).iter().any(|p| p.id == *pid) {
            return Err(format!("Provider '{pid}' not found"));
        }
    }

    let mut assignment = load_role_assignment(&app);
    let slot = match role.as_str() {
        "chat" => &mut assignment.chat_provider_id,
        "translate" => &mut assignment.translate_provider_id,
        "god_agent" => &mut assignment.god_agent_provider_id,
        "god_agent_basic" => &mut assignment.god_agent_basic_provider_id,
        "god_agent_medium" => &mut assignment.god_agent_medium_provider_id,
        "vision" => &mut assignment.vision_provider_id,
        "audio" => &mut assignment.audio_provider_id,
        other => return Err(format!("Invalid role: {other}")),
    };
    *slot = provider_id;
    save_role_assignment(&app, &assignment).map_err(|e| e.to_string())?;
    // 视觉与音频识别模型都配置好时解锁「兽耳激活」
    if assignment.vision_provider_id.is_some() && assignment.audio_provider_id.is_some() {
        crate::achievements::spawn_unlock(&app, "media_models_ready");
    }
    Ok(())
}

/// 设置上帝 Agent 某一档位的深度思考开关（`tier` 为 basic / medium / advanced），需随后调用 switch_llm 生效。
#[tauri::command]
pub fn set_god_agent_thinking(app: AppHandle, tier: String, enabled: bool) -> Result<(), String> {
    let tier = GodTier::parse(&tier).ok_or_else(|| format!("Invalid tier: {tier}"))?;
    let store = config::settings_store(&app).map_err(|e| e.to_string())?;
    store.set(
        tier.thinking_key().to_string(),
        serde_json::Value::Bool(enabled),
    );
    store.save().map_err(|e| e.to_string())
}

/// 热切换 LLM：无需重启即可生效的模型/提供商切换。
/// 重建聊天主 LLM、翻译 LLM、三档上帝 Agent LLM、记忆压缩 LLM 槽位。
#[tauri::command]
pub async fn switch_llm(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    // 1. 重建聊天主 LLM 槽位
    let new_chat = resolve_chat_provider(&app)
        .and_then(|p| build_llm_client_from_provider(&app, &p))
        .map(Arc::new);

    {
        let mut guard = state.chat.llm.write().await;
        *guard = new_chat.clone();
        tracing::info!("[switch_llm] 聊天 LLM 槽位已热切换");
    }

    // 2. 重建翻译 LLM 槽位
    let new_translate = resolve_translate_provider(&app)
        .and_then(|p| build_llm_client_from_provider(&app, &p))
        .map(Arc::new);

    {
        let slot = state.chat.translator.slot();
        let mut guard = slot.write().await;
        *guard = new_translate;
        tracing::info!("[switch_llm] 翻译 LLM 槽位已热切换");
    }

    // 3. 重建三档上帝 Agent LLM 槽位
    let mut new_medium = None;
    for tier in GodTier::ALL {
        let client = resolve_god_agent_provider(&app, tier).map(Arc::new);
        if tier == GodTier::Medium {
            new_medium = client.clone();
        }
        if let Some(ref god) = state.god_agent {
            *god.slot(tier).write().await = client;
        }
    }
    tracing::info!("[switch_llm] 上帝Agent LLM 槽位已热切换");

    if new_chat.is_some() {
        crate::achievements::unlock_by_id(&app, "soul_loaded").await;
    }

    // 4. 重建记忆压缩 LLM 槽位：跟随中级上帝 Agent，未解析到模型时回退聊天主模型
    {
        let mut guard = state.memory_llm.write().await;
        *guard = new_medium.or(new_chat);
        tracing::info!("[switch_llm] 记忆压缩 LLM 槽位已热切换");
    }

    Ok(())
}

#[tauri::command]
pub async fn test_llm_provider(
    app: AppHandle,
    provider: LlmProviderConfig,
    message: String,
) -> Result<String, LlmErrorPayload> {
    let Some(client) = build_llm_client_from_provider(&app, &provider) else {
        return Err(LlmErrorPayload::new(
            "invalid_config",
            "无法创建 LLM 客户端：请检查 API Key 和模型名称",
        ));
    };

    let messages = vec![
        crate::ai_service::types::LlmMessage::system(
            "你是一个有帮助的AI助手。请简洁地回答用户的问题。",
        ),
        crate::ai_service::types::LlmMessage::user(&message),
    ];

    client.complete(&messages).await.map_err(|e| {
        let info = crate::ai_service::llm::error::classify_llm_error(&e);
        tracing::error!(
            error_code = info.code,
            "LLM 测试请求失败: {}",
            format!("{e:#}")
        );
        info.into()
    })
}

#[tauri::command]
pub async fn list_llm_models(
    app: AppHandle,
    provider: LlmProviderConfig,
    codex_client_version: Option<String>,
) -> Result<Vec<LlmModelInfo>, LlmErrorPayload> {
    let Some(client) = build_llm_client_with_catalog_version(&app, &provider, codex_client_version)
    else {
        return Err(LlmErrorPayload::new(
            "invalid_config",
            "无法创建 LLM 客户端，请检查模型名称（API Key 可为空）",
        ));
    };

    client.list_models().await.map_err(|e| {
        let info = crate::ai_service::llm::error::classify_llm_error(&e);
        tracing::error!(
            error_code = info.code,
            "LLM 拉取模型失败: {}",
            format!("{e:#}")
        );
        info.into()
    })
}

/// 设置「HDR 模式」开关（仅 Windows）。
///
/// 持久化到 settings.json 的 `display.hdr_mode_enabled`，下次启动时由
/// `app::platform::apply_webview2_browser_args` 读取，决定是否强制 WebView2 色彩配置：
/// - 开启 → 不强制（WebView2 自动色彩管理，正确适配 HDR）
/// - 关闭 → 强制 `--force-color-profile=scrgb-linear`（现状）
#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_hdr_mode(app: AppHandle, enabled: bool) -> Result<(), String> {
    let store = crate::config::settings_store(&app).map_err(|e| e.to_string())?;
    store.set(
        crate::config::keys::HDR_MODE_ENABLED.to_string(),
        serde_json::Value::Bool(enabled),
    );
    store.save().map_err(|e| e.to_string())?;
    Ok(())
}

/// 设置「强制独显」开关（仅 Windows）。
///
/// 持久化到 settings.json 的 `display.force_high_performance_gpu`，下次启动时由
/// 平台适配层读取，决定是否给 WebView2 传入 `--force-high-performance-gpu`。
#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_force_high_performance_gpu(app: AppHandle, enabled: bool) -> Result<(), String> {
    let store = crate::config::settings_store(&app).map_err(|e| e.to_string())?;
    store.set(
        crate::config::keys::FORCE_HIGH_PERFORMANCE_GPU.to_string(),
        serde_json::Value::Bool(enabled),
    );
    store.save().map_err(|e| e.to_string())?;
    Ok(())
}

// ========== 游戏虚拟时钟 ==========

/// 前端下发的时钟更新；缺省字段表示不改。
#[derive(serde::Deserialize)]
pub struct GameClockPatch {
    pub time_sense_enabled: Option<bool>,
    pub use_real_time: Option<bool>,
    pub fixed: Option<bool>,
    /// 新基准时刻（epoch 毫秒），后端收到时同步刷新流逝锚点。
    pub base_ms: Option<i64>,
}

fn clock_to_json(s: &crate::ai_service::message_system::game_clock::ClockState) -> JsonValue {
    serde_json::json!({
        "time_sense_enabled": s.time_sense_enabled,
        "use_real_time": s.use_real_time,
        "fixed": s.fixed,
        "base_ms": s.base_ms,
        "anchor_ms": s.anchor_ms,
    })
}

#[tauri::command]
pub fn get_game_clock(state: tauri::State<'_, AppState>) -> JsonValue {
    clock_to_json(&state.game_clock.state())
}

#[tauri::command]
pub fn set_game_clock(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    patch: GameClockPatch,
) -> Result<JsonValue, String> {
    use crate::ai_service::message_system::game_clock::ClockPatch;
    let before = state.game_clock.state();
    let next = state.game_clock.update(ClockPatch {
        time_sense_enabled: patch.time_sense_enabled,
        use_real_time: patch.use_real_time,
        fixed: patch.fixed,
        base_ms: patch.base_ms,
    });
    // 只有实际改动才触发下一条消息的强制提醒；重复开关窗口不会累加。
    let changed = before.time_sense_enabled != next.time_sense_enabled
        || before.use_real_time != next.use_real_time
        || before.fixed != next.fixed
        || before.base_ms != next.base_ms;
    if changed {
        state.game_clock.force_next_reminder();
    }
    let store = crate::config::settings_store(&app).map_err(|e| e.to_string())?;
    store.set(
        keys::ENABLE_TIME_SENSE.to_string(),
        JsonValue::Bool(next.time_sense_enabled),
    );
    store.set(
        keys::CLOCK_USE_REAL_TIME.to_string(),
        JsonValue::Bool(next.use_real_time),
    );
    store.set(keys::CLOCK_FIXED.to_string(), JsonValue::Bool(next.fixed));
    store.set(
        keys::CLOCK_BASE_MS.to_string(),
        JsonValue::Number(next.base_ms.into()),
    );
    store.set(
        keys::CLOCK_ANCHOR_MS.to_string(),
        JsonValue::Number(next.anchor_ms.into()),
    );
    store.save().map_err(|e| e.to_string())?;
    Ok(clock_to_json(&next))
}
