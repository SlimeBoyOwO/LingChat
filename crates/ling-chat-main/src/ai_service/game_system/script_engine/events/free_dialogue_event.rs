//! 自由对话事件 —— 剧本内的多轮自由对话。
//!
//! 发出 free_dialogue 开始/结束边界，每轮等待输入，并把 AI 生成委托给 MessageGenerator。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::Value;
use tauri::Manager;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, parse_duration, register_event,
};
use crate::ai_service::game_system::script_engine::responses::{
    FreeDialoguePayload, InputPayload,
    event_names::{SCRIPT_FREE_DIALOGUE, SCRIPT_INPUT},
};
use crate::ai_service::game_system::script_engine::utils::script_function;
use crate::ai_service::game_system::status_ops::{PromptLine, TemporaryMemory, TemporaryPlacement};
use crate::ai_service::message_system::events::emit;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::ai_service::types::LineAttributeExt;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::{PromptRole, replace_placeholder};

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
        let automatic =
            crate::ai_service::god_agent::auto_story::play::is_automatic(&script_status);

        // 设为当前角色
        ctx.game_status.lock().await.current_role_id = Some(role_id);

        // ---- 发送自由对话开始事件 ----
        let start_payload = FreeDialoguePayload {
            switch: true,
            max_rounds: self.max_rounds,
            end_line: self.end_line.clone(),
            duration: self.duration,
        };
        let _ = emit(ctx.app, SCRIPT_FREE_DIALOGUE, &start_payload);

        // ---- 构建 MessageGenerator（复用以提高性能） ----
        // LLM 未配置则直接终止剧本：自由对话需要 AI 判断何时收尾，没有 LLM 会
        // 陷入「玩家反复输入、永远收不了尾」的死循环（PR1 修的正是这个死锁），
        // 不能像现在这样静默跳过 AI 回复把剧本带偏（上游要求致命错误立即终止）。
        let generator = {
            let state = ctx.app.state::<AppState>();
            let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm).await;
            let llm = llm.ok_or_else(|| {
                anyhow!("尚未配置大模型，无法执行「自由对话」事件，剧本终止。请先在设置里配置并选择模型。")
            })?;
            let deps = GeneratorDeps {
                source: GeneratorSource::ScriptFreeDialogue,
                app: ctx.app.clone(),
                db: ctx.db.clone(),
                game_status: ctx.game_status.clone(),
                processor: state.chat.processor.clone(),
                translator: state.chat.translator.clone(),
                llm,
                tool_registry: state.tool_registry.clone(),
                concurrency: 1,
                god_agent: None,
                suppress_thinking: false,
                // 试玩中跑的自由对话也属于试玩场次：捕获当前代号，迟到写入会被守卫丢弃
                generation: ctx.game_status.lock().await.preview_generation,
                is_preview: ctx.is_preview,
                transient_image: None,
                round_anchor_hint: None,
                // 剧本回合由 stop_script 打断，不走本令牌
                cancel_token: CancellationToken::new(),
            };
            MessageGenerator::new(deps)
        };

        // ---- 替换 prompt 中的占位符 ----
        let game_status_guard = ctx.game_status.lock().await;
        let dialog_prompt = replace_placeholder(&self.dialog_prompt, &game_status_guard);
        let end_prompt = replace_placeholder(&self.end_prompt, &game_status_guard);
        drop(game_status_guard); // 尽早释放锁

        // ---- 主循环（支持无限轮次） ----
        // generation_lock 与 game_status Mutex 是两层不同粒度的锁：前者串行化整轮
        // 生成，后者保护共享状态。等待输入前不持 generation_lock；收到输入后一直
        // 持有到本轮 process_message 返回，确保玩家台词、剧情提示和生成结果顺序稳定。
        let generation_lock = ctx.app.state::<AppState>().generation_lock.clone();
        let mut rounds: i32 = 0;
        loop {
            let mut is_last_round = false;

            rounds += 1;
            if self.max_rounds > 0 && rounds >= self.max_rounds {
                is_last_round = true;
            }

            tracing::info!(
                "[FreeDialogueEvent] 第 {} 轮 / {} 自由对话",
                rounds,
                if self.max_rounds > 0 {
                    self.max_rounds.to_string()
                } else {
                    "∞".into()
                }
            );

            // ---- 请求用户输入 ----
            let rx = {
                let (tx, rx) = tokio::sync::oneshot::channel();
                let mut ch = ctx.channels.lock().await;
                ch.input_tx = Some(tx);
                rx
            };
            let payload = InputPayload {
                hint: self.hint.clone(),
                duration: self.duration,
            };
            let _ = emit(ctx.app, SCRIPT_INPUT, &payload);

            let user_input = rx.await.map_err(|_| anyhow!("用户输入通道已关闭"))?;
            // 只在收到输入后串行化本轮写入和生成，不把锁带过用户等待阶段。
            let _generation = generation_lock.lock().await;

            // ---- 添加用户输入台词先 ----
            {
                let mut gs = ctx.game_status.lock().await;
                let line = crate::ai_service::types::LineBase {
                    content: user_input.clone(),
                    attribute: LineAttributeExt(LineAttribute::User),
                    display_name: Some(gs.player.user_name.clone()),
                    // 玩家台词一律标 sender_role_id=0（玩家），与 handle_user_message 对齐
                    sender_role_id: Some(0),
                    ..Default::default()
                };
                gs.add_line(ctx.db, line).await?;
            }

            // ---- 检查结束词（子串匹配） ----
            if !self.end_line.is_empty() && user_input.contains(&self.end_line) {
                is_last_round = true;
            }

            // ---- 构造带剧情提示的用户消息 ----
            let selected_prompt = if is_last_round {
                &end_prompt
            } else {
                &dialog_prompt
            };

            let mut temporary = None;
            if !selected_prompt.is_empty() {
                if automatic {
                    let text = format!(
                        "{{旁白: （本轮临时剧情要求：{selected_prompt}。根据玩家最新输入回应，不替玩家作决定。）}}"
                    );
                    ctx.game_status
                        .lock()
                        .await
                        .queue_temporary_memory(TemporaryMemory {
                            text: text.clone(),
                            placement: TemporaryPlacement::TrailingUser,
                        });
                    temporary = Some(text);
                } else {
                    let sys_line = PromptLine::new(PromptRole::Plot, selected_prompt).into_base();
                    ctx.game_status
                        .lock()
                        .await
                        .add_line(ctx.db, sys_line)
                        .await?;
                }
            }

            // ---- 调用 AI 生成回复 ----
            let result = generator.process_message(None).await;
            if let Some(text) = temporary {
                ctx.game_status.lock().await.remove_temporary_memory(&text);
            }
            result?;

            if is_last_round {
                break;
            }
        }

        // ---- 发送自由对话结束事件 ----
        let end_payload = FreeDialoguePayload {
            switch: false,
            max_rounds: self.max_rounds,
            end_line: self.end_line.clone(),
            duration: self.duration,
        };
        let _ = emit(ctx.app, SCRIPT_FREE_DIALOGUE, &end_payload);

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
