use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::ChatCancelHandle;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::message_system::events;
use crate::ai_service::types::{GameLine, LineAttributeExt, LineBase};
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

        // 剧本模式暂不支持回溯：截断台词不会回退剧本变量与进度，会造成状态错位。
        // TODO+shadow01a：剧本模式的回溯太麻烦了，我们先放放。
        if gs.script_status.is_some() {
            return Err("剧本模式下暂不支持对话回溯".to_string());
        }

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

    // 回溯可能由任意窗口发起，其余窗口持有独立的 store 实例，不会随返回值更新；
    // 广播剩余台词，让所有窗口各自重建本地历史。
    if let Err(e) = events::emit(&app, "chat:history-rolled-back", &init_lines) {
        tracing::warn!("广播回溯结果失败: {e}");
    }

    Ok(init_lines)
}

/// 轮次台词编辑项：编辑弹窗提交的一条角色台词。
///
/// 提交顺序与弹窗打开时本轮角色台词的顺序一一对应，删除与新增都不挪动其它行的位置。
#[derive(Debug, Deserialize)]
pub struct RoundAssistantLineEdit {
    /// 该句的说话角色；新增行缺省时沿用本轮最后一个角色的信息。
    #[serde(default)]
    pub sender_role_id: Option<i32>,
    #[serde(default)]
    pub display_name: Option<String>,
    /// None = 正文未修改。历史展示剥掉了大括号内容，原样回传会丢掉原文。
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub emotion: Option<String>,
    #[serde(default)]
    pub action_content: Option<String>,
    /// 该行已被删除，对应位置上的旧台词不落回台词表。
    #[serde(default)]
    pub deleted: bool,
}

/// 编辑某一轮对话的台词：玩家发言与角色台词（可增删），返回编辑后的台词表。
///
/// 保存后刷新记忆、同步存档，并广播 `chat:history-edited` 让各窗口重建历史。
#[tauri::command]
pub async fn edit_round_lines(
    app: AppHandle,
    message_seq: u32,
    player_content: Option<String>,
    assistant_lines: Vec<RoundAssistantLineEdit>,
) -> Result<Vec<GameLineInit>, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    // 串行化：等正在生成的回合收尾，避免流式写入与整表替换交叉
    let gen_lock = state.generation_lock.clone();
    let _lock = gen_lock.lock().await;

    let remaining = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        if gs.script_status.is_some() {
            return Err("剧本模式下暂不支持编辑台词".to_string());
        }

        let start = locate_player_line(&gs.line_list, message_seq)
            .ok_or_else(|| format!("未找到序号为 {message_seq} 的玩家消息"))?;
        if !is_player_line(&gs.line_list[start]) {
            return Err(format!("序号为 {message_seq} 的台词不是玩家消息"));
        }
        let end = (start + 1..gs.line_list.len())
            .find(|&i| is_player_line(&gs.line_list[i]))
            .unwrap_or(gs.line_list.len());

        if let Some(content) = &player_content {
            let content = content.trim();
            if content.is_empty() {
                return Err("玩家消息不能为空".to_string());
            }
            gs.line_list[start].base.content = content.to_string();
        }

        // 编辑项按位置对应：前 N 项依次对应本轮原有的 N 条角色台词，删除行保留占位；
        // 超出 N 的项是新增台词。清空正文同样按删除处理。
        let editable: Vec<usize> = (start + 1..end)
            .filter(|&i| is_character_line(&gs.line_list[i]))
            .collect();
        let new_edits = &assistant_lines[editable.len().min(assistant_lines.len())..];
        let last_old = editable.last().copied();

        let fallback_role_id = last_old
            .and_then(|i| gs.line_list[i].base.sender_role_id)
            .or(gs.current_role_id);
        let mut fallback_name = last_old.and_then(|i| gs.line_list[i].base.display_name.clone());
        if !new_edits.is_empty()
            && fallback_name.is_none()
            && let Some(role_id) = fallback_role_id
        {
            fallback_name = gs
                .get_role(&db, role_id)
                .await
                .ok()
                .and_then(|role| role.display_name.clone());
        }
        if !new_edits.is_empty()
            && fallback_role_id.is_none()
            && new_edits.iter().any(|edit| edit.sender_role_id.is_none())
        {
            return Err("无法确定新增台词的角色".to_string());
        }

        let default_perceived = last_old
            .map(|i| gs.line_list[i].perceived_role_ids.clone())
            .unwrap_or_else(|| gs.present_role_ids.iter().copied().collect());
        let new_lines: Vec<GameLine> = new_edits
            .iter()
            .filter(|edit| {
                !edit.deleted
                    && edit
                        .content
                        .as_deref()
                        .is_some_and(|c| !c.trim().is_empty())
            })
            .map(|edit| {
                new_assistant_line(
                    edit,
                    fallback_role_id,
                    fallback_name.as_deref(),
                    &default_perceived,
                )
            })
            .collect();

        // 已有行原地改写或删除，新增行插在本轮最后一条角色台词之后
        let insert_old = editable.last().map_or(end, |i| i + 1);
        gs.line_list = apply_round_line_edits(
            std::mem::take(&mut gs.line_list),
            &editable,
            &assistant_lines,
            new_lines,
            insert_old,
        );

        gs.role_manager.invalidate_memory_history();
        gs.role_manager.rewind_memory_pointers(start).await;
        gs.refresh_memories(&db)
            .await
            .map_err(|e| format!("刷新记忆失败: {e}"))?;

        if let Some(save_id) = gs.active_save_id {
            let synced = SaveRepo::sync_lines(&db, save_id, &gs.line_list, false)
                .await
                .map_err(|e| format!("同步存档失败: {e}"))?;
            SaveRepo::bind_line_ids(&mut gs.line_list, &synced);
        }

        gs.line_list.clone()
    };

    let init_lines = to_init_lines(&remaining);
    if let Err(e) = events::emit(&app, "chat:history-edited", &init_lines) {
        tracing::warn!("广播编辑结果失败: {e}");
    }
    tracing::info!(
        "编辑第 {message_seq} 轮对话完成，剩余台词 {} 条",
        init_lines.len()
    );

    Ok(init_lines)
}

