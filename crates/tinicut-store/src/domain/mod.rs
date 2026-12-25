//! Aggregates and repository traits. Depends on `ddd` and `kernel` only, never on SeaORM.

mod export;
mod media;
mod project;
mod repositories;

pub use export::{Export, ExportStatus};
pub use media::{MediaAsset, MediaKind, MediaProbe};
pub use project::{Format, Project, ProjectContent};
pub use repositories::{ExportRepository, MediaRepository, ProjectFilter, ProjectRepository};

use chrono::{DateTime, DurationRound, TimeDelta, Utc};

/// A project with its media bin, as the editor opens it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDetails {
    pub project: Project,
    pub media: Vec<MediaAsset>,
}

/// Microseconds: the finest precision every supported database stores, so a value returned on
/// write equals the one read back later.
pub(crate) fn db_precision(t: DateTime<Utc>) -> DateTime<Utc> {
    t.duration_trunc(TimeDelta::microseconds(1)).unwrap_or(t)
}
