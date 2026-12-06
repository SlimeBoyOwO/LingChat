use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::GodAgentCore;
use crate::ai_service::tools::agent::{AgentOutput, AgentTask};
use crate::ai_service::tools::game_status_handle;
use crate::db::managers::save_repo::SaveRepo;

use super::context;
use super::model::{
    AutoStoryView, MAX_STORY_EVENTS, StoryCandidate, StoryPhase, StoryPlan, TransitionAction,
    TransitionDecision,
};
use super::tools::{STORY_EVENTS, SUBMIT_STORY, SUBMIT_TRANSITION};

const GENERATION_BUDGET: Duration = Duration::from_secs(300);
const MAX_REPAIRS: usize = 3;

pub fn notify(app: &AppHandle, gs: &GameStatus) {
    let _ = app.emit("director:auto-story", AutoStoryView::from(&gs.auto_story));
}

pub(super) async fn record_narration(
    gs: &mut GameStatus,
    db: &sea_orm::DatabaseConnection,
    text: &str,
    publish: impl FnOnce() -> Result<()>,
) -> Result<()> {
    use crate::ai_service::game_system::status_ops::PromptLine;
    use crate::utils::prompt::PromptRole;
    let previous_len = gs.line_list.len();
    let line = PromptLine::new(PromptRole::Narrator, text)
        .sender(Some(0))
        .into_base();
    let result = gs.add_line(db, line).await.and_then(|()| publish());
    if result.is_err() {
        gs.role_manager.invalidate_memory_history();
        gs.line_list.truncate(previous_len);
        gs.role_manager.rewind_memory_pointers(previous_len).await;
        if let Err(error) = gs.refresh_memories(db).await {
            tracing::warn!("撤回未投递旁白后刷新记忆失败：{error}");
        }
    }
    result
}

pub async fn persist(app: &AppHandle, gs: &GameStatus) -> Result<()> {
    if let Some(save_id) = gs.active_save_id {
        SaveRepo::update_save_status(
            &app.state::<AppState>().db,
            save_id,
            &serde_json::to_string(&gs.to_snapshot())?,
        )
        .await?;
    }
    Ok(())
}

pub async fn configure(app: &AppHandle, enabled: bool, interval: u32) -> Result<AutoStoryView> {
    if !(1..=100).contains(&interval) {
        return Err(anyhow!("生成间隔须为 1—100 轮"));
    }
    let state = app.state::<AppState>();
    let core = state.god_agent.as_ref().context("导演服务不可用")?;
    let _guard = core.director.save_gate.lock().await;
    let handle = game_status_handle(app).await;
    let (was_enabled, phase) = {
        let gs = handle.lock().await;
        (gs.auto_story.enabled, gs.auto_story.phase)
    };
    if !enabled && matches!(phase, StoryPhase::Playing | StoryPhase::Entering) {
        crate::api::script::abort_running_script(app).await;
    }
    if enabled
        && !was_enabled
        && !crate::ai_service::god_agent::director::event_tools::gate_allows(app).await
    {
        return Err(anyhow!("请在正常聊天中开启自动小剧情"));
    }
    if enabled
        && crate::ai_service::llm::slot_snapshot(&core.llm)
            .await
            .is_none()
    {
        return Err(anyhow!("请先配置上帝 Agent 模型或可用的聊天模型"));
    }
    let mut gs = handle.lock().await;
    let previous = gs.auto_story.clone();
    if enabled != gs.auto_story.enabled {
        gs.auto_story_cancel.cancel();
        gs.auto_story_cancel = CancellationToken::new();
        gs.auto_story.abandon();
        gs.auto_story.last_error = None;
        gs.auto_story.notice = Some(
            if enabled {
                "已开启，达到设定轮数后准备剧情"
            } else {
                "已关闭自动小剧情"
            }
            .into(),
        );
    }
    gs.auto_story.enabled = enabled;
    gs.auto_story.interval = interval;
    if let Err(error) = persist(app, &gs).await {
        gs.auto_story = previous;
        gs.auto_story.recover();
        gs.auto_story.last_error = Some(format!("保存导演设置失败：{error}"));
        notify(app, &gs);
        return Err(error);
    }
    notify(app, &gs);
    Ok(AutoStoryView::from(&gs.auto_story))
}

