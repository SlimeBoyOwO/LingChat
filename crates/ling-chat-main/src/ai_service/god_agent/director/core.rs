//! 导演 Agent 会话与状态：存档懒同步、轮次控制、消息落库。

use std::sync::Arc;

use chrono::Local;
use sea_orm::DatabaseConnection;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{LlmSlot, LlmUsage};
use crate::ai_service::skill_agent::db;
use crate::ai_service::skill_agent::events::Usage as AgentUsage;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::LlmMessage;
use crate::db::entities::agent_message;

use super::{DirectorContext, DirectorMessage};

/// 一轮对话的落库与收尾凭据。
pub struct TurnContext {
    /// 用户消息的 DB id；0 表示自由对话未落库。
    pub user_id: i32,
    /// 本轮写入的导演会话 id；切档后仍按它落库。
    pub conversation_id: Option<i32>,
    /// 本轮工具调用轮次上限，开始时读取一次。
    pub max_tool_rounds: usize,
    pub cancel: CancellationToken,
}

/// 导演会话状态。与 `GameStatus.active_save_id` 不一致时懒重载。
#[derive(Default)]
pub struct DirectorSession {
    /// 已同步的存档 ID。
    pub save_id: Option<i32>,
    /// 该存档对应的导演会话行 id；自由对话时为 None。
    pub conversation_id: Option<i32>,
    pub messages: Vec<DirectorMessage>,
    /// 上次真正发给 LLM 的上下文快照，供「查看记忆」展示。
    pub last_context: Option<DirectorContext>,
    pub running: bool,
    /// 本轮取消令牌（`director_stop_chat` 触发）。
    pub cancel: Option<CancellationToken>,
    /// 当前运行的任务句柄（善后用，不靠 abort 停）。
    pub task: Option<tauri::async_runtime::JoinHandle<()>>,
}

pub struct DirectorAgent {
    /// 与中级上帝 Agent 共用同一槽位，热切换 LLM 自动生效。
    pub llm: LlmSlot,
    pub session: tokio::sync::Mutex<DirectorSession>,
    pub(super) tools: Arc<ToolRegistry>,
}

impl DirectorAgent {
    pub fn new(llm: LlmSlot, tools: Arc<ToolRegistry>) -> Self {
        Self {
            llm,
            session: tokio::sync::Mutex::new(DirectorSession::default()),
            tools,
        }
    }

    // ============================================================
    // 会话状态
    // ============================================================

    /// 把会话同步到当前存档。
    ///
    /// None 到 Some 是常态路径：自动存档会在自由对话里建档并绑定存档，
    /// 已聊的消息要收编进新存档，而不是凭空消失。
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
        // 现场可能整体换过，旧快照不再代表下一次请求
        session.last_context = None;

