use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use regex::Regex;
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ChatCancelHandle;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::llm::provider_config::{native_audio_enabled, resolve_audio_provider};
use crate::ai_service::message_system::events;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::ai_service::message_system::processor::EmotionSegment;
use crate::ai_service::screen_analyzer::{
    ImageDelivery, ImageIntent, deliver_audio, deliver_image,
};
use crate::ai_service::tts::local::LocalTtsState;
use crate::ai_service::types::GameLine;
use crate::api::game::{GameLineInit, compute_user_message_seqs};
use crate::config::AppConfig;
use crate::db::entities::line::LineAttribute;
use crate::db::managers::save_repo::SaveRepo;
use crate::utils::prompt::{PromptRole, REPLY_LENGTH_VAR_KEY, ReplyLengthMode};

/// 发送玩家消息，进入正常对话生成流程。`attachments` 为本地文件路径（图片 / 音频 / 文本）。
#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    text: String,
    screenshot_base64: Option<String>,
    attachments: Option<Vec<String>>,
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

    dispatch_chat_turn(app, Some(text), image, files, None).await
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
    )
    .await
}

fn decode_screenshot(screenshot_base64: Option<String>) -> Option<Vec<u8>> {
    screenshot_base64
        .and_then(|b64| base64::Engine::decode(&base64::prelude::BASE64_STANDARD, b64).ok())
}

/// 聊天附件：图片走识图投递，音频走音频投递，文本直接作为旁白。
enum Attachment {
    Image {
        bytes: Vec<u8>,
    },
    Audio {
        name: String,
        bytes: Vec<u8>,
        format: String,
    },
    Text {
        name: String,
        content: String,
    },
}

const MAX_ATTACHMENTS: usize = 3;
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_AUDIO_BYTES: u64 = 30 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 2000;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "amr"];
const TEXT_EXTS: &[&str] = &[
    "txt", "md", "json", "csv", "log", "yaml", "yml", "toml", "xml", "ini",
];
const VIDEO_EXTS: &[&str] = &["mp4", "mov", "webm", "mkv", "avi"];

fn attachment_names(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone())
        })
        .collect()
}

