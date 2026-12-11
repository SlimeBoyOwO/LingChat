use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::utils::prompt::PromptRole;

use super::request_tag;
use crate::ai_service::message_system::processor::EmotionSegment;
use crate::ai_service::message_system::responses::ReplyResponse;
use crate::ai_service::tools::{
    executor::{ToolError, ToolResult, validate_value},
    game_status_handle,
};
use crate::ai_service::types::{LineAttributeExt, LineBase};
use crate::db::{entities::line::LineAttribute, managers::role_repo::RoleRepo};

pub(super) fn definition(key: &str) -> Option<(&'static str, Value)> {
    let (description, properties, required) = match key {
        "characters" => (
            "调整一个或多个角色的登退场或服装，持续有效。",
            json!({"action":{"enum":["enter","leave","dress"],"type":"string"},
                "roleIds":{"type":"array","items":{"type":"integer"},"minItems":1,"maxItems":4},
                "clothes":{"type":"string","description":"换装时必填，使用素材查询返回的服装名"}}),
            json!(["action", "roleIds"]),
        ),
        "dialogue" => (
            "仅在必要时让在场角色说出指定台词，可选表情。",
            json!({"roleId":{"type":"integer"},"text":{"type":"string"},"emotion":{"type":"string"}}),
            json!(["roleId", "text"]),
        ),
        "background_narration" => (
            "把后台旁白写入在场角色的上下文，不上屏，不立即生成回复。",
            json!({"text":{"type":"string"}}),
            json!(["text"]),
        ),
        "schedule_next" => (
            "自主模式用 units 设定下次唤醒间隔，或用 cancel=true 取消。",
            json!({"units":{"type":"integer","minimum":1},"cancel":{"type":"boolean"}}),
            json!([]),
        ),
        "choices" => (
            "给玩家两到四个可直接发送的回答，仍可自由输入。",
            json!({"options":{"type":"array","items":{"type":"string"},"minItems":2,"maxItems":4}}),
            json!(["options"]),
        ),
        _ => return None,
    };
    Some((
        description,
        json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
    ))
}

fn invalid(message: impl Into<String>) -> ToolError {
    ToolError::InvalidArguments(message.into())
}

fn dialogue_text(args: &Value) -> Result<&str, ToolError> {
    let text = args["text"].as_str().unwrap_or_default().trim();
    if text.is_empty() || text.chars().count() > 800 {
        return Err(invalid("请提供 1 到 800 字的台词"));
    }
    Ok(text)
}

fn choice_options(args: &Value) -> Result<Vec<&str>, ToolError> {
    let mut options = Vec::new();
    for item in args["options"].as_array().ok_or_else(|| invalid("缺少选项"))? {
        let text = item.as_str().unwrap_or_default().trim();
        if text.is_empty() || text.chars().count() > 160 || options.contains(&text) {
            return Err(invalid("选项须简短、非空且互不重复"));
        }
        options.push(text);
    }
    if !(2..=4).contains(&options.len()) {
        return Err(invalid("需要两到四个选项"));
    }
    Ok(options)
}

pub(super) fn precheck(key: &str, args: &Value) -> Result<(), ToolError> {
    match key {
        "dialogue" | "background_narration" => dialogue_text(args).map(|_| ()),
        "choices" => choice_options(args).map(|_| ()),
        _ => Ok(()),
    }
}

fn stage_event(app: &AppHandle, id: &str, event: Value) -> Result<(), ToolError> {
    app.emit_to("main", "director:event", json!({"id":id,"event":event}))
        .map_err(|error| ToolError::Execution(error.to_string()))
}

pub(super) async fn execute(
    key: &str,
    args: &Value,
    app: &AppHandle,
    id: &str,
    cancel: Option<&CancellationToken>,
) -> Result<ToolResult, ToolError> {
    let (_, schema) = definition(key).ok_or_else(|| invalid("未知现场事件"))?;
    validate_value(key, &schema, args).map_err(invalid)?;
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Err(invalid("操作已取消"));
    }
    match key {
        "characters" => characters(app, id, args, cancel).await?,
        "dialogue" => dialogue(app, id, args, cancel).await?,
        "choices" => {
            let options = choice_options(args)?;
            stage_event(
                app,
                id,
                json!({"type":"director_choices","options":options}),
            )?;
        },
        _ => return Err(invalid("未知现场事件")),
    }
    Ok(json!({"ok":true,"delivered":true,"event":key,"source":"director"}))
}

