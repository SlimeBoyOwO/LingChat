//! 视觉模型（VLM）调用。
//!
//! 集中所有「把图片/视频交给视觉模型识别」的请求逻辑，替代原先散落在
//! `screen_analyzer` 与 `tools/read_media_file` 里的两套手写 HTTP：
//! - 图片按供应商协议路由；Codex 复用订阅 Responses 客户端，兼容接口走 genai；
//! - 视频保留裸 reqwest（genai 0.6.5 不支持 `video_url`），但代码位置也收敛到这里。

use anyhow::{Result, anyhow};
use base64::Engine as _;
use genai::Client as GenaiClient;
use genai::ServiceTarget;
use genai::adapter::AdapterKind;
use genai::chat::{
    ChatMessage, ChatOptions, ChatRequest, ChatResponse, ContentPart, MessageContent,
};
use genai::resolver::{AuthData, Endpoint};
use reqwest::Client;
use serde_json::Value;

use crate::ai_service::llm::LlmConfig;
use crate::ai_service::llm::provider_config::LlmProviderConfig;
use crate::ai_service::llm::providers::{CodexProvider, normalize_base_url};

/// 一次视觉识别的结果（文本 + 用量）。
pub struct VisionResult {
    pub text: String,
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
}

/// 保留供应商协议，避免把订阅凭据和空 base_url 当成普通兼容接口。
#[derive(Clone, Debug)]
pub enum VisionTarget {
    Codex(LlmConfig),
    OpenAiCompatible {
        api_key: String,
        base_url: String,
        model: String,
    },
}

impl VisionTarget {
    pub fn from_provider(provider: &LlmProviderConfig, timeout_secs: u64) -> Self {
        if provider.provider.eq_ignore_ascii_case("codex") {
            return Self::Codex(provider.to_llm_config(timeout_secs));
        }
        Self::OpenAiCompatible {
            api_key: provider.api_key.clone(),
            base_url: vision_base_url(provider),
            model: provider.model.clone(),
        }
    }

    pub fn model(&self) -> &str {
        match self {
            Self::Codex(config) => &config.model,
            Self::OpenAiCompatible { model, .. } => model,
        }
    }
}

/// 将 provider 的 base_url 适配为视觉分析使用的 OpenAI 兼容端点前缀
pub fn vision_base_url(provider: &LlmProviderConfig) -> String {
    let base = provider.base_url.trim().trim_end_matches('/');
    match provider.provider.as_str() {
        "kimicode" => {
            if base.is_empty() {
                "https://api.kimi.com/coding/v1".to_string()
            } else if base.ends_with("/v1/messages") {
                base.trim_end_matches("/messages").to_string()
            } else if base.ends_with("/v1/chat/completions") {
                base.trim_end_matches("/chat/completions").to_string()
            } else if base.ends_with("/v1") {
                base.to_string()
            } else {
                format!("{base}/v1")
            }
        },
        "openai" if base.is_empty() => "https://api.openai.com/v1".to_string(),
        "deepseek" if base.is_empty() => "https://api.deepseek.com".to_string(),
        _ => base.to_string(),
    }
}