/// 按扩展名读取并校验附件；任何一个不合规都整体拒绝，避免半途发出。
fn load_attachments(paths: &[String]) -> Result<Vec<Attachment>, String> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(format!("每条消息最多附带 {MAX_ATTACHMENTS} 个文件"));
    }
    let mut out = Vec::with_capacity(paths.len());
    for (path, name) in paths.iter().zip(attachment_names(paths)) {
        let ext = std::path::Path::new(path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let ext = ext.as_str();
        if VIDEO_EXTS.contains(&ext) {
            return Err("暂不支持视频识别".to_string());
        }
        let (limit, label) = if IMAGE_EXTS.contains(&ext) {
            (MAX_IMAGE_BYTES, "图片")
        } else if AUDIO_EXTS.contains(&ext) {
            (MAX_AUDIO_BYTES, "音频")
        } else if TEXT_EXTS.contains(&ext) {
            (MAX_TEXT_BYTES, "文本")
        } else {
            return Err(format!("不支持的文件类型「{name}」"));
        };
        let size = std::fs::metadata(path)
            .map_err(|e| format!("无法读取文件「{name}」：{e}"))?
            .len();
        if size > limit {
            let limit_mb = limit / 1024 / 1024;
            return Err(format!("{label}「{name}」超过 {limit_mb} MB 上限"));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取文件「{name}」：{e}"))?;
        out.push(match label {
            "图片" => Attachment::Image { bytes },
            "音频" => Attachment::Audio {
                name,
                bytes,
                format: ext.to_string(),
            },
            _ => {
                let text = String::from_utf8_lossy(&bytes);
                let mut content: String = text.chars().take(MAX_TEXT_CHARS).collect();
                if text.chars().nth(MAX_TEXT_CHARS).is_some() {
                    content.push_str("……（后文已截断）");
                }
                Attachment::Text { name, content }
            },
        });
    }
    let images = out
        .iter()
        .filter(|a| matches!(a, Attachment::Image { .. }))
        .count();
    if images > 1 {
        return Err("每条消息最多附带 1 张图片".to_string());
    }
    Ok(out)
}

fn reply_length_adjustable(gs: &GameStatus) -> bool {
    gs.script_status.is_none() && gs.current_role_id.is_some() && !gs.line_list.is_empty()
}

#[tauri::command]
pub async fn get_reply_length_mode(app: AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<AppState>();
    // 试玩会话整个 GameStatus 都会在结束时还原，此时读取的档位没有意义
    if state.pending_preview_restore.lock().await.is_some() {
        return Ok(None);
    }
    let svc = state.ai_service.lock().await;
    let gs = svc.game_status.lock().await;
    if !reply_length_adjustable(&gs) {
        return Ok(None);
    }
    Ok(Some(gs.reply_length_mode().as_str().to_string()))
}

#[tauri::command]
pub async fn set_reply_length_mode(app: AppHandle, mode: String) -> Result<String, String> {
    let new_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "short" => ReplyLengthMode::Short,
        "normal" => ReplyLengthMode::Normal,
        "free" => ReplyLengthMode::Free,
        other => return Err(format!("未知的回复台词数量档位：{other}")),
    };

    let state = app.state::<AppState>();
    // 试玩会话会整体快照并还原 GameStatus，此时写入注定被回滚，直接拒绝
    if state.pending_preview_restore.lock().await.is_some() {
        return Err("剧本编辑器试玩中无法调整回复台词数量".to_string());
    }

    let svc = state.ai_service.lock().await;
    let mut gs = svc.game_status.lock().await;

    if gs.script_status.is_some() {
        return Err("剧本模式下无法调整回复台词数量".to_string());
    }
    if !reply_length_adjustable(&gs) {
        return Err("尚未进入对话，无法调整回复台词数量".to_string());
    }
    // 幂等：档位未变化（含变量缺失 + 选「正常」）就不插提示
    if gs.reply_length_mode() == new_mode {
        return Ok(new_mode.as_str().to_string());
    }

    gs.add_system_hint_line(&state.db, new_mode.announce_text())
        .await
        .map_err(|e| format!("写入系统提示台词失败: {e}"))?;
    gs.set_variable(REPLY_LENGTH_VAR_KEY, serde_json::json!(new_mode.as_str()));
    let mode = new_mode.as_str().to_string();
    // 插件也会调这个命令（连上 MC 自动切短档），设置页可能已经挂在 KeepAlive 里，
    // 不广播的话它会一直显示旧档位。先放锁再广播，别让前端处理事件时撞上同一把锁。
    drop(gs);
    drop(svc);
    let _ = app.emit("reply-length:changed", serde_json::json!({ "mode": mode }));
    Ok(mode)
}

/// 一轮对话的公共流程：截图处理 → 组装生成依赖 → 入队生成。
async fn dispatch_chat_turn(
    app: AppHandle,
    text: Option<String>,
    image: Option<Vec<u8>>,
    attachments: Vec<Attachment>,
    preamble: Option<String>,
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

    let (user_name, is_first_user_line) = {
        let gs = game_status.lock().await;
        let first = gs.script_status.is_none()
            && !gs
                .line_list
                .iter()
                .any(|l| matches!(l.attribute(), LineAttribute::User));
        (gs.player.user_name.clone(), first)
    };
    // 捕获当前试玩代号（自由对话恒等，行为不变）
    let preview_generation = game_status.lock().await.preview_generation;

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
        let delivery = {
            let mut sa = state.screen_analyzer.lock().await;
            deliver_image(
                &app,
                &mut sa,
                &image_bytes,
                ImageIntent::ChatScreenshot {
                    user_name: &user_name,
                    user_text: text.as_deref().unwrap_or_default(),
                },
            )
            .await
        };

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

    let generator = MessageGenerator::new(deps);
    let gen_lock = state.generation_lock.clone();
    let chat_cancel = state.chat_cancel.clone();

    tokio::spawn(async move {
        let _lock = gen_lock.lock().await;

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

        if let Some(lines) = rolled_back {
            events::emit_thinking(&app, false);
            if let Err(e) = app.emit("chat:turn_failed", serde_json::json!({ "lines": lines })) {
                tracing::error!("发送回合失败事件失败: {e}");
            }
        }
    });

    Ok(())
}

