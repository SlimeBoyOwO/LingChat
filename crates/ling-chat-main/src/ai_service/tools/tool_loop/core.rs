//! 通用多轮工具循环：多轮请求、工具轮次、收尾轮、重试与取消。
//!
//! 不依赖 Tauri 事件、数据库或呈现层；差异通过 [`ToolLoopDriver`] 交给各调用方。

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{ConversationTag, LlmChunk, LlmClient, LlmUsage};
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::history;

/// 一轮可下发的工具集。
#[derive(Clone, Debug)]
pub struct RoundTools {
    pub base_allowed: HashSet<String>,
    pub allowed: HashSet<String>,
    pub definitions: Vec<ToolDefinition>,
}

/// 工具循环所处的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolLoopPhase {
    /// 带工具定义的决策轮，从 0 计。
    Tools(usize),
    /// 工具轮用满后不带工具定义的收尾轮；收尾仍只给工具调用且没有正文时补救一次。
    Synthesis { retried: bool },
}

/// 单轮流式请求的输出。
#[derive(Clone, Debug, Default)]
pub struct RoundOutput {
    pub content: String,
    pub reasoning: String,
    pub usage: Option<LlmUsage>,
    pub calls: Vec<ToolCall>,
}

/// 工具执行后是否继续下一轮。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundAction {
    Continue,
    Stop,
}

/// 循环的可调参数。
pub struct ToolLoopOptions {
    pub max_tool_rounds: usize,
    pub conversation: Option<ConversationTag>,
    pub cancel: CancellationToken,
}

/// 工具执行前等待呈现同步的上限；超时后放行工具，避免整轮被呈现层卡死。
const FENCE_ACK_TIMEOUT: Duration = Duration::from_secs(30);

/// 循环产生的过程事件。
pub enum ToolLoopEvent {
    /// 一轮请求开始。
    RoundStart,
    /// 流式输出片段，包括工具进度和服务端已完成的工具结果。
    Chunk(LlmChunk),
    /// 一轮流式输出结束。
    RoundStreamEnd,
    /// 工具执行前的呈现同步点。
    BeforeTools(oneshot::Sender<bool>),
    /// 循环终止，携带最终结果。
    Terminated(ToolLoopTermination),
}

/// 循环的最终结果。
pub enum ToolLoopTermination {
    /// 正常结束，携带最后一轮输出。
    Finished(RoundOutput),
    /// 生成过程中取消，携带已产出的部分输出。
    Cancelled(RoundOutput),
    /// 驱动在执行工具后要求停止（如工具执行期间取消）。
    DriverStopped,
    /// 请求或执行出错，携带最后一轮已产出的输出。
    Failed { output: RoundOutput, error: String },
}

#[async_trait]
pub trait ToolLoopDriver: Send {
    /// 解析本轮下发的工具集。
    fn resolve_tools(&mut self, round: usize) -> RoundTools;

    /// 是否在工具执行前等待呈现同步。
    fn uses_presentation_fence(&self) -> bool {
        false
    }

    /// 请求前的会话一致性校验。
    async fn ensure_ready(&mut self) -> Result<()> {
        Ok(())
    }

    /// 请求前加工上下文（追加台词额度、收尾提示等）。
    fn prepare_request(
        &mut self,
        round: usize,
        phase: ToolLoopPhase,
        messages: &mut Vec<LlmMessage>,
    );

    /// 请求即将发出前记录本次请求。
    fn on_request(&mut self, request: usize, messages: &[LlmMessage], tools: Option<&RoundTools>);

    /// 规范化或校验本轮工具调用。
    fn prepare_calls(&mut self, round: usize, calls: &mut Vec<ToolCall>) -> Result<()> {
        let _ = (round, calls);
        Ok(())
    }

    /// 收尾轮仍只返回工具调用且没有正文时的补救提示。
    fn prepare_final_retry(&mut self, messages: &mut Vec<LlmMessage>) {
        history::attach_final_synthesis_retry(messages);
    }

    /// 执行本轮工具调用，更新对话上下文并完成各自的落库与事件。
    async fn execute_tools(
        &mut self,
        round: usize,
        tools: RoundTools,
        output: RoundOutput,
        messages: &mut Vec<LlmMessage>,
    ) -> Result<RoundAction>;
}

