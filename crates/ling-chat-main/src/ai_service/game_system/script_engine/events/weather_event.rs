//! Weather event — sets `game_status.weather_effect`.

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::known_effects::WEATHER_EFFECTS;
use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::script_engine::responses::{
    WeatherPayload, event_names::SCRIPT_WEATHER,
};
use crate::ai_service::message_system::events::emit;

fn canonical_weather(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return "None".to_string();
    }
    WEATHER_EFFECTS
        .iter()
        .find(|key| key.eq_ignore_ascii_case(trimmed))
        .map(|key| (*key).to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

pub struct WeatherEvent {
    effect: String,
    duration: Option<f64>,
}

impl WeatherEvent {
    fn from_event_data(data: &Value) -> Self {
        let raw = data.get("effect").and_then(Value::as_str).unwrap_or("None");
        let effect = canonical_weather(raw);
        if !matches!(effect.as_str(), "None" | "none" | "")
            && !WEATHER_EFFECTS.contains(&effect.as_str())
        {
            tracing::warn!(
                "[WeatherEvent] 未知天气特效 '{}'，可用值: {:?}",
                effect,
                WEATHER_EFFECTS
            );
        }
        Self {
            effect,
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for WeatherEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        ctx.game_status.lock().await.weather_effect = self.effect.clone();

        let payload = WeatherPayload {
            effect: self.effect.clone(),
            duration: self.duration,
        };
        let _ = emit(ctx.app, SCRIPT_WEATHER, &payload);

        Ok(None)
    }

    fn event_type() -> &'static str {
        "weather"
    }
}

pub fn register() {
    register_event(WeatherEvent::event_type(), |data| {
        Box::new(WeatherEvent::from_event_data(&data))
    });
}
