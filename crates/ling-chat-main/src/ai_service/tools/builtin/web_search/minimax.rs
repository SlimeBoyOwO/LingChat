use std::collections::HashSet;

use reqwest::Url;
use serde::Deserialize;
use serde_json::json;

use super::{SEARCH_TIMEOUT, WebSearchTool, classify_request_error};
use crate::ai_service::llm::minimax_api_origin;
use crate::ai_service::llm::provider_config::{
    LlmProviderConfig, load_providers, resolve_chat_provider,
};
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

fn credentials(
    context: &ToolContext,
    config: &WebSearchSettings,
) -> Result<(Url, String), ToolError> {
    let manual_key = config.minimax_api_key.trim();
    let from_profile = |profile: LlmProviderConfig| {
        let key = if manual_key.is_empty() {
            profile.api_key.trim()
        } else {
            manual_key
        };
        if !profile.provider.eq_ignore_ascii_case("minimax") || key.is_empty() {
            return None;
        }
        let origin = minimax_api_origin(&profile.base_url)?;
        Some((origin, key.to_owned()))
    };
    if let Some(app) = context.app.as_ref() {
        if let Some(credential) = resolve_chat_provider(app).and_then(from_profile) {
            return Ok(credential);
        }
        let provider_id = config.minimax_provider_id.trim();
        if !provider_id.is_empty()
            && let Some(credential) = load_providers(app)
                .into_iter()
                .find(|profile| profile.id == provider_id)
                .and_then(from_profile)
        {
            return Ok(credential);
        }
    }
    if !manual_key.is_empty()
        && let Some(origin) = minimax_api_origin("")
    {
        return Ok((origin, manual_key.to_owned()));
    }
    Err(ToolError::Execution(
        "请填写 MiniMax 订阅 API Key，或将当前对话模型设为已配置订阅 Key 的官方 MiniMax".into(),
    ))
}

pub(super) async fn execute(
    context: &ToolContext,
    query: &str,
    config: &WebSearchSettings,
) -> Result<ToolResult, ToolError> {
    let (mut endpoint, key) = credentials(context, config)?;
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
            "MiniMax 网页搜索失败（错误码 {code}），请检查 API Key 的订阅权限和额度"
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
