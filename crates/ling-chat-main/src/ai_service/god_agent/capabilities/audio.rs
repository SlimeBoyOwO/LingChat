//! 听音能力：音频交给谁听（原生直发对话模型 / 音频识别模型转述）。
//! 模型取「音频识别」角色，不回退其他模型。

use std::time::Instant;

use tauri::AppHandle;

use super::vision::{MEDIA_HTTP_TIMEOUT_SECS, MediaDelivery};
use crate::ai_service::llm::provider_config::{native_audio_enabled, resolve_audio_provider};
use crate::ai_service::llm::vision::{self, VisionTarget};

/// 转述的输出上限（token）。
const NARRATE_MAX_TOKENS: u32 = 4096;

/// 对话模型开了原生音频输入就当轮直发（`allow_native` 为 false 时跳过，一轮只挂一个
/// 原生附件），否则交给音频识别模型转述成旁白；音频角色未配置时返回错误。
pub async fn deliver_audio(
    app: &AppHandle,
    audio_bytes: &[u8],
    format: &str,
    file_name: &str,
    user_name: &str,
    user_text: &str,
    allow_native: bool,
) -> Result<MediaDelivery, String> {
    if allow_native && native_audio_enabled(app) {
        tracing::info!("[Audio] {file_name} 走原生音频：当轮直发对话模型（不写记忆）。");
        let encoded = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, audio_bytes);
        return Ok(MediaDelivery {
            attach: Some(format!("data:audio/{format};base64,{encoded}")),
            text: None,
        });
    }

    let provider = resolve_audio_provider(app)
        .ok_or_else(|| "未配置音频识别模型，请在大模型管理中指定「音频识别」角色".to_string())?;
    let target = VisionTarget::from_provider(&provider, MEDIA_HTTP_TIMEOUT_SECS);
    let http = crate::ai_service::llm::factory::build_http_client(MEDIA_HTTP_TIMEOUT_SECS)
        .map_err(|e| format!("音频识别失败：{e}"))?;
    let prompt = format!(
        "你是一个音频信息转述者，你将饰演旁白这一角色输出台词，用第三人称叙述把你听到的内容转述给其他AI，让他理解用户发来的音频。\
         用户（名字是\"{user_name}\"）发来了音频文件「{file_name}」，附带的消息是：\"{user_text}\"\n\n\
         请说明音频的类型（说话、音乐、环境声等）；有人声时转写其中内容并描述语气情绪，是音乐时描述风格、情绪与可辨认的歌词。用300字以内描述重点，必要的时候（比如包含说话的台词很多，或者很长）可以超出300字约束。
         请用\"{user_name}\"来表示用户，不要说用户，叙述口吻应该贴近旁白。"
    );
    let started = Instant::now();
    let result = vision::analyze_audio(
        &http,
        &target,
        &prompt,
        audio_bytes,
        format,
        NARRATE_MAX_TOKENS,
    )
    .await
    .map_err(|e| {
        tracing::error!("[Audio] 音频识别失败: {e:#}");
        format!("音频识别失败：{e}")
    })?;
    tracing::info!(
        "[Audio] 音频转述完成：{:.2}s，模型 {}",
        started.elapsed().as_secs_f64(),
        target.model()
    );
    Ok(MediaDelivery {
        attach: None,
        text: Some(format!(
            "{user_name} 展示了一段叫「{file_name}」的声音：{}",
            result.text
        )),
    })
}
