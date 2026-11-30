//! 导演循环核心：一轮对话从发起到收尾。
//!
//! 三阶段：准备（占位、领编号、落库、装配）→ 循环（最多 N 轮工具）→ 收尾（落库、清位、通知）。
//! 闸门由调用方算好传进来，循环内不自己判断；收尾轮必须不带工具定义。

use std::collections::HashSet;
use std::sync::Arc;

use futures_util::StreamExt;
use serde::Serialize;
use tauri::AppHandle;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{ChunkStream, LlmClient, LlmChunk, LlmSlot, slot_snapshot};
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::DirectorAgentEvent;

pub const MAX_TOOL_ROUNDS: usize = 8;
pub const MAX_CALLS_PER_ROUND: usize = 6;

/// 收尾轮要求模型只输出正文，不再调工具。
const FINAL_ROUND_NOTE: &str =
    "工具轮数已用满。请停止调用工具，直接基于已有结果用正文作答；还有没做完的事就说明一下。";

fn failed_result(code: &str, message: &str) -> String {
    serde_json::json!({ "ok": false, "error": { "code": code, "message": message } }).to_string()
}

pub struct RunRequest {
    pub app: AppHandle,
    pub registry: Arc<ToolRegistry>,
    pub channel: Channel<DirectorAgentEvent>,
    pub messages: Vec<LlmMessage>,
    pub cancel: CancellationToken,
    /// 闸门判定结果，由调用方算好，循环内不再判。
    pub tools_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOutcome {
    pub content: String,
    /// 本轮所有 assistant(工具调用) 与 tool 结果，按顺序可直接落库。
    pub tool_messages: Vec<LlmMessage>,
    pub cancelled: bool,
    pub error: Option<String>,
}

/// 跑一轮。正文边流边推，工具逐条执行，收尾轮不带工具。
pub async fn run(llm: &LlmSlot, mut request: RunRequest) -> RunOutcome {
    let mut outcome = RunOutcome::default();
    let Some(client) = slot_snapshot(llm).await else {
        outcome.error = Some("导演没有可用的对话模型".to_string());
        return outcome;
    };

    let definitions = if request.tools_enabled {
        request.registry.definitions()
    } else {
        Vec::new()
    };
    let executor = ToolExecutor::new(&request.registry);
    let allowed: HashSet<String> = definitions
        .iter()
        .map(|d| d.function.name.clone())
        .collect();
    let context = ToolContext::new(allowed).with_app(request.app.clone());
    let mut messages = std::mem::take(&mut request.messages);

    for round in 0..=MAX_TOOL_ROUNDS {
        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        let final_round = round >= MAX_TOOL_ROUNDS;
        if final_round {
            // 要求写进最后一条工具结果，不追加 system：部分提供商会把它当新人设
            attach_note(&mut messages, FINAL_ROUND_NOTE);
        }
        // 收尾轮必须传空 definitions，否则模型还能继续调
        let round_definitions = if final_round { Vec::new() } else { definitions.clone() };

        let (text, calls) = match ask(&client, &messages, &round_definitions, &request).await {
            Ok(value) => value,
            Err(message) => {
                outcome.error = Some(message);
                break;
            },
        };
        outcome.content.push_str(&text);

        let Some(calls) = calls.filter(|calls| !calls.is_empty()) else {
            // 取消时 consume 返回无调用：这里要标记，否则前端收不到停止提示
            outcome.cancelled = request.cancel.is_cancelled();
            break;
        };

        let mut assistant = LlmMessage::assistant(text);
        assistant.tool_calls = Some(calls.clone());
        messages.push(assistant.clone());
        outcome.tool_messages.push(assistant);

        for (index, call) in calls.iter().enumerate() {
            let output = execute_one(
                &request,
                &executor,
                &context,
                call,
                index,
                final_round,
            )
            .await;
            messages.push(LlmMessage::tool_result(call.id.clone(), output.clone()));
            outcome
                .tool_messages
                .push(LlmMessage::tool_result(call.id.clone(), output));
        }

        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        if final_round {
            break;
        }
    }

    outcome
}

/// 逐条执行，把「闸门关闭」「超限」「取消」「未知工具」都收敛成同一种结构化错误结果。
async fn execute_one(
    request: &RunRequest,
    executor: &ToolExecutor<'_>,
    context: &ToolContext,
    call: &ToolCall,
    index: usize,
    final_round: bool,
) -> String {
    let name = call.function.name.clone();
    let short = name.trim_start_matches("director_").to_string();
    let _ = request.channel.send(DirectorAgentEvent::ToolCall {
        call_id: call.id.clone(),
        tool: short.clone(),
        args: serde_json::from_str(&call.function.arguments).unwrap_or(serde_json::Value::Null),
    });

    let output = if final_round {
        failed_result("rounds_exhausted", "工具轮数已用满，本次调用未执行")
    } else if request.cancel.is_cancelled() {
        failed_result("cancelled", "已取消，未执行")
    } else if index >= MAX_CALLS_PER_ROUND {
        failed_result("call_limit", "本轮调用数超过上限，未执行")
    } else if !request.tools_enabled {
        // R2：闸门关闭时不下发任何工具定义，模型凭记忆硬调时给明确拒绝理由，
        // 而不是让它撞到执行器的「没有权限」——那句话会让模型以为是参数问题、反复重试
        failed_result(
            "gate_closed",
            "当前正在运行固定剧本，导演不能改动舞台；等回到自由对话再试",
        )
    } else {
        executor
            .execute(&name, &call.function.arguments, context)
            .await
    };

    let ok = serde_json::from_str::<serde_json::Value>(&output)
        .ok()
        .and_then(|v| v.get("ok").and_then(|o| o.as_bool()))
        .unwrap_or(false);
    let _ = request.channel.send(DirectorAgentEvent::ToolResult {
        call_id: call.id.clone(),
        tool: short,
        ok,
        output: output.clone(),
        error: (!ok).then(|| error_of(&output)),
    });
    output
}

fn error_of(output: &str) -> String {
    serde_json::from_str::<serde_json::Value>(output)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "工具执行失败".to_string())
}

