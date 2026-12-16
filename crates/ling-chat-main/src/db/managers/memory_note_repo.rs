use anyhow::{Result, anyhow};
use sea_orm::*;

use crate::db::entities::{memory_note, memory_unit};

pub const SOURCE_COMPRESSION: &str = "compression";
pub const SOURCE_MANUAL: &str = "manual";

/// 待写入的笔记及其 AMU，台词指针已是绝对 id。
pub struct NoteRecord {
    pub source: &'static str,
    pub title: String,
    pub summary: String,
    pub content: Option<String>,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub created_at: String,
    pub units: Vec<UnitRecord>,
}

pub struct UnitRecord {
    pub fact: String,
    pub event_time: Option<String>,
    pub line_start_id: Option<i32>,
    pub line_end_id: Option<i32>,
    pub embedding: Option<Vec<u8>>,
    pub embedding_model: Option<String>,
    pub created_at: String,
}

pub struct MemoryNoteRepo;

impl MemoryNoteRepo {
    /// 以快照语义整组替换某存档某角色的压缩笔记。
    pub async fn replace_save_notes(
        db: &DatabaseConnection,
        save_id: i32,
        role_id: i32,
        notes: &[NoteRecord],
    ) -> Result<()> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        let old_ids: Vec<i32> = memory_note::Entity::find()
            .select_only()
            .column(memory_note::Column::Id)
            .filter(memory_note::Column::SaveId.eq(save_id))
            .filter(memory_note::Column::RoleId.eq(role_id))
            .filter(memory_note::Column::Source.eq(SOURCE_COMPRESSION))
            .into_tuple()
            .all(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        if !old_ids.is_empty() {
            memory_unit::Entity::delete_many()
                .filter(memory_unit::Column::NoteId.is_in(old_ids.clone()))
                .exec(&txn)
                .await
                .map_err(|e| anyhow!("{e}"))?;
            memory_note::Entity::delete_many()
                .filter(memory_note::Column::Id.is_in(old_ids))
                .exec(&txn)
                .await
                .map_err(|e| anyhow!("{e}"))?;
        }
        for note in notes {
            Self::insert_note(&txn, role_id, Some(save_id), note).await?;
        }
        txn.commit().await.map_err(|e| anyhow!("{e}"))
    }

    async fn insert_note(
        db: &impl ConnectionTrait,
        role_id: i32,
        save_id: Option<i32>,
        note: &NoteRecord,
    ) -> Result<i32> {
        let inserted = memory_note::ActiveModel {
            role_id: Set(role_id),
            save_id: Set(save_id),
            source: Set(note.source.to_string()),
            title: Set(note.title.clone()),
            summary: Set(note.summary.clone()),
            content: Set(note.content.clone()),
            time_start: Set(note.time_start.clone()),
            time_end: Set(note.time_end.clone()),
            created_at: Set(note.created_at.clone()),
            ..Default::default()
        }
        .insert(db)
        .await
        .map_err(|e| anyhow!("{e}"))?;
        if note.units.is_empty() {
            return Ok(inserted.id);
        }
        let units = note
            .units
            .iter()
            .map(|unit| Self::unit_model(inserted.id, role_id, save_id, unit));
        memory_unit::Entity::insert_many(units)
            .exec(db)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        Ok(inserted.id)
    }

    fn unit_model(
        note_id: i32,
        role_id: i32,
        save_id: Option<i32>,
        unit: &UnitRecord,
    ) -> memory_unit::ActiveModel {
        memory_unit::ActiveModel {
            note_id: Set(note_id),
            role_id: Set(role_id),
            save_id: Set(save_id),
            fact: Set(unit.fact.clone()),
            event_time: Set(unit.event_time.clone()),
            line_start_id: Set(unit.line_start_id),
            line_end_id: Set(unit.line_end_id),
            embedding: Set(unit.embedding.clone()),
            embedding_model: Set(unit.embedding_model.clone()),
            fingerprint: Set("[]".to_string()),
            op: Set("NEW".to_string()),
            status: Set("active".to_string()),
            created_at: Set(unit.created_at.clone()),
            ..Default::default()
        }
    }

