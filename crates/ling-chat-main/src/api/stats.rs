//! 数值：前端读取当前会话的数值，并在设置页编辑数值定义表。

use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::game_system::stat_store::{StatDefinition, StatStore, validate_all};
use crate::ai_service::game_system::status_ops::stats::{self, StatEntry};
use crate::ai_service::tools::game_status_handle;

fn load_definitions() -> Result<Vec<StatDefinition>, String> {
    StatStore::new(&crate::api::data_dir())
        .load_all()
        .map_err(|e| format!("读取数值定义失败: {e}"))
}

/// 当前会话的全部数值（定义 + 当前值）。
#[tauri::command]
pub async fn get_stats(app: AppHandle) -> Result<Vec<StatEntry>, String> {
    let definitions = load_definitions()?;
    let gs = game_status_handle(&app).await;
    let entries = stats::entries(&gs.lock().await.global_variables, &definitions);
    Ok(entries)
}

/// 数值定义表（设置页用）。
#[tauri::command]
pub async fn get_stat_definitions() -> Result<Vec<StatDefinition>, String> {
    load_definitions()
}

/// 保存数值定义表：校验后写盘，并清掉存档里已不存在数值的残留值。
#[tauri::command]
pub async fn save_stat_definitions(
    app: AppHandle,
    definitions: Vec<StatDefinition>,
) -> Result<Vec<StatEntry>, String> {
    let definitions: Vec<StatDefinition> = definitions
        .into_iter()
        .map(|mut definition| {
            definition.key = definition.key.trim().to_string();
            definition.name = definition.name.trim().to_string();
            definition.description = definition.description.trim().to_string();
            definition.unit = definition.unit.trim().to_string();
            definition
        })
        .collect();
    validate_all(&definitions)?;
    StatStore::new(&crate::api::data_dir())
        .save_all(&definitions)
        .map_err(|e| format!("保存数值定义失败: {e}"))?;

    let state = app.state::<AppState>();
    let gs = game_status_handle(&app).await;
    let entries = {
        let mut gs = gs.lock().await;
        if stats::retain_known(&mut gs.global_variables, &definitions) {
            gs.persist_stats_if_bound(&state.db).await;
        }
        stats::entries(&gs.global_variables, &definitions)
    };
    if let Err(e) = app.emit(stats::STATS_CHANGED_EVENT, &entries) {
        tracing::warn!("广播数值变更事件失败: {e}");
    }
    Ok(entries)
}
