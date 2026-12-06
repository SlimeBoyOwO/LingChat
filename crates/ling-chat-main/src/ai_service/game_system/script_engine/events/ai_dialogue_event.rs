//! AI 对话事件 —— 设定角色，并通过 MessageGenerator 生成 AI 回复。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::Value;
use tauri::Manager;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, register_event,
};
use crate::ai_service::game_system::script_engine::utils::script_function;
use crate::ai_service::game_system::status_ops::{PromptLine, TemporaryMemory, TemporaryPlacement};
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::utils::prompt::PromptRole;

pub struct AIDialogueEvent {
    character: String,
    prompt: Option<String>,
}

impl AIDialogueEvent {
    fn from_event_data(data: &Value) -> Self {
        Self {
            character: data
                .get("character")
                .and_then(|v| v.as_str())
                .unwrap_or("MAIN")
                .to_string(),
            prompt: data
                .get("prompt")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        }
    }
}

#[async_trait]
impl ScriptEvent for AIDialogueEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        let script_status = ctx
            .game_status
            .lock()
            .await
            .script_status
            .clone()
            .ok_or_else(|| anyhow!("ScriptStatus 未设置"))?;

        let role_id = {
            let mut gs = ctx.game_status.lock().await;
            let role =
                script_function::get_role(&mut gs, ctx.db, &script_status, &self.character).await?;
            role.role_id.ok_or_else(|| anyhow!("角色 ID 未设置"))?
        };

        // 设为当前角色
        ctx.game_status.lock().await.current_role_id = Some(role_id);

        tracing::info!("[AIDialogueEvent] 开始执行");

        let automatic =
            crate::ai_service::god_agent::auto_story::play::is_automatic(&script_status);
        let mut temporary = None;
        if let Some(ref prompt) = self.prompt {
            let mut gs = ctx.game_status.lock().await;
            if automatic {
                let text = format!(
                    "{{旁白: （本轮临时剧情要求：{prompt}。结合最新实际对话推进，不重复回答已经回答的问题，不替玩家作决定。）}}"
                );
                gs.queue_temporary_memory(TemporaryMemory {
                    text: text.clone(),
                    placement: TemporaryPlacement::TrailingUser,
                });
                temporary = Some(text);
            } else {
                gs.add_line(
                    ctx.db,
                    PromptLine::new(PromptRole::Plot, prompt.as_str()).into_base(),
                )
                .await?;
            }
        }

        // 委托 MessageGenerator 生成回复
        let state = ctx.app.state::<AppState>();
        let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm).await;
        let llm = match llm {
            Some(llm) => llm,
            None => {
                if let Some(text) = &temporary {
                    ctx.game_status.lock().await.remove_temporary_memory(text);
                }
                // LLM 未配置：AI 对话事件无法生成。按上游要求直接终止剧本，
                // 不再 fallback 到任何占位/默认文本——那会让剧本以错误逻辑继续跑。
                return Err(anyhow!(
                    "尚未配置大模型，无法执行「AI 对话」事件，剧本终止。请先在设置里配置并选择模型。"
                ));
            },
        };

        let deps = GeneratorDeps {
            source: GeneratorSource::ScriptAiDialogue,
            app: ctx.app.clone(),
            db: ctx.db.clone(),
            game_status: ctx.game_status.clone(),
            processor: state.chat.processor.clone(),
            translator: state.chat.translator.clone(),
            llm,
            tool_registry: state.tool_registry.clone(),
            concurrency: 1,
            god_agent: None,
            suppress_thinking: false,
            // 捕获当前试玩代号：中止后游离任务再写会被 add_assistant_line 的守卫丢弃
            generation: ctx.game_status.lock().await.preview_generation,
            is_preview: ctx.is_preview,
            transient_image: None,
            round_anchor_hint: None,
            // 剧本回合由 stop_script 打断，不走本令牌
            cancel_token: CancellationToken::new(),
        };

        let generation_lock = state.generation_lock.clone();
        let _generation = generation_lock.lock().await;
        let generator = MessageGenerator::new(deps);
        let result = generator.process_message(None).await;
        if let Some(text) = temporary {
            ctx.game_status.lock().await.remove_temporary_memory(&text);
        }
        result?;

        tracing::info!("[AIDialogueEvent] 执行完毕");

        Ok(None)
    }

    fn event_type() -> &'static str {
        "ai_dialogue"
    }
}

pub fn register() {
    register_event(AIDialogueEvent::event_type(), |data| {
        Box::new(AIDialogueEvent::from_event_data(&data))
    });
}
