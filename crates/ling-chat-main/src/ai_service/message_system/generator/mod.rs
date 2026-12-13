//! 消息生成协调器。对标 Python `MessageGenerator.process_message_stream`。
//!
//! 职责：
//! 1. 把用户消息（如有）走 MessageProcessor 预处理后，作为 USER 行入 GameStatus。
//! 2. 读取当前角色的 memory 作为 LLM 上下文。
//! 3. 启动 StreamProducer 从 LLM 流中切句子，送入 consumer 并行处理（情绪解析 + 翻译 + TTS）。
//! 4. 提交阶段按句子序号串行：每个段落作为 assistant LINE 入 GameStatus（带 TTS/动作/情绪），
//!    再通过 Tauri `Emitter` 发 `ai:reply` 给前端，并转发给订阅的插件。
//!
//! 钦灵：这一模块是整个 LC 的核心模块，务必保证设计合理

mod backfill;
mod post;
mod pre;

#[cfg(test)]
mod ordering_tests;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use anyhow::{Context, Result};
use sea_orm::DatabaseConnection;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::memory::recall::{RecallSession, RecallStamp};
use crate::ai_service::game_system::status_ops::{TemporaryMemory, TemporaryPlacement};
use crate::ai_service::god_agent::GodAgentCore;
use crate::ai_service::god_agent::capabilities::tool_hint as god_tool_hint;
use crate::ai_service::llm::{ConversationTag, LlmClient};
use crate::ai_service::message_system::events;
use crate::ai_service::message_system::processor::{EmotionSegment, MessageProcessor};
use crate::ai_service::message_system::producer::{SentenceItem, StreamProducer};
use crate::ai_service::message_system::responses::{ReplyResponse, event_names};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::tools::tool_loop::stream_with_tool_loop;
use crate::ai_service::translator::Translator;
use crate::ai_service::tts::VoiceMaker;
use crate::ai_service::types::{LineAttributeExt, LineBase, LlmMessage};
use crate::api::data_dir;
use crate::config::AppConfig;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::{RoundReply, scan_reply_shape};

/// MessageGenerator 的业务调用来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorSource {
    UserChat,
    Proactive,
    ScriptAiDialogue,
    ScriptFreeDialogue,
    EntryGreeting,
}

/// MessageGenerator 运行时依赖。
#[derive(Clone)]
pub struct GeneratorDeps {
    /// 调用本轮生成的业务来源。
    pub source: GeneratorSource,
    pub app: AppHandle,
    pub db: DatabaseConnection,
    pub game_status: Arc<Mutex<GameStatus>>,
    pub processor: Arc<MessageProcessor>,
    pub translator: Arc<Translator>,
    /// 当前生成轮次使用的 LLM 客户端快照（构建 deps 时从槽位读取）。
    pub llm: Arc<LlmClient>,
    /// 普通聊天可调用的共享工具注册表。
    pub tool_registry: Arc<ToolRegistry>,
    pub concurrency: usize,
    /// 上帝 Agent（多人自由对话编排器），`None` 时退化为单角色对话。
    pub god_agent: Option<Arc<GodAgentCore>>,
    /// 抑制 ai:thinking 事件。用于系统触发的后台生成（如入场问候）。
    pub suppress_thinking: bool,
    /// 构建 deps 时捕获的 `GameStatus.preview_generation`。写入台词前比对，
    /// 不一致说明本轮生成已过期（试玩被中止后游离任务仍在写），丢弃写入。
    pub generation: u64,
    /// 是否运行在编辑器试玩中。为 true 时回复带 `preview_gen` 标记，
    /// 前端据此丢弃中止后迟到的流式回复。
    pub is_preview: bool,
    /// 当轮附带的多模态图片（`data:image/...;base64,...` data URL）。
    /// 由「该模型支持原生识图」的对话路径设置：图片仅拼接进当轮 LLM 上下文，
    /// 不写入角色记忆，从源头控制上下文/缓存占用。
    pub transient_image: Option<String>,
    /// 本轮 user 行的下标。提示行在 `process_message` 之前写好的路径由调用方传入，
    /// 普通聊天保持 None。
    pub round_anchor_hint: Option<usize>,
    /// 本轮生成的协作式取消令牌。仅玩家主动发言的自由聊天回合注入真实令牌，
    /// 其余来源填 `CancellationToken::new()`（永不触发）。
    pub cancel_token: CancellationToken,
}

/// `process_message` 各步骤间传递的用户消息上下文。
struct UserMessageContext {
    /// 处理后的完整消息（含 temp 段）。
    processed: String,
    /// 临时消息段（如有）。
    temp: Option<String>,
    /// 插入的用户行在 line_list 中的索引。
    line_index: Option<usize>,
    /// 用户消息序号，从 1 开始，按 User 属性计数，与撤回定位一致。
    seq: Option<u32>,
}

pub struct MessageGenerator {
    deps: GeneratorDeps,
}

impl MessageGenerator {
    pub fn new(deps: GeneratorDeps) -> Self {
        Self { deps }
    }

