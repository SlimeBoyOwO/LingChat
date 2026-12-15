//! 自由对话事件 —— 剧本内的多轮自由对话。
//!
//! 发出 free_dialogue 开始/结束边界，每轮等待输入，并把 AI 生成委托给 MessageGenerator。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::Value;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::script_engine::utils::script_function;
use crate::ai_service::game_system::stage_events::{
    Dialogue, DialogueOrigin, FreeDialogue, run_free_dialogue,
};
use crate::ai_service::message_system::generator::GeneratorSource;
use crate::utils::prompt::replace_placeholder;

pub struct FreeDialogueEvent {
    character: String,
    hint: String,
    max_rounds: i32,
    end_line: String,
    dialog_prompt: String,
    end_prompt: String,
    duration: Option<f64>,
}

impl FreeDialogueEvent {
    fn from_event_data(data: &Value) -> Self {
        let dialog_prompt = data
            .get("prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let end_prompt = data
            .get("end_prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        Self {
            // 与 dialogue / ai_dialogue / modify_character 对齐。
            // 原默认值是 "default"，而 get_role 只把字面量 "MAIN" 解析成主角，
            // 其余值一律去 DB 查 script_role_key —— 从来没有角色叫 "default"，
            // 所以省略 character 时必然报「角色 default 未在数据库中找到」。
            // 官方 5 处 free_dialogue 都显式写了 character，改默认值不影响它们。
            character: data
                .get("character")
                .and_then(|v| v.as_str())
                .unwrap_or("MAIN")
                .to_string(),
            hint: data
                .get("hint")
                .and_then(|v| v.as_str())
                .unwrap_or("自由对话...")
                .to_string(),
            max_rounds: data
                .get("max_rounds")
                .and_then(|v| v.as_i64())
                .unwrap_or(-1) as i32,
            end_line: data
                .get("end_line")
                .and_then(|v| v.as_str())
                .unwrap_or("结束")
                .to_string(),
            dialog_prompt,
            end_prompt,
            duration: parse_duration(data),
        }
    }
}

#[async_trait]
impl ScriptEvent for FreeDialogueEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        // ---- 角色设置 ----
        let script_status = ctx
            .game_status
            .lock()
            .await
            .script_status
            .clone()
            .ok_or_else(|| anyhow!("ScriptStatus 未设置"))?;

        let role_id = {
            let mut gs = ctx.game_status.lock().await;
            let role =
                script_function::get_role(&mut gs, ctx.db, &script_status, &self.character).await?;
            role.role_id.ok_or_else(|| anyhow!("角色 ID 未设置"))?
        };

        let dialogue = Dialogue::new(
            ctx.app,
            &ctx.game_status,
            role_id,
            GeneratorSource::ScriptFreeDialogue,
            DialogueOrigin::Script {
                is_preview: ctx.is_preview,
            },
        )
        .await?;
        let (prompt, end_prompt) = {
            let mut gs = ctx.game_status.lock().await;
            gs.current_role_id = Some(role_id);
            (
                replace_placeholder(&self.dialog_prompt, &gs),
                replace_placeholder(&self.end_prompt, &gs),
            )
        };
        let options = FreeDialogue {
            hint: &self.hint,
            max_rounds: self.max_rounds,
            end_line: Some(&self.end_line),
            prompt: (!prompt.is_empty()).then_some(prompt.as_str()),
            end_prompt: (!end_prompt.is_empty()).then_some(end_prompt.as_str()),
            duration: self.duration,
        };
        run_free_dialogue(&dialogue, options, None).await?;
        Ok(None)
    }

    fn event_type() -> &'static str {
        "free_dialogue"
    }
}

pub fn register() {
    register_event(FreeDialogueEvent::event_type(), |data| {
        Box::new(FreeDialogueEvent::from_event_data(&data))
    });
}
