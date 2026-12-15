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

pub enum DialogueOrigin {
    Script { is_preview: bool },
    Director { cancel: CancellationToken },
}

pub struct Dialogue {
    pub(super) deps: GeneratorDeps,
    pub(super) director: bool,
    role_id: i32,
}

fn check_director_role(gs: &GameStatus, role_id: i32) -> Result<()> {
    ensure!(
        gs.script_status.is_none(),
        "剧本运行中，导演不能插入舞台事件"
    );
    ensure!(
        gs.present_role_ids.contains(&role_id) && !gs.role_manager.is_player_sender(Some(role_id)),
        "请选择在场的非玩家角色，角色 ID {role_id} 不可用"
    );
    Ok(())
}

impl Dialogue {
    pub async fn new(
        app: &AppHandle,
        game_status: &Arc<Mutex<GameStatus>>,
        role_id: i32,
        source: GeneratorSource,
        origin: DialogueOrigin,
    ) -> Result<Self> {
        let state = app.state::<AppState>();
        let (director, is_preview, cancel_token) = match origin {
            DialogueOrigin::Script { is_preview } => (false, is_preview, CancellationToken::new()),
            DialogueOrigin::Director { cancel } => (true, false, cancel.child_token()),
        };
        let generation = {
            let gs = game_status.lock().await;
            if director {
                check_director_role(&gs, role_id)?;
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
            director,
            role_id,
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
        let mut temporary = None;
        let start = {
            let mut gs = deps.game_status.lock().await;
            ensure!(!deps.cancel_token.is_cancelled(), "对话已停止");
            ensure!(gs.preview_generation == deps.generation, "对话已过期");
            if self.director {
                check_director_role(&gs, self.role_id)?;
            }
            gs.current_role_id = Some(self.role_id);
            if let Some(text) = input {
                record_input(&mut gs, &deps.db, text).await?;
            }
            // 剧本提示写入台词表，导演提示只随本轮生成请求传入。
            if let Some(text) = prompt {
                if self.director {
                    temporary = Some(TemporaryMemory {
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

        MessageGenerator::new(turn)
            .process_message_with_temporary(None, temporary)
            .await?;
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
        ensure!(!self.director || !replies.is_empty(), "角色没有生成台词");
        Ok(replies)
    }
}