/// 图片识别：复用各供应商的认证与图片输入协议。
pub async fn analyze_image(
    http: &Client,
    target: &VisionTarget,
    prompt: &str,
    image_bytes: &[u8],
    mime: &str,
    max_tokens: u32,
    auto_compress: bool,
) -> Result<VisionResult> {
    // 端点有 32 MiB / 8192px 的硬限制，开启时超限先缩放重编码，避免整条请求被拒。
    let (image_bytes, mime) =
        crate::utils::image::clamp_to_inline_limits(image_bytes, mime, auto_compress)?;
    let data_url = format!(
        "data:{mime};base64,{}",
        base64::prelude::BASE64_STANDARD.encode(&image_bytes)
    );
    let (api_key, base_url, model) = match target {
        VisionTarget::Codex(config) => {
            let (text, usage) = CodexProvider::from_config(config)?
                .complete_vision(prompt, data_url, max_tokens)
                .await
                .map_err(|error| anyhow!("Codex 视觉模型请求失败: {error}"))?;
            if text.trim().is_empty() {
                return Err(anyhow!(
                    "Codex 视觉模型未返回图片识别文本，请检查输出上限和推理设置"
                ));
            }
            return Ok(VisionResult {
                text,
                input_tokens: usage.map(|u| u.prompt_tokens.min(u32::MAX as u64) as u32),
                output_tokens: usage.map(|u| u.completion_tokens.min(u32::MAX as u64) as u32),
            });
        },
        VisionTarget::OpenAiCompatible {
            api_key,
            base_url,
            model,
        } => (api_key, base_url, model),
    };
    let content = MessageContent::from_parts(vec![
        ContentPart::Text(prompt.to_string()),
        ContentPart::from_binary_url(mime.to_string(), data_url, None),
    ]);
    let chat_req = ChatRequest::new(vec![ChatMessage::user(content)]);

    // genai 的 OpenAI adapter 用 `Url::join("chat/completions")` 拼路径，
    // base_url 必须以 `/` 结尾，否则 `v1` 会被当成文件替换掉（同 #787 的坑）。
    let key = api_key.clone();
    let base = normalize_base_url(base_url);
    let client = GenaiClient::builder()
        .with_reqwest(http.clone())
        .with_adapter_kind(AdapterKind::OpenAI)
        .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))))
        .with_service_target_resolver_fn(move |mut t: ServiceTarget| {
            t.endpoint = Endpoint::from_owned(base);
            Ok(t)
        })
        .build()?;

    let opts = ChatOptions::default().with_max_tokens(max_tokens);

    let response = client
        .exec_chat(model, chat_req, Some(&opts))
        .await
        .map_err(|e| anyhow!("视觉模型请求失败: {e}"))?;

    // 部分推理模型把输出全放在 reasoning_content 里、content 留空：没被上限截断时用
    // 思考文本兜底；被截断时思考本身也是断的，只能把原因报出去——只写「无文本」的话，
    // 「模型看不见图」和「正文被思考挤掉」这两种情况在日志里长得一模一样。
    let truncated = response
        .stop_reason
        .as_ref()
        .is_some_and(|r| r.is_max_tokens());
    let text = match response.first_text() {
        Some(text) => text.to_string(),
        None if !truncated => match response
            .reasoning_content
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(reasoning) => {
                tracing::warn!("[Vision] 视觉模型未返回正文、只有思考内容，改用思考文本。");
                reasoning.to_string()
            },
            None => {
                return Err(anyhow!(
                    "视觉模型响应中没有可用的文本识别结果（finish_reason={}）",
                    stop_reason_text(&response)
                ));
            },
        },
        None => {
            return Err(anyhow!(
                "视觉模型响应中没有可用的文本识别结果（finish_reason={}）：输出被上限截断。推理模型的思考 token 与正文共用输出上限，思考过长会把正文挤没，建议换用非推理的视觉模型",
                stop_reason_text(&response)
            ));
        },
    };

    Ok(VisionResult {
        text,
        input_tokens: response.usage.prompt_tokens.map(|n| n.max(0) as u32),
        output_tokens: response.usage.completion_tokens.map(|n| n.max(0) as u32),
    })
}

