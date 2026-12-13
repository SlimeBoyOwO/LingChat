//! 导演 Agent 的 Tauri 命令层（director_*）。
//!
//! 转接侧栏请求、会话切换保护与主窗口播放回执。

use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::capabilities::photography::{
    self, PhotoSubject, PhotoTags, PhotoView,
};
use crate::ai_service::god_agent::director::event_tools::gate_allows;
use crate::ai_service::god_agent::director::{DirectorAgentEvent, DirectorContext, DirectorState};
use crate::ai_service::god_agent::director::{
    DirectorSession,
    context::{assemble, compose_request},
    core::ActiveTurn,
    run::RunRequest,
    schedule::Schedule,
};
use crate::ai_service::image_generation::album::AlbumPhoto;
use crate::ai_service::llm::slot_snapshot;
use tokio_util::sync::CancellationToken;

async fn game_status_handle(state: &AppState) -> Arc<tokio::sync::Mutex<GameStatus>> {
    let service = state.ai_service.lock().await;
    service.game_status.clone()
}

#[tauri::command]
pub async fn director_get_state(state: State<'_, AppState>) -> Result<DirectorState, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(DirectorState::default());
    };
    let available = slot_snapshot(&core.director.llm).await.is_some();
    let handle = game_status_handle(&state).await;
    let mut gs = handle.lock().await;
    let save_id = gs.active_save_id;
    gs.director.sync_save(&state.db, save_id).await?;
    let mut snapshot = DirectorState {
        available,
        save_title: None,
        save_id,
        running: gs.director.active.is_some(),
        active_id: gs.director.active.as_ref().map(|turn| turn.id.clone()),
        messages: gs.director.messages.clone(),
        persistence_error: gs.director.persistence_error(),
        schedule: gs.director_schedule,
    };
    drop(gs);
    if let Some(id) = save_id {
        snapshot.save_title =
            crate::db::managers::save_repo::SaveRepo::get_save_by_id(&state.db, id)
                .await
                .ok()
                .flatten()
                .map(|save| save.title);
    }
    Ok(snapshot)
}

/// 开始一轮对话。返回本次用户消息的 DB id（0 = 自由对话未落库）。
#[tauri::command]
pub async fn director_start_chat(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    message: String,
    channel: Channel<DirectorAgentEvent>,
) -> Result<i32, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("消息不能为空".to_string());
    }
    start_director(&state, &app, message, channel, None).await
}

async fn start_director(
    state: &AppState,
    app: &AppHandle,
    message: &str,
    channel: Channel<DirectorAgentEvent>,
    automatic_generation: Option<u64>,
) -> Result<i32, String> {
    let core = state.god_agent.as_ref().ok_or("导演服务不可用")?;
    let handle = game_status_handle(state).await;
    let generation = handle.lock().await.preview_generation;
    let llm = slot_snapshot(&core.director.llm)
        .await
        .ok_or("导演没有可用的对话模型")?;
    if !gate_allows(app).await {
        return Err("导演仅在自由聊天中可用".into());
    }
    let mut gs = handle.lock().await;
    if gs.preview_generation != generation || gs.script_status.is_some() {
        return Err("游戏上下文已切换".into());
    }
    if let Some(expected) = automatic_generation
        && (expected != generation || !gs.director.deferred_wake)
    {
        return Ok(0);
    }
    let save_id = gs.active_save_id;
    let (id, user_id) = gs.director.begin_turn(&state.db, save_id, message).await?;
    let automatic = automatic_generation.is_some();
    let assembled = assemble(&gs, core.config_snapshot().recent_window, Some(automatic));
    let (messages, context) = compose_request(
        &gs.director.messages,
        assembled,
        "last_run",
        Some(llm.config().provider.clone()),
        Some(llm.config().model.clone()),
    );
    gs.director.last_context = Some(context);
    if automatic {
        let _ = channel.send(DirectorAgentEvent::Status {
            content: "导演已自动唤醒".into(),
        });
    }
    let cancel = CancellationToken::new();
    let request = RunRequest {
        app: app.clone(),
        channel,
        messages,
        request_id: id.clone(),
        generation,
        registry: core.director.registry.clone(),
        cancel: cancel.clone(),
    };
    let task = tauri::async_runtime::spawn(DirectorSession::run_chat(
        handle.clone(),
        state.db.clone(),
        llm,
        request,
    ));
    gs.director.active = Some(ActiveTurn {
        id,
        cancel,
        task: Some(task),
        pending: None,
    });
    Ok(user_id)
}

#[tauri::command]
pub async fn director_set_schedule(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
    interval: Option<u32>,
) -> Result<Schedule, String> {
    let schedule = Schedule::configure(&mode, interval)?;
    let handle = game_status_handle(&state).await;
    let generation = handle.lock().await.preview_generation;
    if !gate_allows(&app).await {
        return Err("仅自由聊天可设置导演调度".into());
    }
    let mut gs = handle.lock().await;
    if generation != gs.preview_generation {
        return Err("游戏上下文已切换".into());
    }
    gs.director_schedule = schedule;
    gs.director.deferred_wake = false;
    Ok(schedule)
}

