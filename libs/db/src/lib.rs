//! Opens a SeaORM connection for whichever database the URL names, and maps database errors.
//! The only crate besides `infra` that knows SeaORM.

mod repository;
#[cfg(feature = "testing")]
pub mod testing;

pub use repository::SeaRepository;

use std::time::Duration;

use kernel::AppError;
pub use sea_orm::DatabaseConnection;
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DbErr, SqlErr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbBackendKind {
    Sqlite,
    Postgres,
    MySql,
}

#[derive(Debug, thiserror::Error)]
pub enum DbSetupError {
    #[error("unsupported database URL scheme in '{0}' (expected sqlite:, postgres: or mysql:)")]
    UnsupportedScheme(String),
    #[error("database '{0:?}' needs the cargo feature '{1}'")]
    FeatureDisabled(DbBackendKind, &'static str),
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Debug, Clone)]
pub struct DbConfig {
    pub url: String,
    pub max_connections: u32,
}

impl DbConfig {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            max_connections: 10,
        }
    }
}

/// Which database a URL points to. A known scheme whose cargo feature is off is an error, so a
/// misconfigured deployment fails at startup, not at the first query.
pub fn backend_of(url: &str) -> Result<DbBackendKind, DbSetupError> {
    let scheme = url.split_once(':').map(|(scheme, _)| scheme).unwrap_or_default();
    let (kind, feature, enabled) = match scheme {
        "sqlite" => (DbBackendKind::Sqlite, "sqlite", cfg!(feature = "sqlite")),
        "postgres" | "postgresql" => (DbBackendKind::Postgres, "postgres", cfg!(feature = "postgres")),
        "mysql" | "mariadb" => (DbBackendKind::MySql, "mysql", cfg!(feature = "mysql")),
        _ => return Err(DbSetupError::UnsupportedScheme(redact(url))),
    };
    if enabled {
        Ok(kind)
    } else {
        Err(DbSetupError::FeatureDisabled(kind, feature))
    }
}

/// Opens the pool. SQLite also gets WAL (readers do not block the writer) and foreign keys on
/// (SQLite leaves them off by default).
pub async fn connect(cfg: &DbConfig) -> Result<DatabaseConnection, DbSetupError> {
    connect_with(cfg, |_| {}).await
}

/// Like [`connect`], with a hook to adjust the options (e.g. a Postgres schema search path).
pub async fn connect_with(
    cfg: &DbConfig,
    adjust: impl FnOnce(&mut ConnectOptions),
) -> Result<DatabaseConnection, DbSetupError> {
    let kind = backend_of(&cfg.url)?;
    let mut options = ConnectOptions::new(cfg.url.clone());
    options
        .max_connections(cfg.max_connections)
        .connect_timeout(Duration::from_secs(10))
        .sqlx_logging(false);
    #[cfg(feature = "sqlite")]
    if kind == DbBackendKind::Sqlite {
        use sea_orm::sqlx::sqlite::SqliteJournalMode;
        options.map_sqlx_sqlite_opts(|o| o.journal_mode(SqliteJournalMode::Wal).foreign_keys(true));
    }
    #[cfg(not(feature = "sqlite"))]
    let _ = kind;
    adjust(&mut options);
    let db = Database::connect(options).await?;
    db.execute_unprepared("SELECT 1").await?;
    Ok(db)
}

/// True when the error is a unique index violation, on every supported database.
pub fn is_unique_violation(err: &DbErr) -> bool {
    matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}

/// Logs the database error and returns a generic 500: clients never see database details.
pub fn internal(err: DbErr) -> AppError {
    tracing::error!(error = %err, "database error");
    AppError::internal()
}

/// Hides the password in `scheme://user:password@host`.
fn redact(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(start), Some(at)) if at > start => format!("{}://***{}", &url[..start], &url[at..]),
        _ => url.to_owned(),
    }
}
