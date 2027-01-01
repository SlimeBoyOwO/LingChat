//! 玩家台词事件：显示玩家台词并写入台词表。

use std::sync::Arc;

use anyhow::Result;
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::responses::{
    PlayerPayload, event_names::SCRIPT_PLAYER,
};
use crate::ai_service::message_system::events::emit;
use crate::ai_service::types::{LineAttributeExt, LineBase};
use crate::db::entities::line::LineAttribute;

/// 只向界面推送一条玩家台词事件，不写台词表。
pub fn emit_player_line(
    app: &AppHandle,
    text: &str,
    display_name: Option<&str>,
    duration: Option<f64>,
    is_final: bool,
) -> Result<()> {
    let payload = PlayerPayload {
        text: text.to_string(),
        display_name: display_name.map(str::to_string),
        duration,
        is_final: is_final.then_some(true),
    };
    emit(app, SCRIPT_PLAYER, &payload)
}

/// 显示一句玩家台词并写入台词表。未指定显示名时使用当前玩家名。
pub async fn player_line(
    app: &AppHandle,
    game_status: &Arc<Mutex<GameStatus>>,
    db: &DatabaseConnection,
    text: &str,
    display_name: Option<&str>,
    duration: Option<f64>,
    is_final: bool,
) -> Result<()> {
    let player_name = game_status.lock().await.player.user_name.clone();
    let name = display_name.map(str::to_string).unwrap_or(player_name);

    let _ = emit_player_line(app, text, Some(&name), duration, is_final);

    let line = LineBase {
        content: text.to_string(),
        attribute: LineAttributeExt(LineAttribute::User),
        display_name: Some(name),
        sender_role_id: Some(0),
        ..Default::default()
    };
    game_status.lock().await.add_line(db, line).await?;
    Ok(())
}
