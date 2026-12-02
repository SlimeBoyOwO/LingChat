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

use crate::ai_service::llm::{ChunkStream, LlmChunk, LlmClient, LlmSlot, slot_snapshot};
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::DirectorAgentEvent;
use super::event_tools::{DIRECTOR_EVENT_TOOLS, execute_event, is_environment_event};
use super::playback::StageLease;

pub const MAX_TOOL_ROUNDS: usize = 8;
pub const MAX_CALLS_PER_ROUND: usize = 6;

/// 收尾轮要求模型只输出正文，不再调工具。
const FINAL_ROUND_NOTE: &str =
    "工具轮数已用满。请停止调用工具，直接基于已有结果用正文作答；还有没做完的事就说明一下。";

fn failed_result(code: &str, message: &str) -> String {
    serde_json::json!({ "ok": false, "delivered": false, "error": { "code": code, "message": message } }).to_string()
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
    /// 本轮消息按模型轮次保存，正文不会在最终答复里重复落库。
    pub messages: Vec<(LlmMessage, Option<String>)>,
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

    let mut definitions = if request.tools_enabled {
        request.registry.definitions()
    } else {
        Vec::new()
    };
    if !super::event_tools::gate_allows(&request.app).await {
        definitions.retain(|definition| {
            definition
                .function
                .name
                .strip_prefix("director_")
                .is_some_and(is_environment_event)
        });
    }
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
        let round_definitions = if final_round {
            Vec::new()
        } else {
            definitions.clone()
        };

        let response = ask(&client, &messages, &round_definitions, &request).await;
        outcome.content.push_str(&response.content);
        outcome.error = response.error.clone();
        let calls = response.calls.clone();
        let mut assistant = LlmMessage::assistant(response.content);
        assistant.tool_calls = (!calls.is_empty()).then(|| calls.clone());
        if !assistant.content.is_empty() || !response.reasoning.is_empty() || !calls.is_empty() {
            messages.push(assistant.clone());
            outcome.messages.push((
                assistant,
                (!response.reasoning.is_empty()).then_some(response.reasoning),
            ));
        }
        if calls.is_empty() {
            outcome.cancelled = request.cancel.is_cancelled();
            break;
        }

        let mut stage = None;
        let mut outputs = Vec::new();
        for (index, call) in calls.iter().enumerate() {
            let output = if outcome.error.is_some() {
                failed_result("incomplete_response", "响应或前序执行失败，本次调用未执行")
            } else {
                execute_one(
                    &request,
                    &executor,
                    &context,
                    call,
                    index,
                    final_round,
                    &mut stage,
                )
                .await
            };
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&output)
                && matches!(
                    value.pointer("/error/code").and_then(|v| v.as_str()),
                    Some("execution_uncertain" | "timeout" | "playback_failed")
                )
            {
                outcome.error = Some(error_of(&output));
            }
            outputs.push(output);
        }
        let playback = match stage {
            Some(stage) => stage.finish(&request.cancel).await,
            None => Ok(()),
        };
        if let Err(error) = &playback {
            outcome.error = Some(error.clone());
        }
        for (call, output) in calls.iter().zip(outputs) {
            let output = with_playback_result(output, &playback, request.cancel.is_cancelled());
            emit_tool_result(&request, call, &output);
            messages.push(LlmMessage::tool_result(call.id.clone(), output.clone()));
            outcome
                .messages
                .push((LlmMessage::tool_result(call.id.clone(), output), None));
        }

        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        if final_round || outcome.error.is_some() {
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
    stage: &mut Option<StageLease>,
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
        if name
            .strip_prefix("director_")
            .is_some_and(is_environment_event)
        {
            return execute_environment(request, call, stage.as_ref()).await;
        }
        if DIRECTOR_EVENT_TOOLS.contains(&short.as_str()) && stage.is_none() {
            match StageLease::acquire(&request.app, &request.cancel).await {
                Ok(lease) => *stage = Some(lease),
                Err(error) => return failed_result("stage_unavailable", &error),
            }
        }
        executor
            .execute(&name, &call.function.arguments, context)
            .await
    };

    output
}

