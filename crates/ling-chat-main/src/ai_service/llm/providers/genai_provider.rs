//! 基于 `genai` crate 的多供应商 LLM provider。
//!
//! 替换原先手写 HTTP/SSE 的 OpenAiProvider 和 GeminiProvider。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use futures_util::StreamExt;
use genai::Client as GenaiClient;
use genai::ServiceTarget;
use genai::adapter::AdapterKind;
use genai::chat::{
    ChatMessage, ChatOptions, ChatRequest, ChatResponse, ChatStreamEvent, ContentPart,
    MessageContent, ReasoningEffort, StopReason, ToolCall as GenaiToolCall, ToolChoice,
    ToolResponse,
};
use genai::resolver::{AuthData, Endpoint};
use reqwest::Client;

use super::minimax::MiniMaxApi;
use super::minimax_search;
use crate::ai_service::llm::provider::{LlmModelInfo, LlmProvider, LlmResponseWithTools};
use crate::ai_service::llm::vision::audio_needs_data_url;
use crate::ai_service::llm::{ChunkStream, ConversationTag, LlmChunk, LlmConfig, LlmUsage};
use crate::ai_service::types::{LlmMessage, ToolDefinition};

// ─── Provider ────────────────────────────────────────────────────
// 钦灵：为了修复 DeepSeek 问题，我在这里预留了字段，以备将来使用。
// （provider 现用于 #787 的剥名规避门控；reasoning_effort 为思考等级，仅开启思考时下发）

pub struct GenaiProvider {
    client: GenaiClient,
    model: String,
    provider: String,
    temperature: Option<f64>,
    top_p: Option<f64>,
    enable_thinking: bool,
    reasoning_effort: Option<String>,
    /// 见 vision::audio_needs_data_url
    audio_as_data_url: bool,
    /// 走 genai 原生 Anthropic 通道（当前仅 provider=minimax）：不注入 OpenAI 私有
    /// thinking 字段，且图片必须拆成 base64 内联（adapter 丢弃 URL 图片）。
    is_anthropic: bool,
    minimax_api: Option<MiniMaxApi>,
}

/// 规范化 base_url：确保以 `/` 结尾。
pub(crate) fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return raw.to_string();
    }
    format!("{trimmed}/")
}

/// 从 `data:image/<type>;base64,<data>` 的 data URL 前缀解析 MIME 类型，
fn infer_image_mime(data_url: &str) -> String {
    let lower = data_url.trim();
    if let Some(rest) = lower.strip_prefix("data:")
        && let Some(semi) = rest.find(';')
    {
        let mime = rest[..semi].to_string();
        if !mime.is_empty() {
            return mime;
        }
    }
    // 兜底：无法解析时按通用 JPEG 处理（OpenAI 兼容端点通常忽略具体子类型）
    "image/jpeg".to_string()
}

/// 组装「带正文的工具调用」assistant 消息。
fn assistant_tool_calls_message(content: &str, calls: Vec<GenaiToolCall>) -> ChatMessage {
    let mut parts: Vec<ContentPart> = Vec::new();
    if !content.trim().is_empty() {
        parts.push(ContentPart::Text(content.to_string()));
    }
    parts.extend(calls.into_iter().map(ContentPart::ToolCall));
    ChatMessage::assistant(MessageContent::from_parts(parts))
}

/// 按字符数截断，超长时补一句省略说明。按字符切，不会打断 UTF-8。
fn truncate_chars(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars).collect();
    format!("{head}…（共 {total} 字，已省略）")
}