/// 视频识别：genai 0.6.5 无视频支持，保留裸 reqwest（OpenAI 兼容 `video_url`）。
pub async fn analyze_video(
    http: &Client,
    target: &VisionTarget,
    prompt: &str,
    video_bytes: &[u8],
    mime: &str,
    max_tokens: u32,
) -> Result<VisionResult> {
    let VisionTarget::OpenAiCompatible {
        api_key,
        base_url,
        model,
    } = target
    else {
        return Err(anyhow!(
            "Codex 订阅视觉通道不接收 video_url；请改用图片，或选择支持视频输入的视觉供应商"
        ));
    };
    let data_url = format!(
        "data:{mime};base64,{}",
        base64::prelude::BASE64_STANDARD.encode(video_bytes)
    );
    let payload = serde_json::json!({
        "model": model,
        "messages": [{
            "role": "user",
            "content": [
                {"type": "text", "text": prompt},
                {"type": "video_url", "video_url": {"url": data_url}}
            ]
        }],
        "max_tokens": max_tokens,
    });

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let response = http
        .post(endpoint)
        .bearer_auth(api_key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("视觉模型请求失败: {e}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| anyhow!("读取视觉模型响应失败: {e}"))?;
    if !status.is_success() {
        let detail: String = body.chars().take(2000).collect();
        return Err(anyhow!(
            "视觉模型返回 HTTP {}: {}；当前视觉模型可能不支持 OpenAI 兼容的 video_url 输入，可关闭视频识别或改用支持视频的视觉模型",
            status.as_u16(),
            detail
        ));
    }
    let value: Value =
        serde_json::from_str(&body).map_err(|e| anyhow!("解析视觉模型响应失败: {e}"))?;
    let text = extract_response_text(&value)
        .ok_or_else(|| anyhow!("视觉模型响应中没有可用的文本识别结果"))?;

    Ok(VisionResult {
        text,
        input_tokens: value["usage"]["prompt_tokens"].as_u64().map(|n| n as u32),
        output_tokens: value["usage"]["completion_tokens"]
            .as_u64()
            .map(|n| n as u32),
    })
}

/// 音频识别：OpenAI 兼容 `input_audio`，裸 reqwest 流式请求（Qwen-Omni 等全模态模型只接受流式）。
/// DashScope 要求 data 带 `data:;base64,` 前缀，其余端点按 OpenAI 规范发纯 base64。
/// 阿里云百炼（dashscope.aliyuncs.com 及专属的 *.maas.aliyuncs.com）的 input_audio.data
/// 只收带 MIME 的 Data URL，纯 base64 会被判为非法 URL；其余 OpenAI 兼容端收纯 base64
pub fn audio_needs_data_url(base_url: &str) -> bool {
    base_url.to_lowercase().contains("aliyuncs.com")
}

pub async fn analyze_audio(
    http: &Client,
    target: &VisionTarget,
    prompt: &str,
    audio_bytes: &[u8],
    format: &str,
    max_tokens: u32,
) -> Result<VisionResult> {
    let VisionTarget::OpenAiCompatible {
        api_key,
        base_url,
        model,
    } = target
    else {
        return Err(anyhow!(
            "Codex 订阅通道不接收音频输入，请改用支持音频的模型"
        ));
    };
    let encoded = base64::prelude::BASE64_STANDARD.encode(audio_bytes);
    let data = if audio_needs_data_url(base_url) {
        format!("data:audio/{format};base64,{encoded}")
    } else {
        encoded
    };
    let payload = serde_json::json!({
        "model": model,
        "messages": [{
            "role": "user",
            "content": [
                {"type": "input_audio", "input_audio": {"data": data, "format": format}},
                {"type": "text", "text": prompt}
            ]
        }],
        "modalities": ["text"],
        "max_tokens": max_tokens,
        "stream": true,
        "stream_options": {"include_usage": true},
    });

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let response = http
        .post(endpoint)
        .bearer_auth(api_key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("音频模型请求失败: {e}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| anyhow!("读取音频模型响应失败: {e}"))?;
    if !status.is_success() {
        let code = status.as_u16();
        let detail: String = body.chars().take(2000).collect();
        return Err(anyhow!("音频模型返回 HTTP {code}: {detail}"));
    }

    let mut text = String::new();
    let mut usage = None;
    for line in body.lines() {
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(delta) = chunk["choices"][0]["delta"]["content"].as_str() {
            text.push_str(delta);
        }
        if chunk["usage"].is_object() {
            usage = Some(chunk["usage"].clone());
        }
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(anyhow!("音频模型响应中没有可用的文本识别结果"));
    }
    let tokens = |key: &str| {
        usage
            .as_ref()
            .and_then(|u| u[key].as_u64())
            .map(|n| n as u32)
    };
    Ok(VisionResult {
        text,
        input_tokens: tokens("prompt_tokens"),
        output_tokens: tokens("completion_tokens"),
    })
}

/// 取原始 stop reason 字串，用于「响应无文本」时的报错（endpoint 原样返回，比枚举更贴日志）。
fn stop_reason_text(response: &ChatResponse) -> String {
    response
        .stop_reason
        .as_ref()
        .map(|r| r.raw().to_string())
        .unwrap_or_else(|| "未知".to_string())
}

/// 从 OpenAI 兼容响应中提取文本（`content` 可能是字符串或多模态块数组）。
fn extract_response_text(value: &Value) -> Option<String> {
    let message = value.get("choices")?.get(0)?.get("message")?;
    if let Some(content) = message.get("content").and_then(Value::as_str) {
        let trimmed = content.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let parts = message.get("content")?.as_array()?;
    let text = parts
        .iter()
        .filter_map(|part| {
            part.get("text")
                .and_then(Value::as_str)
                .or_else(|| part.get("content").and_then(Value::as_str))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