    /// 处理一轮用户消息。返回 accumulated LLM 原始输出（便于日志 / 单测）。
    ///
    /// `None` 只表示本轮没有原始用户输入；业务调用来源由 `GeneratorDeps::source` 表示。
    /// 此时会跳过 user 行构造，直接走 `GameStatus` 的 current role memory 发起 LLM。
    ///
    /// 在多人自由对话模式下（God Agent 激活），会自动循环生成多轮 NPC 对话。
    pub async fn process_message(&self, user_message: Option<String>) -> Result<String> {
        self.process_message_with_handoff(user_message, || {}).await
    }

    /// 最后一位角色已发出收尾句且选角交还玩家时，允许输入框结束本轮等待。
    pub(crate) async fn process_message_with_handoff(
        &self,
        user_message: Option<String>,
        on_handoff: impl FnOnce(),
    ) -> Result<String> {
        // 1. 处理用户消息
        let user_ctx = self.handle_user_message(user_message.as_deref()).await?;

        // 刚发出就点停止：选角、工具推荐与生成都不要再发起 LLM 请求
        if self.deps.cancel_token.is_cancelled() {
            return Ok(String::new());
        }

        // 1.5. 场景变化检测
        self.detect_scene_change().await?;
        // 1.6. 天气变化检测：切换时只改状态，到这一轮才补旁白
        self.detect_weather_change().await?;

        // 1.7. 本轮 user 行的下标：好感度这类后台产出之后要挂回这一轮。
        // 真正的指纹在评估时再取，避免 `cleanup_temp_message` 改写玩家行后对不上。
        let recent_anchor_hint = user_ctx.line_index.or(self.deps.round_anchor_hint);

        // 2. 上帝 Agent 预处理：用户发消息时，先决定谁回应
        if user_message.is_some() {
            self.god_agent_pre_select().await?;
        }

        // 2.5 工具推荐：按设置走「不推荐 / 上帝 Agent / 静默检索」三条路之一。
        // 没有玩家发言时（主动对话）只取上一轮回复后暂存的那份。
        let tool_hint = if user_message.is_some() {
            self.tool_hint(user_message.as_deref().unwrap_or_default())
                .await
        } else {
            self.pending_tool_hint().await
        };
        // 推荐内容按临时记忆注入：与提示行同一个信封，只进本轮请求，不写台词表。
        // 工具名另走参数并进本轮工具集，两半不拆。
        if let Some(hint) = &tool_hint {
            self.deps
                .game_status
                .lock()
                .await
                .queue_temporary_memory(TemporaryMemory {
                    text: hint.text.clone(),
                    placement: TemporaryPlacement::IntoUser,
                });
        }

        // 本轮新落台词的起点：回复后推荐只取这之后的助手行，用户行与场景旁白都应排除。
        let reply_start = {
            let gs = self.deps.game_status.lock().await;
            gs.line_list.len()
        };

        // 3. 生成循环（God Agent 激活时可能多轮）
        let mut accumulated = String::new();
        let mut consecutive_npc_rounds: usize = 0;
        // 每轮的纠偏输入，供回复后处理使用。按轮记而不是统计整轮 accumulated：
        // 多人模式下它是多个角色输出的拼接。
        let mut round_replies: Vec<RoundReply> = Vec::new();
        let original_msg = user_message.as_deref().unwrap_or_default();

        loop {
            if self.deps.cancel_token.is_cancelled() {
                break;
            }
            // 取当前角色记忆（每轮重新获取，因为 current_role_id 可能已变化）
            let Some((context, recall)) = self.get_current_context(user_message.as_deref()).await?
            else {
                break;
            };
            if context.is_empty() {
                break;
            }

            // 启动 LLM 流生成
            let round_msg_seq = if consecutive_npc_rounds == 0 {
                user_ctx.seq
            } else {
                None
            };
            let before_lines = {
                let gs = self.deps.game_status.lock().await;
                gs.line_list.len()
            };
            let (round_acc, published_final) = self
                .execute_pipeline(
                    context,
                    original_msg,
                    round_msg_seq,
                    tool_hint.as_ref(),
                    recall,
                )
                .await?;
            accumulated.push_str(&round_acc);
            let landed_lines = {
                let gs = self.deps.game_status.lock().await;
                gs.line_list[before_lines.min(gs.line_list.len())..]
                    .iter()
                    .filter(|l| {
                        // 与 auto_save::is_real_dialogue 的 assistant 判据一致：
                        // 工具调用回填的行 sender 为空，不算台词
                        matches!(l.attribute(), LineAttribute::Assistant)
                            && l.base.sender_role_id.is_some()
                    })
                    .count()
            };
            // 形态取自模型原始输出，落地条数取自台词表：翻译覆写只影响行、不影响原文
            round_replies.push(RoundReply {
                landed_lines,
                shapes: scan_reply_shape(&round_acc),
            });

            // 后处理：仅第一轮清理 temp_message
            if consecutive_npc_rounds == 0 {
                self.cleanup_temp_message(&user_ctx).await?;
            }

            consecutive_npc_rounds += 1;

            // 上帝 Agent 后处理：决定下一个说话者
            let (should_continue, _next_role) =
                self.god_agent_post_select(consecutive_npc_rounds).await?;
            if !should_continue {
                if published_final
                    && landed_lines > 0
                    && !round_acc.trim().is_empty()
                    && !self.deps.cancel_token.is_cancelled()
                    && self.deps.game_status.lock().await.preview_generation == self.deps.generation
                {
                    on_handoff();
                }
                break;
            }
        }

        // 取消的回合整轮作废：收尾后处理（好感度评估、纠偏提示、回复后推荐、
        // 近期记忆落位）都不再产生任何写入或后台任务。
        if self.deps.cancel_token.is_cancelled() {
            return Ok(accumulated);
        }

        // 好感度定期评估：真实对话累计到间隔后，后台 spawn 上帝 Agent 评估，
        self.maybe_evaluate_affection(recent_anchor_hint).await;

        // 智能音乐的氛围选曲
        self.maybe_select_music().await;

        // 回复后处理扩展点
        self.maybe_correct_reply_shape(&round_replies).await;

        // 回复后工具推荐
        self.maybe_recommend_tools_after_reply(reply_start).await;

        // 近期记忆落位
        self.flush_recent_memories().await;

        Ok(accumulated)
    }