impl GenaiProvider {
    pub fn new(cfg: &LlmConfig, http: Client) -> Result<Self> {
        let model = cfg.model.clone();
        let mut builder = GenaiClient::builder().with_reqwest(http);
        let mut minimax_api = None;

        match cfg.provider.to_lowercase().as_str() {
            "deepseek" => {
                let key = cfg.api_key.clone();
                // 默认 base_url 以 `/` 结尾；用户配置经 normalize 补尾斜杠
                let base = if cfg.base_url.is_empty() {
                    "https://api.deepseek.com/".to_string()
                } else {
                    normalize_base_url(&cfg.base_url)
                };
                builder = builder
                    .with_adapter_kind(AdapterKind::DeepSeek)
                    .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))))
                    .with_service_target_resolver_fn(move |mut t: ServiceTarget| {
                        t.endpoint = Endpoint::from_owned(base);
                        Ok(t)
                    });
            },
            "openai" => {
                let key = cfg.api_key.clone();
                builder = builder
                    .with_adapter_kind(AdapterKind::OpenAI)
                    .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))));
                if !cfg.base_url.is_empty() {
                    let base = normalize_base_url(&cfg.base_url);
                    builder =
                        builder.with_service_target_resolver_fn(move |mut t: ServiceTarget| {
                            t.endpoint = Endpoint::from_owned(base);
                            Ok(t)
                        });
                }
            },
            "lmstudio" => {
                builder = builder
                    .with_adapter_kind(AdapterKind::OpenAI)
                    .with_service_target_resolver_fn(|mut t: ServiceTarget| {
                        t.endpoint = Endpoint::from_owned("http://localhost:1234/v1/".to_string());
                        Ok(t)
                    });
            },
            "gemini" => {
                let key = cfg.api_key.clone();
                builder = builder
                    .with_adapter_kind(AdapterKind::Gemini)
                    .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))));
                if !cfg.base_url.is_empty() {
                    let base = normalize_base_url(&cfg.base_url);
                    builder =
                        builder.with_service_target_resolver_fn(move |mut t: ServiceTarget| {
                            t.endpoint = Endpoint::from_owned(base);
                            Ok(t)
                        });
                }
            },
            "minimax" => {
                let api = MiniMaxApi::new(&cfg.base_url, &cfg.api_key)?;
                let base = api.base_url.clone();
                let key = api.api_key.clone();
                builder = builder
                    .with_adapter_kind(AdapterKind::MiniMax)
                    .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))))
                    .with_service_target_resolver_fn(move |mut t: ServiceTarget| {
                        t.endpoint = Endpoint::from_owned(base);
                        Ok(t)
                    });
                minimax_api = Some(api);
            },
            other => return Err(anyhow!("GenaiProvider 不支持的 provider: {other}")),
        }

        Ok(Self {
            client: builder.build()?,
            model,
            provider: cfg.provider.to_lowercase(),
            temperature: cfg.temperature,
            top_p: cfg.top_p,
            enable_thinking: cfg.enable_thinking,
            reasoning_effort: cfg.reasoning_effort.clone(),
            audio_as_data_url: audio_needs_data_url(&cfg.base_url),
            is_anthropic: cfg.provider.eq_ignore_ascii_case("minimax"),
            minimax_api,
        })
    }

    // ── 工具方法 ──────────────────────────────────────────────────

    fn build_chat_request(
        &self,
        messages: &[LlmMessage],
        tools: Option<&[ToolDefinition]>,
    ) -> Result<ChatRequest> {
        let mut system_text = String::new();
        let mut genai_messages: Vec<ChatMessage> = Vec::new();

        for msg in messages {
            match msg.role.as_str() {
                "system" => {
                    if !system_text.is_empty() {
                        system_text.push('\n');
                    }
                    system_text.push_str(&msg.content);
                },
                "tool" => {
                    let call_id = msg
                        .tool_call_id
                        .as_deref()
                        .filter(|id| !id.trim().is_empty())
                        .ok_or_else(|| anyhow!("tool 消息缺少 tool_call_id"))?;
                    genai_messages
                        .push(ChatMessage::from(ToolResponse::new(call_id, &msg.content)));
                },
                "assistant" if msg.tool_calls.is_some() => {
                    let calls = msg
                        .tool_calls
                        .as_ref()
                        .expect("tool_calls 已通过条件判断")
                        .iter()
                        .map(|call| {
                            let arguments = serde_json::from_str(&call.function.arguments)
                                .map_err(|error| anyhow!("工具调用参数无法编码: {error}"))?;
                            Ok(GenaiToolCall {
                                call_id: call.id.clone(),
                                fn_name: call.function.name.clone(),
                                fn_arguments: arguments,
                                thought_signatures: None,
                            })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    genai_messages.push(assistant_tool_calls_message(&msg.content, calls));
                },
                _ => {
                    let role = match msg.role.as_str() {
                        "assistant" => ChatMessage::assistant(&msg.content),
                        _ => {
                            // 原生多模态：当该用户消息携带图片或音频时，把文本与附件拼成
                            // 多 part 内容（OpenAI 兼容 image_url / input_audio，Gemini inline_data）。
                            if let Some(data_url) = msg.image_data_url.as_deref() {
                                let mut content = MessageContent::from_parts(Vec::new());
                                if !msg.content.is_empty() {
                                    content.push(ContentPart::Text(msg.content.clone()));
                                }
                                // 音频必须以 base64 形式交给 genai，URL 形式会被适配器丢弃；
                                // genai 把这段内容原样写进 input_audio.data，百炼需要整段 Data URL。
                                // 图片在 Anthropic 通道同理只能 base64 内联（adapter 丢弃 URL 图片），
                                // 其余通道沿用 URL 形态以兼容各家 image_url 协议。
                                let is_audio = data_url
                                    .strip_prefix("data:")
                                    .and_then(|rest| rest.split_once(";base64,"))
                                    .filter(|(mime, _)| mime.starts_with("audio/"));
                                let as_base64 = is_audio.is_some() || self.is_anthropic;
                                content.push(
                                    match data_url
                                        .strip_prefix("data:")
                                        .and_then(|rest| rest.split_once(";base64,"))
                                    {
                                        Some((mime, data)) if as_base64 => {
                                            let payload =
                                                if is_audio.is_some() && self.audio_as_data_url {
                                                    data_url
                                                } else {
                                                    data
                                                };
                                            ContentPart::from_binary_base64(mime, payload, None)
                                        },
                                        _ => ContentPart::from_binary_url(
                                            infer_image_mime(data_url),
                                            data_url.to_string(),
                                            None,
                                        ),
                                    },
                                );
                                ChatMessage::user(content)
                            } else {
                                ChatMessage::user(&msg.content)
                            }
                        },
                    };
                    genai_messages.push(role);
                },
            }
        }

        let mut req = ChatRequest::new(genai_messages);
        if !system_text.is_empty() {
            req = req.with_system(&system_text);
        }
        if let Some(tools) = tools {
            let gtools: Vec<_> = tools.iter().map(Self::convert_tool_def).collect();
            req = req.with_tools(gtools);
        }
        Ok(req)
    }

    // ── 请求记录 ──────────────────────────────────────────────────

    /// 记录一次真实下发请求的内存快照，供调试指令 `/查看原始记忆`。
    ///
    /// 文件日志不在此处：请求与回复由 `LlmClient` 合并成一次调用一个文件落盘。
    ///
    /// 渲染的是 genai `ChatRequest`——所有 system 消息已经合并成一条、worldbook 也注入完毕
    /// 之后的形态。openai / deepseek 系适配器只在此基础上把 `system` 前置成第一条 system
    /// 消息，其余消息的角色与正文原样透传，所以这份摘要与实际发出的消息体一致。
    fn record_request(&self, chat_req: &ChatRequest, opts: &ChatOptions) {
        crate::utils::llm_call_logger::push_request_summary(
            self.render_request_summary(chat_req, opts),
        );
    }

    /// 渲染请求摘要。逐条格式与 `/查看记忆` 一致，便于对照两者差在哪。
    fn render_request_summary(&self, chat_req: &ChatRequest, opts: &ChatOptions) -> String {
        let mut out = String::new();
        // 带上时间：指令读的是「最近一次」请求，可能已是上一轮甚至是切换 provider 之前的
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        out.push_str(&format!(
            "=== 原始请求（已拼装、适配器之前） model={} provider={} 发出时间={stamp} ===\n",
            self.model, self.provider
        ));

        match chat_req.system.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(system) => out.push_str(&format!(
                "[system]（所有 system 消息合并为这一条，共 {} 字）\n{system}\n\n",
                system.chars().count()
            )),
            None => out.push_str("[system] 无\n\n"),
        }

        out.push_str(&format!("messages（共 {} 条）\n", chat_req.messages.len()));
        for (i, msg) in chat_req.messages.iter().enumerate() {
            let role = msg.role.to_string().to_lowercase();
            out.push_str(&format!(
                "[{i}][{role}] {}\n",
                Self::render_message_content(&msg.content)
            ));
        }

        // 工具名只列名字：parameters 的 JSON Schema 很长，且与排查上下文拼接无关
        match chat_req.tools.as_deref().filter(|t| !t.is_empty()) {
            Some(tools) => {
                let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
                out.push_str(&format!(
                    "\ntools（共 {} 个）: {}\n",
                    names.len(),
                    names.join(", ")
                ));
            },
            None => out.push_str("\ntools: 无\n"),
        }

        out.push_str(&format!(
            "options: temperature={:?} top_p={:?} extra_body={}\n",
            opts.temperature,
            opts.top_p,
            opts.extra_body
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "无".to_string()),
        ));
        out
    }

    /// 渲染一条消息的内容。非文本部分只报体积，避免把 base64 图片整段打进日志。
    fn render_message_content(content: &MessageContent) -> String {
        if content.is_text_only() {
            return content.joined_texts().unwrap_or_default();
        }
        let mut out = String::new();
        for part in content {
            match part {
                ContentPart::Text(text) => out.push_str(text),
                ContentPart::ToolCall(call) => out.push_str(&format!(
                    "[工具调用 {} {}]",
                    call.fn_name,
                    truncate_chars(&call.fn_arguments.to_string(), 200)
                )),
                ContentPart::ToolResponse(resp) => {
                    out.push_str(&format!("[工具结果 call_id={}]", resp.call_id));
                    // 摘要默认不展开工具结果；台词余额是排查回复长度的关键，单独带出来
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&resp.content)
                        && let Some(budget) = value.get("line_budget")
                    {
                        out.push_str(&format!(" [台词余额] {budget}"));
                    }
                },
                other => out.push_str(&format!("[非文本内容 {} 字节]", other.size())),
            }
        }
        out
    }

    fn build_chat_options(
        &self,
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> ChatOptions {
        let mut opts = ChatOptions::default()
            .with_capture_tool_calls(true)
            .with_capture_content(true)
            // 捕获 token 用量：流式结束时从 StreamEnd.captured_usage 读取，
            // 非流式从 ChatResponse.usage 读取，供 AI 助手用量统计使用。
            .with_capture_usage(true);

        if let Some(temp) = self.temperature {
            opts = opts.with_temperature(temp);
        }
        if let Some(p) = self.top_p {
            opts = opts.with_top_p(p);
        }

        // 用户配置的思考等级（low/medium/high/xhigh/max）：仅开启思考模式时生效。
        // 显式设置 effort 还会让 OpenAI 系 adapter 保留完整模型名，天然规避 #787 的剥名。
        let user_effort = if !self.is_anthropic && self.enable_thinking {
            self.reasoning_effort
                .as_deref()
                .and_then(ReasoningEffort::from_keyword)
        } else {
            None
        };

        // issue #787：genai 的 OpenAI 系 adapter（openai/lmstudio/deepseek 共用剥名逻辑）
        // 在未显式设置 reasoning_effort 时，会用 ReasoningEffort::from_model_name 从模型名
        // 尾部剥掉 effort 关键字（如 gemini-3.8-flash-high → gemini-3.8-flash 并附带
        // reasoning_effort=high），导致按完整名注册渠道的中转服务商报 model_not_found。
        // 显式传入 Budget(_) 可让 adapter 保留完整模型名；而 insert_openai_reasoning_effort
        // 对 Budget 变体提前返回，不会向请求体注入 reasoning_effort 字段——请求体与原样
        // 透传完全一致。仅探测后缀是否命中关键字，不采用其推断值；Gemini 原生 adapter 的
        // 后缀推断是有意设计，此处不介入。
        if let Some(effort) = user_effort {
            opts = opts.with_reasoning_effort(effort);
        } else if matches!(self.provider.as_str(), "openai" | "lmstudio" | "deepseek")
            && ReasoningEffort::from_model_name(&self.model).0.is_some()
        {
            opts = opts.with_reasoning_effort(ReasoningEffort::Budget(0));
        }

        if self.is_anthropic {
            let mut body = serde_json::json!({});
            let effort = self
                .reasoning_effort
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let Some(effort) = effort {
                body["output_config"] = serde_json::json!({ "effort": effort });
            }
            if self.enable_thinking || effort.is_some() {
                body["thinking"] = serde_json::json!({ "type": "adaptive" });
            }
            opts = opts.with_extra_body(body);
        } else {
            // DeepSeek Reasoner 在 thinking 缺失时默认开启，OpenAI 兼容通道显式传入开关。
            let thinking_type = if self.enable_thinking {
                "enabled"
            } else {
                "disabled"
            };

            // 对话标识：with_extra_body 是整体替换语义，prompt_cache_key 必须并进同一个对象，
            // 否则会把上面的 thinking 字段覆盖掉。
            let mut body = serde_json::json!({
                "thinking": { "type": thinking_type }
            });
            if let Some(tag) = tag.filter(|tag| tag.use_body) {
                body["prompt_cache_key"] = serde_json::Value::String(tag.id.clone());
            }
            opts = opts.with_extra_body(body);
        }

        if let Some(tag) = tag.filter(|tag| tag.use_header) {
            opts = opts.with_extra_headers([("X-Session-ID", tag.id.clone())]);
        }

        if self.enable_thinking {
            opts = opts.with_capture_reasoning_content(true);
        }

        if let Some(tc) = tool_choice {
            let choice = match tc {
                "auto" => ToolChoice::Auto,
                "none" => ToolChoice::None,
                "required" => ToolChoice::Required,
                _ => ToolChoice::Auto,
            };
            opts = opts.with_tool_choice(choice);
        }
        opts
    }

    fn convert_tool_def(tool: &ToolDefinition) -> genai::chat::Tool {
        let mut gt = genai::chat::Tool::new(&tool.function.name);
        if !tool.function.description.is_empty() {
            gt = gt.with_description(&tool.function.description);
        }
        if !tool.function.parameters.is_null() {
            gt = gt.with_schema(tool.function.parameters.clone());
        }
        gt
    }

    fn convert_tool_call(tc: &GenaiToolCall) -> crate::ai_service::types::ToolCall {
        crate::ai_service::types::ToolCall {
            id: tc.call_id.clone(),
            type_: "function".to_string(),
            function: crate::ai_service::types::FunctionCall {
                name: tc.fn_name.clone(),
                arguments: tc.fn_arguments.to_string(),
            },
        }
    }

    /// 归一化 genai 的停止原因为稳定字符串，供上层做截断检测等决策。
    fn normalize_stop_reason(reason: &StopReason) -> String {
        match reason {
            StopReason::Completed(_) => "stop".to_string(),
            StopReason::MaxTokens(_) => "max_tokens".to_string(),
            StopReason::ToolCall(_) => "tool_calls".to_string(),
            StopReason::ContentFilter(_) => "content_filter".to_string(),
            StopReason::StopSequence(_) => "stop_sequence".to_string(),
            StopReason::Other(s) => s.clone(),
        }
    }

    /// genai 归一化用量 → 项目 LlmUsage。
    ///
    /// genai 反序列化时把 0 视为 None（跨 provider 一致：OpenAI 常给不适用计数器
    /// 返回 0），这里统一补 0；「全 0 / 未上报」由上层按需过滤。
    /// 缓存命中数取自 prompt_tokens_details.cached_tokens（OpenAI cached_tokens /
    /// Anthropic cache_read_input_tokens 的归一化字段）。
    fn convert_usage(u: &genai::chat::Usage) -> LlmUsage {
        LlmUsage {
            prompt_tokens: u.prompt_tokens.unwrap_or(0).max(0) as u64,
            completion_tokens: u.completion_tokens.unwrap_or(0).max(0) as u64,
            total_tokens: u.total_tokens.unwrap_or(0).max(0) as u64,
            cached_tokens: u
                .prompt_tokens_details
                .as_ref()
                .and_then(|d| d.cached_tokens)
                .unwrap_or(0)
                .max(0) as u64,
        }
    }

    async fn complete_stream_inner(
        &self,
        messages: &[LlmMessage],
        tools: Option<&[ToolDefinition]>,
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        let chat_req = self.build_chat_request(messages, tools)?;
        let opts = self.build_chat_options(tool_choice, tag);
        let (opts, mut search_results) = if self.minimax_api.is_some()
            && tools
                .is_some_and(|tools| tools.iter().any(|tool| tool.function.name == "web_search"))
        {
            let (opts, results) = minimax_search::subscribe(opts);
            (opts, Some(results))
        } else {
            (opts, None)
        };
        self.record_request(&chat_req, &opts);
        // 诊断日志：记录实际 ChatOptions，帮助排查 MiniMax 等兼容问题。
        // ChatOptions 字段为 public，直接访问；ToolChoice 转为字符串避免序列化依赖。
        let tool_choice_str = opts.tool_choice.as_ref().map(|tc| match tc {
            ToolChoice::Auto => "auto",
            ToolChoice::None => "none",
            ToolChoice::Required => "required",
            ToolChoice::Tool { .. } => "specific",
        });
        tracing::debug!(
            model = self.model,
            temperature = ?opts.temperature,
            top_p = ?opts.top_p,
            tool_choice = tool_choice_str,
            extra_body = ?opts.extra_body,
            "GenaiProvider 准备 LLM 请求"
        );

        let stream_resp = self
            .client
            .exec_chat_stream(&self.model, chat_req, Some(&opts))
            .await
            .map_err(|e| anyhow!("genai 流式请求失败: {e}"))?;
        let mut inner = stream_resp.stream;

        // 流式已逐块发过思考时，End 里那份「完整思考」不能再发，否则拼接成 X+X。
        let mut saw_reasoning_delta = false;

        let output = async_stream::try_stream! {
            loop {
                let event = if let Some(results) = &mut search_results {
                    let event = tokio::select! {
                        Some(search) = results.recv() => {
                            yield LlmChunk::MiniMaxWebSearch(search);
                            continue;
                        }
                        event = inner.next() => event,
                    };
                    while let Ok(search) = results.try_recv() {
                        yield LlmChunk::MiniMaxWebSearch(search);
                    }
                    event
                } else {
                    inner.next().await
                };
                let Some(event) = event else {
                    break;
                };
                match event.map_err(|e| anyhow!("genai 流式事件错误: {e}"))? {
                    ChatStreamEvent::Start
                    | ChatStreamEvent::Heartbeat
                    | ChatStreamEvent::ThoughtSignatureChunk(_)
                    | ChatStreamEvent::ToolCallChunk(_) => {}
                    ChatStreamEvent::Chunk(chunk) if !chunk.content.is_empty() => {
                        yield LlmChunk::Content(chunk.content);
                    }
                    ChatStreamEvent::ReasoningChunk(chunk) if !chunk.content.is_empty() => {
                        saw_reasoning_delta = true;
                        yield LlmChunk::Reasoning(chunk.content);
                    }
                    ChatStreamEvent::Chunk(_) | ChatStreamEvent::ReasoningChunk(_) => {}
                    ChatStreamEvent::End(end) => {
                        // 只给累计值、不给分片的提供商才补发
                        if !saw_reasoning_delta
                            && let Some(reasoning) = end.captured_reasoning_content.clone()
                                && !reasoning.is_empty() {
                                    yield LlmChunk::Reasoning(reasoning);
                                }
                        // 先取走用量与停止原因（captured_into_tool_calls 会移动 end）
                        let usage = end.captured_usage.as_ref().map(Self::convert_usage);
                        let reason = end
                            .captured_stop_reason
                            .as_ref()
                            .map(Self::normalize_stop_reason);
                        if let Some(calls) = end.captured_into_tool_calls() {
                            let calls = calls.iter().map(Self::convert_tool_call).collect();
                            yield LlmChunk::ToolCalls(calls);
                        }
                        // 终止信号：透传归一化停止原因（工具闭环用它检测截断）+ 本轮用量
                        yield LlmChunk::StreamEnd { reason, usage };
                    }
                }
            }
        };

        Ok(Box::pin(output))
    }
}

