use crate::AppState;
use crate::ai_service::proactive_system::interest_manager::growth_range_for_interval;
use crate::ai_service::proactive_system::types::UserScheduleSettings;
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
pub async fn get_schedules() -> Result<UserScheduleSettings, String> {
    let schedules_path = crate::api::data_dir()
        .join("game_data")
        .join("schedules.json");

    if !schedules_path.exists() {
        return Ok(UserScheduleSettings::default());
    }

    let content = std::fs::read_to_string(&schedules_path)
        .map_err(|e| format!("Failed to read schedules.json: {}", e))?;

    let parsed: UserScheduleSettings = serde_json::from_str(&content).unwrap_or_default();

    Ok(parsed)
}

#[tauri::command]
pub async fn save_schedules(app: AppHandle, data: UserScheduleSettings) -> Result<String, String> {
    let state = app.state::<AppState>();
    let schedules_path = crate::api::data_dir()
        .join("game_data")
        .join("schedules.json");

    let mut before = (0, 0);

    // Read-merge-write: only overwrite fields the frontend actually sent.
    // None means "not provided" — preserve the existing value on disk.
    let merged = if schedules_path.exists() {
        let existing_content = std::fs::read_to_string(&schedules_path)
            .map_err(|e| format!("Failed to read schedules.json: {}", e))?;
        let mut existing: UserScheduleSettings =
            serde_json::from_str(&existing_content).unwrap_or_default();
        before = entry_counts(&existing);
        if data.schedule_groups.is_some() {
            existing.schedule_groups = data.schedule_groups;
        }
        if data.todo_groups.is_some() {
            existing.todo_groups = data.todo_groups;
        }
        if data.important_days.is_some() {
            existing.important_days = data.important_days;
        }
        existing
    } else {
        data
    };

    let after = entry_counts(&merged);
    let content = serde_json::to_string_pretty(&merged)
        .map_err(|e| format!("Failed to serialize schedules data: {}", e))?;

    std::fs::write(&schedules_path, content)
        .map_err(|e| format!("Failed to write schedules.json: {}", e))?;

    // 只有用户编辑走这里（AI 工具直接写文件），条目数增加即视为玩家新写入
    if after.0 > before.0 {
        crate::achievements::unlock_by_id(&app, "first_schedule").await;
    }
    if after.1 > before.1 {
        crate::achievements::unlock_by_id(&app, "first_todo").await;
    }

    tracing::info!(
        "[ScheduleAPI] Schedules saved successfully at {:?}",
        schedules_path
    );

    // 通知其它窗口（TODO 小组件）重新拉取，否则它要等到自己再次打开才看到改动
    let _ = app.emit("schedules:changed", ());

    // Reload settings in the proactive system
    if let Some(proactive) = &state.proactive_system {
        let mut sys = proactive.lock().await;
        sys.reload().await;
    }

    Ok("日程设置已保存！".to_string())
}

/// 预览「期望间隔 → 每轮兴趣增长随机范围」的换算结果。
#[tauri::command]
pub fn preview_proactive_interest_range(minutes: f64) -> (f64, f64) {
    growth_range_for_interval(minutes)
}

#[tauri::command]
pub async fn reload_proactive_system(app: AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    if let Some(proactive) = &state.proactive_system {
        let mut sys = proactive.lock().await;
        sys.reload().await;
        Ok("主动对话系统配置已重载！".to_string())
    } else {
        Err("主动对话系统未运行！".to_string())
    }
}

/// (日程条目数, 待办条目数)
fn entry_counts(data: &UserScheduleSettings) -> (usize, usize) {
    let schedules = data
        .schedule_groups
        .as_ref()
        .map_or(0, |g| g.values().map(|group| group.items.len()).sum());
    let todos = data
        .todo_groups
        .as_ref()
        .map_or(0, |g| g.values().map(|group| group.todos.len()).sum());
    (schedules, todos)
}
