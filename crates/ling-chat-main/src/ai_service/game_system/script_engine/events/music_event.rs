//! 解析剧本音乐素材并提交舞台事件。

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    FadeSpec, ScriptContext, ScriptEvent, parse_duration, parse_fade, register_event,
};
use crate::ai_service::game_system::script_engine::utils::media::{
    MediaType, resolve_script_media,
};
use crate::ai_service::game_system::stage_events::{MusicControl, play_music};

pub struct MusicEvent {
    music_path: String,
    playback_speed: Option<f64>,
    /// 剧本覆盖音量；None = 沿用玩家全局背景音音量
    volume: Option<f64>,
    /// 剧本覆盖循环；None = 沿用玩家全局播放模式
    is_loop: Option<bool>,
    fade: FadeSpec,
    stop: bool,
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
            volume: data.get("volume").and_then(|v| v.as_f64()),
            is_loop: data.get("loop").and_then(|v| v.as_bool()),
            fade: parse_fade(data),
            stop: data.get("stop").and_then(|v| v.as_bool()).unwrap_or(false),
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for MusicEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        // stop 或显式 none 都按停掉处理，不必解析路径
        let stopping = self.stop;

        let script_path = ctx
            .game_status
            .lock()
            .await
            .script_status
            .as_ref()
            .map(|ss| ss.script_path.clone());

        let resolved = if stopping {
            String::new()
        } else {
            resolve_script_media(
                ctx.data_dir,
                script_path.as_deref(),
                &self.music_path,
                MediaType::Music,
            )
            .unwrap_or_default()
        };

        let control = MusicControl {
            playback_speed: self.playback_speed,
            volume: self.volume,
            is_loop: self.is_loop,
            fade: self.fade,
            stop: stopping,
        };
        let _ = play_music(
            ctx.app,
            &ctx.game_status,
            resolved,
            control,
            self.duration,
            false,
        )
        .await;

        tracing::info!("[MusicEvent] BGM: {} (stop: {})", self.music_path, stopping);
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