/// 停止正在生成的自由聊天回合：协作式取消 + 整轮回滚，返回回滚后的台词表。
///
/// 取消只作废旧回合的写入与后续请求，不 abort 任务：任务在令牌置位后自行收尾并
/// 释放生成锁，`chat_stop` 拿到锁后才动台词表，避免与游离写入交叉。
#[tauri::command]
pub async fn chat_stop(app: AppHandle) -> Result<Vec<GameLineInit>, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    let handle = { state.chat_cancel.lock().await.take() };
    let Some(handle) = handle else {
        // 没有回合在跑：原样返回当前台词表，前端只用来复位状态
        let svc = state.ai_service.lock().await;
        let gs = svc.game_status.lock().await;
        return Ok(to_init_lines(&gs.line_list));
    };

    handle.token.cancel();

    // 等被取消的任务真正结束（释放生成锁）后再回滚：任务会把 publisher / consumer
    // 全部 await 到底，因此拿到锁时本轮再无任何写入与 emit，truncate 是最后一次改动。
    let _lock = state.generation_lock.lock().await;

    let remaining = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;
        let snapshot = handle.snapshot_len.load(Ordering::SeqCst);
        if snapshot != usize::MAX && snapshot < gs.line_list.len() {
            rollback_to_snapshot(&mut gs, &db, snapshot).await?;
        }
        gs.line_list.clone()
    };

    events::emit_thinking(&app, false);
    events::emit_status_reset(&app);
    tracing::info!("停止生成：本轮已回滚，剩余台词 {} 条", remaining.len());

    Ok(to_init_lines(&remaining))
}

/// 仅当停止槽位仍属于本轮时才清空，避免误删下一轮刚装上的句柄。
async fn clear_cancel_slot(
    slot: &Arc<tokio::sync::Mutex<Option<ChatCancelHandle>>>,
    snapshot_len: &Arc<AtomicUsize>,
) {
    let mut guard = slot.lock().await;
    if guard
        .as_ref()
        .is_some_and(|h| Arc::ptr_eq(&h.snapshot_len, snapshot_len))
    {
        *guard = None;
    }
}

/// 把台词表截回锚点，并作废记忆、回拨压缩指针、同步存档。
///
/// 调用方必须持有生成锁：拿到锁时被取消或失败的回合已把 publisher 与 consumer
/// 全部 await 到底，truncate 是台词表最后一次改动。
async fn rollback_to_snapshot(
    gs: &mut GameStatus,
    db: &sea_orm::DatabaseConnection,
    snapshot: usize,
) -> Result<(), String> {
    gs.role_manager.invalidate_memory_history();
    gs.line_list.truncate(snapshot);
    gs.role_manager.rewind_memory_pointers(snapshot).await;
    gs.refresh_memories(db)
        .await
        .map_err(|e| format!("刷新记忆失败: {e}"))?;
    if let Some(save_id) = gs.active_save_id {
        SaveRepo::sync_lines(db, save_id, &gs.line_list, false)
            .await
            .map_err(|e| format!("同步存档失败: {e}"))?;
    }
    Ok(())
}

/// 本轮锚点之后是否没有任何真实助手台词落下。
///
/// 与生成器落句统计的判据一致：工具调用回填的行 sender 为空，不算真实回复。
/// 锚点未定（`usize::MAX`）时无法判断，按「有回复」处理，避免误伤。
async fn round_left_no_reply(gs: &Arc<tokio::sync::Mutex<GameStatus>>, snapshot: usize) -> bool {
    if snapshot == usize::MAX {
        return false;
    }
    let gs = gs.lock().await;
    let snapshot = snapshot.min(gs.line_list.len());
    !gs.line_list[snapshot..].iter().any(|l| {
        matches!(l.attribute(), LineAttribute::Assistant) && l.base.sender_role_id.is_some()
    })
}

