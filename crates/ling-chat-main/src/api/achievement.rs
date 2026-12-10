use tauri::AppHandle;
use tauri::Emitter;

use crate::AppState;
use crate::achievements::types::AchievementCategoryView;

#[tauri::command]
pub async fn get_achievement_tree(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<AchievementCategoryView>, String> {
    let mgr = state.achievement_manager.lock().await;
    Ok(mgr.get_tree())
}

#[tauri::command]
pub async fn unlock_achievement(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    achievement_id: String,
) -> Result<(), String> {
    // 与剧本事件的成就解锁共用 unlock_and_emit，行为一致（落盘 + 推送）
    crate::achievements::unlock_and_emit(&app, state.achievement_manager.as_ref(), &achievement_id)
        .await?;
    Ok(())
}

/// 增加计数型成就的进度，到达目标时自动解锁并广播
#[tauri::command]
pub async fn increment_achievement_progress(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    achievement_id: String,
    amount: Option<u32>,
) -> Result<(), String> {
    let mut mgr = state.achievement_manager.lock().await;
    let unlocked = mgr.increment_progress(&achievement_id, amount.unwrap_or(1).max(1));
    // 计数未达目标时 increment_progress 不会落盘，这里补存一次，避免重启后进度回退
    mgr.save();
    if let Some(achievement) = unlocked {
        app.emit("achievement:unlocked", &achievement)
            .map_err(|e| format!("发送成就事件失败: {e}"))?;
    }
    Ok(())
}

/// 重置指定成就的进度（成就页的测试入口）
#[tauri::command]
pub async fn reset_achievements(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    state.achievement_manager.lock().await.reset(&ids);
    Ok(())
}
