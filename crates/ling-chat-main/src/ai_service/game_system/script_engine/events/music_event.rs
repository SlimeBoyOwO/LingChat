//! 解析剧本音乐素材并提交舞台事件。

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::script_engine::utils::media::{
    MediaType, resolve_script_media,
};
use crate::ai_service::game_system::stage_events;

pub struct MusicEvent {
    music_path: String,
    playback_speed: Option<f64>,
    duration: Option<f64>,
}

impl MusicEvent {
    fn from_event_data(data: &Value) -> Self {
        Self {
            music_path: data
                .get("musicPath")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            playback_speed: data.get("playbackSpeed").and_then(|v| v.as_f64()),
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for MusicEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        let script_path = ctx
            .game_status
            .lock()
            .await
            .script_status
            .as_ref()
            .map(|ss| ss.script_path.clone());

        let resolved = resolve_script_media(
            ctx.data_dir,
            script_path.as_deref(),
            &self.music_path,
            MediaType::Music,
        )
        .unwrap_or_default();

        let _ = stage_events::play_music(
            ctx.app,
            &ctx.game_status,
            resolved,
            self.playback_speed,
            self.duration,
            false,
        )
        .await;

        tracing::info!("[MusicEvent] BGM: {}", self.music_path);
        Ok(None)
    }

    fn event_type() -> &'static str {
        "music"
    }
}

pub fn register() {
    register_event(MusicEvent::event_type(), |data| {
        Box::new(MusicEvent::from_event_data(&data))
    });
}
