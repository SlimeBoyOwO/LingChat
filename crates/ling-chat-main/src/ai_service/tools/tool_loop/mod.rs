//! 普通聊天的工具闭环：按轮次驱动「决策 → 呈现栅栏 → 执行工具 → 续写」，直到模型不再调用工具。
//!
//! 流程控制见 `core`，这里只做会话/呈现相关的接入；工具集计算见 `toolset`，
//! 一批调用的执行见 `execute`，工具结果的提示附加与长期记忆裁剪见 `history`。

pub(crate) mod core;
mod execute;
pub(crate) mod history;
mod toolset;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use futures_util::StreamExt;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::memory::recall::{RecallSession, RecallStamp};
use crate::ai_service::llm::{ChunkStream, ConversationTag, LlmChunk, LlmClient};
use crate::ai_service::message_system::generator::GeneratorSource;
use crate::ai_service::message_system::producer::{PresentationChunk, PresentationStream};
use crate::ai_service::types::{LlmMessage, ToolCall};
use crate::utils::prompt::{ReplyLengthMode, scan_reply_shape};

use super::events::{
    ToolCallProgressEndGuard, emit_server_tool_result, emit_tool_call_progress_event,
};
use super::registry::ToolRegistry;
use core::{
    RoundAction, RoundOutput, RoundTools, ToolLoopDriver, ToolLoopEvent, ToolLoopOptions,
    ToolLoopPhase, ToolLoopTermination, run_tool_loop,
};
use toolset::Toolset;

/// 工具消息收集槽：流消费过程中由闭环填充，按「一轮工具调用」分组。
/// 消费完毕后调用方逐轮取走，把每轮的 assistant(tool_calls) 与 tool 结果回填到对应前导行之后。
pub type ToolMessageSink = Arc<Mutex<Vec<Vec<LlmMessage>>>>;

pub struct ToolLoopResult {
    pub stream: PresentationStream,
    pub tool_messages: ToolMessageSink,
    /// 工具闭环是否真的执行过工具。生产者据此只在工具场景暂存最后一段，
    /// 让重复的收尾段可以被丢弃，同时仍把最后一条有效回复标为完成。
    pub tool_calls_seen: Arc<AtomicBool>,
}

/// 主聊天的工具循环接入：权限/RAG 工具集、批量执行、呈现栅栏与记忆回填。
struct ChatToolLoopDriver {
    llm: Arc<LlmClient>,
    app: AppHandle,
    toolset: Toolset,
    first_tools: Option<RoundTools>,
    role_name: Option<String>,
    recall: Arc<RecallSession>,
    reply_mode: ReplyLengthMode,
    spoken_lines: usize,
    sink: ToolMessageSink,
    tool_calls_seen: Arc<AtomicBool>,
    persisted_tool_result_chars: usize,
}

#[async_trait]
impl ToolLoopDriver for ChatToolLoopDriver {
    fn resolve_tools(&mut self, round: usize) -> RoundTools {
        if round == 0
            && let Some(tools) = self.first_tools.take()
        {
            return tools;
        }
        self.toolset.resolve(self.role_name.as_deref())
    }

    fn uses_presentation_fence(&self) -> bool {
        true
    }

    async fn ensure_ready(&mut self) -> Result<()> {
        ensure_session_current(&self.app, &self.recall).await
    }

    fn prepare_request(
        &mut self,
        _round: usize,
        phase: ToolLoopPhase,
        messages: &mut Vec<LlmMessage>,
    ) {
        match phase {
            // 首轮请求前不追加提示
            ToolLoopPhase::Tools(0) => {},
            ToolLoopPhase::Tools(_) => {
                history::attach_line_budget(messages, self.reply_mode, self.spoken_lines);
            },
            ToolLoopPhase::Synthesis { .. } => {
                history::attach_line_budget(messages, self.reply_mode, self.spoken_lines);
                history::attach_final_synthesis(messages, self.reply_mode, self.spoken_lines);
            },
        }
    }

    fn on_request(&mut self, request: usize, messages: &[LlmMessage], tools: Option<&RoundTools>) {
        let definitions = tools
            .map(|tools| tools.definitions.as_slice())
            .unwrap_or(&[]);
        record_request_context(&self.llm, request, messages, definitions);
    }

    fn prepare_calls(&mut self, _round: usize, calls: &mut Vec<ToolCall>) -> Result<()> {
        execute::validate_call_ids(calls)
    }

