use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use ddd::PageRequest;
use kernel::{AppError, AppResult, Clock, validation_error};
use uuid::Uuid;
use validator::Validate;

use super::errors;
use super::requests::{
    CreateProjectRequest, FinishExportRequest, ImportProjectRequest, ListProjectsQuery, MediaInput,
    RenameProjectRequest, SaveProjectRequest, StartExportRequest,
};
use crate::domain::{
    Export, ExportRepository, ExportStatus, MediaAsset, MediaRepository, Project, ProjectDetails, ProjectFilter,
    ProjectRepository,
};

/// How many past exports a project keeps visible.
pub const EXPORT_HISTORY: u64 = 20;

/// Studio use cases. The editor (or any other host) depends on this trait only.
///
/// This is an in-process host, so results are domain values; an HTTP host would map them to
/// response DTOs.
#[async_trait]
pub trait StudioService: Send + Sync {
    /// 400 `VALIDATION_FAILED`.
    async fn create_project(&self, req: CreateProjectRequest) -> AppResult<Project>;

    /// Creates a project from a file, or returns the one already imported from that file.
    /// 400 `VALIDATION_FAILED`.
    async fn import_project(&self, req: ImportProjectRequest) -> AppResult<Project>;

    /// 400 `VALIDATION_FAILED`.
    async fn list_projects(&self, query: ListProjectsQuery) -> AppResult<Vec<Project>>;

    /// Loads a project with its media bin and records the time it was opened.
    /// 404 `PROJECT_NOT_FOUND`, 409 `PROJECT_IN_TRASH`.
    async fn open_project(&self, id: Uuid) -> AppResult<ProjectDetails>;

    /// Writes the timeline and makes the media bin exactly `req.media`.
    /// 400 `VALIDATION_FAILED`, 404 `PROJECT_NOT_FOUND`, 409 `PROJECT_IN_TRASH`.
    async fn save_project(&self, id: Uuid, req: SaveProjectRequest) -> AppResult<Project>;

    /// 400 `VALIDATION_FAILED`, 404 `PROJECT_NOT_FOUND`.
    async fn rename_project(&self, id: Uuid, req: RenameProjectRequest) -> AppResult<Project>;

    /// A copy with the same timeline and media bin. 404 `PROJECT_NOT_FOUND`.
    async fn duplicate_project(&self, id: Uuid) -> AppResult<Project>;

    /// 404 `PROJECT_NOT_FOUND`. Trashing twice is not an error.
    async fn trash_project(&self, id: Uuid) -> AppResult<Project>;

    /// 404 `PROJECT_NOT_FOUND`.
    async fn restore_project(&self, id: Uuid) -> AppResult<Project>;

    /// Deletes for good, with its bin links and export history. Media rows stay.
    /// 404 `PROJECT_NOT_FOUND`, 409 `PROJECT_NOT_IN_TRASH`.
    async fn delete_project(&self, id: Uuid) -> AppResult<()>;

    /// Adds a file to a project's bin (registering it once for all projects).
    /// 400 `VALIDATION_FAILED`, 404 `PROJECT_NOT_FOUND`.
    async fn import_media(&self, project_id: Uuid, media: MediaInput) -> AppResult<MediaAsset>;

    /// 404 `MEDIA_NOT_IN_PROJECT`.
    async fn remove_media(&self, project_id: Uuid, media_id: Uuid) -> AppResult<()>;

    /// 400 `VALIDATION_FAILED`, 404 `PROJECT_NOT_FOUND`.
    async fn start_export(&self, project_id: Uuid, req: StartExportRequest) -> AppResult<Export>;

    /// 400 `VALIDATION_FAILED` / `EXPORT_STATUS_INVALID`, 404 `EXPORT_NOT_FOUND`,
    /// 409 `EXPORT_ALREADY_FINISHED`.
    async fn finish_export(&self, id: Uuid, req: FinishExportRequest) -> AppResult<Export>;

    /// The last [`EXPORT_HISTORY`] exports, newest first. 404 `PROJECT_NOT_FOUND`.
    async fn list_exports(&self, project_id: Uuid) -> AppResult<Vec<Export>>;
}

