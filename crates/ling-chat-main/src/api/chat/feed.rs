use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::message_system::events;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::ai_service::screen_analyzer::{ImageDelivery, ImageIntent, deliver_image};
use crate::config::AppConfig;
use crate::utils::prompt::PromptRole;

/// 拉起 AI 回复（无玩家输入，直接触发一轮对话）。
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

/// 处理图片投喂。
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

/// 处理文本投喂。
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
