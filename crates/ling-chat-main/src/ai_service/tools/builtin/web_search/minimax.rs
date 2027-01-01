use std::collections::HashSet;

use reqwest::Url;
use serde::Deserialize;
use serde_json::json;

use super::{SEARCH_TIMEOUT, WebSearchTool, classify_request_error};
use crate::ai_service::llm::minimax_search_endpoint;
use crate::ai_service::llm::provider_config::{LlmProviderConfig, resolve_chat_provider};
use crate::ai_service::tools::executor::{ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::settings::WebSearchSettings;

#[derive(Deserialize)]
struct SearchResponse {
    organic: Option<Vec<SearchResult>>,
    base_resp: Option<SearchStatus>,
}

#[derive(Deserialize)]
struct SearchStatus {
    status_code: i64,
}

#[derive(Deserialize)]
struct SearchResult {
    title: Option<String>,
    link: Option<String>,
    snippet: Option<String>,
    date: Option<String>,
}

/// 独立密钥优先，只复用官方站点的对话凭据。
fn credentials(
    context: &ToolContext,
    config: &WebSearchSettings,
) -> Result<(Url, String), ToolError> {
    let manual_key = config.api_key.trim();
    let from_profile = |profile: LlmProviderConfig| {
        let key = if manual_key.is_empty() {
            profile.api_key.trim()
        } else {
            manual_key
        };
        if !profile.provider.eq_ignore_ascii_case("minimax") || key.is_empty() {
            return None;
        }
        let endpoint = minimax_search_endpoint(&profile.base_url)?;
        Some((endpoint, key.to_owned()))
    };
    if let Some(app) = context.app.as_ref()
        && let Some(credential) = resolve_chat_provider(app).and_then(from_profile)
    {
        return Ok(credential);
    }
    if !manual_key.is_empty()
        && let Some(endpoint) = minimax_search_endpoint("")
    {
        return Ok((endpoint, manual_key.to_owned()));
    }
    Err(ToolError::Execution(
        "请填写 MiniMax 订阅 API Key，或将当前对话模型设为已配置订阅 Key 的官方 MiniMax".into(),
    ))
}

/// base_resp 非零状态码视为失败。
fn api_error(status: Option<SearchStatus>) -> Option<i64> {
    status
        .filter(|status| status.status_code != 0)
        .map(|status| status.status_code)
}

/// 把 organic 条目映射为统一的搜索结果 JSON：丢弃非 http(s) 与重复链接，按 max_results 截断。
fn map_organic(rows: Vec<SearchResult>, max_results: usize) -> Vec<serde_json::Value> {
    let mut seen = HashSet::new();
    rows.into_iter()
        .filter_map(|item| {
            let url = Url::parse(item.link.as_deref()?.trim()).ok()?;
            if !matches!(url.scheme(), "http" | "https") || !seen.insert(url.clone()) {
                return None;
            }
            Some(json!({
                "title": item.title,
                "url": url.as_str(),
                "snippet": item.snippet,
                "date": item.date,
            }))
        })
        .take(max_results)
        .collect()
}

pub(super) async fn execute(
    context: &ToolContext,
    query: &str,
    config: &WebSearchSettings,
) -> Result<ToolResult, ToolError> {
    let (endpoint, key) = credentials(context, config)?;

    let response = WebSearchTool::build_client(config)?
        .post(endpoint)
        .bearer_auth(key)
        .timeout(SEARCH_TIMEOUT)
        .json(&json!({ "q": query }))
        .send()
        .await
        .map_err(classify_request_error)?
        .error_for_status()
        .map_err(classify_request_error)?
        .json::<SearchResponse>()
        .await
        .map_err(classify_request_error)?;
    if let Some(code) = api_error(response.base_resp) {
        return Err(ToolError::Execution(format!(
            "MiniMax 网页搜索失败（错误码 {code}），请检查 API Key 的订阅权限和额度"
        )));
    }

    let max_results = config.max_results.clamp(1, 20);
    let results = map_organic(response.organic.unwrap_or_default(), max_results);
    Ok(json!({
        "ok": true,
        "query": query,
        "result_count": results.len(),
        "text": WebSearchTool::format_results(query, &results, max_results, config.hide_search_results),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(link: &str) -> SearchResult {
        SearchResult {
            title: Some("标题".into()),
            link: Some(link.into()),
            snippet: Some("摘要".into()),
            date: Some("2026-01-01".into()),
        }
    }

    #[test]
    fn api_error_flags_nonzero_status_code() {
        let status = |code: i64| Some(SearchStatus { status_code: code });
        assert_eq!(api_error(None), None);
        assert_eq!(api_error(status(0)), None);
        assert_eq!(api_error(status(1002)), Some(1002));
    }

    #[test]
    fn map_organic_filters_links_and_caps_results() {
        let rows = vec![
            row("https://a.com"),
            row("http://b.com"),
            row("ftp://c.com"),
            row("not a url"),
            row("https://a.com"),
            row("https://d.com"),
        ];
        let results = map_organic(rows, 20);
        let urls: Vec<_> = results
            .iter()
            .map(|item| item["url"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            urls,
            vec!["https://a.com/", "http://b.com/", "https://d.com/"]
        );
        assert_eq!(results[0]["title"], json!("标题"));
        assert_eq!(results[0]["snippet"], json!("摘要"));

        assert_eq!(
            map_organic(vec![row("https://a.com"), row("https://b.com")], 1).len(),
            1
        );
        assert!(map_organic(vec![], 8).is_empty());
    }
}
