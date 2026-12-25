use sea_orm_migration::prelude::*;
use sea_orm_migration::schema::{
    big_integer, big_integer_null, integer, integer_null, string_len, string_len_null, text, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid,
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Projects {
    Table,
    Id,
    Name,
    Width,
    Height,
    Fps,
    DurationMs,
    CoverPath,
    Document,
    SourcePath,
    CreatedAt,
    UpdatedAt,
    OpenedAt,
    TrashedAt,
}

#[derive(DeriveIden)]
enum Media {
    Table,
    Id,
    Path,
    Kind,
    SizeBytes,
    DurationMs,
    Width,
    Height,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum ProjectMedia {
    Table,
    ProjectId,
    MediaId,
    AddedAt,
}

#[derive(DeriveIden)]
enum Exports {
    Table,
    Id,
    ProjectId,
    OutputPath,
    Width,
    Height,
    Fps,
    Status,
    Error,
    StartedAt,
    FinishedAt,
}

// Lengths: domain::Project::NAME_MAX_LEN / PATH_MAX_LEN, domain::Export::ERROR_MAX_LEN.
const NAME_LEN: u32 = 100;
const PATH_LEN: u32 = 1024;
const ENUM_LEN: u32 = 16;
const ERROR_LEN: u32 = 1000;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Projects::Table)
                    .if_not_exists()
                    .col(uuid(Projects::Id).primary_key())
                    .col(string_len(Projects::Name, NAME_LEN))
                    .col(integer(Projects::Width))
                    .col(integer(Projects::Height))
                    .col(integer(Projects::Fps))
                    .col(big_integer(Projects::DurationMs))
                    .col(string_len_null(Projects::CoverPath, PATH_LEN))
                    .col(text(Projects::Document))
                    .col(string_len_null(Projects::SourcePath, PATH_LEN))
                    .col(timestamp_with_time_zone(Projects::CreatedAt))
                    .col(timestamp_with_time_zone(Projects::UpdatedAt))
                    .col(timestamp_with_time_zone_null(Projects::OpenedAt))
                    .col(timestamp_with_time_zone_null(Projects::TrashedAt))
                    .to_owned(),
            )
            .await?;
        // The project list: regular or trash, most recently changed first.
        manager
            .create_index(
                Index::create()
                    .name("ix_projects_trashed_updated")
                    .table(Projects::Table)
                    .col(Projects::TrashedAt)
                    .col(Projects::UpdatedAt)
                    .to_owned(),
            )
            .await?;
        // Importing a file twice finds the first project. NULLs (projects made in the app) never clash.
        manager
            .create_index(
                Index::create()
                    .name("ux_projects_source_path")
                    .table(Projects::Table)
                    .col(Projects::SourcePath)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Media::Table)
                    .if_not_exists()
                    .col(uuid(Media::Id).primary_key())
                    .col(string_len(Media::Path, PATH_LEN))
                    .col(string_len(Media::Kind, ENUM_LEN))
                    .col(big_integer_null(Media::SizeBytes))
                    .col(big_integer_null(Media::DurationMs))
                    .col(integer_null(Media::Width))
                    .col(integer_null(Media::Height))
                    .col(timestamp_with_time_zone(Media::CreatedAt))
                    .col(timestamp_with_time_zone(Media::UpdatedAt))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_media_path")
                    .table(Media::Table)
                    .col(Media::Path)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ProjectMedia::Table)
                    .if_not_exists()
                    .col(uuid(ProjectMedia::ProjectId))
                    .col(uuid(ProjectMedia::MediaId))
                    .col(timestamp_with_time_zone(ProjectMedia::AddedAt))
                    // One row per (project, media): linking twice is a unique violation.
                    .primary_key(Index::create().col(ProjectMedia::ProjectId).col(ProjectMedia::MediaId))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_project_media_project")
                            .from(ProjectMedia::Table, ProjectMedia::ProjectId)
                            .to(Projects::Table, Projects::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_project_media_media")
                            .from(ProjectMedia::Table, ProjectMedia::MediaId)
                            .to(Media::Table, Media::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // "Which projects use this file?"; the primary key already covers lookups by project.
        manager
            .create_index(
                Index::create()
                    .name("ix_project_media_media")
                    .table(ProjectMedia::Table)
                    .col(ProjectMedia::MediaId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Exports::Table)
                    .if_not_exists()
                    .col(uuid(Exports::Id).primary_key())
                    .col(uuid(Exports::ProjectId))
                    .col(string_len(Exports::OutputPath, PATH_LEN))
                    .col(integer(Exports::Width))
                    .col(integer(Exports::Height))
                    .col(integer(Exports::Fps))
                    .col(string_len(Exports::Status, ENUM_LEN))
                    .col(string_len_null(Exports::Error, ERROR_LEN))
                    .col(timestamp_with_time_zone(Exports::StartedAt))
                    .col(timestamp_with_time_zone_null(Exports::FinishedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_exports_project")
                            .from(Exports::Table, Exports::ProjectId)
                            .to(Projects::Table, Projects::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_exports_project_started")
                    .table(Exports::Table)
                    .col(Exports::ProjectId)
                    .col(Exports::StartedAt)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            Exports::Table.into_iden(),
            ProjectMedia::Table.into_iden(),
            Media::Table.into_iden(),
            Projects::Table.into_iden(),
        ] {
            manager.drop_table(Table::drop().table(table).to_owned()).await?;
        }
        Ok(())
    }
}
