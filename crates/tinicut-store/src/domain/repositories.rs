use async_trait::async_trait;
use chrono::{DateTime, Utc};
use ddd::{PageRequest, Repository};
use kernel::AppResult;
use uuid::Uuid;

use super::{Export, MediaAsset, Project};

/// Which projects a list shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectFilter {
    /// The trash, or the regular list.
    pub trashed: bool,
    /// Case-insensitive part of the name.
    pub name_contains: Option<String>,
}

/// Persistence of [`Project`]. Deleting a project also deletes its media bin links and exports
/// (foreign keys with cascade), never the media files' rows.
#[async_trait]
pub trait ProjectRepository: Repository<Project> {
    /// Most recently changed first.
    async fn list_recent(&self, filter: &ProjectFilter, page: PageRequest) -> AppResult<Vec<Project>>;

    async fn find_by_source(&self, source_path: &str) -> AppResult<Option<Project>>;
}

/// Persistence of [`MediaAsset`] and of project media bins.
#[async_trait]
pub trait MediaRepository: Repository<MediaAsset> {
    async fn find_by_path(&self, path: &str) -> AppResult<Option<MediaAsset>>;

    /// Puts media in a project's bin. `Ok(false)` when it is already there.
    async fn link(&self, project_id: Uuid, media_id: Uuid, now: DateTime<Utc>) -> AppResult<bool>;

    /// Takes media out of a project's bin. `Ok(false)` when it was not there.
    async fn unlink(&self, project_id: Uuid, media_id: Uuid) -> AppResult<bool>;

    /// A project's bin, in the order the media was added.
    async fn list_by_project(&self, project_id: Uuid) -> AppResult<Vec<MediaAsset>>;
}

/// Persistence of [`Export`].
#[async_trait]
pub trait ExportRepository: Repository<Export> {
    /// Newest first.
    async fn list_by_project(&self, project_id: Uuid, limit: u64) -> AppResult<Vec<Export>>;
}
