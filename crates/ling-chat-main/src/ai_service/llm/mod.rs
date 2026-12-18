//! LLM client with provider abstraction.
//!
//! 对标 Python 版 `ling_chat/core/llm_providers/` 的工厂+ABC 模式。
//! `LlmClient` 是薄包装，具体协议由 `LlmProvider` trait 实现处理。

pub mod codex;
pub mod error;
pub mod factory;
mod provider;
pub mod provider_config;
mod providers;
pub mod vision;

// 兼容别名：既有 `llm::codex_auth::...` 路径继续可用（模块化后为 codex::auth）
pub use codex::auth as codex_auth;

pub use factory::create_llm_client;
pub use provider::{LlmModelInfo, LlmProvider, LlmResponseWithTools};

// 云端嵌入后端复用同一套 base_url 规范化，避免尾斜杠拼接踩同一个坑。
pub(crate) use providers::{minimax_search_endpoint, normalize_base_url};

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use futures_util::{Stream, StreamExt};
use reqwest::Client;
use serde_json::{Value, json};
use tokio::sync::RwLock;

use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};
use crate::utils::llm_call_logger;

// ============================================================
// SharedLlmClient —— 支持运行时热替换的 LLM 客户端槽位
// ============================================================

/// 可热替换的 LLM 客户端槽位。
///
/// 外层 `Arc` 允许多处共享同一个槽位；内层 `RwLock<Option<Arc<LlmClient>>>`
/// 允许在运行时原子地替换内部客户端，而不需要重启应用。
///
/// - **读取**：调用 `snapshot()` 获取当前 `Arc<LlmClient>` 的快照，
///   之后所有操作都基于该快照，不受后续热切换影响。
/// - **替换**：调用 `swap()` 写入新的客户端，旧客户端的 `Arc` 引用
///   在所有持有者释放后自然回收。
pub type LlmSlot = Arc<RwLock<Option<Arc<LlmClient>>>>;

/// 从 `LlmSlot` 异步读取当前客户端快照。
///
/// 返回 `Option<Arc<LlmClient>>`，`None` 表示尚未配置可用模型。
pub async fn slot_snapshot(slot: &LlmSlot) -> Option<Arc<LlmClient>> {
    slot.read().await.clone()
}

/// 运行时 LLM 配置。
#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub provider: String,
    pub model: String,
    pub api_key: String,
    pub base_url: String,
    pub timeout_secs: u64,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub enable_thinking: bool,
    /// 推理深度（如 "low" / "high" / "max"），由支持 reasoning 的模型使用（如 Kimi Code K3 系列）。
    pub reasoning_effort: Option<String>,
    /// Codex Fast Mode（1.5× 速度，额度消耗更快）= Responses API 的 `service_tier: "priority"`。
    pub fast_mode: bool,
    /// 该模型是否支持原生多模态识图。为 true 时，用户发图可直接携带图片走对话
    /// 模型完成识图，而无需先用旁白模型转述。默认 false。
    pub support_vision: bool,
}

impl LlmConfig {
    /// 判断配置是否可用于发起 LLM 请求。
    ///
    /// 允许 api_key 为空（本地模型 / 自托管 OpenAI 兼容服务无需密钥），
    /// 只要求 model 非空。
    pub fn is_usable(&self) -> bool {
        !self.model.is_empty()
    }
}

/// 单次 LLM 请求的 token 用量（provider 未上报时为 None）。
///
/// 由 provider 在流末尾（StreamEnd）或非流式响应中携带，供 AI 助手等
/// 调用方做用量统计/持久化。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LlmUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// 输入中命中缓存（cache read）的 token 数；provider 未上报缓存时为 0。
    /// 命中率 = cached_tokens / prompt_tokens。
    pub cached_tokens: u64,
}

/// LLM 流式返回的一个片段：可能是正式回复内容，也可能是思考链内容。
#[derive(Debug, Clone)]
pub enum LlmChunk {
    /// 正式回复内容（会被前端显示并加入记忆）。
    Content(String),
    /// 思考链内容（仅用于实时统计，不加入正式回复）。
    Reasoning(String),
    /// 一轮流式请求结束后得到的完整工具调用，仅供工具闭环内部消费。
    ToolCalls(Vec<crate::ai_service::types::ToolCall>),
    /// 工具调用参数的流式生成进度（工具名 + 已生成字符数）。
    /// 仅用于前端实时状态提示（如「正在写入：写入文件（N 字）」），不进正文/记忆。
    ToolCallProgress { name: String, chars: usize },
    /// 服务端已执行的工具，只展示结果，不进入本地执行队列。
    ServerToolResult {
        call: crate::ai_service::types::ToolCall,
        result: String,
    },
    /// 流终止信号：归一化停止原因（"stop" / "max_tokens" / "tool_calls" / …）。
    /// 由 provider 在流末尾发射，消费方按需忽略（剧本导师用它检测截断）。
    /// `usage` 为本轮累计 token 用量；provider 未上报时为 None。
    StreamEnd {
        reason: Option<String>,
        usage: Option<LlmUsage>,
    },
}

