//! 从 MiniMax 消息流提取已返回结果的服务端网页搜索。

use std::collections::HashMap;
use std::sync::Mutex;

use genai::chat::{ChatOptions, RawFrameRef};
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver};

const MAX_INPUT_BYTES: usize = 16 * 1024;
const MAX_RESULTS: usize = 20;

#[derive(Debug, Clone, Serialize)]
pub struct MiniMaxWebSearch {
    pub call_id: String,
    pub query: String,
    pub result_count: usize,
    pub results: Vec<MiniMaxSearchResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MiniMaxSearchResult {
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

pub(super) fn subscribe(
    options: ChatOptions,
) -> (ChatOptions, UnboundedReceiver<MiniMaxWebSearch>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let frames = Mutex::new(SearchFrames::default());
    let options = options.with_raw_frame_fn(move |_, frame| {
        let search = frames.lock().ok().and_then(|mut frames| frames.read(frame));
        if let Some(search) = search {
            let _ = sender.send(search);
        }
    });
    (options, receiver)
}

impl SearchFrames {
    fn read(&mut self, frame: RawFrameRef<'_>) -> Option<MiniMaxWebSearch> {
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
        match data["type"].as_str()? {
            "content_block_start" => {
                let block = &data["content_block"];
                match block["type"].as_str()? {
                    "server_tool_use" if block["name"] == "web_search" => {
                        let call_id = block["id"].as_str().filter(|id| !id.is_empty())?;
                        self.pending.insert(
                            index,
                            PendingSearch {
                                call_id: call_id.to_owned(),
                                query: preview(&block["input"]["query"], 500),
                                input_json: String::new(),
                            },
                        );
                    },
                    "web_search_tool_result" => return self.finish(block),
                    _ => {},
                }
            },
            "content_block_delta" if data["delta"]["type"] == "input_json_delta" => {
                let search = self.pending.get_mut(&index)?;
                let partial = data["delta"]["partial_json"].as_str()?;
                if search.input_json.len().saturating_add(partial.len()) <= MAX_INPUT_BYTES {
                    search.input_json.push_str(partial);
                }
            },
            _ => {},
        }
        None
    }

    fn finish(&mut self, block: &Value) -> Option<MiniMaxWebSearch> {
        let call_id = block["tool_use_id"].as_str()?;
        let index = self
            .pending
            .iter()
            .find_map(|(&index, search)| (search.call_id == call_id).then_some(index))?;
        let content = &block["content"];
        let (result_count, results, error_code) = if let Some(rows) = content.as_array() {
            let results = rows
                .iter()
                .filter_map(search_result)
                .take(MAX_RESULTS)
                .collect();
            (rows.len(), results, None)
        } else if content["type"] == "web_search_tool_result_error" {
            let error_code =
                preview(&content["error_code"], 128).unwrap_or_else(|| "unknown".into());
            (0, Vec::new(), Some(error_code))
        } else {
            return None;
        };
        let search = self.pending.remove(&index)?;
        let query = serde_json::from_str::<Value>(&search.input_json)
            .ok()
            .and_then(|input| preview(&input["query"], 500))
            .or(search.query)
            .unwrap_or_default();
        Some(MiniMaxWebSearch {
            call_id: search.call_id,
            query,
            result_count,
            results,
            error_code,
        })
    }
}

fn search_result(row: &Value) -> Option<MiniMaxSearchResult> {
    let url = Url::parse(row["url"].as_str()?.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let url = url.to_string();
    Some(MiniMaxSearchResult {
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
