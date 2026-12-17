//! 记忆工具：读取自动记忆库，以及角色亲手写的全局笔记的增删改。
//! 全局笔记写入即落库，原文留给玩家看；后台再拆成原子记忆参与回忆检索。

use serde_json::{Value, json};
use tauri::Manager;

use crate::AppState;
use crate::ai_service::god_agent::capabilities::memory_compression::split_note_units;
use crate::ai_service::llm::slot_snapshot;
use crate::ai_service::types::ToolDefinition;
use crate::db::managers::memory_note_repo::{MemoryNoteRepo, UnitRecord};

use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::{ensure_no_args, game_status_handle};

const GET_CURRENT_MEMORY_PROMPT: &str =
    "获取当前角色的自动记忆库文本（关于对方的信息、重要约定、长期经历）";

const ADD_NOTE_PROMPT: &str = "把希望长期记住的重点写成一篇笔记，跨存档保留。title 是简短标题，content 用你自己的口吻写正文。写下后会在后台整理进回忆，之后可用 memory_search 找到";

const UPDATE_NOTE_PROMPT: &str = "按 id 改写自己写过的笔记，至少提供 title 或 content 之一。id 取自 memory_search 结果中的 note_id";

const DELETE_NOTE_PROMPT: &str = "按 id 删除自己写过的笔记。id 取自 memory_search 结果中的 note_id";

fn require_object<'a>(
    arguments: &'a Value,
    tool: &str,
) -> Result<&'a serde_json::Map<String, Value>, ToolError> {
    arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArguments(format!("{tool} 参数必须是 JSON object")))
}

fn optional_text(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    tool: &str,
) -> Result<Option<String>, ToolError> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let text = value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| {
                    ToolError::InvalidArguments(format!("{tool} 的 {key} 必须是非空字符串"))
                })?;
            Ok(Some(text.to_string()))
        },
    }
}

fn note_id(obj: &serde_json::Map<String, Value>, tool: &str) -> Result<i32, ToolError> {
    obj.get("id")
        .and_then(|value| {
            value
                .as_i64()
                .or_else(|| value.as_str()?.trim().parse().ok())
        })
        .and_then(|id| i32::try_from(id).ok())
        .ok_or_else(|| ToolError::InvalidArguments(format!("{tool} 需要整数 id")))
}

/// 写笔记时的角色上下文：角色 id、角色名与玩家名。
struct Author {
    role_id: i32,
    ai_name: String,
    player_name: Option<String>,
}

async fn current_author(app: &tauri::AppHandle) -> Result<Author, ToolError> {
    let state = app.state::<AppState>();
    let status = game_status_handle(app).await;
    let mut gs = status.lock().await;
    let role_id = gs
        .current_role_id
        .ok_or_else(|| ToolError::Execution("当前没有对话角色".into()))?;
    let ai_name = gs
        .get_role(&state.db, role_id)
        .await
        .ok()
        .and_then(|role| role.display_name.clone())
        .unwrap_or_default();
    let player_name = Some(gs.player.user_name.trim().to_string())
        .filter(|name| !name.is_empty() && name != "玩家");
    Ok(Author {
        role_id,
        ai_name,
        player_name,
    })
}

fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 面板手动新建或改写全局手记后，按角色重建拆分任务。
pub(crate) async fn split_note_for_role(
    app: tauri::AppHandle,
    role_id: i32,
    note_id: i32,
    title: String,
    content: String,
) {
    let state = app.state::<AppState>();
    let game_status = game_status_handle(&app).await;
    let (ai_name, player_name) = {
        let mut gs = game_status.lock().await;
        let ai_name = gs
            .get_role(&state.db, role_id)
            .await
            .map(|role| role.display_name.clone().unwrap_or_default())
            .unwrap_or_default();
        let player_name = Some(gs.player.user_name.trim().to_string())
            .filter(|name| !name.is_empty() && name != "玩家");
        (ai_name, player_name)
    };
    spawn_note_split(
        app,
        Author {
            role_id,
            ai_name,
            player_name,
        },
        note_id,
        title,
        content,
    );
}

/// 后台把手记拆成原子记忆并写库；期间手记被改写或删除时结果作废。
fn spawn_note_split(
    app: tauri::AppHandle,
    author: Author,
    note_id: i32,
    title: String,
    content: String,
) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let llm = match slot_snapshot(&state.memory_llm).await {
            Some(llm) => llm,
            None => match slot_snapshot(&state.chat.llm).await {
                Some(llm) => llm,
                None => {
                    tracing::warn!("手记 {note_id} 拆分跳过：没有可用的模型");
                    return;
                },
            },
        };
        let now = now_str();
        let units = match split_note_units(
            &llm,
            &author.ai_name,
            author.player_name.as_deref(),
            &title,
            &content,
            &now,
        )
        .await
        {
            Ok(units) => units,
            Err(error) => {
                tracing::warn!("手记 {note_id} 拆分失败: {error:#}");
                return;
            },
        };
        let records: Vec<UnitRecord> = units
            .into_iter()
            .map(|unit| UnitRecord {
                fact: unit.fact,
                event_time: unit.event_time,
                line_start_id: None,
                line_end_id: None,
                embedding: None,
                embedding_model: None,
                created_at: now.clone(),
            })
            .collect();
        let count = records.len();
        match MemoryNoteRepo::replace_global_units(
            &state.db,
            author.role_id,
            note_id,
            &content,
            &records,
        )
        .await
        {
            Ok(true) => {
                state.memory_recall.invalidate_global(author.role_id);
                tracing::info!("手记 {note_id} 已拆分为 {count} 条原子记忆");
            },
            Ok(false) => tracing::info!("手记 {note_id} 已改写或删除，丢弃过期的拆分结果"),
            Err(error) => tracing::warn!("手记 {note_id} 原子记忆写库失败: {error:#}"),
        }
    });
}

