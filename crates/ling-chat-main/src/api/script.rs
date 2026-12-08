//! Tauri IPC commands for script/story mode.
//!
//! Replaces Python's WebSocket-based script communication.
//! Frontend calls these via `invoke()` instead of `/v1/chat/script/*` HTTP endpoints.

use std::sync::atomic::Ordering;

use crate::AppState;
use crate::ai_service::game_system::script_engine::ScriptManager;
use crate::ai_service::game_system::script_engine::events::ScriptContext;
use serde::Serialize;
use tauri::{AppHandle, Manager};

// ============================================================
// Response types
// ============================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ScriptSummary {
    pub script_name: String,
    pub description: String,
    pub folder_key: String,
    pub intro_chapter: String,
    /// 来源："game" 或提供该剧本的插件 id。
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
}

fn summary_of(s: &crate::ai_service::types::ScriptStatus) -> ScriptSummary {
    ScriptSummary {
        script_name: s.name.clone(),
        description: s.description.clone(),
        folder_key: s.folder_key.clone(),
        intro_chapter: s.intro_chapter.clone(),
        source: s.plugin_id.clone().unwrap_or_else(|| "game".to_string()),
        plugin_id: s.plugin_id.clone(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ScriptListResponse {
    pub scripts: Vec<ScriptSummary>,
}

// ============================================================
// Tauri commands
// ============================================================

#[tauri::command]
pub async fn list_scripts(app: AppHandle) -> Result<ScriptListResponse, String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    let scripts: Vec<ScriptSummary> = service
        .script_manager
        .all_scripts
        .values()
        .map(summary_of)
        .collect();

    Ok(ScriptListResponse { scripts })
}

#[tauri::command]
pub async fn list_standalone_scripts(app: AppHandle) -> Result<ScriptListResponse, String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    let scripts: Vec<ScriptSummary> = service
        .script_manager
        .all_scripts
        .values()
        .filter(|s| !s.adventure.is_adventure)
        .map(summary_of)
        .collect();

    Ok(ScriptListResponse { scripts })
}

/// 中止剧本引擎任务，并断开它挂起的输入通道。
async fn stop_script_engine(app: &AppHandle) {
    crate::ai_service::god_agent::auto_story::runtime::invalidate(app).await;
    let state = app.state::<AppState>();

    // 先把句柄取出来并放掉 script_task 的锁，再等任务真正退出：
    // 否则旧引擎可能在复位之后才落下最后一笔。
    let handle = state.script_task.lock().await.take();
    if let Some(handle) = handle {
        handle.abort();
        let _ = handle.await;
    }

    let mut ch = state.script_channels.lock().await;
    let _ = ch.input_tx.take();
    let _ = ch.choice_tx.take();
    ch.choice_allow_free = false;
}

/// 结束当前剧本会话：停引擎，并把 `script_status` 与 `is_running` 一起归零。
pub(crate) async fn abort_running_script(app: &AppHandle) {
    stop_script_engine(app).await;

    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    service
        .script_manager
        .is_running
        .store(false, Ordering::SeqCst);
    service.game_status.lock().await.script_status = None;
}

/// 在后台任务中执行剧本（含羁绊完成处理），并把任务句柄登记到 AppState。
/// 新引擎起跑前先中止上一个登记的引擎并清理其输入通道。
pub(crate) async fn spawn_script_execution(
    app: AppHandle,
    script: crate::ai_service::types::ScriptStatus,
) {
    let state = app.state::<AppState>();

    stop_script_engine(&app).await;

    // Clone shared handles for the background task
    let ai_service = state.ai_service.clone();
    let channels = state.script_channels.clone();
    let db = state.db.clone();
    let data_dir = state.ai_service.lock().await.data_dir.clone();
    let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm).await;
    let achievement_manager = state.achievement_manager.clone();

    // Lock AIService briefly to extract needed data
    let (game_status, config, is_running) = {
        let service = ai_service.lock().await;
        (
            service.game_status.clone(),
            service.config.clone(),
            service.script_manager.is_running.clone(),
        )
    };

    // `app` 仍需被 `state` 借用（登记任务句柄要用），后台任务持有一份克隆
    let task_app = app.clone();
    let handle = tokio::spawn(async move {
        let mut ctx = ScriptContext {
            db: &db,
            data_dir: &data_dir,
            app: &task_app,
            game_status,
            config: &config,
            llm: llm.as_ref(),
            channels,
            is_preview: false,
            generation_guard: None,
            immediate_environment: None,
        };

        match ScriptManager::execute_script(&script, &mut ctx, &is_running).await {
            Ok(()) => {
                // Handle adventure completion (achievements, chained unlocks)
                if script.adventure.is_adventure {
                    super::adventure::handle_adventure_completion(
                        &db,
                        &achievement_manager,
                        &task_app,
                        &ai_service,
                        &script.folder_key,
                        &script.adventure.completion_achievements,
                        &script.name,
                    )
                    .await;
                }
                tracing::info!("[ScriptAPI] 剧本执行完成")
            },
            Err(e) => tracing::error!("[ScriptAPI] 剧本执行错误: {}", e),
        }
    });

    *state.script_task.lock().await = Some(handle);
}