        match save_id {
            None => {
                session.save_id = None;
                session.conversation_id = None;
                session.messages.clear();
            },
            Some(new_id) => {
                // 自由对话转成有档：内存里已聊的消息收编进该档的导演线
                let adopts_memory = session.save_id.is_none() && !session.messages.is_empty();
                let conversation_id = if adopts_memory {
                    Some(db::get_or_create_director_conversation(db, new_id).await?)
                } else {
                    // 还没聊过就不建空会话，首次发言时再建
                    db::latest_director_conversation(db, new_id)
                        .await?
                        .map(|conversation| conversation.id)
                };
                if adopts_memory {
                    if let Some(conversation_id) = conversation_id {
                        for message in &session.messages {
                            db::append_director_message(
                                db,
                                conversation_id,
                                &message.to_llm(),
                                message.reasoning.as_deref(),
                                None,
                            )
                            .await?;
                        }
                    }
                }
                session.save_id = Some(new_id);
                session.conversation_id = conversation_id;
                session.messages = match conversation_id {
                    Some(id) => load_messages(db, id).await?,
                    None => Vec::new(),
                };
            },
        }
        Ok(())
    }

    /// 侧栏 / 切档后拉取的会话快照。
    pub async fn state_snapshot(&self) -> (Option<i32>, bool, Vec<DirectorMessage>) {
        let session = self.session.lock().await;
        (session.save_id, session.running, session.messages.clone())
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

    /// 把本轮任务句柄交给会话持有（停止时 await 它等落库完成）。
    pub async fn set_task(&self, task: tauri::async_runtime::JoinHandle<()>) {
        self.session.lock().await.task = Some(task);
    }

    /// 取走取消令牌与任务句柄，交给停止命令。
    pub async fn take_control(
        &self,
    ) -> (
        Option<CancellationToken>,
        Option<tauri::async_runtime::JoinHandle<()>>,
    ) {
        let mut session = self.session.lock().await;
        (session.cancel.take(), session.task.take())
    }

    // ============================================================
    // 一轮对话的准备
    // ============================================================

    /// 同步存档、落库用户消息、占住运行位，返回本轮凭据。
    pub async fn begin_turn(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        text: &str,
        max_tool_rounds: usize,
    ) -> Result<TurnContext, String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id).await?;

        let (conversation_id, user_id) = match session.save_id {
            Some(active) => {
                let conversation_id = db::get_or_create_director_conversation(db, active).await?;
                session.conversation_id = Some(conversation_id);
                let id = db::append_director_message(
                    db,
                    conversation_id,
                    &LlmMessage::user(text),
                    None,
                    None,
                )
                .await?;
                (Some(conversation_id), id)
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
        let cancel = CancellationToken::new();
        session.cancel = Some(cancel.clone());
        session.running = true;

        Ok(TurnContext {
            user_id,
            conversation_id,
            max_tool_rounds,
            cancel,
        })
    }

    /// 清空当前存档的导演线（DB + 内存）。
    pub async fn clear(&self, db: &DatabaseConnection, save_id: Option<i32>) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id).await?;
        if let Some(conversation_id) = session.conversation_id {
            db::clear_messages(db, conversation_id).await?;
        }
        session.messages.clear();
        session.last_context = None;
        Ok(())
    }

    /// 写一条消息到数据库与内存会话（切档后内存只保留新档的线）。
    pub(super) async fn record_message(
        &self,
        db: &DatabaseConnection,
        turn: &TurnContext,
        msg: &LlmMessage,
        reasoning: Option<&str>,
        usage: Option<&AgentUsage>,
    ) -> i32 {
        let mut message_id = 0;
        if let Some(conversation_id) = turn.conversation_id {
            match db::append_director_message(db, conversation_id, msg, reasoning, usage).await {
                Ok(id) => message_id = id,
                Err(e) => tracing::warn!("导演消息落库失败: {e}"),
            }
        }

        let mut session = self.session.lock().await;
        if session.conversation_id == turn.conversation_id {
            session.messages.push(DirectorMessage {
                id: message_id,
                role: msg.role.clone(),
                content: msg.content.clone(),
                reasoning: reasoning.map(str::to_string),
                tool_calls: msg.tool_calls.clone(),
                tool_call_id: msg.tool_call_id.clone(),
                created_at: Local::now().naive_local().to_string(),
            });
        }
        message_id
    }

    pub(super) async fn clear_running(&self) {
        let mut session = self.session.lock().await;
        session.running = false;
        session.cancel = None;
    }

    /// 收尾：落库最终回复、写回会话、清掉运行位。返回消息 id。
    pub(super) async fn finish_turn(
        &self,
        db: &DatabaseConnection,
        turn: &TurnContext,
        content: String,
        reasoning: String,
        usage: Option<LlmUsage>,
    ) -> i32 {
        let has_output = !content.is_empty() || !reasoning.is_empty();
        let reasoning_opt = (!reasoning.is_empty()).then_some(reasoning);
        let mut message_id = 0;

        if has_output {
            let usage = usage.map(to_agent_usage);
            message_id = self
                .record_message(
                    db,
                    turn,
                    &LlmMessage::assistant(content),
                    reasoning_opt.as_deref(),
                    usage.as_ref(),
                )
                .await;
        }
        self.clear_running().await;
        message_id
    }
}

pub(super) fn to_agent_usage(usage: LlmUsage) -> AgentUsage {
    AgentUsage {
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        total_tokens: usage.total_tokens,
        cached_tokens: usage.cached_tokens,
    }
}

/// 从 DB 读回该会话的全部消息。
async fn load_messages(
    db: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Vec<DirectorMessage>, String> {
    Ok(db::list_messages(db, conversation_id)
        .await?
        .iter()
        .map(model_to_message)
        .collect())
}

fn model_to_message(m: &agent_message::Model) -> DirectorMessage {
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
