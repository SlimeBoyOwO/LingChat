//! 永久记忆（MemoryBank）的只读检视命令。
//!
//! 后续若要加写操作（手动触发一次压缩 / 清空某角色记忆 / 重置指针），
//! 也放在本模块，并复用 [`RoleMemorySnapshot`] 作为返回结构，让前端
//! "读 → 写 → 再读"走同一条路径，而不是各写一套。

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::AppState;
use crate::ai_service::game_system::memory::cache::MemoryCacheStats;
use crate::ai_service::game_system::memory::notes::{self, RuntimeNote};
use crate::ai_service::game_system::memory::persistent::MemorySystemSnapshot;
use crate::ai_service::game_system::memory::recall::RecallDebugSnapshot;
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::entities::{memory_note, memory_unit};
use crate::db::managers::memory_note_repo::MemoryNoteRepo;
use crate::db::managers::role_repo::RoleRepo;

/// 最近一次召回的快照，只展示仍属于当前角色与历史的结果。
#[tauri::command]
pub async fn get_memory_recall_snapshot(
    app: tauri::AppHandle,
) -> Result<Option<RecallDebugSnapshot>, String> {
    let state = app.state::<AppState>();
    let snapshot = state.memory_recall.debug_snapshot();
    let status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let status = status.lock().await;
    Ok(snapshot.filter(|snapshot| snapshot.stamp.matches(&status)))
}

