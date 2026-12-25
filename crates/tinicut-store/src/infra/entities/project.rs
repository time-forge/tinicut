use sea_orm::entity::prelude::*;

use crate::domain::{Format, Project};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub duration_ms: i64,
    pub cover_path: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub document: String,
    pub source_path: Option<String>,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub opened_at: Option<DateTimeUtc>,
    pub trashed_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for Project {
    fn from(m: Model) -> Self {
        Self {
            id: m.id,
            name: m.name,
            format: Format {
                width: m.width,
                height: m.height,
                fps: m.fps,
            },
            duration_ms: m.duration_ms,
            cover_path: m.cover_path,
            document: m.document,
            source_path: m.source_path,
            created_at: m.created_at,
            updated_at: m.updated_at,
            opened_at: m.opened_at,
            trashed_at: m.trashed_at,
        }
    }
}

impl From<&Project> for ActiveModel {
    fn from(p: &Project) -> Self {
        use sea_orm::ActiveValue::Set;
        Self {
            id: Set(p.id),
            name: Set(p.name.clone()),
            width: Set(p.format.width),
            height: Set(p.format.height),
            fps: Set(p.format.fps),
            duration_ms: Set(p.duration_ms),
            cover_path: Set(p.cover_path.clone()),
            document: Set(p.document.clone()),
            source_path: Set(p.source_path.clone()),
            created_at: Set(p.created_at),
            updated_at: Set(p.updated_at),
            opened_at: Set(p.opened_at),
            trashed_at: Set(p.trashed_at),
        }
    }
}
