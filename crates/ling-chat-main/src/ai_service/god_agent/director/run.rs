//! 导演请求执行。先组装工具定义，再循环请求模型并逐项提交动作；
//! 即时动作直接生效，需要播放的事件逐步等待主窗口确认。

use std::collections::HashSet;
use std::sync::Arc;

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::AppHandle;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{ChunkStream, LlmChunk, LlmClient};
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::DirectorAgentEvent;
use super::event_tools::{
    DIRECTOR_EVENT_TOOLS, event_definition, execute_event, is_environment_event, precheck,
};
use super::playback::Playback;

pub const MAX_CALLS_PER_ROUND: usize = 8;
const MAX_STAGE_ACTIONS: usize = 8;
const SCHEDULE_NEXT: &str = "director_schedule_next";

fn failed_result(code: &str, message: &str) -> Value {
    serde_json::json!({ "ok": false, "delivered": false, "error": { "code": code, "message": message } })
}

pub struct RunRequest {
    pub app: AppHandle,
    pub registry: Arc<ToolRegistry>,
    pub channel: Channel<DirectorAgentEvent>,
    pub messages: Vec<LlmMessage>,
    pub request_id: String,
    pub cancel: CancellationToken,
    pub generation: u64,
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
pub async fn run(client: &LlmClient, mut request: RunRequest) -> RunOutcome {
    let mut outcome = RunOutcome::default();
    let mut definitions = {
        let mut definitions = request.registry.definitions();
        let variants = DIRECTOR_EVENT_TOOLS.map(|key| {
            let tool = event_definition(key);
            if is_environment_event(key) || key == "background_narration" {
                definitions.push(tool.clone());
            }
            let definition = tool.function;
            let mut schema = definition.parameters;
            schema["description"] = json!(definition.description);
            schema["properties"]["type"] = json!({"type":"string","enum":[key]});
            schema["required"]
                .as_array_mut()
                .unwrap()
                .push(json!("type"));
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
        if matches!(
            gs.lock().await.director_schedule,
            super::schedule::Schedule::SelfScheduled { .. }
        ) {
            definitions.push(event_definition("schedule_next"));
        }
        definitions
    };
    let executor = ToolExecutor::new(&request.registry);
    let allowed: HashSet<String> = definitions
        .iter()
        .map(|d| d.function.name.clone())
        .collect();
    let mut context = ToolContext::new(allowed).with_app(request.app.clone());
    let mut messages = std::mem::take(&mut request.messages);

    // 现场动作额度按请求累计，纯查询不消耗额度，也不限制工具调用总轮数。
    let mut scheduling_only = false;
    let mut scene_submitted = false;
    let mut remaining = MAX_STAGE_ACTIONS;
    loop {
        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        let response = ask(client, &messages, &definitions, &request, scheduling_only).await;
        outcome.content.push_str(&response.content);
        outcome.error = response.error;
        let calls = response.calls;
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
            if !scheduling_only
                && !outcome.cancelled
                && outcome.error.is_none()
                && context.allowed_tools.contains(SCHEDULE_NEXT)
            {
                // 仅补问一次，收窄可执行工具，避免重复演出。
                scheduling_only = true;
                definitions.retain(|tool| tool.function.name == SCHEDULE_NEXT);
                context.allowed_tools.retain(|name| name == SCHEDULE_NEXT);
                messages.push(LlmMessage::user(
                    "请只调用 director_schedule_next，安排下次唤醒。",
                ));
                continue;
            }
            break;
        }

        // 模型声明的每个工具调用都要配一条结果，前序失败时也要注明后续调用未执行。
        for (index, call) in calls.iter().enumerate() {
            let result = if outcome.error.is_some() {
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
            let ok = result["ok"] == true;
            if ok && call.function.name == SCHEDULE_NEXT {
                context.allowed_tools.remove(SCHEDULE_NEXT);
                definitions.retain(|tool| tool.function.name != SCHEDULE_NEXT);
            }
            let error = (!ok).then(|| {
                result["error"]["message"]
                    .as_str()
                    .unwrap_or("工具执行失败")
                    .to_owned()
            });
            if matches!(
                result["error"]["code"].as_str(),
                Some("execution_uncertain" | "timeout" | "playback_failed")
            ) {
                outcome.error.clone_from(&error);
            }
            let output = result.to_string();
            let _ = request.channel.send(DirectorAgentEvent::ToolResult {
                call_id: call.id.clone(),
                tool: call.function.name.trim_start_matches("director_").into(),
                ok,
                output: output.clone(),
                error,
            });
            let result = LlmMessage::tool_result(call.id.clone(), output);
            messages.push(result.clone());
            outcome.messages.push((result, None));
        }

        if request.cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        if scheduling_only || outcome.error.is_some() {
            break;
        }
    }
    if scheduling_only
        && context.allowed_tools.contains(SCHEDULE_NEXT)
        && !outcome.cancelled
        && outcome.error.is_none()
    {
        outcome.error = Some("导演未设置下次唤醒，保留原倒计时".into());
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
) -> Value {
    let name = &call.function.name;
    let short = name.strip_prefix("director_").unwrap_or_default();
    let args = serde_json::from_str(&call.function.arguments).unwrap_or(Value::Null);
    let _ = request.channel.send(DirectorAgentEvent::ToolCall {
        call_id: call.id.clone(),
        tool: short.into(),
        args: args.clone(),
    });
    if request.cancel.is_cancelled() {
        return failed_result("cancelled", "已取消");
    }
    if index >= MAX_CALLS_PER_ROUND {
        return failed_result("call_limit", "本轮调用数超过上限");
    }
    if !context.allowed_tools.contains(name) {
        return failed_result("invalid_arguments", "未知或当前不可用的导演工具");
    }
    if !super::event_tools::gate_allows(&request.app).await {
        return failed_result("gate_closed", "仅自由聊天可调度演出");
    }
    if short == "play_events" {
        return play_events(request, args, scene_submitted, remaining).await;
    }
    if !is_environment_event(short) && !matches!(short, "background_narration" | "schedule_next") {
        return tokio::select! {
            _ = request.cancel.cancelled() => failed_result("cancelled", "已取消"),
            result = executor.execute(name, &call.function.arguments, context) =>
                serde_json::from_str(&result).unwrap_or_else(|_| failed_result("query_failed", &result)),
        };
    }
    if short != "schedule_next" {
        if *remaining == 0 {
            return failed_result("action_limit", "本次现场操作已达上限");
        }
        *remaining -= 1;
    }
    let prepared = match precheck(short, &args, &request.app).await {
        Ok(data) => data,
        Err(error) => return failed_result("invalid_arguments", &error.to_string()),
    };
    apply_immediate(request, short, &prepared)
        .await
        .unwrap_or_else(|error| failed_result("execution_uncertain", &error.to_string()))
}

/// 独立调用和演出中的即时动作共用此入口，不申请舞台或等待播放回执。
async fn apply_immediate(
    request: &RunRequest,
    kind: &str,
    data: &Value,
) -> Result<Value, crate::ai_service::tools::executor::ToolError> {
    if is_environment_event(kind) {
        execute_event(kind, data, &request.app, &request.cancel).await?;
        Ok(json!({"ok":true,"event":kind,"delivered":true}))
    } else {
        super::chat_events::execute_immediate(kind, data, request).await
    }
}

async fn play_events(
    request: &RunRequest,
    args: Value,
    submitted: &mut bool,
    remaining: &mut usize,
) -> Value {
    if *submitted {
        return failed_result("scene_already_submitted", "本次请求已提交演出");
    }
    if args.as_object().is_none_or(|fields| fields.len() != 1) {
        return failed_result("invalid_arguments", "请仅提供 events 数组");
    }
    let Some(events) = args["events"]
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= *remaining)
    else {
        return failed_result("invalid_arguments", "事件数组不能为空或超过剩余动作额度");
    };
    // 先检查整段再执行，以免选项位置或素材有误时先改了场景。
    let mut prepared = Vec::with_capacity(events.len());
    for (index, event) in events.iter().enumerate() {
        let Some(kind) = event["type"]
            .as_str()
            .filter(|kind| DIRECTOR_EVENT_TOOLS.contains(kind))
        else {
            return failed_result("invalid_arguments", "未知事件类型");
        };
        if kind == "choices" && index + 1 != events.len() {
            return failed_result(
                "invalid_arguments",
                "选项只能放在最后，角色会根据玩家的回答接话",
            );
        }
        let mut fields = event.clone();
        fields.as_object_mut().unwrap().remove("type");
        let data = tokio::select! {
            _ = request.cancel.cancelled() => return failed_result("cancelled", "演出已取消"),
            result = precheck(kind, &fields, &request.app) => result,
        };
        match data {
            Ok(data) => prepared.push((kind, data)),
            Err(error) => {
                return failed_result(
                    "invalid_arguments",
                    &format!("第 {} 个事件：{error}", index + 1),
                );
            },
        }
    }
    *submitted = true;
    *remaining -= prepared.len();
    let mut playback = Playback::new(request);
    let mut results = Vec::new();
    for (index, (kind, args)) in prepared.into_iter().enumerate() {
        let step = index + 1;
        let result = if request.cancel.is_cancelled() {
            Err("已取消".to_owned())
        } else if is_environment_event(kind) || kind == "background_narration" {
            apply_immediate(request, kind, &args)
                .await
                .map_err(|e| e.to_string())
        } else {
            playback
                .play(step, kind, &args)
                .await
                .map(|()| json!({"ok":true,"event":kind,"delivered":true}))
        };
        match result {
            Ok(output) => results.push(output),
            Err(message) => {
                return json!({"ok":false,"events":results,"error":{
                "code":"playback_failed","message":format!("第 {step} 个事件（{kind}）：{message}")}});
            },
        }
    }
    playback.finish();
    json!({"ok":true,"played":true,"events":results})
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
    scheduling_only: bool,
) -> ModelReply {
    // 接收流由 consume 处理取消，建立连接和非流式请求也可取消。
    if !scheduling_only && (definitions.is_empty() || client.supports_streaming_tools()) {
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
    let choice = if scheduling_only { "required" } else { "auto" };
    tokio::select! {
        biased;
        _ = request.cancel.cancelled() => ModelReply::default(),
        response = client.complete_with_tools(messages, definitions, Some(choice)) => match response {
            Ok(response) if scheduling_only => ModelReply {
                calls: response.tool_calls.unwrap_or_default(),
                ..Default::default()
            },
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
