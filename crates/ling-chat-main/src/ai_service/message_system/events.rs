//! 前端事件分发抽象。
//!
//! 旧版基于 WebSocket + `message_broker.publish(client_id, data)`。
//! 现在走 Tauri 的 `Emitter::emit`，把结构化 payload 作为事件分发给前端。
//!
//! 通过 trait 解耦，便于未来加入多目标（多窗口）分发。

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// 前端事件发射器由宿主 AppHandle 实现。
/// 便捷函数：直接向 AppHandle 发 serde 可序列化 payload。业务层也可以绕过 trait。
pub fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: &T) -> Result<()> {
    app.emit(event, payload.clone())
        .map_err(anyhow::Error::from)
}

/// 通知前端 AI 正在思考或结束思考。
pub fn emit_thinking(app: &AppHandle, is_thinking: bool) {
    let payload = super::responses::ThinkingResponse::new(is_thinking);
    if let Err(e) = app.emit(super::responses::event_names::AI_THINKING, &payload) {
        tracing::warn!("emit thinking 失败: {e}");
    }
}

/// 请求前端弹出待办截止提醒的系统通知。
/// 只发给主窗口：其余窗口（如桌宠模式另开的设置窗）也注册了全局监听，广播会重复弹。
pub fn emit_proactive_remind(
    app: &AppHandle,
    title: String,
    todo_text: String,
    minutes_before: i32,
) {
    let payload = super::responses::ProactiveRemindResponse {
        title,
        todo_text,
        minutes_before,
    };
    if let Err(e) = app.emit_to(
        "main",
        super::responses::event_names::PROACTIVE_REMIND,
        &payload,
    ) {
        tracing::warn!("emit proactive:remind 失败: {e}");
    }
}

/// 通知前端思考链累计字数有更新。
pub fn emit_thinking_progress(app: &AppHandle, thinking_length: usize) {
    let payload = super::responses::ThinkingProgressResponse::new(thinking_length);
    if let Err(e) = app.emit(
        super::responses::event_names::AI_THINKING_PROGRESS,
        &payload,
    ) {
        tracing::warn!("emit thinking_progress 失败: {e}");
    }
}

/// 通知前端 TTS 孤立语音文件已清理。
pub fn emit_tts_cleanup(app: &AppHandle, deleted: u64, orphan_files: usize, orphan_size: u64) {
    let payload = super::responses::TtsCleanupResponse::new(deleted, orphan_files, orphan_size);
    if let Err(e) = app.emit(super::responses::event_names::TTS_CLEANUP, &payload) {
        tracing::warn!("emit tts:cleanup 失败: {e}");
    }
}

/// 通知前端 TTS 旧缓存压缩进度。
pub fn emit_tts_compress(app: &AppHandle, payload: &super::responses::TtsCompressResponse) {
    if let Err(e) = app.emit(super::responses::event_names::TTS_COMPRESS, payload) {
        tracing::warn!("emit tts:compress 失败: {e}");
    }
}

/// 通知前端 AI 发生错误，同时重置前端状态为 input。
pub fn emit_error(app: &AppHandle, err: &anyhow::Error) {
    let info = crate::ai_service::llm::error::classify_llm_error(err);
    tracing::error!(
        error_code = info.code,
        "AI 调用出错: {}",
        format!("{err:#}")
    );
    let err_payload = super::responses::ErrorResponse::new(info.code, info.raw);
    let _ = app.emit(super::responses::event_names::AI_ERROR, &err_payload);
    emit_status_reset(app);
}

/// 只把前端状态复位为 input，不报错。
///
/// 用于"本轮没有可发布的收尾句"这类需要把界面从等待态放回输入态、但不该弹错误
/// 提示的情况（前端只认 `is_final` 的回复或本事件来复位）。
pub fn emit_status_reset(app: &AppHandle) {
    let reset = super::responses::StatusResetResponse::new("input");
    let _ = app.emit(super::responses::event_names::STATUS_RESET, &reset);
}

pub mod erased_payload {
    use anyhow::Result;
    use serde::Serialize;
    use serde_json::Value;

    /// 对 `Serialize` 的对象安全封装，允许通过 `&dyn` 传递。
    pub trait _ErasedSerialize {
        fn to_json_value(&self) -> Result<Value>;
    }

    impl<T> _ErasedSerialize for T
    where
        T: Serialize,
    {
        fn to_json_value(&self) -> Result<Value> {
            serde_json::to_value(self).map_err(anyhow::Error::from)
        }
    }
}
