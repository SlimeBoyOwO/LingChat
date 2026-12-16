use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// 角色笔记：压缩产出（`compression`）或角色手记（`manual`）。
/// `save_id` 为空是角色全局笔记，非空是存档级笔记。
#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "memory_note")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub role_id: i32,
    pub save_id: Option<i32>,
    #[sea_orm(column_type = "Text")]
    pub source: String,
    #[sea_orm(column_type = "Text")]
    pub title: String,
    /// 角色口吻的简介（desc）。
    #[sea_orm(column_type = "Text")]
    pub summary: String,
    /// 手记原文，压缩笔记为空。
    #[sea_orm(column_type = "Text", nullable)]
    pub content: Option<String>,
    #[sea_orm(column_type = "Text", nullable)]
    pub time_start: Option<String>,
    #[sea_orm(column_type = "Text", nullable)]
    pub time_end: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::memory_unit::Entity")]
    MemoryUnit,
}

impl Related<super::memory_unit::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::MemoryUnit.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