/// 角色选择器的一项。刻意只带廉价字段，不含计数与快照
/// （那些要锁 bank 并扫描台词历史，属于详情接口）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDebugRole {
    pub role_id: i32,
    pub display_name: Option<String>,
    /// 该角色的 `PersistentMemorySystem` 是否已创建。
    pub runtime_present: bool,
    /// 运行时缺失或不可用的原因；`None` = 运行时存在且已启用。
    pub runtime_note: Option<&'static str>,
    /// 运行时开关（全局 `use_persistent_memory` 在**创建时**的取值）。
    /// 运行时缺失时为 `None`。
    pub enabled: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDebugOverview {
    pub active_save_id: Option<i32>,
    /// `false` 表示当前是自由对话：压缩照常跑，但记忆只在内存里、**重启即失**。
    pub active_save_persistent: bool,
    pub current_role_id: Option<i32>,
    /// 角色清单是否来自有序的 `onstage_role_ids`；
    /// `false` = 回退到无序的 `present_role_ids`（已排序后返回）。
    pub roles_from_onstage: bool,
    pub roles: Vec<MemoryDebugRole>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleMemorySnapshot {
    pub role_id: i32,
    pub display_name: Option<String>,
    /// 运行时快照：存储真源 + 注入视图 + 压缩状态。
    /// 注意其中嵌套的 `GameMemoryBank` 与 `LlmMessage` 没有 `rename_all`，
    /// 键名保持 snake_case（如 `last_processed_global_idx`）。
    pub runtime: MemorySystemSnapshot,
    /// 组装好、**下一轮请求将以此为基础**的上下文。
    /// 它是"上一次同步时构建的"，因此不含刚发出的那条 user 消息。
    pub context: Vec<LlmMessage>,
}

/// 列出可检视的角色与当前存档上下文。
#[tauri::command]
pub async fn get_memory_debug_overview(
    app: tauri::AppHandle,
) -> Result<MemoryDebugOverview, String> {
    let state = app.state::<AppState>();
    let llm_ready = crate::ai_service::llm::slot_snapshot(&state.chat.llm)
        .await
        .is_some();

    let game_status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let gs = game_status.lock().await;

    let (role_ids, roles_from_onstage) = if !gs.onstage_role_ids.is_empty() {
        (gs.onstage_role_ids.clone(), true)
    } else {
        // present_role_ids 是 HashSet：必须排序，否则手动刷新时顺序会跳。
        let mut ids: Vec<i32> = gs.present_role_ids.iter().copied().collect();
        ids.sort_unstable();
        (ids, false)
    };

    let roles = role_ids
        .into_iter()
        .map(|role_id| {
            let display_name = gs
                .role_manager
                .get_loaded(role_id)
                .and_then(|role| role.display_name.clone());
            let enabled = gs.role_manager.memory_runtime_enabled(role_id);
            let runtime_note = match enabled {
                Some(true) => None,
                Some(false) => Some("global_switch_off"),
                // 运行时缺失：`ensure_memory_bank_system` 在 LLM 槽位为空时直接早退；
                // 另一种是该角色还没进过 `sync_memories` 的 involved_ids。
                None if !llm_ready => Some("no_llm_configured"),
                None => Some("not_synced_yet"),
            };
            MemoryDebugRole {
                role_id,
                display_name,
                runtime_present: enabled.is_some(),
                runtime_note,
                enabled,
            }
        })
        .collect();

    Ok(MemoryDebugOverview {
        active_save_id: gs.active_save_id,
        active_save_persistent: gs.active_save_id.is_some(),
        current_role_id: gs.current_role_id,
        roles_from_onstage,
        roles,
    })
}

/// 记忆面板的笔记视图。`scope`：save / global；`source`：compression / manual。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryNoteView {
    /// 全局手记的库 id；压缩笔记为空。
    pub note_id: Option<i32>,
    /// 压缩笔记的会话内 id；全局手记为空。
    pub note_uid: Option<u64>,
    pub scope: &'static str,
    pub source: &'static str,
    pub title: String,
    pub summary: String,
    pub content: Option<String>,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub created_at: String,
    pub units: Vec<MemoryUnitView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryUnitView {
    /// 全局 AMU 的库 id；压缩笔记的 AMU 为空。
    pub unit_id: Option<i32>,
    /// 压缩笔记 AMU 的会话内 id；全局 AMU 为空。
    pub unit_uid: Option<u64>,
    pub fact: String,
    pub event_time: Option<String>,
    /// 原文台词 id，未存档时为空。
    pub line_start_id: Option<i32>,
    pub line_end_id: Option<i32>,
    /// 指针所指的原文，找不到时为空。
    pub source_text: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleMemoryNotes {
    pub role_name: String,
    /// `None` = 自由对话，压缩笔记只在内存里。
    pub active_save_id: Option<i32>,
    pub notes: Vec<MemoryNoteView>,
}

fn runtime_note_view(note: RuntimeNote, lines: &[GameLine]) -> MemoryNoteView {
    let line_id = |pos: Option<usize>| pos.and_then(|idx| lines.get(idx)).and_then(|l| l.base.id);
    MemoryNoteView {
        note_id: None,
        note_uid: Some(note.uid),
        scope: "save",
        source: "compression",
        title: note.title,
        summary: note.summary,
        content: None,
        time_start: note.time_start,
        time_end: note.time_end,
        created_at: note.created_at,
        units: note
            .units
            .into_iter()
            .map(|unit| MemoryUnitView {
                unit_id: None,
                unit_uid: Some(unit.uid),
                line_start_id: line_id(unit.start),
                line_end_id: line_id(unit.end),
                source_text: notes::source_text(lines, unit.start, unit.end),
                fact: unit.fact,
                event_time: unit.event_time,
            })
            .collect(),
    }
}

fn manual_note_view(
    note: memory_note::Model,
    mut units: Vec<memory_unit::Model>,
) -> MemoryNoteView {
    units.sort_by_key(|unit| unit.id);
    MemoryNoteView {
        note_id: Some(note.id),
        note_uid: None,
        scope: "global",
        source: "manual",
        title: note.title,
        summary: note.summary,
        content: note.content,
        time_start: note.time_start,
        time_end: note.time_end,
        created_at: note.created_at,
        units: units
            .into_iter()
            .filter(|unit| unit.status == "active")
            .map(|unit| MemoryUnitView {
                unit_id: Some(unit.id),
                unit_uid: None,
                fact: unit.fact,
                event_time: unit.event_time,
                line_start_id: None,
                line_end_id: None,
                source_text: None,
            })
            .collect(),
    }
}

#[tauri::command]
pub async fn get_role_memory_notes(
    app: tauri::AppHandle,
    role_id: i32,
) -> Result<RoleMemoryNotes, String> {
    let state = app.state::<AppState>();
    let role = RoleRepo::get_role_by_id(&state.db, role_id)
        .await
        .map_err(|error| format!("读取角色失败: {error}"))?
        .ok_or_else(|| format!("角色 {role_id} 不存在"))?;
    let role_name = crate::api::character::read_character_settings(
        role.resource_folder.as_deref().unwrap_or_default(),
    )
    .ai_name;
    let global_notes = MemoryNoteRepo::list_global_notes(&state.db, role_id)
        .await
        .map_err(|error| format!("读取角色笔记失败: {error}"))?;

    let game_status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let gs = game_status.lock().await;
    let active_save_id = gs.active_save_id;
    let runtime = match gs.role_manager.memory_notes(role_id) {
        Some(runtime) => runtime,
        None => match active_save_id {
            Some(save_id) => notes::from_rows(
                MemoryNoteRepo::list_save_notes(&state.db, save_id, role_id)
                    .await
                    .map_err(|error| format!("读取角色笔记失败: {error}"))?,
                &gs.line_list,
            ),
            None => Vec::new(),
        },
    };
    let mut views: Vec<MemoryNoteView> = runtime
        .into_iter()
        .map(|note| runtime_note_view(note, &gs.line_list))
        .collect();
    views.extend(
        global_notes
            .into_iter()
            .map(|(note, units)| manual_note_view(note, units)),
    );
    Ok(RoleMemoryNotes {
        role_name,
        active_save_id,
        notes: views,
    })
}

/// 检索缓存的累计命中与占用，只读。
#[tauri::command]
pub fn get_memory_cache_stats(app: tauri::AppHandle) -> MemoryCacheStats {
    app.state::<AppState>().memory_recall.cache_stats()
}

/// 当前角色的 Tool RAG 状态。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolRagStatus {
    /// 开关打开且嵌入引擎可用时才真正生效。
    pub enabled: bool,
    pub capacity: usize,
    pub role_id: Option<i32>,
    pub role_name: Option<String>,
    /// 该角色已激活、会随请求下发的普通工具（不含常驻工具）。
    pub activated: Vec<String>,
}

/// 主对话最近一次请求的上下文规模、工具集、用量与 Tool RAG 状态。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmContextStatus {
    pub request: Option<crate::utils::llm_call_logger::ChatRequestSnapshot>,
    pub usage: Option<crate::utils::llm_call_logger::ChatUsageSnapshot>,
    pub tool_rag: ToolRagStatus,
}

