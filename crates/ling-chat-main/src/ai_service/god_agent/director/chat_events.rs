//! 导演角色、对白、选项和后台旁白动作。
//! 角色状态由游戏运行态持有；台词按实际说话人写入历史。

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use super::event_tools::text_duration;
use super::schedule::MAX_SELF_INTERVAL;
use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::message_system::generator::{
    ReplyOverrides, Speaker, assistant_line, build_reply_response, enrich_segments,
};
use crate::ai_service::message_system::processor::EmotionSegment;
use crate::ai_service::tools::{
    executor::{ToolError, ToolResult},
    game_status_handle,
};
use crate::config::AppConfig;
use crate::db::{entities::role::RoleType, managers::role_repo::RoleRepo};
use crate::utils::prompt::{PromptOptions, PromptRole};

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
            json!({"roleId":{"type":"integer"},"text":{"type":"string"},"emotion":{"type":"string"},"duration":{"type":"number"}}),
            json!(["roleId", "text"]),
        ),
        "background_narration" => (
            "把后台旁白写入在场角色的上下文，不上屏，不立即生成回复。",
            json!({"text":{"type":"string"}}),
            json!(["text"]),
        ),
        "schedule_next" => (
            "自主模式用 units 设定下次唤醒间隔。每次唤醒必须调用一次，以正整数指定几轮聊天后再醒，覆盖原安排。在 1～5 中随剧情挑选，不必每次相同。想趁热接着导演下一幕，就选 1。",
            json!({"units":{"type":"integer","minimum":1,"maximum":MAX_SELF_INTERVAL}}),
            json!(["units"]),
        ),
        "choices" => (
            "需要玩家选择时可提供两到四个选项，仅限演出末尾，仍可自由输入。",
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

fn wake_interval(args: &Value) -> Result<u32, ToolError> {
    args["units"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=MAX_SELF_INTERVAL).contains(n))
        .ok_or_else(|| invalid("自主唤醒间隔必须是 1～5 的整数"))
}

