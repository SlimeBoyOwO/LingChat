use std::sync::OnceLock;

use regex::Regex;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::message_system::processor::EmotionSegment;
use crate::ai_service::tts::local::LocalTtsState;
use crate::db::entities::line::LineAttribute;
use crate::db::managers::save_repo::SaveRepo;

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

    // 预热先于生成，保证配好 TTS 后第一次点击就能成功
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

        // 校验产物并回填 audio_file（voice_maker 生成失败时只打日志不留文件）
        let path = std::path::PathBuf::from(&seg.voice_file);
        if seg.voice_file.is_empty() || !path.exists() {
            return Err("语音生成失败：TTS 未启用或生成出错，请检查语音设置后再试".to_string());
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| "语音文件路径异常".to_string())?;

        gs.line_list[idx].base.audio_file = Some(file_name.clone());

        // 存在活跃存档时同步到 DB，保证重启后仍可播放
        if let Some(save_id) = gs.active_save_id {
            SaveRepo::sync_lines(&db, save_id, &gs.line_list, false)
                .await
                .map_err(|e| format!("同步存档失败: {}", e))?;
        }

        file_name
    };

    tracing::info!("补生成语音完成: line_seq={line_seq}, file={file_name}");

    Ok(file_name)
}