pub type ChunkStream = Pin<Box<dyn Stream<Item = Result<LlmChunk>> + Send>>;

/// 对话标识：随单次请求下发，让网关把同一整段对话归到同一份提示缓存与同一台机器。
///
/// `id` 形如 `save-12`（同一存档内恒定）；`use_body` / `use_header` 对应高级设置里的
/// 两个总开关，由调用方每次请求现读配置，因此改开关即时生效，无需重建 LLM 槽位。
#[derive(Debug, Clone)]
pub struct ConversationTag {
    pub id: String,
    pub use_body: bool,
    pub use_header: bool,
}

// ============================================================
// 调用日志（受 `log.llm_call_log` 开关控制，一次调用一个文件）
// ============================================================

/// 把入参渲染成日志的 `request` 段。
///
/// 图片/音频 data URL 只留体积：单个附件就上百 KB，原样进日志会把文件撑爆。
/// tools 完整序列化，与 provider 收到的工具定义一致（`rag_examples` 已被 `#[serde(skip)]` 剔除）。
fn render_request(messages: &[LlmMessage], tools: Option<&[ToolDefinition]>) -> Value {
    let mut msgs = serde_json::to_value(messages).unwrap_or_else(|_| json!([]));
    if let Some(arr) = msgs.as_array_mut() {
        for msg in arr.iter_mut() {
            let Some(size) = msg
                .get("image_data_url")
                .and_then(|v| v.as_str())
                .map(str::len)
            else {
                continue;
            };
            msg["image_data_url"] = json!(format!("<附件数据 {size} 字节>"));
        }
    }
    json!({
        "messages": msgs,
        "tools": tools.map(|defs| serde_json::to_value(defs).unwrap_or_default()),
    })
}

fn usage_json(usage: &LlmUsage) -> Value {
    json!({
        "prompt_tokens": usage.prompt_tokens,
        "completion_tokens": usage.completion_tokens,
        "total_tokens": usage.total_tokens,
        "cached_tokens": usage.cached_tokens,
    })
}

/// 流式回复的聚合器：边转发 chunk 边累积正文、思考链、工具调用与用量，
/// 自身被 drop 时把「请求 + 完整回复」合并落盘。
///
/// 流跑到末尾（收到 `StreamEnd` 或正常取空）与消费者提前丢弃都走同一条落盘路径，
/// 后者会在日志里标 `aborted`，便于区分「模型就这么短」和「中途被打断」。
struct StreamRecorder {
    call: llm_call_logger::CallLog,
    request: Value,
    content: String,
    reasoning: String,
    tool_calls: Vec<ToolCall>,
    usage: Option<LlmUsage>,
    finish_reason: Option<String>,
    error: Option<String>,
    /// 是否读到了流的末尾
    completed: bool,
}

impl StreamRecorder {
    fn new(call: llm_call_logger::CallLog, request: Value) -> Self {
        Self {
            call,
            request,
            content: String::new(),
            reasoning: String::new(),
            tool_calls: Vec::new(),
            usage: None,
            finish_reason: None,
            error: None,
            completed: false,
        }
    }

