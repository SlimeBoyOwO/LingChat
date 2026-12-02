//! 导演会话与消息读写。
//!
//! 导演线复用通用 agent_conversation / agent_message 表，不新开表；
//! 「当前导演会话」是查出来的（该存档下 kind=director、更新时间最新的一条），不是存出来的。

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::Migrator;
    use sea_orm::Database;
    use sea_orm_migration::MigratorTrait;

    async fn test_db() -> sea_orm::DatabaseConnection {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        Migrator::up(&db, None).await.unwrap();
        db
    }

    #[tokio::test]
    async fn 本轮消息中途写入失败时整体回滚() {
        use crate::db::entities::agent_message;
        use sea_orm::{ConnectionTrait, sea_query::Index};
        let db = test_db().await;
        let id = crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 7)
            .await
            .unwrap();
        let index = Index::create()
            .name("test_tool_id_unique")
            .table(agent_message::Entity)
            .col(agent_message::Column::ToolCallId)
            .unique()
            .to_owned();
        db.execute(&index).await.unwrap();
        let records = vec![
            (LlmMessage::assistant("正文只保存一次"), None),
            (LlmMessage::tool_result("same-id", "结果一"), None),
            (LlmMessage::tool_result("same-id", "结果二"), None),
        ];
        assert!(
            crate::ai_service::skill_agent::db::append_director_messages(&db, id, &records)
                .await
                .is_err()
        );
        assert!(load_messages(&db, id).await.unwrap().is_empty());
        let ids =
            crate::ai_service::skill_agent::db::append_director_messages(&db, id, &records[..2])
                .await
                .unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(load_messages(&db, id).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn 切换后读取各存档的导演历史() {
        use crate::ai_service::god_agent::director::core::DirectorAgent;

        let db = test_db().await;
        let agent = DirectorAgent::new(std::sync::Arc::new(tokio::sync::RwLock::new(None)));

        agent.sync_save(&db, Some(21)).await.unwrap();
        let a = crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 21)
            .await
            .unwrap();
        append(&db, Some(a), &LlmMessage::assistant("甲档剧本"), None)
            .await
            .unwrap();
        agent.sync_save(&db, Some(21)).await.unwrap();

        agent.sync_save(&db, Some(22)).await.unwrap();
        let b = crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 22)
            .await
            .unwrap();
        append(&db, Some(b), &LlmMessage::assistant("乙档剧本"), None)
            .await
            .unwrap();
        agent.sync_save(&db, Some(22)).await.unwrap();

        // 切回甲档：读到的仍是甲档那条
        agent.sync_save(&db, Some(21)).await.unwrap();
        let (save_id, _, messages) = agent.state_snapshot().await;
        assert_eq!(save_id, Some(21));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "甲档剧本");
    }
}
