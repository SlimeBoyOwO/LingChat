//! 导演会话与持久化：存档懒同步、消息读写、草案落库拦截。
//!
//! 导演线复用通用 agent_conversation / agent_message 表，不新开表；
//! 「当前导演会话」是查出来的（该存档下 kind=director、更新时间最新的一条），不是存出来的。

use chrono::Local;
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
        tool_calls: m.tool_calls.as_ref().and_then(|s| serde_json::from_str(s).ok()),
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

/// 一次生成 = 一条 assistant 消息（正文 + tool_calls），随后逐条追加 tool 结果。
/// 只有落库，下一轮装配时才能同时看到「怎么设计的」和「有没有执行成功」。
pub async fn append_script_record(
    db: &DatabaseConnection,
    conversation_id: Option<i32>,
    content: &str,
    calls: &[crate::ai_service::types::ToolCall],
    results: &[(String, String)],
) -> Result<Vec<DirectorMessage>, String> {
    let mut written = Vec::new();
    let mut assistant = LlmMessage::assistant(content);
    assistant.tool_calls = (!calls.is_empty()).then(|| calls.to_vec());
    let id = append(db, conversation_id, &assistant, None).await?;
    written.push(DirectorMessage {
        id,
        role: "assistant".to_string(),
        content: content.to_string(),
        reasoning: None,
        tool_calls: assistant.tool_calls.clone(),
        tool_call_id: None,
        created_at: Local::now().naive_local().to_string(),
    });

    for (call_id, output) in results {
        let message = LlmMessage::tool_result(call_id.clone(), output.clone());
        let id = append(db, conversation_id, &message, None).await?;
        written.push(DirectorMessage {
            id,
            role: "tool".to_string(),
            content: output.clone(),
            reasoning: None,
            tool_calls: None,
            tool_call_id: Some(call_id.clone()),
            created_at: Local::now().naive_local().to_string(),
        });
    }
    Ok(written)
}

pub async fn clear(db: &DatabaseConnection, conversation_id: Option<i32>) -> Result<(), String> {
    match conversation_id {
        Some(id) => db::clear_messages(db, id).await,
        None => Ok(()),
    }
}
