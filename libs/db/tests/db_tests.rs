use db::testing::test_databases;
use db::{DbBackendKind, DbConfig, DbSetupError, backend_of, connect, is_unique_violation};
use sea_orm::{ConnectionTrait, Statement};

#[test]
fn backend_of_detects_schemes() {
    assert_eq!(backend_of("sqlite://a.db").unwrap(), DbBackendKind::Sqlite);
    assert_eq!(backend_of("postgres://u:p@h/d").unwrap(), DbBackendKind::Postgres);
    assert_eq!(backend_of("postgresql://u:p@h/d").unwrap(), DbBackendKind::Postgres);
    assert!(matches!(
        backend_of("mysql://u:p@h/d"),
        Ok(DbBackendKind::MySql) | Err(DbSetupError::FeatureDisabled(..))
    ));
}

#[test]
fn unknown_scheme_is_rejected_without_leaking_password() {
    let err = backend_of("redis://user:secret@host").unwrap_err().to_string();
    assert!(err.contains("unsupported"));
    assert!(!err.contains("secret"));
}

#[tokio::test]
async fn sqlite_has_foreign_keys_on() {
    let db = db::testing::sqlite_db().await;
    let row = db
        .conn
        .query_one_raw(Statement::from_string(
            db.conn.get_database_backend(),
            "PRAGMA foreign_keys",
        ))
        .await
        .unwrap()
        .unwrap();
    let on: i32 = row.try_get_by_index(0).unwrap();
    assert_eq!(on, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn sqlite_pool_shares_one_database() {
    let db = db::testing::sqlite_db().await;
    db.conn.execute_unprepared("CREATE TABLE t (id INTEGER)").await.unwrap();
    // Concurrent queries take different pooled connections; each must see the same file.
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let conn = db.conn.clone();
            tokio::spawn(async move { conn.execute_unprepared("SELECT count(*) FROM t").await })
        })
        .collect();
    for task in tasks {
        task.await.unwrap().expect("every pooled connection sees the table");
    }
}

#[tokio::test]
async fn unique_violation_detected() {
    for db in test_databases().await {
        db.conn
            .execute_unprepared("CREATE TABLE u (email VARCHAR(50) NOT NULL UNIQUE)")
            .await
            .unwrap();
        db.conn
            .execute_unprepared("INSERT INTO u (email) VALUES ('a')")
            .await
            .unwrap();
        let err = db
            .conn
            .execute_unprepared("INSERT INTO u (email) VALUES ('a')")
            .await
            .unwrap_err();
        assert!(is_unique_violation(&err), "{}: {err}", db.name);
    }
}

#[tokio::test]
async fn bad_sqlite_path_fails_at_connect() {
    let result = connect(&DbConfig::new("sqlite:///nonexistent-dir/x/y.db")).await;
    assert!(result.is_err());
}
