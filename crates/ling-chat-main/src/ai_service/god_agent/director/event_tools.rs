//! 导演事件工具：参数定义从剧本事件字典生成，执行走唯一入口。

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::{ScriptContext, create_event};
use crate::ai_service::game_system::script_engine::schema::{EventSpec, FieldKind, build_schema};
use crate::ai_service::game_system::script_engine::utils::media::{
    MediaType, resolve_script_media,
};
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

/// 从事件字典生成工具参数 Schema。
pub(crate) fn parameters_of(spec: &EventSpec) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in &spec.fields {
        let mut property = Map::new();
        property.insert(
            "type".into(),
            json!(match field.kind {
                FieldKind::Number => "number",
                FieldKind::Bool => "boolean",
                FieldKind::BranchOptions | FieldKind::ChoiceOptions | FieldKind::VarOptions =>
                    "array",
                _ => "string",
            }),
        );
        if matches!(field.kind, FieldKind::BranchOptions) {
            property.insert(
                "items".into(),
                json!({
                    "type": "object", "required": ["next"],
                    "properties": {
                        "next": {"type": "string", "description": "目标章节键，end 表示结束。"},
                        "name": {"type": "string", "description": "供 AI 判断使用的分支描述；ai_judged 时必填且非空。"},
                        "condition": {"type": "string", "description": "branching 时按顺序判断的变量条件；留空不附加条件。"},
                        "default": {"type": "boolean", "description": "没有条件命中时的兜底分支，默认 false。"}
                    },
                    "additionalProperties": false
                }),
            );
        }
        if matches!(field.kind, FieldKind::ChoiceOptions | FieldKind::VarOptions) {
            let actions: Vec<_> = build_schema()
                .action_types
                .into_iter()
                .filter(|action| action.allowed_in.contains(&spec.type_key))
                .map(|action| action.type_key)
                .collect();
            let mut fields = json!({
                "condition": {"type": "string", "description": "可选变量条件；变量、变量 == 值或变量 != 值。条件不满足时不执行该组动作，玩家选项会锁定。"},
                "actions": {"type": "array", "description": "选项命中后顺序执行的动作；set_variable 的每组必须提供非空动作列表。", "items": {
                    "type": "object", "required": ["type", "content"],
                    "properties": {
                        "type": {"type": "string", "enum": actions},
                        "content": {"type": "string", "description": "动作内容；set_var 填变量表达式，例如 topic = quiet、count += 1；add_line 填玩家台词。"}
                    },
                    "additionalProperties": false
                }}
            });
            if matches!(field.kind, FieldKind::ChoiceOptions) {
                fields["text"] = json!({"type": "string", "description": "玩家看到并选择的文案，不能重复；允许自由输入时，最后一项可省略文案作为兜底。"});
                fields["lock_hint"] = json!({"type": "string", "description": "选项因条件不满足而锁定时显示的原因。"});
            }
            property.insert(
                "items".into(),
                json!({
                    "type": "object", "properties": fields, "additionalProperties": false
                }),
            );
        }
        let description = [
            Some(field.label),
            field.hint,
            field.default_desc,
            field.placeholder,
        ]
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("；");
        property.insert("description".into(), json!(description));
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
        json!({"type": "number", "description": "推进节奏：负数等点击，0 立即继续，正数等 N 秒（最多 60 秒）。留空时文字等点击，其他事件立即继续"}),
    );
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

