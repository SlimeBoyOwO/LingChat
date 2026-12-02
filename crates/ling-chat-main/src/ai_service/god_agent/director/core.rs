//! 导演会话、模型运行与持久化编排。
//!
//! 这一层只做编排，不内联采集（调拼接层）、不内联工具实现（调工具层）、
//! 不写循环细节（调循环层）。

use std::sync::Arc;

use chrono::Local;
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::llm::LlmSlot;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::LlmMessage;

use super::context::{assemble, compose_request};
use super::run::{RunOutcome, RunRequest, run};
use super::session::{self, conversation_of, load_messages};
use super::{DirectorAgentEvent, DirectorContext, DirectorMessage};

pub struct TurnContext {
    pub user_id: i32,
    pub conversation_id: Option<i32>,
    pub cancel: CancellationToken,
    /// 本轮编号，迟到结果凭它判断该不该改界面。
    pub turn_id: u64,
}

/// 导演会话状态。与 GameStatus.active_save_id 不一致时懒重载。
#[derive(Default)]
pub struct DirectorSession {
    pub save_id: Option<i32>,
    pub conversation_id: Option<i32>,
    pub messages: Vec<DirectorMessage>,
    pub last_context: Option<DirectorContext>,
    pub running: bool,
    pub cancel: Option<CancellationToken>,
    pub task: Option<tauri::async_runtime::JoinHandle<()>>,
    /// 本轮编号；新请求自增，旧请求回来时对不上就丢弃。
    pub turn_id: u64,
    pub pending_messages: Vec<(LlmMessage, Option<String>)>,
}

pub struct DirectorAgent {
    pub llm: LlmSlot,
    pub session: tokio::sync::Mutex<DirectorSession>,
    pub registry: Arc<ToolRegistry>,
    pub playback: Arc<super::playback::Playback>,
    pub save_gate: Arc<tokio::sync::Mutex<()>>,
}

impl DirectorAgent {
    pub fn new(llm: LlmSlot) -> Self {
        Self {
            llm,
            session: tokio::sync::Mutex::new(DirectorSession::default()),
            registry: Arc::new(super::tools::director_registry()),
            playback: Arc::new(super::playback::Playback::default()),
            save_gate: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// 把会话同步到当前存档。None 到 Some 是常态路径：自动存档会在自由对话里建档。
    pub async fn sync_save(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
    ) -> Result<(), String> {
        let mut session = self.session.lock().await;
        Self::sync_locked(&mut session, db, save_id).await
    }

    async fn sync_locked(
        session: &mut DirectorSession,
        db: &DatabaseConnection,
        save_id: Option<i32>,
    ) -> Result<(), String> {
        if session.save_id == save_id {
            return Ok(());
        }
        if session.running {
            return Err("导演正在运行，请先停止再切换会话".to_string());
        }
        Self::save_pending(session, db).await?;
        let conversation_id = match save_id {
            Some(id) => conversation_of(db, id).await?,
            None => None,
        };
        let messages = match conversation_id {
            Some(id) => load_messages(db, id).await?,
            None => Vec::new(),
        };
        session.last_context = None;
        session.save_id = save_id;
        session.conversation_id = conversation_id;
        session.messages = messages;
        Ok(())
    }

    /// 保存到另一个档位时复制当前导演会话，覆盖目标档的旧导演线。
    pub async fn copy_to_save(
        &self,
        db: &DatabaseConnection,
        source: Option<i32>,
        save_id: i32,
    ) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if source == Some(save_id) {
            return Ok(());
        }
        if session.running {
            return Err("导演正在运行，请稍后保存".to_string());
        }
        Self::sync_locked(&mut session, db, source).await?;
        let id =
            crate::ai_service::skill_agent::db::get_or_create_director_conversation(db, save_id)
                .await?;
        let records: Vec<_> = session
            .messages
            .iter()
            .map(|m| (m.to_llm(), m.reasoning.clone()))
            .collect();
        let ids =
            crate::ai_service::skill_agent::db::replace_director_messages(db, id, &records).await?;
        for (message, id) in session.messages.iter_mut().zip(ids) {
            message.id = id;
        }
        session.save_id = Some(save_id);
        session.conversation_id = Some(id);
        Ok(())
    }

    pub async fn reset_session(&self) {
        let mut session = self.session.lock().await;
        let next = session.turn_id + 1;
        *session = DirectorSession {
            turn_id: next,
            ..Default::default()
        };
    }

    pub async fn state_snapshot(&self) -> (Option<i32>, bool, Vec<DirectorMessage>) {
        let session = self.session.lock().await;
        (session.save_id, session.running, session.messages.clone())
    }

    pub async fn persistence_error(&self) -> Option<String> {
        (!self.session.lock().await.pending_messages.is_empty())
            .then(|| "导演回复尚未保存，内容暂留内存，下次发送时重试；请暂勿关闭应用".to_string())
    }

    pub async fn assert_can_switch_save(&self) -> Result<(), String> {
        let session = self.session.lock().await;
        if session.running || !session.pending_messages.is_empty() {
            return Err("导演正在运行或回复尚未保存，请先停止并完成保存再切档".to_string());
        }
        Ok(())
    }

    pub async fn last_context(&self) -> Option<DirectorContext> {
        self.session.lock().await.last_context.clone()
    }

    pub async fn is_running(&self) -> bool {
        self.session.lock().await.running
    }

    /// 工具调用历史：带 tool_calls 的 assistant 消息与 tool 结果消息。
    pub async fn tool_history(&self) -> Vec<DirectorMessage> {
        let session = self.session.lock().await;
        session
            .messages
            .iter()
            .filter(|m| m.role == "tool" || m.tool_calls.is_some())
            .cloned()
            .collect()
    }

    pub async fn set_task(&self, turn_id: u64, task: tauri::async_runtime::JoinHandle<()>) {
        let mut session = self.session.lock().await;
        if session.turn_id == turn_id && session.running {
            session.task = Some(task);
        }
    }

    pub async fn take_control(
        &self,
    ) -> (
        Option<CancellationToken>,
        Option<tauri::async_runtime::JoinHandle<()>>,
    ) {
        let mut session = self.session.lock().await;
        (session.cancel.take(), session.task.take())
    }

    pub async fn begin_turn(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        text: &str,
    ) -> Result<TurnContext, String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id).await?;
        Self::save_pending(&mut session, db).await?;

