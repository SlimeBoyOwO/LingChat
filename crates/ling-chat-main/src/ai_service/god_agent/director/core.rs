//! 导演 Agent 本体：持有 LLM 槽位与会话，转调拼接、工具、循环、状态、持久化五层。
//!
//! 这一层只做编排，不内联采集（调拼接层）、不内联工具实现（调工具层）、
//! 不写循环细节（调循环层）。

use std::sync::Arc;

use chrono::Local;
use sea_orm::DatabaseConnection;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::llm::{LlmSlot, slot_snapshot};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::LlmMessage;

use super::context::{assemble, compose_request};
use super::draft::{DraftScript, DraftSlot, DraftSnapshot, DraftState};
use super::event_tools::execute_for_draft;
use super::run::{RunOutcome, RunRequest, run};
use super::session::{self, conversation_of, load_messages};
use super::{DirectorAgentEvent, DirectorContext, DirectorMessage};

const DRAFT_INSTRUCTION: &str = r#"现在给接下来的对话写一段小剧本，给正在进行的对话引入新的变化。
只输出一个 JSON 对象，形如 {"title":"标题","summary":"为什么这样安排","events":[{"type":"narration","arguments":{}}]}。
events 写 8 到 12 条，type 只能取 narration / player / background / background_effect / present_pic / music / sound / ambient 之一，
arguments 的字段照 director_list_events 的说明写，素材文件名必须真实存在。
不要重复上面已经演过的安排，要往前推进。"#;

fn save_key(save_id: Option<i32>) -> i32 {
    save_id.unwrap_or(0)
}

/// 当前存档的草案槽（不存在就建一个空槽）。
pub fn slot_of(session: &mut DirectorSession) -> &mut DraftSlot {
    let key = save_key(session.save_id);
    session.drafts.entry(key).or_default()
}
/// 当前存档的令牌是否仍是这个（只读版，等待主对话结束时轮询用）。
fn token_is_current(session: &DirectorSession, token: u64) -> bool {
    session
        .drafts
        .get(&save_key(session.save_id))
        .map(|slot| slot.token_is_current(token))
        .unwrap_or(false)
}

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
    /// 小剧本状态与调度：按存档分开存，切档不串档、切回来还在。键 0 表示自由对话。
    pub drafts: std::collections::HashMap<i32, DraftSlot>,
    pub turns: std::collections::HashMap<i32, usize>,
}

pub struct DirectorAgent {
    pub llm: LlmSlot,
    pub session: tokio::sync::Mutex<DirectorSession>,
    pub registry: Arc<ToolRegistry>,
    /// 读写设置用；无宿主环境（测试）时为 None。
    pub app: Option<tauri::AppHandle>,
}

impl DirectorAgent {
    /// 绑定 AppHandle，供设置持久化用。
    pub fn with_app(mut self, app: tauri::AppHandle) -> Self {
        self.app = Some(app);
        self
    }

