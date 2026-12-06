//! 按存档读写导演会话。

use sea_orm::DatabaseConnection;

use crate::ai_service::skill_agent::db;
use crate::ai_service::types::LlmMessage;

use super::DirectorMessage;

/// 该存档的导演会话行 id；还没聊过就返回 None，不提前建空会话。
pub async fn conversation_of(db: &DatabaseConnection, save_id: i32) -> Result<Option<i32>, String> {
    Ok(db::latest_director_conversation(db, save_id)
        .await?
        .map(|conversation| conversation.id))
}

pub async fn load_messages(
    db: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Vec<DirectorMessage>, String> {
    Ok(db::list_messages(db, conversation_id)
        .await?
        .iter()
        .map(model_to_message)
        .collect())
}

pub fn model_to_message(m: &crate::db::entities::agent_message::Model) -> DirectorMessage {
    DirectorMessage {
        id: m.id,
        role: m.role.clone(),
        content: m.content.clone().unwrap_or_default(),
        reasoning: m.reasoning.clone(),
        tool_calls: m
            .tool_calls
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        tool_call_id: m.tool_call_id.clone(),
        created_at: m.created_at.to_string(),
    }
}

/// 落一条导演消息并返回 id；自由对话（没有会话）直接返回 0。
pub async fn append(
    db: &DatabaseConnection,
    conversation_id: Option<i32>,
    message: &LlmMessage,
    reasoning: Option<&str>,
) -> Result<i32, String> {
    let Some(conversation_id) = conversation_id else {
        return Ok(0);
    };
    db::append_director_message(db, conversation_id, message, reasoning, None).await
}

pub async fn clear(db: &DatabaseConnection, conversation_id: Option<i32>) -> Result<(), String> {
    match conversation_id {
        Some(id) => db::clear_messages(db, id).await,
        None => Ok(()),
    }
}
