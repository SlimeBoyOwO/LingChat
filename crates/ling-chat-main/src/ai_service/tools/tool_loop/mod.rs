//! 普通聊天的工具闭环：按轮次驱动「决策 → 呈现栅栏 → 执行工具 → 续写」，直到模型不再调用工具。
//!
//! 工具集计算见 `toolset`，一批调用的执行见 `execute`，工具结果的提示附加与长期记忆裁剪见 `history`。

mod execute;
mod history;
mod toolset;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use futures_util::StreamExt;
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::memory::recall::{RecallSession, RecallStamp};
use crate::ai_service::llm::{ChunkStream, ConversationTag, LlmChunk, LlmClient};
use crate::ai_service::message_system::generator::GeneratorSource;
use crate::ai_service::message_system::producer::{PresentationChunk, PresentationStream};
use crate::ai_service::types::{LlmMessage, ToolDefinition};
use crate::utils::prompt::{ReplyLengthMode, scan_reply_shape};

use super::events::{
    ToolCallProgressEndGuard, emit_server_tool_result, emit_tool_call_progress_event,
};
use super::registry::ToolRegistry;
use execute::BatchEnv;
use toolset::Toolset;

/// 工具执行前等待"前导台词已经 emit"的上限。
///
/// 这段等待包含 consumer 侧的一次翻译 LLM 往返与 TTS 合成，以及 publisher 的
/// 落库与记忆刷新，因此宁宽勿窄；超时后放行工具（fail-open），顺序不完美
/// 也好过让工具链路被富化卡死。
const FENCE_ACK_TIMEOUT: Duration = Duration::from_secs(30);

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

/// 闭环所处的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// 带工具定义的决策轮，从 0 计。
    Tools(usize),
    /// 工具轮用满后不带工具定义的收尾轮；收尾仍只给工具调用且没有正文时补救一次。
    Synthesis { retried: bool },
}