    /// 把后台工具完成通知作为仅对 LLM 可见的临时 user context 触发新一轮回复。
    #[cfg_attr(not(desktop), allow(dead_code))]
    pub async fn process_notification(&self, notification: String) -> Result<String> {
        // 调用方持有生成锁，先把待落位的近期记忆写回历史。
        self.flush_recent_memories().await;
        let Some((mut context, recall)) = self.get_current_context(None).await? else {
            return Ok(String::new());
        };
        if context.is_empty() {
            return Ok(String::new());
        }
        let message = LlmMessage::user(notification);
        recall.append_context(message.clone());
        context.push(message);
        self.execute_pipeline(context, "", None, None, recall)
            .await
            .map(|(text, _)| text)
    }

    // ============================================================
    // 生成管线（生成前的准备见 `pre.rs`，生成后的收尾见 `post.rs`）
    // ============================================================

    /// Step 3: 启动 LLM 流管道，统一处理 thinking emit 与错误分发。
    async fn execute_pipeline(
        &self,
        context: Vec<LlmMessage>,
        user_message: &str,
        user_msg_seq: Option<u32>,
        tool_hint: Option<&god_tool_hint::ToolHint>,
        recall: Arc<RecallSession>,
    ) -> Result<(String, bool)> {
        if !self.deps.suppress_thinking {
            events::emit_thinking(&self.deps.app, true);
        }

        match self
            .run_pipeline(
                context,
                user_message.to_string(),
                user_msg_seq,
                tool_hint,
                recall,
            )
            .await
        {
            Ok(acc) => {
                if !self.deps.suppress_thinking {
                    events::emit_thinking(&self.deps.app, false);
                }
                Ok(acc)
            },
            Err(e) => {
                events::emit_error(&self.deps.app, &e);
                if !self.deps.suppress_thinking {
                    events::emit_thinking(&self.deps.app, false);
                }
                Err(e)
            },
        }
    }

