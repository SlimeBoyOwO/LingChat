//! 舞台文本输入。等待期间不持有游戏状态锁或生成锁。

use std::sync::Arc;

use anyhow::{Result, anyhow, ensure};
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::responses::{
    InputPayload, event_names::SCRIPT_INPUT,
};
use crate::ai_service::message_system::events::emit;
use crate::ai_service::types::{LineAttributeExt, LineBase};
use crate::db::entities::line::LineAttribute;

pub async fn wait_for_input(
    app: &AppHandle,
    game_status: &Arc<Mutex<GameStatus>>,
    hint: &str,
    duration: Option<f64>,
    cancel: &CancellationToken,
) -> Result<String> {
    let (tx, mut rx) = oneshot::channel();
    {
        let mut gs = game_status.lock().await;
        ensure!(!cancel.is_cancelled(), "已停止等待输入");
        ensure!(
            gs.pending_input.is_none() && gs.pending_choice.is_none(),
            "已有事件正在等待玩家回应"
        );
        gs.pending_input = Some(tx);
        let payload = InputPayload {
            hint: hint.to_owned(),
            duration,
        };
        if let Err(err) = emit(app, SCRIPT_INPUT, &payload) {
            gs.pending_input = None;
            return Err(err);
        }
    }

    tokio::select! {
        _ = cancel.cancelled() => {
            rx.close();
            let mut gs = game_status.lock().await;
            if gs.pending_input.as_ref().is_some_and(oneshot::Sender::is_closed) {
                gs.pending_input = None;
            }
            Err(anyhow!("已停止等待输入"))
        }
        input = &mut rx => input.map_err(|_| anyhow!("用户输入通道已关闭")),
    }
}

pub async fn record_input(gs: &mut GameStatus, db: &DatabaseConnection, text: &str) -> Result<()> {
    let line = LineBase {
        content: text.to_owned(),
        attribute: LineAttributeExt(LineAttribute::User),
        display_name: Some(gs.player.user_name.clone()),
        sender_role_id: Some(0),
        ..Default::default()
    };
    gs.add_line(db, line).await?;
    Ok(())
}
