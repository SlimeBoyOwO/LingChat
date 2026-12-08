//! 约化记忆召回：对当前角色的原子记忆单元（AMU）做向量 TopK，供自动回忆与 `memory_search` 共用。
//!
//! 候选 = 角色运行时缓存的存档级笔记 + 该角色的全局手记（按角色懒加载，写笔记后失效）。
//! 缺向量或向量模型不符的单元在召回时批量补算：存档级写回运行时缓存、存档时落库，
//! 全局手记直接写库。查询向量与检索结果各一份 LRU。

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, ensure};
use ling_chat_notes::embedding::{Embedder, cosine_similarity};
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use super::cache::{CacheUsage, MemoryCacheConfig, MemoryCacheStats, MemoryCaches};
use super::notes::{RuntimeNote, encode_embedding, global_from_rows, global_unit_db_id, next_id};
use super::persistent::PersistentMemorySystem;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::status_ops::{
    TemporaryMemory, TemporaryPlacement, apply_temporary,
};
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::managers::memory_note_repo::MemoryNoteRepo;
use crate::utils::prompt::PromptRole;

pub const EPHEMERAL_MEMORY_RESULT: &str = "{\"ephemeral\":true,\"message\":\"历史检索资料仅供当轮参考，未写入聊天历史；需要时请重新检索。\"}";

/// 自动回忆注入位置；换落点只改这里（或给枚举加新变体）。
const RECALL_PLACEMENT: TemporaryPlacement = TemporaryPlacement::PrependToUser;

pub const DEFAULT_TOP_K: usize = 5;
pub const MAX_TOP_K: usize = 10;
/// 余弦相似度下限，低于它的单元不召回。
pub const SCORE_THRESHOLD: f32 = 0.5;
/// 一轮内自动回忆与工具检索合计最多提供的单元数。
const MAX_TURN_HITS: usize = 10;
const EMBED_BATCH: usize = 32;

fn hash_of(value: &impl Serialize) -> Result<u64> {
    let text = serde_json::to_string(value)?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    Ok(hasher.finish())
}

/// 固定生成任务开始时的角色和历史，防止旧回复被写入新会话。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecallStamp {
    pub save_id: Option<i32>,
    pub role_id: i32,
    pub display_name: String,
    pub generation: u64,
    player_role_id: Option<i32>,
    revision: u64,
    lines: Vec<u64>,
}

impl RecallStamp {
    pub fn capture(status: &GameStatus, display_name: String) -> Result<Self> {
        Ok(Self {
            save_id: status.active_save_id,
            role_id: status
                .current_role_id
                .ok_or_else(|| anyhow!("当前没有对话角色"))?,
            display_name,
            generation: status.preview_generation,
            player_role_id: status.player.player_role_id,
            revision: 0,
            lines: line_fingerprints(&status.line_list)?,
        })
    }

    pub fn matches(&self, status: &GameStatus) -> bool {
        status.current_role_id == Some(self.role_id) && self.matches_history(status)
    }

    pub fn matches_history(&self, status: &GameStatus) -> bool {
        // 允许在本轮末尾追加新台词，但之前的历史必须保持不变。
        status.active_save_id == self.save_id
            && status.player.player_role_id == self.player_role_id
            && status.preview_generation == self.generation
            && status.line_list.len() >= self.lines.len()
            && line_fingerprints(&status.line_list[..self.lines.len()])
                .is_ok_and(|lines| lines == self.lines)
    }
}

// 只比较会影响对话的内容与感知权限，保存时补齐数据库 ID 不应误判为历史变化。
fn line_fingerprints(lines: &[GameLine]) -> Result<Vec<u64>> {
    lines
        .iter()
        .map(|line| {
            let mut perceived = line.perceived_role_ids.clone();
            perceived.sort_unstable();
            perceived.dedup();
            hash_of(&(
                line.attribute(),
                line.sender_role_id(),
                &line.base.round_id,
                &line.base.display_name,
                line.content(),
                &line.base.action_content,
                &line.base.tool_call,
                perceived,
            ))
        })
        .collect()
}

/// 本轮已经提供过的单元，自动回忆与多次工具检索共用，避免重复注入。
#[derive(Default)]
struct RecallBudget {
    seen: HashSet<u64>,
    hits: usize,
}

