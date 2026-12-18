//! 角色上退场通知：广播 modify_character 事件让前端更新立绘与在场列表。

use anyhow::Result;
use tauri::AppHandle;

use crate::ai_service::game_system::script_engine::responses::{
    ModifyCharacterPayload, event_names::SCRIPT_MODIFY_CHARACTER,
};
use crate::ai_service::message_system::events::emit;

pub fn emit_character_action(
    app: &AppHandle,
    role_id: i32,
    action: &str,
    duration: Option<f64>,
) -> Result<()> {
    let payload = ModifyCharacterPayload {
        character_id: role_id,
        emotion: None,
        action: Some(action.to_string()),
        clothes: None,
        duration,
    };
    emit(app, SCRIPT_MODIFY_CHARACTER, &payload)
}
