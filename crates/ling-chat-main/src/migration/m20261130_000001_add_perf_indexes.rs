use sea_orm_migration::prelude::*;

/// 性能热点补索引：记忆银行按档+角色查询、台词按音频文件清理。
///
/// `memory_bank` 建表后一直无索引，对话链路高频按 `save_id`（+`role_id`）读取记忆，
/// 行数随存档×角色增长，全表扫描会越来越慢；补复合索引一次覆盖两种过滤。
/// `line.audio_file` 的启动语音清理要全表扫出非空值，绝大多数台词行该列为空，
/// 用部分索引只收非空行，把清理查询压到毫秒级。
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_index(
                Index::create()
                    .name("ix_memory_bank_save")
                    .table(MemoryBank::Table)
                    .col(MemoryBank::SaveId)
                    .col(MemoryBank::RoleId)
                    .if_not_exists()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_line_audio_file")
                    .table(Line::Table)
                    .col(Line::AudioFile)
                    .and_where(Expr::col(Line::AudioFile).is_not_null())
                    .if_not_exists()
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("ix_memory_bank_save")
                    .if_exists()
                    .to_owned(),
            )
            .await?;
        manager
            .drop_index(
                Index::drop()
                    .name("ix_line_audio_file")
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum MemoryBank {
    Table,
    SaveId,
    RoleId,
}

#[derive(DeriveIden)]
enum Line {
    Table,
    AudioFile,
}