pub struct RecallSession {
    stamp: RwLock<RecallStamp>,
    budget: Mutex<RecallBudget>,
    base_context: RwLock<Vec<LlmMessage>>,
}

impl std::fmt::Debug for RecallSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecallSession")
            .finish_non_exhaustive()
    }
}

impl RecallSession {
    pub fn new(stamp: RecallStamp, messages: &[LlmMessage]) -> Arc<Self> {
        // 保存注入检索资料之前的上下文，笔记修改后才能撤掉旧引用并继续对话。
        Arc::new(Self {
            stamp: RwLock::new(stamp),
            budget: Mutex::new(RecallBudget::default()),
            base_context: RwLock::new(messages.to_vec()),
        })
    }

    pub fn stamp(&self) -> RecallStamp {
        self.stamp
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn matches(&self, status: &GameStatus) -> bool {
        self.stamp
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .matches(status)
    }

    pub fn is_current(&self, stamp: &RecallStamp) -> bool {
        *self.stamp.read().unwrap_or_else(|error| error.into_inner()) == *stamp
    }

    pub fn base_context(&self) -> Vec<LlmMessage> {
        self.base_context
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn latest_base_user_message(&self) -> Option<LlmMessage> {
        self.base_context
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .rfind(|message| message.role == "user")
            .cloned()
    }

    pub fn append_context(&self, message: LlmMessage) {
        self.base_context
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .push(message);
    }

    pub fn prepend_context(&self, message: LlmMessage) {
        self.base_context
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(0, message);
    }

    /// 写笔记前先作废旧引用；递增版本让队列中尚未发布的旧回复也失效。
    pub fn invalidate_references(&self) {
        let mut stamp = self
            .stamp
            .write()
            .unwrap_or_else(|error| error.into_inner());
        stamp.revision = stamp.revision.wrapping_add(1);
        // 重建上下文会撤掉旧引用，去重记录也要清理；已消耗的条数仍按整轮累计。
        self.budget
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .seen
            .clear();
    }

    /// 切换角色后用新上下文重置引用和预算，避免继承旧角色的记忆。
    pub fn rebase(&self, mut stamp: RecallStamp, messages: &[LlmMessage]) {
        let mut current = self
            .stamp
            .write()
            .unwrap_or_else(|error| error.into_inner());
        stamp.revision = current.revision.wrapping_add(1);
        *current = stamp;
        *self
            .budget
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = RecallBudget::default();
        *self
            .base_context
            .write()
            .unwrap_or_else(|error| error.into_inner()) = messages.to_vec();
    }

    /// 从命中里挑出本轮尚未提供的单元，并计入本轮额度。
    fn select(&self, expected: &RecallStamp, hits: &[RecallHit]) -> Result<RecallSelection> {
        ensure!(self.is_current(expected), "检索期间回忆会话已变化");
        let mut budget = self
            .budget
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut selection = RecallSelection::default();
        for hit in hits {
            if budget.seen.contains(&hit.uid) {
                selection.already_provided += 1;
                continue;
            }
            if budget.hits >= MAX_TURN_HITS {
                selection.budget_excluded += 1;
                continue;
            }
            budget.seen.insert(hit.uid);
            budget.hits += 1;
            selection.hits.push(hit.clone());
        }
        Ok(selection)
    }
}

/// 一条命中的原子记忆，附带所属笔记与原文位置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallHit {
    pub uid: u64,
    /// 来自全局手记时为该手记的库 id。
    pub note_id: Option<i32>,
    pub score: f32,
    pub fact: String,
    pub event_time: Option<String>,
    pub note_title: String,
    pub note_summary: String,
    pub note_time: Option<String>,
    /// `line_list` 位置闭区间，仅在本轮历史未变时有效。
    pub start: Option<usize>,
    pub end: Option<usize>,
}

#[derive(Default)]
pub struct RecallSelection {
    pub hits: Vec<RecallHit>,
    pub already_provided: usize,
    pub budget_excluded: usize,
}

/// 最近一次召回的调试快照（记忆面板【回忆】页）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallDebugSnapshot {
    pub status: String,
    pub save_id: Option<i32>,
    pub role_id: i32,
    pub query: String,
    pub model: Option<String>,
    pub candidate_count: usize,
    /// 本次补算向量的单元数。
    pub embedded_count: usize,
    pub threshold: f32,
    pub top_k: usize,
    pub elapsed_ms: u64,
    pub cache: CacheUsage,
    pub hits: Vec<RecallHit>,
    #[serde(skip)]
    pub stamp: RecallStamp,
}