    async fn run_pipeline(
        &self,
        context: Vec<LlmMessage>,
        user_message: String,
        user_message_seq: Option<u32>,
        tool_hint: Option<&god_tool_hint::ToolHint>,
        recall: Arc<RecallSession>,
    ) -> Result<(String, bool)> {
        let role_name = {
            let mut gs = self.deps.game_status.lock().await;
            anyhow::ensure!(recall.matches(&gs), "当前会话已变化，取消旧请求");
            let Some(role_id) = gs.current_role_id else {
                return Err(anyhow::anyhow!("工具调用时没有当前角色"));
            };
            gs.get_role(&self.deps.db, role_id)
                .await?
                .display_name
                .clone()
        };
        // 原生多模态：把当轮图片或音频作为一条独立的用户消息拼进 LLM 上下文，
        // 仅本次请求可见，不回写记忆。放在末尾
        let context = if let Some(image) = self.deps.transient_image.clone() {
            let mut ctx = context;
            let gs_guard = self.deps.game_status.lock().await;
            let user_name = gs_guard.player.user_name.clone();
            drop(gs_guard);
            let kind = if image.starts_with("data:audio/") {
                "一段音频"
            } else {
                "一张图片"
            };
            let marker = if user_message.trim().is_empty() {
                format!("（用户「{user_name}」发来{kind}，请查看其内容。）")
            } else {
                format!("【附件】用户「{user_name}」发来{kind}，请结合其内容回复。")
            };
            let message = LlmMessage::user_with_image(marker, image);
            recall.append_context(message.clone());
            ctx.push(message);
            ctx
        } else {
            context
        };
        // 台词额度按整回合算：工具闭环每轮都会问一句「还能说几句」
        let (reply_mode, active_save_id) = {
            let gs = self.deps.game_status.lock().await;
            anyhow::ensure!(recall.matches(&gs), "当前会话已变化，取消旧请求");
            (gs.reply_length_mode(), gs.active_save_id)
        };
        // 对话标识：同一存档内恒定，供网关侧提示缓存分组与会话亲和路由；
        // 两个注入开关每次现读配置，改高级设置即时生效。
        let conversation = active_save_id.map(|save_id| {
            let app_config = AppConfig::load(&self.deps.app).unwrap_or_default();
            ConversationTag {
                id: format!("save-{save_id}"),
                use_body: app_config.prompt_cache_key,
                use_header: app_config.session_header,
            }
        });
        let tool_loop_result = stream_with_tool_loop(
            &self.deps.llm,
            &self.deps.tool_registry,
            context,
            self.deps.source,
            role_name,
            &self.deps.app,
            tool_hint.map(|hint| hint.names.as_slice()).unwrap_or(&[]),
            recall.clone(),
            reply_mode,
            conversation,
            &self.deps.cancel_token,
        )
        .await?;
        // 惰性工具闭环：工具消息在流消费过程中才逐渐收集完整。
        let tool_insert_pos = {
            let gs = self.deps.game_status.lock().await;
            gs.line_list.len()
        };
        let tool_messages = tool_loop_result.tool_messages;
        let tool_calls_seen = tool_loop_result.tool_calls_seen;
        let llm_stream = tool_loop_result.stream;

        let (sentence_tx, sentence_rx) =
            mpsc::channel::<SentenceItem>(self.deps.concurrency.max(1) * 2);
        let (publish_tx, publish_rx) =
            mpsc::channel::<PublishItem>(self.deps.concurrency.max(1) * 2);

        // producer 与 consumer 共享的思考链缓冲：累积本轮生成的完整思考文本，
        // 由最终句（is_final）的 consumer 快照并挂载到台词行与前端响应。
        let thinking_buf = Arc::new(Mutex::new(String::new()));

        // 句子序号 → 台词表行下标，供回填定位每轮前导行：
        let sentence_lines: Arc<Mutex<Vec<(usize, usize)>>> = Arc::new(Mutex::new(Vec::new()));

        // publisher：按索引顺序提交（写台词表）并发布，推进到栅栏索引时回 ack。
        // 写入放在这一侧而不是 consumer，台词表顺序才等于句子顺序。
        let mut commit_deps = SentenceDeps::from(&self.deps);
        commit_deps.sentence_lines = Some(sentence_lines.clone());
        commit_deps.recall = Some(recall.clone());
        let commit_app = self.deps.app.clone();
        let guard = PublishGuard {
            status: self.deps.game_status.clone(),
            recall: recall.clone(),
            db: self.deps.db.clone(),
            store: ling_chat_notes::NotesStore::new(data_dir()),
        };
        let publisher = tokio::spawn(async move {
            publish_ordered(publish_rx, Some(guard), move |index, resp, stamp| {
                let mut deps = commit_deps.clone();
                deps.recall_stamp = stamp;
                let app = commit_app.clone();
                async move {
                    if !add_assistant_line(&deps, &resp, Some(index)).await? {
                        return Ok(false);
                    }
                    let status = deps.game_status.lock().await;
                    if !sentence_is_current(&deps, &status) {
                        return Ok(false);
                    }
                    app.emit(event_names::AI_REPLY, &resp)
                        .map_err(anyhow::Error::from)?;
                    drop(status);
                    crate::plugin_contract::notify_reply(&resp);
                    Ok(true)
                }
            })
            .await
        });

        // consumer 池：并发处理句子
        let sentence_rx = Arc::new(Mutex::new(sentence_rx));
        let concurrency = self.deps.concurrency.max(1);
        let mut consumer_tasks = Vec::with_capacity(concurrency);
        let consumer_deps = SentenceDeps::from(&self.deps);
        for cid in 0..concurrency {
            let sdeps = consumer_deps.clone();
            let sentence_rx = sentence_rx.clone();
            let publish_tx = publish_tx.clone();
            let user_message = user_message.clone();
            let thinking_buf = thinking_buf.clone();
            consumer_tasks.push(tokio::spawn(async move {
                loop {
                    let item = {
                        let mut rx = sentence_rx.lock().await;
                        rx.recv().await
                    };
                    let Some(item) = item else {
                        break;
                    };
                    let (sentence, index, is_final, stamp) = match item {
                        SentenceItem::BeforeTools { index, ack, stamp } => {
                            // 发布器退出后丢弃栅栏（工具侧 fail-closed），不 break 以免关掉句子通道
                            let _ = publish_tx
                                .send(PublishItem::BeforeTools { index, ack, stamp })
                                .await;
                            continue;
                        },
                        SentenceItem::Reply(sentence, index, is_final, stamp) => {
                            (sentence, index, is_final, stamp)
                        },
                    };
                    let resp = match prepare_sentence(
                        &sdeps,
                        sentence,
                        &user_message,
                        is_final,
                        user_message_seq,
                        &thinking_buf,
                        &ReplyOverrides::default(),
                    )
                    .await
                    {
                        Ok(r) => r,
                        Err(e) => {
                            tracing::error!("consumer {cid} 处理句子失败: {e}");
                            None
                        },
                    };
                    let _ = publish_tx
                        .send(PublishItem::Reply {
                            index,
                            response: resp,
                            stamp,
                        })
                        .await;
                    if is_final {
                        break;
                    }
                }
            }));
        }
        drop(publish_tx);

        // producer：LLM 流 -> 句子
        let producer = StreamProducer::new(
            llm_stream,
            sentence_tx,
            self.deps.app.clone(),
            thinking_buf,
            tool_calls_seen,
            self.deps.cancel_token.clone(),
        );
        // producer 出错时收口后台任务：否则 publisher / consumer 会游离到本轮之外
        let output = match producer.run().await.context("StreamProducer 失败") {
            Ok(output) => output,
            Err(error) => {
                publisher.abort();
                for task in &consumer_tasks {
                    task.abort();
                }
                for task in consumer_tasks {
                    let _ = task.await;
                }
                let _ = publisher.await;
                return Err(error);
            },
        };
        let acc = output.accumulated;

        for t in consumer_tasks {
            let _ = t.await;
        }
        // publisher 的返回值 = 是否成功提交并发出过收尾句（`is_final`）。
        let published_final = publisher.await.unwrap_or(false);

        // 取消的回合：消费端已收口，跳过工具回填与记忆刷新，交给 chat_stop 统一回滚。
        if self.deps.cancel_token.is_cancelled() {
            return Ok((acc, false));
        }

        // 流已消费完毕：每轮工具消息与前导组都完整了，按组回填。
        let tool_rounds = std::mem::take(&mut *tool_messages.lock().await);
        let completed_turn = published_final || (!output.sent_final && !tool_rounds.is_empty());
        // 栅栏中止时工具轮可能为空，但前导行还在，仍需要按句子序号重排
        if !tool_rounds.is_empty() || !output.preamble_groups.is_empty() {
            let mut gs = self.deps.game_status.lock().await;
            // 试玩代号守卫：试玩中止后丢弃迟到回填，与 add_assistant_line 行为一致
            if gs.preview_generation == self.deps.generation && recall.matches(&gs) {
                gs.role_manager.invalidate_memory_history();
                let perceived: Vec<i32> = gs.present_role_ids.iter().copied().collect();
                let ledger = sentence_lines.lock().await.clone();
                let plan = backfill::plan_tool_backfill(
                    &gs.line_list,
                    tool_insert_pos,
                    &ledger,
                    &output.preamble_groups,
                    &tool_rounds,
                    &perceived,
                );

                // 先重排前导行（只换同一批槽位，不改变长度），再打轮次标识，
                // 最后倒序插入各轮工具块（块位置仍是原始坐标）。
                for (slot, line) in plan.reorders {
                    if let Some(target) = gs.line_list.get_mut(slot) {
                        *target = line;
                    }
                }
                for (slot, round_id) in plan.round_ids {
                    if let Some(target) = gs.line_list.get_mut(slot) {
                        target.base.round_id = Some(round_id);
                    }
                }
                for (pos, block) in plan.blocks.into_iter().rev() {
                    let pos = pos.min(gs.line_list.len());
                    gs.line_list.splice(pos..pos, block);
                }
                gs.refresh_memories(&self.deps.db).await?;
            }
        }

        if completed_turn {
            let mut gs = self.deps.game_status.lock().await;
            if gs.preview_generation == self.deps.generation {
                gs.refresh_memories_after_completed_turn(&self.deps.db)
                    .await?;
            }
        }

        // 空回复兜底：模型流没有任何正文时，主动通知前端并重置状态，
        // 否则界面会一直停在「思考中」
        if acc.trim().is_empty() {
            tracing::warn!("LLM 流未产生任何正文内容，重置前端状态");
            events::emit_error(
                &self.deps.app,
                &anyhow::anyhow!("模型没有返回任何内容，请再试一次"),
            );
        } else if !published_final {
            tracing::warn!(
                sent_final = output.sent_final,
                "本轮没有成功发布收尾句，仅复位前端状态"
            );
            events::emit_status_reset(&self.deps.app);
        }

        Ok((acc, published_final))
    }
}

