//! Migrations, run when the store opens (`Migrator::up`). Schema builder only, never raw SQL, so
//! they work on SQLite and Postgres. Never edit a released migration; add a new one.

pub use sea_orm_migration::prelude::*;

mod m20261224_000001_create_studio;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(m20261224_000001_create_studio::Migration)]
    }
}