    async fn execute_tools(
        &mut self,
        _round: usize,
        tools: RoundTools,
        output: RoundOutput,
        messages: &mut Vec<LlmMessage>,
    ) -> Result<RoundAction> {
        self.spoken_lines += scan_reply_shape(&output.content).len();
        if let Some(budget) = self.reply_mode.tool_turn_budget() {
            tracing::info!(
                spoken = self.spoken_lines,
                budget,
                left = budget.saturating_sub(self.spoken_lines),
                "工具回合台词额度"
            );
        }
        self.tool_calls_seen.store(true, Ordering::Release);

        let outcome = {
            let env = execute::BatchEnv {
                app: &self.app,
                registry: self.toolset.registry(),
                tool_rag: self.toolset.tool_rag(),
                recall: &self.recall,
                role_name: self.role_name.clone(),
            };
            execute::execute_batch(&env, tools, output.content, output.calls).await?
        };

        if outcome.role_switched {
            // 切换工具已为目标角色注入 SYSTEM 并刷新记忆；这里必须切换请求上下文本身，
            // 否则同一请求的最终回复仍会沿用旧角色人设。本轮有效的结果只以占位带过去。
            let (context, switched_name) = switched_role_context(&self.app, &self.recall).await?;
            *messages = context;
            messages.extend(outcome.durable.iter().cloned());
            self.role_name = switched_name;
        } else {
            messages.extend(outcome.live);
        }
        messages.extend(outcome.images);
        self.sink.lock().await.push(history::bounded_tool_history(
            &outcome.durable,
            &mut self.persisted_tool_result_chars,
        ));
        Ok(RoundAction::Continue)
    }
}

/// 以流式请求执行普通聊天的工具闭环。
///
/// 仅支持原生流式 tools 的 provider 会携带工具定义请求。工具调用必须等到本轮
/// 流结束后才会执行，以确保参数已经由 provider 合并完整。其他 provider 保持
/// 单次普通流式请求，避免退回非流式预检。
///
/// 闭环是惰性的：决策轮次在返回的流内部驱动，内容/思考块实时透传给下游
/// 工具消息累积进 `ToolMessageSink`，
/// 待流消费完毕后由调用方读取并回填台词。
// 入参就是本轮工具闭环需要的全部上下文。
#[allow(clippy::too_many_arguments)]
pub async fn stream_with_tool_loop(
    llm: &Arc<LlmClient>,
    registry: &Arc<ToolRegistry>,
    messages: Vec<LlmMessage>,
    source: GeneratorSource,
    role_name: Option<String>,
    app: &AppHandle,
    recommended: &[String],
    recall: Arc<RecallSession>,
    reply_mode: ReplyLengthMode,
    conversation: Option<ConversationTag>,
    // 取消时不再发起下一轮工具决策请求
    cancel: &CancellationToken,
) -> Result<ToolLoopResult> {
    // 每次回复开始时读取一次设置，避免同一轮执行期间修改配置导致边界跳变。
    let (settings, tool_rag) = {
        let state = app.state::<AppState>();
        (state.tool_settings.get(), state.tool_rag.clone())
    };
    let max_tool_rounds = settings.tool_round_limit();
    // 模型缺失 / onnxruntime 不可用时 is_enabled 为 false，自动回退到全量工具下发。
    let rag_on = settings.tool_rag && tool_rag.is_enabled();
    if settings.tool_rag && !tool_rag.is_enabled() {
        tracing::info!("Tool RAG 已开启但嵌入引擎不可用，本次回退为全量工具下发");
    }
    let toolset = Toolset::new(
        registry.clone(),
        tool_rag,
        source,
        rag_on,
        recommended.to_vec(),
    );

    // 首轮工具集同时决定走不走工具闭环，算出来直接留给第 0 轮使用。
    let first_tools = toolset.resolve(role_name.as_deref());
    if first_tools.definitions.is_empty() || !llm.supports_streaming_tools() {
        if !first_tools.definitions.is_empty() {
            tracing::info!("当前 LLM Provider 不支持原生流式工具调用，跳过普通聊天工具闭环");
        }
        ensure_session_current(app, &recall).await?;
        record_request_context(llm, 0, &messages, &[]);
        return Ok(ToolLoopResult {
            stream: presentation_stream(
                llm.for_session(conversation.as_ref())
                    .complete_stream(&messages)
                    .await?,
                recall.stamp(),
            ),
            tool_messages: Arc::new(Mutex::new(Vec::new())),
            tool_calls_seen: Arc::new(AtomicBool::new(false)),
        });
    }

    let tool_messages: ToolMessageSink = Arc::new(Mutex::new(Vec::new()));
    let tool_calls_seen = Arc::new(AtomicBool::new(false));

    let driver = ChatToolLoopDriver {
        llm: llm.clone(),
        app: app.clone(),
        toolset,
        first_tools: Some(first_tools),
        role_name,
        recall: recall.clone(),
        reply_mode,
        spoken_lines: 0,
        sink: tool_messages.clone(),
        tool_calls_seen: tool_calls_seen.clone(),
        persisted_tool_result_chars: 0,
    };

    let core_stream = run_tool_loop(
        llm.clone(),
        driver,
        messages,
        ToolLoopOptions {
            max_tool_rounds,
            conversation,
            cancel: cancel.clone(),
        },
    );
    let stamp = recall.stamp();
    let event_app = app.clone();
    let stream = async_stream::try_stream! {
        let mut progress_guard: Option<ToolCallProgressEndGuard> = None;
        let mut core_stream = Box::pin(core_stream);
        while let Some(event) = core_stream.next().await {
            match event {
                ToolLoopEvent::RoundStart => {
                    drop(progress_guard.take());
                    yield PresentationChunk::Context(stamp.clone());
                },
                ToolLoopEvent::RoundStreamEnd => {
                    drop(progress_guard.take());
                },
                ToolLoopEvent::Chunk(LlmChunk::ServerToolResult { call, result }) => {
                    emit_server_tool_result(&event_app, &call, &result);
                },
                ToolLoopEvent::Chunk(chunk) => {
                    if progress_guard.is_none() {
                        progress_guard = Some(ToolCallProgressEndGuard::new(event_app.clone()));
                    }
                    match chunk {
                        LlmChunk::Content(text) => {
                            yield PresentationChunk::Chunk(LlmChunk::Content(text));
                        },
                        LlmChunk::Reasoning(text) => {
                            yield PresentationChunk::Chunk(LlmChunk::Reasoning(text));
                        },
                        LlmChunk::ToolCallProgress { name, chars } => {
                            // 参数生成进度直接转为前端事件，不进正文流
                            emit_tool_call_progress_event(&event_app, &name, chars);
                        },
                        LlmChunk::ToolCalls(_) => {},
                        other => yield PresentationChunk::Chunk(other),
                    }
                },
                ToolLoopEvent::BeforeTools(ack) => {
                    drop(progress_guard.take());
                    yield PresentationChunk::BeforeTools(ack);
                },
                ToolLoopEvent::Terminated(termination) => {
                    drop(progress_guard.take());
                    if let ToolLoopTermination::Failed { error, .. } = termination {
                        Err(anyhow!(error))?;
                    }
                    break;
                },
            }
        }
        drop(progress_guard.take());
    };

    Ok(ToolLoopResult {
        stream: Box::pin(stream),
        tool_messages,
        tool_calls_seen,
    })
}

