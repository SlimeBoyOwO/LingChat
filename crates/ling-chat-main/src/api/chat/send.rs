use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ChatCancelHandle;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::god_agent::capabilities::audio::deliver_audio;
use crate::ai_service::god_agent::capabilities::vision::{ImageIntent, deliver_image};
use crate::ai_service::god_agent::director::schedule::ChatUnit;
use crate::ai_service::llm::provider_config::{native_audio_enabled, resolve_audio_provider};
use crate::ai_service::message_system::events;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::config::AppConfig;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::PromptRole;

use super::attachment::{Attachment, attachment_names, load_attachments};
use super::debug::handle_debug_command;
use super::rollback::{
    clear_cancel_slot, rollback_to_snapshot, round_left_no_reply, to_init_lines,
};

/// 发送玩家消息，进入正常对话生成流程。`attachments` 为本地文件路径（图片 / 音频 / 文本）。
#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    text: String,
    screenshot_base64: Option<String>,
    attachments: Option<Vec<String>>,
    director_unit: Option<String>,
    director_interaction: Option<bool>,
) -> Result<(), String> {
    let paths = attachments.unwrap_or_default();
    let mut text = text.trim().to_string();

    // --- 调试指令处理 ---
    if paths.is_empty() && text.starts_with('/') {
        return handle_debug_command(&app, &text).await;
    }

    let mut image = decode_screenshot(screenshot_base64);
    let mut files = load_attachments(&paths)?;
    if let Some(pos) = files
        .iter()
        .position(|f| matches!(f, Attachment::Image { .. }))
    {
        if image.is_some() {
            return Err("每条消息最多附带 1 张图片".to_string());
        }
        if let Attachment::Image { bytes } = files.remove(pos) {
            image = Some(bytes);
        }
    }
    let has_audio = files.iter().any(|f| matches!(f, Attachment::Audio { .. }));
    let native_audio = image.is_none() && native_audio_enabled(&app);
    if has_audio && !native_audio && resolve_audio_provider(&app).is_none() {
        return Err("未配置音频识别模型，请在大模型管理中指定「音频识别」角色".to_string());
    }

    if text.is_empty() {
        if paths.is_empty() {
            return Err("消息内容不能为空".to_string());
        }
        text = format!("（发送了文件：{}）", attachment_names(&paths).join("、"));
    }

    let unit = director_unit.map(|id| (id, director_interaction.unwrap_or(false)));
    dispatch_chat_turn(app, Some(text), image, files, None, unit).await
}

#[tauri::command]
pub async fn send_system_message(
    app: AppHandle,
    text: String,
    screenshot_base64: Option<String>,
) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("消息内容不能为空".to_string());
    }

    dispatch_chat_turn(
        app,
        None,
        decode_screenshot(screenshot_base64),
        Vec::new(),
        Some(text),
        None,
    )
    .await
}

fn decode_screenshot(screenshot_base64: Option<String>) -> Option<Vec<u8>> {
    screenshot_base64
        .and_then(|b64| base64::Engine::decode(&base64::prelude::BASE64_STANDARD, b64).ok())
}

struct UnitAdmission<'a> {
    units: &'a watch::Sender<Option<ChatUnit>>,
    pending_id: Option<&'a str>,
}

impl<'a> UnitAdmission<'a> {
    fn register(
        units: &'a watch::Sender<Option<ChatUnit>>,
        id: &'a str,
        generation: u64,
        director_interaction: bool,
    ) -> Result<Self, String> {
        let registered = units.send_if_modified(|active| {
            if active.as_ref().is_some_and(|unit| unit.generation == generation) { return false; }
            *active = Some(ChatUnit {
            id: id.to_owned(),
            generation,
            director_interaction,
            generated: None,
            at_boundary: false,
            choice_answered: false,
            cancelled: false,
            });
            true
        });
        if !registered { return Err("当前聊天单元尚未完成".into()); }
        Ok(Self { units, pending_id: Some(id) })
    }
}

impl Drop for UnitAdmission<'_> {
    fn drop(&mut self) {
        let Some(id) = self.pending_id else { return; };
        self.units.send_if_modified(|unit| {
            if unit.as_ref().is_some_and(|active| active.id == id) {
                *unit = None;
                return true;
            }
            false
        });
    }
}