/// 处理以 "/" 开头的调试指令（仅在后端日志输出，不发往前端）。
async fn handle_debug_command(app: &AppHandle, text: &str) -> Result<(), String> {
    match text {
        "/查看记忆" => {
            let state = app.state::<AppState>();
            let svc = state.ai_service.lock().await;
            let gs = svc.game_status.lock().await;

            let current_id = match gs.current_role_id {
                Some(id) => id,
                None => {
                    tracing::warn!("没有当前绑定的角色。");
                    return Ok(());
                },
            };

            let role = match gs.role_manager.get_loaded(current_id) {
                Some(r) => r,
                None => {
                    tracing::warn!("角色 ID {} 未加载。", current_id);
                    return Ok(());
                },
            };

            tracing::info!(
                "=== 角色记忆 [{}] (role_id={}) ===",
                role.display_name.as_deref().unwrap_or("未知"),
                current_id
            );

            for msg in &role.memory {
                tracing::info!("[{}] {}", msg.role, msg.content);
                // 工具调用与调用 ID 是消息的另一半：只打正文的话，历史里会出现
                // 「有工具结果却没有谁发起的调用」，排查工具链路时完全对不上。
                if let Some(calls) = &msg.tool_calls {
                    let calls = calls
                        .iter()
                        .map(|call| format!("{}({})", call.function.name, call.function.arguments))
                        .collect::<Vec<_>>()
                        .join("; ");
                    tracing::info!("  工具调用: {calls}");
                }
                if let Some(id) = &msg.tool_call_id {
                    tracing::info!("  对应调用: {id}");
                }
            }
        },
        "/查看台词" => {
            let state = app.state::<AppState>();
            let svc = state.ai_service.lock().await;
            let gs = svc.game_status.lock().await;

            tracing::info!("=== 台词列表（共 {} 条）===", gs.line_list.len());

            for (i, line) in gs.line_list.iter().enumerate() {
                let name = line.base.display_name.as_deref().unwrap_or("未知");
                let emotion = line
                    .base
                    .original_emotion
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("【{}】", v))
                    .unwrap_or_default();
                let content = &line.base.content;
                let tts = line
                    .base
                    .tts_content
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("<{}>", v))
                    .unwrap_or_default();
                let action = line
                    .base
                    .action_content
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("（{}）", v))
                    .unwrap_or_default();

                tracing::info!("[{}] {} : {}{}{}{}", i, name, emotion, content, tts, action);
            }
        },
        // 与 /查看记忆 的区别：那边看的是记忆构建器的产物（多条 system 各自独立），
        // 这边看的是 provider 真正交给适配器的请求——所有 system 已被合并成一条，
        cmd if cmd.starts_with("/查看原始记忆") => {
            let limit = cmd
                .trim_start_matches("/查看原始记忆")
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0);
            let recent = crate::utils::llm_call_logger::recent_request_summaries();
            if recent.is_empty() {
                tracing::warn!("还没有发出过 LLM 请求（或当前 provider 未走 genai 通道）。");
                return Ok(());
            }

            let total = recent.len();
            let shown = limit.unwrap_or(total).min(total);
            tracing::info!("=== 原始请求历史：共 {total} 条（最新在前），本次输出 {shown} 条 ===");
            for (i, summary) in recent.iter().take(shown).enumerate() {
                tracing::info!("--- [{}/{}] ---\n{}", i + 1, total, summary);
            }
        },
        "/查看注册工具" => {
            let state = app.state::<AppState>();
            let definitions = state.tool_registry.definitions();
            tracing::info!("=== 已注册工具（共 {} 个）===", definitions.len());
            for def in &definitions {
                let purpose = def.function.description.lines().next().unwrap_or("").trim();
                tracing::info!("- {}：{}", def.function.name, purpose);
            }
        },
        "/查看所有工具" => {
            let Some(role_name) = debug_role_name(app).await else {
                tracing::warn!("没有当前绑定的角色。");
                return Ok(());
            };
            let state = app.state::<AppState>();
            let allowed = state
                .tool_registry
                .allowed_tools(GeneratorSource::UserChat, role_name.as_deref());
            let mut names: Vec<&String> = allowed.iter().collect();
            names.sort();
            tracing::info!(
                "=== 当前角色可用的全部工具（自由聊天场景，共 {} 个）===",
                names.len()
            );
            for name in names {
                tracing::info!("- {name}");
            }
        },
        "/查看推荐工具" => {
            let Some(role_name) = debug_role_name(app).await else {
                tracing::warn!("没有当前绑定的角色。");
                return Ok(());
            };
            let state = app.state::<AppState>();
            let activated = state.tool_rag.activated_tools(role_name.as_deref());
            let pending = {
                let svc = state.ai_service.lock().await;
                let gs = svc.game_status.lock().await;
                gs.pending_tool_hint().map(|names| names.to_vec())
            };
            tracing::info!(
                "=== 工具推荐 [{}]（缓存容量 {} 个，不含常驻工具）===",
                role_name.as_deref().unwrap_or("未知"),
                state.tool_rag.capacity()
            );
            tracing::info!(
                "Tool RAG 激活缓存（共 {} 个，最近激活在前）: {}",
                activated.len(),
                if activated.is_empty() {
                    "无".to_string()
                } else {
                    activated.join(", ")
                }
            );
            tracing::info!(
                "下一轮暂存的回复后推荐: {}",
                match pending {
                    Some(names) => names.join(", "),
                    None => "无".to_string(),
                }
            );
            match state.tool_rag.last_probe() {
                Some((query, scores)) => {
                    tracing::info!("最近一次静默检索: {query}");
                    for (name, score) in scores {
                        tracing::info!("  - {name}: {score:.3}");
                    }
                },
                None => tracing::info!("还没有跑过静默检索（或嵌入引擎未启用）"),
            }
        },
        other if other.starts_with('/') => {
            tracing::warn!(
                "未知调试指令: {}。可用指令: /查看记忆, /查看原始记忆, /查看台词, /查看注册工具, /查看所有工具, /查看推荐工具",
                other
            );
        },
        _ => unreachable!(),
    }
    Ok(())
}