/// 把编辑项落到台词表上。
///
/// `editable` 是本轮原有角色台词的下标，`edits` 前 `editable.len()` 项与之按位置一一对应
/// （删除项保留占位，避免删一条就把后面的行错开），超出部分是新增台词 `new_lines`。
/// 旁白、系统提示、工具行不在 `editable` 里，原样保留。
fn apply_round_line_edits(
    old: Vec<GameLine>,
    editable: &[usize],
    edits: &[RoundAssistantLineEdit],
    mut new_lines: Vec<GameLine>,
    insert_at: usize,
) -> Vec<GameLine> {
    let mut out: Vec<GameLine> = Vec::with_capacity(old.len() + new_lines.len());
    let mut old_pos = 0usize;
    let mut inserted = false;
    for (idx, mut line) in old.into_iter().enumerate() {
        if insert_at == idx {
            out.append(&mut new_lines);
            inserted = true;
        }
        if old_pos < editable.len() && editable[old_pos] == idx {
            old_pos += 1;
            let Some(edit) = edits.get(old_pos - 1) else {
                out.push(line);
                continue;
            };
            let blank = edit.content.as_deref().is_some_and(|c| c.trim().is_empty());
            if edit.deleted || blank {
                continue;
            }
            apply_assistant_edit(&mut line, edit);
            out.push(line);
        } else {
            out.push(line);
        }
    }
    if !inserted {
        out.append(&mut new_lines);
    }
    out
}

/// 第 `message_seq` 条玩家消息在台词表中的下标（旁白等提示行同样计入序号）。
fn locate_player_line(lines: &[GameLine], message_seq: u32) -> Option<usize> {
    let mut count = 0u32;
    lines.iter().position(|line| {
        if matches!(line.attribute(), LineAttribute::User) {
            count += 1;
            count == message_seq
        } else {
            false
        }
    })
}

/// 玩家消息行：User 属性、带发送者，且不是旁白/系统/剧情提示。
///
/// 提示行的发送者在自由聊天里为空，在剧本残留台词里是旧哨兵 0，只靠发送者判会串轮次边界。
fn is_player_line(line: &GameLine) -> bool {
    matches!(line.attribute(), LineAttribute::User)
        && line.base.sender_role_id.is_some()
        && !line
            .base
            .content
            .starts_with(crate::utils::prompt::NARRATION_TAG)
}

/// 可编辑的角色台词行：带角色且正文可见的助手台词。
/// 工具载体与旁白没有发送者；只含大括号内容的行在历史里不展示。
fn is_character_line(line: &GameLine) -> bool {
    matches!(line.attribute(), LineAttribute::Assistant)
        && line.base.sender_role_id.is_some()
        && !strip_braces(&line.base.content).is_empty()
}

/// 去掉 `{...}` 系统注入内容，与前端历史展示的过滤规则一致。
fn strip_braces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_brace = false;
    for ch in text.chars() {
        match ch {
            '{' if !in_brace => in_brace = true,
            '}' if in_brace => in_brace = false,
            _ if !in_brace => out.push(ch),
            _ => {},
        }
    }
    out.trim().to_string()
}

