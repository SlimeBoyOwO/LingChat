use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// 约化记忆：角色笔记与原子记忆单元（AMU）。
/// save_id 为空表示角色全局笔记，非空为存档级；AMU 随笔记级联删除。
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(MemoryNote::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(MemoryNote::Id)
                            .integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(MemoryNote::RoleId).integer().not_null())
                    .col(ColumnDef::new(MemoryNote::SaveId).integer())
                    .col(ColumnDef::new(MemoryNote::Source).text().not_null())
                    .col(ColumnDef::new(MemoryNote::Title).text().not_null())
                    .col(ColumnDef::new(MemoryNote::Summary).text().not_null())
                    .col(ColumnDef::new(MemoryNote::Content).text())
                    .col(ColumnDef::new(MemoryNote::TimeStart).text())
                    .col(ColumnDef::new(MemoryNote::TimeEnd).text())
                    .col(ColumnDef::new(MemoryNote::CreatedAt).text().not_null())
                    .check(Expr::col(MemoryNote::Source).is_in(["compression", "manual"]))
                    .foreign_key(
                        ForeignKey::create()
                            .from(MemoryNote::Table, MemoryNote::RoleId)
                            .to(Role::Table, Role::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(MemoryNote::Table, MemoryNote::SaveId)
                            .to(Save::Table, Save::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("ix_memory_note_role_save")
                    .table(MemoryNote::Table)
                    .col(MemoryNote::RoleId)
                    .col(MemoryNote::SaveId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(MemoryUnit::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(MemoryUnit::Id)
                            .integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(MemoryUnit::NoteId).integer().not_null())
                    .col(ColumnDef::new(MemoryUnit::RoleId).integer().not_null())
                    .col(ColumnDef::new(MemoryUnit::SaveId).integer())
                    .col(ColumnDef::new(MemoryUnit::Fact).text().not_null())
                    .col(ColumnDef::new(MemoryUnit::EventTime).text())
                    .col(ColumnDef::new(MemoryUnit::LineStartId).integer())
                    .col(ColumnDef::new(MemoryUnit::LineEndId).integer())
                    .col(ColumnDef::new(MemoryUnit::Embedding).blob())
                    .col(ColumnDef::new(MemoryUnit::EmbeddingModel).text())
                    .col(
                        ColumnDef::new(MemoryUnit::Fingerprint)
                            .text()
                            .not_null()
                            .default("[]"),
                    )
                    .col(
                        ColumnDef::new(MemoryUnit::Op)
                            .text()
                            .not_null()
                            .default("NEW"),
                    )
                    .col(
                        ColumnDef::new(MemoryUnit::Status)
                            .text()
                            .not_null()
                            .default("active"),
                    )
                    .col(ColumnDef::new(MemoryUnit::CreatedAt).text().not_null())
                    .check(Expr::col(MemoryUnit::Op).is_in(["NEW", "MERGE", "UPDATE", "AGGREGATE"]))
                    .check(Expr::col(MemoryUnit::Status).is_in(["active", "archived"]))
                    .foreign_key(
                        ForeignKey::create()
                            .from(MemoryUnit::Table, MemoryUnit::NoteId)
                            .to(MemoryNote::Table, MemoryNote::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(MemoryUnit::Table, MemoryUnit::RoleId)
                            .to(Role::Table, Role::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(MemoryUnit::Table, MemoryUnit::SaveId)
                            .to(Save::Table, Save::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("ix_memory_unit_note")
                    .table(MemoryUnit::Table)
                    .col(MemoryUnit::NoteId)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("ix_memory_unit_role_save")
                    .table(MemoryUnit::Table)
                    .col(MemoryUnit::RoleId)
                    .col(MemoryUnit::SaveId)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(MemoryUnit::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;
        manager
            .drop_table(
                Table::drop()
                    .table(MemoryNote::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Role {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum Save {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum MemoryNote {
    Table,
    Id,
    RoleId,
    SaveId,
    Source,
    Title,
    Summary,
    Content,
    TimeStart,
    TimeEnd,
    CreatedAt,
}

#[derive(DeriveIden)]
enum MemoryUnit {
    Table,
    Id,
    NoteId,
    RoleId,
    SaveId,
    Fact,
    EventTime,
    LineStartId,
    LineEndId,
    Embedding,
    EmbeddingModel,
    Fingerprint,
    Op,
    Status,
    CreatedAt,
}