pub async fn invalidate(app: &AppHandle) {
    let handle = game_status_handle(app).await;
    let mut gs = handle.lock().await;
    gs.auto_story_cancel.cancel();
    gs.auto_story_cancel = CancellationToken::new();
    if matches!(
        gs.auto_story.phase,
        StoryPhase::Playing | StoryPhase::Entering
    ) {
        if gs.auto_story.phase == StoryPhase::Playing {
            gs.preview_generation = gs.preview_generation.wrapping_add(1);
        }
        if gs
            .script_status
            .as_ref()
            .is_some_and(super::play::is_automatic)
        {
            gs.current_role_id = gs.auto_story.previous_role_id;
            gs.script_status = None;
            gs.clear_pending_temporary_memories();
        }
        gs.auto_story.phase = StoryPhase::Interrupted;
        gs.auto_story.last_error = Some("小剧情已停止，已发生的内容不会重播".into());
    } else {
        gs.auto_story.abandon();
    }
    gs.auto_story.enabled = false;
    notify(app, &gs);
}

#[derive(Default)]
pub struct TransitionTurn {
    pub enter_candidate: Option<String>,
    pub temporary: String,
}

pub async fn defer_entry(app: &AppHandle, generation: u64, candidate_id: &str, reason: &str) {
    let state = app.state::<AppState>();
    let Some(core) = state.god_agent.as_ref() else {
        return;
    };
    let _guard = core.director.save_gate.lock().await;
    let handle = game_status_handle(app).await;
    let mut gs = handle.lock().await;
    if gs.preview_generation != generation
        || gs.auto_story.phase != StoryPhase::Entering
        || gs
            .auto_story
            .candidate
            .as_ref()
            .is_none_or(|c| c.id != candidate_id)
    {
        return;
    }
    gs.auto_story.phase = StoryPhase::Ready;
    gs.auto_story.last_error = Some(reason.into());
    if let Err(error) = persist(app, &gs).await {
        gs.auto_story.phase = StoryPhase::Interrupted;
        gs.auto_story.last_error = Some(format!("保存接入状态失败：{error}"));
    }
    notify(app, &gs);
}

