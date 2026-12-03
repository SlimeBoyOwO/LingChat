use tauri::AppHandle;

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

/// 重置指定成就的进度（成就页的测试入口）
#[tauri::command]
pub async fn reset_achievements(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    state.achievement_manager.lock().await.reset(&ids);
    Ok(())
}
