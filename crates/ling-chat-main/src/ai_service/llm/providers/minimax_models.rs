//! MiniMax 模型发现：每次刷新都从接口拉取，不在本地维护模型清单。
//!
//! 对话走 Anthropic 兼容通道（`{base}/messages`），模型列表对应 `{base}/models`，
//! 用 `x-api-key` 鉴权；base 以 `/v1` 结尾时按 OpenAI 兼容通道用 Bearer 鉴权。
//! 接口不返回模型能力，推理深度档位按协议取值统一上报。

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use reqwest::Client;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderName, HeaderValue};
use serde::Deserialize;

use crate::ai_service::llm::provider::{LlmModelInfo, ThinkEffortsInfo};

/// base_url 为空时的默认端点。
const DEFAULT_BASE_URL: &str = "https://api.minimaxi.com/anthropic/v1";
/// 单页条数与最多翻页数，防止接口异常时无限翻页。
const PAGE_LIMIT: u32 = 100;
const MAX_PAGES: usize = 20;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// 推理深度档位（`output_config.effort`）：接口不返回模型能力，按协议取值统一上报。
pub(crate) const VALID_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// 省略 `output_config.effort` 时服务端的默认档位。
const DEFAULT_EFFORT: &str = "max";

/// 模型列表接口的鉴权方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthStyle {
    /// Anthropic 兼容通道：`x-api-key`。
    ApiKey,
    /// OpenAI 兼容通道：`Authorization: Bearer`。
    Bearer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModelsEndpoint {
    url: String,
    auth: AuthStyle,
}

/// 由 base_url 推导模型列表端点与鉴权方式。
fn models_endpoint(base_url: &str) -> ModelsEndpoint {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        DEFAULT_BASE_URL
    } else {
        base
    };
    // 文档里的 Anthropic base 不带 /v1，实际端点在 /v1 下（不带 /v1 会 404）
    if base.ends_with("/anthropic") {
        return ModelsEndpoint {
            url: format!("{base}/v1/models"),
            auth: AuthStyle::ApiKey,
        };
    }
    let auth = if base.ends_with("/v1") && !base.ends_with("/anthropic/v1") {
        AuthStyle::Bearer
    } else {
        AuthStyle::ApiKey
    };
    ModelsEndpoint {
        url: format!("{base}/models"),
        auth,
    }
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelRecord>,
    /// Anthropic 兼容通道的分页游标；OpenAI 兼容通道不返回。
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    last_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelRecord {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
}

/// 拉取 MiniMax 模型列表。
pub(crate) async fn fetch_models(
    http: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<LlmModelInfo>> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return Err(anyhow!("请先填写 MiniMax API 密钥"));
    }

    let endpoint = models_endpoint(base_url);
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    let name = match endpoint.auth {
        AuthStyle::ApiKey => HeaderName::from_static("x-api-key"),
        AuthStyle::Bearer => AUTHORIZATION,
    };
    let value = match endpoint.auth {
        AuthStyle::ApiKey => api_key.to_string(),
        AuthStyle::Bearer => format!("Bearer {api_key}"),
    };
    let value = HeaderValue::from_str(&value).context("API 密钥包含非法字符")?;
    headers.insert(name, value);

    let mut models = Vec::new();
    let mut seen = HashSet::new();
    let mut after_id: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut request = http
            .get(&endpoint.url)
            .headers(headers.clone())
            .timeout(REQUEST_TIMEOUT);
        if endpoint.auth == AuthStyle::ApiKey {
            let mut query = vec![("limit", PAGE_LIMIT.to_string())];
            if let Some(after) = after_id.as_deref() {
                query.push(("after_id", after.to_string()));
            }
            request = request.query(&query);
        }

        let response = request.send().await.context("请求 MiniMax 模型列表失败")?;
        if !response.status().is_success() {
            let status = response.status();
            let detail = response.text().await.unwrap_or_default();
            let detail = detail.chars().take(500).collect::<String>();
            return Err(anyhow!("获取 MiniMax 模型列表失败 ({status}): {detail}"));
        }
        let page: ModelsResponse = response.json().await.context("解析 MiniMax 模型列表失败")?;
        let last_id = page.last_id.clone().filter(|id| !id.trim().is_empty());
        push_models(page.data, &mut seen, &mut models);
        if !page.has_more {
            break;
        }
        // 没有游标就无法继续翻页
        match last_id {
            Some(id) => after_id = Some(id),
            None => break,
        }
    }

    ensure!(
        !models.is_empty(),
        "MiniMax 模型列表为空，请检查 API 密钥与接口地址"
    );
    Ok(models)
}

