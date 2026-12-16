//! 自由对话。玩家每次输入后由指定角色回复，最后一轮使用收尾提示。

use std::time::Duration;

use anyhow::{Result, anyhow};

use super::{Dialogue, wait_for_input};
use crate::ai_service::game_system::script_engine::responses::{
    FreeDialoguePayload, event_names::SCRIPT_FREE_DIALOGUE,
};
use crate::ai_service::message_system::events::emit;

pub struct FreeDialogue<'a> {
    pub hint: &'a str,
    pub max_rounds: i32,
    pub end_line: Option<&'a str>,
    pub prompt: Option<&'a str>,
    pub end_prompt: Option<&'a str>,
    pub duration: Option<f64>,
    pub final_on_end: bool,
}

pub struct DialogueOutcome {
    pub rounds: i32,
    pub last_input: String,
    pub replies: Vec<String>,
}

/// 剧本和导演共用多轮对话流程，等待玩家输入时不持有生成锁，也不计入工具超时。
pub async fn run_free_dialogue(
    dialogue: &Dialogue,
    options: FreeDialogue<'_>,
    generation_timeout: Option<Duration>,
) -> Result<DialogueOutcome> {
    let mut boundary = FreeDialoguePayload {
        switch: true,
        max_rounds: options.max_rounds,
        end_line: options.end_line.map(str::to_owned),
        duration: options.duration,
        is_final: None,
    };
    let app = &dialogue.deps.app;
    emit(app, SCRIPT_FREE_DIALOGUE, &boundary)?;
    let result = run_rounds(dialogue, &options, generation_timeout).await;
    boundary.switch = false;
    boundary.is_final = options.final_on_end.then_some(true);
    emit(app, SCRIPT_FREE_DIALOGUE, &boundary)?;
    result
}

async fn run_rounds(
    dialogue: &Dialogue,
    options: &FreeDialogue<'_>,
    generation_timeout: Option<Duration>,
) -> Result<DialogueOutcome> {
    let deps = &dialogue.deps;
    let mut rounds = 0;
    loop {
        let input = wait_for_input(
            &deps.app,
            &deps.game_status,
            options.hint,
            options.duration,
            &deps.cancel_token,
        )
        .await?;
        rounds += 1;
        let last = (options.max_rounds > 0 && rounds >= options.max_rounds)
            || options
                .end_line
                .is_some_and(|word| !word.is_empty() && input.contains(word));
        let prompt = if last {
            options.end_prompt
        } else {
            options.prompt
        };
        let turn = dialogue.generate_one_turn(Some(&input), prompt);
        let replies = match generation_timeout {
            Some(limit) => tokio::time::timeout(limit, turn)
                .await
                .map_err(|_| anyhow!("角色生成超时"))??,
            None => turn.await?,
        };
        if last {
            return Ok(DialogueOutcome {
                rounds,
                last_input: input,
                replies,
            });
        }
    }
}
