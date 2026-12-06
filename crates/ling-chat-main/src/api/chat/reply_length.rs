use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::utils::prompt::{REPLY_LENGTH_VAR_KEY, ReplyLengthMode};

fn reply_length_adjustable(gs: &GameStatus) -> bool {
    gs.script_status.is_none() && gs.current_role_id.is_some() && !gs.line_list.is_empty()
}

#[tauri::command]
pub async fn get_reply_length_mode(app: AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<AppState>();
    // 试玩会话整个 GameStatus 都会在结束时还原，此时读取的档位没有意义
    if state.pending_preview_restore.lock().await.is_some() {
        return Ok(None);
    }
    let svc = state.ai_service.lock().await;
    let gs = svc.game_status.lock().await;
    if !reply_length_adjustable(&gs) {
        return Ok(None);
    }
    Ok(Some(gs.reply_length_mode().as_str().to_string()))
}

#[tauri::command]
pub async fn set_reply_length_mode(app: AppHandle, mode: String) -> Result<String, String> {
    let new_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "short" => ReplyLengthMode::Short,
        "normal" => ReplyLengthMode::Normal,
        "free" => ReplyLengthMode::Free,
        other => return Err(format!("未知的回复台词数量档位：{other}")),
    };

    let state = app.state::<AppState>();
    // 试玩会话会整体快照并还原 GameStatus，此时写入注定被回滚，直接拒绝
    if state.pending_preview_restore.lock().await.is_some() {
        return Err("剧本编辑器试玩中无法调整回复台词数量".to_string());
    }

    let svc = state.ai_service.lock().await;
    let mut gs = svc.game_status.lock().await;

    if gs.script_status.is_some() {
        return Err("剧本模式下无法调整回复台词数量".to_string());
    }
    if !reply_length_adjustable(&gs) {
        return Err("尚未进入对话，无法调整回复台词数量".to_string());
    }
    // 幂等：档位未变化（含变量缺失 + 选「正常」）就不插提示
    if gs.reply_length_mode() == new_mode {
        return Ok(new_mode.as_str().to_string());
    }

    gs.add_system_hint_line(&state.db, new_mode.announce_text())
        .await
        .map_err(|e| format!("写入系统提示台词失败: {e}"))?;
    gs.set_variable(REPLY_LENGTH_VAR_KEY, serde_json::json!(new_mode.as_str()));
    let mode = new_mode.as_str().to_string();
    // 插件也会调这个命令（连上 MC 自动切短档），设置页可能已经挂在 KeepAlive 里，
    // 不广播的话它会一直显示旧档位。先放锁再广播，别让前端处理事件时撞上同一把锁。
    drop(gs);
    drop(svc);
    let _ = app.emit("reply-length:changed", serde_json::json!({ "mode": mode }));
    Ok(mode)
}