fn choice_options(args: &Value) -> Result<Vec<&str>, ToolError> {
    let mut options = Vec::new();
    for item in args["options"]
        .as_array()
        .ok_or_else(|| invalid("缺少选项"))?
    {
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

fn role_id(value: &Value) -> Result<i32, ToolError> {
    value
        .as_i64()
        .and_then(|id| i32::try_from(id).ok())
        .ok_or_else(|| invalid("无效角色 ID"))
}

/// 预检整段涉及的角色和服装；登退场条件取决于前序事件，在执行时判断。
pub(super) async fn precheck(key: &str, args: &Value, app: &AppHandle) -> Result<Value, ToolError> {
    let mut data = args.clone();
    if matches!(key, "dialogue" | "background_narration") {
        data["text"] = json!(dialogue_text(args)?);
    }
    let items = match key {
        "choices" => return Ok(json!({"options":choice_options(args)?})),
        "schedule_next" => {
            wake_interval(args)?;
            return Ok(data);
        },
        "background_narration" => return Ok(data),
        "dialogue" => std::slice::from_ref(&args["roleId"]),
        "characters" => {
            if !matches!(args["action"].as_str(), Some("enter" | "leave" | "dress")) {
                return Err(invalid("未知角色动作"));
            }
            args["roleIds"]
                .as_array()
                .filter(|ids| (1..=4).contains(&ids.len()))
                .ok_or_else(|| invalid("每次选择一到四个角色"))?
                .as_slice()
        },
        _ => return Err(invalid("未知现场事件")),
    };

    let state = app.state::<AppState>();
    let mut ids = Vec::new();
    for item in items {
        let id = role_id(item)?;
        if ids.contains(&id) {
            return Err(invalid("角色不能重复"));
        }
        ids.push(id);
        let role = RoleRepo::get_role_by_id(&state.db, id)
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?
            .filter(|role| role.role_type == RoleType::Main)
            .ok_or_else(|| invalid(format!("找不到角色 {id}")))?;
        if args["action"] == "dress" {
            let clothes = args["clothes"].as_str().unwrap_or_default().trim();
            let folder = role
                .resource_folder
                .ok_or_else(|| invalid(format!("角色 {id} 缺少资源目录")))?;
            if !crate::api::character::scan_clothes(&folder)
                .iter()
                .any(|item| item.title == clothes)
            {
                return Err(invalid(format!("找不到角色 {id} 的服装「{clothes}」")));
            }
            data["clothes"] = json!(clothes);
        }
    }
    Ok(data)
}

pub(super) fn check_context(gs: &GameStatus, cancel: &CancellationToken) -> Result<(), ToolError> {
    if cancel.is_cancelled() || gs.script_status.is_some() {
        return Err(ToolError::Execution("会话已切换或操作已取消".into()));
    }
    Ok(())
}

pub(super) async fn execute(
    key: &str,
    args: &Value,
    app: &AppHandle,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, ToolError> {
    match key {
        "characters" => characters(app, args, cancel).await,
        "dialogue" => dialogue(app, args, cancel).await,
        "choices" => Ok(vec![
            json!({"type":"director_choices","options":args["options"]}),
        ]),
        _ => Err(invalid("未知现场事件")),
    }
}

/// 先核对整组角色和服装，再按当前阵容统一处理登退场并通知前端。
async fn characters(
    app: &AppHandle,
    args: &Value,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, ToolError> {
    let ids: Vec<i32> =
        serde_json::from_value(args["roleIds"].clone()).map_err(|_| invalid("无效角色 ID"))?;
    let game = game_status_handle(app).await;
    let mut gs = game.lock().await;
    check_context(&gs, cancel)?;
    if args["action"] == "dress" {
        let clothes = args["clothes"]
            .as_str()
            .ok_or_else(|| invalid("缺少服装名"))?;
        if ids.iter().any(|id| {
            !gs.present_role_ids.contains(id) || gs.role_manager.get_loaded(*id).is_none()
        }) {
            return Err(invalid("只能为在场角色换装"));
        }
        for id in ids {
            let role = gs.role_manager.get_loaded_mut(id).expect("已检查在场角色");
            role.change_clothes(clothes);
            crate::api::character::notify_clothes_changed(app, id, clothes, gs.preview_generation);
        }
        return Ok(Vec::new());
    }

    let enter = args["action"] == "enter";
    let action = if enter {
        "show_character"
    } else {
        "hide_character"
    };
    let generation = gs.preview_generation;
    let event = |id: &i32| json!({"type":"modify_character","generation":generation,"characterId":id,"action":action,"duration":0});
    let state = app.state::<AppState>();
    let db = &state.db;
    for &id in &ids {
        if id == 0 || gs.role_manager.is_player_role(id) || (!enter && gs.main_role_id == Some(id))
        {
            return Err(invalid(format!("无法调整角色 {id}")));
        }
        if gs.present_role_ids.contains(&id) == enter {
            return Err(invalid(format!("角色 {id} 已在目标状态")));
        }
        if enter {
            gs.get_role(db, id)
                .await
                .map_err(|e| ToolError::Execution(e.to_string()))?;
        }
    }
    // 角色加载期间可能收到取消指令，全部载入后再一次性调整在场名单。
    check_context(&gs, cancel)?;
    for &id in &ids {
        if enter {
            gs.onstage_role(id);
        } else {
            gs.offstage_role(id);
            if gs.current_role_id == Some(id) {
                gs.current_role_id = gs.main_role_id;
                if let Some(main) = gs.main_role_id {
                    let name = gs
                        .role_manager
                        .get_loaded(main)
                        .and_then(|r| r.display_name.as_deref());
                    let _ = app.emit(crate::ai_service::game_system::world_actions::EVENT_CHARACTER_SWITCH,
                        json!({"type":"character_switch","roleId":main,"characterName":name,"generation":generation}));
                }
            }
        }
    }
    let options = PromptOptions::from_config(&AppConfig::load(app).unwrap_or_default());
    let player = gs.player.player_role_id;
    let refresh = async {
        crate::ai_service::game_system::player_identity::persona::rebuild_and_refresh(
            &mut gs, db, options,
        )
        .await?;
        if enter {
            for &id in &ids {
                gs.seed_player_affection(db, id, player).await?;
            }
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    if let Err(error) = refresh {
        // 阵容已生效，刷新失败也要同步画面。
        for id in &ids {
            let _ = app.emit_to("main", "script:modify-character", event(id));
        }
        return Err(ToolError::Execution(format!(
            "已调整 {ids:?}，刷新失败：{error}"
        )));
    }
    Ok(ids.iter().map(event).collect())
}

/// 先固定说话人，释放游戏状态锁后准备语音，写入历史前再确认会话和角色仍有效。
async fn dialogue(
    app: &AppHandle,
    args: &Value,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, ToolError> {
    let text = args["text"].as_str().ok_or_else(|| invalid("缺少台词"))?;
    let role_id = role_id(&args["roleId"])?;
    let emotion = args["emotion"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("正常");
    let state = app.state::<AppState>();
    let game = game_status_handle(app).await;
    let (speaker, subtitle) = {
        let mut gs = game.lock().await;
        check_context(&gs, cancel)?;
        if !gs.present_role_ids.contains(&role_id) {
            return Err(invalid("请先让该角色登场"));
        }
        let role = gs
            .get_role(&state.db, role_id)
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        let subtitle = role.settings.ai_subtitle.clone();
        (Speaker::capture(&gs, Some(role_id)), subtitle)
    };

    // 指定台词的正文是原文，括号、书名号等不参与模型输出格式解析。
    let mut segment = state
        .chat
        .processor
        .parse_and_classify_emotional_segments(&format!("【{emotion}】{text}"))
        .into_iter()
        .next()
        .unwrap_or_else(|| EmotionSegment {
            predicted: emotion.to_owned(),
            ..Default::default()
        });
    segment.original_tag = emotion.to_owned();
    segment.following_text = text.to_owned();
    segment.motion_text.clear();
    segment.japanese_text.clear();
    if speaker.has_voice() {
        let voice = enrich_segments(
            &state.chat.translator,
            &speaker,
            std::slice::from_mut(&mut segment),
        );
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ToolError::Execution("已取消".into())),
            result = tokio::time::timeout(std::time::Duration::from_secs(15), voice) => {
                if !matches!(result, Ok(Ok(()))) {
                    tracing::warn!("角色 {role_id} 语音准备失败，继续显示正文");
                }
            }
        }
    }
    let overrides = ReplyOverrides {
        display_subtitle: subtitle,
        duration: Some(text_duration(args, text)),
        ..Default::default()
    };
    let mut reply = build_reply_response(speaker, &[segment], text, true, None, &overrides);
    reply.display_name.clone_from(&reply.character);
    let mut gs = game.lock().await;
    check_context(&gs, cancel)?;
    if !gs.present_role_ids.contains(&role_id) {
        return Err(invalid("说话角色已离场"));
    }
    let line = assistant_line(&reply);
    if let Err(error) = gs.add_line(&state.db, line).await {
        tracing::warn!("对白已记录，刷新记忆失败: {error}");
    }
    Ok(vec![json!(reply)])
}

pub(super) async fn execute_immediate(
    key: &str,
    args: &Value,
    request: &super::run::RunRequest,
) -> Result<ToolResult, ToolError> {
    let app = &request.app;
    let handle = game_status_handle(app).await;
    let mut gs = handle.lock().await;
    check_context(&gs, &request.cancel)?;
    if key == "background_narration" {
        let text = args["text"].as_str().ok_or_else(|| invalid("缺少旁白"))?;
        let text = text.replace('{', "｛").replace('}', "｝");
        let mut line = PromptLine::new(PromptRole::Narrator, text).into_base();
        // 独立旁白不随正在生成的玩家回合回滚。
        line.round_id = Some("director:narration".into());
        if let Err(error) = gs.add_line(&app.state::<AppState>().db, line).await {
            tracing::warn!("后台旁白已记录，刷新记忆失败: {error}");
        }
        return Ok(json!({"ok": true, "recorded": true}));
    }
    gs.director_schedule
        .set_next(wake_interval(args)?)
        .map_err(invalid)?;
    gs.director.deferred_wake = false;
    let _ = request.channel.send(super::DirectorAgentEvent::Schedule {
        schedule: gs.director_schedule,
    });
    Ok(json!({"ok": true, "schedule": gs.director_schedule}))
}
