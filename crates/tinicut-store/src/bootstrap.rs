//! Wiring: the only place that names the concrete repository and service types.

use std::sync::Arc;

use db::{DatabaseConnection, DbConfig, DbSetupError, connect};
use kernel::SystemClock;
use sea_orm_migration::MigratorTrait;

use crate::application::{DefaultStudioService, StudioService};
use crate::infra::{SeaExportRepository, SeaMediaRepository, SeaProjectRepository};
use crate::migration::Migrator;

/// Connects (`sqlite://path?mode=rwc`, or Postgres with the `postgres` feature), runs the
/// migrations, and returns the service.
pub async fn open(url: &str) -> Result<Arc<dyn StudioService>, DbSetupError> {
    // One writer is plenty for a desktop app, and SQLite allows only one anyway.
    let conn = connect(&DbConfig {
        url: url.to_owned(),
        max_connections: 4,
    })
    .await?;
    Migrator::up(&conn, None).await?;
    Ok(service(conn))
}

/// The service over an already migrated connection.
pub fn service(conn: DatabaseConnection) -> Arc<dyn StudioService> {
    Arc::new(DefaultStudioService::new(
        Arc::new(SeaProjectRepository::new(conn.clone())),
        Arc::new(SeaMediaRepository::new(conn.clone())),
        Arc::new(SeaExportRepository::new(conn)),
        Arc::new(SystemClock),
    ))
}