async fn execute_environment(
    request: &RunRequest,
    call: &ToolCall,
    stage: Option<&StageLease>,
) -> String {
    let arguments = match serde_json::from_str(&call.function.arguments) {
        Ok(arguments) => arguments,
        Err(error) => return failed_result("invalid_arguments", &error.to_string()),
    };
    let own_stage = if stage.is_none() {
        match StageLease::acquire_environment(&request.app, &request.cancel).await {
            Ok(lease) => Some(lease),
            Err(error) => return failed_result("stage_unavailable", &error),
        }
    } else {
        None
    };
    let lease = stage.or(own_stage.as_ref()).unwrap();
    let event = call.function.name.trim_start_matches("director_");
    let execution = execute_event(
        event,
        &arguments,
        &request.app,
        request.tools_enabled,
        Some(&request.cancel),
        Some(lease.id()),
    );
    let output = match tokio::time::timeout(std::time::Duration::from_secs(60), execution).await {
        Ok(Ok(value)) => value.to_string(),
        Ok(Err(error)) => failed_result("invalid_arguments", &error.to_string()),
        Err(_) => serde_json::json!({
            "ok": false, "delivered": null,
            "error": { "code": "execution_uncertain", "message": "环境更新超时，请勿重复投放" },
        })
        .to_string(),
    };
    match own_stage {
        Some(lease) => {
            let playback = lease.finish(&request.cancel).await;
            with_playback_result(output, &playback, request.cancel.is_cancelled())
        },
        None => output,
    }
}

fn with_playback_result(output: String, playback: &Result<(), String>, cancelled: bool) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&output) else {
        return output;
    };
    if value.get("delivered").and_then(|v| v.as_bool()) == Some(true)
        && value.get("played").is_none()
    {
        value["played"] = serde_json::json!(playback.is_ok() && !cancelled);
        value["playback_cancelled"] = serde_json::json!(cancelled);
        if let Err(error) = playback {
            value["ok"] = serde_json::json!(false);
            value["error"] = serde_json::json!({ "code": "playback_failed", "message": error });
        }
    }
    value.to_string()
}

