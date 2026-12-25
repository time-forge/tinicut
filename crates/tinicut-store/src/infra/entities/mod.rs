//! SeaORM tables and their mappings to the domain types. Enums are stored as short strings.

pub mod export;
pub mod media;
pub mod project;
pub mod project_media;

use sea_orm::entity::prelude::*;

use crate::domain;

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::N(16))")]
pub enum MediaKind {
    #[sea_orm(string_value = "video")]
    Video,
    #[sea_orm(string_value = "image")]
    Image,
    #[sea_orm(string_value = "audio")]
    Audio,
}

impl From<MediaKind> for domain::MediaKind {
    fn from(k: MediaKind) -> Self {
        match k {
            MediaKind::Video => Self::Video,
            MediaKind::Image => Self::Image,
            MediaKind::Audio => Self::Audio,
        }
    }
}

impl From<domain::MediaKind> for MediaKind {
    fn from(k: domain::MediaKind) -> Self {
        match k {
            domain::MediaKind::Video => Self::Video,
            domain::MediaKind::Image => Self::Image,
            domain::MediaKind::Audio => Self::Audio,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::N(16))")]
pub enum ExportStatus {
    #[sea_orm(string_value = "running")]
    Running,
    #[sea_orm(string_value = "done")]
    Done,
    #[sea_orm(string_value = "failed")]
    Failed,
    #[sea_orm(string_value = "cancelled")]
    Cancelled,
}

impl From<ExportStatus> for domain::ExportStatus {
    fn from(s: ExportStatus) -> Self {
        match s {
            ExportStatus::Running => Self::Running,
            ExportStatus::Done => Self::Done,
            ExportStatus::Failed => Self::Failed,
            ExportStatus::Cancelled => Self::Cancelled,
        }
    }
}

impl From<domain::ExportStatus> for ExportStatus {
    fn from(s: domain::ExportStatus) -> Self {
        match s {
            domain::ExportStatus::Running => Self::Running,
            domain::ExportStatus::Done => Self::Done,
            domain::ExportStatus::Failed => Self::Failed,
            domain::ExportStatus::Cancelled => Self::Cancelled,
        }
    }
}
