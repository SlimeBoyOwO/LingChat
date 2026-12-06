//! 氛围选曲能力：每隔若干轮对话，按最近台词、场景与时间判断要不要换背景音乐。
//!
//! 只从写了描述的曲目里挑；曲目多于检索阈值时让模型先用 `search_music` 按氛围检索候选。
//! 切歌由 `switch_music` 广播给前端智能音乐控制器，按 Agent 优先级生效。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::Result;
use serde_json::Value;
use tauri::AppHandle;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::god_agent::config::GodTier;
use crate::ai_service::god_agent::core::GodAgentCore;
use crate::ai_service::tools::agent::AgentTask;
use crate::ai_service::tools::builtin::music::{
    MusicEntry, SEARCH_MUSIC, SWITCH_MUSIC, all_music, current_track, last_pick, rag_threshold,
    same_path, smart_config,
};
use crate::ai_service::types::GameLine;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::PromptRole;

/// 氛围选曲配置，取自 `music.smart` 的 agent 段（前端维护）。
pub struct MusicAgentConfig {
    pub enabled: bool,
    pub interval: usize,
    pub window: usize,
}

impl MusicAgentConfig {
    pub fn load(app: &AppHandle) -> Self {
        let config = smart_config(app);
        let num = |key: &str, default: u64| {
            config
                .pointer(&format!("/agent/{key}"))
                .and_then(Value::as_u64)
                .unwrap_or(default)
                .max(1) as usize
        };
        let flag = |pointer: &str, default: bool| {
            config
                .pointer(pointer)
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        Self {
            enabled: flag("/enabled", true) && flag("/agent/enabled", false),
            interval: num("interval", 15),
            window: num("window", 25),
        }
    }
}

static ROUNDS: AtomicUsize = AtomicUsize::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// 记一轮对话，累计到间隔时返回 true 并清零。
pub fn tick_round(interval: usize) -> bool {
    let rounds = ROUNDS.fetch_add(1, Ordering::Relaxed) + 1;
    if rounds < interval {
        return false;
    }
    ROUNDS.store(0, Ordering::Relaxed);
    true
}

/// 锁内快照：最近台词与当前场景 ID。只取对话与旁白，人设、工具结果与系统提示都不算。
pub fn capture(gs: &GameStatus, window: usize) -> (Vec<GameLine>, Option<String>) {
    let system_hint = PromptRole::System.display_name();
    let mut lines: Vec<GameLine> = gs
        .line_list
        .iter()
        .filter(|l| match l.attribute() {
            LineAttribute::System | LineAttribute::Tool => false,
            LineAttribute::Assistant => !l.base.content.trim().is_empty(),
            LineAttribute::User => l.base.display_name.as_deref() != Some(system_hint),
        })
        .rev()
        .take(window)
        .cloned()
        .collect();
    lines.reverse();
    (lines, gs.current_scene_id.clone())
}

/// 判断并按需切换背景音乐。上一次还没跑完时直接跳过。
pub async fn select_music(
    core: &GodAgentCore,
    lines: &[GameLine],
    scene_id: Option<String>,
    app: &AppHandle,
) -> Result<()> {
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let result = run(core, lines, scene_id, app).await;
    RUNNING.store(false, Ordering::Release);
    result
}

async fn run(
    core: &GodAgentCore,
    lines: &[GameLine],
    scene_id: Option<String>,
    app: &AppHandle,
) -> Result<()> {
    let library = all_music(app).await;
    let described: Vec<&MusicEntry> = library
        .iter()
        .filter(|m| !m.description.is_empty())
        .collect();
    if described.is_empty() {
        tracing::debug!("[MusicAgent] 没有写过描述的音乐，跳过选曲");
        return Ok(());
    }
    let use_search = described.len() > rag_threshold(app);

    let mut payload = format!("【当前时间】{}\n", chrono::Local::now().format("%H:%M"));

    let scene = scene_id.and_then(|id| {
        SceneStore::new(&crate::api::data_dir())
            .load_all()
            .ok()?
            .into_iter()
            .find(|s| s.id == id)
    });
    if let Some(scene) = scene {
        payload.push_str(&format!(
            "【当前场景】{}：{}\n",
            scene.name, scene.description
        ));
    }

    let current = current_track(app);
    match current
        .as_ref()
        .and_then(|url| library.iter().find(|m| same_path(&m.url, url)))
    {
        Some(track) => {
            let description = if track.description.is_empty() {
                "（无描述）"
            } else {
                &track.description
            };
            payload.push_str(&format!("【正在播放】{}：{description}\n", track.label));
            let picked_by_self = last_pick().is_some_and(|p| same_path(&p, &track.url));
            if !picked_by_self {
                payload.push_str(
                    "（这首不是你上次选的，可能是玩家亲自换的；除非对话氛围已明显转变，否则保持）\n",
                );
            }
        },
        None => payload.push_str("【正在播放】无\n"),
    }

    if use_search {
        payload.push_str(&format!(
            "【候选音乐】曲库共有 {} 首带描述的音乐，请先用 search_music 按想要的氛围检索候选\n",
            described.len()
        ));
    } else {
        payload.push_str("【候选音乐】\n");
        for track in &described {
            payload.push_str(&format!("- {}：{}\n", track.label, track.description));
        }
    }

    payload.push_str("【最近对话（由旧到新）】\n");
    for line in lines {
        let name = line.base.display_name.as_deref().unwrap_or("旁白");
        payload.push_str(&format!("{name}: {}\n", line.base.content));
    }

    let task = AgentTask {
        system_prompt: "你是这段对话的背景音乐选曲师。阅读用户给出的场景、时间、正在播放的音乐与最近对话，\
             判断当前背景音乐是否贴合对话此刻的情绪与氛围。\n\
             - 贴合、或者拿不准时，不要调用任何工具，保持当前音乐。\n\
             - 氛围明显不搭时，从候选音乐里挑一首最贴合的，调用 switch_music 切换，name 用候选的曲目名。\n\
             - 只能选候选里的音乐，不要编造曲名；避免频繁切换。"
            .to_string(),
        payload,
        tool_names: if use_search {
            vec![SEARCH_MUSIC.to_string(), SWITCH_MUSIC.to_string()]
        } else {
            vec![SWITCH_MUSIC.to_string()]
        },
        max_rounds: if use_search { 3 } else { 1 },
    };
    let output = core.run_task(GodTier::Medium, &task, app).await?;
    match output.calls.iter().find(|c| c.name == SWITCH_MUSIC) {
        Some(call) if call.ok => tracing::info!("[MusicAgent] 已切歌: {}", call.arguments),
        Some(call) => tracing::warn!("[MusicAgent] 切歌未生效: {}", call.error_message()),
        None => tracing::info!("[MusicAgent] 保持当前音乐"),
    }
    Ok(())
}