// ============================================================
// 有序发布
// ============================================================

/// 投递到 publisher 的工作项。
#[allow(clippy::large_enum_variant)]
pub(super) enum PublishItem {
    Reply {
        index: usize,
        response: Option<ReplyResponse>,
        stamp: Option<RecallStamp>,
    },
    BeforeTools {
        index: usize,
        ack: oneshot::Sender<bool>,
        stamp: Option<RecallStamp>,
    },
}

impl PublishItem {
    fn stamp(&self) -> Option<&RecallStamp> {
        match self {
            Self::Reply { stamp, .. } | Self::BeforeTools { stamp, .. } => stamp.as_ref(),
        }
    }

    fn index(&self) -> usize {
        match self {
            Self::Reply { index, .. } | Self::BeforeTools { index, .. } => *index,
        }
    }
}

pub(super) struct PublishGuard {
    status: Arc<Mutex<GameStatus>>,
    recall: Arc<RecallSession>,
    db: DatabaseConnection,
    store: ling_chat_notes::NotesStore,
}

/// 按索引顺序提交并发布；栅栏在其索引被推进到时回传此前是否提交并发布过回复。
pub(super) async fn publish_ordered<F, Fut>(
    mut rx: mpsc::Receiver<PublishItem>,
    guard: Option<PublishGuard>,
    mut commit_and_emit: F,
) -> bool
where
    F: FnMut(usize, ReplyResponse, Option<RecallStamp>) -> Fut + Send,
    Fut: Future<Output = Result<bool>> + Send,
{
    let mut next_index = 0usize;
    let mut reply_before_fence = false;
    let mut pending: HashMap<usize, PublishItem> = HashMap::new();
    while let Some(item) = rx.recv().await {
        pending.insert(item.index(), item);
        while let Some(item) = pending.remove(&next_index) {
            next_index += 1;
            // 翻译或语音处理可能晚于上下文变化，发布前再校验任务来源。
            if let Some(guard) = &guard {
                if item
                    .stamp()
                    .is_none_or(|stamp| !guard.recall.is_current(stamp))
                {
                    continue;
                }
                if let Err(error) = guard.recall.validate(&guard.db, &guard.store).await {
                    tracing::warn!("发送前记忆来源复核失败: {error}");
                    return false;
                }
                let status = guard.status.lock().await;
                if !guard.recall.matches(&status) {
                    return false;
                }
                if item
                    .stamp()
                    .is_none_or(|stamp| !guard.recall.is_current(stamp))
                {
                    continue;
                }
                if let PublishItem::BeforeTools { ack, .. } = item {
                    let _ = ack.send(reply_before_fence);
                    reply_before_fence = false;
                    continue;
                }
            }
            match item {
                PublishItem::Reply {
                    index,
                    response: Some(resp),
                    stamp,
                } => {
                    let is_final = resp.is_final;
                    match commit_and_emit(index, resp, stamp).await {
                        Ok(true) => {},
                        Ok(false) => return false,
                        Err(e) => {
                            tracing::warn!("提交或发布 ai:reply 失败: {e:#}");
                            return false;
                        },
                    }
                    reply_before_fence = true;
                    if is_final {
                        return true;
                    }
                },
                PublishItem::Reply { response: None, .. } => {},
                PublishItem::BeforeTools { ack, .. } => {
                    let _ = ack.send(reply_before_fence);
                    reply_before_fence = false;
                },
            }
        }
    }
    false
}

