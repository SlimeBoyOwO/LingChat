//! 旁白事件：逐行显示旁白并写入旁白台词。

use std::sync::Arc;

use anyhow::Result;
use sea_orm::DatabaseConnection;
use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::responses::{
    NarrationPayload, event_names::SCRIPT_NARRATION,
};
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::message_system::events::emit;
use crate::utils::prompt::PromptRole;
use crate::utils::text::split_text_lines;

pub struct Narration {
    pub text: String,
    pub display_name: Option<String>,
    pub duration: Option<f64>,
    /// 自由对话下发时置 true：最后一行带收尾标记，队列播完回到输入态。
    pub final_on_last: bool,
}

pub async fn narrate(
    app: &AppHandle,
    game_status: &Arc<Mutex<GameStatus>>,
    db: &DatabaseConnection,
    narration: Narration,
) -> Result<()> {
    let lines = split_text_lines(&narration.text);
    let total = lines.len();
    for (index, line) in lines.into_iter().enumerate() {
        let payload = NarrationPayload {
            text: line.to_string(),
            display_name: narration.display_name.clone(),
            duration: narration.duration,
            is_final: (narration.final_on_last && index + 1 == total).then_some(true),
        };
        let _ = emit(app, SCRIPT_NARRATION, &payload);

        let mut prompt_line = PromptLine::new(PromptRole::Narrator, line).sender(Some(0));
        if let Some(name) = narration.display_name.clone() {
            prompt_line = prompt_line.display_name(name);
        }
        game_status
            .lock()
            .await
            .add_line(db, prompt_line.into_base())
            .await?;
    }
    Ok(())
}
