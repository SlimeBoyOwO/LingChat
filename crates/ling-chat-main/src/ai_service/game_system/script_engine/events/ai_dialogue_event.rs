//! AI 对话事件 —— 设定角色，并通过 MessageGenerator 生成 AI 回复。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, register_event,
};
use crate::ai_service::game_system::script_engine::utils::script_function;
use crate::ai_service::game_system::stage_events::{Dialogue, DialogueOrigin};
use crate::ai_service::message_system::generator::GeneratorSource;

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

        let dialogue = Dialogue::new(
            ctx.app,
            &ctx.game_status,
            role_id,
            GeneratorSource::ScriptAiDialogue,
            DialogueOrigin::Script {
                is_preview: ctx.is_preview,
            },
        )
        .await?;
        dialogue
            .generate_one_turn(None, self.prompt.as_deref())
            .await?;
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
