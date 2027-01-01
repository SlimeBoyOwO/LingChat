//! 单轮角色生成。剧本和导演共用角色发言、台词记录及播放流程。

use std::sync::Arc;

use anyhow::{Result, anyhow, ensure};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::record_input;
use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::status_ops::{PromptLine, TemporaryMemory, TemporaryPlacement};
use crate::ai_service::llm::slot_snapshot;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::PromptRole;

pub struct DialogueOptions {
    pub validate_role: Option<fn(&GameStatus, i32) -> Result<()>>,
    pub temporary_prompt: bool,
    pub require_reply: bool,
}

pub struct Dialogue {
    pub(super) deps: GeneratorDeps,
    pub(crate) role_id: i32,
    options: DialogueOptions,
}

impl Dialogue {
    pub async fn new(
        app: &AppHandle,
        game_status: &Arc<Mutex<GameStatus>>,
        role_id: i32,
        source: GeneratorSource,
        is_preview: bool,
        cancel_token: CancellationToken,
        options: DialogueOptions,
    ) -> Result<Self> {
        let state = app.state::<AppState>();
        let generation = {
            let gs = game_status.lock().await;
            if let Some(validate) = options.validate_role {
                validate(&gs, role_id)?;
            }
            gs.preview_generation
        };
        let llm = slot_snapshot(&state.chat.llm).await.ok_or_else(|| {
            anyhow!("尚未配置对话模型，无法生成角色台词。请先在设置里配置并选择模型。")
        })?;
        let deps = GeneratorDeps {
            source,
            app: app.clone(),
            db: state.db.clone(),
            game_status: game_status.clone(),
            processor: state.chat.processor.clone(),
            translator: state.chat.translator.clone(),
            llm,
            tool_registry: state.tool_registry.clone(),
            concurrency: 1,
            god_agent: None,
            suppress_thinking: false,
            generation,
            is_preview,
            transient_image: None,
            round_anchor_hint: None,
            cancel_token,
        };
        Ok(Self {
            deps,
            role_id,
            options,
        })
    }

    pub async fn generate_one_turn(
        &self,
        input: Option<&str>,
        prompt: Option<&str>,
    ) -> Result<Vec<String>> {
        let deps = &self.deps;
        let state = deps.app.state::<AppState>();
        let _generation = tokio::select! {
            _ = deps.cancel_token.cancelled() => anyhow::bail!("对话已停止"),
            guard = state.generation_lock.lock() => guard,
        };
        let mut turn = deps.clone();
        turn.cancel_token = deps.cancel_token.child_token();
        let _cancel_on_drop = turn.cancel_token.clone().drop_guard();
        let start = {
            let mut gs = deps.game_status.lock().await;
            ensure!(!deps.cancel_token.is_cancelled(), "对话已停止");
            ensure!(gs.preview_generation == deps.generation, "对话已过期");
            // 每轮取得生成锁后，在写入玩家台词前复核角色和舞台状态。
            if let Some(validate) = self.options.validate_role {
                validate(&gs, self.role_id)?;
            }
            gs.current_role_id = Some(self.role_id);
            if let Some(text) = input {
                record_input(&mut gs, &deps.db, text).await?;
                let name = gs.player.user_name.clone();
                let _ = crate::ai_service::game_system::stage_events::emit_player_line(
                    &deps.app,
                    text,
                    Some(&name),
                    Some(0.0),
                    false,
                );
            }
            if let Some(text) = prompt {
                if self.options.temporary_prompt {
                    gs.queue_temporary_memory(TemporaryMemory {
                        text: PromptRole::Plot.build_prompt(text),
                        placement: TemporaryPlacement::TrailingUser,
                    });
                } else {
                    let line = PromptLine::new(PromptRole::Plot, text).into_base();
                    gs.add_line(&deps.db, line).await?;
                }
            }
            gs.line_list.len()
        };

        MessageGenerator::new(turn).process_message(None).await?;
        ensure!(!deps.cancel_token.is_cancelled(), "对话已停止");
        let gs = deps.game_status.lock().await;
        ensure!(gs.preview_generation == deps.generation, "对话已过期");
        let replies = gs
            .line_list
            .iter()
            .skip(start)
            .filter(|line| {
                matches!(line.attribute(), LineAttribute::Assistant)
                    && line.base.sender_role_id == Some(self.role_id)
            })
            .map(|line| line.base.content.clone())
            .collect::<Vec<_>>();
        ensure!(
            !self.options.require_reply || !replies.is_empty(),
            "角色没有生成台词"
        );
        Ok(replies)
    }
}