// ============================================================
// 句子准备与提交
// ============================================================

/// 句子序号 → 台词表行下标。
pub type SentenceLineLedger = Arc<Mutex<Vec<(usize, usize)>>>;

/// `consume_sentence` 的最小依赖集。仅含句子处理真正用到的字段，
/// 不要求 LLM / 工具，剧本 `dialogue` 事件可在未配置模型时直接构建。
#[derive(Clone)]
pub struct SentenceDeps {
    pub processor: Arc<MessageProcessor>,
    pub translator: Arc<Translator>,
    pub game_status: Arc<Mutex<GameStatus>>,
    pub db: DatabaseConnection,
    /// 试玩代号（写入守卫用）。非试玩时传入当前值即可，守卫恒等。
    pub generation: u64,
    pub is_preview: bool,
    /// 「这一句正文落成了台词表第几行」的台账（句子序号 → 行下标）。
    pub sentence_lines: Option<SentenceLineLedger>,
    /// 当前回合的共享会话，剧本固定台词不经过检索时为空。
    pub recall: Option<Arc<RecallSession>>,
    /// 句子生成时的固定来源，不能随着共享会话更新而改标。
    pub recall_stamp: Option<RecallStamp>,
}

impl From<&GeneratorDeps> for SentenceDeps {
    fn from(d: &GeneratorDeps) -> Self {
        Self {
            processor: d.processor.clone(),
            translator: d.translator.clone(),
            game_status: d.game_status.clone(),
            db: d.db.clone(),
            generation: d.generation,
            is_preview: d.is_preview,
            sentence_lines: None,
            recall: None,
            recall_stamp: None,
        }
    }
}

/// 剧本固定台词（dialogue 事件）对 `consume_sentence` 构建响应的覆盖字段。
/// 生成路径用默认值，不覆盖任何字段。
#[derive(Default, Clone)]
pub struct ReplyOverrides {
    pub display_name: Option<String>,
    pub display_subtitle: Option<String>,
    pub duration: Option<f64>,
}

