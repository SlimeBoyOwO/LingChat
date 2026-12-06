pub mod manager;
pub mod triggers;
pub mod types;

use tauri::Emitter;
use tokio::sync::Mutex;

use crate::achievements::manager::AchievementManager;
use crate::achievements::types::Achievement;

/// 解锁一个成就并向前端广播 `achievement:unlocked` 事件。
///
/// 命令（`api/achievement.rs::unlock_achievement`）与剧本事件
/// （`unlock_achievement` 事件处理器）共用，保证两处行为一致：
/// 解锁即落盘（`AchievementManager::unlock` 内部保存）+ 推送成就弹窗。
/// 返回 None 表示成就不存在或已解锁（不重复广播）。
pub async fn unlock_and_emit(
    app: &tauri::AppHandle,
    manager: &Mutex<AchievementManager>,
    achievement_id: &str,
) -> Result<Option<Achievement>, String> {
    let mut mgr = manager.lock().await;
    if let Some(achievement) = mgr.unlock(achievement_id) {
        app.emit("achievement:unlocked", &achievement)
            .map_err(|e| format!("发送成就事件失败: {}", e))?;
        Ok(Some(achievement))
    } else {
        Ok(None)
    }
}

/// 从任意持有 AppHandle 的位置解锁成就；失败只记日志，不影响调用方流程
pub async fn unlock_by_id(app: &tauri::AppHandle, achievement_id: &str) {
    use tauri::Manager;
    let state = app.state::<crate::AppState>();
    if let Err(e) = unlock_and_emit(app, state.achievement_manager.as_ref(), achievement_id).await {
        tracing::warn!("解锁成就 {achievement_id} 失败: {e}");
    }
}

/// 同步上下文中的解锁入口
pub fn spawn_unlock(app: &tauri::AppHandle, achievement_id: &'static str) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        unlock_by_id(&app, achievement_id).await;
    });
}

/// 角色列表变化后检测是否已有自定义角色
pub async fn check_custom_character(app: &tauri::AppHandle) {
    use tauri::Manager;
    let db = app.state::<crate::AppState>().db.clone();
    match crate::db::role_sync::has_custom_main_role(&db).await {
        Ok(true) => unlock_by_id(app, "custom_character").await,
        Ok(false) => {},
        Err(e) => tracing::warn!("检测自定义角色失败: {e}"),
    }
}
