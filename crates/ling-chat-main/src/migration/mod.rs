use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, TransactionTrait};
use sea_orm_migration::seaql_migrations;

pub struct Migrator;

impl Migrator {
    pub(crate) async fn migrate(
        db: &sea_orm_migration::sea_orm::DatabaseConnection,
    ) -> Result<(), DbErr> {
        Self::install(db).await?;
        reset_preview_memory_index(db).await?;
        Self::up(db, None).await
    }
}

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20240101_000001_create_tables::Migration),
            Box::new(m20260727_000002_add_line_tool_call::Migration),
            Box::new(m20260729_000002_add_line_thinking::Migration),
            Box::new(m20260803_000001_create_skill_agent_tables::Migration),
            Box::new(m20260807_000001_add_skill_agent_reasoning::Migration),
            Box::new(m20260814_000001_add_skill_agent_token_usage::Migration),
            Box::new(m20260815_000001_add_skill_agent_cached_tokens::Migration),
            // 「我的身份」：存档 → 身份的绑定。必须追加在末尾，保持时间戳单调递增。
            Box::new(m20260918_000001_create_save_identity::Migration),
            Box::new(m20261011_000001_remove_asr_language::Migration),
            // 台词行归属身份：只加列。必须追加在末尾，保持时间戳单调递增。
            Box::new(m20261015_000001_add_line_identity_id::Migration),
            // 身份索引表（文件为真源，本表供查询）：必须追加在末尾，保持时间戳单调递增。
            Box::new(m20261016_000001_create_player_identity_index::Migration),
            // 工具轮标识：前导台词、载体与工具结果共享，记忆构建器据此分组。
            Box::new(m20261020_000001_add_line_round_id::Migration),
            // 角色与玩家身份的认知关系（多对多），从 relations.yml 迁入。
            Box::new(m20261030_000001_create_role_identity_relation::Migration),
            // 该表追加初始好感度覆写列。
            Box::new(m20261030_000002_add_role_identity_affection::Migration),
            // 玩家身份并入 role：身份表、存档绑定、认知关系与台词归属一次迁移。
            Box::new(m20261114_000001_merge_player_identity_into_role::Migration),
            // 台词表按存档查询的索引。必须追加在末尾，保持时间戳单调递增。
            Box::new(m20261115_000001_index_line_save_id::Migration),
            // Agent 会话表通用化：助手会话改名并加 kind / save_id，供导演会话绑定存档。
            // 与上一条并行开发，共用 m20261115 前缀；迁移身份是完整文件名，两者互不影响。
            Box::new(m20261115_000001_agent_conversation_director::Migration),
            // 热词三表合一（#951）：作用域改由 hotword.kind 区分。
            Box::new(m20261116_000001_create_hotword::Migration),
            // 存档信纸（正文在 data/letters，表里只记归属与页序）。
            Box::new(m20261126_000001_create_save_letter::Migration),
            // 性能热点补索引：记忆银行按档+角色、台词按音频文件（部分索引）。
            Box::new(m20261130_000001_add_perf_indexes::Migration),
            // 存档列表按更新时间倒序分页的索引。
            Box::new(m20261130_000002_index_save_update_date::Migration),
            // 约化记忆：角色笔记 + 原子记忆单元。
            Box::new(m20261208_000001_create_memory_note::Migration),
            // 台词表父链索引：删除台词时 SQLite 的外键检查依赖它。
            Box::new(m20261210_000001_index_line_parent_line_id::Migration),
        ]
    }
}

pub mod m20240101_000001_create_tables;
pub mod m20260727_000002_add_line_tool_call;
pub mod m20260729_000002_add_line_thinking;
pub mod m20260803_000001_create_skill_agent_tables;
pub mod m20260807_000001_add_skill_agent_reasoning;
pub mod m20260814_000001_add_skill_agent_token_usage;
pub mod m20260815_000001_add_skill_agent_cached_tokens;
pub mod m20260918_000001_create_save_identity;
pub mod m20261011_000001_remove_asr_language;
pub mod m20261015_000001_add_line_identity_id;
pub mod m20261016_000001_create_player_identity_index;
pub mod m20261020_000001_add_line_round_id;
pub mod m20261030_000001_create_role_identity_relation;
pub mod m20261030_000002_add_role_identity_affection;
pub mod m20261114_000001_merge_player_identity_into_role;
pub mod m20261115_000001_agent_conversation_director;
pub mod m20261115_000001_index_line_save_id;
pub mod m20261116_000001_create_hotword;
pub mod m20261126_000001_create_save_letter;
pub mod m20261130_000001_add_perf_indexes;
pub mod m20261130_000002_index_save_update_date;
pub mod m20261208_000001_create_memory_note;
pub mod m20261210_000001_index_line_parent_line_id;

/// 预览版记忆索引与存档笔记已被约化记忆取代：删掉其迁移记录，并一并删除旧表。
async fn reset_preview_memory_index(
    db: &sea_orm_migration::sea_orm::DatabaseConnection,
) -> Result<(), DbErr> {
    const PREVIEW_MIGRATIONS: [&str; 6] = [
        "m20261018_000001_create_memory_index",
        "m20261018_000002_add_memory_chunking_version",
        "m20261113_000001_memory_chunk_ranges",
        "m20261121_000001_merge_memory_embeddings",
        "m20261125_000001_create_memory_index",
        "m20261116_000001_create_save_note",
    ];
    const PREVIEW_TABLES: [&str; 5] = [
        "save_note",
        "memory_index_state",
        "memory_chunk",
        "memory_document",
        "memory_embedding",
    ];
    let transaction = db.begin().await?;
    let obsolete = seaql_migrations::Entity::delete_many()
        .filter(seaql_migrations::Column::Version.is_in(PREVIEW_MIGRATIONS))
        .exec(&transaction)
        .await?;
    if obsolete.rows_affected > 0 {
        let manager = SchemaManager::new(&transaction);
        for table in PREVIEW_TABLES {
            manager
                .drop_table(
                    Table::drop()
                        .table(Alias::new(table))
                        .if_exists()
                        .to_owned(),
                )
                .await?;
        }
    }
    transaction.commit().await
}
