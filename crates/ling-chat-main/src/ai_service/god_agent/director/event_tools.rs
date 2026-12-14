//! 事件入场前校验参数并解析素材。环境动作直接修改现场，
//! 需要等待玩家或计时的事件返回给公共播放队列。

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::{
    events::{known_effects::KNOWN_EFFECTS, split_script_text_lines},
    responses::{NarrationPayload, PlayerPayload, event_names},
    schema::{EventSpec, FieldKind, build_schema},
    utils::media::{MediaType, resolve_script_media},
};
use crate::ai_service::game_system::world_actions::{EffectOrigin, set_effect};
use crate::ai_service::tools::executor::{ToolError, validate_value};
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

static DEFINITIONS: LazyLock<HashMap<&str, ToolDefinition>> = LazyLock::new(|| {
    let schema = build_schema();
    DIRECTOR_EVENT_TOOLS
        .into_iter()
        .chain(["schedule_next"])
        .map(|key| {
            let (description, parameters) =
                super::chat_events::definition(key).unwrap_or_else(|| {
                    let spec = schema
                        .events
                        .iter()
                        .find(|e| e.type_key == key)
                        .expect("导演事件必须有参数定义");
                    let description = match key {
                        "player" => "按玩家明确要求代写玩家台词。",
                        "narration" => "播放上屏旁白并写入角色上下文。",
                        "background" => "更换持续显示的背景。",
                        "background_effect" => "改变天气或氛围特效，可清除。",
                        "present_pic" => "展示插图，传入 none 可清除。",
                        "music" => "更换持续播放的背景音乐，传入 none 可停止。",
                        "sound" => "播放一次音效。",
                        "ambient" => {
                            "添加持续环境音，stop=true 时停止指定轨道，省略路径则全部停止。"
                        },
                        _ => spec.label,
                    };
                    (description, parameters_of(spec))
                });
            (
                key,
                ToolDefinition::new(format!("director_{key}"), description, parameters),
            )
        })
        .collect()
});

pub(super) fn event_definition(key: &str) -> ToolDefinition {
    DEFINITIONS[key].clone()
}

/// 从剧本事件字典生成工具参数。
fn parameters_of(spec: &EventSpec) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in &spec.fields {
        let kind = match field.kind {
            FieldKind::Number => "number",
            FieldKind::Bool => "boolean",
            _ => "string",
        };
        let mut property = json!({"type":kind,"description":field.label});
        if !field.options.is_empty() {
            property["enum"] = json!(field.options);
        }
        properties.insert(field.key.to_string(), property);
        if field.required {
            required.push(json!(field.key));
        }
    }
    if matches!(spec.type_key, "narration" | "player") {
        properties.insert(
            "duration".into(),
            json!({"type":"number","description":"可选，事件间隔秒数；负数等待点击"}),
        );
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// 检查当前会话是否允许导演操作舞台。
pub async fn gate_allows(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if state.pending_preview_restore.lock().await.is_some() {
        return false;
    }
    let gs = {
        let service = state.ai_service.lock().await;
        if service
            .script_manager
            .is_running
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return false;
        }
        service.game_status.clone()
    };
    gs.lock().await.script_status.is_none()
}

pub(super) fn text_duration(args: &Value, text: &str) -> f64 {
    args["duration"]
        .as_f64()
        .unwrap_or_else(|| (text.chars().count() as f64 / 8.0).clamp(1.5, 8.0))
}

// 上屏旁白会逐行播放，整段开演前就要识别单独成行的占位词。
fn has_placeholder(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim().eq_ignore_ascii_case("placeholder"))
}

#[test]
fn 旁白拦截独立占位行但允许正文提及该词() {
    assert!(has_placeholder("placeholder"));
    assert!(has_placeholder("雨停了。\r\n Placeholder \n天亮了。"));
    assert!(!has_placeholder("她把 placeholder 擦掉了。"));
}

