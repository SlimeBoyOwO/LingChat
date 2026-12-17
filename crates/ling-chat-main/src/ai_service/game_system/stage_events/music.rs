//! 剧本与导演共用的背景音乐事件。

use std::sync::Arc;

use anyhow::Result;
use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::responses::{
    MusicPayload, event_names::SCRIPT_MUSIC,
};
use crate::ai_service::message_system::events::emit;

/// 记录已解析的音乐路径，按舞台队列顺序播放。duration 控制队列等待时间。
pub async fn play_music(
    app: &AppHandle,
    game_status: &Arc<Mutex<GameStatus>>,
    music_path: String,
    playback_speed: Option<f64>,
    duration: Option<f64>,
    is_final: bool,
) -> Result<()> {
    game_status.lock().await.background_music = music_path.clone();
    let payload = MusicPayload {
        music_path,
        playback_speed,
        duration,
        is_final: is_final.then_some(true),
    };
    emit(app, SCRIPT_MUSIC, &payload)
}
