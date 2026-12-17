//! 从 MiniMax 消息流提取已返回结果的服务端网页搜索，直接复用通用工具调用通知展示。

use std::collections::HashMap;
use std::sync::Mutex;

use genai::chat::{ChatOptions, RawFrameRef};
use reqwest::Url;
use serde::Serialize;
use serde_json::{Value, json};

use crate::ai_service::tools::events::emit_tool_call_event;
use crate::utils::log_bridge;

const MAX_INPUT_BYTES: usize = 16 * 1024;
const MAX_RESULTS: usize = 20;

/// 服务端返回的搜索结果明细：字段名与客户端 web_search 结果对齐，前端按通用工具渲染。
#[derive(Debug, Clone, Serialize)]
struct SearchResult {
    title: String,
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_age: Option<String>,
}

struct PendingSearch {
    call_id: String,
    query: Option<String>,
    input_json: String,
}

#[derive(Default)]
struct SearchFrames {
    pending: HashMap<u64, PendingSearch>,
}

/// 把原始帧观察挂到 ChatOptions：服务端搜索完成时直接发通用工具通知，不占用流式 chunk。
pub(super) fn subscribe(options: ChatOptions) -> ChatOptions {
    let frames = Mutex::new(SearchFrames::default());
    options.with_raw_frame_fn(move |_, frame| {
        let searches = frames
            .lock()
            .ok()
            .map(|mut frames| frames.read(frame))
            .unwrap_or_default();
        // 宿主句柄未注册（如纯测试环境）时跳过通知，解析本身不受影响。
        let Some(app) = log_bridge::app_handle() else {
            return;
        };
        for search in searches {
            let ok = search.error.is_none();
            let result = match &search.error {
                Some(message) => json!({ "error": { "message": message } }),
                None => json!({ "result_count": search.result_count, "results": search.results }),
            };
            emit_tool_call_event(
                &app,
                &search.call_id,
                "web_search",
                &json!({ "query": search.query }).to_string(),
                &result.to_string(),
                ok,
            );
        }
    })
}

/// 一次已完成的服务端搜索：query 用于通知摘要，error 非空表示服务端返回失败。
struct CompletedSearch {
    call_id: String,
    query: String,
    result_count: usize,
    results: Vec<SearchResult>,
    error: Option<String>,
}

impl SearchFrames {
    fn read(&mut self, frame: RawFrameRef<'_>) -> Vec<CompletedSearch> {
        if frame.event.is_some_and(|event| {
            !matches!(
                event,
                "message" | "content_block_start" | "content_block_delta"
            )
        }) {
            return Vec::new();
        }
        let Some(data) = frame.json() else {
            return Vec::new();
        };
        let Some(index) = data["index"].as_u64() else {
            return Vec::new();
        };
        match data["type"].as_str() {
            Some("content_block_start") => {
                let block = &data["content_block"];
                match block["type"].as_str() {
                    Some("server_tool_use") if block["name"] == "web_search" => {
                        if let Some(call_id) = block["id"].as_str().filter(|id| !id.is_empty()) {
                            self.pending.insert(
                                index,
                                PendingSearch {
                                    call_id: call_id.to_owned(),
                                    query: preview(&block["input"]["query"], 500),
                                    input_json: String::new(),
                                },
                            );
                        }
                    },
                    Some("web_search_tool_result") => {
                        return self.finish(block).into_iter().collect();
                    },
                    _ => {},
                }
            },
            Some("content_block_delta") if data["delta"]["type"] == "input_json_delta" => {
                if let Some(search) = self.pending.get_mut(&index)
                    && let Some(partial) = data["delta"]["partial_json"].as_str()
                    && search.input_json.len().saturating_add(partial.len()) <= MAX_INPUT_BYTES
                {
                    search.input_json.push_str(partial);
                }
            },
            _ => {},
        }
        Vec::new()
    }

    fn finish(&mut self, block: &Value) -> Option<CompletedSearch> {
        let call_id = block["tool_use_id"].as_str()?;
        let index = self
            .pending
            .iter()
            .find_map(|(&index, search)| (search.call_id == call_id).then_some(index))?;
        let content = &block["content"];
        let (result_count, results, error) = if let Some(rows) = content.as_array() {
            let results = rows
                .iter()
                .filter_map(search_result)
                .take(MAX_RESULTS)
                .collect();
            (rows.len(), results, None)
        } else if content["type"] == "web_search_tool_result_error" {
            let error_code =
                preview(&content["error_code"], 128).unwrap_or_else(|| "unknown".into());
            (
                0,
                Vec::new(),
                Some(format!("MiniMax 服务端搜索失败（{error_code}）")),
            )
        } else {
            return None;
        };
        let search = self.pending.remove(&index)?;
        let query = serde_json::from_str::<Value>(&search.input_json)
            .ok()
            .and_then(|input| preview(&input["query"], 500))
            .or(search.query)
            .unwrap_or_default();
        Some(CompletedSearch {
            call_id: search.call_id,
            query,
            result_count,
            results,
            error,
        })
    }
}

fn search_result(row: &Value) -> Option<SearchResult> {
    let url = Url::parse(row["url"].as_str()?.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let url = url.to_string();
    Some(SearchResult {
        title: preview(&row["title"], 200).unwrap_or_else(|| url.clone()),
        url,
        snippet: preview(&row["content"], 500),
        page_age: preview(&row["page_age"], 80),
    })
}

fn preview(value: &Value, limit: usize) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(limit).collect())
}
