use anyhow::{Context, Result, anyhow};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::OwnedMutexGuard;

use crate::AppState;
use crate::ai_service::game_system::script_engine::events::ScriptContext;
use crate::ai_service::game_system::script_engine::events_handler::EventsHandler;
use crate::ai_service::god_agent::director::playback::StageLease;
use crate::ai_service::tools::game_status_handle;
use crate::ai_service::types::ScriptStatus;
use crate::db::managers::save_repo::SaveRepo;

use super::model::{StoryPhase, StoryProgress};
use super::runtime::{notify, persist};

pub fn is_automatic(script: &ScriptStatus) -> bool {
    script.settings.contains_key("__auto_story_id")
}

pub(super) fn script_status(
    candidate: &super::model::StoryCandidate,
    role_id: i32,
    data_dir: &std::path::Path,
) -> ScriptStatus {
    ScriptStatus {
            folder_key: format!("__director/{}", candidate.id),
            name: candidate.plan.title.clone(),
            description: String::new(),
            intro_chapter: "intro".into(),
            settings: json!({"__auto_story_id": candidate.id, "__auto_main_role": role_id, "__auto_roles": candidate.plan.roles})
                .as_object()
                .unwrap()
                .clone(),
            script_path: data_dir
                .join("game_data/scripts/__director")
                .join(&candidate.id),
            recommand_start: String::new(),
            adventure: Default::default(),
            running_client_id: None,
            current_chapter_key: "intro".into(),
            current_event_process: 0,
            vars: Default::default(),
            plugin_id: None,
        }
}

pub async fn spawn(
    app: AppHandle,
    generation: u64,
    candidate_id: String,
    lock: OwnedMutexGuard<()>,
) {
    let state = app.state::<AppState>();
    let mut slot = state.script_task.lock().await;
    if slot.as_ref().is_some_and(|task| !task.is_finished()) {
        drop(slot);
        drop(lock);
        super::runtime::defer_entry(
            &app,
            generation,
            &candidate_id,
            "已有剧本运行，本轮暂不接入",
        )
        .await;
        return;
    }
    let task_app = app.clone();
    *slot = Some(tokio::spawn(async move {
        let _lock = lock;
        let result = run(&task_app, generation, &candidate_id).await;
        let state = task_app.state::<AppState>();
        let Some(core) = state.god_agent.as_ref() else {
            return;
        };
        let _guard = core.director.save_gate.lock().await;
        let running = state
            .ai_service
            .lock()
            .await
            .script_manager
            .is_running
            .clone();
        let handle = game_status_handle(&task_app).await;
        let mut gs = handle.lock().await;
        if gs.preview_generation != generation
            || gs
                .auto_story
                .candidate
                .as_ref()
                .is_none_or(|c| c.id != candidate_id)
        {
            return;
        }
        if gs.script_status.as_ref().is_some_and(is_automatic) {
            running.store(false, std::sync::atomic::Ordering::SeqCst);
            gs.script_status = None;
            gs.current_role_id = gs.auto_story.previous_role_id;
        }
        {
            let mut channels = state.script_channels.lock().await;
            channels.input_tx = None;
            channels.choice_tx = None;
            channels.choice_allow_free = false;
        }
        match &result {
            Ok(_) => {
                let title = gs
                    .auto_story
                    .candidate
                    .as_ref()
                    .map(|c| c.plan.title.clone())
                    .unwrap_or_default();
                gs.auto_story.abandon();
                gs.auto_story.notice = Some(format!("《{title}》已结束 · 已返回自由对话"));
            },
            Err(error) => {
                gs.auto_story.phase = StoryPhase::Interrupted;
                gs.auto_story.last_error = Some(format!("小剧情已中断，不会自动重播：{error}"));
            },
        }
        if let Some(save_id) = gs.active_save_id {
            if let Err(error) = SaveRepo::sync_lines(&state.db, save_id, &gs.line_list, false).await
            {
                gs.auto_story.phase = StoryPhase::Interrupted;
                gs.auto_story.last_error = Some(format!("保存剧情记录失败：{error}"));
            }
        }
        if let Err(error) = persist(&task_app, &gs).await {
            gs.auto_story.phase = StoryPhase::Interrupted;
            gs.auto_story.last_error = Some(format!("保存剧情结束状态失败：{error}"));
        }
        notify(&task_app, &gs);
        if let Ok(lease) = result {
            story_notice(&task_app, lease.id(), "剧本已结束，已返回自由对话");
        }
    }));
}

