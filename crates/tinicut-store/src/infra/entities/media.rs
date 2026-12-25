use sea_orm::entity::prelude::*;

use super::MediaKind;
use crate::domain::{MediaAsset, MediaProbe};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "media")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub path: String,
    pub kind: MediaKind,
    pub size_bytes: Option<i64>,
    pub duration_ms: Option<i64>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::project_media::Entity")]
    ProjectMedia,
}

impl Related<super::project_media::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ProjectMedia.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for MediaAsset {
    fn from(m: Model) -> Self {
        Self {
            id: m.id,
            path: m.path,
            kind: m.kind.into(),
            probe: MediaProbe {
                size_bytes: m.size_bytes,
                duration_ms: m.duration_ms,
                width: m.width,
                height: m.height,
            },
            created_at: m.created_at,
            updated_at: m.updated_at,
        }
    }
}

impl From<&MediaAsset> for ActiveModel {
    fn from(m: &MediaAsset) -> Self {
        use sea_orm::ActiveValue::Set;
        Self {
            id: Set(m.id),
            path: Set(m.path.clone()),
            kind: Set(m.kind.into()),
            size_bytes: Set(m.probe.size_bytes),
            duration_ms: Set(m.probe.duration_ms),
            width: Set(m.probe.width),
            height: Set(m.probe.height),
            created_at: Set(m.created_at),
            updated_at: Set(m.updated_at),
        }
    }
}