pub async fn before_turn(
    app: &AppHandle,
    generation: u64,
    eligible: Option<&str>,
    input: &str,
) -> TransitionTurn {
    use crate::ai_service::game_system::script_engine::responses::{
        NarrationPayload, event_names::SCRIPT_NARRATION,
    };
    use crate::ai_service::game_system::status_ops::{TemporaryMemory, TemporaryPlacement};

    let state = app.state::<AppState>();
    let Some(core) = state.god_agent.as_ref() else {
        return TransitionTurn::default();
    };
    let handle = game_status_handle(app).await;
    let (candidate, cancel, context) = {
        let gs = handle.lock().await;
        if gs.preview_generation != generation
            || !gs.auto_story.enabled
            || gs.script_status.is_some()
            || !matches!(
                gs.auto_story.phase,
                StoryPhase::Ready | StoryPhase::Transition
            )
        {
            return TransitionTurn::default();
        }
        let Some(candidate) = gs
            .auto_story
            .candidate
            .as_ref()
            .filter(|c| Some(c.id.as_str()) == eligible)
        else {
            return TransitionTurn::default();
        };
        (
            candidate.clone(),
            gs.auto_story_cancel.clone(),
            context::capture(&gs),
        )
    };
    let result = tokio::select! {
        _ = cancel.cancelled() => return TransitionTurn::default(),
        result = decide_transition(app, core, context, input, &candidate) => result,
    };
    let Ok(_guard) = core.director.save_gate.try_lock() else {
        return TransitionTurn::default();
    };
    let mut gs = handle.lock().await;
    if cancel.is_cancelled()
        || gs.preview_generation != generation
        || !gs.auto_story.enabled
        || gs
            .auto_story
            .candidate
            .as_ref()
            .is_none_or(|c| c.id != candidate.id)
    {
        return TransitionTurn::default();
    }
    gs.auto_story.candidate.as_mut().unwrap().transition_turns += 1;
    let decision = match result {
        Ok(decision) => decision,
        Err(error) => {
            if gs.auto_story.candidate.as_ref().unwrap().transition_turns >= 16 {
                gs.auto_story.abandon();
                gs.auto_story.notice =
                    Some("衔接尝试已达上限，本次候选已放弃；从下一轮自由聊天重新计数".into());
            }
            gs.auto_story.last_error = Some(format!("衔接失败，本轮继续自由聊天：{error}"));
            if let Err(error) = persist(app, &gs).await {
                gs.auto_story.phase = StoryPhase::Interrupted;
                gs.auto_story.last_error = Some(format!("保存衔接状态失败：{error}"));
            }
            notify(app, &gs);
            return TransitionTurn::default();
        },
    };
    let mut turn = TransitionTurn::default();
    let mut narrated = false;
    gs.auto_story.last_error = None;
    tracing::info!(action = ?decision.action, candidate_id = %candidate.id, "[AutoStory] 衔接判断完成");
    gs.auto_story.notice = Some(format!(
        "{}：{}",
        match decision.action {
            TransitionAction::Wait => "继续等待",
            TransitionAction::Guide => "正在铺垫",
            TransitionAction::Enter => "准备进入剧情",
            TransitionAction::Abandon => "已放弃本次剧情",
        },
        decision.reason
    ));
    match decision.action {
        TransitionAction::Abandon => gs.auto_story.abandon(),
        TransitionAction::Enter => {
            gs.auto_story.phase = StoryPhase::Entering;
            turn.enter_candidate = Some(candidate.id);
        },
        TransitionAction::Wait | TransitionAction::Guide => {
            if gs.auto_story.candidate.as_ref().unwrap().transition_turns >= 16 {
                gs.auto_story.abandon();
                gs.auto_story.notice =
                    Some("本次剧情未找到合适的接入时机，后续聊天将准备新的剧情".into());
            } else if decision.action == TransitionAction::Guide {
                gs.auto_story.phase = StoryPhase::Transition;
                if !decision.narration.trim().is_empty() {
                    let result = record_narration(&mut gs, &state.db, &decision.narration, || {
                        crate::ai_service::message_system::events::emit(
                            app,
                            SCRIPT_NARRATION,
                            &NarrationPayload {
                                text: decision.narration.clone(),
                                display_name: None,
                                duration: Some(-1.0),
                            },
                        )
                    })
                    .await;
                    match result {
                        Ok(()) => {
                            narrated = true;
                            gs.auto_story
                                .candidate
                                .as_mut()
                                .unwrap()
                                .narrations
                                .push(decision.narration);
                        },
                        Err(error) => {
                            gs.auto_story.phase = StoryPhase::Interrupted;
                            gs.auto_story.last_error =
                                Some(format!("旁白未加入，本轮继续聊天：{error}"));
                        },
                    }
                }
                if gs.auto_story.phase != StoryPhase::Interrupted
                    && !decision.guidance.trim().is_empty()
                {
                    turn.temporary = format!(
                        "{{旁白: （本轮临时剧情引导：{}。优先接住玩家当前的话，不替玩家决定。）}}",
                        decision.guidance
                    );
                    gs.queue_temporary_memory(TemporaryMemory {
                        text: turn.temporary.clone(),
                        placement: TemporaryPlacement::IntoUser,
                    });
                }
            }
        },
    }
    if narrated
        && let Some(save_id) = gs.active_save_id
        && let Err(error) = SaveRepo::sync_lines(&state.db, save_id, &gs.line_list, false).await
    {
        gs.auto_story.phase = StoryPhase::Interrupted;
        gs.auto_story.last_error = Some(format!("保存已发生的旁白失败：{error}"));
        turn.enter_candidate = None;
    }
    if let Err(error) = persist(app, &gs).await {
        gs.auto_story.phase = StoryPhase::Interrupted;
        gs.auto_story.last_error = Some(format!("保存衔接状态失败：{error}"));
        turn.enter_candidate = None;
    }
    notify(app, &gs);
    turn
}

