//! Common operations come from `db::SeaRepository` (forwarded by `delegate_repository!`); only
//! each aggregate's own queries are written here.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use db::{SeaRepository, internal, is_unique_violation};
use ddd::PageRequest;
use kernel::AppResult;
use sea_orm::sea_query::{Expr, ExprTrait, Func, LikeExpr};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use uuid::Uuid;

use super::entities::{export, media, project, project_media};
use crate::domain::{Export, ExportRepository, MediaAsset, MediaRepository, Project, ProjectFilter, ProjectRepository};

pub struct SeaProjectRepository {
    inner: SeaRepository<project::Entity, Project>,
}

impl SeaProjectRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            inner: SeaRepository::new(db),
        }
    }
}

ddd::delegate_repository!(SeaProjectRepository, Project, inner);

/// `%term%` for LIKE, with `\`, `%` and `_` in the term taken literally.
fn contains_pattern(term: &str) -> String {
    let mut out = String::from("%");
    for ch in term.to_lowercase().chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

#[async_trait]
impl ProjectRepository for SeaProjectRepository {
    async fn list_recent(&self, filter: &ProjectFilter, page: PageRequest) -> AppResult<Vec<Project>> {
        use project::Column;
        let trashed = if filter.trashed {
            Column::TrashedAt.is_not_null()
        } else {
            Column::TrashedAt.is_null()
        };
        let mut query = project::Entity::find().filter(trashed);
        if let Some(term) = &filter.name_contains {
            // lower(name) LIKE lower(term): case-insensitive on SQLite and Postgres alike.
            let name = Func::lower(Expr::col((project::Entity, Column::Name)));
            query = query.filter(Expr::expr(name).like(LikeExpr::new(contains_pattern(term)).escape('\\')));
        }
        let rows = query
            .order_by_desc(Column::UpdatedAt)
            .order_by_desc(Column::Id)
            .offset(page.offset)
            .limit(page.limit)
            .all(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn find_by_source(&self, source_path: &str) -> AppResult<Option<Project>> {
        let row = project::Entity::find()
            .filter(project::Column::SourcePath.eq(source_path))
            .one(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(row.map(Into::into))
    }
}

pub struct SeaMediaRepository {
    inner: SeaRepository<media::Entity, MediaAsset>,
}

impl SeaMediaRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            inner: SeaRepository::new(db),
        }
    }
}

ddd::delegate_repository!(SeaMediaRepository, MediaAsset, inner);

#[async_trait]
impl MediaRepository for SeaMediaRepository {
    async fn find_by_path(&self, path: &str) -> AppResult<Option<MediaAsset>> {
        let row = media::Entity::find()
            .filter(media::Column::Path.eq(path))
            .one(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(row.map(Into::into))
    }

    async fn link(&self, project_id: Uuid, media_id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        use sea_orm::ActiveValue::Set;
        let row = project_media::ActiveModel {
            project_id: Set(project_id),
            media_id: Set(media_id),
            added_at: Set(now),
        };
        match project_media::Entity::insert(row)
            .exec_without_returning(self.inner.db())
            .await
        {
            Ok(_) => Ok(true),
            Err(err) if is_unique_violation(&err) => Ok(false),
            Err(err) => Err(internal(err)),
        }
    }

    async fn unlink(&self, project_id: Uuid, media_id: Uuid) -> AppResult<bool> {
        let result = project_media::Entity::delete_by_id((project_id, media_id))
            .exec(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(result.rows_affected > 0)
    }

    async fn list_by_project(&self, project_id: Uuid) -> AppResult<Vec<MediaAsset>> {
        let rows = media::Entity::find()
            .inner_join(project_media::Entity)
            .filter(project_media::Column::ProjectId.eq(project_id))
            .order_by_asc(project_media::Column::AddedAt)
            .order_by_asc(media::Column::Id)
            .all(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }
}

pub struct SeaExportRepository {
    inner: SeaRepository<export::Entity, Export>,
}

impl SeaExportRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            inner: SeaRepository::new(db),
        }
    }
}

ddd::delegate_repository!(SeaExportRepository, Export, inner);

#[async_trait]
impl ExportRepository for SeaExportRepository {
    async fn list_by_project(&self, project_id: Uuid, limit: u64) -> AppResult<Vec<Export>> {
        let rows = export::Entity::find()
            .filter(export::Column::ProjectId.eq(project_id))
            .order_by_desc(export::Column::StartedAt)
            .order_by_desc(export::Column::Id)
            .limit(limit)
            .all(self.inner.db())
            .await
            .map_err(internal)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::contains_pattern;

    #[test]
    fn like_pattern_escapes_wildcards() {
        assert_eq!(contains_pattern("Trip"), "%trip%");
        assert_eq!(contains_pattern("50%_a\\b"), "%50\\%\\_a\\\\b%");
    }
}