pub(super) async fn check_role_assets(key: &str, args: &Value, app: &AppHandle) -> Result<Vec<i32>, ToolError> {
    if !matches!(key, "characters" | "dialogue") {
        return Ok(Vec::new());
    }
    let roles = RoleRepo::get_all_main_roles(&app.state::<AppState>().db)
        .await.map_err(|error| ToolError::Execution(error.to_string()))?;
    let items = if key == "dialogue" {
        std::slice::from_ref(&args["roleId"])
    } else {
        args["roleIds"].as_array().ok_or_else(|| invalid("缺少角色"))?
    };
    let mut ids = Vec::new();
    for item in items {
        let role_id = item.as_i64().and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| invalid("无效角色 ID"))?;
        let role = roles.iter().find(|role| role.id == role_id)
            .ok_or_else(|| invalid(format!("找不到角色 {role_id}")))?;
        if ids.contains(&role_id) {
            return Err(invalid("角色不能重复"));
        }
        if args["action"] == "dress" {
            let clothes = args["clothes"].as_str().unwrap_or_default().trim();
            if !crate::api::character::scan_clothes(role.resource_folder.as_deref().unwrap_or_default())
                .iter().any(|item| item.title == clothes)
            {
                return Err(invalid(format!("找不到角色 {role_id} 的服装")));
            }
        }
        ids.push(role_id);
    }
    if !(1..=4).contains(&ids.len()) {
        return Err(invalid("每次选择一到四个角色"));
    }
    Ok(ids)
}

async fn characters(
    app: &AppHandle,
    id: &str,
    args: &Value,
    cancel: Option<&CancellationToken>,
) -> Result<(), ToolError> {
    let action = args["action"].as_str().unwrap_or_default();
    let clothes = args["clothes"].as_str().unwrap_or_default().trim();
    let ids = check_role_assets("characters", args, app).await?;
    let gs = game_status_handle(app).await;
    {
        let gs = gs.lock().await;
        if action == "leave" && gs.main_role_id.is_some_and(|role| ids.contains(&role)) {
            return Err(invalid("当前存档的主角不能退场"));
        }
        if action == "dress" && ids.iter().any(|role| !gs.present_role_ids.contains(role)) {
            return Err(invalid("只能为在场角色换装"));
        }
    }
    for (index, role_id) in ids.into_iter().enumerate() {
        if cancel.is_some_and(CancellationToken::is_cancelled) {
            return if index == 0 {
                Err(invalid("操作已取消"))
            } else {
                Err(ToolError::Execution(format!(
                    "已完成 {index} 个角色调整，其余已取消"
                )))
            };
        }
        let expected = match action {
            "enter" => crate::api::game::add_role_to_scene_inner(app.clone(), role_id, false).await,
            "leave" => {
                crate::api::game::remove_role_from_scene_inner(app.clone(), role_id, false).await
            },
            "dress" => {
                let mut gs = gs.lock().await;
                gs.director_clothes.insert(role_id, clothes.to_string());
                if let Some(role) = gs.role_manager.get_loaded_mut(role_id) {
                    role.current_clothes = clothes.to_string();
                }
                Ok(Value::Null)
            },
            _ => return Err(invalid("未知角色动作")),
        };
        let is_present = gs.lock().await.present_role_ids.contains(&role_id);
        let change = match (action, is_present) {
            ("enter", true) => Some("show_character"),
            ("leave", false) => Some("hide_character"),
            _ => None,
        };
        stage_event(
            app,
            id,
            json!({"type":"modify_character","characterId":role_id,
            "action":change,"clothes":(action == "dress").then_some(clothes),"duration":0}),
        )?;
        expected.map_err(ToolError::Execution)?;
    }
    Ok(())
}

