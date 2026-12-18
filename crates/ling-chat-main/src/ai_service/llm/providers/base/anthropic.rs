//! Anthropic Messages 协议、流式工具结果与模型目录。

mod search;

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use genai::adapter::AdapterKind;
use genai::chat::ChatOptions;
use genai::resolver::{AuthData, Endpoint};
use genai::{Client as GenaiClient, ServiceTarget};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::json;

use super::super::GenaiProvider;
use crate::ai_service::llm::{
    ChunkStream, ConversationTag, LlmConfig, LlmModelInfo, LlmProvider, LlmResponseWithTools,
};
use crate::ai_service::types::{LlmMessage, ToolDefinition};

pub const CATALOG_TIMEOUT: Duration = Duration::from_secs(12);

pub struct AnthropicProvider<C> {
    chat: GenaiProvider,
    catalog: C,
}

#[async_trait]
pub trait ModelCatalog: Send + Sync {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>>;
}

pub struct AnthropicCatalog {
    endpoint: Url,
    api_key: String,
}

/// 官方站点可省略版本路径，自定义网关只补末尾的斜杠。
pub fn endpoint(base: &str, default_base: &str, is_official: fn(&Url) -> bool) -> Option<Url> {
    let base = base.trim();
    let default = Url::parse(default_base).ok()?;
    let mut url = if base.is_empty() {
        default.clone()
    } else {
        Url::parse(base).ok()?
    };
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let versioned = default.path().trim_end_matches('/');
    let path = if is_official(&url)
        && (matches!(path, "" | "/v1") || versioned.strip_suffix("/v1") == Some(path))
    {
        versioned
    } else {
        path
    };
    url.set_path(&format!("{path}/"));
    Some(url)
}

impl<C> AnthropicProvider<C> {
    pub fn from_endpoint(
        cfg: &LlmConfig,
        http: Client,
        endpoint: Url,
        catalog: impl FnOnce(AnthropicCatalog) -> C,
    ) -> Result<Self> {
        let api_key = cfg.api_key.trim().to_owned();
        let key = api_key.clone();
        let base = endpoint.to_string();
        let client = GenaiClient::builder()
            .with_reqwest(http)
            .with_adapter_kind(AdapterKind::Anthropic)
            .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))))
            .with_service_target_resolver_fn(move |mut target: ServiceTarget| {
                target.endpoint = Endpoint::from_owned(base);
                Ok(target)
            })
            .with_chat_options(chat_options(cfg))
            .build()?;
        Ok(Self {
            chat: GenaiProvider::from_client(cfg, client),
            catalog: catalog(AnthropicCatalog { endpoint, api_key }),
        })
    }
}

fn chat_options(cfg: &LlmConfig) -> ChatOptions {
    let mut body = json!({});
    let effort = cfg
        .reasoning_effort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(effort) = effort {
        body["output_config"] = json!({ "effort": effort });
    }
    if cfg.enable_thinking || effort.is_some() {
        body["thinking"] = json!({ "type": "adaptive" });
    }
    ChatOptions::default().with_extra_body(body)
}

#[async_trait]
impl<C: ModelCatalog> LlmProvider for AnthropicProvider<C> {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        self.catalog.list_models(http).await
    }

    async fn complete(
        &self,
        http: &Client,
        messages: &[LlmMessage],
        tag: Option<&ConversationTag>,
    ) -> Result<String> {
        self.chat.complete(http, messages, tag).await
    }

    async fn complete_stream(
        &self,
        http: &Client,
        messages: &[LlmMessage],
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        self.chat.complete_stream(http, messages, tag).await
    }

    fn supports_streaming_tools(&self) -> bool {
        self.chat.supports_streaming_tools()
    }

    async fn complete_stream_with_tools(
        &self,
        _http: &Client,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        // 服务端工具由返回的消息块标识，与本地工具清单独立。
        let options = self.chat.build_chat_options(tool_choice, tag);
        let (options, results) = search::subscribe(options);
        let stream = self
            .chat
            .complete_stream_inner(messages, Some(tools), options)
            .await?;
        Ok(search::with_results(stream, results))
    }

    async fn complete_with_tools(
        &self,
        http: &Client,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<LlmResponseWithTools> {
        self.chat
            .complete_with_tools(http, messages, tools, tool_choice, tag)
            .await
    }
}

#[derive(Deserialize)]
struct ModelsPage {
    data: Vec<ModelRecord>,
    #[serde(default)]
    has_more: bool,
    last_id: Option<String>,
}

#[derive(Deserialize)]
struct ModelRecord {
    id: String,
    display_name: Option<String>,
}

impl AnthropicCatalog {
    pub fn endpoint(&self) -> &Url {
        &self.endpoint
    }
}

#[async_trait]
impl ModelCatalog for AnthropicCatalog {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        ensure!(!self.api_key.is_empty(), "请先填写 API 密钥");
        let url = self.endpoint.join("models")?;
        let mut models = Vec::new();
        let mut seen_models = HashSet::new();
        let mut seen_cursors = HashSet::new();
        let mut after_id = None;
        for _ in 0..20 {
            let mut request = http
                .get(url.clone())
                .bearer_auth(&self.api_key)
                .header("anthropic-version", "2023-06-01")
                .query(&[("limit", "100")])
                .timeout(CATALOG_TIMEOUT);
            if let Some(cursor) = &after_id {
                request = request.query(&[("after_id", cursor)]);
            }
            let page: ModelsPage = request
                .send()
                .await
                .context("请求模型目录失败")?
                .error_for_status()
                .context("获取模型目录失败")?
                .json()
                .await
                .context("无法解析模型目录")?;
            models.extend(page.data.into_iter().filter_map(|row| {
                let id = row.id.trim().to_owned();
                if id.is_empty() || !seen_models.insert(id.clone()) {
                    return None;
                }
                Some(LlmModelInfo {
                    id,
                    display_name: row.display_name.filter(|name| !name.trim().is_empty()),
                    context_length: None,
                    supports_reasoning: false,
                    supports_thinking_type: None,
                    think_efforts: None,
                })
            }));
            if !page.has_more {
                ensure!(!models.is_empty(), "模型目录为空");
                return Ok(models);
            }
            after_id = Some(
                page.last_id
                    .filter(|id| !id.trim().is_empty() && seen_cursors.insert(id.clone()))
                    .context("模型目录返回了无效的分页游标")?,
            );
        }
        bail!("模型目录超过可读取的分页范围");
    }
}