pub struct RecallOutcome {
    pub snapshot: RecallDebugSnapshot,
    pub selection: RecallSelection,
}

struct SearchResult {
    model: String,
    candidate_count: usize,
    embedded_count: usize,
    cache: CacheUsage,
    hits: Vec<RecallHit>,
}

/// 按角色缓存的全局手记；`epoch` 在失效时递增，丢弃失效前发起的加载结果。
#[derive(Default)]
struct GlobalNotes {
    roles: HashMap<i32, (Vec<RuntimeNote>, u64)>,
    epoch: u64,
}

pub struct MemoryRecall {
    db: DatabaseConnection,
    embedder: Arc<dyn Embedder>,
    caches: MemoryCaches,
    slots: Arc<Semaphore>,
    latest: Mutex<Option<RecallDebugSnapshot>>,
    globals: Mutex<GlobalNotes>,
}

impl MemoryRecall {
    pub fn new(db: DatabaseConnection, embedder: Arc<dyn Embedder>) -> Arc<Self> {
        Arc::new(Self {
            db,
            embedder,
            caches: MemoryCaches::new(MemoryCacheConfig::default()),
            slots: Arc::new(Semaphore::new(1)),
            latest: Mutex::new(None),
            globals: Mutex::new(GlobalNotes::default()),
        })
    }

    /// 角色的全局手记或其 AMU 变化后调用。
    pub fn invalidate_global(&self, role_id: i32) {
        let mut globals = self
            .globals
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        globals.roles.remove(&role_id);
        globals.epoch += 1;
    }

    async fn global_view(&self, role_id: i32) -> Result<(Vec<RuntimeNote>, u64)> {
        let epoch = {
            let globals = self
                .globals
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some((notes, revision)) = globals.roles.get(&role_id) {
                return Ok((notes.clone(), *revision));
            }
            globals.epoch
        };
        let notes = global_from_rows(MemoryNoteRepo::list_global_notes(&self.db, role_id).await?);
        let revision = next_id();
        let mut globals = self
            .globals
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if globals.epoch == epoch {
            globals.roles.insert(role_id, (notes.clone(), revision));
        }
        Ok((notes, revision))
    }

    /// 全局 AMU 的向量写库，并同步到缓存（缓存已失效则跳过）。
    async fn store_global_embeddings(
        &self,
        role_id: i32,
        vectors: Vec<(u64, Vec<f32>)>,
        model: &str,
    ) {
        let rows = vectors
            .iter()
            .filter_map(|(uid, vector)| Some((global_unit_db_id(*uid)?, encode_embedding(vector))))
            .collect();
        if let Err(error) = MemoryNoteRepo::store_unit_embeddings(&self.db, rows, model).await {
            tracing::warn!("全局笔记向量写库失败: {error:#}");
        }
        let mut globals = self
            .globals
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some((notes, _)) = globals.roles.get_mut(&role_id) else {
            return;
        };
        let mut vectors: HashMap<u64, Vec<f32>> = vectors.into_iter().collect();
        for unit in notes.iter_mut().flat_map(|note| note.units.iter_mut()) {
            if let Some(vector) = vectors.remove(&unit.uid) {
                unit.embedding = Some(vector);
                unit.embedding_model = Some(model.to_string());
            }
        }
    }