/// 创建一次工具循环的事件流。
pub fn run_tool_loop<D>(
    llm: Arc<LlmClient>,
    mut driver: D,
    mut messages: Vec<LlmMessage>,
    options: ToolLoopOptions,
) -> impl Stream<Item = ToolLoopEvent> + Send
where
    D: ToolLoopDriver,
{
    async_stream::stream! {
        let cancel = options.cancel.clone();
        let conversation = options.conversation.clone();
        let max_tool_rounds = options.max_tool_rounds.max(1);
        let tools_supported = llm.supports_streaming_tools();

        let mut first_tools = tools_supported.then(|| driver.resolve_tools(0));
        let tool_loop_enabled = first_tools
            .as_ref()
            .is_some_and(|tools| !tools.definitions.is_empty());
        let plain_mode = !tool_loop_enabled;

        let mut phase = ToolLoopPhase::Tools(0);
        let mut pending_tools = if tool_loop_enabled { first_tools.take() } else { None };
        if !plain_mode {
            driver.prepare_request(0, phase, &mut messages);
        }
        let mut request_index = 0usize;

        loop {
            if cancel.is_cancelled() {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Cancelled(RoundOutput::default()));
                return;
            }
            if let Err(error) = driver.ensure_ready().await {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Failed {
                    output: RoundOutput::default(),
                    error: error.to_string(),
                });
                return;
            }
            yield ToolLoopEvent::RoundStart;

            let tools_opt: Option<RoundTools> = if plain_mode {
                None
            } else {
                match phase {
                    ToolLoopPhase::Tools(round) => Some(
                        pending_tools
                            .take()
                            .unwrap_or_else(|| driver.resolve_tools(round)),
                    ),
                    ToolLoopPhase::Synthesis { .. } => None,
                }
            };
            let definitions = tools_opt
                .as_ref()
                .map(|tools| tools.definitions.as_slice())
                .unwrap_or(&[]);
            driver.on_request(request_index, &messages, tools_opt.as_ref());

            let stream_result = if definitions.is_empty() {
                llm.for_session(conversation.as_ref())
                    .complete_stream(&messages)
                    .await
            } else {
                llm.for_session(conversation.as_ref())
                    .complete_stream_with_tools(&messages, definitions, Some("auto"))
                    .await
            };

            let mut output = RoundOutput::default();
            let mut error: Option<String> = None;
            let mut cancelled = false;
            match stream_result {
                Err(e) => error = Some(e.to_string()),
                Ok(mut stream) => loop {
                    let tick: Option<Option<Result<LlmChunk>>> = tokio::select! {
                        _ = cancel.cancelled() => None,
                        item = stream.next() => Some(item),
                    };
                    match tick {
                        None => {
                            cancelled = true;
                            break;
                        }
                        Some(None) => break,
                        Some(Some(Err(e))) => {
                            error = Some(e.to_string());
                            break;
                        }
                        Some(Some(Ok(chunk))) => match chunk {
                            LlmChunk::Content(text) => {
                                output.content.push_str(&text);
                                yield ToolLoopEvent::Chunk(LlmChunk::Content(text));
                            }
                            LlmChunk::Reasoning(text) => {
                                output.reasoning.push_str(&text);
                                yield ToolLoopEvent::Chunk(LlmChunk::Reasoning(text));
                            }
                            LlmChunk::ToolCalls(calls) => output.calls.extend(calls),
                            LlmChunk::StreamEnd { reason, usage } => {
                                output.usage = usage;
                                yield ToolLoopEvent::Chunk(LlmChunk::StreamEnd { reason, usage });
                            }
                            LlmChunk::ToolCallProgress { .. } | LlmChunk::ServerToolResult { .. } => {
                                yield ToolLoopEvent::Chunk(chunk);
                            }
                        },
                    }
                },
            }
            yield ToolLoopEvent::RoundStreamEnd;

            if let Some(error) = error {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Failed { output, error });
                return;
            }
            if cancelled {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Cancelled(output));
                return;
            }
            if plain_mode || output.calls.is_empty() {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Finished(output));
                return;
            }

            let ToolLoopPhase::Tools(round) = phase else {
                tracing::warn!(count = output.calls.len(), "无工具定义的最终收尾仍返回工具调用，已忽略");
                if matches!(phase, ToolLoopPhase::Synthesis { retried: false })
                    && output.content.trim().is_empty()
                {
                    tracing::info!("收尾轮无正文，追加补救提示后重试一次");
                    driver.prepare_final_retry(&mut messages);
                    phase = ToolLoopPhase::Synthesis { retried: true };
                    request_index += 1;
                    continue;
                }
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Finished(output));
                return;
            };

            if let Err(error) = driver.prepare_calls(round, &mut output.calls) {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Failed {
                    output,
                    error: error.to_string(),
                });
                return;
            }

            if driver.uses_presentation_fence() {
                let (ack_tx, ack_rx) = oneshot::channel();
                yield ToolLoopEvent::BeforeTools(ack_tx);
                match tokio::time::timeout(FENCE_ACK_TIMEOUT, ack_rx).await {
                    Ok(Ok(_)) => {},
                    Ok(Err(_)) => {
                        tracing::warn!("工具执行前的呈现栅栏被丢弃，本轮工具调用取消");
                        yield ToolLoopEvent::Terminated(ToolLoopTermination::DriverStopped);
                        return;
                    },
                    Err(_) => {
                        tracing::warn!(
                            timeout_ms = FENCE_ACK_TIMEOUT.as_millis() as u64,
                            "等待工具呈现超时，继续执行工具（顺序可能不完美）"
                        );
                    },
                }
            }

            let Some(tools) = tools_opt else {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::Finished(output));
                return;
            };
            let action = match driver
                .execute_tools(round, tools, output, &mut messages)
                .await
            {
                Ok(action) => action,
                Err(error) => {
                    yield ToolLoopEvent::Terminated(ToolLoopTermination::Failed {
                        output: RoundOutput::default(),
                        error: error.to_string(),
                    });
                    return;
                }
            };
            if action == RoundAction::Stop {
                yield ToolLoopEvent::Terminated(ToolLoopTermination::DriverStopped);
                return;
            }

            phase = next_phase_after_tools(round, max_tool_rounds);
            driver.prepare_request(round + 1, phase, &mut messages);
            request_index += 1;
        }
    }
}