pub async fn completed_turn(app: AppHandle, generation: u64, counting_round: &CancellationToken) {
    let state = app.state::<AppState>();
    let Some(core) = state.god_agent.clone() else {
        return;
    };
    if !crate::ai_service::god_agent::director::event_tools::gate_allows(&app).await {
        return;
    }
    let handle = game_status_handle(&app).await;
    let pending = {
        let _guard = core.director.save_gate.lock().await;
        let mut gs = handle.lock().await;
        if counting_round.is_cancelled()
            || gs.preview_generation != generation
            || !gs.auto_story.enabled
            || gs.auto_story.phase != StoryPhase::Idle
        {
            return;
        }
        let pending = if gs.auto_story.complete_round() {
            let id = uuid::Uuid::new_v4().to_string();
            tracing::info!(request_id = %id, "[AutoStory] 达到阈值，开始后台生成");
            gs.auto_story.request_id = Some(id.clone());
            gs.auto_story.last_error = None;
            gs.auto_story.notice = Some("正在根据近期聊天生成剧情和大纲".into());
            Some((id, gs.auto_story_cancel.clone(), context::capture(&gs)))
        } else {
            None
        };
        if let Err(error) = persist(&app, &gs).await {
            gs.auto_story.phase = StoryPhase::Interrupted;
            gs.auto_story.last_error = Some(format!("保存剧情状态失败：{error}"));
            notify(&app, &gs);
            return;
        }
        notify(&app, &gs);
        pending
    };
    if let Some((id, cancel, context)) = pending {
        tokio::spawn(generate(app, core, generation, id, cancel, context));
    }
}

async fn generate(
    app: AppHandle,
    core: Arc<GodAgentCore>,
    generation: u64,
    id: String,
    cancel: CancellationToken,
    context: Value,
) {
    let Some(result) = generation_budget(&cancel, generate_plan(&app, &core, context)).await else {
        return;
    };
    let _guard = core.director.save_gate.lock().await;
    let handle = game_status_handle(&app).await;
    let mut gs = handle.lock().await;
    if !apply_generation_result(&mut gs, generation, id, &cancel, result) {
        return;
    }
    if let Err(error) = persist(&app, &gs).await {
        gs.auto_story.phase = StoryPhase::Interrupted;
        gs.auto_story.last_error = Some(format!("保存候选剧情失败：{error}"));
    }
    notify(&app, &gs);
}

pub(super) async fn generation_budget(
    cancel: &CancellationToken,
    work: impl std::future::Future<Output = Result<StoryPlan>>,
) -> Option<Result<StoryPlan>> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => None,
        result = tokio::time::timeout(GENERATION_BUDGET, work) => {
            Some(result.map_err(|_| anyhow!("后台生成与修正的五分钟总时间已耗尽，后续聊天会重新准备")).and_then(|result| result))
        }
    }
}

pub(super) fn apply_generation_result(
    gs: &mut GameStatus,
    generation: u64,
    id: String,
    cancel: &CancellationToken,
    result: Result<StoryPlan>,
) -> bool {
    if cancel.is_cancelled()
        || gs.preview_generation != generation
        || !gs.auto_story.enabled
        || gs.auto_story.request_id.as_deref() != Some(id.as_str())
        || gs.auto_story.phase != StoryPhase::Generating
    {
        return false;
    }
    gs.auto_story.request_id = None;
    gs.auto_story.completed_rounds = 0;
    match result {
        Ok(plan) => {
            gs.auto_story.last_error = None;
            tracing::info!(request_id = %id, title = %plan.title, "[AutoStory] 候选已就绪");
            gs.auto_story.candidate = Some(StoryCandidate {
                id,
                plan,
                transition_turns: 0,
                narrations: Vec::new(),
            });
            gs.auto_story.phase = StoryPhase::Ready;
            gs.auto_story.notice =
                Some("剧情已生成，可展开查看大纲；下一轮聊天开始判断衔接".into());
        },
        Err(error) => {
            gs.auto_story.candidate = None;
            tracing::warn!(request_id = %id, "[AutoStory] 生成失败：{error}");
            gs.auto_story.phase = StoryPhase::Idle;
            gs.auto_story.last_error = Some(format!("小剧本生成失败：{error:#}"));
            gs.auto_story.notice = Some("本次未生成可播放剧情，达到设定轮数后重新准备".into());
        },
    }
    true
}

