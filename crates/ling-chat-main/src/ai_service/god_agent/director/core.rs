//! 导演 Agent 会话与状态：局面同步、轮次控制、存档时统一落库。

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

/// 一轮对话的收尾凭据。
pub struct TurnContext {
    /// 本轮所属的局面代号；局面重建后迟到的消息不再写回会话。
    pub generation: u64,
    /// 本轮工具调用轮次上限，开始时读取一次。
    pub max_tool_rounds: usize,
    pub cancel: CancellationToken,
}

/// 导演会话状态。消息只保存在当前局面内存，存档时写入对应存档。
#[derive(Default)]
pub struct DirectorSession {
    /// 已同步的局面代号（GameStatus 每重建一次局面递增）。
    pub generation: Option<u64>,
    /// 当前局面绑定的存档 ID。
    pub save_id: Option<i32>,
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

    /// 把会话同步到当前局面。
    ///
    /// 局面代号变化代表新开、切角色、清空对话或读档：丢弃旧会话，
    /// 有档时从该档保存的导演线恢复。同一局面里首次绑档或另存新档只更新存档编号，保留内存会话。
    pub async fn sync_state(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        generation: u64,
    ) -> Result<(), String> {
        let mut session = self.session.lock().await;
        Self::sync_locked(&mut session, db, save_id, generation).await
    }

    async fn sync_locked(
        session: &mut DirectorSession,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        generation: u64,
    ) -> Result<(), String> {
        if session.generation == Some(generation) {
            session.save_id = save_id;
            return Ok(());
        }
        if session.running
            && let Some(cancel) = session.cancel.take()
        {
            cancel.cancel();
        }
        session.generation = Some(generation);
        session.save_id = save_id;
        session.last_context = None;
        session.messages.clear();
        if let Some(sid) = save_id
            && let Some(conversation) = db::latest_director_conversation(db, sid).await?
        {
            session.messages = load_messages(db, conversation.id).await?;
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

    /// 同步局面、写入用户消息、占住运行位，返回本轮凭据。
    pub async fn begin_turn(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        generation: u64,
        text: &str,
        max_tool_rounds: usize,
    ) -> Result<TurnContext, String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id, generation).await?;

        session.messages.push(DirectorMessage {
            id: 0,
            role: "user".to_string(),
            content: text.to_string(),
            reasoning: None,
            tool_calls: None,
            tool_call_id: None,
            created_at: Local::now().naive_local().to_string(),
            usage: None,
        });
        let cancel = CancellationToken::new();
        session.cancel = Some(cancel.clone());
        session.running = true;

        Ok(TurnContext {
            generation,
            max_tool_rounds,
            cancel,
        })
    }

    /// 清空当前存档的导演线（DB + 内存）。
    pub async fn clear(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        generation: u64,
    ) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if session.running {
            return Err("导演正在生成回复，请稍候".to_string());
        }
        Self::sync_locked(&mut session, db, save_id, generation).await?;
        if let Some(sid) = save_id
            && let Some(conversation) = db::latest_director_conversation(db, sid).await?
        {
            db::clear_messages(db, conversation.id).await?;
        }
        session.messages.clear();
        session.last_context = None;
        Ok(())
    }

    /// 把当前局面的导演会话写入目标存档（整线替换）。另存新档时把历史一起带过去。
    pub async fn persist_for_game(
        &self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        generation: u64,
        target_save_id: i32,
    ) -> Result<(), String> {
        let mut session = self.session.lock().await;
        Self::sync_locked(&mut session, db, save_id, generation).await?;
        let snapshot = session.messages.clone();

        if snapshot.is_empty() {
            if let Some(conversation) = db::latest_director_conversation(db, target_save_id).await?
            {
                db::clear_messages(db, conversation.id).await?;
            }
        } else {
            let conversation_id =
                db::get_or_create_director_conversation(db, target_save_id).await?;
            db::clear_messages(db, conversation_id).await?;
            let mut ids = Vec::with_capacity(snapshot.len());
            for message in &snapshot {
                let id = db::insert_message(
                    db,
                    conversation_id,
                    &message.to_llm(),
                    message.reasoning.as_deref(),
                    message.usage.as_ref(),
                )
                .await?;
                ids.push(id);
            }
            db::touch_conversation(db, conversation_id).await?;
            if session.generation == Some(generation) && session.messages.len() == snapshot.len() {
                for (message, id) in session.messages.iter_mut().zip(ids) {
                    message.id = id;
                }
            }
        }
        session.save_id = Some(target_save_id);
        Ok(())
    }

    /// 写一条消息到内存会话（同时更新当前局面才收）。
    pub(super) async fn record_message(
        &self,
        turn: &TurnContext,
        msg: &LlmMessage,
        reasoning: Option<&str>,
        usage: Option<&AgentUsage>,
    ) -> i32 {
        let mut session = self.session.lock().await;
        if session.generation == Some(turn.generation) {
            session.messages.push(DirectorMessage {
                id: 0,
                role: msg.role.clone(),
                content: msg.content.clone(),
                reasoning: reasoning.map(str::to_string),
                tool_calls: msg.tool_calls.clone(),
                tool_call_id: msg.tool_call_id.clone(),
                created_at: Local::now().naive_local().to_string(),
                usage: usage.cloned(),
            });
        }
        0
    }

    pub(super) async fn clear_running(&self) {
        let mut session = self.session.lock().await;
        session.running = false;
        session.cancel = None;
    }

    /// 收尾：把最终回复写入内存会话、清掉运行位。
    pub(super) async fn finish_turn(
        &self,
        turn: &TurnContext,
        content: String,
        reasoning: String,
        usage: Option<LlmUsage>,
    ) -> i32 {
        let has_output = !content.is_empty() || !reasoning.is_empty();
        let reasoning_opt = (!reasoning.is_empty()).then_some(reasoning);

        if has_output {
            let usage = usage.map(to_agent_usage);
            self.record_message(
                turn,
                &LlmMessage::assistant(content),
                reasoning_opt.as_deref(),
                usage.as_ref(),
            )
            .await;
        }
        self.clear_running().await;
        0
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
    let usage =
        (m.prompt_tokens.is_some() || m.completion_tokens.is_some() || m.cached_tokens.is_some())
            .then(|| {
                let prompt = m.prompt_tokens.unwrap_or(0).max(0) as u64;
                let completion = m.completion_tokens.unwrap_or(0).max(0) as u64;
                AgentUsage {
                    prompt_tokens: prompt,
                    completion_tokens: completion,
                    total_tokens: prompt + completion,
                    cached_tokens: m.cached_tokens.unwrap_or(0).max(0) as u64,
                }
            });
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
        usage,
    }
}