        let (conversation_id, user_id) = match session.save_id {
            Some(active) => {
                let id = crate::ai_service::skill_agent::db::get_or_create_director_conversation(
                    db, active,
                )
                .await?;
                session.conversation_id = Some(id);
                let user_id = session::append(db, Some(id), &LlmMessage::user(text), None).await?;
                (Some(id), user_id)
            },
            None => (None, 0),
        };

        session.messages.push(DirectorMessage {
            id: user_id,
            role: "user".to_string(),
            content: text.to_string(),
            reasoning: None,
            tool_calls: None,
            tool_call_id: None,
            created_at: Local::now().naive_local().to_string(),
        });
        session.turn_id += 1;

        let cancel = CancellationToken::new();
        session.cancel = Some(cancel.clone());
        session.running = true;
        Ok(TurnContext {
            user_id,
            conversation_id,
            cancel,
            turn_id: session.turn_id,
        })
    }

    pub async fn build_request(
        &self,
        gs: &GameStatus,
        window: usize,
        provider: Option<String>,
        model: Option<String>,
    ) -> (Vec<LlmMessage>, DirectorContext) {
        let mut session = self.session.lock().await;
        let assembled = assemble(gs, window, &recent_executions(&session.messages));
        let (request, context) =
            compose_request(&session.messages, assembled, "last_run", provider, model);
        session.last_context = Some(context.clone());
        (request, context)
    }

    /// 按当前现场重新装配一份快照，不覆盖上次实际请求的那份。
    pub async fn rebuild_context(
        &self,
        gs: &GameStatus,
        window: usize,
        provider: Option<String>,
        model: Option<String>,
    ) -> DirectorContext {
        let session = self.session.lock().await;
        let assembled = assemble(gs, window, &recent_executions(&session.messages));
        let (_request, context) =
            compose_request(&session.messages, assembled, "rebuilt", provider, model);
        context
    }

    pub async fn clear(&self, db: &DatabaseConnection, save_id: Option<i32>) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id).await?;
        session::clear(db, session.conversation_id).await?;
        session.messages.clear();
        session.pending_messages.clear();
        session.last_context = None;
        Ok(())
    }

    /// 跑一轮对话。正文边流边推，结束、停止、出错都把已产出的内容落库。
    pub async fn run_chat(
        &self,
        db: DatabaseConnection,
        app: AppHandle,
        channel: Channel<DirectorAgentEvent>,
        request: Vec<LlmMessage>,
        turn: TurnContext,
        tools_enabled: bool,
    ) {
        let outcome = run(
            &self.llm,
            RunRequest {
                app,
                registry: Arc::clone(&self.registry),
                channel: channel.clone(),
                messages: request,
                cancel: turn.cancel.clone(),
                tools_enabled,
            },
        )
        .await;

        // 先落库、清运行位，再发终态事件：前端收到 done 就允许再次发送，
        // 若运行位还没清，紧接着的一条消息会被 running 挡住
        let message_id = self.finish_turn(&db, &turn, &outcome).await;
        if outcome.cancelled {
            let _ = channel.send(DirectorAgentEvent::Status {
                content: "已停止生成".to_string(),
            });
        }
        match (outcome.error, message_id) {
            (Some(message), result) => {
                let message = match result {
                    Ok(_) => message,
                    Err(error) => format!("{message}；{error}"),
                };
                let _ = channel.send(DirectorAgentEvent::Error { message });
            },
            (None, Err(message)) => {
                let _ = channel.send(DirectorAgentEvent::Error { message });
            },
            (None, Ok(message_id)) => {
                let _ = channel.send(DirectorAgentEvent::Done {
                    final_text: outcome.content,
                    message_id,
                });
            },
        }
    }

    async fn save_pending(
        session: &mut DirectorSession,
        db: &DatabaseConnection,
    ) -> Result<i32, String> {
        if session.pending_messages.is_empty() {
            return Ok(0);
        }
        let ids = match session.conversation_id {
            Some(id) => crate::ai_service::skill_agent::db::append_director_messages(
                db,
                id,
                &session.pending_messages,
            )
            .await
            .map_err(|e| format!("导演回复尚未保存，内容保留在当前会话，下次发送时重试：{e}"))?,
            None => vec![0; session.pending_messages.len()],
        };
        let start = session.messages.len() - ids.len();
        for (message, id) in session.messages[start..].iter_mut().zip(ids.iter()) {
            message.id = *id;
        }
        session.pending_messages.clear();
        Ok(ids.last().copied().unwrap_or(0))
    }

    async fn finish_turn(
        &self,
        db: &DatabaseConnection,
        turn: &TurnContext,
        outcome: &RunOutcome,
    ) -> Result<i32, String> {
        let mut session = self.session.lock().await;
        if session.turn_id != turn.turn_id
            || !session.running
            || session.conversation_id != turn.conversation_id
        {
            return Err("导演请求已经失效".to_string());
        }
        for (message, reasoning) in &outcome.messages {
            session.messages.push(DirectorMessage {
                id: 0,
                role: message.role.clone(),
                content: message.content.clone(),
                reasoning: reasoning.clone(),
                tool_calls: message.tool_calls.clone(),
                tool_call_id: message.tool_call_id.clone(),
                created_at: Local::now().naive_local().to_string(),
            });
        }
        session.pending_messages.extend(outcome.messages.clone());
        let result = Self::save_pending(&mut session, db).await;
        session.running = false;
        session.cancel = None;
        session.task = None;
        result
    }
}
fn recent_executions(messages: &[DirectorMessage]) -> Vec<LlmMessage> {
    let mut results = Vec::new();
    for result in messages.iter().rev().filter(|m| m.role == "tool") {
        let Some(id) = &result.tool_call_id else {
            continue;
        };
        let Some(call) = messages
            .iter()
            .rev()
            .filter_map(|m| m.tool_calls.as_ref())
            .flatten()
            .find(|call| &call.id == id)
        else {
            continue;
        };
        if !super::event_tools::DIRECTOR_EVENT_TOOLS
            .contains(&call.function.name.trim_start_matches("director_"))
        {
            continue;
        }
        results.push(LlmMessage::assistant(format!(
            "事件 {}，参数 {}，执行结果 {}",
            call.function.name, call.function.arguments, result.content
        )));
        if results.len() == 10 {
            break;
        }
    }
    results.reverse();
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    fn agent() -> DirectorAgent {
        DirectorAgent::new(Arc::new(tokio::sync::RwLock::new(None)))
    }

    #[tokio::test]
    async fn 首次保存收编消息而读档丢弃未绑定会话() {
        use sea_orm_migration::MigratorTrait;
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        crate::migration::Migrator::up(&db, None).await.unwrap();
        let agent = agent();
        let turn = agent.begin_turn(&db, None, "保留在新存档").await.unwrap();
        agent
            .finish_turn(&db, &turn, &RunOutcome::default())
            .await
            .unwrap();
        agent.copy_to_save(&db, None, 1).await.unwrap();
        agent.copy_to_save(&db, Some(1), 1).await.unwrap();
        let id = conversation_of(&db, 1).await.unwrap().unwrap();
        assert_eq!(load_messages(&db, id).await.unwrap().len(), 1);
        agent.sync_save(&db, None).await.unwrap();
        let turn = agent.begin_turn(&db, None, "不能混入旧档").await.unwrap();
        agent
            .finish_turn(&db, &turn, &RunOutcome::default())
            .await
            .unwrap();
        agent.sync_save(&db, Some(1)).await.unwrap();
        let (_, _, messages) = agent.state_snapshot().await;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "保留在新存档");
        agent.sync_save(&db, None).await.unwrap();
        let turn = agent.begin_turn(&db, None, "旧一局").await.unwrap();
        agent
            .finish_turn(&db, &turn, &RunOutcome::default())
            .await
            .unwrap();
        agent.copy_to_save(&db, None, 2).await.unwrap();
        agent.copy_to_save(&db, Some(2), 1).await.unwrap();
        assert_eq!(load_messages(&db, id).await.unwrap()[0].content, "旧一局");
        agent.sync_save(&db, Some(2)).await.unwrap();
        assert_eq!(agent.state_snapshot().await.2[0].content, "旧一局");
        agent.reset_session().await;
        assert!(agent.state_snapshot().await.2.is_empty());
    }

    #[tokio::test]
    async fn 停止后保存半截回复并允许下一轮() {
        let agent = agent();
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let turn = agent.begin_turn(&db, None, "换成雨夜").await.unwrap();
        let (cancel, _) = agent.take_control().await;
        cancel.unwrap().cancel();
        assert!(turn.cancel.is_cancelled());
        assert!(agent.begin_turn(&db, None, "下一轮").await.is_err());
        let outcome = RunOutcome {
            content: "正在安排".into(),
            messages: vec![(LlmMessage::assistant("正在安排"), Some("思考片段".into()))],
            cancelled: true,
            ..Default::default()
        };
        agent.finish_turn(&db, &turn, &outcome).await.unwrap();
        assert!(!agent.is_running().await);
        assert_eq!(
            agent
                .session
                .lock()
                .await
                .messages
                .last()
                .unwrap()
                .reasoning
                .as_deref(),
            Some("思考片段")
        );
        let next = agent.begin_turn(&db, None, "下一轮").await.unwrap();
        assert!(agent.finish_turn(&db, &turn, &outcome).await.is_err());
        assert!(agent.is_running().await);
        assert_eq!(agent.session.lock().await.turn_id, next.turn_id);
    }

    #[tokio::test]
    async fn 保存失败保留内存且阻止切档() {
        let agent = agent();
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let mut turn = agent.begin_turn(&db, None, "测试").await.unwrap();
        turn.conversation_id = Some(42);
        agent.session.lock().await.conversation_id = Some(42);
        let outcome = RunOutcome {
            content: "保留内容".into(),
            messages: vec![(LlmMessage::assistant("保留内容"), None)],
            ..Default::default()
        };
        assert!(agent.finish_turn(&db, &turn, &outcome).await.is_err());
        assert!(!agent.is_running().await);
        assert_eq!(
            agent.session.lock().await.messages.last().unwrap().content,
            "保留内容"
        );
        assert_eq!(agent.session.lock().await.pending_messages.len(), 1);
        assert!(agent.sync_save(&db, Some(2)).await.is_err());
        assert!(agent.begin_turn(&db, None, "新请求").await.is_err());
    }
}