async fn generate_plan(app: &AppHandle, core: &GodAgentCore, context: Value) -> Result<StoryPlan> {
    let mut assets = crate::api::script_editor::editor_list_global_assets()
        .await
        .map_err(|e| anyhow!(e))?;
    assets.sound = assets.music.clone();
    let available_roles: Vec<Value> =
        crate::db::managers::role_repo::RoleRepo::get_all_main_roles(&app.state::<AppState>().db)
            .await?
            .into_iter()
            .map(|role| json!({"role_id": role.id, "name": role.name}))
            .collect();
    let schema = crate::ai_service::game_system::script_engine::schema::build_schema();
    let events: Vec<_> = schema
        .events
        .iter()
        .filter(|e| STORY_EVENTS.contains(&e.type_key))
        .collect();
    let task = AgentTask {
        system_prompt: format!("你是自动小剧情导演。根据真实聊天、人物关系、较早记忆和当前现场准备小剧情，开场与全部后续章节合计最多 {MAX_STORY_EVENTS} 个事件。\
            规模服从剧情，不要凑数。只用给出的事件和真实素材；不要假设玩家未来会接受邀请或选择选项。\
            根据情境组合动态对话、旁白、自由输入、自由对话、适量选项和分支，避免全程只有聊天、自由对话或选项。\
            有可用素材且情境适合时，主动安排背景、音乐、音效、环境音和背景效果变化；不强求每类事件出现，不为凑类型打断剧情。\
            当前聊天人物使用 MAIN；其他人物通过 roles 绑定可用角色或现场角色的真实 role_id，先用 modify_character 安排登场与感知。ai_dialogue 的 prompt 是执行时的临时方向，要结合届时的最新上下文自然推进，\
            不要复述刚刚已回答的问题。尽量用动态 AI 对话，旁白只描述现场，不替玩家说话或行动。\
            opening 单独说明地点、在场角色、必要前提和开场情境，不包含完整剧情。outline 给用户概述剧情发展和可能的选项。\
            每个事件必须使用 type 字段，值取自字典的 typeKey，事件参数直接平铺在同一个对象中，不包在 args 或 parameters 里。\
            events 是 intro 开场；需要分支时用 chapters 提供后续章节，chapter_end 只跳到候选内章节或 end。不要制造重复循环。\
            choices 等真实玩家选择，再用 actions 的 set_var 修改变量；动作格式为 {{\"type\":\"set_var\",\"content\":\"topic = quiet\"}}，表达式写在 content。\
            自动记录实际选择，不用 add_line 代写玩家台词。set_variable 用 options 中的 actions 设置变量。\
            这只是后台草案，尚未发生；不会立即播放。本次只调用 submit_director_story 提交一份完整草案，不调用舞台工具。"),
        payload: json!({"actual_context": context, "available_roles": available_roles, "assets": assets, "event_schema": events, "common_fields": schema.common_fields, "condition_syntax": schema.condition_syntax, "action_types": schema.action_types}).to_string(),
        tool_names: vec![SUBMIT_STORY.into()],
        max_rounds: 1,
    };
    generate_with_repairs(task, |task| async move { core.run_task(&task, app).await }).await
}

