//! 导演事件工具定义与执行。

use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::{ScriptContext, create_event};
use crate::ai_service::game_system::script_engine::schema::{EventSpec, FieldKind, build_schema};
use crate::ai_service::game_system::script_engine::utils::media::{
    MediaType, resolve_script_media,
};
use crate::ai_service::tools::executor::{ToolError, ToolResult};
use crate::ai_service::tools::game_status_handle;
use crate::ai_service::types::ToolDefinition;

pub const DIRECTOR_EVENT_TOOLS: [&str; 12] = [
    "characters",
    "dialogue",
    "choices",
    "narration",
    "background_narration",
    "player",
    "background",
    "background_effect",
    "present_pic",
    "music",
    "sound",
    "ambient",
];

pub fn is_environment_event(type_key: &str) -> bool {
    matches!(
        type_key,
        "background" | "background_effect" | "music" | "sound" | "ambient"
    )
}

fn asset_media_type(kind: &str) -> Option<MediaType> {
    match kind {
        "background" => Some(MediaType::Background),
        "pic" => Some(MediaType::Pic),
        "music" => Some(MediaType::Music),
        "sound" => Some(MediaType::Sound),
        "ambient" => Some(MediaType::Ambient),
        _ => None,
    }
}

fn spec_of(type_key: &str) -> Option<EventSpec> {
    build_schema()
        .events
        .into_iter()
        .find(|e| e.type_key == type_key)
}

/// 从剧本事件字典生成工具参数。
fn parameters_of(spec: &EventSpec) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in &spec.fields {
        let mut property = Map::new();
        property.insert(
            "type".into(),
            json!(match field.kind {
                FieldKind::Number => "number",
                FieldKind::Bool => "boolean",
                _ => "string",
            }),
        );
        if !field.label.is_empty() {
            property.insert("description".into(), json!(field.label));
        }
        if !field.options.is_empty() {
            property.insert("enum".into(), json!(field.options));
        }
        properties.insert(field.key.to_string(), Value::Object(property));
        if field.required {
            required.push(json!(field.key));
        }
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

pub(super) fn event_definition(key: &str) -> ToolDefinition {
    if let Some((description, parameters)) = super::chat_events::definition(key) {
        return ToolDefinition::new(format!("director_{key}"), description, parameters);
    }
    let spec = spec_of(key).expect("导演事件必须有参数定义");
    let description = match key {
        "player" => "按玩家明确要求代写玩家台词。",
        "narration" => "播放上屏旁白并写入角色上下文。",
        "background" => "更换持续显示的背景。",
        "background_effect" => "改变天气或氛围特效，可清除。",
        "present_pic" => "展示插图，传入 none 可清除。",
        "music" => "更换持续播放的背景音乐，传入 none 可停止。",
        "sound" => "播放一次音效。",
        "ambient" => "添加持续环境音，或停止全部环境音。",
        _ => spec.label,
    };
    ToolDefinition::new(format!("director_{key}"), description, parameters_of(&spec))
}

/// 检查当前会话是否允许导演操作舞台。
pub async fn gate_allows(app: &AppHandle) -> bool {
    if app
        .state::<AppState>()
        .pending_preview_restore
        .lock()
        .await
        .is_some()
    {
        return false;
    }
    let is_running = {
        let state = app.state::<AppState>();
        let service = state.ai_service.lock().await;
        service.script_manager.is_running.clone()
    };
    if is_running.load(std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    let gs = game_status_handle(app).await;
    let free = gs.lock().await.script_status.is_none();
    free
}

pub(super) async fn execute_event(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
    allowed: bool,
    cancel: Option<&CancellationToken>,
    stage_id: Option<&str>,
) -> Result<ToolResult, ToolError> {
    let reject = |code: &str, message: String| {
        json!({
            "ok": false,
            "delivered": false,
            "event": type_key,
            "error": { "code": code, "message": message },
        })
    };
    if !allowed || !gate_allows(app).await {
        return Ok(reject(
            "gate_closed",
            "当前正在运行固定剧本或编辑器试玩，导演不能改动舞台".to_string(),
        ));
    }
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Ok(reject("cancelled", "已取消，事件未执行".to_string()));
    }
    if !app
        .state::<AppState>()
        .god_agent
        .as_ref()
        .is_some_and(|core| core.director.playback.is_active())
    {
        return Ok(reject(
            "stage_not_ready",
            "主窗口尚未确认可以插播".to_string(),
        ));
    }

    if super::chat_events::definition(type_key).is_some() {
        let id = stage_id.ok_or_else(|| ToolError::Execution("事件缺少舞台凭据".to_string()))?;
        return super::chat_events::execute(type_key, arguments, app, id, cancel).await;
    }
    let data = match validate_event(type_key, arguments, app).await {
        Ok(data) => data,
        Err(error) => return Ok(reject("invalid_arguments", error.to_string())),
    };
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Ok(reject("cancelled", "已取消，事件未执行".to_string()));
    }
    run_event(type_key, data, app, stage_id).await
}

