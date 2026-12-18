//! Input event — prompts the user for text input, waits, then adds as USER line.

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::stage_events::{record_input, wait_for_input};
use tokio_util::sync::CancellationToken;

pub struct InputEvent {
    hint: String,
    duration: Option<f64>,
}

impl InputEvent {
    fn from_event_data(data: &Value) -> Self {
        Self {
            hint: data
                .get("hint")
                .and_then(|v| v.as_str())
                .unwrap_or("请输入...")
                .to_string(),
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for InputEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        let input = wait_for_input(
            ctx.app,
            &ctx.game_status,
            &self.hint,
            self.duration,
            &CancellationToken::new(),
        )
        .await?;
        let mut gs = ctx.game_status.lock().await;
        record_input(&mut gs, ctx.db, &input).await?;
        let name = gs.player.user_name.clone();
        let _ = crate::ai_service::game_system::stage_events::emit_player_line(
            ctx.app,
            &input,
            Some(&name),
            Some(0.0),
            false,
        );
        Ok(None)
    }

    fn event_type() -> &'static str {
        "input"
    }
}

pub fn register() {
    register_event(InputEvent::event_type(), |data| {
        Box::new(InputEvent::from_event_data(&data))
    });
}