pub(super) async fn generate_with_repairs<F: std::future::Future<Output = Result<AgentOutput>>>(
    mut task: AgentTask,
    mut run: impl FnMut(AgentTask) -> F,
) -> Result<StoryPlan> {
    let original_request = serde_json::from_str::<Value>(&task.payload)?;
    for attempt in 0..=MAX_REPAIRS {
        let output = run(task.clone()).await.context("生成模型请求失败")?;
        let error = match parse_result(&output, SUBMIT_STORY, "plan") {
            Ok(plan) => return Ok(plan),
            Err(error) => error,
        };
        if output.calls.iter().any(|call| {
            serde_json::from_str::<Value>(&call.result)
                .ok()
                .is_some_and(|result| {
                    matches!(
                        result.pointer("/error/code").and_then(Value::as_str),
                        Some(
                            "timeout"
                                | "tool_error"
                                | "serialization_error"
                                | "execution_uncertain"
                                | "tool_not_found"
                                | "tool_not_allowed"
                        )
                    )
                })
        }) {
            return Err(error.context("剧本提交工具执行失败"));
        }
        if attempt == MAX_REPAIRS {
            return Err(error.context(format!("连续 {MAX_REPAIRS} 次修正后仍未通过校验")));
        }
        let repair = attempt + 1;
        tracing::warn!("[AutoStory] 草稿校验失败，准备第 {repair}/{MAX_REPAIRS} 次修正：{error}");
        task.payload = json!({
                "original_request": original_request,
                "previous_submission": output.calls.iter().filter(|call| call.name == SUBMIT_STORY).map(|call| &call.arguments).collect::<Vec<_>>(),
                "validation_error": error.to_string(),
                "tool_results": output.calls.iter().map(|call| &call.result).collect::<Vec<_>>(),
                "instruction": format!("这是第 {repair}/{MAX_REPAIRS} 次修正。草稿未执行；请按全部错误路径修正，并重新提交完整剧本一次。")
            }).to_string();
    }
    unreachable!("有限修正循环必定返回结果")
}

pub async fn decide_transition(
    app: &AppHandle,
    core: &GodAgentCore,
    context: Value,
    input: &str,
    candidate: &StoryCandidate,
) -> Result<TransitionDecision> {
    let task = AgentTask {
        system_prompt: "你负责让正常聊天自然衔接小剧情。每轮根据最新用户输入、实际对话与候选的开场要求判断。\
            用户当下意图优先，不可替玩家同意、移动、说话或选择。\
            wait=此轮不干预；guide=适合补充少量旁白或临时引导；enter=必要开场条件已实际满足；\
            abandon=玩家拒绝前提、话题已不适合或继续铺垫只会反复。\
            不要求每轮旁白，不要求两三轮内进入，也不要重复已有旁白无限引导。\
            narration 只能描述当前实际发生、适合向用户展示的环境或动作；guidance 是仅给人物本轮看的方向，\
            不能作为既成事实。先让人物正常接住用户的问题，再交接剧情。仅调用 submit_story_transition 一次。".into(),
        payload: context::transition_payload(context, input, candidate).to_string(),
        tool_names: vec![SUBMIT_TRANSITION.into()],
        max_rounds: 1,
    };
    let output = tokio::time::timeout(Duration::from_secs(12), core.run_task(&task, app))
        .await
        .map_err(|_| anyhow!("衔接判断超时，本轮继续正常聊天"))??;
    parse_result(&output, SUBMIT_TRANSITION, "decision")
}

fn parse_result<T: DeserializeOwned>(output: &AgentOutput, tool: &str, field: &str) -> Result<T> {
    let calls: Vec<_> = output
        .calls
        .iter()
        .filter(|call| call.name == tool)
        .collect();
    if calls.len() != 1 {
        return Err(anyhow!("需要提交一次有效的导演结果"));
    }
    let call = calls[0];
    if !call.ok {
        return Err(anyhow!(call.error_message()));
    }
    let value: Value = serde_json::from_str(&call.result)?;
    serde_json::from_value(value.get(field).cloned().context("导演结果缺少内容")?)
        .map_err(Into::into)
}
