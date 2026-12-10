//! 一批工具调用的执行：ID 校验、逐个执行、凭记忆调用时重新激活、拆图片与成败判定。

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use tauri::AppHandle;

use crate::ai_service::game_system::memory::recall::RecallSession;
use crate::ai_service::tools::events::{emit_tool_activity_event, emit_tool_call_event};
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor, tool_result_ok};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::tools::tool_rag::ToolRag;
use crate::ai_service::types::{LlmMessage, ToolCall};

use super::ensure_session_current;
use super::toolset::RoundTools;

const SKIPPED_AFTER_ROLE_SWITCH: &str =
    "{\"ok\":false,\"error\":\"角色上下文已更新，本批剩余调用未执行；请基于新上下文重新发起。\"}";
/// 单张工具附带图片的上限（data URL 字符数，约 6MB 原图）。超了只记日志、不带图。
const MAX_TOOL_IMAGE_CHARS: usize = 8 * 1024 * 1024;
/// 工具给了图却没给说明时的兜底提示。
const TOOL_IMAGE_HINT: &str = "（这次工具调用附了一张图片，请一起看。）";

pub(super) struct BatchEnv<'a> {
    pub app: &'a AppHandle,
    pub registry: &'a ToolRegistry,
    pub tool_rag: &'a ToolRag,
    pub recall: &'a Arc<RecallSession>,
    pub role_name: Option<String>,
}

/// 一批调用的结果，都以本轮 assistant(tool_calls) 消息开头。
pub(super) struct BatchOutcome {
    /// 本轮请求继续使用的完整结果。
    pub live: Vec<LlmMessage>,
    /// 只在本轮有效的结果换成占位后的版本，供角色切换后的新上下文与长期记忆使用。
    pub durable: Vec<LlmMessage>,
    /// 工具附带的图片：tool 角色带不了图，顺着工具结果另起用户消息，只进本轮请求。
    pub images: Vec<LlmMessage>,
    pub role_switched: bool,
}

impl BatchOutcome {
    fn new(text: String, calls: &[ToolCall]) -> Self {
        let assistant = LlmMessage {
            role: "assistant".to_string(),
            content: text,
            tool_calls: Some(calls.to_vec()),
            tool_call_id: None,
            image_data_url: None,
        };
        Self {
            live: vec![assistant.clone()],
            durable: vec![assistant],
            images: Vec::new(),
            role_switched: false,
        }
    }

    fn push_result(&mut self, call_id: &str, live: String, durable: String) {
        self.live.push(LlmMessage::tool_result(call_id, live));
        self.durable.push(LlmMessage::tool_result(call_id, durable));
    }
}

/// provider 返回的调用 ID 必须非空且不重复，否则工具结果无法与调用配对。
pub(super) fn validate_call_ids(calls: &[ToolCall]) -> Result<()> {
    let mut ids = HashSet::new();
    for call in calls {
        if call.id.trim().is_empty() {
            return Err(anyhow!("Provider 返回了空工具调用 ID"));
        }
        if !ids.insert(call.id.as_str()) {
            return Err(anyhow!("Provider 返回了重复工具调用 ID: {}", call.id));
        }
    }
    Ok(())
}

/// 依次执行一批调用。会切换角色的工具成功后，本批剩余调用不再执行，
/// 只回一条未执行说明以保持调用与结果成对。
pub(super) async fn execute_batch(
    env: &BatchEnv<'_>,
    tools: RoundTools,
    text: String,
    calls: Vec<ToolCall>,
) -> Result<BatchOutcome> {
    let executor = ToolExecutor::new(env.registry);
    let context = ToolContext::new(tools.allowed)
        .with_base_allowed(tools.base_allowed)
        .with_role_name(env.role_name.clone())
        .with_app(env.app.clone())
        .with_memory_session(env.recall.clone());
    let mut outcome = BatchOutcome::new(text, &calls);

    for call in calls {
        if outcome.role_switched {
            outcome.push_result(
                &call.id,
                SKIPPED_AFTER_ROLE_SWITCH.into(),
                SKIPPED_AFTER_ROLE_SWITCH.into(),
            );
            continue;
        }
        ensure_session_current(env.app, env.recall).await?;
        let name = call.function.name.as_str();
        let arguments = call.function.arguments.as_str();
        tracing::info!(tool = name, call_id = call.id, "执行聊天工具");

        if context.base_allowed.contains(name) && !context.allowed_tools.contains(name) {
            tracing::info!(
                tool = name,
                "本轮没有下发这个工具（模型凭记忆直接调用），已重新激活"
            );
            env.tool_rag.touch(
                env.role_name.as_deref(),
                std::slice::from_ref(&call.function.name),
            );
        }
        emit_tool_activity_event(env.app, &call.id, name, arguments, "started", None);
        let result = executor.execute(name, arguments, &context).await;
        let tool = env.registry.get(name);
        let switches_role = tool.as_ref().is_some_and(|tool| tool.switches_role());
        // 切换角色的工具会主动改变会话，执行后的校验留给切换后的上下文重建。
        if !switches_role {
            ensure_session_current(env.app, env.recall).await?;
        }
        let ok = tool_result_ok(&result);
        emit_tool_call_event(env.app, &call.id, name, arguments, &result, ok);
        emit_tool_activity_event(env.app, &call.id, name, arguments, "finished", Some(ok));
        if switches_role && ok {
            outcome.role_switched = true;
        }

        let (content, image) = split_tool_image(&result);
        let durable = tool
            .as_ref()
            .and_then(|tool| tool.transient_result())
            .map_or_else(|| content.clone(), str::to_string);
        outcome.push_result(&call.id, content, durable);
        if let Some((hint, data_url)) = image {
            outcome
                .images
                .push(LlmMessage::user_with_image(hint, data_url));
        }
    }
    Ok(outcome)
}

/// 把工具结果里的图片摘出来。
///
/// 约定：`{"image": {"data_url": "data:image/…", "hint": "说明"}}`。返回
/// `(落进长期记忆的文本, 要附给模型的那一条)`。图必须从文本里摘掉——base64 写进记忆
/// 既白占上下文，下一轮还会被重新发一遍；它只属于本轮请求。
fn split_tool_image(result: &str) -> (String, Option<(String, String)>) {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(result) else {
        return (result.to_string(), None);
    };
    let Some(object) = value.as_object_mut() else {
        return (result.to_string(), None);
    };
    let Some(serde_json::Value::Object(image)) = object.remove("image") else {
        return (result.to_string(), None);
    };
    let Some(data_url) = image
        .get("data_url")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
    else {
        return (value.to_string(), None);
    };
    if data_url.len() > MAX_TOOL_IMAGE_CHARS {
        tracing::warn!(chars = data_url.len(), "工具附带的图片过大，已丢弃");
        return (value.to_string(), None);
    }
    let hint = image
        .get("hint")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(TOOL_IMAGE_HINT)
        .to_string();
    (value.to_string(), Some((hint, data_url)))
}