#[tauri::command]
pub async fn start_script(app: AppHandle, script_name: String) -> Result<(), String> {
    let _director_guard = crate::api::director::lock_session_change(&app).await?;
    let script = {
        let state = app.state::<AppState>();
        let service = state.ai_service.lock().await;
        ensure_no_script_running(&service)?;
        service
            .script_manager
            .all_scripts
            .get(&script_name)
            .ok_or_else(|| format!("剧本不存在: '{}'", script_name))?
            .clone()
    };

    spawn_script_execution(app, script).await;

    Ok(())
}

/// 结束当前正在运行的剧本（放弃本次进度，不记为完成）。
#[tauri::command]
pub async fn stop_script(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = match state.god_agent.as_ref() {
        Some(core) => Some(core.director.save_gate.clone().lock_owned().await),
        None => None,
    };
    let handle = crate::ai_service::tools::game_status_handle(&app).await;
    let automatic = handle.lock().await.auto_story.enabled;
    abort_running_script(&app).await;
    if automatic {
        let gs = handle.lock().await;
        if let Some(save_id) = gs.active_save_id {
            crate::db::managers::save_repo::SaveRepo::sync_lines(
                &state.db,
                save_id,
                &gs.line_list,
                false,
            )
            .await
            .map_err(|e| format!("保存已发生的剧情失败：{e}"))?;
        }
        crate::ai_service::god_agent::auto_story::runtime::persist(&app, &gs)
            .await
            .map_err(|e| format!("保存剧情停止状态失败：{e}"))?;
    }
    tracing::info!("[ScriptAPI] 当前剧本已中止");
    Ok(())
}

/// 剧本互斥：同一时间只允许一个剧本在跑。羁绊剧情与独立剧本共用这把锁。
/// `is_running` 也覆盖剧本编辑器的试玩，试玩期间同样不该起跑正式剧本。
pub(crate) fn ensure_no_script_running(
    service: &crate::ai_service::service::AIService,
) -> Result<(), String> {
    if service.script_manager.is_running.load(Ordering::SeqCst) {
        return Err("已有剧本正在运行，请先结束当前剧本".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn script_submit_input(app: AppHandle, input: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut channels = state.script_channels.lock().await;

    if let Some(tx) = channels.input_tx.take() {
        let _ = tx.send(input);
        return Ok(());
    }

    if channels.choice_allow_free
        && let Some(tx) = channels.choice_tx.take()
    {
        channels.choice_allow_free = false;
        let _ = tx.send(input);
        return Ok(());
    }

    if channels.choice_tx.is_some() {
        return Err("当前的选项不接受自由输入，请点击一个选项".to_string());
    }

    Err("当前没有等待输入的脚本事件".to_string())
}

#[tauri::command]
pub async fn script_submit_choice(app: AppHandle, choice: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut channels = state.script_channels.lock().await;
    match channels.choice_tx.take() {
        Some(tx) => {
            channels.choice_allow_free = false;
            let _ = tx.send(choice);
            Ok(())
        },
        _ => Err("当前没有等待选择的脚本事件".to_string()),
    }
}