/// 整段预检只解析一次全局素材。现场状态和取消标记留到动作执行时检查。
pub(super) async fn precheck(key: &str, args: &Value, app: &AppHandle) -> Result<Value, ToolError> {
    let invalid = ToolError::InvalidArguments;
    let definition = DEFINITIONS
        .get(key)
        .ok_or_else(|| invalid(format!("未知事件类型 {key}")))?;
    let schema = &definition.function.parameters;
    validate_value(key, schema, args).map_err(invalid)?;
    if matches!(key, "narration" | "background_narration")
        && args["text"].as_str().is_some_and(has_placeholder)
    {
        return Err(invalid(
            "旁白含 placeholder 占位行，请填写正文或删除该行后重试".into(),
        ));
    }
    let (field, media) = match key {
        "narration" | "player" => {
            if args["text"].as_str().is_none_or(|s| s.trim().is_empty()) {
                return Err(invalid("台词或旁白不能为空".into()));
            }
            return Ok(args.clone());
        },
        "background_effect" => {
            let effect = args["effect"].as_str().unwrap_or_default().trim();
            let canonical = KNOWN_EFFECTS
                .iter()
                .copied()
                .chain(["None"])
                .find(|s| s.eq_ignore_ascii_case(effect))
                .ok_or_else(|| invalid(format!("未知特效 {effect}")))?;
            return Ok(json!({"effect": canonical}));
        },
        "background" => ("imagePath", MediaType::Background),
        "present_pic" => ("imagePath", MediaType::Pic),
        "music" => ("musicPath", MediaType::Music),
        "sound" => ("soundPath", MediaType::Sound),
        "ambient" => ("ambientPath", MediaType::Ambient),
        _ => return super::chat_events::precheck(key, args, app).await,
    };
    let file = args[field].as_str().unwrap_or_default().trim();
    if key == "ambient" && args["stop"] == true && file.is_empty() {
        return Ok(json!({"ambientPath":"","stop":true,"fade":args["fade"]}));
    }
    if file.is_empty()
        || file.contains(':')
        || file.starts_with(['/', '\\'])
        || file.split(['/', '\\']).any(|part| part == "..")
    {
        return Err(invalid(format!("{field} 必须使用目录内的相对文件名")));
    }
    if args["volume"]
        .as_f64()
        .is_some_and(|n| !(0.0..=100.0).contains(&n))
    {
        return Err(invalid("环境音音量必须在 0 到 100 之间".into()));
    }
    if args["playbackSpeed"].as_f64().is_some_and(|n| n <= 0.0) {
        return Err(invalid("播放速度必须为正数".into()));
    }
    let mut data = args.clone();
    data[field] = if file.eq_ignore_ascii_case("none")
        && matches!(key, "music" | "present_pic" | "background")
    {
        String::new()
    } else {
        resolve_script_media(&crate::api::data_dir(), None, file, media)
            .filter(|path| std::path::Path::new(path).is_file())
            .ok_or_else(|| invalid(format!("找不到素材 {file}（类别 {key}）")))?
    }
    .into();
    Ok(data)
}

/// 即时调用和短演出中的同名动作共用此入口。只有可推进的内容产生队列事件。
pub(super) async fn execute_event(
    key: &str,
    args: &Value,
    app: &AppHandle,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, ToolError> {
    if !is_environment_event(key) && !matches!(key, "narration" | "player" | "present_pic") {
        return super::chat_events::execute(key, args, app, cancel).await;
    }
    let status = game_status_handle(app).await;
    let mut gs = status.lock().await;
    super::chat_events::check_context(&gs, cancel)?;
    let generation = gs.preview_generation;
    let mut events = Vec::new();
    let emit_error = |e: tauri::Error| ToolError::Execution(format!("发送 {key} 通知失败：{e}"));
    match key {
        "background" | "sound" | "ambient" => {
            let mut payload = args.clone();
            let name = match key {
                "background" => {
                    // 只覆盖当前背景，保留场景身份及其关联信息。
                    gs.set_background_override(
                        args["imagePath"].as_str().unwrap_or_default().to_owned(),
                    );
                    event_names::SCRIPT_BACKGROUND
                },
                "sound" => event_names::SCRIPT_SOUND,
                _ => event_names::SCRIPT_AMBIENT,
            };
            payload["generation"] = generation.into();
            payload["immediate"] = true.into();
            app.emit_to("main", name, payload).map_err(emit_error)?;
        },
        "background_effect" => {
            set_effect(
                app,
                &mut gs,
                EffectOrigin::Ai,
                args["effect"].as_str().unwrap_or_default(),
                None,
            )
            .map_err(emit_error)?;
        },
        "music" => {
            let url = args["musicPath"].as_str().unwrap_or_default();
            gs.background_music = url.to_owned();
            app.emit_to("main", crate::ai_service::tools::builtin::music::AGENT_PICK_EVENT, json!({
                "generation": generation, "url": url, "resume": true, "playbackSpeed": args["playbackSpeed"],
            })).map_err(emit_error)?;
        },
        "present_pic" => {
            gs.present_pic = args["imagePath"].as_str().unwrap_or_default().to_owned();
            events.push(json!({
                "type": key, "imagePath": gs.present_pic,
                "scale": args["scale"].as_f64().unwrap_or(1.0), "duration": 0,
            }));
        },
        "narration" | "player" => {
            let db = &app.state::<AppState>().db;
            let text = args["text"].as_str().unwrap_or_default();
            let lines = if key == "narration" {
                split_script_text_lines(text)
            } else {
                vec![text]
            };
            for text in lines {
                super::chat_events::check_context(&gs, cancel)?;
                let duration = Some(text_duration(args, text));
                let display_name = args["displayName"].as_str().map(str::to_owned);
                let (mut payload, line) = if key == "narration" {
                    let data = NarrationPayload {
                        text: text.to_owned(),
                        display_name,
                        duration,
                    };
                    let payload = json!(data);
                    let mut line = data.into_line();
                    line.round_id = Some("director:narration".into());
                    (payload, line)
                } else {
                    let data = PlayerPayload {
                        text: text.to_owned(),
                        display_name: display_name.or_else(|| Some(gs.player.user_name.clone())),
                        duration,
                    };
                    (json!(data), data.into_line())
                };
                payload["type"] = key.into();
                let saved = if key == "narration" {
                    let perceived = gs.present_role_ids.iter().copied().collect();
                    gs.add_line_perceived(db, line, perceived).await
                } else {
                    gs.add_line(db, line).await
                };
                if let Err(error) = saved {
                    tracing::warn!("台词已记录，刷新记忆失败: {error}");
                }
                events.push(payload);
            }
        },
        _ => return Err(ToolError::InvalidArguments(format!("未知事件类型 {key}"))),
    }
    Ok(events)
}
