---
paths:
  - "crates/tinicut-store/**"
  - "libs/db/**"
  - "libs/ddd/**"
  - "apps/tinicut-desktop/src/storage.rs"
---

# Database rules (SQLite + Postgres)

The project library is `tinicut-store` on SeaORM. **Every schema and query must work on both SQLite and Postgres**:
the desktop uses SQLite by default, a team may point it at Postgres.

## Layers inside `tinicut-store`

```
domain/        aggregates (Project, MediaAsset, Export) + repository traits; no SeaORM types
application/   StudioService trait, DefaultStudioService, requests.rs (validator), errors.rs (catalog)
infra/         SeaORM entities + Sea*Repository (wrap db::SeaRepository with ddd::delegate_repository!)
migration/     sea-orm-migration, schema builder only
testing.rs     InMemory*Repository (wrap ddd::testing::InMemoryRepository), in_memory_service(clock)
bootstrap.rs   open(url): connect, migrate, wire; the only place that names Sea* types
```

They are modules of one crate, so Cargo does not enforce "domain does not use SeaORM": check it in review.

## Rules

- **Repositories**: `trait XxxRepository: ddd::Repository<Xxx>` with only that aggregate's own queries. They answer
  queries; rules belong in the service. Each one has a Sea and an InMemory implementation that behave the same,
  unique keys included (`InMemoryRepository::unique_by`).
- **Duplicates** are caught by a unique index: `try_insert -> bool` (false = already there), then read the existing
  row. Never check-then-insert (two windows or two team members race).
- **Services** validate the request first (`kernel::validation`), return errors from `errors.rs` only, and get time
  from `Clock` and ids from `kernel::new_id()`.
- **Migrations**: `sea-orm-migration` schema builder only, no raw SQL, no provider-specific types. A released
  migration is never edited; a change is a new `mYYYYMMDD_NNNNNN_*.rs`. Index and constraint names are explicit
  (`ix_<table>_<cols>`, `ux_<table>_<cols>`).
- **Types that work on both**: UUID, `TimestampWithTimeZone` (store UTC, microsecond precision), `BigInteger` for
  milliseconds and sizes, `Text` for the project document. No JSON column operators in queries (the document is opaque
  text); no `ILIKE` (lower-case both sides instead); no Postgres-only functions.
- **Foreign keys** to a project cascade on delete (bin links, exports); media rows stay.
- `docs/database.md` (ERD, tables, indexes with the query each serves) is updated in the same change as any new table,
  column or index.
- The desktop reaches the store only through `storage.rs` (a tokio runtime on a worker + `block()`); never call the
  store from egui code directly.

## Tests

- Repository tests loop over `db::testing::test_databases().await`: a temp SQLite file always, plus a fresh Postgres
  schema when `TEST_POSTGRES_URL` is set. Print the database name in assertion messages (`"{}: ...", db.name`).
- Service tests use `testing::in_memory_service(Arc::new(FixedClock::new(...)))`, and one end-to-end test on the
  real repositories.
- A change to the schema or a query runs the store tests on Postgres too before it is done (`verify-change`).
