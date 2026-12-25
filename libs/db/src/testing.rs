//! Test helpers: every database test runs on a temporary SQLite file, and also on Postgres when
//! `TEST_POSTGRES_URL` is set (each call gets its own schema, so tests do not see each other's rows).

use sea_orm::{ConnectionTrait, DatabaseConnection};
use tempfile::TempDir;

use crate::{DbConfig, connect, connect_with};

pub struct TestDb {
    pub name: &'static str,
    pub conn: DatabaseConnection,
    /// Keeps the SQLite file alive until the test drops this value.
    _dir: Option<TempDir>,
}

/// A SQLite *file*, not `sqlite::memory:`: with a pool, each in-memory connection would be a
/// separate empty database.
pub async fn sqlite_db() -> TestDb {
    let dir = tempfile::tempdir().expect("temp dir");
    let url = format!("sqlite://{}?mode=rwc", dir.path().join("test.db").display());
    let conn = connect(&DbConfig::new(url)).await.expect("sqlite connect");
    TestDb {
        name: "sqlite",
        conn,
        _dir: Some(dir),
    }
}

/// A fresh Postgres schema, or `None` when `TEST_POSTGRES_URL` is not set.
pub async fn postgres_db() -> Option<TestDb> {
    let url = std::env::var("TEST_POSTGRES_URL").ok()?;
    let schema = format!("t_{}", uuid::Uuid::now_v7().simple());
    let admin = connect(&DbConfig {
        url: url.clone(),
        max_connections: 1,
    })
    .await
    .expect("postgres connect");
    admin
        .execute_unprepared(&format!("CREATE SCHEMA \"{schema}\""))
        .await
        .expect("create schema");
    let conn = connect_with(&DbConfig::new(url), |o| {
        o.set_schema_search_path(schema.clone());
    })
    .await
    .expect("postgres connect");
    Some(TestDb {
        name: "postgres",
        conn,
        _dir: None,
    })
}

pub async fn test_databases() -> Vec<TestDb> {
    let mut dbs = vec![sqlite_db().await];
    dbs.extend(postgres_db().await);
    dbs
}