    /// 某存档某角色的压缩笔记及其 AMU，按创建顺序。
    pub async fn list_save_notes(
        db: &DatabaseConnection,
        save_id: i32,
        role_id: i32,
    ) -> Result<Vec<(memory_note::Model, Vec<memory_unit::Model>)>> {
        memory_note::Entity::find()
            .filter(memory_note::Column::SaveId.eq(save_id))
            .filter(memory_note::Column::RoleId.eq(role_id))
            .filter(memory_note::Column::Source.eq(SOURCE_COMPRESSION))
            .order_by_asc(memory_note::Column::Id)
            .find_with_related(memory_unit::Entity)
            .all(db)
            .await
            .map_err(|e| anyhow!("{e}"))
    }

    /// 角色的全局手记（不随存档），按创建顺序。
    pub async fn list_global_notes(
        db: &DatabaseConnection,
        role_id: i32,
    ) -> Result<Vec<(memory_note::Model, Vec<memory_unit::Model>)>> {
        memory_note::Entity::find()
            .filter(memory_note::Column::SaveId.is_null())
            .filter(memory_note::Column::RoleId.eq(role_id))
            .order_by_asc(memory_note::Column::Id)
            .find_with_related(memory_unit::Entity)
            .all(db)
            .await
            .map_err(|e| anyhow!("{e}"))
    }

    /// 写入一条全局手记，AMU 由后台拆分后另行写入。
    pub async fn insert_global_note(
        db: &DatabaseConnection,
        role_id: i32,
        title: String,
        content: String,
        created_at: String,
    ) -> Result<i32> {
        let note = NoteRecord {
            source: SOURCE_MANUAL,
            title,
            summary: String::new(),
            content: Some(content),
            time_start: None,
            time_end: None,
            created_at,
            units: Vec::new(),
        };
        Self::insert_note(db, role_id, None, &note).await
    }

    async fn find_global_note(
        db: &impl ConnectionTrait,
        role_id: i32,
        note_id: i32,
    ) -> Result<Option<memory_note::Model>> {
        memory_note::Entity::find_by_id(note_id)
            .filter(memory_note::Column::SaveId.is_null())
            .filter(memory_note::Column::RoleId.eq(role_id))
            .filter(memory_note::Column::Source.eq(SOURCE_MANUAL))
            .one(db)
            .await
            .map_err(|e| anyhow!("{e}"))
    }

