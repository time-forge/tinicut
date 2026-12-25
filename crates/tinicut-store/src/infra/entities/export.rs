use sea_orm::entity::prelude::*;

use super::ExportStatus;
use crate::domain::{Export, Format};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "exports")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub project_id: Uuid,
    pub output_path: String,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub status: ExportStatus,
    pub error: Option<String>,
    pub started_at: DateTimeUtc,
    pub finished_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for Export {
    fn from(m: Model) -> Self {
        Self {
            id: m.id,
            project_id: m.project_id,
            output_path: m.output_path,
            format: Format {
                width: m.width,
                height: m.height,
                fps: m.fps,
            },
            status: m.status.into(),
            error: m.error,
            started_at: m.started_at,
            finished_at: m.finished_at,
        }
    }
}

impl From<&Export> for ActiveModel {
    fn from(e: &Export) -> Self {
        use sea_orm::ActiveValue::Set;
        Self {
            id: Set(e.id),
            project_id: Set(e.project_id),
            output_path: Set(e.output_path.clone()),
            width: Set(e.format.width),
            height: Set(e.format.height),
            fps: Set(e.format.fps),
            status: Set(e.status.into()),
            error: Set(e.error.clone()),
            started_at: Set(e.started_at),
            finished_at: Set(e.finished_at),
        }
    }
}