fn story_notice(app: &AppHandle, id: &str, message: &str) {
    tracing::info!(playback_id = id, "[AutoStory] {message}");
    let _ = app.emit_to(
        "main",
        "director:story-notice",
        json!({"id": id, "message": message}),
    );
}

async fn run(app: &AppHandle, generation: u64, candidate_id: &str) -> Result<StageLease> {
    let state = app.state::<AppState>();
    let core = state.god_agent.as_ref().context("导演服务不可用")?;
    let handle = game_status_handle(app).await;
    let (candidate, cancel) = {
        let gs = handle.lock().await;
        if gs.preview_generation != generation
            || !gs.auto_story.enabled
            || gs.auto_story.phase != StoryPhase::Entering
        {
            return Err(anyhow!("剧情接入已失效"));
        }
        let candidate = gs
            .auto_story
            .candidate
            .as_ref()
            .filter(|c| c.id == candidate_id)
            .context("候选剧情已失效")?;
        (candidate.clone(), gs.auto_story_cancel.clone())
    };
    let lease = StageLease::handoff(app, &cancel)
        .await
        .map_err(|e| anyhow!(e))?;
    let (data_dir, config, running) = {
        let service = state.ai_service.lock().await;
        (
            service.data_dir.clone(),
            service.config.clone(),
            service.script_manager.is_running.clone(),
        )
    };
    let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm).await;
    {
        let _guard = core.director.save_gate.lock().await;
        let mut gs = handle.lock().await;
        if cancel.is_cancelled()
            || gs.preview_generation != generation
            || gs.script_status.is_some()
        {
            return Err(anyhow!("会话已经变化，取消剧情接入"));
        }
        let role_id = gs.current_role_id.context("当前没有对话人物")?;
        gs.auto_story.previous_role_id = Some(role_id);
        gs.auto_story.phase = StoryPhase::Playing;
        if let Some(save_id) = gs.active_save_id {
            SaveRepo::sync_lines(&state.db, save_id, &gs.line_list, false).await?;
        }
        persist(app, &gs).await?;
        gs.script_status = Some(script_status(&candidate, role_id, &data_dir));
        running.store(true, std::sync::atomic::Ordering::SeqCst);
        notify(app, &gs);
        story_notice(
            app,
            lease.id(),
            &format!("已进入剧本：{}", candidate.plan.title),
        );
    }
    let mut ctx = ScriptContext {
        db: &state.db,
        data_dir: &data_dir,
        app,
        game_status: handle.clone(),
        config: &config,
        llm: llm.as_ref(),
        channels: state.script_channels.clone(),
        is_preview: false,
        immediate_environment: None,
    };
    candidate
        .plan
        .validate_chapters()
        .map_err(|error| anyhow!(error))?;
    let mut chapter = "intro".to_string();
    let mut executed = 0;
    while chapter != "end" {
        let chapter_events = candidate
            .plan
            .chapter(&chapter)
            .with_context(|| format!("章节 {chapter} 不在当前小剧情中"))?;
        {
            let mut gs = handle.lock().await;
            if cancel.is_cancelled() || gs.preview_generation != generation {
                return Err(anyhow!("剧情会话已失效"));
            }
            gs.script_status
                .as_mut()
                .context("小剧情运行状态丢失")?
                .current_chapter_key = chapter.clone();
        }
        let mut events = EventsHandler::new(chapter_events.to_vec(), chapter.clone());
        while !events.is_finished() {
            executed += 1;
            if executed > 128 {
                return Err(anyhow!("小剧情章节重复执行过多，已停止以避免循环"));
            }
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(anyhow!("剧情已停止")),
                result = events.process_next_event(&mut ctx) => result?,
            }
            {
                let _guard = core.director.save_gate.lock().await;
                let mut gs = handle.lock().await;
                if cancel.is_cancelled() || gs.preview_generation != generation {
                    return Err(anyhow!("剧情会话已失效"));
                }
                if let Some(save_id) = gs.active_save_id {
                    SaveRepo::sync_lines(&state.db, save_id, &gs.line_list, false).await?;
                }
                gs.auto_story.progress = Some(StoryProgress {
                    chapter: chapter.clone(),
                    completed_events: events.progress,
                    vars: gs
                        .script_status
                        .as_ref()
                        .context("小剧情运行状态丢失")?
                        .vars
                        .clone(),
                });
                persist(app, &gs).await?;
            }
            lease.flush(&cancel).await.map_err(|e| anyhow!(e))?;
        }
        chapter = events.get_chapter_result();
    }
    lease.flush(&cancel).await.map_err(|e| anyhow!(e))?;
    Ok(lease)
}
