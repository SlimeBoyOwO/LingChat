//! 背包：前端读取当前会话的物品，使用物品后让 AI 做出回应。

use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::game_system::status_ops::inventory::{self, InventoryItem};
use crate::ai_service::tools::game_status_handle;
use crate::api::chat::trigger_ai_response;

/// 当前会话背包里的全部物品。
#[tauri::command]
pub async fn get_inventory(app: AppHandle) -> Result<Vec<InventoryItem>, String> {
    let gs = game_status_handle(&app).await;
    let items = inventory::items(&gs.lock().await.global_variables);
    Ok(items)
}

/// 使用一件物品：扣掉一个，把「用掉了什么」写进上下文，并拉起一轮 AI 回复。
#[tauri::command]
pub async fn use_inventory_item(
    app: AppHandle,
    name: String,
) -> Result<Vec<InventoryItem>, String> {
    let state = app.state::<AppState>();
    let gs = game_status_handle(&app).await;
    let items = {
        let mut gs = gs.lock().await;
        if gs.script_status.is_some() {
            return Err("剧本进行中，暂时不能使用背包物品".to_string());
        }
        let name = name.trim();
        let description = inventory::items(&gs.global_variables)
            .into_iter()
            .find(|item| item.name == name)
            .map(|item| item.description)
            .unwrap_or_default();
        inventory::take(&mut gs.global_variables, name, 1)?;
        let player = gs.player.user_name.clone();
        let hint = if description.is_empty() {
            format!("{player} 使用了背包里的「{name}」。请结合这个物品做出回应。")
        } else {
            format!("{player} 使用了背包里的「{name}」（{description}）。请结合这个物品做出回应。")
        };
        gs.add_system_hint_line(&state.db, &hint)
            .await
            .map_err(|e| format!("写入使用物品的提示失败: {e}"))?;
        gs.persist_inventory_if_bound(&state.db).await;
        inventory::items(&gs.global_variables)
    };
    if let Err(e) = app.emit(inventory::INVENTORY_CHANGED_EVENT, &items) {
        tracing::warn!("广播背包变更事件失败: {e}");
    }
    trigger_ai_response(app, None, false).await?;
    Ok(items)
}
