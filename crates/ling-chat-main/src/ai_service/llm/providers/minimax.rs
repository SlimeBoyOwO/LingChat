//! MiniMax Anthropic 兼容端点与官方模型目录。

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

use super::GenaiProvider;
use crate::ai_service::llm::provider::ThinkEffortsInfo;
use crate::ai_service::llm::{
    ChunkStream, ConversationTag, LlmConfig, LlmModelInfo, LlmProvider, LlmResponseWithTools,
};
use crate::ai_service::types::{LlmMessage, ToolDefinition};

const DEFAULT_BASE: &str = "https://api.minimax.cn/anthropic/v1";
const MODEL_MATRIX: &str = "https://platform.minimax.cn/docs/guides/text-models-matrix.md";
const CATALOG_TIMEOUT: Duration = Duration::from_secs(12);

pub struct MiniMaxProvider {
    chat: GenaiProvider,
    endpoint: Url,
    api_key: String,
}

impl MiniMaxProvider {
    pub fn new(cfg: &LlmConfig, http: Client) -> Result<Self> {
        let mut endpoint = parse_endpoint(&cfg.base_url).context("MiniMax API 地址无效")?;
        let path = endpoint.path().trim_end_matches('/');
        if is_official(&endpoint) && matches!(path, "" | "/anthropic" | "/v1") {
            endpoint.set_path("/anthropic/v1/");
        } else {
            let path = format!("{path}/");
            endpoint.set_path(&path);
        }
        let api_key = cfg.api_key.trim().to_owned();
        let key = api_key.clone();
        let base = endpoint.to_string();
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
        let client = GenaiClient::builder()
            .with_reqwest(http)
            .with_adapter_kind(AdapterKind::MiniMax)
            .with_auth_resolver_fn(move |_| Ok(Some(AuthData::from_single(key))))
            .with_service_target_resolver_fn(move |mut target: ServiceTarget| {
                target.endpoint = Endpoint::from_owned(base);
                Ok(target)
            })
            .with_chat_options(ChatOptions::default().with_extra_body(body))
            .build()?;
        Ok(Self {
            chat: GenaiProvider::from_client(cfg, client),
            endpoint,
            api_key,
        })
    }

    async fn fetch_catalog(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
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
                .context("请求 MiniMax 模型目录失败")?
                .error_for_status()
                .context("获取 MiniMax 模型目录失败")?
                .json()
                .await
                .context("无法解析 MiniMax 模型目录")?;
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
                ensure!(!models.is_empty(), "MiniMax 模型目录为空");
                return Ok(models);
            }
            after_id = Some(
                page.last_id
                    .filter(|id| !id.trim().is_empty() && seen_cursors.insert(id.clone()))
                    .context("MiniMax 模型目录返回了无效的分页游标")?,
            );
        }
        bail!("MiniMax 模型目录超过可读取的分页范围");
    }
}

#[async_trait]
impl LlmProvider for MiniMaxProvider {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        ensure!(!self.api_key.is_empty(), "请先填写 MiniMax API 密钥");
        if !is_official(&self.endpoint) {
            return self.fetch_catalog(http).await;
        }
        let matrix = async {
            http.get(MODEL_MATRIX)
                .timeout(CATALOG_TIMEOUT)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await
        };
        let (models, matrix) = tokio::join!(self.fetch_catalog(http), matrix);
        let mut models = models?;
        match matrix {
            Ok(text) => apply_efforts(&text, &mut models),
            Err(error) => tracing::warn!("读取 MiniMax 官方推理档位失败：{error:#}"),
        }
        Ok(models)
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
        true
    }

    async fn complete_stream_with_tools(
        &self,
        http: &Client,
        messages: &[LlmMessage],
        tools: &[ToolDefinition],
        tool_choice: Option<&str>,
        tag: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        if !tools.iter().any(|tool| tool.function.name == "web_search") {
            return self
                .chat
                .complete_stream_with_tools(http, messages, tools, tool_choice, tag)
                .await;
        }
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

fn parse_endpoint(base: &str) -> Option<Url> {
    let base = base.trim();
    let url = Url::parse(if base.is_empty() { DEFAULT_BASE } else { base }).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

fn is_official(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && matches!(
            url.host_str(),
            Some("api.minimax.cn" | "api.minimaxi.com" | "api.minimax.io")
        )
}

pub(crate) fn official_api_origin(base: &str) -> Option<Url> {
    let mut url = parse_endpoint(base).filter(is_official)?;
    url.set_path("/");
    Some(url)
}

fn inline_code(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// 官方参数表的同一行可对应多个模型，档位列表和默认值各占一行。
fn apply_efforts(matrix: &str, models: &mut [LlmModelInfo]) {
    let Some(table) = matrix
        .split("</table>")
        .find(|t| t.contains("`output_config.effort`"))
    else {
        tracing::warn!("MiniMax 模型对比表缺少推理档位");
        return;
    };
    for row in table.split("</tr>") {
        let mut cells = row
            .split("<td>")
            .skip(1)
            .filter_map(|cell| cell.split_once("</td>").map(|(text, _)| text.trim()));
        let (Some(names), Some(_), Some(effort)) = (cells.next(), cells.next(), cells.next())
        else {
            continue;
        };
        let mut lines = effort.lines();
        let valid_efforts: Vec<_> = inline_code(lines.next().unwrap_or_default())
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()))
            .map(str::to_owned)
            .collect();
        if valid_efforts.is_empty() {
            continue;
        }
        let default_effort = lines
            .flat_map(inline_code)
            .find(|v| valid_efforts.iter().any(|e| e == v))
            .map(str::to_owned);
        let info = ThinkEffortsInfo {
            valid_efforts,
            default_effort,
        };
        for id in inline_code(names) {
            if let Some(model) = models.iter_mut().find(|m| m.id == id) {
                model.supports_reasoning = true;
                model.think_efforts = Some(info.clone());
            }
        }
    }
}
