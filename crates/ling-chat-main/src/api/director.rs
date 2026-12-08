//! 导演侧栏请求、会话保护与播放回执接口。

use std::sync::Arc;

use serde::Serialize;
use tauri::Manager;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::capabilities::photography::{
    self, PhotoSubject, PhotoTags, PhotoView,
};
use crate::ai_service::god_agent::director::{
    DirectorAgentEvent, DirectorContext, DirectorMessage, DirectorState,
};
use crate::ai_service::image_generation::album::AlbumPhoto;
use crate::ai_service::llm::slot_snapshot;

/// 当前存档 ID。先锁 AI 服务取句柄，再短锁 GameStatus，两把锁都不跨 await 持有。
async fn current_save_id(state: &AppState) -> Option<i32> {
    game_status_handle(state).await.lock().await.active_save_id
}

async fn game_status_handle(state: &AppState) -> Arc<tokio::sync::Mutex<GameStatus>> {
    let service = state.ai_service.lock().await;
    service.game_status.clone()
}

fn unavailable() -> DirectorState {
    DirectorState {
        available: false,
        save_bound: false,
        save_id: None,
        running: false,
        messages: Vec::new(),
        persistence_error: None,
    }
}

#[tauri::command]
pub async fn director_get_auto_story(
    state: State<'_, AppState>,
) -> Result<crate::ai_service::god_agent::auto_story::model::AutoStoryView, String> {
    let handle = game_status_handle(&state).await;
    let gs = handle.lock().await;
    Ok((&gs.auto_story).into())
}

#[tauri::command]
pub async fn director_set_auto_story(
    app: tauri::AppHandle,
    enabled: bool,
    interval: u32,
) -> Result<crate::ai_service::god_agent::auto_story::model::AutoStoryView, String> {
    crate::ai_service::god_agent::auto_story::runtime::configure(&app, enabled, interval)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn director_get_state(state: State<'_, AppState>) -> Result<DirectorState, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(unavailable());
    };
    let _save_guard = core.director.save_gate.clone().lock_owned().await;
    let save_id = current_save_id(&state).await;
    core.director.sync_save(&state.db, save_id).await?;
    let (save_id, running, messages) = core.director.state_snapshot().await;
    Ok(DirectorState {
        available: slot_snapshot(&core.director.llm).await.is_some(),
        save_bound: save_id.is_some(),
        save_id,
        running,
        messages,
        persistence_error: core.director.persistence_error().await,
    })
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
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let _save_guard = core
        .director
        .save_gate
        .clone()
        .try_lock_owned()
        .map_err(|_| "正在切换会话，请稍候".to_string())?;
    let llm = slot_snapshot(&core.director.llm)
        .await
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let provider = Some(llm.config().provider.clone());
    let model = Some(llm.config().model.clone());

    let save_id = current_save_id(&state).await;
    let turn = core
        .director
        .begin_turn(&state.db, save_id, message)
        .await?;
    let user_id = turn.user_id;
    let turn_id = turn.turn_id;

    let window = core.config_snapshot().recent_window;
    let (request, _context) = {
        let gs = game_status_handle(&state).await;
        let guard = gs.lock().await;
        core.director
            .build_request(&guard, window, provider, model)
            .await
    };

    // 按当前模式供给工具，实际执行时再次检查。
    let tools_enabled =
        crate::ai_service::god_agent::director::event_tools::environment_gate_allows(&app).await;
    let db = state.db.clone();
    let core_for_task = core.clone();
    let app_for_task = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        core_for_task
            .director
            .run_chat(db, app_for_task, channel, request, turn, tools_enabled)
            .await;
    });
    core.director.set_task(turn_id, handle).await;

    Ok(user_id)
}

#[tauri::command]
pub async fn director_stage_ack(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    phase: String,
    error: Option<String>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("仅主窗口可以确认插播".to_string());
    }
    state
        .god_agent
        .as_ref()
        .ok_or("导演服务不可用")?
        .director
        .playback
        .acknowledge(&id, &phase, error)
}

pub(crate) async fn lock_session_change(
    app: &tauri::AppHandle,
) -> Result<Option<tokio::sync::OwnedMutexGuard<()>>, String> {
    let state = app.state::<AppState>();
    let Some(core) = state.god_agent.as_ref() else {
        return Ok(None);
    };
    let guard = core
        .director
        .save_gate
        .clone()
        .try_lock_owned()
        .map_err(|_| "正在切换会话，请稍候".to_string())?;
    core.director.assert_can_switch_save().await?;
    Ok(Some(guard))
}

/// 请求停止：取消令牌在 chunk 之间中断，等已产出的正文落库后返回。
#[tauri::command]
pub async fn director_stop_chat(state: State<'_, AppState>) -> Result<(), String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(());
    };
    let (cancel, task) = core.director.take_control().await;
    let had_token = cancel.is_some();
    if let Some(token) = cancel {
        token.cancel();
    }

    match task {
        Some(handle) => {
            let _ = handle.await;
        },
        // 句柄尚未交给会话：等运行位清掉即可
        None if had_token => {
            for _ in 0..60 {
                if !core.director.is_running().await {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        },
        None => {},
    }
    Ok(())
}

#[tauri::command]
pub async fn director_clear(state: State<'_, AppState>) -> Result<(), String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用".to_string())?;
    let _save_guard = core.director.save_gate.clone().lock_owned().await;
    let save_id = current_save_id(&state).await;
    core.director.clear(&state.db, save_id).await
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
    let _save_guard = core.director.save_gate.clone().lock_owned().await;
    let save_id = current_save_id(&state).await;
    core.director.sync_save(&state.db, save_id).await?;

    if !rebuild.unwrap_or(false)
        && let Some(context) = core.director.last_context().await
    {
        return Ok(context);
    }

    let window = core.config_snapshot().recent_window;
    let (provider, model) = match slot_snapshot(&core.director.llm).await {
        Some(llm) => (
            Some(llm.config().provider.clone()),
            Some(llm.config().model.clone()),
        ),
        None => (None, None),
    };
    let gs = game_status_handle(&state).await;
    let guard = gs.lock().await;
    Ok(core
        .director
        .rebuild_context(&guard, window, provider, model)
        .await)
}

#[tauri::command]
pub async fn director_get_tool_history(
    state: State<'_, AppState>,
) -> Result<Vec<DirectorMessage>, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let _save_guard = core.director.save_gate.clone().lock_owned().await;
    let save_id = current_save_id(&state).await;
    core.director.sync_save(&state.db, save_id).await?;
    Ok(core.director.tool_history().await)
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