fn describe(spec: &EventSpec) -> String {
    let keys: Vec<&str> = spec
        .fields
        .iter()
        .filter(|f| f.required)
        .map(|f| f.key)
        .collect();
    let required = if keys.is_empty() {
        String::new()
    } else {
        format!("。必填：{}", keys.join("、"))
    };
    format!(
        "导演事件「{}」（{}）{}。结果 delivered 表示已投递，played 表示主窗口已播放。已投递事件不要重复执行。",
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
    fn timeout_hint(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(60))
    }
    fn definition(&self) -> ToolDefinition {
        let spec = spec_of(self.type_key).expect("白名单里的事件必须在事件字典里存在");
        ToolDefinition::new(
            format!("director_{}", self.type_key),
            describe(&spec),
            parameters_of(&spec),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        let allowed = gate_allows(&app).await;
        execute_event(self.type_key, &arguments, &app, allowed, None, None).await
    }
}

/// 闸门：固定剧本运行期间导演不许动手。唯一实现，工具执行与草案投放共用。
pub async fn gate_allows(app: &AppHandle) -> bool {
    stage_gate_allows(app, false).await
}

pub async fn environment_gate_allows(app: &AppHandle) -> bool {
    stage_gate_allows(app, true).await
}

async fn stage_gate_allows(app: &AppHandle, environment: bool) -> bool {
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
    let gs = game_status_handle(app).await;
    let gs = gs.lock().await;
    if environment
        && gs
            .script_status
            .as_ref()
            .is_some_and(crate::ai_service::god_agent::auto_story::play::is_automatic)
    {
        return true;
    }
    !is_running.load(std::sync::atomic::Ordering::SeqCst) && gs.script_status.is_none()
}

pub async fn execute_event(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
    allowed: bool,
    cancel: Option<&CancellationToken>,
    immediate_environment: Option<&str>,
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
    let gate = if is_environment_event(type_key) {
        environment_gate_allows(app).await
    } else {
        gate_allows(app).await
    };
    if !allowed || !gate {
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
        .is_some_and(|core| {
            immediate_environment.map_or_else(
                || core.director.playback.is_active(),
                |id| core.director.playback.contains(id),
            )
        })
    {
        return Ok(reject(
            "stage_not_ready",
            "主窗口尚未确认可以插播".to_string(),
        ));
    }

    let data = match validate_event(type_key, arguments, app).await {
        Ok(data) => data,
        Err(error) => return Ok(reject("invalid_arguments", error.to_string())),
    };
    run_event(type_key, data, app, immediate_environment).await
}

/// 手动工具与草案共用类型、必填、枚举和素材校验。
pub(crate) async fn validate_event(
    type_key: &str,
    arguments: &Value,
    app: &AppHandle,
) -> Result<Value, ToolError> {
    let handle = game_status_handle(app).await;
    let script_path = handle
        .lock()
        .await
        .script_status
        .as_ref()
        .map(|script| script.script_path.clone());
    validate_event_data(
        type_key,
        arguments,
        &crate::api::data_dir(),
        script_path.as_deref(),
    )
}

pub(crate) fn validate_event_data(
    type_key: &str,
    arguments: &Value,
    data_dir: &std::path::Path,
    script_path: Option<&std::path::Path>,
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

        if let Some(kind) = field.asset_kind
            && let Some(text) = value.as_str()
            && !text.trim().is_empty()
            && !text.eq_ignore_ascii_case("none")
        {
            ensure_asset_exists(data_dir, script_path, text, kind)?;
        }
        out.insert(field.key.to_string(), value.clone());
    }

    match object.get("duration") {
        Some(duration) if !duration.is_number() => {
            return Err(ToolError::InvalidArguments(
                "duration 必须是数字".to_string(),
            ));
        },
        Some(duration) if duration.as_f64().is_some_and(|d| d > 60.0) => {
            return Err(ToolError::InvalidArguments(
                "单个事件的等待时间不能超过 60 秒".to_string(),
            ));
        },
        Some(duration) => {
            out.insert("duration".into(), duration.clone());
        },
        None => {
            out.insert("duration".into(), json!(default_duration(type_key)));
        },
    }
    Ok(Value::Object(out))
}

/// 文字默认等点击，舞台切换立即推进。
fn default_duration(type_key: &str) -> f64 {
    if matches!(type_key, "narration" | "player" | "dialogue") {
        -1.0
    } else {
        0.0
    }
}

/// 找不到素材必须报错，不能静默降级成空路径——否则模型以为自己成功了。
fn ensure_asset_exists(
    data_dir: &std::path::Path,
    script_path: Option<&std::path::Path>,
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
    let found = resolve_script_media(data_dir, script_path, file_path, media);
    if found.is_some_and(|path| std::path::Path::new(&path).is_file()) {
        return Ok(());
    }
    Err(ToolError::InvalidArguments(format!(
        "找不到素材 {file_path}（类别 {kind}），换个真实存在的文件名重试"
    )))
}

/// 分发给剧本事件处理器。ctx 在各锁外构造，避免与事件处理器抢锁。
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