/// 调试指令用：当前角色的显示名。外层 None 表示没有当前角色。
async fn debug_role_name(app: &AppHandle) -> Option<Option<String>> {
    let state = app.state::<AppState>();
    let svc = state.ai_service.lock().await;
    let mut gs = svc.game_status.lock().await;
    let role_id = gs.current_role_id?;
    Some(
        gs.get_role(&state.db, role_id)
            .await
            .ok()
            .and_then(|role| role.display_name.clone()),
    )
}

/// 台词表转成前端初始化格式（带玩家消息序号）。
fn to_init_lines(lines: &[GameLine]) -> Vec<GameLineInit> {
    let seqs = compute_user_message_seqs(lines);
    lines
        .iter()
        .zip(seqs.iter())
        .map(|(gl, &seq)| GameLineInit {
            content: gl.base.content.clone(),
            attribute: gl.base.attribute.as_str().to_string(),
            sender_role_id: gl.base.sender_role_id,
            display_name: gl.base.display_name.clone(),
            original_emotion: gl.base.original_emotion.clone(),
            predicted_emotion: gl.base.predicted_emotion.clone(),
            action_content: gl.base.action_content.clone(),
            audio_file: gl.base.audio_file.clone(),
            perceived_role_ids: gl.perceived_role_ids.clone(),
            user_message_seq: seq,
            thinking: gl.base.thinking.clone(),
            tts_content: gl.base.tts_content.clone(),
        })
        .collect()
}

#[tauri::command]
pub async fn rollback_conversation(
    app: AppHandle,
    message_seq: u32,
) -> Result<Vec<GameLineInit>, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    // 串行化：等待正在进行的消息生成完成再截断
    let gen_lock = state.generation_lock.clone();
    let _lock = gen_lock.lock().await;

    let remaining = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        // 按序号定位第 N 条玩家消息（1-indexed）
        let mut count = 0u32;
        let idx = gs
            .line_list
            .iter()
            .position(|line| {
                if matches!(line.attribute(), LineAttribute::User) {
                    count += 1;
                    count == message_seq
                } else {
                    false
                }
            })
            .ok_or_else(|| format!("未找到序号为 {} 的用户消息", message_seq))?;

        // truncate(idx) 移除 idx..len（含目标消息及之后所有内容）
        gs.role_manager.invalidate_memory_history();
        gs.line_list.truncate(idx);
        // 被截掉的区间重新进入渲染窗口，下次压缩重新摘要
        gs.role_manager.rewind_memory_pointers(idx).await;
        gs.refresh_memories(&db)
            .await
            .map_err(|e| format!("刷新记忆失败: {}", e))?;

        // 若存在活跃存档，同步截断到 DB
        if let Some(save_id) = gs.active_save_id {
            SaveRepo::sync_lines(&db, save_id, &gs.line_list, false)
                .await
                .map_err(|e| format!("同步存档失败: {}", e))?;
        }

        gs.line_list.clone()
    }; // 释放锁

    // 转换为前端格式（带序号）
    let init_lines = to_init_lines(&remaining);

    tracing::info!(
        "回溯对话完成: message_seq={}, 剩余台词 {} 条",
        message_seq,
        init_lines.len()
    );

    Ok(init_lines)
}

fn has_tts_countable_content(content: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\{[\s\S]*?\}").expect("invalid regex"));
    !re.replace_all(content, "").trim().is_empty()
}