/// memory_get_current：获取当前角色的自动记忆库文本。
pub struct GetCurrentMemory;

#[async_trait::async_trait]
impl Tool for GetCurrentMemory {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "memory_get_current",
            GET_CURRENT_MEMORY_PROMPT,
            json!({
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "你还记得关于我的什么",
            "你记着我哪些事",
            "说说你对我的印象",
            "我们之前聊过什么",
        ])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        ensure_no_args(&arguments, "memory_get_current").map_err(ToolError::Execution)?;
        let app = context.require_app()?;
        let gs = game_status_handle(&app).await;
        let gs = gs.lock().await;
        let Some(role_id) = gs.current_role_id else {
            return Err(ToolError::Execution("当前没有对话角色".into()));
        };
        let memory = gs.role_manager.get_role_memory_text(role_id).await;
        Ok(json!({
            "ok": true,
            "role_id": role_id,
            "memory": memory,
        }))
    }
}

/// memory_add_note：写一篇全局笔记。
pub struct AddNote;

#[async_trait::async_trait]
impl Tool for AddNote {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "memory_add_note",
            ADD_NOTE_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "title": {"type": "string", "description": "简短标题"},
                    "content": {"type": "string", "description": "笔记正文"}
                },
                "required": ["title", "content"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "记住我喜欢吃草莓",
            "要记住我的生日哦",
            "别忘了我不吃香菜",
            "把这个记到小本本上",
        ])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "memory_add_note")?;
        let title = optional_text(obj, "title", "memory_add_note")?
            .ok_or_else(|| ToolError::InvalidArguments("memory_add_note 需要 title".into()))?;
        let content = optional_text(obj, "content", "memory_add_note")?
            .ok_or_else(|| ToolError::InvalidArguments("memory_add_note 需要 content".into()))?;
        let app = context.require_app()?;
        let author = current_author(&app).await?;
        let state = app.state::<AppState>();
        let id = MemoryNoteRepo::insert_global_note(
            &state.db,
            author.role_id,
            title.clone(),
            content.clone(),
            now_str(),
        )
        .await
        .map_err(|e| ToolError::Execution(e.to_string()))?;
        state.memory_recall.invalidate_global(author.role_id);
        spawn_note_split(app.clone(), author, id, title, content);
        crate::achievements::spawn_unlock(&app, "memory_role_note");
        Ok(json!({"ok": true, "id": id}))
    }
}

/// memory_update_note：改写自己写过的全局笔记。
pub struct UpdateNote;

#[async_trait::async_trait]
impl Tool for UpdateNote {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "memory_update_note",
            UPDATE_NOTE_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "integer", "description": "笔记 id"},
                    "title": {"type": "string", "description": "新的标题，可选"},
                    "content": {"type": "string", "description": "新的正文，可选"}
                },
                "required": ["id"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "把那条笔记改一下",
            "更正一下你记的内容",
            "我搬家了，更新一下地址",
            "那件事记得不对，改改",
        ])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "memory_update_note")?;
        let id = note_id(obj, "memory_update_note")?;
        let title = optional_text(obj, "title", "memory_update_note")?;
        let content = optional_text(obj, "content", "memory_update_note")?;
        if title.is_none() && content.is_none() {
            return Err(ToolError::InvalidArguments(
                "memory_update_note 至少需要 title/content 中的一项".into(),
            ));
        }
        let app = context.require_app()?;
        let author = current_author(&app).await?;
        let state = app.state::<AppState>();
        let (note, content_changed) =
            MemoryNoteRepo::update_global_note(&state.db, author.role_id, id, title, content)
                .await
                .map_err(|e| ToolError::Execution(e.to_string()))?
                .ok_or_else(|| ToolError::Execution(format!("笔记 {id} 不存在")))?;
        state.memory_recall.invalidate_global(author.role_id);
        // 只改标题不动正文时，原有原子记忆仍然有效
        if content_changed {
            let content = note.content.unwrap_or_default();
            spawn_note_split(app.clone(), author, id, note.title, content);
        }
        Ok(json!({"ok": true, "id": id}))
    }
}

/// memory_delete_note：删除自己写过的全局笔记。
pub struct DeleteNote;

#[async_trait::async_trait]
impl Tool for DeleteNote {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "memory_delete_note",
            DELETE_NOTE_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "integer", "description": "笔记 id"}
                },
                "required": ["id"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "把那条笔记删了",
            "这件事不用记了",
            "忘掉你记的那个",
            "删掉关于我的那条记录",
        ])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "memory_delete_note")?;
        let id = note_id(obj, "memory_delete_note")?;
        let app = context.require_app()?;
        let author = current_author(&app).await?;
        let state = app.state::<AppState>();
        let deleted = MemoryNoteRepo::delete_global_note(&state.db, author.role_id, id)
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        if !deleted {
            return Err(ToolError::Execution(format!("笔记 {id} 不存在")));
        }
        state.memory_recall.invalidate_global(author.role_id);
        Ok(json!({"ok": true, "id": id}))
    }
}
