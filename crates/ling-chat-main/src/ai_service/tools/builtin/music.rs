//! 音乐工具：`search_music` 按描述检索曲库，`switch_music` 切换背景音乐。
//!
//! 同时注册进聊天注册表（角色响应「放首歌」）与上帝 Agent 注册表（智能音乐的氛围选曲）。
//! 切歌不直接改状态，而是广播 `smart-music:agent-pick`，由前端智能音乐控制器按 Agent
//! 优先级接管；智能音乐关闭或剧本中则直接切换。

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;

use crate::AppState;
use crate::ai_service::embedding::{Embedder, cosine_similarity};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::types::ToolDefinition;

pub const SEARCH_MUSIC: &str = "search_music";
pub const SWITCH_MUSIC: &str = "switch_music";
const AGENT_PICK_EVENT: &str = "smart-music:agent-pick";

/// 有描述的曲目超过这个数时改走向量检索，否则直接全部给出。
pub const DEFAULT_RAG_THRESHOLD: usize = 10;

/// 曲库里的一首歌：路径、显示名（别名优先）与描述。
#[derive(Clone)]
pub struct MusicEntry {
    pub url: String,
    pub label: String,
    pub description: String,
}

impl MusicEntry {
    pub(super) fn matches_name(&self, name: &str) -> bool {
        self.label == name
            || std::path::Path::new(&self.url)
                .file_stem()
                .is_some_and(|stem| stem == name)
    }
}

pub async fn all_music(app: &AppHandle) -> Vec<MusicEntry> {
    crate::api::music::get_music_list(app.clone())
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|item| MusicEntry {
            label: match item.meta.alias.trim() {
                "" => item.name,
                alias => alias.to_string(),
            },
            description: item.meta.description.trim().to_string(),
            url: item.url,
        })
        .collect()
}

/// 只有写了描述的曲目才参与选曲。
pub async fn described_music(app: &AppHandle) -> Vec<MusicEntry> {
    all_music(app)
        .await
        .into_iter()
        .filter(|m| !m.description.is_empty())
        .collect()
}

/// 智能音乐配置里的检索阈值（`music.smart` 的 agent.ragThreshold）。
pub fn rag_threshold(app: &AppHandle) -> usize {
    smart_config(app)
        .pointer("/agent/ragThreshold")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(DEFAULT_RAG_THRESHOLD)
        .max(1)
}

pub fn smart_config(app: &AppHandle) -> Value {
    app.store(crate::config::STORE_FILE)
        .ok()
        .and_then(|store| store.get(crate::config::keys::MUSIC_SMART))
        .unwrap_or(Value::Null)
}

/// 前端保存的当前曲目路径（`None` 表示没有播放）。
pub fn current_track(app: &AppHandle) -> Option<String> {
    app.store(crate::config::STORE_FILE)
        .ok()
        .and_then(|store| store.get(crate::config::session::LAST_BGM_TRACK))
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|t| !t.is_empty() && t != "None")
}

pub fn same_path(a: &str, b: &str) -> bool {
    a.replace('\\', "/") == b.replace('\\', "/")
}

/// 选曲 Agent 最近一次切到的曲目，用来判断当前曲目是不是别人（玩家、聊天角色、场景）换的。
static LAST_PICK: Mutex<Option<String>> = Mutex::new(None);

pub fn last_pick() -> Option<String> {
    LAST_PICK.lock().ok().and_then(|g| g.clone())
}

/// 检索语料向量缓存：文本 → 归一化向量。描述改了文本就变，旧条目自然不再命中。
static VECTORS: LazyLock<Mutex<HashMap<String, Vec<f32>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn corpus_text(entry: &MusicEntry) -> String {
    format!("{}：{}", entry.label, entry.description)
}

/// 按描述与查询的相似度取前 `top_k` 首；嵌入后端不可用时返回 None。
async fn rank_by_embedding(
    app: &AppHandle,
    query: &str,
    entries: &[MusicEntry],
    top_k: usize,
) -> Option<Vec<MusicEntry>> {
    let engine = app.state::<AppState>().embedding.clone();
    if !engine.is_enabled() {
        return None;
    }
    let texts: Vec<String> = entries.iter().map(corpus_text).collect();
    let query = query.to_string();
    let ranked = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<usize>> {
        let pending: Vec<String> = {
            let cache = VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            texts
                .iter()
                .filter(|t| !cache.contains_key(*t))
                .cloned()
                .collect()
        };
        if !pending.is_empty() {
            let vectors = engine.embed_batch(&pending)?;
            let mut cache = VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            cache.extend(pending.into_iter().zip(vectors));
        }
        let query_vec = engine.embed(&query)?;
        let cache = VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut scored: Vec<(usize, f32)> = texts
            .iter()
            .enumerate()
            .filter_map(|(i, t)| cache.get(t).map(|v| (i, cosine_similarity(&query_vec, v))))
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(scored.into_iter().take(top_k).map(|(i, _)| i).collect())
    })
    .await;
    match ranked {
        Ok(Ok(indices)) => Some(indices.into_iter().map(|i| entries[i].clone()).collect()),
        Ok(Err(e)) => {
            tracing::warn!("[Music] 音乐检索失败，回退为全部候选: {e:#}");
            None
        },
        Err(e) => {
            tracing::warn!("[Music] 音乐检索任务异常: {e}");
            None
        },
    }
}

