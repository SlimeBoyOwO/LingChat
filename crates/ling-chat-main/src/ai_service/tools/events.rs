//! 工具调用相关的前端事件：开始/结束、参数生成进度、调用结果提示。

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::ai_service::message_system::responses::event_names;
use crate::ai_service::tools::executor::tool_result_ok;
use crate::ai_service::types::ToolCall;

/// 向前端广播工具开始/结束事件，call_id 用于正确处理连续或并发调用。
pub(crate) fn emit_tool_activity_event(
    app: &AppHandle,
    call_id: &str,
    tool: &str,
    arguments: &str,
    phase: &str,
    ok: Option<bool>,
) {
    let arguments_detail: String = arguments.chars().take(1000).collect();
    let payload = serde_json::json!({
        "call_id": call_id,
        "tool": tool,
        "phase": phase,
        "ok": ok,
        "arguments": arguments_detail,
    });
    if let Err(error) = app.emit(event_names::AI_TOOL_ACTIVITY, &payload) {
        tracing::warn!("emit ai:tool_activity 失败: {error}");
    }
}

/// 工具调用参数的流式生成进度：驱动前端顶栏「正在写入… N 字」实时提示。
pub(crate) fn emit_tool_call_progress_event(app: &AppHandle, tool: &str, chars: usize) {
    let payload = serde_json::json!({
        "tool": tool,
        "chars": chars,
    });
    if let Err(error) = app.emit(event_names::AI_TOOL_CALL_PROGRESS, &payload) {
        tracing::warn!("emit ai:tool_call_progress 失败: {error}");
    }
}

/// 一轮 LLM 流结束：通知前端清除参数生成进度提示（无载荷）。
pub(crate) fn emit_tool_call_progress_end_event(app: &AppHandle) {
    if let Err(error) = app.emit(event_names::AI_TOOL_CALL_PROGRESS_END, ()) {
        tracing::warn!("emit ai:tool_call_progress_end 失败: {error}");
    }
}

/// 保证参数生成进度在正常结束、流错误和上游取消时都会被清理。
///
/// `async_stream` 在消费方提前丢弃流时不会继续执行循环后的语句，因此清理必须
/// 绑定到 RAII guard，不能只依赖正常路径中的显式事件。
pub(crate) struct ToolCallProgressEndGuard {
    app: AppHandle,
}

impl ToolCallProgressEndGuard {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Drop for ToolCallProgressEndGuard {
    fn drop(&mut self) {
        emit_tool_call_progress_end_event(&self.app);
    }
}

/// 工具执行后向前端广播 `ai:tool_call` 事件（用于调用提示/通知）。
/// `ok` 由调用方按 `executor::tool_result_ok` 判定，失败时从结果里取错误说明。
pub(crate) fn emit_tool_call_event(
    app: &AppHandle,
    call_id: &str,
    tool: &str,
    arguments: &str,
    result: &str,
    ok: bool,
) {
    let mut notice = ToolCallNotice::new(call_id, tool, arguments, result, ok);
    let arguments_detail: String = arguments.chars().take(1000).collect();
    let result_detail: String = result.chars().take(1000).collect();
    notice.arguments = &arguments_detail;
    notice.result = &result_detail;
    notice.emit(app);
}

/// 服务端结果已由适配器按字段限长，保留完整的 JSON 供前端展开。
pub(crate) fn emit_server_tool_result(app: &AppHandle, call: &ToolCall, result: &str) {
    ToolCallNotice::new(
        &call.id,
        &call.function.name,
        &call.function.arguments,
        result,
        tool_result_ok(result),
    )
    .emit(app);
}

#[derive(Clone, Serialize)]
struct ToolCallNotice<'a> {
    call_id: &'a str,
    tool: &'a str,
    arguments: &'a str,
    result: &'a str,
    ok: bool,
    summary: String,
    error: Option<String>,
}

impl<'a> ToolCallNotice<'a> {
    fn new(call_id: &'a str, tool: &'a str, arguments: &'a str, result: &'a str, ok: bool) -> Self {
        let error = if ok {
            None
        } else {
            let parsed = serde_json::from_str::<serde_json::Value>(result).ok();
            parsed
                .as_ref()
                .and_then(|v| v.pointer("/error/message"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| {
                    parsed
                        .as_ref()
                        .and_then(|v| v.get("exit_code"))
                        .and_then(|v| v.as_i64())
                        .map(|code| format!("命令退出码为 {code}"))
                })
        };
        // 参数摘要：优先取 query 字段，否则截断整个参数串。
        let summary = serde_json::from_str::<serde_json::Value>(arguments)
            .ok()
            .and_then(|v| v.get("query").and_then(|q| q.as_str()).map(str::to_string))
            .unwrap_or_else(|| arguments.chars().take(100).collect());
        Self {
            call_id,
            tool,
            arguments,
            result,
            ok,
            summary,
            error,
        }
    }

    fn emit(self, app: &AppHandle) {
        if let Err(e) = app.emit(event_names::AI_TOOL_CALL, self) {
            tracing::warn!("emit ai:tool_call 失败: {e}");
        }
    }
}
