//! 导演的执行层：把导演会话接到通用工具循环上，负责事件推送与消息落库。

use std::collections::HashSet;

use anyhow::Result;
use async_trait::async_trait;
use futures_util::StreamExt;
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{LlmChunk, slot_snapshot};
use crate::ai_service::tools::builtin::stage::DIRECTOR_TOOLS;
use crate::ai_service::tools::events::emit_server_tool_result;
use crate::ai_service::tools::executor::{ToolContext, ToolExecutor, tool_result_ok};
use crate::ai_service::tools::tool_loop::core::{
    RoundAction, RoundOutput, RoundTools, ToolLoopDriver, ToolLoopEvent, ToolLoopOptions,
    ToolLoopPhase, ToolLoopTermination, run_tool_loop,
};
use crate::ai_service::tools::tool_loop::history;
use crate::ai_service::types::{LlmMessage, ToolCall, ToolDefinition};

use super::DirectorAgentEvent;
use super::core::{DirectorAgent, TurnContext, to_agent_usage};

/// 导演接入通用工具循环：固定舞台工具集、逐步执行并落库、通过 Channel 推送过程。
struct DirectorToolLoopDriver<'a> {
    agent: &'a DirectorAgent,
    db: &'a DatabaseConnection,
    app: AppHandle,
    channel: &'a Channel<DirectorAgentEvent>,
    turn: &'a TurnContext,
    allowed: HashSet<String>,
    definitions: Vec<ToolDefinition>,
    cancel: CancellationToken,
}

#[async_trait]
impl ToolLoopDriver for DirectorToolLoopDriver<'_> {
    fn resolve_tools(&mut self, _round: usize) -> RoundTools {
        RoundTools {
            base_allowed: self.allowed.clone(),
            allowed: self.allowed.clone(),
            definitions: self.definitions.clone(),
        }
    }

    fn prepare_request(
        &mut self,
        _round: usize,
        phase: ToolLoopPhase,
        messages: &mut Vec<LlmMessage>,
    ) {
        if matches!(phase, ToolLoopPhase::Synthesis { .. }) {
            history::attach_final_synthesis_plain(messages);
        }
    }

    fn on_request(
        &mut self,
        _request: usize,
        _messages: &[LlmMessage],
        _tools: Option<&RoundTools>,
    ) {
    }

    fn prepare_calls(&mut self, round: usize, calls: &mut Vec<ToolCall>) -> Result<()> {
        for (index, call) in calls.iter_mut().enumerate() {
            if call.id.trim().is_empty() {
                call.id = format!("call_{}_{index}", round + 1);
            }
        }
        Ok(())
    }

    async fn execute_tools(
        &mut self,
        _round: usize,
        _tools: RoundTools,
        output: RoundOutput,
        messages: &mut Vec<LlmMessage>,
    ) -> Result<RoundAction> {
        let mut assistant_msg = LlmMessage::assistant(output.content);
        assistant_msg.tool_calls = Some(output.calls.clone());
        let agent_usage = output.usage.map(to_agent_usage);
        self.agent
            .record_message(
                self.db,
                self.turn,
                &assistant_msg,
                (!output.reasoning.is_empty()).then_some(output.reasoning.as_str()),
                agent_usage.as_ref(),
            )
            .await;
        messages.push(assistant_msg);

        let context = ToolContext::new(self.allowed.clone())
            .with_app(self.app.clone())
            .with_cancel(self.cancel.clone());
        let executor = ToolExecutor::new(self.agent.tools.as_ref());

        let mut cancelled_during_tools = self.cancel.is_cancelled();
        for call in &output.calls {
            let call_id = call.id.clone();
            let tool_name = call.function.name.clone();
            let arguments = crate::ai_service::types::parse_tool_args(&call.function.arguments);
            let _ = self.channel.send(DirectorAgentEvent::ToolCall {
                call_id: call_id.clone(),
                tool: tool_name.clone(),
                args: arguments.clone(),
            });

            let (ok, tool_output, error_text) = if cancelled_during_tools {
                let error = "已取消".to_string();
                (
                    false,
                    serde_json::json!({ "ok": false, "error": error }).to_string(),
                    Some(error),
                )
            } else {
                let raw = executor
                    .execute(&tool_name, &call.function.arguments, &context)
                    .await;
                let ok = tool_result_ok(&raw);
                let error = (!ok).then(|| tool_error_message(&raw));
                (ok, raw, error)
            };

            let _ = self.channel.send(DirectorAgentEvent::ToolResult {
                call_id: call_id.clone(),
                tool: tool_name,
                ok,
                output: tool_output.clone(),
                error: error_text,
            });

            let tool_msg = LlmMessage::tool_result(call_id, tool_output);
            self.agent
                .record_message(self.db, self.turn, &tool_msg, None, None)
                .await;
            messages.push(tool_msg);
            if self.cancel.is_cancelled() {
                cancelled_during_tools = true;
            }
        }

        if cancelled_during_tools {
            Ok(RoundAction::Stop)
        } else {
            Ok(RoundAction::Continue)
        }
    }
}