fn emit_tool_result(request: &RunRequest, call: &ToolCall, output: &str) {
    let ok = serde_json::from_str::<serde_json::Value>(output)
        .ok()
        .and_then(|v| v.get("ok").and_then(|o| o.as_bool()))
        .unwrap_or(false);
    let _ = request.channel.send(DirectorAgentEvent::ToolResult {
        call_id: call.id.clone(),
        tool: call
            .function
            .name
            .trim_start_matches("director_")
            .to_string(),
        ok,
        output: output.to_string(),
        error: (!ok).then(|| error_of(&output)),
    });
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

#[derive(Default)]
struct ModelReply {
    content: String,
    reasoning: String,
    calls: Vec<ToolCall>,
    error: Option<String>,
}

async fn ask(
    client: &LlmClient,
    messages: &[LlmMessage],
    definitions: &[ToolDefinition],
    request: &RunRequest,
) -> ModelReply {
    // 接收流由 consume 处理取消，建立连接和非流式请求也可取消。
    if definitions.is_empty() || client.supports_streaming_tools() {
        let stream = tokio::select! {
            biased;
            _ = request.cancel.cancelled() => return ModelReply::default(),
            stream = async {
                if definitions.is_empty() { client.complete_stream(messages).await }
                else { client.complete_stream_with_tools(messages, definitions, Some("auto")).await }
            } => stream,
        };
        return match stream {
            Ok(stream) => consume(stream, &request.cancel, &request.channel).await,
            Err(e) => ModelReply {
                error: Some(format!("导演请求失败：{e}")),
                ..Default::default()
            },
        };
    }
    tokio::select! {
        biased;
        _ = request.cancel.cancelled() => ModelReply::default(),
        response = client.complete_with_tools(messages, definitions, Some("auto")) => match response {
            Ok(response) => {
                let content = response.content.unwrap_or_default();
                let _ = request.channel.send(DirectorAgentEvent::MessageDelta { content: content.clone() });
                ModelReply { content, calls: response.tool_calls.unwrap_or_default(), ..Default::default() }
            },
            Err(e) => ModelReply { error: Some(format!("导演请求失败：{e}")), ..Default::default() },
        },
    }
}

async fn consume(
    mut stream: ChunkStream,
    cancel: &CancellationToken,
    channel: &Channel<DirectorAgentEvent>,
) -> ModelReply {
    let mut reply = ModelReply::default();
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            chunk = stream.next() => match chunk {
                None => break,
                Some(Err(e)) => { reply.error = Some(e.to_string()); break; },
                Some(Ok(chunk)) => match chunk {
                    LlmChunk::Content(text) => {
                        reply.content.push_str(&text);
                        let _ = channel.send(DirectorAgentEvent::MessageDelta { content: text });
                    },
                    LlmChunk::Reasoning(text) => {
                        reply.reasoning.push_str(&text);
                        let _ = channel.send(DirectorAgentEvent::Reasoning { content: text });
                    },
                    LlmChunk::ToolCalls(found) => reply.calls.extend(found),
                    LlmChunk::ToolCallProgress { .. } | LlmChunk::StreamEnd { .. } => {},
                },
            },
        }
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;

    #[test]
    fn 独立环境回执不被同轮其他事件的结果覆盖() {
        let output = serde_json::json!({"ok": true, "delivered": true}).to_string();
        let finished = with_playback_result(output.clone(), &Ok(()), false);
        let result: serde_json::Value = serde_json::from_str(&with_playback_result(
            finished,
            &Err("后续旁白播放失败".into()),
            true,
        ))
        .unwrap();
        assert_eq!(result["played"], true);
        assert_eq!(result["ok"], true);

        let failed = with_playback_result(output, &Err("环境更新未确认".into()), false);
        let result: serde_json::Value =
            serde_json::from_str(&with_playback_result(failed, &Ok(()), false)).unwrap();
        assert_eq!(result["played"], false);
        assert_eq!(result["error"]["code"], "playback_failed");
    }

    #[tokio::test]
    async fn 流中断保留正文和完整工具调用() {
        let call = ToolCall {
            id: "call-1".into(),
            type_: "function".into(),
            function: crate::ai_service::types::FunctionCall {
                name: "director_narration".into(),
                arguments: "{}".into(),
            },
        };
        let stream: ChunkStream = Box::pin(stream::iter(vec![
            Ok(LlmChunk::Content("已生成的内容".into())),
            Ok(LlmChunk::ToolCalls(vec![call])),
            Err(anyhow::anyhow!("连接中断")),
        ]));
        let reply = consume(stream, &CancellationToken::new(), &Channel::new(|_| Ok(()))).await;
        assert_eq!(reply.content, "已生成的内容");
        assert_eq!(reply.calls.len(), 1);
        assert_eq!(reply.error.as_deref(), Some("连接中断"));
    }

    #[tokio::test]
    async fn 停止能够中断等待下一片段且保留正文() {
        let cancel = CancellationToken::new();
        let trigger = cancel.clone();
        let channel = Channel::new(move |_| {
            trigger.cancel();
            Ok(())
        });
        let stream: ChunkStream = Box::pin(
            stream::iter(vec![Ok(LlmChunk::Content("半截回复".into()))]).chain(stream::pending()),
        );
        let reply = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            consume(stream, &cancel, &channel),
        )
        .await
        .unwrap();
        assert_eq!(reply.content, "半截回复");
        assert!(reply.error.is_none());
    }
}
