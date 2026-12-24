//! 导演 Agent 的 Tauri 命令层（`director_*`）。

use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::capabilities::photography::{
    self, PhotoPrompt, PhotoSubject, PhotoView,
};
use crate::ai_service::god_agent::director::config::{
    DEFAULT_DIRECTOR_TOOL_ROUNDS, DirectorConfig, MAX_DIRECTOR_TOOL_ROUNDS,
    MIN_DIRECTOR_TOOL_ROUNDS,
};
use crate::ai_service::god_agent::director::{
    DirectorAgent, DirectorAgentEvent, DirectorContext, DirectorState,
};
use crate::ai_service::image_generation::album::AlbumPhoto;
use crate::ai_service::llm::slot_snapshot;

/// 当前存档 ID 与局面代号。先锁 AI 服务取句柄，再短锁 GameStatus，两把锁都不跨 await 持有。
async fn current_game_state(state: &AppState) -> (Option<i32>, u64) {
    let game_status = game_status_handle(state).await;
    let guard = game_status.lock().await;
    (guard.active_save_id, guard.session_generation)
}

async fn game_status_handle(state: &AppState) -> Arc<tokio::sync::Mutex<GameStatus>> {
    let service = state.ai_service.lock().await;
    service.game_status.clone()
}

#[tauri::command]
pub async fn director_get_state(state: State<'_, AppState>) -> Result<DirectorState, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(DirectorState {
            available: false,
            save_bound: false,
            save_id: None,
            running: false,
            messages: Vec::new(),
        });
    };

    let (save_id, generation) = current_game_state(&state).await;
    if let Err(e) = core
        .director
        .sync_state(&state.db, save_id, generation)
        .await
    {
        tracing::warn!("导演会话同步局面失败: {e}");
    }
    let (save_id, running, messages) = core.director.state_snapshot().await;
    Ok(DirectorState {
        available: slot_snapshot(&core.director.llm).await.is_some(),
        save_bound: save_id.is_some(),
        save_id,
        running,
        messages,
    })
}

/// 开始一轮对话。消息先留内存，存档时统一落库。
#[tauri::command]
pub async fn director_start_chat(
    app: AppHandle,
    state: State<'_, AppState>,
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
    let llm = slot_snapshot(&core.director.llm)
        .await
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let provider = Some(llm.config().provider.clone());
    let model = Some(llm.config().model.clone());

    let (save_id, generation) = current_game_state(&state).await;
    let max_tool_rounds = DirectorConfig::load(&app).tool_rounds as usize;
    let turn = core
        .director
        .begin_turn(&state.db, save_id, generation, message, max_tool_rounds)
        .await?;

    let window = core.config_snapshot().recent_window;
    let assembled = {
        let game_status = game_status_handle(&state).await;
        let guard = game_status.lock().await;
        DirectorAgent::assemble(&guard, window)
    };
    let (request, _context) = core
        .director
        .build_request(assembled, "last_run", provider, model)
        .await;

    let core_for_task = core.clone();
    let handle = tauri::async_runtime::spawn(async move {
        core_for_task
            .director
            .run_chat(app, channel, request, turn)
            .await;
    });
    core.director.set_task(handle).await;

    Ok(0)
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
        // 句柄尚未交给会话（开始命令刚返回前的一瞬）：等运行位清掉即可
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
    let (save_id, generation) = current_game_state(&state).await;
    core.director.clear(&state.db, save_id, generation).await
}

/// 导演设置快照：当前工具轮次上限与可设范围。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectorSettings {
    pub tool_rounds: u32,
    pub min: u32,
    pub max: u32,
    pub default: u32,
}

#[tauri::command]
pub async fn director_get_settings(app: AppHandle) -> Result<DirectorSettings, String> {
    let config = DirectorConfig::load(&app);
    Ok(DirectorSettings {
        tool_rounds: config.tool_rounds,
        min: MIN_DIRECTOR_TOOL_ROUNDS,
        max: MAX_DIRECTOR_TOOL_ROUNDS,
        default: DEFAULT_DIRECTOR_TOOL_ROUNDS,
    })
}