/// 上下文与缓存状态：只读，不触发任何请求。
#[tauri::command]
pub async fn get_llm_context_status(
    app: tauri::AppHandle,
    role_id: Option<i32>,
) -> LlmContextStatus {
    let state = app.state::<AppState>();
    let game_status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let (role_id, role_name) = {
        let gs = game_status.lock().await;
        let rid = role_id.or(gs.current_role_id);
        let name = rid
            .and_then(|id| gs.role_manager.get_loaded(id))
            .and_then(|role| role.display_name.clone());
        (rid, name)
    };
    let settings = state.tool_settings.get();
    let (request, usage) = crate::utils::llm_call_logger::chat_status();
    LlmContextStatus {
        request,
        usage,
        tool_rag: ToolRagStatus {
            enabled: settings.tool_rag && state.tool_rag.is_enabled(),
            capacity: state.tool_rag.capacity(),
            role_id,
            activated: state.tool_rag.activated_tools(role_name.as_deref()),
            role_name,
        },
    }
}

/// 取某角色永久记忆的只读快照。
#[tauri::command]
pub async fn get_role_memory_snapshot(
    app: tauri::AppHandle,
    role_id: i32,
) -> Result<RoleMemorySnapshot, String> {
    let state = app.state::<AppState>();
    let game_status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let gs = game_status.lock().await;

    // 用 get_loaded（&self）。不要用 get_role：它会惰性注册角色并写库。
    let display_name = gs
        .role_manager
        .get_loaded(role_id)
        .and_then(|role| role.display_name.clone());

    // `memory_as_json` 是既有的 pub 方法，取的就是真正发给 LLM 的那份上下文。
    let context = gs.role_manager.memory_as_json(role_id).unwrap_or_default();

    let runtime = gs
        .role_manager
        .memory_debug(role_id, &gs.line_list)
        .await
        .ok_or_else(|| {
            format!(
                "角色 {role_id} 的永久记忆运行时尚未创建：通常是未配置 LLM\
                 （槽位为空时不会创建运行时），或该角色还没参与过任何台词"
            )
        })?;

    Ok(RoleMemorySnapshot {
        role_id,
        display_name,
        runtime,
        context,
    })
}

// ============================================================
// 手动管理：笔记与原子记忆
// ============================================================

/// 面板对存档级压缩笔记的操作。压缩笔记以运行时为准，改完立即整体写库一次，
/// 否则下一次存档会用内存版本覆盖库里的手动改动。
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SaveNoteEdit {
    Rename {
        note_uid: u64,
        title: Option<String>,
        summary: Option<String>,
    },
    Delete {
        note_uid: u64,
    },
    AddUnit {
        note_uid: u64,
        fact: String,
        event_time: Option<String>,
    },
    UpdateUnit {
        note_uid: u64,
        unit_uid: u64,
        fact: String,
        event_time: Option<String>,
    },
    DeleteUnit {
        note_uid: u64,
        unit_uid: u64,
    },
}