impl DirectorAgent {
    /// 跑一轮对话。正文边流边推，复用通用工具循环；结束、停止、出错都把已产出的内容落库。
    pub async fn run_chat(
        &self,
        db: DatabaseConnection,
        app: AppHandle,
        channel: Channel<DirectorAgentEvent>,
        request: Vec<LlmMessage>,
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
        let definitions = self.tools.definitions_for_allowed(&allowed);
        let cancel = turn.cancel.clone();
        let max_tool_rounds = turn.max_tool_rounds.max(1);
        let driver = DirectorToolLoopDriver {
            agent: self,
            db: &db,
            app: app.clone(),
            channel: &channel,
            turn: &turn,
            allowed,
            definitions,
            cancel: cancel.clone(),
        };
        let mut stream = Box::pin(run_tool_loop(
            llm,
            driver,
            request,
            ToolLoopOptions {
                max_tool_rounds,
                conversation: None,
                cancel,
            },
        ));

        while let Some(event) = stream.next().await {
            match event {
                ToolLoopEvent::Chunk(LlmChunk::Content(content)) => {
                    let _ = channel.send(DirectorAgentEvent::MessageDelta { content });
                },
                ToolLoopEvent::Chunk(LlmChunk::Reasoning(content)) => {
                    let _ = channel.send(DirectorAgentEvent::Reasoning { content });
                },
                ToolLoopEvent::Chunk(LlmChunk::ServerToolResult { call, result }) => {
                    emit_server_tool_result(&app, &call, &result);
                },
                ToolLoopEvent::Chunk(_)
                | ToolLoopEvent::RoundStart
                | ToolLoopEvent::RoundStreamEnd
                | ToolLoopEvent::BeforeTools(_) => {},
                ToolLoopEvent::Terminated(termination) => {
                    match termination {
                        ToolLoopTermination::Finished(output) => {
                            let message_id = self
                                .finish_turn(
                                    &db,
                                    &turn,
                                    output.content.clone(),
                                    output.reasoning,
                                    output.usage,
                                )
                                .await;
                            let _ = channel.send(DirectorAgentEvent::Done {
                                final_text: output.content,
                                message_id,
                            });
                        },
                        ToolLoopTermination::Cancelled(output) => {
                            let _ = channel.send(DirectorAgentEvent::Status {
                                content: "已停止生成".to_string(),
                            });
                            let message_id = self
                                .finish_turn(
                                    &db,
                                    &turn,
                                    output.content.clone(),
                                    output.reasoning,
                                    output.usage,
                                )
                                .await;
                            let _ = channel.send(DirectorAgentEvent::Done {
                                final_text: output.content,
                                message_id,
                            });
                        },
                        ToolLoopTermination::DriverStopped => {
                            self.clear_running().await;
                            let _ = channel.send(DirectorAgentEvent::Status {
                                content: "已停止生成".to_string(),
                            });
                            let _ = channel.send(DirectorAgentEvent::Done {
                                final_text: String::new(),
                                message_id: 0,
                            });
                        },
                        ToolLoopTermination::Failed { output, error } => {
                            self.finish_turn(
                                &db,
                                &turn,
                                output.content,
                                output.reasoning,
                                output.usage,
                            )
                            .await;
                            let _ = channel.send(DirectorAgentEvent::Error { message: error });
                        },
                    }
                    return;
                },
            }
        }
        let message_id = self
            .finish_turn(&db, &turn, String::new(), String::new(), None)
            .await;
        let _ = channel.send(DirectorAgentEvent::Done {
            final_text: String::new(),
            message_id,
        });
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