fn entry_json(entry: &MusicEntry) -> Value {
    json!({"name": entry.label, "description": entry.description})
}

/// search_music：按氛围描述检索有描述的曲目。
pub struct SearchMusic;

#[async_trait]
impl Tool for SearchMusic {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SEARCH_MUSIC,
            "按氛围、情绪、曲风等关键特征检索曲库中的背景音乐，返回最匹配的曲目名与描述。\
             想换背景音乐但不确定有哪些歌时先调用本工具，再用返回的曲目原名播放。",
            json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "想要的音乐特征，例如「轻快温暖的钢琴曲」「紧张的战斗音乐」"
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "有什么适合现在听的歌",
            "找一首安静的音乐",
            "曲库里有没有欢快的歌",
        ])
    }

    /// 首次检索要嵌入整个曲库的描述，默认 2 秒不够。
    fn timeout_hint(&self) -> Option<Duration> {
        Some(Duration::from_secs(10))
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let query = arguments
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if query.is_empty() {
            return Err(ToolError::InvalidArguments("缺少 query 参数".into()));
        }
        let app = context.require_app()?;
        let entries = described_music(&app).await;
        if entries.is_empty() {
            return Ok(json!({
                "ok": true,
                "music": [],
                "note": "曲库里还没有写过描述的音乐，无法按氛围挑选。",
            }));
        }
        let top_k = rag_threshold(&app);
        let hits = if entries.len() <= top_k {
            entries
        } else {
            rank_by_embedding(&app, &query, &entries, top_k)
                .await
                .unwrap_or(entries)
        };
        Ok(json!({
            "ok": true,
            "music": hits.iter().map(entry_json).collect::<Vec<_>>(),
        }))
    }
}

/// switch_music：切换背景音乐。`by_agent` 为智能音乐 Agent 自动选曲，不解除玩家的暂停。
pub struct SwitchMusic {
    pub by_agent: bool,
}

/// 按显示名或文件名找曲目：先精确匹配，再忽略大小写的包含匹配。
fn find_track<'a>(entries: &'a [MusicEntry], name: &str) -> Option<&'a MusicEntry> {
    let stem = |url: &str| {
        std::path::Path::new(url)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    let lower = name.to_lowercase();
    entries
        .iter()
        .find(|m| m.matches_name(name) || same_path(&m.url, name))
        .or_else(|| {
            entries.iter().find(|m| {
                m.label.to_lowercase().contains(&lower)
                    || stem(&m.url).to_lowercase().contains(&lower)
            })
        })
}

#[async_trait]
impl Tool for SwitchMusic {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SWITCH_MUSIC,
            "把背景音乐切换到曲库中的指定曲目。name 用 search_music 返回的曲目名；\
             找不到明确对应的曲目就不要切换。",
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "曲目名"}
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "放首歌吧",
            "换一首背景音乐",
            "来点轻松的音乐",
            "这首歌听腻了",
        ])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let name = arguments
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            return Err(ToolError::InvalidArguments("缺少 name 参数".into()));
        }
        let app = context.require_app()?;
        let entries = all_music(&app).await;
        let Some(track) = find_track(&entries, &name) else {
            return Err(ToolError::Execution(format!(
                "曲库里没有「{name}」，请先用 search_music 查找"
            )));
        };
        if current_track(&app).is_some_and(|c| same_path(&c, &track.url)) {
            return Ok(json!({"ok": true, "name": track.label, "note": "这首已经在播放了"}));
        }
        if self.by_agent
            && let Ok(mut last) = LAST_PICK.lock()
        {
            *last = Some(track.url.clone());
        }
        app.emit(
            AGENT_PICK_EVENT,
            json!({"url": track.url, "resume": !self.by_agent}),
        )
        .map_err(|e| ToolError::Execution(format!("广播切歌失败: {e}")))?;
        let label = &track.label;
        tracing::info!("[Music] 切换背景音乐: {label}");
        Ok(json!({"ok": true, "name": track.label}))
    }
}