pub struct DefaultStudioService {
    projects: Arc<dyn ProjectRepository>,
    media: Arc<dyn MediaRepository>,
    exports: Arc<dyn ExportRepository>,
    clock: Arc<dyn Clock>,
}

impl DefaultStudioService {
    pub fn new(
        projects: Arc<dyn ProjectRepository>,
        media: Arc<dyn MediaRepository>,
        exports: Arc<dyn ExportRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            projects,
            media,
            exports,
            clock,
        }
    }

    async fn project(&self, id: Uuid) -> AppResult<Project> {
        self.projects
            .find_by_id(id)
            .await?
            .ok_or_else(|| errors::project_not_found(id))
    }

    async fn editable_project(&self, id: Uuid) -> AppResult<Project> {
        let project = self.project(id).await?;
        if project.is_trashed() {
            return Err(errors::project_in_trash(id));
        }
        Ok(project)
    }

    async fn store_project(&self, project: &Project) -> AppResult<()> {
        if self.projects.update(project).await? {
            Ok(())
        } else {
            Err(errors::project_not_found(project.id)) // deleted between the read and the write
        }
    }

    /// The media row for a path: found (with the probe merged in) or inserted.
    async fn register_media(&self, input: &MediaInput, now: DateTime<Utc>) -> AppResult<MediaAsset> {
        if let Some(mut media) = self.media.find_by_path(&input.path).await? {
            if media.merge_probe(input.probe, now) {
                self.media.update(&media).await?;
            }
            return Ok(media);
        }
        let media = MediaAsset::new(&input.path, input.kind, input.probe, now);
        if self.media.try_insert(&media).await? {
            return Ok(media);
        }
        // Another writer inserted the same path in the meantime (unique index): use that row.
        self.media
            .find_by_path(&input.path)
            .await?
            .ok_or_else(AppError::internal)
    }

    /// Makes the project's bin exactly `inputs`, in their order.
    async fn sync_bin(&self, project_id: Uuid, inputs: &[MediaInput], now: DateTime<Utc>) -> AppResult<()> {
        let mut wanted = HashSet::new();
        for input in inputs {
            let media = self.register_media(input, now).await?;
            self.media.link(project_id, media.id, now).await?;
            wanted.insert(media.id);
        }
        for media in self.media.list_by_project(project_id).await? {
            if !wanted.contains(&media.id) {
                self.media.unlink(project_id, media.id).await?;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl StudioService for DefaultStudioService {
    async fn create_project(&self, mut req: CreateProjectRequest) -> AppResult<Project> {
        req.name = req.name.trim().to_owned();
        req.validate().map_err(|e| validation_error(&e))?;

        let project = Project::new(&req.name, req.format.into(), self.clock.now());
        if !self.projects.try_insert(&project).await? {
            return Err(AppError::internal()); // a fresh UUID v7 cannot collide
        }
        Ok(project)
    }

    async fn import_project(&self, mut req: ImportProjectRequest) -> AppResult<Project> {
        req.name = req.name.trim().to_owned();
        req.validate().map_err(|e| validation_error(&e))?;

        let now = self.clock.now();
        let mut project = Project::new(&req.name, req.content.format.into(), now);
        project.source_path = Some(req.source_path.clone());
        project.save(req.content.content(), now);
        if !self.projects.try_insert(&project).await? {
            // Imported before (unique source path): keep that project and its edits.
            return self
                .projects
                .find_by_source(&req.source_path)
                .await?
                .ok_or_else(AppError::internal);
        }
        self.sync_bin(project.id, &req.content.media, now).await?;
        Ok(project)
    }

    async fn list_projects(&self, mut query: ListProjectsQuery) -> AppResult<Vec<Project>> {
        query.search = query.search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        query.validate().map_err(|e| validation_error(&e))?;

        let filter = ProjectFilter {
            trashed: query.trashed,
            name_contains: query.search,
        };
        self.projects
            .list_recent(&filter, PageRequest::new(query.page, query.page_size))
            .await
    }

    async fn open_project(&self, id: Uuid) -> AppResult<ProjectDetails> {
        let mut project = self.editable_project(id).await?;
        project.mark_opened(self.clock.now());
        self.store_project(&project).await?;
        let media = self.media.list_by_project(id).await?;
        Ok(ProjectDetails { project, media })
    }

    async fn save_project(&self, id: Uuid, req: SaveProjectRequest) -> AppResult<Project> {
        req.validate().map_err(|e| validation_error(&e))?;

        let mut project = self.editable_project(id).await?;
        let now = self.clock.now();
        project.save(req.content(), now);
        self.store_project(&project).await?;
        self.sync_bin(id, &req.media, now).await?;
        Ok(project)
    }

    async fn rename_project(&self, id: Uuid, mut req: RenameProjectRequest) -> AppResult<Project> {
        req.name = req.name.trim().to_owned();
        req.validate().map_err(|e| validation_error(&e))?;

        let mut project = self.project(id).await?;
        project.rename(&req.name, self.clock.now());
        self.store_project(&project).await?;
        Ok(project)
    }

    async fn duplicate_project(&self, id: Uuid) -> AppResult<Project> {
        let source = self.project(id).await?;
        let now = self.clock.now();
        let copy = source.duplicate(now);
        if !self.projects.try_insert(&copy).await? {
            return Err(AppError::internal());
        }
        for media in self.media.list_by_project(id).await? {
            self.media.link(copy.id, media.id, now).await?;
        }
        Ok(copy)
    }

    async fn trash_project(&self, id: Uuid) -> AppResult<Project> {
        let mut project = self.project(id).await?;
        if !project.is_trashed() {
            project.trash(self.clock.now());
            self.store_project(&project).await?;
        }
        Ok(project)
    }

    async fn restore_project(&self, id: Uuid) -> AppResult<Project> {
        let mut project = self.project(id).await?;
        if project.is_trashed() {
            project.restore(self.clock.now());
            self.store_project(&project).await?;
        }
        Ok(project)
    }

    async fn delete_project(&self, id: Uuid) -> AppResult<()> {
        let project = self.project(id).await?;
        if !project.is_trashed() {
            return Err(errors::project_not_in_trash(id));
        }
        if self.projects.delete(id).await? {
            Ok(())
        } else {
            Err(errors::project_not_found(id))
        }
    }

    async fn import_media(&self, project_id: Uuid, media: MediaInput) -> AppResult<MediaAsset> {
        media.validate().map_err(|e| validation_error(&e))?;

        self.editable_project(project_id).await?;
        let now = self.clock.now();
        let asset = self.register_media(&media, now).await?;
        self.media.link(project_id, asset.id, now).await?;
        Ok(asset)
    }

    async fn remove_media(&self, project_id: Uuid, media_id: Uuid) -> AppResult<()> {
        if self.media.unlink(project_id, media_id).await? {
            Ok(())
        } else {
            Err(errors::media_not_in_project(media_id))
        }
    }

    async fn start_export(&self, project_id: Uuid, req: StartExportRequest) -> AppResult<Export> {
        req.validate().map_err(|e| validation_error(&e))?;

        self.project(project_id).await?;
        let export = Export::start(project_id, &req.output_path, req.format.into(), self.clock.now());
        if !self.exports.try_insert(&export).await? {
            return Err(AppError::internal());
        }
        Ok(export)
    }

    async fn finish_export(&self, id: Uuid, req: FinishExportRequest) -> AppResult<Export> {
        req.validate().map_err(|e| validation_error(&e))?;
        if req.status == ExportStatus::Running {
            return Err(errors::export_status_invalid());
        }

        let mut export = self
            .exports
            .find_by_id(id)
            .await?
            .ok_or_else(|| errors::export_not_found(id))?;
        if export.is_finished() {
            return Err(errors::export_already_finished(id));
        }
        export.finish(req.status, req.error.as_deref(), self.clock.now());
        if !self.exports.update(&export).await? {
            return Err(errors::export_not_found(id));
        }
        Ok(export)
    }

    async fn list_exports(&self, project_id: Uuid) -> AppResult<Vec<Export>> {
        self.project(project_id).await?;
        self.exports.list_by_project(project_id, EXPORT_HISTORY).await
    }
}
