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

    /// A3/A6/A8 的落库前提：一次生成 = 一条 assistant（正文 + tool_calls）+ 每个结果的 tool 消息，
    /// 且读回来时工具配对完整——否则下一轮装配看不到「上一段怎么设计的」。
    #[tokio::test]
    async fn 草案落库后读回工具配对完整() {
        let db = test_db().await;
        let conversation_id =
            crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 7)
                .await
                .unwrap();

        let calls = vec![
            crate::ai_service::types::ToolCall {
                id: "draft-1-0".into(),
                type_: "function".into(),
                function: crate::ai_service::types::FunctionCall {
                    name: "director_narration".into(),
                    arguments: r#"{"text":"雨点砸在遮阳棚上"}"#.into(),
                },
            },
            crate::ai_service::types::ToolCall {
                id: "draft-1-1".into(),
                type_: "function".into(),
                function: crate::ai_service::types::FunctionCall {
                    name: "director_background".into(),
                    arguments: r#"{"imagePath":"夜晚.webp"}"#.into(),
                },
            },
        ];
        let results = vec![
            (
                "draft-1-0".to_string(),
                r#"{"ok":true,"delivered":true}"#.to_string(),
            ),
            (
                "draft-1-1".to_string(),
                r#"{"ok":true,"delivered":true}"#.to_string(),
            ),
        ];

        let written =
            append_script_record(&db, Some(conversation_id), "雨夜转折", &calls, &results)
                .await
                .unwrap();
        assert_eq!(written.len(), 3);

        let loaded = load_messages(&db, conversation_id).await.unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].role, "assistant");
        assert_eq!(loaded[0].tool_calls.as_ref().map(|c| c.len()), Some(2));
        assert_eq!(loaded[1].role, "tool");
        assert_eq!(loaded[1].tool_call_id.as_deref(), Some("draft-1-0"));
        assert_eq!(loaded[2].tool_call_id.as_deref(), Some("draft-1-1"));
    }

    #[tokio::test]
    async fn 切档后端到端不串档() {
        use crate::ai_service::god_agent::director::core::DirectorAgent;

        let db = test_db().await;
        let agent = DirectorAgent::new(std::sync::Arc::new(tokio::sync::RwLock::new(None)));

        agent.sync_save(&db, Some(21)).await.unwrap();
        let a = crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 21)
            .await
            .unwrap();
        append_script_record(&db, Some(a), "甲档剧本", &[], &[])
            .await
            .unwrap();
        agent.sync_save(&db, Some(21)).await.unwrap();

        agent.sync_save(&db, Some(22)).await.unwrap();
        let b = crate::ai_service::skill_agent::db::get_or_create_director_conversation(&db, 22)
            .await
            .unwrap();
        append_script_record(&db, Some(b), "乙档剧本", &[], &[])
            .await
            .unwrap();
        agent.sync_save(&db, Some(22)).await.unwrap();

        // 切回甲档：读到的仍是甲档那条
        agent.sync_save(&db, Some(21)).await.unwrap();
        let (save_id, _, messages, _, _, _) = agent.state_snapshot().await;
        assert_eq!(save_id, Some(21));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "甲档剧本");
    }

    /// A9 端到端：生成中切档被拒，且拒绝后状态没被改坏。
    #[tokio::test]
    async fn 生成中切档被拒且状态不变() {
        use crate::ai_service::god_agent::director::core::DirectorAgent;

        let db = test_db().await;
        let agent = DirectorAgent::new(std::sync::Arc::new(tokio::sync::RwLock::new(None)));
        agent.sync_save(&db, Some(31)).await.unwrap_or(());

        let _token = agent.begin_generate().await.expect("空闲应能开始生成");
        assert!(
            agent.assert_can_switch_save().await.is_err(),
            "生成中必须拒绝切档"
        );
        assert_eq!(agent.draft_snapshot().await.state, "generating");

        // 生成结束后又能切了
        let _ = agent.discard_draft().await;
        assert!(agent.assert_can_switch_save().await.is_ok());
    }
}
