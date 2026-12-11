//! 导演 Agent：上帝 Agent 的交互会话分支。
//!
//! 玩家在主聊天页右侧侧栏里直接和导演沟通剧情走向，导演可调用剧本事件工具改动舞台。
//! 与上帝 Agent 共用同一个 LLM 槽位，会话绑定当前存档（自由对话只在内存）。
//!
//! 层间单向依赖：界面 → 接口 → 状态/工具 → 循环 → 拼接。

mod chat_events;
pub mod schedule;
mod context;
pub mod core;
pub mod event_tools;
pub mod playback;
pub mod run;
pub mod session;
pub mod tools;

use serde::Serialize;

use crate::ai_service::types::ToolCall;

pub use context::AssembledSystem;
pub use core::{DirectorAgent, DirectorSession, TurnContext};
pub use tools::director_registry;

/// 一次导演对话请求的事件流，经 tauri::ipc::Channel 推送前端。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DirectorAgentEvent {
    Status {
        content: String,
    },
    MessageDelta {
        content: String,
    },
    Reasoning {
        content: String,
    },
    ToolCall {
        call_id: String,
        tool: String,
        args: serde_json::Value,
    },
    ToolResult {
        call_id: String,
        tool: String,
        ok: bool,
        output: String,
        error: Option<String>,
    },
    /// 本轮结束。message_id 为 0 表示没有落库（自由对话或空回复）。
    Done {
        final_text: String,
        message_id: i32,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectorMessage {
    pub id: i32,
    pub role: String,
    pub content: String,
    pub reasoning: Option<String>,
    pub tool_calls: Option<Vec<ToolCall>>,
    pub tool_call_id: Option<String>,
    pub created_at: String,
}

impl DirectorMessage {
    pub fn to_llm(&self) -> crate::ai_service::types::LlmMessage {
        crate::ai_service::types::LlmMessage {
            role: self.role.clone(),
            content: self.content.clone(),
            tool_calls: self.tool_calls.clone(),
            tool_call_id: self.tool_call_id.clone(),
            image_data_url: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectorState {
    pub available: bool,
    /// 是否绑定存档（false 表示消息只在内存）。
    pub save_bound: bool,
    pub save_id: Option<i32>,
    pub running: bool,
    pub messages: Vec<DirectorMessage>,
    pub persistence_error: Option<String>,
    pub schedule: schedule::Schedule,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextSection {
    pub key: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMessage {
    pub role: String,
    pub content: Option<String>,
    #[serde(rename = "tool_calls")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(rename = "tool_call_id")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextStats {
    pub system_chars: usize,
    pub history_chars: usize,
    pub message_count: usize,
    pub dropped_messages: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectorContext {
    /// last_run（上次实际请求）或 rebuilt（按当前现场重新装配）
    pub source: String,
    pub built_at: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub system_prompt: String,
    pub sections: Vec<ContextSection>,
    pub messages: Vec<ContextMessage>,
    pub stats: ContextStats,
}


pub(crate) fn request_tag(id: &str) -> Option<&str> {
    id.strip_prefix("director:")?;
    Some(id.match_indices(':').nth(1).map_or(id, |(at, _)| &id[..at]))
}