/// 剧本固定台词的完整入口：准备一条台词，随后按给定顺序写入台词表。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn consume_sentence(
    deps: &SentenceDeps,
    sentence: String,
    sentence_index: Option<usize>,
    user_message: &str,
    is_final: bool,
    user_message_seq: Option<u32>,
    thinking_buf: &Mutex<String>,
    overrides: &ReplyOverrides,
) -> Result<Option<ReplyResponse>> {
    let Some(response) = prepare_sentence(
        deps,
        sentence,
        user_message,
        is_final,
        user_message_seq,
        thinking_buf,
        overrides,
    )
    .await?
    else {
        return Ok(None);
    };
    // 代号已切换（试玩中止/读档）时不把这条过期回复交给调用方
    if !add_assistant_line(deps, &response, sentence_index).await? {
        return Ok(None);
    }
    Ok(Some(response))
}

/// 只做句子准备：解析 → 富化（翻译/TTS）→ 构建响应 → 终句挂思考链。
async fn prepare_sentence(
    deps: &SentenceDeps,
    sentence: String,
    user_message: &str,
    is_final: bool,
    user_message_seq: Option<u32>,
    thinking_buf: &Mutex<String>,
    overrides: &ReplyOverrides,
) -> Result<Option<ReplyResponse>> {
    if sentence.is_empty() {
        return Ok(None);
    }

    // 1. 解析情绪分段
    let mut segments = parse_segments(deps, &sentence);
    if segments.is_empty() {
        return Ok(None);
    }

    // 2. 富化：翻译 + 语音
    let speaker = {
        let gs = deps.game_status.lock().await;
        Speaker::capture(&gs, gs.current_role_id)
    };
    enrich_segments(&deps.translator, &speaker, &mut segments).await?;

    // 3. 构建前端响应
    let mut response = build_reply_response(
        speaker,
        &segments,
        user_message,
        is_final,
        user_message_seq,
        overrides,
    );
    response.preview_gen = deps.is_preview.then_some(deps.generation);

    // 3.5 最终句：快照本轮思考链，挂载到响应与台词行（供历史对话展示思考过程）
    if is_final {
        let thinking = thinking_buf.lock().await;
        if !thinking.is_empty() {
            response.thinking = Some(thinking.clone());
        }
    }

    Ok(Some(response))
}

/// Step A: 解析并分类情绪片段。
fn parse_segments(deps: &SentenceDeps, sentence: &str) -> Vec<EmotionSegment> {
    let segments = deps
        .processor
        .parse_and_classify_emotional_segments(sentence);
    if segments.is_empty() {
        tracing::warn!("AI 回复格式错误（未找到情绪 tag）");
    }
    segments
}

/// 返回当前 TTS 需要的目标翻译语言。
fn tts_translation_language(tts_type: &str, voice_lang: &str) -> Option<&'static str> {
    match (tts_type, voice_lang) {
        ("gsv" | "opentts" | "sbv2" | "fishs2", "en") => Some("en"),
        ("indextts2", "en") => Some("en"),
        ("indextts2", "es") => Some("es"),
        ("indextts2", "ar") => Some("ar"),
        ("gsv" | "opentts", "ko") => Some("ko"),
        ("cosyvoice", "en") => Some("en"),
        ("cosyvoice", "ko") => Some("ko"),
        ("cosyvoice", "de") => Some("de"),
        ("cosyvoice", "fr") => Some("fr"),
        ("cosyvoice", "ru") => Some("ru"),
        ("cosyvoice", "pt") => Some("pt"),
        _ => None,
    }
}

/// 判断文本是否适合作为日语 TTS 输入。
fn looks_like_japanese(text: &str) -> bool {
    let has_kana = text
        .chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}'));
    let has_cjk = text
        .chars()
        .any(|c| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'));
    let has_ascii_letters = text.chars().any(|c| c.is_ascii_alphabetic());

    has_kana || (has_cjk && !has_ascii_letters)
}

/// 切回日语后，检测并修复上一次英语模式残留的译文。
fn needs_japanese_translation(segments: &[EmotionSegment]) -> bool {
    segments.iter().any(|segment| {
        !segment.following_text.trim().is_empty()
            && !looks_like_japanese(segment.japanese_text.trim())
    })
}

/// 同一句的显示身份和语音配置在翻译前一起捕获，允许其他角色随后接话。
pub(crate) struct Speaker {
    role_id: Option<i32>,
    name: Option<String>,
    voice: Option<VoiceMaker>,
    tts_type: String,
    language: String,
}