#[tauri::command]
pub async fn edit_save_memory_note(
    app: tauri::AppHandle,
    role_id: i32,
    edit: SaveNoteEdit,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let game_status = {
        let service = state.ai_service.lock().await;
        service.game_status.clone()
    };
    let mut guard = game_status.lock().await;
    let system = guard
        .role_manager
        .memory_system(role_id)
        .ok_or_else(|| "该角色的永久记忆运行时尚未创建".to_string())?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let changed = match edit {
        SaveNoteEdit::Rename {
            note_uid,
            title,
            summary,
        } => system.rename_note(note_uid, title, summary),
        SaveNoteEdit::Delete { note_uid } => system.delete_note(note_uid),
        SaveNoteEdit::AddUnit {
            note_uid,
            fact,
            event_time,
        } => system.add_unit(note_uid, fact, event_time, &now),
        SaveNoteEdit::UpdateUnit {
            note_uid,
            unit_uid,
            fact,
            event_time,
        } => system.update_unit(note_uid, unit_uid, fact, event_time),
        SaveNoteEdit::DeleteUnit { note_uid, unit_uid } => system.delete_unit(note_uid, unit_uid),
    };
    if !changed {
        return Err("笔记或原子记忆不存在".to_string());
    }
    drop(system);
    let gs = &mut *guard;
    if let Some(save_id) = gs.active_save_id {
        gs.role_manager
            .persist_memory_banks_to_db(&state.db, save_id, Some(&[role_id]), &gs.line_list)
            .await
            .map_err(|error| format!("写入笔记失败: {error}"))?;
    }
    Ok(())
}

/// 面板对全局手记的操作。改写正文会清空旧 AMU，交给后台重新拆分。
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GlobalNoteEdit {
    Create {
        title: String,
        content: String,
    },
    Update {
        note_id: i32,
        title: Option<String>,
        content: Option<String>,
    },
    Delete {
        note_id: i32,
    },
    AddUnit {
        note_id: i32,
        fact: String,
        event_time: Option<String>,
    },
    UpdateUnit {
        note_id: i32,
        unit_id: i32,
        fact: String,
        event_time: Option<String>,
    },
    DeleteUnit {
        note_id: i32,
        unit_id: i32,
    },
}

#[tauri::command]
pub async fn edit_global_memory_note(
    app: tauri::AppHandle,
    role_id: i32,
    edit: GlobalNoteEdit,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    match edit {
        GlobalNoteEdit::Create { title, content } => {
            let note_id = MemoryNoteRepo::insert_global_note(
                &state.db,
                role_id,
                title.clone(),
                content.clone(),
                now,
            )
            .await
            .map_err(|error| format!("新建手记失败: {error}"))?;
            state.memory_recall.invalidate_global(role_id);
            crate::achievements::spawn_unlock(&app, "memory_manual_note");
            crate::ai_service::tools::builtin::memory::split_note_for_role(
                app, role_id, note_id, title, content,
            )
            .await;
        },
        GlobalNoteEdit::Update {
            note_id,
            title,
            content,
        } => {
            let (updated, content_changed) =
                MemoryNoteRepo::update_global_note(&state.db, role_id, note_id, title, content)
                    .await
                    .map_err(|error| format!("改写手记失败: {error}"))?
                    .ok_or_else(|| "手记不存在".to_string())?;
            state.memory_recall.invalidate_global(role_id);
            // 只改标题时旧 AMU 仍然有效，不必重新拆分
            if content_changed {
                crate::ai_service::tools::builtin::memory::split_note_for_role(
                    app,
                    role_id,
                    note_id,
                    updated.title,
                    updated.content.unwrap_or_default(),
                )
                .await;
            }
        },
        GlobalNoteEdit::Delete { note_id } => {
            if !MemoryNoteRepo::delete_global_note(&state.db, role_id, note_id)
                .await
                .map_err(|error| format!("删除手记失败: {error}"))?
            {
                return Err("手记不存在".to_string());
            }
            state.memory_recall.invalidate_global(role_id);
        },
        GlobalNoteEdit::AddUnit {
            note_id,
            fact,
            event_time,
        } => {
            MemoryNoteRepo::insert_global_unit(&state.db, role_id, note_id, fact, event_time, now)
                .await
                .map_err(|error| format!("添加原子记忆失败: {error}"))?
                .ok_or_else(|| "手记不存在".to_string())?;
            state.memory_recall.invalidate_global(role_id);
        },
        GlobalNoteEdit::UpdateUnit {
            note_id,
            unit_id,
            fact,
            event_time,
        } => {
            if !MemoryNoteRepo::update_global_unit(
                &state.db, role_id, note_id, unit_id, fact, event_time,
            )
            .await
            .map_err(|error| format!("改写原子记忆失败: {error}"))?
            {
                return Err("原子记忆不存在".to_string());
            }
            state.memory_recall.invalidate_global(role_id);
        },
        GlobalNoteEdit::DeleteUnit { note_id, unit_id } => {
            if !MemoryNoteRepo::delete_global_unit(&state.db, role_id, note_id, unit_id)
                .await
                .map_err(|error| format!("删除原子记忆失败: {error}"))?
            {
                return Err("原子记忆不存在".to_string());
            }
            state.memory_recall.invalidate_global(role_id);
        },
    }
    Ok(())
}