    fn observe(&mut self, item: &Result<LlmChunk>) {
        match item {
            Ok(chunk) => match chunk {
                LlmChunk::Content(text) => self.content.push_str(text),
                LlmChunk::Reasoning(text) => self.reasoning.push_str(text),
                LlmChunk::ToolCalls(calls) => self.tool_calls.extend(calls.iter().cloned()),
                LlmChunk::ToolCallProgress { .. } | LlmChunk::ServerToolResult { .. } => {},
                LlmChunk::StreamEnd { reason, usage } => {
                    self.finish_reason = reason.clone();
                    self.usage = *usage;
                    self.completed = true;
                },
            },
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

impl Drop for StreamRecorder {
    fn drop(&mut self) {
        let response = json!({
            "content": std::mem::take(&mut self.content),
            "reasoning": std::mem::take(&mut self.reasoning),
            "tool_calls": std::mem::take(&mut self.tool_calls),
            "usage": self.usage.as_ref().map(usage_json),
            "finish_reason": self.finish_reason.take(),
            "error": self.error.take(),
            "aborted": !std::mem::replace(&mut self.completed, true),
        });
        self.call
            .finish(std::mem::take(&mut self.request), response);
    }
}

/// 请求失败后的重试间隔；用完最后一次仍失败就原样返回错误。
const RETRY_DELAYS_MS: [u64; 10] = [
    1_000, 1_000, 1_000, 3_000, 5_000, 30_000, 30_000, 30_000, 60_000, 60_000,
];

/// 本次失败对应的等待时间；不可重试或次数已用完时返回 None。
fn retry_delay(attempt: usize, err: &anyhow::Error) -> Option<Duration> {
    if attempt >= RETRY_DELAYS_MS.len() || !error::is_retryable(err) {
        return None;
    }
    Some(Duration::from_millis(RETRY_DELAYS_MS[attempt]))
}

/// LLM 客户端：薄包装，把协议细节委托给内部的 `LlmProvider`。
pub struct LlmClient {
    cfg: LlmConfig,
    http: Client,
    provider: Box<dyn LlmProvider>,
}

impl LlmClient {
    pub fn new(cfg: LlmConfig, http: Client, provider: Box<dyn LlmProvider>) -> Self {
        Self {
            cfg,
            http,
            provider,
        }
    }

    pub fn config(&self) -> &LlmConfig {
        &self.cfg
    }

    /// 开关打开时返回本次调用的日志记录器，关闭时返回 `None`。
    fn begin_call(&self, stream: bool) -> Option<llm_call_logger::CallLog> {
        llm_call_logger::begin_call(&self.cfg.provider, &self.cfg.model, stream)
    }

    pub async fn list_models(&self) -> Result<Vec<LlmModelInfo>> {
        self.provider.list_models(&self.http).await
    }

    /// 非流式：一次性取完整回复。
    pub async fn complete(&self, messages: &[LlmMessage]) -> Result<String> {
        self.complete_inner(messages, None).await
    }

    async fn complete_inner(
        &self,
        messages: &[LlmMessage],
        tag: Option<&ConversationTag>,
    ) -> Result<String> {
        if !self.cfg.is_usable() {
            return Err(anyhow!("LLM 未配置 model"));
        }
        let call = self.begin_call(false);
        let request = if call.is_some() {
            render_request(messages, None)
        } else {
            Value::Null
        };
        let mut attempt = 0usize;
        let result = loop {
            match self.provider.complete(&self.http, messages, tag).await {
                Ok(text) => break Ok(text),
                Err(err) => match retry_delay(attempt, &err) {
                    Some(delay) => {
                        attempt += 1;
                        let delay_ms = delay.as_millis();
                        tracing::warn!(attempt, delay_ms, error = %err, "LLM 请求失败，等待后重试");
                        tokio::time::sleep(delay).await;
                    },
                    None => break Err(err),
                },
            }
        };
        if let Some(call) = &call {
            let response = match &result {
                Ok(text) => json!({ "content": text }),
                Err(e) => json!({ "error": e.to_string() }),
            };
            call.finish(request, response);
        }
        result
    }

    /// 流式：返回 `AsyncStream<Result<LlmChunk>>`。每个元素是一段内容或思考链片段。
    pub async fn complete_stream(&self, messages: &[LlmMessage]) -> Result<ChunkStream> {
        self.complete_stream_inner(messages, None, None).await
    }

    /// 是否支持原生流式 function calling。
    pub fn supports_streaming_tools(&self) -> bool {
        self.provider.supports_streaming_tools()
    }

    /// 流式 + function calling。
    pub async fn complete_stream_with_tools(
        &self,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
    ) -> Result<ChunkStream> {
        self.complete_stream_inner(messages, Some((tools, tool_choice)), None)
            .await
    }

    async fn complete_stream_inner(
        &self,
        messages: &[LlmMessage],
        tools: Option<(&[ToolDefinition], Option<&str>)>,
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        if !self.cfg.is_usable() {
            return Err(anyhow!("LLM 未配置 model"));
        }
        let call = self.begin_call(true);
        let request = if call.is_some() {
            render_request(messages, tools.map(|(defs, _)| defs))
        } else {
            Value::Null
        };
        let mut attempt = 0usize;
        let mut inner = loop {
            let result = match tools {
                Some((definitions, tool_choice)) => {
                    self.provider
                        .complete_stream_with_tools(
                            &self.http,
                            messages,
                            definitions,
                            tool_choice,
                            tag,
                        )
                        .await
                },
                None => {
                    self.provider
                        .complete_stream(&self.http, messages, tag)
                        .await
                },
            };
            match result {
                Ok(stream) => break stream,
                Err(err) => match retry_delay(attempt, &err) {
                    Some(delay) => {
                        attempt += 1;
                        let delay_ms = delay.as_millis();
                        tracing::warn!(attempt, delay_ms, error = %err, "LLM 流式请求失败，等待后重试");
                        tokio::time::sleep(delay).await;
                    },
                    None => return Err(err),
                },
            }
        };
        let timeout_secs = self.cfg.timeout_secs;
        let idle_timeout = Duration::from_secs(timeout_secs);
        // 开关关闭时 recorder 为 None，转发路径上不产生任何累积与序列化
        let mut recorder = call.map(|call| StreamRecorder::new(call, request));
        let stream = async_stream::try_stream! {
            loop {
                let item = tokio::time::timeout(idle_timeout, inner.next())
                    .await
                    .map_err(|_| anyhow!("LLM 流式响应空闲超时（{timeout_secs} 秒）"))?;
                match item {
                    Some(chunk) => {
                        if let Some(recorder) = recorder.as_mut() {
                            recorder.observe(&chunk);
                        }
                        yield chunk?;
                    },
                    None => {
                        if let Some(recorder) = recorder.as_mut() {
                            recorder.completed = true;
                        }
                        break;
                    },
                }
            }
        };
        Ok(Box::pin(stream))
    }

    /// 非流式 + function calling。
    pub async fn complete_with_tools(
        &self,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
    ) -> Result<LlmResponseWithTools> {
        self.complete_with_tools_inner(messages, tools, tool_choice, None)
            .await
    }

    async fn complete_with_tools_inner(
        &self,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<LlmResponseWithTools> {
        if !self.cfg.is_usable() {
            return Err(anyhow!("LLM 未配置 model"));
        }
        let call = self.begin_call(false);
        let request = if call.is_some() {
            render_request(messages, Some(tools))
        } else {
            Value::Null
        };
        let mut attempt = 0usize;
        let result = loop {
            match self
                .provider
                .complete_with_tools(&self.http, messages, tools, tool_choice, tag)
                .await
            {
                Ok(response) => break Ok(response),
                Err(err) => match retry_delay(attempt, &err) {
                    Some(delay) => {
                        attempt += 1;
                        let delay_ms = delay.as_millis();
                        tracing::warn!(attempt, delay_ms, error = %err, "LLM 工具调用失败，等待后重试");
                        tokio::time::sleep(delay).await;
                    },
                    None => break Err(err),
                },
            }
        };
        if let Some(call) = &call {
            let response = match &result {
                Ok(resp) => json!({
                    "content": resp.content,
                    "tool_calls": resp.tool_calls,
                    "usage": resp.usage.as_ref().map(usage_json),
                }),
                Err(e) => json!({ "error": e.to_string() }),
            };
            call.finish(request, response);
        }
        result
    }

    /// 绑定对话标识，返回请求视图 [`LlmSession`]。
    ///
    /// provider 按标识里的两个开关把 `id` 注入请求体 `prompt_cache_key` 与请求头
    /// `X-Session-ID`；传 `None`（未载入存档）时两者都不注入。
    pub fn for_session<'a>(&'a self, tag: Option<&'a ConversationTag>) -> LlmSession<'a> {
        LlmSession { client: self, tag }
    }
}

/// 会话标识请求视图：与 [`LlmClient`] 同签名的四个请求方法，额外携带对话标识。
///
/// 只有主对话链路需要按对话分组缓存，其余子系统直接用 `LlmClient` 上的同名方法。
pub struct LlmSession<'a> {
    client: &'a LlmClient,
    tag: Option<&'a ConversationTag>,
}

impl LlmSession<'_> {
    pub async fn complete(&self, messages: &[LlmMessage]) -> Result<String> {
        self.client.complete_inner(messages, self.tag).await
    }

    pub async fn complete_stream(&self, messages: &[LlmMessage]) -> Result<ChunkStream> {
        self.client
            .complete_stream_inner(messages, None, self.tag)
            .await
    }

    pub async fn complete_stream_with_tools(
        &self,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
    ) -> Result<ChunkStream> {
        self.client
            .complete_stream_inner(messages, Some((tools, tool_choice)), self.tag)
            .await
    }

    pub async fn complete_with_tools(
        &self,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
    ) -> Result<LlmResponseWithTools> {
        self.client
            .complete_with_tools_inner(messages, tools, tool_choice, self.tag)
            .await
    }
}

#[cfg(test)]
mod tools_log_tests {
    use super::*;

    #[test]
    fn render_request_keeps_full_tool_schema() {
        let defs = [ToolDefinition::new(
            "get_weather",
            "查询城市天气",
            serde_json::json!({
                "type": "object",
                "properties": { "city": { "type": "string" } },
                "required": ["city"],
            }),
        )];
        let req = render_request(&[LlmMessage::user("hi")], Some(&defs));
        let tool = &req["tools"][0];
        assert_eq!(tool["function"]["name"], "get_weather");
        assert_eq!(tool["function"]["description"], "查询城市天气");
        assert_eq!(tool["function"]["parameters"]["required"][0], "city");
        assert!(req["tools"][0]["function"]["parameters"].is_object());
    }
}
