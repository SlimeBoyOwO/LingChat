use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// 台词表父链索引。
///
/// `line.parent_line_id` 把同一存档的台词串成一条链，SQLite 在删除父行时要逐行确认
/// 没有子行再引用它。没有索引时每次删除都会全表扫描，长存档的台词同步会从毫秒级
/// 退化到秒级。
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_index(
                Index::create()
                    .name("ix_line_parent_line_id")
                    .table(Line::Table)
                    .col(Line::ParentLineId)
                    .if_not_exists()
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("ix_line_parent_line_id")
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Line {
    Table,
    ParentLineId,
}