#[tauri::command]
pub async fn director_complete_unit(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    generation: u64,
    channel: Channel<DirectorAgentEvent>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("仅主窗口可以确认聊天完成".into());
    }
    let handle = game_status_handle(&state).await;
    let busy = {
        let mut gs = handle.lock().await;
        if gs.preview_generation != generation
            || gs.script_status.is_some()
            || !gs.director.confirm_playback(id)
        {
            return Ok(());
        }
        let already_waiting = gs.director.deferred_wake && gs.director.active.is_some();
        if gs.director_schedule.complete_unit() {
            gs.director.deferred_wake = true;
        }
        if gs.director_schedule != Schedule::Manual {
            let _ = channel.send(DirectorAgentEvent::Schedule {
                schedule: gs.director_schedule,
            });
        }
        if already_waiting || !gs.director.deferred_wake {
            return Ok(());
        }
        gs.director.active.as_ref().map(|turn| turn.cancel.clone())
    };
    if let Some(busy) = busy {
        busy.cancelled().await;
    }
    start_director(
        &state,
        window.app_handle(),
        "当前聊天单元已结束。根据最新对话和现场决定现在是否安排事件。可以不采取动作。",
        channel,
        Some(generation),
    )
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn director_stage_ack(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    step: usize,
    error: Option<String>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("仅主窗口可以确认插播".to_string());
    }
    let handle = game_status_handle(&state).await;
    let mut gs = handle.lock().await;
    gs.director
        .active
        .as_mut()
        .ok_or("演出已结束")?
        .acknowledge(&id, step, error)
}

/// 请求停止：取消令牌在 chunk 之间中断，等已产出的正文落库后返回。
#[tauri::command]
pub async fn director_stop_chat(state: State<'_, AppState>) -> Result<(), String> {
    let handle = game_status_handle(&state).await;
    let task = {
        let mut gs = handle.lock().await;
        gs.director.deferred_wake = false;
        let Some(turn) = gs.director.active.as_mut() else {
            return Ok(());
        };
        turn.cancel.cancel();
        turn.task.take()
    };
    if let Some(task) = task {
        task.await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn director_clear(state: State<'_, AppState>) -> Result<(), String> {
    let handle = game_status_handle(&state).await;
    let mut gs = handle.lock().await;
    let save_id = gs.active_save_id;
    gs.director.sync_save(&state.db, save_id).await?;
    gs.director.clear(&state.db).await
}

/// 上下文快照：默认返回上次实际请求的那份，rebuild=true 时按当前现场重算。
#[tauri::command]
pub async fn director_get_context(
    state: State<'_, AppState>,
    rebuild: Option<bool>,
) -> Result<DirectorContext, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let handle = game_status_handle(&state).await;
    let mut gs = handle.lock().await;
    let save_id = gs.active_save_id;
    gs.director.sync_save(&state.db, save_id).await?;
    if !rebuild.unwrap_or(false)
        && let Some(context) = &gs.director.last_context
    {
        return Ok(context.clone());
    }
    let window = core.config_snapshot().recent_window;
    let (provider, model) = match slot_snapshot(&core.director.llm).await {
        Some(llm) => (
            Some(llm.config().provider.clone()),
            Some(llm.config().model.clone()),
        ),
        None => (None, None),
    };
    let assembled = assemble(&gs, window, None);
    Ok(compose_request(&gs.director.messages, assembled, "rebuilt", provider, model).1)
}

// 摄影 Agent

/// 每张照片随存的台词条数。
const ALBUM_LINES: usize = 10;

async fn photo_view(app: &AppHandle, state: &AppState) -> PhotoView {
    let window = crate::ai_service::image_generation::profiles::load(app)
        .photography
        .recent_window;
    let game_status = game_status_handle(state).await;
    let guard = game_status.lock().await;
    PhotoView::capture(&guard, window)
}

/// 可入镜的在场角色（附正常表情立绘路径，供勾选）。
#[derive(Serialize)]
pub struct PhotoSubjectInfo {
    #[serde(flatten)]
    subject: PhotoSubject,
    avatar: Option<String>,
}

#[tauri::command]
pub async fn photography_get_subjects(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<PhotoSubjectInfo>, String> {
    let view = photo_view(&app, &state).await;
    Ok(view
        .subjects
        .into_iter()
        .map(|subject| PhotoSubjectInfo {
            avatar: crate::api::character::get_avatar_file(
                subject.folder.clone(),
                "正常".into(),
                subject.clothes.clone(),
            )
            .ok(),
            subject,
        })
        .collect())
}

#[tauri::command]
pub async fn photography_compose(
    app: AppHandle,
    state: State<'_, AppState>,
    extra: String,
    role_ids: Vec<i32>,
    screenshot: Option<String>,
) -> Result<PhotoTags, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "摄影服务不可用：未配置可用的对话模型".to_string())?;
    let view = photo_view(&app, &state).await;
    let time = state.game_clock.sense_string();
    photography::compose(&app, &core, &view, &role_ids, time, &extra, screenshot)
        .await
        .map_err(|e| e.to_string())
}

/// 拍摄并暂存，返回预览 data URL；`role_ids` 为参与准确参考的角色。
#[tauri::command]
pub async fn photography_shoot(
    app: AppHandle,
    state: State<'_, AppState>,
    tags: PhotoTags,
    role_ids: Vec<i32>,
) -> Result<String, String> {
    let view = photo_view(&app, &state).await;
    let lines = view.recent_lines(ALBUM_LINES);
    let scene_name = photography::scene_name(view.scene_id.as_deref());
    let subjects: Vec<PhotoSubject> = view
        .subjects
        .into_iter()
        .filter(|s| role_ids.contains(&s.role_id))
        .collect();
    photography::shoot(&app, &tags, &subjects, scene_name, lines)
        .await
        .map_err(|e| e.to_string())
}

/// 构图前前端是否需要隐藏界面截图。
#[tauri::command]
pub fn photography_screenshot_enabled(app: AppHandle) -> bool {
    photography::screenshot_enabled(&app)
}

#[tauri::command]
pub async fn photography_save_to_album(title: String) -> Result<AlbumPhoto, String> {
    photography::save_pending(&title)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn photography_discard() {
    photography::discard_pending().await;
}