    pub fn new(llm: LlmSlot) -> Self {
        Self {
            llm,
            app: None,
            session: tokio::sync::Mutex::new(DirectorSession::default()),
            registry: Arc::new(super::tools::director_registry()),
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
                    Some(
                        crate::ai_service::skill_agent::db::get_or_create_director_conversation(
                            db, new_id,
                        )
                        .await?,
                    )
                } else {
                    // 还没聊过就不建空会话，首次发言时再建
                    conversation_of(db, new_id).await?
                };
                if adopts_memory && let Some(id) = conversation_id {
                    for message in &session.messages {
                        session::append(
                            db,
                            Some(id),
                            &message.to_llm(),
                            message.reasoning.as_deref(),
                        )
                        .await?;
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

    pub async fn state_snapshot(
        &self,
    ) -> (
        Option<i32>,
        bool,
        Vec<DirectorMessage>,
        DraftSnapshot,
        usize,
        bool,
    ) {
        let session = self.session.lock().await;
        let slot = session.drafts.get(&save_key(session.save_id));
        let snapshot = slot.map(|d| d.snapshot()).unwrap_or(DraftSnapshot {
            state: "idle".to_string(),
            draft: None,
            error: None,
        });
        (
            session.save_id,
            session.running,
            session.messages.clone(),
            snapshot,
            slot.map(|d| d.interval)
                .unwrap_or(DraftSlot::DEFAULT_INTERVAL),
            slot.map(|d| d.enabled).unwrap_or(false),
        )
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
        let key = save_key(session.save_id);
        *session.turns.entry(key).or_insert(0) += 1;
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
        let assembled = assemble(gs, window, &prior_scripts(&session.messages));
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
        let assembled = assemble(gs, window, &prior_scripts(&session.messages));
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
        let key = save_key(session.save_id);
        session.drafts.remove(&key);
        session.turns.insert(key, 0);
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

impl DirectorAgent {
    pub async fn draft_snapshot(&self) -> DraftSnapshot {
        let mut session = self.session.lock().await;
        slot_of(&mut session).snapshot()
    }

    /// 把开关与间隔写进当前存档槽。
    async fn put_mode(&self, enabled: bool, interval: usize) {
        let mut session = self.session.lock().await;
        let slot = slot_of(&mut session);
        slot.enabled = enabled;
        slot.interval = interval;
    }

    pub async fn set_mode(&self, enabled: bool, interval: usize) -> DraftSnapshot {
        let interval = interval.clamp(DraftSlot::MIN_INTERVAL, DraftSlot::MAX_INTERVAL);
        self.put_mode(enabled, interval).await;
        // 开关与间隔是玩家的设置，要跨重启保留：只放内存等于每次启动都被重置
        persist_mode(self.app.as_ref(), enabled, interval);
        self.draft_snapshot().await
    }

    /// 启动时把持久化的开关与间隔灌进当前存档槽。
    pub async fn restore_mode(&self) {
        if let Some((enabled, interval)) = load_mode(self.app.as_ref()) {
            self.put_mode(enabled, interval).await;
        }
    }

    /// 周期判定：只在全部条件满足时才该生成。
    pub async fn should_generate(&self, free_dialogue: bool) -> bool {
        let mut session = self.session.lock().await;
        let turns = *session.turns.get(&save_key(session.save_id)).unwrap_or(&0);
        slot_of(&mut session).should_generate(free_dialogue, turns)
    }

    /// 领令牌并进「生成中」；不满足条件时返回 None。
    pub async fn begin_generate(&self) -> Option<u64> {
        let mut session = self.session.lock().await;
        let slot = slot_of(&mut session);
        if slot.state() != DraftState::Idle {
            return None;
        }
        slot.transition(DraftState::Generating).ok()?;
        Some(slot.next_token())
    }

    /// 后台生成草案。结果回来先校验状态与令牌，对不上就丢弃。
    pub async fn generate_draft(&self, app: AppHandle, token: u64, model: LlmSlot) {
        let request = {
            let session = self.session.lock().await;
            build_draft_request(&session.messages)
        };
        let result = call_draft_model(&model, request).await;

        let mut session = self.session.lock().await;
        // 6.1-①：生成期间玩家又发了消息，等主对话结束再落草案，不抢占舞台。
        // 令牌此时仍有效，但状态先回空闲，等下一轮触发再补。
        while session.running {
            drop(session);
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            session = self.session.lock().await;
            if !token_is_current(&session, token) {
                return;
            }
        }
        let slot = slot_of(&mut session);
        if !slot.token_is_current(token) || slot.state() != DraftState::Generating {
            tracing::info!("丢弃迟到的草案生成结果");
            return;
        }
        match result {
            Ok((title, summary, events)) => {
                slot.draft = Some(DraftScript {
                    id: format!("draft-{token}"),
                    title,
                    summary,
                    events,
                    created_at: Local::now().to_rfc3339(),
                });
                let _ = slot.transition(DraftState::Pending);
            },
            Err(message) => {
                slot.error = Some(message);
                let _ = slot.transition(DraftState::Failed);
            },
        }
        let snapshot = slot.snapshot();
        drop(session);
        // 通知前端刷新草案页签
        let _ = app.emit("director:draft", snapshot);
    }

    /// 丢弃草案：状态回空闲，间隔基线不推进。
    pub async fn discard_draft(&self) -> Result<DraftSnapshot, String> {
        let mut session = self.session.lock().await;
        let slot = slot_of(&mut session);
        if slot.state() == DraftState::Applying {
            return Err("正在投放，不能丢弃".to_string());
        }
        slot.draft = None;
        slot.error = None;
        slot.state = Some(DraftState::Idle);
        Ok(slot.snapshot())
    }

    pub async fn confirm_draft(
        &self,
        db: &DatabaseConnection,
        app: &AppHandle,
    ) -> Result<usize, String> {
        // 先取出草案并占住状态，DB 与事件执行都在锁外做
        let (script, conversation_id, token, turns) = {
            let mut session = self.session.lock().await;
            let turns = *session.turns.get(&save_key(session.save_id)).unwrap_or(&0);
            let conversation_id = session.conversation_id;
            let slot = slot_of(&mut session);
            if slot.state() != DraftState::Pending {
                return Err("当前没有待确认的草案".to_string());
            }
            let script = slot.draft.clone().ok_or("草案为空")?;
            slot.transition(DraftState::Applying)
                .map_err(|e| e.to_string())?;
            (script, conversation_id, slot.token, turns)
        };

        let calls = super::draft::to_calls(&script);
        let mut results = Vec::new();
        for (call, event) in calls.iter().zip(script.events.iter()) {
            let output =
                match execute_for_draft(&event.event_type, &event.arguments, app, None).await {
                    Ok(value) => value.to_string(),
                    Err(e) => serde_json::json!({"ok": false, "error": {"message": e.to_string()}})
                        .to_string(),
                };
            results.push((call.id.clone(), output));
        }
        // 判断交付成败要看结构化字段：字符串包含会被错误消息里的同样文字骗过
        let delivered = results
            .iter()
            .filter(|(_, output)| {
                serde_json::from_str::<serde_json::Value>(output)
                    .ok()
                    .and_then(|v| v.get("delivered").and_then(|d| d.as_bool()))
                    .unwrap_or(false)
            })
            .count();

        let record =
            session::append_script_record(db, conversation_id, &script.summary, &calls, &results)
                .await;

        let mut session = self.session.lock().await;
        // 记录已经写进去了：即使草案中途被替换，也要把状态放回空闲，
        // 否则页签卡在「投放中」，之后既丢弃不了、也生成不了新的
        if !slot_of(&mut session).token_is_current(token) {
            let slot = slot_of(&mut session);
            slot.state = Some(DraftState::Idle);
            slot.draft = None;
        }
        match record {
            Ok(messages) if session.conversation_id == conversation_id => {
                session.messages.extend(messages)
            },
            Ok(_) => {},
            Err(e) => tracing::warn!("草案落库失败: {e}"),
        }
        let slot = slot_of(&mut session);
        slot.draft = None;
        slot.state = Some(DraftState::Idle);
        // 基线只在全部投放成功后推进：失败的那段没演成，不该占用本轮额度
        if delivered == script.events.len() {
            slot.advance_baseline(turns, Some(script.title.clone()));
        }
        drop(session);

        // 投放收尾：补一个明确的结束信号，界面立刻回到可输入状态
        emit_script_end(app);
        Ok(delivered)
    }

    /// 切档限制：生成中不允许切档。
    pub async fn assert_can_switch_save(&self) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if slot_of(&mut session).state() == DraftState::Generating {
            return Err("小剧本正在生成，请稍候再切档".to_string());
        }
        Ok(())
    }
}

/// 投放结束后补一个带 isFinal 的明确收尾信号，避免界面永久停在等待态。
fn emit_script_end(app: &AppHandle) {
    let payload = crate::ai_service::game_system::script_engine::responses::ScriptEndPayload {
        completed: true,
    };
    if let Err(e) = app.emit(
        crate::ai_service::game_system::script_engine::responses::event_names::SCRIPT_END,
        &payload,
    ) {
        tracing::warn!("导演投放收尾信号发送失败: {e}");
    }
}

fn prior_scripts(messages: &[DirectorMessage]) -> Vec<LlmMessage> {
    let taken: Vec<LlmMessage> = messages
        .iter()
        .filter(|m| m.role == "assistant" && m.tool_calls.is_some() && !m.content.trim().is_empty())
        .rev()
        .take(2)
        .map(DirectorMessage::to_llm)
        .collect();
    taken.into_iter().rev().collect()
}

fn build_draft_request(messages: &[DirectorMessage]) -> Vec<LlmMessage> {
    let mut request = vec![
        LlmMessage::system(DRAFT_INSTRUCTION),
        // 必须把字段说明一起给模型：只给指令时它会把参数写成 content / name 这类
        // 不存在的键，确认阶段统统校验失败，草案等于白生成
        LlmMessage::system(event_field_reference()),
    ];
    let tail: Vec<&DirectorMessage> = messages.iter().rev().take(6).collect();
    for message in tail.into_iter().rev() {
        if message.role == "user" || message.role == "assistant" {
            request.push(message.to_llm());
        }
    }
    request
}

/// 从事件字典生成草案用的字段说明，与工具参数同源，不手抄第二份。
fn event_field_reference() -> String {
    use super::event_tools::DIRECTOR_EVENT_TOOLS;
    let schema = crate::ai_service::game_system::script_engine::schema::build_schema();
    let mut out =
        String::from("可用的 events 类型与字段（arguments 只能写下列键，键名大小写照抄）：");
    for event in schema
        .events
        .iter()
        .filter(|e| DIRECTOR_EVENT_TOOLS.contains(&e.type_key))
    {
        out.push_str(&format!(
            "
- {}",
            event.type_key
        ));
        let fields: Vec<String> = event
            .fields
            .iter()
            .map(|f| {
                let mut text = format!("{}（{}）", f.key, f.label);
                if f.required {
                    text.push_str(" 必填");
                }
                if !f.options.is_empty() {
                    text.push_str(&format!(" 可选值：{}", f.options.join("/")));
                }
                text
            })
            .collect();
        out.push_str(&format!("：{}", fields.join("，")));
    }
    out.push_str(
        "
另有公共字段 duration（秒）：负数或省略表示等玩家点击，0 立即继续。",
    );
    out
}

async fn call_draft_model(
    model: &LlmSlot,
    messages: Vec<LlmMessage>,
) -> Result<(String, String, Vec<super::draft::DraftEvent>), String> {
    let Some(client) = slot_snapshot(model).await else {
        return Err("没有可用模型".to_string());
    };
    let response = client
        .complete(&messages)
        .await
        .map_err(|e| format!("生成草案失败：{e}"))?;
    let payload = extract_json(&response).ok_or_else(|| "草案不是合法 JSON".to_string())?;
    let (title, summary, mut events) = super::draft::parse_draft(&payload)?;
    if events.len() < 8 {
        return Err(format!("草案只有 {} 条事件，至少要 8 条", events.len()));
    }
    events.truncate(12);
    Ok((title, summary, events))
}

/// 从模型输出里挖出第一个 JSON 对象，容忍代码围栏与前后废话。
fn extract_json(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(text.get(start..=end)?).ok()
}

/// 读持久化的开关与间隔；两项都在才算有效。
fn load_mode(app: Option<&tauri::AppHandle>) -> Option<(bool, usize)> {
    use tauri_plugin_store::StoreExt;
    let store = app?.store(crate::config::STORE_FILE).ok()?;
    let enabled = store.get(crate::config::keys::DIRECTOR_DRAFT_ENABLED)?;
    let enabled = match enabled {
        serde_json::Value::Bool(b) => b,
        serde_json::Value::String(s) => s == "true",
        _ => return None,
    };
    let interval = match store.get(crate::config::keys::DIRECTOR_DRAFT_INTERVAL)? {
        serde_json::Value::Number(n) => n.as_u64()? as usize,
        serde_json::Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    Some((
        enabled,
        interval.clamp(DraftSlot::MIN_INTERVAL, DraftSlot::MAX_INTERVAL),
    ))
}

/// 落盘；没有宿主环境时静默跳过（测试路径）。
fn persist_mode(app: Option<&tauri::AppHandle>, enabled: bool, interval: usize) {
    use tauri_plugin_store::StoreExt;
    let Some(app) = app else { return };
    let Ok(store) = app.store(crate::config::STORE_FILE) else {
        return;
    };
    store.set(
        crate::config::keys::DIRECTOR_DRAFT_ENABLED,
        serde_json::json!(enabled),
    );
    store.set(
        crate::config::keys::DIRECTOR_DRAFT_INTERVAL,
        serde_json::json!(interval),
    );
    if let Err(e) = store.save() {
        tracing::warn!("导演设置落盘失败: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent() -> DirectorAgent {
        // 空槽位即可：这些用例只碰会话状态，不发请求
        DirectorAgent::new(Arc::new(tokio::sync::RwLock::new(None)))
    }

    /// A9：生成中不允许切档，也不允许重复触发。
    #[tokio::test]
    async fn 生成中切档被拒且不可重复触发() {
        let agent = agent();
        assert!(agent.assert_can_switch_save().await.is_ok());
        assert!(agent.begin_generate().await.is_some(), "空闲态应能领到令牌");
        assert_eq!(agent.draft_snapshot().await.state, "generating");
        assert!(
            agent.assert_can_switch_save().await.is_err(),
            "生成中必须拒绝切档"
        );
        assert!(
            agent.begin_generate().await.is_none(),
            "已在生成中不应重复触发"
        );
    }
    #[tokio::test]
    async fn 开关与间隔可设置且被钳制() {
        let agent = agent();
        agent.set_mode(true, 3).await;
        let (_, _, _, _, interval, enabled) = agent.state_snapshot().await;
        assert!(enabled);
        assert_eq!(interval, 3);
        agent.set_mode(true, 0).await;
        assert_eq!(agent.state_snapshot().await.4, DraftSlot::MIN_INTERVAL);
        agent.set_mode(true, 999).await;
        assert_eq!(agent.state_snapshot().await.4, DraftSlot::MAX_INTERVAL);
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

    /// 切档不串档：草案按存档分槽，切走再切回仍在。
    #[tokio::test]
    async fn 草案按存档分槽() {
        let agent = agent();
        let mut session = agent.session.lock().await;
        session.save_id = Some(1);
        slot_of(&mut session).enabled = true;
        slot_of(&mut session).interval = 7;
        session.save_id = Some(2);
        assert_eq!(slot_of(&mut session).interval, DraftSlot::DEFAULT_INTERVAL);
        session.save_id = Some(1);
        assert_eq!(slot_of(&mut session).interval, 7, "切回原档配置仍在");
    }
}