impl Phase {
    /// 第 `round` 个工具轮执行完后的下一阶段。
    fn after_tools(round: usize, max_rounds: usize) -> Self {
        if round + 1 < max_rounds {
            Self::Tools(round + 1)
        } else {
            Self::Synthesis { retried: false }
        }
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
        ensure_session_current(app, &recall).await?;
        if !first_tools.definitions.is_empty() {
            tracing::info!("当前 LLM Provider 不支持原生流式工具调用，跳过普通聊天工具闭环");
        }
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
    let sink = tool_messages.clone();
    let tool_calls_seen = Arc::new(AtomicBool::new(false));
    let tool_calls_seen_in_stream = tool_calls_seen.clone();

    // 流需要 'static：闭环状态全部改为持有所有权（Arc/克隆）
    let llm = llm.clone();
    let registry = registry.clone();
    let app = app.clone();
    let cancel = cancel.clone();

    let stream = async_stream::try_stream! {
        let mut messages = messages;
        let mut role_name = role_name;
        let mut first_tools = Some(first_tools);
        let mut persisted_tool_result_chars = 0usize;
        // 这一回合已经说出去的台词句数：台词额度按整回合算，不按单轮算。
        // 每轮各自守「1~2 句」的话，连着几个工具下来就是十几句，而且大半在复述旧事。
        let mut spoken_lines = 0usize;
        let mut phase = Phase::Tools(0);

        for request in 0usize.. {
            if cancel.is_cancelled() {
                tracing::info!(request = request + 1, "本轮工具决策已取消，不再发起后续请求");
                return;
            }
            ensure_session_current(&app, &recall).await?;
            yield PresentationChunk::Context(recall.stamp());
            tracing::info!(request = request + 1, ?phase, max_tool_rounds, "开始流式聊天工具决策");

            let round_tools = match phase {
                Phase::Tools(_) => Some(
                    first_tools
                        .take()
                        .unwrap_or_else(|| toolset.resolve(role_name.as_deref())),
                ),
                Phase::Synthesis { .. } => None,
            };
            let definitions = round_tools
                .as_ref()
                .map_or(&[][..], |tools| tools.definitions.as_slice());
            record_request_context(&llm, request, &messages, definitions);
            let mut response_stream = if definitions.is_empty() {
                llm
                    .for_session(conversation.as_ref())
                    .complete_stream(&messages)
                    .await?
            } else {
                llm
                    .for_session(conversation.as_ref())
                    .complete_stream_with_tools(&messages, definitions, Some("auto"))
                    .await?
            };

            let progress_end_guard = ToolCallProgressEndGuard::new(app.clone());
            let mut tool_calls = Vec::new();
            let mut round_text = String::new();
            while let Some(chunk) = response_stream.next().await {
                match chunk? {
                    LlmChunk::ToolCalls(calls) => tool_calls.extend(calls),
                    LlmChunk::ServerToolResult { call, result } => {
                        emit_server_tool_result(&app, &call, &result);
                    }
                    LlmChunk::ToolCallProgress { name, chars } => {
                        // 参数生成进度直接转为前端事件，不进正文流
                        emit_tool_call_progress_event(&app, &name, chars);
                    }
                    LlmChunk::Content(text) => {
                        round_text.push_str(&text);
                        yield PresentationChunk::Chunk(LlmChunk::Content(text));
                    }
                    // Thinking 等其它 chunk 也一起实时透传
                    other => {
                        yield PresentationChunk::Chunk(other);
                    }
                }
            }
            // 正常路径立即结束进度；流错误或消费方提前取消时由 Drop 自动兜底。
            drop(progress_end_guard);
            // 与纠偏同一套分句规则，够用来记整回合的账
            spoken_lines += scan_reply_shape(&round_text).len();

            if tool_calls.is_empty() {
                return;
            }
            let (Phase::Tools(round), Some(tools)) = (phase, round_tools) else {
                tracing::warn!(
                    count = tool_calls.len(),
                    "无工具定义的最终收尾仍返回工具调用，已忽略"
                );
                // 只返回工具调用、正文为空时整条回复会落空并触发前端报错，补救重试一次。
                if phase == (Phase::Synthesis { retried: false }) && round_text.trim().is_empty() {
                    tracing::info!("收尾轮无正文，追加补救提示后重试一次");
                    history::attach_final_synthesis_retry(&mut messages);
                    phase = Phase::Synthesis { retried: true };
                    continue;
                }
                return;
            };

            if let Some(budget) = reply_mode.tool_turn_budget() {
                tracing::info!(
                    spoken = spoken_lines,
                    budget,
                    left = budget.saturating_sub(spoken_lines),
                    "工具回合台词额度"
                );
            }
            execute::validate_call_ids(&tool_calls)?;

            // 呈现栅栏：工具事件是裸 emit，而 ai:reply 要过 consumer 的翻译/TTS 才由
            // publisher 发出；不等前导台词真正发出，工具卡片必然抢在它前面出现。
            // 栅栏自身占一个句序号，publisher 按序推进到它时才回 ack。
            let (fence_tx, fence_rx) = oneshot::channel();
            yield PresentationChunk::BeforeTools(fence_tx);
            if !await_presentation_fence(fence_rx).await {
                return;
            }
            tool_calls_seen_in_stream.store(true, Ordering::Release);

            let env = BatchEnv {
                app: &app,
                registry: &registry,
                tool_rag: toolset.tool_rag(),
                recall: &recall,
                role_name: role_name.clone(),
            };
            let outcome = execute::execute_batch(&env, tools, round_text, tool_calls).await?;

            if outcome.role_switched {
                // 切换工具已为目标角色注入 SYSTEM 并刷新记忆；这里必须切换请求上下文本身，
                // 否则同一请求的最终回复仍会沿用旧角色人设。本轮有效的结果只以占位带过去。
                let (context, switched_name) = switched_role_context(&app, &recall).await?;
                messages = context;
                messages.extend(outcome.durable.iter().cloned());
                role_name = switched_name;
            } else {
                messages.extend(outcome.live);
            }
            messages.extend(outcome.images);
            history::attach_line_budget(&mut messages, reply_mode, spoken_lines);
            sink.lock().await.push(history::bounded_tool_history(
                &outcome.durable,
                &mut persisted_tool_result_chars,
            ));

            phase = Phase::after_tools(round, max_tool_rounds);
            if matches!(phase, Phase::Synthesis { .. }) {
                // 工具轮用满后保留一次不带工具定义的收尾生成，避免直接报错并丢掉已完成的
                // 工具结果。收尾要求写进工具结果，不追加 system 消息。
                history::attach_final_synthesis(&mut messages, reply_mode, spoken_lines);
            }
        }
    };

    Ok(ToolLoopResult {
        stream: Box::pin(stream),
        tool_messages,
        tool_calls_seen,
    })
}

/// 等待前导台词呈现完毕；返回 false 表示本轮工具调用应当取消。
async fn await_presentation_fence(fence: oneshot::Receiver<bool>) -> bool {
    let started = Instant::now();
    match tokio::time::timeout(FENCE_ACK_TIMEOUT, fence).await {
        Ok(Ok(reply_expected)) => {
            tracing::info!(
                waited_ms = started.elapsed().as_millis() as u64,
                reply_expected,
                "工具执行前的呈现栅栏已放行"
            );
            true
        },
        Ok(Err(_)) => {
            // ack 被丢弃：emit 失败 / producer 报错 / 整轮取消。此时执行有副作用的工具
            // 不可接受，且必须早于组装 assistant 消息返回，否则历史里会留下
            // "有 tool_calls 却无 tool 结果"的坏配对。
            tracing::warn!("工具执行前的呈现栅栏被丢弃，本轮工具调用取消");
            false
        },
        Err(_) => {
            // 等太久（通常卡在翻译/TTS）：放行工具，顺序可能不完美，但整轮不会挂死。
            tracing::warn!(
                timeout_ms = FENCE_ACK_TIMEOUT.as_millis() as u64,
                "等待前导台词呈现超时，继续执行工具（顺序可能不完美）"
            );
            true
        },
    }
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
    definitions: &[ToolDefinition],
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
