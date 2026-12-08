use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::ChatCancelHandle;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::message_system::events;
use crate::ai_service::types::GameLine;
use crate::api::game::{GameLineInit, compute_user_message_seqs};
use crate::db::entities::line::LineAttribute;
use crate::db::managers::save_repo::SaveRepo;

/// 停止正在生成的自由聊天回合：协作式取消 + 整轮回滚，返回回滚后的台词表。
///
/// 取消只作废旧回合的写入与后续请求，不 abort 任务：任务在令牌置位后自行收尾并
/// 释放生成锁，`chat_stop` 拿到锁后才动台词表，避免与游离写入交叉。
#[tauri::command]
pub async fn chat_stop(app: AppHandle) -> Result<Vec<GameLineInit>, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    let handle = { state.chat_cancel.lock().await.take() };
    let Some(handle) = handle else {
        // 没有回合在跑：原样返回当前台词表，前端只用来复位状态
        let svc = state.ai_service.lock().await;
        let gs = svc.game_status.lock().await;
        return Ok(to_init_lines(&gs.line_list));
    };

    handle.token.cancel();

    // 等被取消的任务真正结束（释放生成锁）后再回滚：任务会把 publisher / consumer
    // 全部 await 到底，因此拿到锁时本轮再无任何写入与 emit，truncate 是最后一次改动。
    let _lock = state.generation_lock.lock().await;

    let remaining = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;
        let snapshot = handle.snapshot_len.load(Ordering::SeqCst);
        if snapshot != usize::MAX && snapshot < gs.line_list.len() {
            rollback_to_snapshot(&mut gs, &db, snapshot).await?;
        }
        gs.line_list.clone()
    };

    events::emit_thinking(&app, false);
    events::emit_status_reset(&app);
    tracing::info!("停止生成：本轮已回滚，剩余台词 {} 条", remaining.len());

    Ok(to_init_lines(&remaining))
}

/// 回溯到第 `message_seq` 条玩家消息之前（1-indexed，含该消息及之后全部移除）。
#[tauri::command]
pub async fn rollback_conversation(
    app: AppHandle,
    message_seq: u32,
) -> Result<Vec<GameLineInit>, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    // 串行化：等待正在进行的消息生成完成再截断
    let gen_lock = state.generation_lock.clone();
    let _lock = gen_lock.lock().await;

    let remaining = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        let mut count = 0u32;
        let idx = gs
            .line_list
            .iter()
            .position(|line| {
                if matches!(line.attribute(), LineAttribute::User) {
                    count += 1;
                    count == message_seq
                } else {
                    false
                }
            })
            .ok_or_else(|| format!("未找到序号为 {message_seq} 的用户消息"))?;

        rollback_to_snapshot(&mut gs, &db, idx).await?;
        gs.line_list.clone()
    };

    let init_lines = to_init_lines(&remaining);
    tracing::info!(
        "回溯对话完成: message_seq={message_seq}, 剩余台词 {} 条",
        init_lines.len()
    );

    Ok(init_lines)
}

/// 仅当停止槽位仍属于本轮时才清空，避免误删下一轮刚装上的句柄。
pub(super) async fn clear_cancel_slot(
    slot: &Arc<tokio::sync::Mutex<Option<ChatCancelHandle>>>,
    snapshot_len: &Arc<AtomicUsize>,
) -> bool {
    let mut guard = slot.lock().await;
    if guard
        .as_ref()
        .is_some_and(|h| Arc::ptr_eq(&h.snapshot_len, snapshot_len))
    {
        *guard = None;
        return true;
    }
    false
}

/// 把台词表截回锚点，并作废记忆、回拨压缩指针、同步存档。
///
/// 调用方必须持有生成锁：拿到锁时被取消或失败的回合已把 publisher 与 consumer
/// 全部 await 到底，truncate 是台词表最后一次改动。
pub(super) async fn rollback_to_snapshot(
    gs: &mut GameStatus,
    db: &sea_orm::DatabaseConnection,
    snapshot: usize,
) -> Result<(), String> {
    gs.role_manager.invalidate_memory_history();
    gs.line_list.truncate(snapshot);
    gs.role_manager.rewind_memory_pointers(snapshot).await;
    gs.refresh_memories(db)
        .await
        .map_err(|e| format!("刷新记忆失败: {e}"))?;
    if let Some(save_id) = gs.active_save_id {
        SaveRepo::sync_lines(db, save_id, &gs.line_list, false)
            .await
            .map_err(|e| format!("同步存档失败: {e}"))?;
    }
    Ok(())
}

/// 本轮锚点之后是否没有任何真实助手台词落下。
///
/// 与生成器落句统计的判据一致：工具调用回填的行 sender 为空，不算真实回复。
/// 锚点未定（`usize::MAX`）时无法判断，按「有回复」处理，避免误伤。
pub(super) async fn round_left_no_reply(
    gs: &Arc<tokio::sync::Mutex<GameStatus>>,
    snapshot: usize,
) -> bool {
    if snapshot == usize::MAX {
        return false;
    }
    let gs = gs.lock().await;
    let snapshot = snapshot.min(gs.line_list.len());
    !gs.line_list[snapshot..].iter().any(|l| {
        matches!(l.attribute(), LineAttribute::Assistant) && l.base.sender_role_id.is_some()
    })
}

/// 台词表转成前端初始化格式（带玩家消息序号）。
pub(super) fn to_init_lines(lines: &[GameLine]) -> Vec<GameLineInit> {
    let seqs = compute_user_message_seqs(lines);
    lines
        .iter()
        .zip(seqs.iter())
        .map(|(gl, &seq)| GameLineInit {
            content: gl.base.content.clone(),
            attribute: gl.base.attribute.as_str().to_string(),
            sender_role_id: gl.base.sender_role_id,
            display_name: gl.base.display_name.clone(),
            original_emotion: gl.base.original_emotion.clone(),
            predicted_emotion: gl.base.predicted_emotion.clone(),
            action_content: gl.base.action_content.clone(),
            audio_file: gl.base.audio_file.clone(),
            perceived_role_ids: gl.perceived_role_ids.clone(),
            user_message_seq: seq,
            thinking: gl.base.thinking.clone(),
            tts_content: gl.base.tts_content.clone(),
        })
        .collect()
}