/// 第 `round` 个工具轮执行完后的下一阶段。
fn next_phase_after_tools(round: usize, max_tool_rounds: usize) -> ToolLoopPhase {
    if round + 1 < max_tool_rounds {
        ToolLoopPhase::Tools(round + 1)
    } else {
        ToolLoopPhase::Synthesis { retried: false }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use futures_util::stream;
    use reqwest::Client;

    use super::*;
    use crate::ai_service::llm::{LlmConfig, LlmProvider};
    use crate::ai_service::types::{FunctionCall, LlmMessage, ToolCall, ToolDefinition};

    fn test_call(id: &str) -> ToolCall {
        ToolCall {
            id: id.to_string(),
            type_: "function".to_string(),
            function: FunctionCall {
                name: "dummy".to_string(),
                arguments: "{}".to_string(),
            },
        }
    }

    fn test_client(provider: impl LlmProvider + 'static) -> Arc<LlmClient> {
        let config = LlmConfig {
            provider: "openai".to_string(),
            model: "mock".to_string(),
            api_key: String::new(),
            base_url: String::new(),
            timeout_secs: 5,
            temperature: None,
            top_p: None,
            enable_thinking: false,
            reasoning_effort: None,
            fast_mode: false,
            support_vision: false,
        };
        Arc::new(LlmClient::new(config, Client::new(), Box::new(provider)))
    }

    struct MockState {
        responses: VecDeque<Vec<LlmChunk>>,
        requests: Vec<(Option<usize>, Vec<LlmMessage>)>,
        pending_stream: bool,
    }

    #[derive(Clone)]
    struct MockProvider {
        state: Arc<Mutex<MockState>>,
    }

    #[async_trait]
    impl LlmProvider for MockProvider {
        async fn complete(
            &self,
            _http: &Client,
            _messages: &[LlmMessage],
            _tag: Option<&ConversationTag>,
        ) -> Result<String> {
            Ok(String::new())
        }

        async fn complete_stream(
            &self,
            _http: &Client,
            messages: &[LlmMessage],
            _tag: Option<&ConversationTag>,
        ) -> Result<crate::ai_service::llm::ChunkStream> {
            {
                let mut state = self.state.lock().unwrap();
                state.requests.push((None, messages.to_vec()));
            }
            Ok(self.next_stream())
        }

        fn supports_streaming_tools(&self) -> bool {
            true
        }

        async fn complete_stream_with_tools(
            &self,
            _http: &Client,
            messages: &[LlmMessage],
            tools: &[ToolDefinition],
            _tool_choice: Option<&str>,
            _tag: Option<&ConversationTag>,
        ) -> Result<crate::ai_service::llm::ChunkStream> {
            {
                let mut state = self.state.lock().unwrap();
                state.requests.push((Some(tools.len()), messages.to_vec()));
            }
            Ok(self.next_stream())
        }
    }

    impl MockProvider {
        fn new(responses: Vec<Vec<LlmChunk>>) -> Self {
            Self {
                state: Arc::new(Mutex::new(MockState {
                    responses: responses.into(),
                    requests: Vec::new(),
                    pending_stream: false,
                })),
            }
        }

        fn pending() -> Self {
            Self {
                state: Arc::new(Mutex::new(MockState {
                    responses: VecDeque::new(),
                    requests: Vec::new(),
                    pending_stream: true,
                })),
            }
        }

        fn requests(&self) -> Vec<(Option<usize>, Vec<LlmMessage>)> {
            self.state.lock().unwrap().requests.clone()
        }

        fn next_stream(&self) -> crate::ai_service::llm::ChunkStream {
            let mut state = self.state.lock().unwrap();
            if state.pending_stream {
                let head = stream::iter(vec![Ok(LlmChunk::Content("部分".to_string()))]);
                return Box::pin(head.chain(stream::pending()));
            }
            let chunks = state.responses.pop_front().unwrap_or_default();
            Box::pin(stream::iter(chunks.into_iter().map(Ok)))
        }
    }

    struct TestDriver {
        executed: usize,
    }

    #[async_trait]
    impl ToolLoopDriver for TestDriver {
        fn resolve_tools(&mut self, _round: usize) -> RoundTools {
            RoundTools {
                base_allowed: HashSet::new(),
                allowed: HashSet::new(),
                definitions: vec![ToolDefinition::new(
                    "dummy",
                    "",
                    serde_json::json!({ "type": "object" }),
                )],
            }
        }

        fn prepare_request(
            &mut self,
            _round: usize,
            phase: ToolLoopPhase,
            messages: &mut Vec<LlmMessage>,
        ) {
            if matches!(phase, ToolLoopPhase::Synthesis { .. }) {
                history::attach_final_synthesis_plain(messages);
            }
        }

        fn on_request(
            &mut self,
            _request: usize,
            _messages: &[LlmMessage],
            _tools: Option<&RoundTools>,
        ) {
        }

        async fn execute_tools(
            &mut self,
            _round: usize,
            _tools: RoundTools,
            output: RoundOutput,
            messages: &mut Vec<LlmMessage>,
        ) -> Result<RoundAction> {
            self.executed += output.calls.len();
            let mut assistant = LlmMessage::assistant(output.content);
            assistant.tool_calls = Some(output.calls.clone());
            messages.push(assistant);
            for call in output.calls {
                messages.push(LlmMessage::tool_result(call.id, "{\"ok\":true}"));
            }
            Ok(RoundAction::Continue)
        }
    }

    async fn collect_termination(
        mut stream: impl Stream<Item = ToolLoopEvent> + Unpin,
    ) -> ToolLoopTermination {
        while let Some(event) = stream.next().await {
            if let ToolLoopEvent::Terminated(termination) = event {
                return termination;
            }
        }
        panic!("工具循环没有发出终止事件");
    }

    #[tokio::test]
    async fn server_tool_result_is_forwarded_without_local_execution() {
        let call = test_call("hosted");
        let provider = MockProvider::new(vec![vec![
            LlmChunk::ServerToolResult {
                call: call.clone(),
                result: "ok".into(),
            },
            LlmChunk::Content("已完成".into()),
        ]]);
        let mut stream = Box::pin(run_tool_loop(
            test_client(provider.clone()),
            TestDriver { executed: 0 },
            vec![LlmMessage::user("开始")],
            ToolLoopOptions {
                max_tool_rounds: 1,
                conversation: None,
                cancel: CancellationToken::new(),
            },
        ));
        let mut results = Vec::new();
        while let Some(event) = stream.next().await {
            match event {
                ToolLoopEvent::Chunk(LlmChunk::ServerToolResult { call, result }) => {
                    results.push((call, result));
                },
                ToolLoopEvent::Terminated(ToolLoopTermination::Finished(output)) => {
                    assert_eq!(results, vec![(call, "ok".into())]);
                    assert_eq!(output.content, "已完成");
                    assert!(output.calls.is_empty());
                    assert_eq!(provider.requests().len(), 1);
                    return;
                },
                _ => {},
            }
        }
        panic!("服务端工具结果未正常结束");
    }

    #[tokio::test]
    async fn tool_round_enters_synthesis_without_tools() {
        let provider = MockProvider::new(vec![
            vec![LlmChunk::ToolCalls(vec![test_call("call_1")])],
            vec![LlmChunk::Content("收尾完成".to_string())],
        ]);
        let llm = test_client(provider.clone());
        let driver = TestDriver { executed: 0 };
        let termination = collect_termination(Box::pin(run_tool_loop(
            llm,
            driver,
            vec![LlmMessage::user("开始")],
            ToolLoopOptions {
                max_tool_rounds: 1,
                conversation: None,
                cancel: CancellationToken::new(),
            },
        )))
        .await;
        let ToolLoopTermination::Finished(output) = termination else {
            panic!("预期正常结束");
        };
        assert_eq!(output.content, "收尾完成");

        let requests = provider.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].0, Some(1));
        assert_eq!(requests[1].0, None);
        let last_tool = requests[1].1.last().unwrap();
        assert!(last_tool.content.contains("final_synthesis"));
        assert!(last_tool.content.contains("停止调用工具"));
    }

    #[tokio::test]
    async fn synthesis_tool_call_without_text_retries_once() {
        let provider = MockProvider::new(vec![
            vec![LlmChunk::ToolCalls(vec![test_call("call_1")])],
            vec![LlmChunk::ToolCalls(vec![test_call("call_2")])],
            vec![LlmChunk::Content("最终答复".to_string())],
        ]);
        let llm = test_client(provider.clone());
        let driver = TestDriver { executed: 0 };
        let termination = collect_termination(Box::pin(run_tool_loop(
            llm,
            driver,
            vec![LlmMessage::user("开始")],
            ToolLoopOptions {
                max_tool_rounds: 1,
                conversation: None,
                cancel: CancellationToken::new(),
            },
        )))
        .await;
        let ToolLoopTermination::Finished(output) = termination else {
            panic!("预期正常结束");
        };
        assert_eq!(output.content, "最终答复");

        let requests = provider.requests();
        assert_eq!(requests.len(), 3);
        for request in requests.iter().skip(1) {
            assert_eq!(request.0, None);
        }
        let retry_last = requests[2].1.last().unwrap();
        assert!(retry_last.content.contains("没有可用工具"));
    }

    #[tokio::test]
    async fn cancel_mid_stream_preserves_partial_output() {
        let provider = MockProvider::pending();
        let llm = test_client(provider.clone());
        let driver = TestDriver { executed: 0 };
        let cancel = CancellationToken::new();
        let mut stream = Box::pin(run_tool_loop(
            llm,
            driver,
            vec![LlmMessage::user("开始")],
            ToolLoopOptions {
                max_tool_rounds: 3,
                conversation: None,
                cancel: cancel.clone(),
            },
        ));
        let mut cancellation = None;
        while let Some(event) = stream.next().await {
            match event {
                ToolLoopEvent::Chunk(LlmChunk::Content(_)) => cancel.cancel(),
                ToolLoopEvent::Terminated(termination) => {
                    cancellation = Some(termination);
                    break;
                },
                _ => {},
            }
        }
        let Some(ToolLoopTermination::Cancelled(output)) = cancellation else {
            panic!("预期取消终止");
        };
        assert_eq!(output.content, "部分");
    }

    #[test]
    fn tools_advance_to_next_round_until_limit() {
        assert_eq!(next_phase_after_tools(0, 3), ToolLoopPhase::Tools(1));
        assert_eq!(next_phase_after_tools(1, 3), ToolLoopPhase::Tools(2));
        assert_eq!(
            next_phase_after_tools(2, 3),
            ToolLoopPhase::Synthesis { retried: false }
        );
    }

    #[test]
    fn single_round_limit_enters_synthesis_immediately() {
        assert_eq!(
            next_phase_after_tools(0, 1),
            ToolLoopPhase::Synthesis { retried: false }
        );
    }
}
