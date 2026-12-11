//! 导演对话与工具调用。

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{ChunkStream, LlmChunk, LlmClient, LlmSlot, slot_snapshot};
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::DirectorAgentEvent;
use super::event_tools::{
    DIRECTOR_EVENT_TOOLS, event_definition, execute_event, is_environment_event, precheck,
};
use super::playback::{STAGE_BUSY, StageLease};

pub const MAX_CALLS_PER_ROUND: usize = 8;
const MAX_STAGE_ACTIONS: usize = 8;

fn failed_result(code: &str, message: &str) -> String {
    serde_json::json!({ "ok": false, "delivered": false, "error": { "code": code, "message": message } }).to_string()
}

pub struct RunRequest {
    pub app: AppHandle,
    pub registry: Arc<ToolRegistry>,
    pub channel: Channel<DirectorAgentEvent>,
    pub messages: Vec<LlmMessage>,
    pub request_id: String,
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

/// 执行一个导演请求，工具结果按顺序回传。
pub async fn run(llm: &LlmSlot, mut request: RunRequest) -> RunOutcome {
    let mut outcome = RunOutcome::default();
    let Some(client) = slot_snapshot(llm).await else {
        outcome.error = Some("导演没有可用的对话模型".to_string());
        return outcome;
    };

    let definitions = if request.tools_enabled {
        let mut definitions = request.registry.definitions();
        definitions.extend(DIRECTOR_EVENT_TOOLS.into_iter()
            .filter(|key| is_environment_event(key) || *key == "background_narration")
            .map(event_definition));
        let variants = DIRECTOR_EVENT_TOOLS.map(|key| {
            let definition = event_definition(key).function;
            let mut schema = definition.parameters;
            schema["description"] = json!(definition.description);
            schema["properties"]["type"] = json!({"type":"string","enum":[key]});
            schema["required"].as_array_mut().unwrap().push(json!("type"));
            schema
        });
        definitions.push(ToolDefinition::new(
            "director_play_events",
            "提交这一场完整的线性事件，按数组顺序播完。",
            json!({"type":"object","additionalProperties":false,"required":["events"],
                "properties":{"events":{"type":"array","minItems":1,"maxItems":MAX_STAGE_ACTIONS,
                    "items":{"oneOf":variants}}}}),
        ));
        let gs = crate::ai_service::tools::game_status_handle(&request.app).await;
        if matches!(gs.lock().await.director_schedule, super::schedule::Schedule::SelfScheduled { .. }) {
            definitions.push(event_definition("schedule_next"));
        }
        definitions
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

    let mut scene_submitted = false;
    let mut remaining = MAX_STAGE_ACTIONS;
    loop {
        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        let response = ask(&client, &messages, &definitions, &request).await;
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
                    &mut scene_submitted,
                    &mut remaining,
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
        for (call, output) in calls.iter().zip(outputs) {
            let mut result = serde_json::from_str::<Value>(&output).unwrap_or(Value::Null);
            let output = if let Some(fields) = result.as_object_mut() {
                fields.insert("request_id".into(), json!(request.request_id));
                result.to_string()
            } else { output };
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
        if outcome.error.is_some() {
            break;
        }
    }

    outcome
}

async fn execute_one(
    request: &RunRequest,
    executor: &ToolExecutor<'_>,
    context: &ToolContext,
    call: &ToolCall,
    index: usize,
    scene_submitted: &mut bool,
    remaining: &mut usize,
) -> String {
    let name = call.function.name.clone();
    let short = name.strip_prefix("director_").unwrap_or_default();
    let _ = request.channel.send(DirectorAgentEvent::ToolCall {
        call_id: call.id.clone(),
        tool: short.to_string(),
        args: serde_json::from_str(&call.function.arguments).unwrap_or(serde_json::Value::Null),
    });

    let output = if request.cancel.is_cancelled() {
        failed_result("cancelled", "已取消，未执行")
    } else if index >= MAX_CALLS_PER_ROUND {
        failed_result("call_limit", "本轮调用数超过上限，未执行")
    } else if !request.tools_enabled {
        failed_result(
            "gate_closed",
            "当前正在运行固定剧本，导演不能改动舞台；等回到自由对话再试",
        )
    } else {
        if !context.allowed_tools.contains(&name) {
            return failed_result("invalid_arguments", "未知或当前不可用的导演工具");
        }
        if short == "play_events" {
            return play_events(request, call, scene_submitted, remaining).await;
        }
        if is_environment_event(short) || short == "background_narration" {
            if *remaining == 0 {
                return failed_result("action_limit", "本次现场操作已达上限");
            }
            *remaining -= 1;
        }
        if is_environment_event(short) {
            return execute_environment(request, call).await;
        }
        if (short == "background_narration" || short == "schedule_next") && context.allowed_tools.contains(&name) {
            if !super::event_tools::gate_allows(&request.app).await {
                return failed_result("gate_closed", "仅自由聊天允许导演执行");
            }
            let args = serde_json::from_str(&call.function.arguments).unwrap_or_default();
            let result = super::chat_events::execute_immediate(short, &args, &request.app, &request.request_id).await;
            if short == "schedule_next" && result.is_ok() {
                let _ = request.app.emit_to("main", "director:schedule-changed", ());
            }
            return match result {
                Ok(value) => value.to_string(),
                Err(crate::ai_service::tools::executor::ToolError::InvalidArguments(message)) => failed_result("invalid_arguments", &message),
                Err(error) => failed_result("execution_uncertain", &error.to_string()),
            };
        }
        executor
            .execute(&name, &call.function.arguments, context)
            .await
    };

    output
}

async fn wait_for_boundary(request: &RunRequest) -> Result<(), String> {
    let state = request.app.state::<crate::AppState>();
    let Some(core) = state.god_agent.as_ref() else { return Ok(()); };
    let mut units = core.director.unit.subscribe();
    let Some(active) = units.borrow_and_update().clone().filter(|unit| !unit.at_boundary) else {
        return Ok(());
    };
    let _ = request.channel.send(DirectorAgentEvent::Status { content: "已排队，等待当前聊天单元结束".into() });
    let ready = tokio::select! {
        _ = request.cancel.cancelled() => false,
        ready = units.wait_for(|unit| unit.as_ref().is_none_or(|unit| unit.id != active.id || unit.at_boundary || unit.cancelled)) => {
            ready.is_ok_and(|unit| unit.as_ref().is_some_and(|unit| unit.id == active.id && unit.at_boundary && !unit.cancelled))
        }
    };
    if !ready {
        request.cancel.cancel();
        return Err(failed_result("cancelled", "聊天单元已取消或切换"));
    }
    let _ = request.channel.send(DirectorAgentEvent::Status { content: "正在执行已排队的事件".into() });
    Ok(())
}

async fn execute_environment(request: &RunRequest, call: &ToolCall) -> String {
    let lease = match StageLease::acquire_environment(&request.app, &request.cancel).await {
        Ok(lease) => lease,
        Err(error) => return failed_result("stage_unavailable", &error),
    };
    let args = serde_json::from_str(&call.function.arguments).unwrap_or(Value::Null);
    let event = call.function.name.trim_start_matches("director_");
    let output = execute_stage_event(request, event, &args, &lease).await;
    let playback = lease.finish(&request.cancel, 0).await;
    with_playback_result(output.to_string(), &playback, request.cancel.is_cancelled())
}

async fn play_events(request: &RunRequest, call: &ToolCall, submitted: &mut bool, remaining: &mut usize) -> String {
    if *submitted {
        return failed_result("scene_already_submitted", "这次导演请求已提交过一组事件");
    }
    let args = serde_json::from_str::<Value>(&call.function.arguments).unwrap_or(Value::Null);
    let Some(events) = args["events"].as_array().filter(|events| (1..=MAX_STAGE_ACTIONS).contains(&events.len())) else {
        return failed_result("invalid_arguments", "请提交 1 到 8 个事件");
    };
    if events.len() > *remaining {
        return failed_result("action_limit", "数组和即时事件合计超过本次现场操作上限");
    }
    let mut prepared = Vec::with_capacity(events.len());
    let mut choices_seen = false;
    for (index, event) in events.iter().enumerate() {
        let Some(mut fields) = event.as_object().cloned() else {
            return failed_result("invalid_arguments", "每个事件必须是对象");
        };
        let kind = fields.remove("type").and_then(|value| value.as_str().map(str::to_owned));
        let Some(kind) = kind.filter(|kind| DIRECTOR_EVENT_TOOLS.contains(&kind.as_str())) else {
            return failed_result("invalid_arguments", "未知事件类型");
        };
        if kind == "choices" && std::mem::replace(&mut choices_seen, true) {
            return failed_result("invalid_arguments", "一组事件只允许一次选项");
        }
        let args = Value::Object(fields);
        if let Err(error) = precheck(&kind, &args, &request.app).await {
            return failed_result("invalid_arguments", &format!("第 {} 个事件：{error}", index + 1));
        }
        prepared.push((kind, args));
    }
    let mut waiting_since = None;
    let mut lease = loop {
        if let Err(output) = wait_for_boundary(request).await {
            return output;
        }
        match StageLease::acquire(&request.app, &request.cancel, &request.request_id).await {
            Ok(lease) => break lease,
            Err(error) if error == STAGE_BUSY => {
                let since = waiting_since.get_or_insert_with(|| {
                    let _ = request.channel.send(DirectorAgentEvent::Status { content: "已排队，等待当前对话播放结束".into() });
                    tokio::time::Instant::now()
                });
                if since.elapsed() >= Duration::from_secs(600) {
                    return failed_result("stage_unavailable", "等待当前对话结束超时，事件未投递");
                }
                tokio::select! {
                    _ = request.cancel.cancelled() => return failed_result("cancelled", "已取消，事件未投递"),
                    _ = tokio::time::sleep(Duration::from_millis(350)) => {}
                }
            }
            Err(error) => return failed_result("stage_unavailable", &error),
        }
    };
    if waiting_since.is_some() {
        let _ = request.channel.send(DirectorAgentEvent::Status { content: "正在执行已排队的事件".into() });
    }
    *submitted = true;
    *remaining -= prepared.len();
    let mut results = Vec::with_capacity(prepared.len());
    let mut playback = Ok(());
    let mut failed = false;
    let mut choice_answered = false;
    for (index, (kind, args)) in prepared.iter().enumerate() {
        let result = if kind == "background_narration" {
            super::chat_events::execute_immediate(kind, args, &request.app, &request.request_id).await
                .unwrap_or_else(|error| json!({"ok":false,"error":error.to_string()}))
        } else {
            execute_stage_event(request, kind, args, &lease).await
        };
        failed = result["ok"] != true;
        results.push(result);
        playback = lease.finish(&request.cancel, index + 1).await;
        if failed || playback.is_err() || request.cancel.is_cancelled() {
            break;
        }
        if kind == "choices" && index + 1 < prepared.len() {
            playback = lease.wait_for_choice(&request.cancel).await;
            if playback.is_err() {
                break;
            }
            choice_answered = true;
        }
    }
    let cancelled = request.cancel.is_cancelled();
    let ok = !failed && !cancelled && playback.is_ok();
    if ok {
        lease.complete(choice_answered);
        json!({"ok":true,"played":true,"events":results}).to_string()
    } else {
        json!({"ok":false,"events":results,"error":{"code":"playback_failed",
            "message":playback.err().unwrap_or_else(|| "事件已中止，后续未执行".into())}}).to_string()
    }
}

async fn execute_stage_event(request: &RunRequest, event: &str, args: &Value, lease: &StageLease) -> Value {
    match execute_event(event, args, &request.app, request.tools_enabled, Some(&request.cancel), Some(lease.id())).await {
        Ok(value) => value,
        Err(error) => json!({"ok":false,"event":event,"error":error.to_string()}),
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
