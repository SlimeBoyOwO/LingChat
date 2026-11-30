//! 导演事件工具：参数定义从剧本事件字典生成，执行走唯一入口。
//!
//! 加一个新事件 = 往 DIRECTOR_EVENT_TOOLS 加一个键；参数 Schema、校验、描述全自动跟上。

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::{ScriptContext, create_event};
use crate::ai_service::game_system::script_engine::schema::{EventSpec, FieldKind, build_schema};
use crate::ai_service::game_system::script_engine::utils::media::{MediaType, resolve_script_media};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::game_status_handle;
use crate::ai_service::types::ToolDefinition;

pub const DIRECTOR_EVENT_TOOLS: [&str; 8] = [
    "narration",
    "player",
    "background",
    "background_effect",
    "present_pic",
    "music",
    "sound",
    "ambient",
];

fn asset_media_type(kind: &str) -> Option<MediaType> {
    match kind {
        "background" | "pic" => Some(MediaType::Background),
        "music" => Some(MediaType::Music),
        "sound" => Some(MediaType::Sound),
        "ambient" => Some(MediaType::Ambient),
        _ => None,
    }
}

fn spec_of(type_key: &str) -> Option<EventSpec> {
    build_schema().events.into_iter().find(|e| e.type_key == type_key)
}

/// 从事件字典生成参数 Schema，不手抄第二份字段表。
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
    properties.insert(
        "duration".into(),
        json!({"type": "number", "description": "推进节奏：负数或留空等玩家点击，0 立即继续，正数等 N 秒"}),
    );
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

fn describe(spec: &EventSpec) -> String {
    let keys: Vec<&str> = spec.fields.iter().filter(|f| f.required).map(|f| f.key).collect();
    let required = if keys.is_empty() { String::new() } else { format!("。必填：{}", keys.join("、")) };
    format!(
        "导演事件「{}」（{}）{}。执行后立刻投递给前端播放队列，返回「已投递」不是「已播完」。",
        spec.label, spec.category, required
    )
}

pub struct EventTool {
    type_key: &'static str,
}

impl EventTool {
    pub fn new(type_key: &'static str) -> Self {
        Self { type_key }
    }
}

#[async_trait]
impl Tool for EventTool {
    fn definition(&self) -> ToolDefinition {
        let spec = spec_of(self.type_key).expect("白名单里的事件必须在事件字典里存在");
        ToolDefinition::new(
            format!("director_{}", self.type_key),
            describe(&spec),
            parameters_of(&spec),
        )
    }

    async fn execute(&self, context: &ToolContext, arguments: Value) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        let allowed = gate_allows(&app).await;
        execute_event(self.type_key, &arguments, &app, allowed, None).await
    }
}

/// 闸门：固定剧本运行期间导演不许动手。唯一实现，工具执行与草案投放共用。
pub async fn gate_allows(app: &AppHandle) -> bool {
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

pub async fn execute_event(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
    allowed: bool,
    cancel: Option<&CancellationToken>,
) -> Result<ToolResult, ToolError> {
    let reject = |code: &str, message: String| {
        json!({
            "ok": false,
            "delivered": false,
            "event": type_key,
            "error": { "code": code, "message": message },
        })
    };
    if !DIRECTOR_EVENT_TOOLS.contains(&type_key) {
        return Ok(reject(
            "event_not_available",
            format!("事件类型 {type_key} 不在导演可执行白名单内"),
        ));
    }
    if !allowed {
        return Ok(reject(
            "gate_closed",
            "当前正在运行固定剧本，导演不能改动舞台；等回到自由对话再试".to_string(),
        ));
    }
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Ok(reject("cancelled", "已取消，事件未执行".to_string()));
    }

    let data = validate_event(type_key, arguments, app).await?;
    run_event(type_key, data, app).await
}

/// 第二级校验：未知字段、空必填、枚举、素材存在性。执行器已做类型与必填。
async fn validate_event(type_key: &str, arguments: &Value, app: &AppHandle) -> Result<Value, ToolError> {
    let spec = spec_of(type_key)
        .ok_or_else(|| ToolError::InvalidArguments(format!("未知事件类型 {type_key}")))?;
    let object = arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArguments("参数必须是 JSON object".to_string()))?;

    let known: std::collections::HashSet<&str> =
        spec.fields.iter().map(|f| f.key).chain(["duration"]).collect();
    if let Some(extra) = object.keys().find(|k| !known.contains(k.as_str())) {
        let allowed: Vec<&str> = known.iter().copied().collect();
        return Err(ToolError::InvalidArguments(format!(
            "参数里出现了 {type_key} 不认识的字段 {extra}；允许的字段：{}",
            allowed.join("、")
        )));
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

        // 执行器那层不校验枚举，必须自己兜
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

    match object.get("duration") {
        Some(duration) if !duration.is_number() => {
            return Err(ToolError::InvalidArguments("duration 必须是数字".to_string()));
        },
        Some(duration) => {
            out.insert("duration".into(), duration.clone());
        },
        // 缺 duration 时前端会当「等玩家点击」，导演插播不该卡住界面：
        // 演出类事件给 0 立即继续，说话类事件自己带节奏
        None => {
            out.insert("duration".into(), json!(default_duration(type_key)));
        },
    }
    Ok(Value::Object(out))
}

/// 导演插播的默认节奏：一律立即继续，收尾由投放结束信号统一推进。
fn default_duration(_type_key: &str) -> f64 {
    0.0
}

/// 找不到素材必须报错，不能静默降级成空路径——否则模型以为自己成功了。
async fn ensure_asset_exists(app: &AppHandle, file_path: &str, kind: &str) -> Result<(), ToolError> {
    let Some(media) = asset_media_type(kind) else {
        return Ok(());
    };
    let script_path = {
        let gs = game_status_handle(app).await;
        let guard = gs.lock().await;
        guard.script_status.as_ref().map(|s| s.script_path.clone())
    };
    let found = resolve_script_media(&crate::api::data_dir(), script_path.as_deref(), file_path, media);
    if found.is_some() {
        return Ok(());
    }
    Err(ToolError::InvalidArguments(format!(
        "找不到素材 {file_path}（类别 {kind}），换个真实存在的文件名重试"
    )))
}

/// 分发给剧本事件处理器。ctx 在各锁外构造，避免与事件处理器抢锁。
async fn run_event(type_key: &str, data: Value, app: &AppHandle) -> Result<ToolResult, ToolError> {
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

    // 导演插播不是正片：旁白与台词只上屏，不写进台词表，也就不进角色记忆。
    // 台词表是角色记忆的来源，插播写进去会变成角色眼里的真实历史，与导演的
    // 旁观者定位冲突。执行前记下长度，执行后把新增的台词剪回去。
    let before = game_status.lock().await.line_list.len();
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
    };
    let executed = handler
        .execute(&mut ctx)
        .await
        .map_err(|e| ToolError::Execution(format!("执行 {type_key} 失败: {e}")));
    {
        let mut gs = game_status.lock().await;
        if gs.line_list.len() > before {
            gs.line_list.truncate(before);
        }
    }
    executed?;

    Ok(json!({
        "ok": true,
        "delivered": true,
        "event": type_key,
        // 小剧本的旁白不进角色记忆，落库与记忆两侧都靠这个标记判断来源
        "source": "director",
    }))
}

/// 投放侧复用：自己判定闸门，避免调用方各写一遍。
pub async fn execute_for_draft(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
    cancel: Option<&CancellationToken>,
) -> Result<ToolResult, ToolError> {
    let allowed = gate_allows(app).await;
    execute_event(type_key, arguments, app, allowed, cancel).await
}