/// 角色、存档或历史变化后旧请求作废。
async fn ensure_session_current(app: &AppHandle, recall: &RecallSession) -> Result<()> {
    let status = super::game_status_handle(app).await;
    anyhow::ensure!(
        recall.matches(&*status.lock().await),
        "角色、存档或历史已变化，取消旧请求"
    );
    Ok(())
}

/// 角色切换后用新角色重建本轮上下文，并返回它的权限名称。
async fn switched_role_context(
    app: &AppHandle,
    recall: &RecallSession,
) -> Result<(Vec<LlmMessage>, Option<String>)> {
    let status = super::game_status_handle(app).await;
    let gs = status.lock().await;
    anyhow::ensure!(
        recall.stamp().matches_history(&gs),
        "切换角色期间会话已变化，取消旧请求"
    );
    let role_id = gs
        .current_role_id
        .ok_or_else(|| anyhow!("角色切换后没有 current_role_id"))?;
    let role = gs
        .role_manager
        .get_loaded(role_id)
        .ok_or_else(|| anyhow!("角色切换后角色 {role_id} 未加载"))?;
    recall.rebase(RecallStamp::capture(
        &gs,
        role.display_name.clone().unwrap_or_default(),
    )?);
    Ok((recall.rebuild_context(role), role.display_name.clone()))
}

/// 把本轮请求的规模与工具集写进上下文状态快照，供记忆手记查看。
fn record_request_context(
    llm: &LlmClient,
    round: usize,
    messages: &[LlmMessage],
    definitions: &[crate::ai_service::types::ToolDefinition],
) {
    let config = llm.config();
    let system_chars = messages
        .iter()
        .filter(|message| message.role == "system")
        .map(|message| message.content.chars().count())
        .sum();
    crate::utils::llm_call_logger::record_chat_request(
        round,
        &config.provider,
        &config.model,
        messages.len(),
        system_chars,
        definitions
            .iter()
            .map(|definition| definition.function.name.clone())
            .collect(),
    );
}

/// 把 provider chunk 流包装成呈现层流（工具闭环外的路径不插入栅栏）。
fn presentation_stream(stream: ChunkStream, stamp: RecallStamp) -> PresentationStream {
    Box::pin(
        futures_util::stream::once(async move { Ok(PresentationChunk::Context(stamp)) }).chain(
            stream.filter_map(|chunk| async move {
                match chunk {
                    Ok(LlmChunk::ToolCalls(calls)) => {
                        if !calls.is_empty() {
                            tracing::warn!(
                                count = calls.len(),
                                "非工具调用回复流包含工具调用，已丢弃"
                            );
                        }
                        None
                    },
                    Ok(chunk) => Some(Ok(PresentationChunk::Chunk(chunk))),
                    Err(e) => Some(Err(e)),
                }
            }),
        ),
    )
}