/// 校验舞台事件参数与素材路径。
pub(super) async fn precheck(key: &str, args: &Value, app: &AppHandle) -> Result<(), ToolError> {
    if let Some((_, schema)) = super::chat_events::definition(key) {
        crate::ai_service::tools::executor::validate_value(key, &schema, args)
            .map_err(ToolError::InvalidArguments)?;
        super::chat_events::precheck(key, args)?;
        super::chat_events::check_role_assets(key, args, app).await.map(|_| ())
    } else {
        validate_event(key, args, app).await.map(|_| ())
    }
}

async fn validate_event(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
) -> Result<Value, ToolError> {
    let spec = spec_of(type_key)
        .ok_or_else(|| ToolError::InvalidArguments(format!("未知事件类型 {type_key}")))?;
    crate::ai_service::tools::executor::validate_value(type_key, &parameters_of(&spec), arguments)
        .map_err(ToolError::InvalidArguments)?;
    let object = arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArguments("参数必须是 JSON object".to_string()))?;
    if type_key == "ambient"
        && object.get("stop").and_then(Value::as_bool) != Some(true)
        && object
            .get("ambientPath")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(ToolError::InvalidArguments(
            "播放环境音需要 ambientPath；停止全部轨道请传 stop=true".to_string(),
        ));
    }

    let mut out = Map::new();
    out.insert("type".into(), json!(type_key));

    for field in &spec.fields {
        let value = object.get(field.key);
        // 引擎用 none 表示「清空该轨」，这种写法对必填字段也合法
        let clearing = value
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("none"));
        if field.required && !clearing {
            match value {
                None => {
                    return Err(ToolError::InvalidArguments(format!(
                        "{type_key} 缺少必填字段 {}（{}）",
                        field.key, field.label
                    )));
                },
                Some(Value::String(s)) if s.trim().is_empty() => {
                    return Err(ToolError::InvalidArguments(format!(
                        "{type_key} 的必填字段 {} 不能是空串",
                        field.key
                    )));
                },
                _ => {},
            }
        }
        let Some(value) = value else { continue };

        if let Some(text) = value.as_str()
            && !field.options.is_empty()
            && !field.options.iter().any(|o| o == text)
        {
            return Err(ToolError::InvalidArguments(format!(
                "{type_key} 的 {} 只接受：{}；收到 {text}",
                field.key,
                field.options.join(" / ")
            )));
        }
        if let Some(kind) = field.asset_kind
            && let Some(text) = value.as_str()
            && !text.trim().is_empty()
            && !text.eq_ignore_ascii_case("none")
        {
            ensure_asset_exists(app, text, kind).await?;
        }
        out.insert(field.key.to_string(), value.clone());
    }

    let duration = if matches!(type_key, "narration" | "player") {
        let len = object
            .values()
            .find_map(Value::as_str)
            .unwrap_or_default()
            .chars()
            .count();
        (len as f64 / 8.0).clamp(1.5, 8.0)
    } else {
        0.0
    };
    out.insert("duration".into(), json!(duration));
    Ok(Value::Object(out))
}

async fn ensure_asset_exists(
    app: &AppHandle,
    file_path: &str,
    kind: &str,
) -> Result<(), ToolError> {
    if std::path::Path::new(file_path).is_absolute()
        || file_path.contains(':')
        || file_path.split(['/', '\\']).any(|p| p == "..")
    {
        return Err(ToolError::InvalidArguments(
            "素材必须使用目录内的相对文件名".to_string(),
        ));
    }
    let Some(media) = asset_media_type(kind) else {
        return Ok(());
    };
    let script_path = {
        let gs = game_status_handle(app).await;
        let guard = gs.lock().await;
        guard.script_status.as_ref().map(|s| s.script_path.clone())
    };
    let found = resolve_script_media(
        &crate::api::data_dir(),
        script_path.as_deref(),
        file_path,
        media,
    );
    if found.is_some_and(|path| std::path::Path::new(&path).is_file()) {
        return Ok(());
    }
    Err(ToolError::InvalidArguments(format!(
        "找不到素材 {file_path}（类别 {kind}），换个真实存在的文件名重试"
    )))
}

/// 在释放服务锁后执行剧本事件。
async fn run_event(
    type_key: &str,
    data: Value,
    app: &AppHandle,
    immediate_environment: Option<&str>,
) -> Result<ToolResult, ToolError> {
    let state = app.state::<AppState>();
    let (game_status, db, data_dir, config, channels, llm) = {
        let service = state.ai_service.lock().await;
        let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm).await;
        (
            service.game_status.clone(),
            service.db.clone(),
            service.data_dir.clone(),
            service.config.clone(),
            state.script_channels.clone(),
            llm,
        )
    };

    let mut handler = create_event(type_key, data)
        .ok_or_else(|| ToolError::Execution(format!("事件处理器未注册: {type_key}")))?;
    let mut ctx = ScriptContext {
        db: &db,
        data_dir: &data_dir,
        app,
        game_status: game_status.clone(),
        config: &config,
        llm: llm.as_ref(),
        channels,
        is_preview: false,
        immediate_environment,
    };
    if let Err(error) = handler.execute(&mut ctx).await {
        return Ok(json!({
            "ok": false, "delivered": null, "event": type_key,
            "error": { "code": "execution_uncertain", "message": format!("执行 {type_key} 失败，可能已有部分效果，请勿重复投放：{error}") },
        }));
    }

    Ok(json!({
        "ok": true,
        "delivered": true,
        "event": type_key,
        "source": "director",
    }))
}
