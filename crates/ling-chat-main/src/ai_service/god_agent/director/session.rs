//! 按存档读写导演会话。

use sea_orm::{DatabaseConnection, TransactionTrait};

use crate::ai_service::skill_agent::db;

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
        tool_call_id: if m.role == "tool" {
            m.tool_call_id.clone()
        } else {
            None
        },
        created_at: m.created_at.to_string(),
    }
}

/// 私聊、成组工具结果和存档副本共用一个事务，提交成功后再更新内存编号。
pub(super) async fn write_messages(
    db: &DatabaseConnection,
    id: i32,
    messages: &mut [DirectorMessage],
    replace: bool,
) -> Result<(), String> {
    let txn = db
        .begin()
        .await
        .map_err(|e| format!("开始保存导演消息失败: {e}"))?;
    if replace {
        db::clear_messages(&txn, id).await?;
    }
    let mut ids = Vec::with_capacity(messages.len());
    for row in messages.iter() {
        ids.push(
            db::insert_message(&txn, id, &row.to_llm(), row.reasoning.as_deref(), None).await?,
        );
    }
    db::touch_conversation(&txn, id).await?;
    txn.commit()
        .await
        .map_err(|e| format!("提交导演消息失败: {e}"))?;
    for (row, id) in messages.iter_mut().zip(ids) {
        row.id = id;
    }
    Ok(())
}