/// 为历史中某条 AI 台词补生成语音；`line_seq` 为 0-based 的「AI 台词」全局序号。
#[tauri::command]
pub async fn generate_line_voice(app: AppHandle, line_seq: u32) -> Result<String, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    // 串行化：等待正在进行的消息生成完成，避免与生成流程争抢 TTS
    let gen_lock = state.generation_lock.clone();
    let _lock = gen_lock.lock().await;

    // ===== 预热（先于生成，保证配好 TTS 后第一次点击就能成功） =====
    {
        let local_state = app.state::<LocalTtsState>();
        if !local_state.engine.is_ready().await
            && local_state.paths.asset_present("deberta")
            && let Err(e) = local_state.engine.init(&local_state.paths).await
        {
            tracing::error!("生成语音前初始化本地 TTS 引擎失败: {e}");
        }
    }

    {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;
        gs.role_manager.rebuild_voice_makers_from_db(&db).await;
    }

    let _ = app.emit("tts://status-changed", ());

    let file_name = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        let mut count = 0u32;
        let mut target_idx: Option<usize> = None;
        for (i, gl) in gs.line_list.iter().enumerate() {
            if matches!(gl.attribute(), LineAttribute::Assistant)
                && gl.base.sender_role_id.is_some()
                && has_tts_countable_content(&gl.base.content)
            {
                if count == line_seq {
                    target_idx = Some(i);
                    break;
                }
                count += 1;
            }
        }
        let idx = target_idx
            .ok_or_else(|| format!("未找到序号为 {} 的 AI 台词（共 {} 条）", line_seq, count))?;

        let role_id = gs.line_list[idx].base.sender_role_id;
        let role_id = role_id.ok_or_else(|| "该台词没有关联角色，无法生成语音".to_string())?;
        let text = gs.line_list[idx].base.content.clone();
        if text.trim().is_empty() {
            return Err("该台词没有可朗读的文本".to_string());
        }
        let original_tag = gs.line_list[idx]
            .base
            .original_emotion
            .clone()
            .unwrap_or_default();
        let motion_text = gs.line_list[idx]
            .base
            .action_content
            .clone()
            .unwrap_or_default();
        let japanese_text = gs.line_list[idx]
            .base
            .tts_content
            .clone()
            .unwrap_or_default();
        let predicted = gs.line_list[idx]
            .base
            .predicted_emotion
            .clone()
            .unwrap_or_default();

        let voice_maker = {
            let loaded = gs
                .role_manager
                .get_loaded(role_id)
                .and_then(|r| r.voice_maker.clone());
            if loaded.is_some() {
                loaded
            } else {
                gs.get_role(&db, role_id)
                    .await
                    .ok()
                    .and_then(|r| r.voice_maker.clone())
            }
        };
        let voice_maker = voice_maker
            .ok_or_else(|| format!("角色 {} 未配置 TTS，请在角色设置中启用语音", role_id))?;

        let mut seg = EmotionSegment {
            index: 0,
            original_tag,
            following_text: text,
            motion_text,
            japanese_text,
            predicted,
            confidence: 1.0,
            voice_file: String::new(),
            character: None,
            role_id: Some(role_id),
        };
        voice_maker
            .generate_voice_files(std::slice::from_mut(&mut seg))
            .await;

        // 5. 校验产物并回填 audio_file（voice_maker 生成失败时只打日志不留文件）
        let path = std::path::PathBuf::from(&seg.voice_file);
        if seg.voice_file.is_empty() || !path.exists() {
            return Err("语音生成失败：TTS 未启用或生成出错，请检查语音设置后再试".to_string());
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| "语音文件路径异常".to_string())?;

        gs.line_list[idx].base.audio_file = Some(file_name.clone());

        // 6. 存在活跃存档时同步到 DB，保证重启后仍可播放
        if let Some(save_id) = gs.active_save_id {
            SaveRepo::sync_lines(&db, save_id, &gs.line_list, false)
                .await
                .map_err(|e| format!("同步存档失败: {}", e))?;
        }

        file_name
    }; // 释放锁

    tracing::info!("补生成语音完成: line_seq={}, file={}", line_seq, file_name);

    Ok(file_name)
}

