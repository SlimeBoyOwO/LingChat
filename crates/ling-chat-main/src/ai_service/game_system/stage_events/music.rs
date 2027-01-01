//! 剧本与导演共用的背景音乐事件。

use std::sync::Arc;

use anyhow::Result;
use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::events::FadeSpec;
use crate::ai_service::game_system::script_engine::responses::{
    MusicPayload, event_names::SCRIPT_MUSIC,
};
use crate::ai_service::message_system::events::emit;

/// 一条 BGM 指令携带的播放控制。volume / is_loop 为 None 时前端沿用玩家全局设置，
/// 非 None 表示剧本显式覆盖。stop 为真表示淡出停掉当前 BGM。
#[derive(Default)]
pub struct MusicControl {
    pub playback_speed: Option<f64>,
    pub volume: Option<f64>,
    pub is_loop: Option<bool>,
    pub fade: FadeSpec,
    pub stop: bool,
}

/// 记录已解析的音乐路径，按舞台队列顺序播放。duration 控制队列等待时间。
/// `stop` 为真时清空路径并下发停止；`music_path` 为空同样按停掉处理。
pub async fn play_music(
    app: &AppHandle,
    game_status: &Arc<Mutex<GameStatus>>,
    music_path: String,
    control: MusicControl,
    duration: Option<f64>,
    is_final: bool,
) -> Result<()> {
    let path = if control.stop {
        String::new()
    } else {
        music_path
    };
    game_status.lock().await.background_music = path.clone();
    let MusicControl {
        playback_speed,
        volume,
        is_loop,
        fade,
        stop,
    } = control;
    let payload = MusicPayload {
        music_path: path,
        playback_speed,
        volume,
        is_loop,
        stop,
        fade,
        duration,
        is_final: is_final.then_some(true),
    };
    emit(app, SCRIPT_MUSIC, &payload)
}
