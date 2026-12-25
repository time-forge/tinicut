//! In-memory repositories with the same semantics as the database ones, for fast service tests.
//! One difference: deleting a project here does not cascade to bin links and exports.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use ddd::testing::InMemoryRepository;
use ddd::{PageRequest, Repository};
use kernel::{AppResult, Clock};
use uuid::Uuid;

use crate::application::{DefaultStudioService, StudioService};
use crate::domain::{Export, ExportRepository, MediaAsset, MediaRepository, Project, ProjectFilter, ProjectRepository};

const ALL: PageRequest = PageRequest {
    offset: 0,
    limit: u64::MAX,
};

/// The source path is unique like `ux_projects_source_path` (projects without one never clash).
pub struct InMemoryProjectRepository {
    inner: InMemoryRepository<Project>,
}

impl Default for InMemoryProjectRepository {
    fn default() -> Self {
        Self {
            inner: InMemoryRepository::new()
                .unique_by(|p: &Project| p.source_path.clone().unwrap_or_else(|| format!("id:{}", p.id))),
        }
    }
}

ddd::delegate_repository!(InMemoryProjectRepository, Project, inner);

#[async_trait]
impl ProjectRepository for InMemoryProjectRepository {
    async fn list_recent(&self, filter: &ProjectFilter, page: PageRequest) -> AppResult<Vec<Project>> {
        let term = filter.name_contains.as_ref().map(|t| t.to_lowercase());
        let mut items: Vec<Project> = self
            .inner
            .list(ALL)
            .await?
            .into_iter()
            .filter(|p| p.is_trashed() == filter.trashed)
            .filter(|p| term.as_ref().is_none_or(|t| p.name.to_lowercase().contains(t)))
            .collect();
        items.sort_by_key(|p| std::cmp::Reverse((p.updated_at, p.id)));
        Ok(page_of(items, page))
    }

    async fn find_by_source(&self, source_path: &str) -> AppResult<Option<Project>> {
        Ok(self.inner.find_first(|p| p.source_path.as_deref() == Some(source_path)))
    }
}

/// The path is unique like `ux_media_path`; links are unique per (project, media) like the
/// primary key of `project_media`.
pub struct InMemoryMediaRepository {
    inner: InMemoryRepository<MediaAsset>,
    links: Mutex<Vec<(Uuid, Uuid, DateTime<Utc>)>>,
}

impl Default for InMemoryMediaRepository {
    fn default() -> Self {
        Self {
            inner: InMemoryRepository::new().unique_by(|m: &MediaAsset| m.path.clone()),
            links: Mutex::default(),
        }
    }
}

ddd::delegate_repository!(InMemoryMediaRepository, MediaAsset, inner);

#[async_trait]
impl MediaRepository for InMemoryMediaRepository {
    async fn find_by_path(&self, path: &str) -> AppResult<Option<MediaAsset>> {
        Ok(self.inner.find_first(|m| m.path == path))
    }

    async fn link(&self, project_id: Uuid, media_id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        let mut links = self.links.lock().unwrap();
        if links.iter().any(|(p, m, _)| *p == project_id && *m == media_id) {
            return Ok(false);
        }
        links.push((project_id, media_id, now));
        Ok(true)
    }

    async fn unlink(&self, project_id: Uuid, media_id: Uuid) -> AppResult<bool> {
        let mut links = self.links.lock().unwrap();
        let before = links.len();
        links.retain(|(p, m, _)| !(*p == project_id && *m == media_id));
        Ok(links.len() < before)
    }

    async fn list_by_project(&self, project_id: Uuid) -> AppResult<Vec<MediaAsset>> {
        let mut ids: Vec<(DateTime<Utc>, Uuid)> = self
            .links
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _, _)| *p == project_id)
            .map(|(_, m, t)| (*t, *m))
            .collect();
        ids.sort();
        let mut out = Vec::with_capacity(ids.len());
        for (_, id) in ids {
            out.extend(self.inner.find_by_id(id).await?);
        }
        Ok(out)
    }
}

#[derive(Default)]
pub struct InMemoryExportRepository {
    inner: InMemoryRepository<Export>,
}

ddd::delegate_repository!(InMemoryExportRepository, Export, inner);

#[async_trait]
impl ExportRepository for InMemoryExportRepository {
    async fn list_by_project(&self, project_id: Uuid, limit: u64) -> AppResult<Vec<Export>> {
        let mut items: Vec<Export> = self
            .inner
            .list(ALL)
            .await?
            .into_iter()
            .filter(|e| e.project_id == project_id)
            .collect();
        items.sort_by_key(|e| std::cmp::Reverse((e.started_at, e.id)));
        Ok(page_of(items, PageRequest { offset: 0, limit }))
    }
}

fn page_of<T>(items: Vec<T>, page: PageRequest) -> Vec<T> {
    let skip = usize::try_from(page.offset).unwrap_or(usize::MAX);
    let take = usize::try_from(page.limit).unwrap_or(usize::MAX);
    items.into_iter().skip(skip).take(take).collect()
}

/// A service over fresh in-memory repositories.
pub fn in_memory_service(clock: Arc<dyn Clock>) -> Arc<dyn StudioService> {
    Arc::new(DefaultStudioService::new(
        Arc::new(InMemoryProjectRepository::default()),
        Arc::new(InMemoryMediaRepository::default()),
        Arc::new(InMemoryExportRepository::default()),
        clock,
    ))
}