//拉起AI回复（无用户输入，直接触发对话）
pub async fn trigger_ai_response(
    app: AppHandle,
    transient_image: Option<String>,
    image_recognized: bool,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm)
        .await
        .ok_or_else(|| "LLM 未配置".to_string())?;
    let concurrency = AppConfig::load(&app)
        .map(|c| c.consumers as usize)
        .unwrap_or(1)
        .max(1);
    let gs = {
        let svc = state.ai_service.lock().await;
        svc.game_status.clone()
    };
    // 捕获当前试玩代号（自由对话恒等，行为不变）
    let preview_generation = gs.lock().await.preview_generation;
    let deps = GeneratorDeps {
        source: GeneratorSource::Proactive,
        app: app.clone(),
        db: state.db.clone(),
        game_status: gs,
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
        // 这一轮没有玩家 user 行（纯图片/通知触发），不挂旁白。
        round_anchor_hint: None,
        // AI 主动回复不设停止入口
        cancel_token: CancellationToken::new(),
    };
    let gen_lock = state.generation_lock.clone();
    tokio::spawn(async move {
        let _lock = gen_lock.lock().await;
        let result = MessageGenerator::new(deps).process_message(None).await;
        if image_recognized && result.is_ok_and(|acc| !acc.trim().is_empty()) {
            crate::achievements::unlock_by_id(&app, "first_vision").await;
        }
    });
    tracing::info!("[chat] 触发 AI 回复");

    Ok(())
}

//处理图片投喂
#[tauri::command]
pub async fn feed_image(app: AppHandle, path: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (user_name, game_status) = {
        let svc = state.ai_service.lock().await;
        let gs = svc.game_status.lock().await;
        (gs.player.user_name.clone(), svc.game_status.clone())
    };

    tracing::info!("[FileFeed] 收到图片投喂");

    events::emit_thinking(&app, true);

    // 图片交给识图投递决定：原生生图当轮直发（不写记忆），否则转述成旁白；读不到文件就照常触发本轮。
    let delivery = match std::fs::read(&path) {
        Ok(image_bytes) => {
            let mut sa = state.screen_analyzer.lock().await;
            deliver_image(
                &app,
                &mut sa,
                &image_bytes,
                ImageIntent::DroppedFile {
                    user_name: &user_name,
                },
            )
            .await
        },
        Err(e) => {
            tracing::warn!("[FileFeed] 读取图片失败: {e}");
            ImageDelivery::default()
        },
    };

    let image_recognized = delivery.attach.is_some() || delivery.text.is_some();
    if let Some(text) = delivery.text {
        let mut gs = game_status.lock().await;
        gs.add_line(
            &state.db,
            PromptLine::new(PromptRole::Narrator, text.as_str()).into_base(),
        )
        .await
        .map_err(|e| format!("添加旁白台词失败: {}", e))?;
        tracing::info!("[FileFeed] 图片内容已注入上下文: {}", path);
    }

    events::emit_thinking(&app, false);
    let _ = trigger_ai_response(app, delivery.attach, image_recognized).await;

    Ok(())
}

#[tauri::command]
pub async fn feed_text(app: AppHandle, text: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (user_name, game_status, ai_name) = {
        let svc = state.ai_service.lock().await;
        let gs = svc.game_status.lock().await;
        let ai_name = gs
            .current_role_id
            .and_then(|id| gs.role_manager.get_loaded(id))
            .and_then(|r| r.display_name.clone())
            .unwrap_or_else(|| "AI".to_string());
        (
            gs.player.user_name.clone(),
            svc.game_status.clone(),
            ai_name,
        )
    };

    tracing::info!("[FileFeed] 收到文本投喂");
    // 截断过长文本，避免 token 爆炸
    let truncated: String = if text.chars().count() > 2000 {
        text.chars()
            .take(2000)
            .chain("...(内容已截断)".chars())
            .collect()
    } else {
        text
    };

    let prompt = format!(
        "{} 给 {} 看了一段文字：\n\n{}\n\n",
        user_name, ai_name, truncated
    );

    let mut gs = game_status.lock().await;
    gs.add_line(
        &state.db,
        PromptLine::new(PromptRole::Narrator, prompt.as_str()).into_base(),
    )
    .await
    .map_err(|e| format!("添加投喂文本台词失败: {}", e))?;
    tracing::info!("[FileFeed] 文本投喂已注入上下文, 长度: {}", truncated.len());

    let _ = trigger_ai_response(app, None, false).await;

    Ok(())
}
