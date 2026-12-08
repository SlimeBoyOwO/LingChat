use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// 原子记忆单元（AMU）：一条规范化事实句，带解析后的绝对时间与指向原台词的区间。
#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "memory_unit")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub note_id: i32,
    /// 感知这条记忆的角色，召回时只取本角色的单元。
    pub role_id: i32,
    pub save_id: Option<i32>,
    #[sea_orm(column_type = "Text")]
    pub fact: String,
    #[sea_orm(column_type = "Text", nullable)]
    pub event_time: Option<String>,
    /// 原台词区间（闭区间），手记拆出的单元没有原文。
    pub line_start_id: Option<i32>,
    pub line_end_id: Option<i32>,
    /// f32 小端字节。
    #[sea_orm(column_type = "Blob", nullable)]
    pub embedding: Option<Vec<u8>>,
    #[sea_orm(column_type = "Text", nullable)]
    pub embedding_model: Option<String>,
    /// 预留：数字集合的 JSON 数组。
    #[sea_orm(column_type = "Text")]
    pub fingerprint: String,
    /// NEW / MERGE / UPDATE / AGGREGATE，目前只写 NEW。
    #[sea_orm(column_type = "Text")]
    pub op: String,
    /// active / archived。
    #[sea_orm(column_type = "Text")]
    pub status: String,
    #[sea_orm(column_type = "Text")]
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::memory_note::Entity",
        from = "Column::NoteId",
        to = "super::memory_note::Column::Id"
    )]
    MemoryNote,
}

impl Related<super::memory_note::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::MemoryNote.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