#[tauri::command]
pub async fn director_set_tool_rounds(app: AppHandle, rounds: u32) -> Result<(), String> {
    if !(MIN_DIRECTOR_TOOL_ROUNDS..=MAX_DIRECTOR_TOOL_ROUNDS).contains(&rounds) {
        return Err(format!(
            "导演工具调用轮数上限必须在 {MIN_DIRECTOR_TOOL_ROUNDS}–{MAX_DIRECTOR_TOOL_ROUNDS} 之间"
        ));
    }
    let store = crate::config::settings_store(&app).map_err(|e| e.to_string())?;
    store.set(
        crate::config::keys::GOD_AGENT_DIRECTOR_TOOL_ROUNDS.to_string(),
        serde_json::Value::from(rounds),
    );
    store.save().map_err(|e| e.to_string())?;
    Ok(())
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
    let (save_id, generation) = current_game_state(&state).await;
    core.director
        .sync_state(&state.db, save_id, generation)
        .await?;

    if !rebuild.unwrap_or(false) {
        if let Some(context) = core.director.last_context().await {
            return Ok(context);
        }
    }

    let window = core.config_snapshot().recent_window;
    let assembled = {
        let game_status = game_status_handle(&state).await;
        let guard = game_status.lock().await;
        DirectorAgent::assemble(&guard, window)
    };
    let (provider, model) = match slot_snapshot(&core.director.llm).await {
        Some(llm) => (
            Some(llm.config().provider.clone()),
            Some(llm.config().model.clone()),
        ),
        None => (None, None),
    };
    Ok(core
        .director
        .rebuild_context(assembled, provider, model)
        .await)
}

#[tauri::command]
pub async fn director_get_tool_history(
    state: State<'_, AppState>,
) -> Result<Vec<crate::ai_service::god_agent::director::DirectorMessage>, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let (save_id, generation) = current_game_state(&state).await;
    core.director
        .sync_state(&state.db, save_id, generation)
        .await?;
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
            avatar: subject.portrait_path().ok(),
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
    expected_profile_id: String,
) -> Result<PhotoPrompt, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "摄影服务不可用：未配置可用的对话模型".to_string())?;
    let view = photo_view(&app, &state).await;
    let time = state.game_clock.sense_string();
    photography::compose(
        &app,
        &core,
        &view,
        &role_ids,
        time,
        &extra,
        screenshot,
        &expected_profile_id,
    )
    .await
    .map_err(|e| e.to_string())
}

/// 拍摄并暂存，返回预览 data URL；`role_ids` 为参与准确参考的角色。
#[tauri::command]
pub async fn photography_shoot(
    app: AppHandle,
    state: State<'_, AppState>,
    prompt: PhotoPrompt,
    role_ids: Vec<i32>,
    expected_profile_id: String,
) -> Result<String, String> {
    let view = photo_view(&app, &state).await;
    let lines = view.recent_lines(ALBUM_LINES);
    let scene_name = photography::scene_name(view.scene_id.as_deref());
    let subjects: Vec<PhotoSubject> = view
        .subjects
        .into_iter()
        .filter(|s| role_ids.contains(&s.role_id))
        .collect();
    photography::shoot(
        &app,
        &prompt,
        &subjects,
        scene_name,
        lines,
        &expected_profile_id,
    )
    .await
    .map_err(|e| e.to_string())
}

/// 构图前前端是否需要隐藏界面截图。
#[tauri::command]
pub fn photography_screenshot_enabled(app: AppHandle) -> bool {
    photography::screenshot_enabled(&app)
}

#[tauri::command]
pub async fn photography_save_to_album(
    app: AppHandle,
    title: String,
) -> Result<AlbumPhoto, String> {
    let photo = photography::save_pending(&title)
        .await
        .map_err(|e| e.to_string())?;
    crate::achievements::spawn_unlock(&app, "photo_saved");
    let count =
        tauri::async_runtime::spawn_blocking(crate::ai_service::image_generation::album::list)
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?
            .len();
    if count >= 10 {
        crate::achievements::spawn_unlock(&app, "photo_ten");
    }
    Ok(photo)
}

#[tauri::command]
pub async fn photography_discard() {
    photography::discard_pending().await;
}