    /// 改写全局手记，返回改写后的笔记与正文是否变化；笔记不属于该角色时返回 `None`。
    /// 旧 AMU 原地保留，改写正文后由后台重新拆分，拆分成功才整体替换，失败则维持原样。
    pub async fn update_global_note(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
        title: Option<String>,
        content: Option<String>,
    ) -> Result<Option<(memory_note::Model, bool)>> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        let Some(note) = Self::find_global_note(&txn, role_id, note_id).await? else {
            return Ok(None);
        };
        let content_changed = content
            .as_deref()
            .is_some_and(|content| note.content.as_deref() != Some(content));
        let mut active: memory_note::ActiveModel = note.into();
        if let Some(title) = title {
            active.title = Set(title);
        }
        if let Some(content) = content {
            active.content = Set(Some(content));
        }
        let updated = active.update(&txn).await.map_err(|e| anyhow!("{e}"))?;
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(Some((updated, content_changed)))
    }

    /// 在全局手记下手动补一条 AMU；笔记不属于该角色时返回 `None`。
    pub async fn insert_global_unit(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
        fact: String,
        event_time: Option<String>,
        created_at: String,
    ) -> Result<Option<i32>> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        if Self::find_global_note(&txn, role_id, note_id)
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let unit = UnitRecord {
            fact,
            event_time,
            line_start_id: None,
            line_end_id: None,
            embedding: None,
            embedding_model: None,
            created_at,
        };
        let inserted = Self::unit_model(note_id, role_id, None, &unit)
            .insert(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(Some(inserted.id))
    }

    /// 手动改写一条全局 AMU；旧向量作废，检索时重新补算。
    pub async fn update_global_unit(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
        unit_id: i32,
        fact: String,
        event_time: Option<String>,
    ) -> Result<bool> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        if Self::find_global_note(&txn, role_id, note_id)
            .await?
            .is_none()
        {
            return Ok(false);
        }
        let Some(unit) = memory_unit::Entity::find_by_id(unit_id)
            .filter(memory_unit::Column::NoteId.eq(note_id))
            .filter(memory_unit::Column::RoleId.eq(role_id))
            .filter(memory_unit::Column::SaveId.is_null())
            .one(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?
        else {
            return Ok(false);
        };
        let mut active: memory_unit::ActiveModel = unit.into();
        active.fact = Set(fact);
        active.event_time = Set(event_time);
        active.embedding = Set(None);
        active.embedding_model = Set(None);
        active.update(&txn).await.map_err(|e| anyhow!("{e}"))?;
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(true)
    }

    /// 手动删除一条全局 AMU。
    pub async fn delete_global_unit(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
        unit_id: i32,
    ) -> Result<bool> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        if Self::find_global_note(&txn, role_id, note_id)
            .await?
            .is_none()
        {
            return Ok(false);
        }
        let deleted = memory_unit::Entity::delete_many()
            .filter(memory_unit::Column::Id.eq(unit_id))
            .filter(memory_unit::Column::NoteId.eq(note_id))
            .filter(memory_unit::Column::RoleId.eq(role_id))
            .filter(memory_unit::Column::SaveId.is_null())
            .exec(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(deleted.rows_affected > 0)
    }

    pub async fn delete_global_note(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
    ) -> Result<bool> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        if Self::find_global_note(&txn, role_id, note_id)
            .await?
            .is_none()
        {
            return Ok(false);
        }
        memory_unit::Entity::delete_many()
            .filter(memory_unit::Column::NoteId.eq(note_id))
            .exec(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        memory_note::Entity::delete_by_id(note_id)
            .exec(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(true)
    }

    /// 替换全局手记的 AMU；笔记已被删除或改写（内容不再是 `content`）时放弃写入并返回 `false`。
    pub async fn replace_global_units(
        db: &DatabaseConnection,
        role_id: i32,
        note_id: i32,
        content: &str,
        units: &[UnitRecord],
    ) -> Result<bool> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        let current = Self::find_global_note(&txn, role_id, note_id).await?;
        if current.is_none_or(|note| note.content.as_deref() != Some(content)) {
            return Ok(false);
        }
        memory_unit::Entity::delete_many()
            .filter(memory_unit::Column::NoteId.eq(note_id))
            .exec(&txn)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        if !units.is_empty() {
            let rows = units
                .iter()
                .map(|unit| Self::unit_model(note_id, role_id, None, unit));
            memory_unit::Entity::insert_many(rows)
                .exec(&txn)
                .await
                .map_err(|e| anyhow!("{e}"))?;
        }
        txn.commit().await.map_err(|e| anyhow!("{e}"))?;
        Ok(true)
    }

    /// 写回召回时补算的全局 AMU 向量。
    pub async fn store_unit_embeddings(
        db: &DatabaseConnection,
        vectors: Vec<(i32, Vec<u8>)>,
        model: &str,
    ) -> Result<()> {
        let txn = db.begin().await.map_err(|e| anyhow!("{e}"))?;
        for (id, embedding) in vectors {
            memory_unit::Entity::update_many()
                .col_expr(
                    memory_unit::Column::Embedding,
                    sea_query::Expr::value(embedding),
                )
                .col_expr(
                    memory_unit::Column::EmbeddingModel,
                    sea_query::Expr::value(model),
                )
                .filter(memory_unit::Column::Id.eq(id))
                .exec(&txn)
                .await
                .map_err(|e| anyhow!("{e}"))?;
        }
        txn.commit().await.map_err(|e| anyhow!("{e}"))
    }

    /// 删除角色时调用：该流程会临时关闭外键，级联不生效，需要显式清理。
    pub async fn delete_for_role(db: &impl ConnectionTrait, role_id: i32) -> Result<()> {
        memory_unit::Entity::delete_many()
            .filter(memory_unit::Column::RoleId.eq(role_id))
            .exec(db)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        memory_note::Entity::delete_many()
            .filter(memory_note::Column::RoleId.eq(role_id))
            .exec(db)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }

    pub async fn delete_for_save(db: &impl ConnectionTrait, save_id: i32) -> Result<()> {
        memory_unit::Entity::delete_many()
            .filter(memory_unit::Column::SaveId.eq(save_id))
            .exec(db)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        memory_note::Entity::delete_many()
            .filter(memory_note::Column::SaveId.eq(save_id))
            .exec(db)
            .await
            .map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }
}