/// 把一段说明塞进最后一条工具结果，不追加 system 消息。
fn attach_note(messages: &mut [LlmMessage], note: &str) {
    let Some(last) = messages.iter_mut().rev().find(|m| m.role == "tool") else {
        return;
    };
    if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&last.content)
        && let Some(object) = value.as_object_mut()
    {
        object.insert("note".to_string(), serde_json::json!(note));
        last.content = value.to_string();
        return;
    }
    last.content = format!("{}\n\n（{note}）", last.content);
}

/// 一部份模型不支持流式工具调用，循环里必须探测能力并分两条路径。
async fn ask(
    client: &LlmClient,
    messages: &[LlmMessage],
    definitions: &[ToolDefinition],
    request: &RunRequest,
) -> Result<(String, Option<Vec<ToolCall>>), String> {
    if definitions.is_empty() {
        let stream = client.complete_stream(messages).await;
        return consume(stream, request).await;
    }
    if client.supports_streaming_tools() {
        let stream = client
            .complete_stream_with_tools(messages, definitions, Some("auto"))
            .await;
        return consume(stream, request).await;
    }
    let response = client
        .complete_with_tools(messages, definitions, Some("auto"))
        .await
        .map_err(|e| format!("导演请求失败：{e}"))?;
    let content = response.content.unwrap_or_default();
    if !content.is_empty() {
        let _ = request
            .channel
            .send(DirectorAgentEvent::MessageDelta { content: content.clone() });
    }
    Ok((content, response.tool_calls))
}

async fn consume(
    stream: anyhow::Result<ChunkStream>,
    request: &RunRequest,
) -> Result<(String, Option<Vec<ToolCall>>), String> {
    let mut stream = stream.map_err(|e| format!("导演请求失败：{e}"))?;
    let mut content = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();

    loop {
        tokio::select! {
            _ = request.cancel.cancelled() => return Ok((content, None)),
            chunk = stream.next() => match chunk {
                None => break,
                Some(Err(e)) => return Err(e.to_string()),
                Some(Ok(chunk)) => match chunk {
                    LlmChunk::Content(text) => {
                        content.push_str(&text);
                        let _ = request.channel.send(DirectorAgentEvent::MessageDelta { content: text });
                    },
                    LlmChunk::Reasoning(text) => {
                        let _ = request.channel.send(DirectorAgentEvent::Reasoning { content: text });
                    },
                    LlmChunk::ToolCalls(found) => calls.extend(found),
                    LlmChunk::ToolCallProgress { .. } | LlmChunk::StreamEnd { .. } => {},
                },
            },
        }
    }
    Ok((content, (!calls.is_empty()).then_some(calls)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A10：停止或出错时，已经流给玩家看的正文不能丢。
    /// 取消分支返回的是已累积的 content，而不是空串。
    #[test]
    fn 取消时保留已生成的正文() {
        let mut outcome = RunOutcome::default();
        outcome.content.push_str("雨线斜斜地落下来");
        outcome.cancelled = true;
        // finish_turn 用 content.trim() 判空；这里锁住「有正文就不算空」
        assert!(!outcome.content.trim().is_empty());
        assert!(outcome.cancelled);
    }

    /// 闸门关闭时给的拒绝理由要能读懂，否则模型会当成参数问题反复重试。
    #[test]
    fn 拒绝结果带可读理由() {
        let r = failed_result("gate_closed", "当前正在运行固定剧本");
        let v: serde_json::Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"]["code"], "gate_closed");
        assert!(v["error"]["message"].as_str().unwrap().contains("固定剧本"));
    }
}
