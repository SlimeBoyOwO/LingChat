//! 导演 Agent 的 Tauri 命令层（director_*）。
//!
//! 只做转接，不写业务逻辑；闸门函数放这一层（需要 AppState），被循环核心与状态调度共用。

use std::sync::Arc;

use tauri::State;
use tauri::ipc::Channel;

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::director::event_tools::gate_allows;
use crate::ai_service::god_agent::director::{
    DirectorAgent, DirectorAgentEvent, DirectorContext, DirectorMessage, DirectorState,
    DraftSnapshot,
};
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
        draft_enabled: false,
        mode: DraftSnapshot { state: "idle".to_string(), draft: None, error: None },
        interval: 5,
    }
}

#[tauri::command]
pub async fn director_get_state(state: State<'_, AppState>, app: tauri::AppHandle) -> Result<DirectorState, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(unavailable());
    };
    let save_id = current_save_id(&state).await;
    // 生成中不允许切档：先拦一次，再同步
    if let Err(e) = core.director.assert_can_switch_save().await {
        tracing::warn!("导演切档被拒: {e}");
    } else if let Err(e) = core.director.sync_save(&state.db, save_id).await {
        tracing::warn!("导演会话同步存档失败: {e}");
    }
    let (save_id, running, messages, mode, interval, draft_enabled) =
        core.director.state_snapshot().await;
    let _ = gate_allows(&app).await;
    Ok(DirectorState {
        available: slot_snapshot(&core.llm).await.is_some(),
        save_bound: save_id.is_some(),
        save_id,
        running,
        messages,
        draft_enabled,
        mode,
        interval,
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
    let llm = slot_snapshot(&core.llm)
        .await
        .ok_or_else(|| "导演服务不可用：未配置可用的对话模型".to_string())?;
    let provider = Some(llm.config().provider.clone());
    let model = Some(llm.config().model.clone());

    let save_id = current_save_id(&state).await;
    let turn = core.director.begin_turn(&state.db, save_id, message).await?;
    let user_id = turn.user_id;

    let window = core.config_snapshot().recent_window;
    let (request, _context) = {
        let gs = game_status_handle(&state).await;
        let guard = gs.lock().await;
        core.director
            .build_request(&guard, window, provider, model)
            .await
    };

    // 闸门判定在这一层算好，循环内不再判断
    let tools_enabled = gate_allows(&app).await;
    let db = state.db.clone();
    let core_for_task = core.clone();
    let app_for_task = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        core_for_task
            .director
            .run_chat(db, app_for_task, channel, request, turn, tools_enabled)
            .await;
    });
    core.director.set_task(handle).await;

    // 这一轮结束后判断要不要生成小剧本
    spawn_draft_check(core.clone(), app.clone());
    Ok(user_id)
}

fn spawn_draft_check(core: Arc<crate::ai_service::god_agent::GodAgentCore>, app: tauri::AppHandle) {
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        // 生成要等主对话空闲：不持有主对话的锁，只等运行位清掉
        for _ in 0..600 {
            if !core.director.is_running().await {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let free_dialogue = {
            let state = app.state::<AppState>();
            let gs = game_status_handle(&state).await;
            let free = gs.lock().await.script_status.is_none();
            free
        };
        if !core.director.should_generate(free_dialogue).await {
            return;
        }
        let Some(token) = core.director.begin_generate().await else {
            return;
        };
        core.director
            .generate_draft(app.clone(), token, core.llm.clone())
            .await;
    });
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
    let save_id = current_save_id(&state).await;
    core.director.sync_save(&state.db, save_id).await?;

    if !rebuild.unwrap_or(false)
        && let Some(context) = core.director.last_context().await
    {
        return Ok(context);
    }

    let window = core.config_snapshot().recent_window;
    let (provider, model) = match slot_snapshot(&core.llm).await {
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
    let save_id = current_save_id(&state).await;
    core.director.sync_save(&state.db, save_id).await?;
    Ok(core.director.tool_history().await)
}

#[tauri::command]
pub async fn director_get_mode(state: State<'_, AppState>) -> Result<ModeState, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(ModeState { enabled: false, interval: 5, draft: unavailable().mode });
    };
    let (enabled, interval, draft) = {
        let mut session = core.director.session.lock().await;
        let slot = crate::ai_service::god_agent::director::core::slot_of(&mut session);
        (slot.enabled, slot.interval, slot.snapshot())
    };
    Ok(ModeState { enabled, interval, draft })
}

#[tauri::command]
pub async fn director_set_mode(
    state: State<'_, AppState>,
    enabled: bool,
    interval: Option<usize>,
) -> Result<DraftSnapshot, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用".to_string())?;
    let current = {
        let mut session = core.director.session.lock().await;
        crate::ai_service::god_agent::director::core::slot_of(&mut session).interval
    };
    Ok(core
        .director
        .set_mode(enabled, interval.unwrap_or(current))
        .await)
}

#[tauri::command]
pub async fn director_get_draft(state: State<'_, AppState>) -> Result<DraftSnapshot, String> {
    let Some(core) = state.god_agent.clone() else {
        return Ok(unavailable().mode);
    };
    Ok(core.director.draft_snapshot().await)
}

#[tauri::command]
pub async fn director_confirm_draft(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<usize, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用".to_string())?;
    core.director.confirm_draft(&state.db, &app).await
}

#[tauri::command]
pub async fn director_discard_draft(state: State<'_, AppState>) -> Result<DraftSnapshot, String> {
    let core = state
        .god_agent
        .clone()
        .ok_or_else(|| "导演服务不可用".to_string())?;
    core.director.discard_draft().await
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeState {
    pub enabled: bool,
    pub interval: usize,
    pub draft: DraftSnapshot,
}

pub async fn _unused(_: &DirectorAgent) {}
