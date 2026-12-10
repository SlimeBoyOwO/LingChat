//! MiniMax Anthropic 兼容端点与官方模型目录。

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;

use crate::ai_service::llm::provider::{LlmModelInfo, ThinkEffortsInfo};

const DEFAULT_BASE: &str = "https://api.minimax.cn/anthropic/v1";
const CHAT_SCHEMA: &str =
    "https://platform.minimax.cn/docs/api-reference/text/api/openapi-chat-anthropic.json";
const CATALOG_TIMEOUT: Duration = Duration::from_secs(12);

pub(super) struct MiniMaxApi {
    pub base_url: String,
    pub api_key: String,
}

impl MiniMaxApi {
    pub fn new(base: &str, api_key: &str) -> Result<Self> {
        let mut endpoint = parse_endpoint(base).context("MiniMax API 地址无效")?;
        let path = endpoint.path().trim_end_matches('/');
        if is_official(&endpoint) && matches!(path, "" | "/anthropic" | "/v1") {
            endpoint.set_path("/anthropic/v1/");
        } else {
            let path = format!("{path}/");
            endpoint.set_path(&path);
        }
        Ok(Self {
            base_url: endpoint.to_string(),
            api_key: api_key.trim().to_owned(),
        })
    }

    pub async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        ensure!(!self.api_key.is_empty(), "请先填写 MiniMax API 密钥");
        if official_api_origin(&self.base_url).is_none() {
            return self.fetch_catalog(http).await;
        }
        let (models, capabilities) =
            tokio::join!(self.fetch_catalog(http), fetch_capabilities(http));
        let mut models = models?;
        match capabilities {
            Ok(schema) => apply_effort_schema(&schema, &mut models),
            Err(error) => tracing::warn!("读取 MiniMax 官方推理档位失败：{error:#}"),
        }
        Ok(models)
    }

    async fn fetch_catalog(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        let url = format!("{}models", self.base_url);
        let mut models = Vec::new();
        let mut seen_models = HashSet::new();
        let mut seen_cursors = HashSet::new();
        let mut after_id = None;
        for _ in 0..20 {
            let mut request = http
                .get(&url)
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

async fn fetch_capabilities(http: &Client) -> Result<Value> {
    Ok(http
        .get(CHAT_SCHEMA)
        .timeout(CATALOG_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

fn inline_code(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

fn apply_effort_schema(schema: &Value, models: &mut [LlmModelInfo]) {
    let Some(config) =
        schema.pointer("/components/schemas/CreateMessageReq/properties/output_config")
    else {
        tracing::warn!("MiniMax OpenAPI 缺少 output_config");
        return;
    };
    let effort = &config["properties"]["effort"];
    let valid_efforts: Vec<_> = effort["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .collect();
    // OpenAPI 用 enum 声明档位，在 output_config 说明中标明可调档的模型。
    let supported = config["description"]
        .as_str()
        .and_then(|text| text.split_once("通过 `effort` 调节 "))
        .and_then(|(_, text)| text.split_once(" 的思考深度"))
        .map(|(text, _)| text);
    let Some(supported) = supported.filter(|_| !valid_efforts.is_empty()) else {
        tracing::warn!("MiniMax OpenAPI 未公布可用推理档位");
        return;
    };
    let supported: HashSet<_> = inline_code(supported).collect();
    let defaults = effort["description"].as_str().unwrap_or("");
    for model in models
        .iter_mut()
        .filter(|model| supported.contains(model.id.as_str()))
    {
        let default_effort = effort["default"].as_str().or_else(|| {
            defaults.lines().find_map(|line| {
                let (names, detail) = line.split_once('：')?;
                if !inline_code(names).any(|id| id == model.id) {
                    return None;
                }
                let (_, value) = detail.split_once("默认为 ")?;
                inline_code(value).next()
            })
        });
        model.supports_reasoning = true;
        model.think_efforts = Some(ThinkEffortsInfo {
            default_effort: default_effort
                .filter(|value| valid_efforts.iter().any(|effort| effort == value))
                .map(str::to_owned),
            valid_efforts: valid_efforts.clone(),
        });
    }
}