/// 把一页记录并入结果：跳过空 id 与重复 id。
fn push_models(
    records: Vec<ModelRecord>,
    seen: &mut HashSet<String>,
    models: &mut Vec<LlmModelInfo>,
) {
    for record in records {
        let id = record.id.trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        models.push(LlmModelInfo {
            id: id.to_string(),
            display_name: record
                .display_name
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty()),
            context_length: None,
            supports_reasoning: true,
            supports_thinking_type: None,
            think_efforts: Some(ThinkEffortsInfo {
                valid_efforts: VALID_EFFORTS.map(str::to_string).to_vec(),
                default_effort: Some(DEFAULT_EFFORT.to_string()),
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_defaults_to_anthropic_channel() {
        let endpoint = models_endpoint("");
        assert_eq!(endpoint.url, "https://api.minimaxi.com/anthropic/v1/models");
        assert_eq!(endpoint.auth, AuthStyle::ApiKey);
    }

    #[test]
    fn endpoint_strips_trailing_slash() {
        let endpoint = models_endpoint("https://api.minimax.cn/anthropic/v1/");
        assert_eq!(endpoint.url, "https://api.minimax.cn/anthropic/v1/models");
        assert_eq!(endpoint.auth, AuthStyle::ApiKey);
    }

    #[test]
    fn endpoint_appends_v1_for_anthropic_base() {
        let endpoint = models_endpoint("https://api.minimax.cn/anthropic");
        assert_eq!(endpoint.url, "https://api.minimax.cn/anthropic/v1/models");
        assert_eq!(endpoint.auth, AuthStyle::ApiKey);
    }

    #[test]
    fn endpoint_uses_bearer_for_openai_base() {
        let endpoint = models_endpoint("https://api.minimax.cn/v1");
        assert_eq!(endpoint.url, "https://api.minimax.cn/v1/models");
        assert_eq!(endpoint.auth, AuthStyle::Bearer);
    }

    #[test]
    fn endpoint_keeps_custom_path() {
        let endpoint = models_endpoint("https://gateway.example.com/minimax");
        assert_eq!(endpoint.url, "https://gateway.example.com/minimax/models");
        assert_eq!(endpoint.auth, AuthStyle::ApiKey);
    }

    #[test]
    fn push_models_skips_empty_and_duplicate_ids() {
        let mut seen = HashSet::new();
        let mut models = Vec::new();
        push_models(
            vec![
                ModelRecord {
                    id: "MiniMax-M4".to_string(),
                    display_name: Some(" MiniMax-M4 ".to_string()),
                },
                ModelRecord {
                    id: "  ".to_string(),
                    display_name: None,
                },
                ModelRecord {
                    id: "MiniMax-M4".to_string(),
                    display_name: None,
                },
                ModelRecord {
                    id: "MiniMax-M3".to_string(),
                    display_name: Some("  ".to_string()),
                },
            ],
            &mut seen,
            &mut models,
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "MiniMax-M4");
        assert_eq!(models[0].display_name.as_deref(), Some("MiniMax-M4"));
        assert_eq!(models[1].display_name, None);
        let efforts = models[0].think_efforts.as_ref().expect("应上报推理档位");
        assert_eq!(
            efforts.valid_efforts,
            ["low", "medium", "high", "xhigh", "max"]
        );
        assert_eq!(efforts.default_effort.as_deref(), Some("max"));
    }

    #[test]
    fn parses_both_channel_shapes() {
        let anthropic: ModelsResponse = serde_json::from_str(
            r#"{"data":[{"id":"MiniMax-M4","type":"model","display_name":"MiniMax-M4"}],
                "first_id":"MiniMax-M4","last_id":"MiniMax-M4","has_more":true}"#,
        )
        .expect("Anthropic 兼容响应应能解析");
        assert!(anthropic.has_more);
        assert_eq!(anthropic.last_id.as_deref(), Some("MiniMax-M4"));

        let openai: ModelsResponse = serde_json::from_str(
            r#"{"object":"list","data":[{"id":"MiniMax-M4","object":"model"}]}"#,
        )
        .expect("OpenAI 兼容响应应能解析");
        assert!(!openai.has_more);
        assert_eq!(openai.data.len(), 1);
    }
}