/// 用编辑项改写已有台词行；正文、情感或动作变化时作废已生成的语音。
fn apply_assistant_edit(line: &mut GameLine, edit: &RoundAssistantLineEdit) {
    if let Some(content) = edit.content.as_deref().map(str::trim)
        && content != line.base.content
    {
        line.base.content = content.to_string();
        line.base.audio_file = None;
        line.base.tts_content = None;
    }

    let emotion = edit
        .emotion
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if edit.emotion.is_some() && emotion != line.base.predicted_emotion.as_deref() {
        line.base.original_emotion = emotion.map(str::to_string);
        line.base.predicted_emotion = emotion.map(str::to_string);
        line.base.audio_file = None;
    }

    let action = edit
        .action_content
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if edit.action_content.is_some() && action != line.base.action_content.as_deref() {
        line.base.action_content = action.map(str::to_string);
        line.base.audio_file = None;
    }

    if let Some(role_id) = edit.sender_role_id {
        line.base.sender_role_id = Some(role_id);
    }
    if let Some(name) = edit
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        line.base.display_name = Some(name.to_string());
    }
}

/// 构造一条新增的角色台词行。
fn new_assistant_line(
    edit: &RoundAssistantLineEdit,
    fallback_role_id: Option<i32>,
    fallback_name: Option<&str>,
    perceived_role_ids: &[i32],
) -> GameLine {
    let emotion = edit
        .emotion
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let action = edit
        .action_content
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let display_name = edit
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| fallback_name.map(str::to_string));
    GameLine::from_base(
        LineBase {
            content: edit
                .content
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .to_string(),
            original_emotion: emotion.clone(),
            predicted_emotion: emotion,
            action_content: action,
            attribute: LineAttributeExt(LineAttribute::Assistant),
            sender_role_id: edit.sender_role_id.or(fallback_role_id),
            display_name,
            ..Default::default()
        },
        perceived_role_ids.to_vec(),
    )
}

