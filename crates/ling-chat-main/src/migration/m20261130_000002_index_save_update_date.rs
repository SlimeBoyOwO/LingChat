use sea_orm_migration::prelude::*;

/// 存档列表按更新时间倒序分页的索引。
///
/// `save.update_date` 是存档列表主排序键，每次刷新都 `order_by_desc` 全表临时排序，
/// 存档越多越慢；补单列索引让排序走索引。
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_index(
                Index::create()
                    .name("ix_save_update_date")
                    .table(Save::Table)
                    .col(Save::UpdateDate)
                    .if_not_exists()
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("ix_save_update_date")
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Save {
    Table,
    UpdateDate,
}
