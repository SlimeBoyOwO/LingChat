//! 约化记忆的运行时缓存：压缩产出的角色笔记与原子记忆单元（AMU）。
//!
//! 运行时 AMU 的原文指针记 `line_list` 位置，存档时才换成台词 id（此前台词还没有 id），
//! 读档时再按 id 反查回位置；因此另存到新槽位、台词重插拿到新 id 时也能对上。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ai_service::god_agent::capabilities::memory_compression::ExtractedNote;
use crate::ai_service::types::GameLine;
use crate::db::entities::line::LineAttribute;
use crate::db::entities::{memory_note, memory_unit};
use crate::db::managers::memory_note_repo::{NoteRecord, SOURCE_COMPRESSION, UnitRecord};

/// 进程内唯一序号：AMU 的运行时 id 与缓存版本共用，读档重建后也不会与旧值撞上。
pub fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct RuntimeUnit {
    pub uid: u64,
    pub fact: String,
    pub event_time: Option<String>,
    /// `line_list` 位置闭区间；读档时对不上台词则为空。
    pub start: Option<usize>,
    pub end: Option<usize>,
    pub embedding: Option<Vec<f32>>,
    pub embedding_model: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct RuntimeNote {
    /// 会话内唯一 id：存档级笔记在库里没有单条 id，面板靠它定位编辑目标。
    pub uid: u64,
    /// 全局手记的库 id，供模型按 id 修改或删除；存档级压缩笔记为空。
    pub note_id: Option<i32>,
    pub title: String,
    pub summary: String,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub created_at: String,
    pub units: Vec<RuntimeUnit>,
}

/// 某角色的存档级笔记缓存。`revision` 每次变化换成新的全局序号，`persisted` 记录已落库的 (存档, 版本)。
#[derive(Default)]
pub struct NoteCache {
    pub notes: Vec<RuntimeNote>,
    revision: u64,
    persisted: Option<(i32, u64)>,
}

impl NoteCache {
    pub fn append(&mut self, notes: Vec<RuntimeNote>) {
        if notes.is_empty() {
            return;
        }
        self.notes.extend(notes);
        self.revision = next_id();
    }

    pub fn clear(&mut self) {
        self.notes.clear();
        self.revision = next_id();
        self.persisted = None;
    }

    /// 台词从 `idx` 起被改写：丢弃指向该处及之后的 AMU，空了的笔记一并丢弃。
    pub fn truncate_from(&mut self, idx: usize) {
        let before: usize = self.notes.iter().map(|note| note.units.len()).sum();
        for note in &mut self.notes {
            note.units
                .retain(|unit| unit.end.is_none_or(|end| end < idx));
        }
        self.notes.retain(|note| !note.units.is_empty());
        let after: usize = self.notes.iter().map(|note| note.units.len()).sum();
        if after != before {
            self.revision = next_id();
        }
    }

    /// 手动改写笔记标题或摘要；找不到返回 false。版本变化后下一次落库会写入这次改动。
    pub fn rename_note(
        &mut self,
        uid: u64,
        title: Option<String>,
        summary: Option<String>,
    ) -> bool {
        let Some(note) = self.notes.iter_mut().find(|note| note.uid == uid) else {
            return false;
        };
        if let Some(title) = title {
            note.title = title;
        }
        if let Some(summary) = summary {
            note.summary = summary;
        }
        self.revision = next_id();
        true
    }

    /// 手动删除整篇笔记。
    pub fn delete_note(&mut self, uid: u64) -> bool {
        let before = self.notes.len();
        self.notes.retain(|note| note.uid != uid);
        if self.notes.len() == before {
            return false;
        }
        self.revision = next_id();
        true
    }

    /// 手动补一条 AMU：没有原文指针，检索时按需补算向量。
    pub fn add_unit(
        &mut self,
        note_uid: u64,
        fact: String,
        event_time: Option<String>,
        now: &str,
    ) -> bool {
        let Some(note) = self.notes.iter_mut().find(|note| note.uid == note_uid) else {
            return false;
        };
        note.units.push(RuntimeUnit {
            uid: next_id(),
            fact,
            event_time,
            start: None,
            end: None,
            embedding: None,
            embedding_model: None,
            created_at: now.to_string(),
        });
        self.revision = next_id();
        true
    }

    /// 手动改写一条 AMU 的事实与时间；旧向量作废，检索时重新补算。
    pub fn update_unit(
        &mut self,
        note_uid: u64,
        unit_uid: u64,
        fact: String,
        event_time: Option<String>,
    ) -> bool {
        let Some(unit) = self
            .notes
            .iter_mut()
            .find(|note| note.uid == note_uid)
            .and_then(|note| note.units.iter_mut().find(|unit| unit.uid == unit_uid))
        else {
            return false;
        };
        unit.fact = fact;
        unit.event_time = event_time;
        unit.embedding = None;
        unit.embedding_model = None;
        self.revision = next_id();
        true
    }

    /// 手动删除一条 AMU。
    pub fn delete_unit(&mut self, note_uid: u64, unit_uid: u64) -> bool {
        let Some(note) = self.notes.iter_mut().find(|note| note.uid == note_uid) else {
            return false;
        };
        let before = note.units.len();
        note.units.retain(|unit| unit.uid != unit_uid);
        if note.units.len() == before {
            return false;
        }
        self.revision = next_id();
        true
    }

    /// 需要写入该存档时返回待写记录与对应版本；已是最新则返回 `None`。
    pub fn pending_records(
        &self,
        save_id: i32,
        lines: &[GameLine],
    ) -> Option<(Vec<NoteRecord>, u64)> {
        if self.persisted == Some((save_id, self.revision)) {
            return None;
        }
        let records = self
            .notes
            .iter()
            .map(|note| to_record(note, lines))
            .collect();
        Some((records, self.revision))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 写回召回时补算的向量；单元已被丢弃时忽略。
    pub fn store_embeddings(&mut self, vectors: Vec<(u64, Vec<f32>)>, model: &str) {
        let mut vectors: HashMap<u64, Vec<f32>> = vectors.into_iter().collect();
        let mut changed = false;
        for unit in self.notes.iter_mut().flat_map(|note| note.units.iter_mut()) {
            if let Some(vector) = vectors.remove(&unit.uid) {
                unit.embedding = Some(vector);
                unit.embedding_model = Some(model.to_string());
                changed = true;
            }
        }
        if changed {
            self.revision = next_id();
        }
    }

    pub fn mark_persisted(&mut self, save_id: i32, revision: u64) {
        self.persisted = Some((save_id, revision));
    }

    /// 读档：库里的笔记排在前面，读档后已经产出的新笔记保留在后面。
    pub fn load(&mut self, save_id: i32, mut loaded: Vec<RuntimeNote>) {
        let fresh = std::mem::take(&mut self.notes);
        let has_fresh = !fresh.is_empty();
        loaded.extend(fresh);
        self.notes = loaded;
        self.revision = next_id();
        self.persisted = (!has_fresh).then_some((save_id, self.revision));
    }
}

/// 压缩结果转运行时笔记：批内序号 n 对应 `line_list[base + n - 1]`。
pub fn from_extracted(notes: Vec<ExtractedNote>, base: usize, now: &str) -> Vec<RuntimeNote> {
    notes
        .into_iter()
        .map(|note| RuntimeNote {
            uid: next_id(),
            note_id: None,
            title: note.title,
            summary: note.summary,
            time_start: note.time_start,
            time_end: note.time_end,
            created_at: now.to_string(),
            units: note
                .units
                .into_iter()
                .map(|unit| RuntimeUnit {
                    uid: next_id(),
                    fact: unit.fact,
                    event_time: unit.event_time,
                    start: Some(base + unit.from as usize - 1),
                    end: Some(base + unit.to as usize - 1),
                    embedding: None,
                    embedding_model: None,
                    created_at: now.to_string(),
                })
                .collect(),
        })
        .collect()
}

fn line_id_at(lines: &[GameLine], position: Option<usize>) -> Option<i32> {
    position
        .and_then(|idx| lines.get(idx))
        .and_then(|line| line.base.id)
}

fn to_record(note: &RuntimeNote, lines: &[GameLine]) -> NoteRecord {
    NoteRecord {
        source: SOURCE_COMPRESSION,
        title: note.title.clone(),
        summary: note.summary.clone(),
        content: None,
        time_start: note.time_start.clone(),
        time_end: note.time_end.clone(),
        created_at: note.created_at.clone(),
        units: note
            .units
            .iter()
            .map(|unit| UnitRecord {
                fact: unit.fact.clone(),
                event_time: unit.event_time.clone(),
                line_start_id: line_id_at(lines, unit.start),
                line_end_id: line_id_at(lines, unit.end),
                embedding: unit.embedding.as_deref().map(encode_embedding),
                embedding_model: unit.embedding_model.clone(),
                created_at: unit.created_at.clone(),
            })
            .collect(),
    }
}

/// 库中记录转运行时笔记，台词 id 按当前 `line_list` 反查位置。
pub fn from_rows(
    rows: Vec<(memory_note::Model, Vec<memory_unit::Model>)>,
    lines: &[GameLine],
) -> Vec<RuntimeNote> {
    let positions: HashMap<i32, usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(idx, line)| line.base.id.map(|id| (id, idx)))
        .collect();
    let locate = |id: Option<i32>| id.and_then(|id| positions.get(&id).copied());
    rows.into_iter()
        .map(|(note, mut units)| {
            units.sort_by_key(|unit| unit.id);
            RuntimeNote {
                uid: next_id(),
                note_id: None,
                title: note.title,
                summary: note.summary,
                time_start: note.time_start,
                time_end: note.time_end,
                created_at: note.created_at,
                units: units
                    .into_iter()
                    .filter(|unit| unit.status == "active")
                    .map(|unit| RuntimeUnit {
                        uid: next_id(),
                        start: locate(unit.line_start_id),
                        end: locate(unit.line_end_id),
                        embedding: unit.embedding.as_deref().and_then(decode_embedding),
                        fact: unit.fact,
                        event_time: unit.event_time,
                        embedding_model: unit.embedding_model,
                        created_at: unit.created_at,
                    })
                    .collect(),
            }
        })
        .collect()
}

/// 全局 AMU 的运行时 id 取库 id 并置最高位，与 `next_id` 的序号不会相撞。
const GLOBAL_UID_BIT: u64 = 1 << 63;

pub fn global_unit_db_id(uid: u64) -> Option<i32> {
    (uid & GLOBAL_UID_BIT != 0).then(|| (uid & !GLOBAL_UID_BIT) as i32)
}

/// 全局手记转运行时笔记：summary 放手记原文，AMU 没有原文指针。
pub fn global_from_rows(
    rows: Vec<(memory_note::Model, Vec<memory_unit::Model>)>,
) -> Vec<RuntimeNote> {
    rows.into_iter()
        .map(|(note, mut units)| {
            units.sort_by_key(|unit| unit.id);
            RuntimeNote {
                uid: next_id(),
                note_id: Some(note.id),
                title: note.title,
                summary: note.content.unwrap_or(note.summary),
                time_start: note.time_start,
                time_end: note.time_end,
                created_at: note.created_at,
                units: units
                    .into_iter()
                    .filter(|unit| unit.status == "active")
                    .map(|unit| RuntimeUnit {
                        uid: GLOBAL_UID_BIT | unit.id as u64,
                        start: None,
                        end: None,
                        embedding: unit.embedding.as_deref().and_then(decode_embedding),
                        fact: unit.fact,
                        event_time: unit.event_time,
                        embedding_model: unit.embedding_model,
                        created_at: unit.created_at,
                    })
                    .collect(),
            }
        })
        .collect()
}

const SOURCE_TEXT_MAX_CHARS: usize = 800;

/// AMU 指针所指的原文，跳过工具与系统行，超长截断。
pub fn source_text(lines: &[GameLine], start: Option<usize>, end: Option<usize>) -> Option<String> {
    let (start, end) = (start?, end?);
    let text = lines
        .get(start..=end.min(lines.len().checked_sub(1)?))?
        .iter()
        .filter(|line| {
            !matches!(
                line.attribute(),
                LineAttribute::System | LineAttribute::Tool
            ) && !line.content().trim().is_empty()
                && line
                    .base
                    .tool_call
                    .as_deref()
                    .is_none_or(|call| call.trim().is_empty())
        })
        .map(|line| {
            let speaker = line.base.display_name.as_deref().unwrap_or("旁白");
            format!("{speaker}：{}", line.content().trim())
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    (!text.is_empty()).then(|| text.chars().take(SOURCE_TEXT_MAX_CHARS).collect())
}

pub fn encode_embedding(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub fn decode_embedding(bytes: &[u8]) -> Option<Vec<f32>> {
    (bytes.len() % 4 == 0 && !bytes.is_empty()).then(|| {
        bytes
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_service::god_agent::capabilities::memory_compression::ExtractedUnit;

    fn line_with_id(id: Option<i32>) -> GameLine {
        let mut line = GameLine::default();
        line.base.id = id;
        line
    }

    fn sample_note(start: usize, end: usize) -> RuntimeNote {
        RuntimeNote {
            uid: next_id(),
            note_id: None,
            title: "t".into(),
            summary: "s".into(),
            time_start: None,
            time_end: None,
            created_at: "now".into(),
            units: vec![RuntimeUnit {
                uid: next_id(),
                fact: "f".into(),
                event_time: None,
                start: Some(start),
                end: Some(end),
                embedding: None,
                embedding_model: None,
                created_at: "now".into(),
            }],
        }
    }

    #[test]
    fn extracted_index_maps_to_line_position() {
        let notes = vec![ExtractedNote {
            title: "t".into(),
            summary: "s".into(),
            time_start: None,
            time_end: None,
            units: vec![ExtractedUnit {
                fact: "f".into(),
                event_time: None,
                from: 1,
                to: 3,
            }],
        }];
        let runtime = from_extracted(notes, 10, "now");
        assert_eq!(runtime[0].units[0].start, Some(10));
        assert_eq!(runtime[0].units[0].end, Some(12));
    }

    #[test]
    fn positions_survive_persist_and_reload_with_new_ids() {
        let unsaved: Vec<GameLine> = (0..4).map(|_| line_with_id(None)).collect();
        let mut cache = NoteCache::default();
        cache.append(vec![sample_note(1, 2)]);
        let saved: Vec<GameLine> = (0..4).map(|i| line_with_id(Some(100 + i))).collect();
        let (records, _) = cache.pending_records(7, &saved).unwrap();
        assert_eq!(records[0].units[0].line_start_id, Some(101));
        assert_eq!(records[0].units[0].line_end_id, Some(102));
        assert!(cache.pending_records(7, &unsaved).is_some());

        let note = memory_note::Model {
            id: 1,
            role_id: 1,
            save_id: Some(7),
            source: SOURCE_COMPRESSION.into(),
            title: "t".into(),
            summary: "s".into(),
            content: None,
            time_start: None,
            time_end: None,
            created_at: "now".into(),
        };
        let unit = memory_unit::Model {
            id: 1,
            note_id: 1,
            role_id: 1,
            save_id: Some(7),
            fact: "f".into(),
            event_time: None,
            line_start_id: Some(101),
            line_end_id: Some(102),
            embedding: Some(encode_embedding(&[0.5, -1.0])),
            embedding_model: None,
            fingerprint: "[]".into(),
            op: "NEW".into(),
            status: "active".into(),
            created_at: "now".into(),
        };
        let reloaded = from_rows(vec![(note, vec![unit])], &saved);
        assert_eq!(reloaded[0].units[0].start, Some(1));
        assert_eq!(reloaded[0].units[0].end, Some(2));
        assert_eq!(reloaded[0].units[0].embedding, Some(vec![0.5, -1.0]));
    }

    #[test]
    fn persisted_state_skips_rewrite_until_changed() {
        let lines: Vec<GameLine> = (0..4).map(|i| line_with_id(Some(i))).collect();
        let mut cache = NoteCache::default();
        cache.append(vec![sample_note(0, 1)]);
        let (_, revision) = cache.pending_records(3, &lines).unwrap();
        cache.mark_persisted(3, revision);
        assert!(cache.pending_records(3, &lines).is_none());
        assert!(cache.pending_records(4, &lines).is_some());
        cache.append(vec![sample_note(2, 3)]);
        assert!(cache.pending_records(3, &lines).is_some());
    }

    #[test]
    fn truncate_drops_units_touching_rewritten_lines() {
        let mut cache = NoteCache::default();
        cache.append(vec![sample_note(0, 2), sample_note(3, 5)]);
        cache.truncate_from(3);
        assert_eq!(cache.notes.len(), 1);
        assert_eq!(cache.notes[0].units[0].end, Some(2));
    }

    #[test]
    fn global_uid_round_trips_db_id() {
        assert_eq!(global_unit_db_id(GLOBAL_UID_BIT | 42), Some(42));
        assert_eq!(global_unit_db_id(next_id()), None);
    }
}
