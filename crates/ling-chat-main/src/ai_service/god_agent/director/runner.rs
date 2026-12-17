//! 导演的执行层：流式对话、多轮工具调用、事件推送与工具结果回填。

use std::collections::HashSet;

use futures_util::StreamExt;
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tauri::ipc::Channel;

use crate::ai_service::llm::{LlmChunk, LlmUsage, slot_snapshot};
use crate::ai_service::tools::builtin::stage::DIRECTOR_TOOLS;
use crate::ai_service::tools::events::emit_minimax_web_search_event;
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor, tool_result_ok};
use crate::ai_service::types::{LlmMessage, ToolCall};

use super::DirectorAgentEvent;
use super::core::{DirectorAgent, TurnContext, to_agent_usage};

const MAX_TOOL_ROUNDS: usize = 3;

impl DirectorAgent {
    /// 跑一轮对话。正文边流边推，支持多轮工具调用；结束、停止、出错都把已产出的内容落库。
    pub async fn run_chat(
        &self,
        db: DatabaseConnection,
        app: AppHandle,
        channel: Channel<DirectorAgentEvent>,
        mut request: Vec<LlmMessage>,
        turn: TurnContext,
    ) {
        let Some(llm) = slot_snapshot(&self.llm).await else {
            let _ = channel.send(DirectorAgentEvent::Error {
                message: "导演没有可用的对话模型".to_string(),
            });
            self.finish_turn(&db, &turn, String::new(), String::new(), None)
                .await;
            return;
        };

        let allowed: HashSet<String> = DIRECTOR_TOOLS.iter().map(|name| name.to_string()).collect();
        let tool_defs = if llm.supports_streaming_tools() {
            self.tools.definitions_for_allowed(&allowed)
        } else {
            Vec::new()
        };
        let cancel = turn.cancel.clone();
        let mut tool_rounds = 0usize;

        loop {
            let allow_tools = !tool_defs.is_empty() && tool_rounds < MAX_TOOL_ROUNDS;
            let mut content = String::new();
            let mut reasoning = String::new();
            let mut usage: Option<LlmUsage> = None;
            let mut calls: Vec<ToolCall> = Vec::new();
            let mut error: Option<String> = None;
            let mut cancelled = false;

            let stream_result = if allow_tools {
                llm.complete_stream_with_tools(&request, &tool_defs, None)
                    .await
            } else {
                llm.complete_stream(&request).await
            };

            match stream_result {
                Err(e) => error = Some(format!("导演请求失败：{e}")),
                Ok(mut stream) => loop {
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            cancelled = true;
                            let _ = channel.send(DirectorAgentEvent::Status {
                                content: "已停止生成".to_string(),
                            });
                            break;
                        }
                        chunk = stream.next() => {
                            match chunk {
                                None => break,
                                Some(Err(e)) => {
                                    error = Some(e.to_string());
                                    break;
                                }
                                Some(Ok(chunk)) => match chunk {
                                    LlmChunk::Content(c) => {
                                        content.push_str(&c);
                                        let _ = channel.send(DirectorAgentEvent::MessageDelta { content: c });
                                    }
                                    LlmChunk::Reasoning(r) => {
                                        reasoning.push_str(&r);
                                        let _ = channel.send(DirectorAgentEvent::Reasoning { content: r });
                                    }
                                    LlmChunk::ToolCalls(list) => calls.extend(list),
                                    LlmChunk::ToolCallProgress { .. } => {}
                                    // 服务端搜索不进正文流，转成前端调用提示展示
                                    LlmChunk::MiniMaxWebSearch(search) => {
                                        emit_minimax_web_search_event(&app, &search)
                                    }
                                    LlmChunk::StreamEnd { usage: end, .. } => usage = end,
                                },
                            }
                        }
                    }
                },
            }

            if let Some(message) = error {
                self.finish_turn(&db, &turn, content, reasoning, usage)
                    .await;
                let _ = channel.send(DirectorAgentEvent::Error { message });
                return;
            }

            if cancelled {
                let message_id = self
                    .finish_turn(&db, &turn, content.clone(), reasoning, usage)
                    .await;
                let _ = channel.send(DirectorAgentEvent::Done {
                    final_text: content,
                    message_id,
                });
                return;
            }

            if allow_tools && !calls.is_empty() {
                tool_rounds += 1;
                for (index, call) in calls.iter_mut().enumerate() {
                    if call.id.trim().is_empty() {
                        call.id = format!("call_{tool_rounds}_{index}");
                    }
                }

                let mut assistant_msg = LlmMessage::assistant(content);
                assistant_msg.tool_calls = Some(calls.clone());
                let agent_usage = usage.map(to_agent_usage);
                self.record_message(
                    &db,
                    &turn,
                    &assistant_msg,
                    (!reasoning.is_empty()).then_some(reasoning.as_str()),
                    agent_usage.as_ref(),
                )
                .await;
                request.push(assistant_msg);

                let context = ToolContext::new(allowed.clone())
                    .with_app(app.clone())
                    .with_cancel(cancel.clone());
                let executor = ToolExecutor::new(self.tools.as_ref());

                let mut cancelled_during_tools = cancel.is_cancelled();
                for call in &calls {
                    let call_id = call.id.clone();
                    let tool_name = call.function.name.clone();
                    let arguments =
                        crate::ai_service::types::parse_tool_args(&call.function.arguments);
                    let _ = channel.send(DirectorAgentEvent::ToolCall {
                        call_id: call_id.clone(),
                        tool: tool_name.clone(),
                        args: arguments.clone(),
                    });

                    let (ok, output, error_text) = if cancelled_during_tools {
                        let error = "已取消".to_string();
                        (
                            false,
                            serde_json::json!({ "ok": false, "error": error }).to_string(),
                            Some(error),
                        )
                    } else {
                        let output = executor
                            .execute(&tool_name, &call.function.arguments, &context)
                            .await;
                        let ok = tool_result_ok(&output);
                        let error = (!ok).then(|| tool_error_message(&output));
                        (ok, output, error)
                    };

                    let _ = channel.send(DirectorAgentEvent::ToolResult {
                        call_id: call_id.clone(),
                        tool: tool_name,
                        ok,
                        output: output.clone(),
                        error: error_text,
                    });

                    let tool_msg = LlmMessage::tool_result(call_id, output);
                    self.record_message(&db, &turn, &tool_msg, None, None).await;
                    request.push(tool_msg);
                    if cancel.is_cancelled() {
                        cancelled_during_tools = true;
                    }
                }

                if cancelled_during_tools {
                    self.clear_running().await;
                    let _ = channel.send(DirectorAgentEvent::Status {
                        content: "已停止生成".to_string(),
                    });
                    let _ = channel.send(DirectorAgentEvent::Done {
                        final_text: String::new(),
                        message_id: 0,
                    });
                    return;
                }
                continue;
            }

            let message_id = self
                .finish_turn(&db, &turn, content.clone(), reasoning, usage)
                .await;
            let _ = channel.send(DirectorAgentEvent::Done {
                final_text: content,
                message_id,
            });
            return;
        }
    }
}

/// 工具失败时从执行器错误编码里取可读消息。
fn tool_error_message(output: &str) -> String {
    serde_json::from_str::<serde_json::Value>(output)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/message")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| output.to_string())
}