async fn dialogue(
    app: &AppHandle,
    id: &str,
    args: &Value,
    cancel: Option<&CancellationToken>,
) -> Result<(), ToolError> {
    let text = dialogue_text(args)?;
    let role_id = args["roleId"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| invalid("无效角色 ID"))?;
    let emotion = args["emotion"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("正常");
    let state = app.state::<AppState>();
    let game_status = game_status_handle(app).await;
    let (generation, name, subtitle, voice, language) = {
        let mut gs = game_status.lock().await;
        if !gs.present_role_ids.contains(&role_id) {
            return Err(invalid("请先让该角色登场"));
        }
        let generation = gs.preview_generation;
        let role = gs
            .get_role(&state.db, role_id)
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        (
            generation,
            role.display_name
                .clone()
                .unwrap_or_else(|| role.settings.ai_name.clone()),
            role.settings.ai_subtitle.clone(),
            role.voice_maker.clone(),
            role.settings.voice_lang.clone(),
        )
    };
    let mut segment = state
        .chat
        .processor
        .parse_and_classify_emotional_segments(&format!("【{emotion}】{text}"))
        .into_iter()
        .next()
        .unwrap_or_else(|| EmotionSegment {
            predicted: emotion.to_string(),
            ..Default::default()
        });
    segment.original_tag = emotion.to_string();
    segment.following_text = text.to_string();
    segment.japanese_text = text.to_string();
    segment.motion_text.clear();
    if let Some(voice) = voice {
        let prepare_voice = async {
            if let Some(lang @ ("ja" | "en" | "ko" | "fr" | "de" | "ar" | "es")) =
                language.as_deref()
                && text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
                && !(lang == "ja" && text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)))
                && !matches!(
                    state
                        .chat
                        .translator
                        .translate_segments_to(std::slice::from_mut(&mut segment), true, lang)
                        .await,
                    Ok(true)
                )
            {
                segment.japanese_text.clear();
            }
            voice
                .generate_voice_files(std::slice::from_mut(&mut segment))
                .await;
        };
        let generate = tokio::time::timeout(std::time::Duration::from_secs(15), prepare_voice);
        if let Some(cancel) = cancel {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(invalid("操作已取消")),
                _ = generate => {},
            }
        } else {
            let _ = generate.await;
        }
    }
    let audio_file = std::path::Path::new(&segment.voice_file)
        .is_file()
        .then(|| {
            std::path::Path::new(&segment.voice_file)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let mut gs = game_status.lock().await;
    if gs.preview_generation != generation || cancel.is_some_and(CancellationToken::is_cancelled) {
        return Err(invalid("播放会话已切换或操作已取消"));
    }
    let line_count = gs.line_list.len();
    let saved = gs
        .add_line(
            &state.db,
            LineBase {
                content: text.to_string(),
                round_id: request_tag(id).map(str::to_owned),
                attribute: LineAttributeExt(LineAttribute::Assistant),
                sender_role_id: Some(role_id),
                display_name: Some(name.clone()),
                original_emotion: Some(emotion.to_string()),
                predicted_emotion: Some(segment.predicted.clone()),
                audio_file: audio_file.clone(),
                ..Default::default()
            },
        )
        .await;
    let recorded = gs.line_list.len() > line_count;
    drop(gs);
    let mut response = ReplyResponse::new_reply();
    response.role_id = Some(role_id);
    response.is_final = true;
    response.duration = (text.chars().count() as f64 / 8.0).clamp(1.5, 8.0);
    response.message = text.to_string();
    response.original_message = text.to_string();
    response.display_name = Some(name);
    response.display_subtitle = subtitle;
    response.original_tag = emotion.to_string();
    response.emotion = segment.predicted;
    response.audio_file = audio_file;
    response.tts_text = (!segment.japanese_text.is_empty()).then_some(segment.japanese_text);
    if recorded {
        stage_event(app, id, json!(response))?;
    }
    saved.map_err(|error| ToolError::Execution(error.to_string()))
}

pub(super) async fn execute_immediate(key: &str, args: &Value, app: &AppHandle, request_id: &str) -> Result<ToolResult, ToolError> {
    let (_, schema) = definition(key).ok_or_else(|| invalid("未知即时工具"))?;
    validate_value(key, &schema, args).map_err(invalid)?;
    let handle = game_status_handle(app).await;
    let mut gs = handle.lock().await;
    if gs.script_status.is_some() { return Err(invalid("仅自由聊天允许导演执行")); }
    if key == "background_narration" {
        let text = dialogue_text(args)?;
        let text = text.replace('{', "｛").replace('}', "｝");
        let mut line = PromptLine::new(PromptRole::Narrator, text).into_base();
        line.round_id = Some(request_id.to_owned());
        gs.add_line(&app.state::<AppState>().db, line)
            .await.map_err(|e| ToolError::Execution(e.to_string()))?;
        return Ok(json!({"ok": true, "recorded": true}));
    }
    let units = if args["cancel"].as_bool() == Some(true) && args.get("units").is_none() {
        None
    } else if args["cancel"].as_bool() != Some(true) {
        Some(args["units"].as_u64().and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0).ok_or_else(|| invalid("请提供正整数间隔，或取消唤醒"))?)
    } else {
        return Err(invalid("取消唤醒时不要同时设置间隔"));
    };
    gs.director_schedule.set_next(units).map_err(invalid)?;
    Ok(json!({"ok": true, "schedule": gs.director_schedule}))
}
