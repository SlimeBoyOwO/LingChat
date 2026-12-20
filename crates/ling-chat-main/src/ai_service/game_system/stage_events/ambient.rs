//! 环境音事件：循环持续的场景音效，剧本与导演工具共用。

use anyhow::Result;
use tauri::AppHandle;

use crate::ai_service::game_system::script_engine::events::FadeSpec;
use crate::ai_service::game_system::script_engine::responses::{
    AmbientPayload, event_names::SCRIPT_AMBIENT,
};
use crate::ai_service::message_system::events::emit;

/// 一次环境音变更：`path` 为空且 `stop` 为真时停止全部轨道。
pub struct Ambient {
    pub path: String,
    pub volume: f64,
    pub is_loop: bool,
    pub stop: bool,
    pub fade: FadeSpec,
    pub duration: Option<f64>,
}

pub fn emit_ambient(app: &AppHandle, ambient: Ambient) -> Result<()> {
    let payload = AmbientPayload {
        ambient_path: ambient.path,
        volume: ambient.volume,
        is_loop: ambient.is_loop,
        stop: ambient.stop,
        fade: ambient.fade,
        duration: ambient.duration,
    };
    emit(app, SCRIPT_AMBIENT, &payload)
}