impl Speaker {
    pub(crate) fn capture(gs: &GameStatus, role_id: Option<i32>) -> Self {
        let role = role_id.and_then(|id| gs.role_manager.get_loaded(id));
        Self {
            role_id,
            name: role.and_then(|r| r.display_name.clone()),
            voice: role.and_then(|r| r.voice_maker.clone()),
            tts_type: role
                .and_then(|r| r.settings.tts_type.clone())
                .unwrap_or_default(),
            language: role
                .and_then(|r| r.settings.voice_lang.clone())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn has_voice(&self) -> bool {
        self.voice.is_some()
    }
}

/// Step B: 翻译与语音生成。
pub(crate) async fn enrich_segments(
    translator: &Translator,
    speaker: &Speaker,
    segments: &mut [EmotionSegment],
) -> Result<()> {
    let voice_lang = speaker.language.as_str();
    let translation_language =
        tts_translation_language(&speaker.tts_type, voice_lang).or_else(|| {
            if voice_lang == "ja" && needs_japanese_translation(segments) {
                Some("ja")
            } else {
                None
            }
        });

    if let Some(target_lang) = translation_language {
        let translated = translator
            .translate_segments_to(segments, true, target_lang)
            .await?;
        if !translated {
            // 目标语言翻译失败时不要回退朗读主模型附带的其他语言译文。
            for segment in segments.iter_mut() {
                segment.japanese_text.clear();
            }
        }
    }

    if let Some(vm) = &speaker.voice {
        vm.generate_voice_files(segments).await;
    }

    Ok(())
}

/// Step C: 构建 ReplyResponse（含角色信息填充）。
pub(crate) fn build_reply_response(
    speaker: Speaker,
    segments: &[EmotionSegment],
    user_message: &str,
    is_final: bool,
    user_message_seq: Option<u32>,
    overrides: &ReplyOverrides,
) -> ReplyResponse {
    let first = &segments[0];
    // 工具刚切换角色时即使资料尚未载入，也要保留角色编号供前端加载。
    let character = speaker.name.or_else(|| first.character.clone());
    let role_id = speaker.role_id.or(first.role_id);

    let mut response = ReplyResponse::new_reply();
    response.character = character;
    response.role_id = role_id;
    response.emotion = if !first.predicted.is_empty() {
        first.predicted.clone()
    } else {
        first.original_tag.clone()
    };
    response.original_tag = first.original_tag.clone();
    response.message = first.following_text.clone();
    response.tts_text = if first.japanese_text.is_empty() {
        None
    } else {
        Some(first.japanese_text.clone())
    };
    response.motion_text = if first.motion_text.is_empty() {
        None
    } else {
        Some(first.motion_text.clone())
    };
    response.audio_file = if first.voice_file.is_empty() {
        None
    } else {
        let p = std::path::Path::new(&first.voice_file);
        if p.exists() {
            p.file_name().map(|n| n.to_string_lossy().to_string())
        } else {
            None
        }
    };
    response.original_message = user_message.to_string();
    response.is_final = is_final;
    response.user_message_seq = user_message_seq;
    // 固定台词覆盖：dialogue 事件传入显示名/副标题/时长，生成路径全为默认值
    if let Some(dn) = &overrides.display_name {
        response.display_name = Some(dn.clone());
    }
    if let Some(ds) = &overrides.display_subtitle {
        response.display_subtitle = Some(ds.clone());
    }
    response.duration = overrides.duration.unwrap_or(-1.0);

    response
}

pub(crate) fn assistant_line(response: &ReplyResponse) -> LineBase {
    LineBase {
        content: response.message.clone(),
        sender_role_id: response.role_id,
        original_emotion: Some(response.original_tag.clone()),
        predicted_emotion: Some(response.emotion.clone()),
        tts_content: response.tts_text.clone(),
        action_content: response.motion_text.clone(),
        audio_file: response.audio_file.clone(),
        thinking: response.thinking.clone(),
        // 优先使用覆盖的显示名（dialogue 事件），生成路径 display_name 为 None 时回退角色名
        display_name: response.display_name.clone().or(response.character.clone()),
        attribute: LineAttributeExt(LineAttribute::Assistant),
        ..Default::default()
    }
}

/// Step D: 将 assistant LINE 写入 GameStatus；返回 false 表示会话已过期，没有写入。
async fn add_assistant_line(
    deps: &SentenceDeps,
    response: &ReplyResponse,
    sentence_index: Option<usize>,
) -> Result<bool> {
    // 代号校验与写入共用一次加锁：校验通过后不会再被读档/切角色插进来
    let mut gs = deps.game_status.lock().await;
    if !sentence_is_current(deps, &gs) {
        return Ok(false);
    }
    gs.add_line(&deps.db, assistant_line(response)).await?;
    // 台账：这一句落成了哪一行。提交阶段串行写入，行下标单调递增，不会错位。
    if let (Some(ledger), Some(index)) = (&deps.sentence_lines, sentence_index) {
        ledger.lock().await.push((index, gs.line_list.len() - 1));
    }
    Ok(true)
}

fn sentence_is_current(deps: &SentenceDeps, status: &GameStatus) -> bool {
    status.preview_generation == deps.generation
        && deps.recall_stamp.as_ref().is_none_or(|stamp| {
            stamp.matches(status)
                && deps
                    .recall
                    .as_ref()
                    .is_none_or(|recall| recall.is_current(stamp))
        })
}
