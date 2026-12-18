//! 按调用 ID 配对 Anthropic 消息流里的服务端搜索请求和结果。

use std::collections::HashMap;
use std::sync::Mutex;

use futures_util::StreamExt;
use genai::chat::{ChatOptions, RawFrameRef};
use reqwest::Url;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::ai_service::llm::{ChunkStream, LlmChunk};
use crate::ai_service::types::{FunctionCall, ToolCall};

const MAX_INPUT_BYTES: usize = 16 * 1024;
const MAX_RESULTS: usize = 20;

#[derive(Serialize)]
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

pub(super) fn subscribe(options: ChatOptions) -> (ChatOptions, UnboundedReceiver<LlmChunk>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let frames = Mutex::new(SearchFrames::default());
    let options = options.with_raw_frame_fn(move |_, frame| {
        if let Ok(mut frames) = frames.lock()
            && let Some(result) = frames.read(frame)
        {
            let _ = tx.send(result);
        }
    });
    (options, rx)
}

pub(super) fn with_results(
    mut stream: ChunkStream,
    mut results: UnboundedReceiver<LlmChunk>,
) -> ChunkStream {
    Box::pin(async_stream::stream! {
        loop {
            let next = tokio::select! {
                Some(result) = results.recv() => {
                    yield Ok(result);
                    continue;
                }
                next = stream.next() => next,
            };
            // genai 可能在同一次轮询中跳过多个服务端工具块，先送出它们再转发正文或结束信号。
            while let Ok(result) = results.try_recv() {
                yield Ok(result);
            }
            let Some(item) = next else { break };
            yield item;
        }
    })
}

impl SearchFrames {
    fn read(&mut self, frame: RawFrameRef<'_>) -> Option<LlmChunk> {
        if self.pending.is_empty() && frame.event == Some("content_block_delta") {
            return None;
        }
        if frame.event.is_some_and(|event| {
            !matches!(
                event,
                "message" | "content_block_start" | "content_block_delta"
            )
        }) {
            return None;
        }
        let data = frame.json()?;
        let index = data["index"].as_u64()?;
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
                    Some("web_search_tool_result") => return self.finish(block),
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
        None
    }

    fn finish(&mut self, block: &Value) -> Option<LlmChunk> {
        let call_id = block["tool_use_id"].as_str()?;
        let index = self
            .pending
            .iter()
            .find_map(|(&index, search)| (search.call_id == call_id).then_some(index))?;
        let content = &block["content"];
        let result = if let Some(rows) = content.as_array() {
            let results: Vec<_> = rows
                .iter()
                .filter_map(search_result)
                .take(MAX_RESULTS)
                .collect();
            json!({ "ok": true, "result_count": rows.len(), "results": results })
        } else if content["type"] == "web_search_tool_result_error" {
            let error_code =
                preview(&content["error_code"], 128).unwrap_or_else(|| "unknown".into());
            json!({
                "ok": false,
                "error": { "code": error_code, "message": format!("服务端搜索失败（{error_code}）") }
            })
        } else {
            return None;
        };
        let search = self.pending.remove(&index)?;
        let query = serde_json::from_str::<Value>(&search.input_json)
            .ok()
            .and_then(|input| preview(&input["query"], 500))
            .or(search.query)
            .unwrap_or_default();
        Some(LlmChunk::ServerToolResult {
            call: ToolCall {
                id: search.call_id,
                type_: "server_tool_use".into(),
                function: FunctionCall {
                    name: "web_search".into(),
                    arguments: json!({ "query": query }).to_string(),
                },
            },
            result: result.to_string(),
        })
    }
}

fn search_result(row: &Value) -> Option<SearchResult> {
    let url = Url::parse(row["url"].as_str()?.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.as_str().len() > 2048 {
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
