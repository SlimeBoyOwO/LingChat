//! Player event — displays player text and adds a USER line.

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::stage_events;

pub struct PlayerEvent {
    text: String,
    display_name: Option<String>,
    duration: Option<f64>,
}

impl PlayerEvent {
    fn from_event_data(data: &Value) -> Self {
        Self {
            text: data
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            display_name: data
                .get("displayName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for PlayerEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        stage_events::player_line(
            ctx.app,
            &ctx.game_status,
            ctx.db,
            &self.text,
            self.display_name.as_deref(),
            self.duration,
            false,
        )
        .await?;
        Ok(None)
    }

    fn event_type() -> &'static str {
        "player"
    }
}

pub fn register() {
    register_event(PlayerEvent::event_type(), |data| {
        Box::new(PlayerEvent::from_event_data(&data))
    });
}