// ─── LlmProvider 实现 ────────────────────────────────────────────

#[async_trait]
impl LlmProvider for GenaiProvider {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        match &self.minimax_api {
            Some(api) => api.list_models(http).await,
            None => Ok(Vec::new()),
        }
    }

    async fn complete(
        &self,
        _http: &Client,
        messages: &[LlmMessage],
        tag: Option<&ConversationTag>,
    ) -> Result<String> {
        let chat_req = self.build_chat_request(messages, None)?;
        let opts = self.build_chat_options(None, tag);
        self.record_request(&chat_req, &opts);

        let response: ChatResponse = self
            .client
            .exec_chat(&self.model, chat_req, Some(&opts))
            .await
            .map_err(|e| anyhow!("genai 非流式调用失败: {e}"))?;

        response
            .into_first_text()
            .ok_or_else(|| anyhow!("genai 响应无文本内容"))
    }

    async fn complete_stream(
        &self,
        _http: &Client,
        messages: &[LlmMessage],
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        self.complete_stream_inner(messages, None, None, tag).await
    }

    fn supports_streaming_tools(&self) -> bool {
        true
    }

    async fn complete_stream_with_tools(
        &self,
        _http: &Client,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        self.complete_stream_inner(messages, Some(tools), tool_choice, tag)
            .await
    }

    async fn complete_with_tools(
        &self,
        _http: &Client,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<LlmResponseWithTools> {
        let chat_req = self.build_chat_request(messages, Some(tools))?;
        let opts = self.build_chat_options(tool_choice, tag);
        self.record_request(&chat_req, &opts);
        // 诊断日志：记录实际 ChatOptions。
        let tool_choice_str = opts.tool_choice.as_ref().map(|tc| match tc {
            ToolChoice::Auto => "auto",
            ToolChoice::None => "none",
            ToolChoice::Required => "required",
            ToolChoice::Tool { .. } => "specific",
        });
        tracing::debug!(
            model = self.model,
            temperature = ?opts.temperature,
            top_p = ?opts.top_p,
            tool_choice = tool_choice_str,
            extra_body = ?opts.extra_body,
            "GenaiProvider 准备非流式 LLM 请求"
        );

        let response: ChatResponse = self
            .client
            .exec_chat(&self.model, chat_req, Some(&opts))
            .await
            .map_err(|e| anyhow!("genai 工具调用失败: {e}"))?;

        // 先借用获取文本/用量，再消费获取 tool_calls。
        // 注意：ChatResponse.usage 是值而非 Option（未上报时字段全为 None）。
        let content = response.first_text().map(|s| s.to_string());
        let usage = if response.usage.prompt_tokens.is_none()
            && response.usage.completion_tokens.is_none()
        {
            None
        } else {
            Some(Self::convert_usage(&response.usage))
        };

        let tool_calls: Option<Vec<crate::ai_service::types::ToolCall>> = {
            let calls = response.into_tool_calls();
            if calls.is_empty() {
                None
            } else {
                Some(calls.iter().map(Self::convert_tool_call).collect())
            }
        };

        Ok(LlmResponseWithTools {
            content,
            tool_calls,
            usage,
        })
    }
}