/// 仅当停止槽位仍属于本轮时才清空，避免误删下一轮刚装上的句柄。
pub(super) async fn clear_cancel_slot(
    slot: &Arc<tokio::sync::Mutex<Option<ChatCancelHandle>>>,
    snapshot_len: &Arc<AtomicUsize>,
) {
    let mut guard = slot.lock().await;
    if guard
        .as_ref()
        .is_some_and(|h| Arc::ptr_eq(&h.snapshot_len, snapshot_len))
    {
        *guard = None;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: i32, attribute: LineAttribute, sender: Option<i32>, content: &str) -> GameLine {
        GameLine::from_base(
            LineBase {
                id: Some(id),
                content: content.to_string(),
                attribute: LineAttributeExt(attribute),
                sender_role_id: sender,
                display_name: sender.map(|_| "角色".to_string()),
                ..Default::default()
            },
            vec![],
        )
    }

    fn edit(content: Option<&str>, deleted: bool) -> RoundAssistantLineEdit {
        RoundAssistantLineEdit {
            sender_role_id: Some(7),
            display_name: None,
            content: content.map(str::to_string),
            emotion: None,
            action_content: None,
            deleted,
        }
    }

    /// 台词表摘要：按 (id, 正文) 比对，删除是否落在正确的行上一眼可见
    fn shape(lines: &[GameLine]) -> Vec<(Option<i32>, String)> {
        lines
            .iter()
            .map(|l| (l.base.id, l.base.content.clone()))
            .collect()
    }

    /// 一轮：玩家 + 三条角色台词 + 下一条玩家消息
    fn round() -> (Vec<GameLine>, Vec<usize>) {
        let lines = vec![
            line(0, LineAttribute::User, Some(0), "玩家发言"),
            line(1, LineAttribute::Assistant, Some(7), "甲"),
            line(2, LineAttribute::Assistant, Some(7), "乙"),
            line(3, LineAttribute::Assistant, Some(7), "丙"),
            line(4, LineAttribute::User, Some(0), "下一轮"),
        ];
        (lines, vec![1, 2, 3])
    }

    #[test]
    fn 删除中间行只删掉那一行() {
        let (old, editable) = round();
        let edits = vec![edit(None, false), edit(None, true), edit(None, false)];
        let out = apply_round_line_edits(old, &editable, &edits, vec![], 4);
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(1), "甲".into()),
                (Some(3), "丙".into()),
                (Some(4), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 清空正文等同于删除() {
        let (old, editable) = round();
        let edits = vec![
            edit(None, false),
            edit(Some("   "), false),
            edit(None, false),
        ];
        let out = apply_round_line_edits(old, &editable, &edits, vec![], 4);
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(1), "甲".into()),
                (Some(3), "丙".into()),
                (Some(4), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 全部删除后只剩玩家行() {
        let (old, editable) = round();
        let edits = vec![edit(None, true), edit(None, true), edit(None, true)];
        let out = apply_round_line_edits(old, &editable, &edits, vec![], 4);
        assert_eq!(
            shape(&out),
            vec![(Some(0), "玩家发言".into()), (Some(4), "下一轮".into()),]
        );
    }

    #[test]
    fn 改写首条并新增一条() {
        let (old, editable) = round();
        let edits = vec![
            edit(Some("甲改"), false),
            edit(None, false),
            edit(None, false),
            edit(Some("新增"), false),
        ];
        let new_lines = vec![line(-1, LineAttribute::Assistant, Some(7), "新增")];
        let out = apply_round_line_edits(old, &editable, &edits, new_lines, 4);
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(1), "甲改".into()),
                (Some(2), "乙".into()),
                (Some(3), "丙".into()),
                (Some(-1), "新增".into()),
                (Some(4), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 删除中间行同时末尾新增() {
        let (old, editable) = round();
        let edits = vec![
            edit(None, false),
            edit(None, true),
            edit(None, false),
            edit(Some("新增"), false),
        ];
        let new_lines = vec![line(-1, LineAttribute::Assistant, Some(7), "新增")];
        let out = apply_round_line_edits(old, &editable, &edits, new_lines, 4);
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(1), "甲".into()),
                (Some(3), "丙".into()),
                (Some(-1), "新增".into()),
                (Some(4), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 旁白行与工具行原样保留() {
        let old = vec![
            line(0, LineAttribute::User, Some(0), "玩家发言"),
            line(1, LineAttribute::User, Some(0), "{旁白: 剧本残留的旁白行 }"),
            line(2, LineAttribute::Assistant, Some(7), "甲"),
            line(3, LineAttribute::Assistant, None, ""),
            line(4, LineAttribute::Tool, None, "工具结果"),
            line(5, LineAttribute::User, Some(0), "下一轮"),
        ];
        let edits = vec![edit(Some("甲改"), false)];
        let out = apply_round_line_edits(old, &[2], &edits, vec![], 3);
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(1), "{旁白: 剧本残留的旁白行 }".into()),
                (Some(2), "甲改".into()),
                (Some(3), "".into()),
                (Some(4), "工具结果".into()),
                (Some(5), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 本轮无角色台词时新增落在轮末() {
        let old = vec![
            line(0, LineAttribute::User, Some(0), "玩家发言"),
            line(1, LineAttribute::User, Some(0), "下一轮"),
        ];
        let out = apply_round_line_edits(
            old,
            &[],
            &[edit(Some("新增"), false)],
            vec![line(-1, LineAttribute::Assistant, Some(7), "新增")],
            1,
        );
        assert_eq!(
            shape(&out),
            vec![
                (Some(0), "玩家发言".into()),
                (Some(-1), "新增".into()),
                (Some(1), "下一轮".into()),
            ]
        );
    }

    #[test]
    fn 正文未改动时保留原文大括号内容() {
        let old = vec![
            line(0, LineAttribute::User, Some(0), "玩家发言"),
            line(
                1,
                LineAttribute::Assistant,
                Some(7),
                "你好{系统注入的上下文}",
            ),
        ];
        let out = apply_round_line_edits(old, &[1], &[edit(None, false)], vec![], 2);
        assert_eq!(out[1].base.content, "你好{系统注入的上下文}");
    }

    #[test]
    fn 情感缺省不抹掉已有情感() {
        let mut base = line(1, LineAttribute::Assistant, Some(7), "甲");
        base.base.predicted_emotion = Some("开心".to_string());
        base.base.original_emotion = Some("开心".to_string());
        apply_assistant_edit(&mut base, &edit(Some("甲改"), false));
        assert_eq!(base.base.predicted_emotion.as_deref(), Some("开心"));
        assert_eq!(base.base.original_emotion.as_deref(), Some("开心"));
    }

    #[test]
    fn 旁白行不算玩家行而真实玩家行算() {
        let narration = line(1, LineAttribute::User, Some(0), "{旁白: 剧本残留的旁白行 }");
        let player = line(2, LineAttribute::User, Some(0), "真实玩家发言");
        let system_hint = line(3, LineAttribute::User, None, "{旁白: 系统提示}");
        assert!(!is_player_line(&narration));
        assert!(is_player_line(&player));
        assert!(!is_player_line(&system_hint));
    }

    #[test]
    fn 只含大括号内容的台词行不可编辑() {
        let wrapped = line(1, LineAttribute::Assistant, Some(7), "{系统注入}");
        assert!(!is_character_line(&wrapped));
        assert!(is_character_line(&line(
            2,
            LineAttribute::Assistant,
            Some(7),
            "可见正文",
        )));
    }
}