    pub fn debug_snapshot(&self) -> Option<RecallDebugSnapshot> {
        self.latest
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn cache_stats(&self) -> MemoryCacheStats {
        self.caches.stats()
    }

    /// 两个回忆入口都从这里取资料，共用整轮去重和额度。
    #[allow(clippy::too_many_arguments)]
    pub async fn recall(
        self: &Arc<Self>,
        session: &RecallSession,
        system: Option<Arc<PersistentMemorySystem>>,
        query: &str,
        top_k: usize,
        enabled: bool,
        timeout: Duration,
    ) -> Result<RecallOutcome> {
        let stamp = session.stamp();
        let started = Instant::now();
        let top_k = top_k.clamp(1, MAX_TOP_K);
        let mut snapshot = RecallDebugSnapshot {
            status: "disabled".into(),
            save_id: stamp.save_id,
            role_id: stamp.role_id,
            query: query.to_string(),
            model: None,
            candidate_count: 0,
            embedded_count: 0,
            threshold: SCORE_THRESHOLD,
            top_k,
            elapsed_ms: 0,
            cache: CacheUsage::default(),
            hits: Vec::new(),
            stamp: stamp.clone(),
        };
        if !enabled {
        } else if query.trim().is_empty() {
            snapshot.status = "empty_query".into();
        } else {
            // 一次只跑一个召回任务；忙时立即降级，避免每条消息都排队。
            if let Ok(permit) = self.slots.clone().try_acquire_owned() {
                let service = self.clone();
                let query = query.to_owned();
                // 超时只结束本轮等待，后台任务仍持有许可并把补算的向量写回缓存。
                let worker = tokio::spawn(async move {
                    let _permit = permit;
                    service
                        .search(system.as_deref(), stamp.role_id, &query, top_k)
                        .await
                });
                match tokio::time::timeout(timeout, worker).await {
                    Ok(Ok(Ok(result))) => {
                        snapshot.status = if result.candidate_count == 0 {
                            "no_memory".into()
                        } else {
                            "ready".into()
                        };
                        snapshot.model = Some(result.model);
                        snapshot.candidate_count = result.candidate_count;
                        snapshot.embedded_count = result.embedded_count;
                        snapshot.cache = result.cache;
                        snapshot.hits = result.hits;
                    },
                    Ok(Ok(Err(error))) => {
                        tracing::warn!("记忆召回降级: {error:#}");
                        snapshot.status = "unavailable".into();
                    },
                    Ok(Err(error)) => {
                        tracing::warn!("记忆召回任务失败: {error}");
                        snapshot.status = "unavailable".into();
                    },
                    Err(_) => snapshot.status = "timeout".into(),
                }
            } else {
                snapshot.status = "busy".into();
            }
        }
        snapshot.elapsed_ms = started.elapsed().as_millis() as u64;
        *self
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(snapshot.clone());
        let selection = session.select(&snapshot.stamp, &snapshot.hits)?;
        Ok(RecallOutcome {
            snapshot,
            selection,
        })
    }

    async fn search(
        &self,
        system: Option<&PersistentMemorySystem>,
        role_id: i32,
        query: &str,
        top_k: usize,
    ) -> Result<SearchResult> {
        ensure!(self.embedder.is_enabled(), "向量模型不可用");
        let model = self
            .embedder
            .namespace()
            .ok_or_else(|| anyhow!("向量模型尚未就绪"))?;
        let mut embedded_count = 0;
        if let Some(system) = system {
            let (notes, _) = system.recall_view();
            for vectors in self.embed_missing(&notes, &model).await? {
                embedded_count += vectors.len();
                system.store_embeddings(vectors, &model);
            }
        }
        let (global, _) = self.global_view(role_id).await?;
        for vectors in self.embed_missing(&global, &model).await? {
            embedded_count += vectors.len();
            self.store_global_embeddings(role_id, vectors, &model).await;
        }

        let (mut notes, save_revision) = system
            .map(|system| system.recall_view())
            .unwrap_or_default();
        let (global, global_revision) = self.global_view(role_id).await?;
        notes.extend(global);
        let revision = (save_revision, global_revision);
        let candidate_count = notes.iter().map(|note| note.units.len()).sum();
        let mut cache = CacheUsage::default();
        if candidate_count == 0 {
            return Ok(SearchResult {
                model,
                candidate_count,
                embedded_count,
                cache,
                hits: Vec::new(),
            });
        }

        self.caches.record_search();
        let result_key =
            hash_of(&("memory-recall-v1", role_id, revision, &model, query, top_k))?.to_string();
        if let Some(hits) = self.caches.get::<Vec<RecallHit>>(false, &result_key) {
            cache.result_hit = true;
            return Ok(SearchResult {
                model,
                candidate_count,
                embedded_count,
                cache,
                hits,
            });
        }

        let vector_key = hash_of(&("memory-query-vector-v1", &model, query))?.to_string();
        let query_vector = match self.caches.get::<Vec<f32>>(true, &vector_key) {
            Some(vector) => {
                cache.query_vector_hit = true;
                vector
            },
            None => {
                let embedder = self.embedder.clone();
                let text = query.to_owned();
                let vector = tokio::task::spawn_blocking(move || embedder.embed(&text)).await??;
                self.caches.insert(true, vector_key, &vector);
                vector
            },
        };
        let hits = rank(&notes, &query_vector, &model, top_k);
        self.caches.insert(false, result_key, &hits);
        Ok(SearchResult {
            model,
            candidate_count,
            embedded_count,
            cache,
            hits,
        })
    }

    /// 为缺向量或向量模型不符的单元批量补算，按批返回 (uid, 向量)。
    async fn embed_missing(
        &self,
        notes: &[RuntimeNote],
        model: &str,
    ) -> Result<Vec<Vec<(u64, Vec<f32>)>>> {
        let missing: Vec<(u64, String)> = notes
            .iter()
            .flat_map(|note| note.units.iter())
            .filter(|unit| {
                unit.embedding.is_none() || unit.embedding_model.as_deref() != Some(model)
            })
            .map(|unit| (unit.uid, unit.fact.clone()))
            .collect();
        let mut batches = Vec::new();
        for batch in missing.chunks(EMBED_BATCH) {
            let embedder = self.embedder.clone();
            let texts: Vec<String> = batch.iter().map(|(_, fact)| fact.clone()).collect();
            let vectors =
                tokio::task::spawn_blocking(move || embedder.embed_batch(&texts)).await??;
            ensure!(vectors.len() == batch.len(), "向量数量与输入不符");
            batches.push(batch.iter().map(|(uid, _)| *uid).zip(vectors).collect());
        }
        Ok(batches)
    }
}

/// 暴力余弦 TopK：每角色只有几百到几千条，不需要向量库。
fn rank(notes: &[RuntimeNote], query: &[f32], model: &str, top_k: usize) -> Vec<RecallHit> {
    let mut hits: Vec<RecallHit> = notes
        .iter()
        .flat_map(|note| note.units.iter().map(move |unit| (note, unit)))
        .filter(|(_, unit)| unit.embedding_model.as_deref() == Some(model))
        .filter_map(|(note, unit)| {
            let score = cosine_similarity(unit.embedding.as_deref()?, query);
            (score >= SCORE_THRESHOLD).then(|| RecallHit {
                uid: unit.uid,
                note_id: note.note_id,
                score,
                fact: unit.fact.clone(),
                event_time: unit.event_time.clone(),
                note_title: note.title.clone(),
                note_summary: note.summary.clone(),
                note_time: note.time_start.clone().or_else(|| note.time_end.clone()),
                start: unit.start,
                end: unit.end,
            })
        })
        .collect();
    hits.sort_by(|left, right| right.score.total_cmp(&left.score));
    hits.truncate(top_k);
    hits
}

/// 单条原子事实的引用文本：带时间时前置时间。
pub fn fact_line(hit: &RecallHit) -> String {
    match &hit.event_time {
        Some(time) => format!("[{time}] {}", hit.fact),
        None => hit.fact.clone(),
    }
}

/// 召回的原子事实作为请求级旁白并入上下文，不写回原始聊天历史。
pub fn inject_references(messages: &mut Vec<LlmMessage>, hits: &[RecallHit]) {
    if hits.is_empty() {
        return;
    }
    let body = hits
        .iter()
        .map(|hit| format!("- {}", fact_line(hit)))
        .collect::<Vec<_>>()
        .join("\n");
    let text =
        PromptRole::Narrator.build_prompt(&format!("以下为你记得的往事，仅供本轮参考：\n{body}"));
    apply_temporary(
        messages,
        &[TemporaryMemory {
            text,
            placement: RECALL_PLACEMENT,
        }],
    );
}