/// 一轮对话的公共流程：截图处理 → 组装生成依赖 → 入队生成。
async fn dispatch_chat_turn(
    app: AppHandle,
    text: Option<String>,
    image: Option<Vec<u8>>,
    attachments: Vec<Attachment>,
    preamble: Option<String>,
    unit: Option<(String, bool)>,
) -> Result<(), String> {
    let state = app.state::<AppState>();

    let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm)
        .await
        .ok_or_else(|| "LLM 未配置，请在设置中配置 API Key 和模型".to_string())?;

    let concurrency = AppConfig::load(&app)
        .map(|c| c.consumers as usize)
        .unwrap_or(1)
        .max(1);

    let game_status = {
        let svc = state.ai_service.lock().await;
        svc.game_status.clone()
    };

    let (user_name, is_first_user_line, preview_generation, free_chat) = {
        let gs = game_status.lock().await;
        let first = gs.script_status.is_none()
            && !gs
                .line_list
                .iter()
                .any(|l| matches!(l.attribute(), LineAttribute::User));
        (gs.player.user_name.clone(), first, gs.preview_generation, gs.script_status.is_none())
    };
    let director = state.god_agent.clone();
    if free_chat && unit.is_none() && director.as_ref().is_some_and(|core| {
        core.director.unit.borrow().as_ref().is_some_and(|u| u.generation == preview_generation)
    }) { return Err("当前聊天单元尚未完成".into()); }

    let mut admission = match (free_chat, director.as_ref(), unit.as_ref()) {
        (true, Some(core), Some((id, director_interaction))) => Some(UnitAdmission::register(
            &core.director.unit, id, preview_generation, *director_interaction,
        )?),
        _ => None,
    };

    // 当轮附带的多模态图片 data URL（原生识图路径专用，不写入记忆）
    let mut transient_image: Option<String> = None;

    // 本轮的取消入口与回滚锚点：在发出思考之前就占住停止槽位，
    // 避免识图或排队期间出现「已显示思考、停止却取不到句柄」的窗口。
    let cancel_token = CancellationToken::new();
    let snapshot_len = Arc::new(AtomicUsize::new(usize::MAX));
    *state.chat_cancel.lock().await = Some(ChatCancelHandle {
        token: cancel_token.clone(),
        snapshot_len: snapshot_len.clone(),
    });

    // 发送思考事件
    events::emit_thinking(&app, true);

    // 图片交给识图投递决定：原生识图当轮直发（不写记忆），否则转述成旁白台词。
    // 旁白推迟到回滚锚点之后写入，停止或失败时才能连同本轮一起撤销。
    let mut narrations: Vec<String> = Vec::new();
    let mut image_recognized = false;
    if let Some(image_bytes) = image {
        let delivery = deliver_image(
            &app,
            &image_bytes,
            ImageIntent::ChatScreenshot {
                user_name: &user_name,
                user_text: text.as_deref().unwrap_or_default(),
            },
        )
        .await;

        image_recognized = delivery.attach.is_some() || delivery.text.is_some();
        transient_image = delivery.attach;
        narrations.extend(delivery.text);
    }

    // 音频在原生附件槽位空着时可直发，否则转述；文本直接成为旁白
    for attachment in attachments {
        match attachment {
            Attachment::Audio {
                name,
                bytes,
                format,
            } => {
                let delivery = deliver_audio(
                    &app,
                    &bytes,
                    &format,
                    &name,
                    &user_name,
                    text.as_deref().unwrap_or_default(),
                    transient_image.is_none(),
                )
                .await;
                match delivery {
                    Ok(delivery) => {
                        if delivery.attach.is_some() {
                            transient_image = delivery.attach;
                        }
                        narrations.extend(delivery.text);
                    },
                    Err(e) => tracing::error!("音频附件「{name}」投递失败: {e}"),
                }
            },
            Attachment::Text { name, content } => {
                narrations.push(format!(
                    "{user_name} 发来了文件「{name}」，内容如下：\n{content}"
                ));
            },
            Attachment::Image { .. } => {},
        }
    }

    // game_status / db 随后会被移入 deps，系统台词落库要用，先留一份句柄
    let preamble_gs = game_status.clone();
    let preamble_db = state.db.clone();

    let deps = GeneratorDeps {
        source: GeneratorSource::UserChat,
        app: app.clone(),
        db: state.db.clone(),
        game_status,
        processor: state.chat.processor.clone(),
        translator: state.chat.translator.clone(),
        llm,
        tool_registry: state.tool_registry.clone(),
        concurrency,
        god_agent: state.god_agent.clone(),
        suppress_thinking: false,
        generation: preview_generation,
        is_preview: false,
        transient_image,
        round_anchor_hint: None,
        cancel_token: cancel_token.clone(),
    };

    // Notify proactive system of user input
    if let Some(proactive) = &state.proactive_system {
        let proactive_clone = proactive.clone();
        tokio::spawn(async move {
            let mut sys = proactive_clone.lock().await;
            sys.on_user_message_received().await;
        });
    }

    // 成就触发检查
    let achievement_manager = state.achievement_manager.clone();
    let app_handle = app.clone();
    let trigger_text = text.clone().unwrap_or_default();
    tokio::spawn(async move {
        let mut mgr = achievement_manager.lock().await;
        let mut unlocks =
            crate::achievements::triggers::AchievementTriggerHandler::handle_user_message(
                &trigger_text,
                &mut mgr,
            );
        if is_first_user_line {
            unlocks.extend(
                crate::achievements::triggers::AchievementTriggerHandler::handle_first_user_line(
                    &trigger_text,
                    &mut mgr,
                ),
            );
        }
        for achievement in unlocks {
            if let Err(e) = app_handle.emit("achievement:unlocked", &achievement) {
                tracing::error!("发送成就事件失败: {}", e);
            }
        }
    });

    // 冒险解锁检查
    let adventure_db = state.db.clone();
    let adventure_ai_service = state.ai_service.clone();
    let adventure_ach_mgr = state.achievement_manager.clone();
    let adventure_app = app.clone();
    tokio::spawn(async move {
        let newly_unlocked = {
            let service = adventure_ai_service.lock().await;
            let adventures: Vec<&crate::ai_service::types::ScriptStatus> = service
                .script_manager
                .get_all_adventures()
                .into_iter()
                .collect();
            let gs = service.game_status.lock().await;
            let ach_mgr = adventure_ach_mgr.lock().await;
            crate::adventures::trigger::check_all_adventures(
                &adventure_db,
                &ach_mgr,
                &gs,
                &adventures,
            )
            .unwrap_or_default()
        };
        for info in &newly_unlocked {
            let _ = adventure_app.emit("adventure:unlocked", info);
        }
    });

    if let Some(admission) = admission.as_mut() {
        admission.pending_id = None;
    }
    drop(admission);
    let generator = MessageGenerator::new(deps);
    let gen_lock = state.generation_lock.clone();
    let chat_cancel = state.chat_cancel.clone();

    tokio::spawn(async move {
        let _lock = gen_lock.lock().await;
        let stale_unit = unit.as_ref().zip(director.as_ref()).is_some_and(|((id, _), core)| {
            core.director.unit.borrow().as_ref().is_none_or(|active| active.id != *id || active.cancelled)
        });
        if cancel_token.is_cancelled() || stale_unit {
            clear_cancel_slot(&chat_cancel, &snapshot_len).await;
            drop(_lock);
            finish_director_unit(&app, unit, false);
            return;
        }

        // 抢到生成锁后重新认领槽位：排队期间可能被后来的回合覆盖，
        // 这里保证停止入口始终命中真正在跑的那一轮。
        let cancel_watch = cancel_token.clone();
        *chat_cancel.lock().await = Some(ChatCancelHandle {
            token: cancel_token.clone(),
            snapshot_len: snapshot_len.clone(),
        });

        // 上一轮生成期间插件攒下的旁白先补进来，按发生顺序排在本轮输入之前。
        {
            let mut gs = preamble_gs.lock().await;
            gs.flush_pending_prompt_lines(&preamble_db).await;
            // 上一轮评估排队的近期记忆，赶在玩家消息落库之前落位。
            gs.flush_recent_memories(&preamble_db).await;
            // 回滚锚点：本轮的截图旁白、系统台词、玩家消息与助手台词都写在这一条之后。
            let anchor = gs.line_list.len();
            snapshot_len.store(anchor, Ordering::SeqCst);
        }

        // 排队或识图期间已被停止：锚点已定，不再写任何内容，直接收尾
        if cancel_token.is_cancelled() {
            clear_cancel_slot(&chat_cancel, &snapshot_len).await;
            drop(_lock);
            finish_director_unit(&app, unit, false);
            return;
        }

        // 识图与附件旁白：锚点之后写入，停止或失败回滚时一并撤销
        for narration in narrations {
            let mut gs = preamble_gs.lock().await;
            if let Err(e) = gs
                .add_line(
                    &preamble_db,
                    PromptLine::new(PromptRole::Narrator, narration.as_str()).into_base(),
                )
                .await
            {
                tracing::error!("写入附件旁白失败: {e:#}");
            }
        }

        // 系统台词先于本轮玩家消息落库；sender_role_id 保持 None，不计入玩家消息序号。
        if let Some(content) = preamble {
            let mut gs = preamble_gs.lock().await;
            let line = PromptLine::new(PromptRole::System, content).into_base();
            if let Err(e) = gs.add_line(&preamble_db, line).await {
                tracing::error!("写入系统台词失败: {:#}", e);
            }
        }

        let had_user_input = text.is_some();
        let result = generator.process_message(text).await;

        // 玩家回合没有产出任何助手内容（出错或空回复）：把台词表回滚到锚点，
        // 让前端恢复输入。主动取消由 chat_stop 统一回滚，这里不重复处理。
        let mut rolled_back = None;
        if had_user_input && !cancel_watch.is_cancelled() {
            let failed = match &result {
                Err(_) => true,
                // 无正文（api 0 回复），或正文切分后没落下任何真实台词：都算本轮失败
                Ok(acc) => {
                    acc.trim().is_empty()
                        || round_left_no_reply(&preamble_gs, snapshot_len.load(Ordering::SeqCst))
                            .await
                },
            };
            if failed {
                let snapshot = snapshot_len.load(Ordering::SeqCst);
                let mut gs = preamble_gs.lock().await;
                if snapshot != usize::MAX && snapshot < gs.line_list.len() {
                    if let Err(e) = rollback_to_snapshot(&mut gs, &preamble_db, snapshot).await {
                        tracing::error!("生成失败后回滚台词表失败: {e}");
                    }
                }
                rolled_back = Some(to_init_lines(&gs.line_list));
            }
        }

        match &result {
            Ok(acc) => tracing::info!("消息生成完成，长度: {}", acc.len()),
            Err(e) => tracing::error!("消息生成失败: {:#}", e),
        }

        if let (Ok(acc), None) = (&result, &rolled_back) {
            let state = app.state::<AppState>();
            let unlocked = {
                let mut mgr = state.achievement_manager.lock().await;
                crate::achievements::triggers::AchievementTriggerHandler::handle_ai_reply(
                    acc, &mut mgr,
                )
            };
            if let Some(achievement) = unlocked {
                let _ = app.emit("achievement:unlocked", &achievement);
            }
            if image_recognized {
                crate::achievements::unlock_by_id(&app, "first_vision").await;
            }
        }

        // 槽位里仍是本轮才清空，避免误删下一轮刚装上的句柄。
        clear_cancel_slot(&chat_cancel, &snapshot_len).await;

        let success = result.is_ok() && rolled_back.is_none() && !cancel_watch.is_cancelled();
        if let Some(lines) = rolled_back {
            events::emit_thinking(&app, false);
            if let Err(e) = app.emit("chat:turn_failed", serde_json::json!({ "lines": lines })) {
                tracing::error!("发送回合失败事件失败: {e}");
            }
        }
        drop(_lock);
        finish_director_unit(&app, unit, success);
    });

    Ok(())
}

fn finish_director_unit(app: &AppHandle, unit: Option<(String, bool)>, success: bool) {
    let Some((id, _)) = unit else { return; };
    if let Some(core) = &app.state::<AppState>().god_agent {
        core.director.unit.send_if_modified(|active| {
            let Some(current) = active.as_mut().filter(|u| u.id == id) else { return false; };
            if current.cancelled { *active = None; } else { current.generated = Some(success); }
            true
        });
    }
    let _ = app.emit_to("main", "director:unit-generated", serde_json::json!({"id": id, "success": success}));
}
