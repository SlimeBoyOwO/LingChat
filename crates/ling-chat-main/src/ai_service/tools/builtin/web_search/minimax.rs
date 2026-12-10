use std::collections::HashSet;

use reqwest::Url;
use serde::Deserialize;
use serde_json::json;

use super::{SEARCH_TIMEOUT, WebSearchTool, classify_request_error};
use crate::ai_service::llm::minimax_api_origin;
use crate::ai_service::llm::provider_config::load_providers;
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

pub(super) async fn execute(
    context: &ToolContext,
    query: &str,
    config: &WebSearchSettings,
) -> Result<ToolResult, ToolError> {
    let app = context.require_app()?;
    let provider_id = config.minimax_provider_id.trim();
    let provider = load_providers(&app)
        .into_iter()
        .find(|provider| {
            provider.id == provider_id && provider.provider.eq_ignore_ascii_case("minimax")
        })
        .ok_or_else(|| {
            ToolError::Execution("请在网页搜索设置中选择已保存的 MiniMax 订阅配置".into())
        })?;
    let key = provider.api_key.trim();
    if key.is_empty() {
        return Err(ToolError::Execution(
            "所选 MiniMax 配置缺少订阅 API Key".into(),
        ));
    }
    let mut endpoint = minimax_api_origin(&provider.base_url).ok_or_else(|| {
        ToolError::Execution("网页搜索只能复用使用 MiniMax 官方 API 地址的订阅配置".into())
    })?;
    endpoint.set_path("/v1/coding_plan/search");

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
    if let Some(status) = response.base_resp.filter(|status| status.status_code != 0) {
        let code = status.status_code;
        return Err(ToolError::Execution(format!(
            "MiniMax 网页搜索失败（错误码 {code}），请检查所选配置的订阅权限和额度"
        )));
    }

    let max_results = config.max_results.clamp(1, 20);
    let mut seen = HashSet::new();
    let results: Vec<_> = response
        .organic
        .unwrap_or_default()
        .into_iter()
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
        .collect();
    Ok(json!({
        "ok": true,
        "query": query,
        "result_count": results.len(),
        "text": WebSearchTool::format_results(query, &results, max_results, config.hide_search_results),
    }))
}
