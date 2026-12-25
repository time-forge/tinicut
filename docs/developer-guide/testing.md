# Testing

## Run

```bash
./scripts/make-assets.sh                                    # once: sample media for the GStreamer tests
cargo test --workspace                                      # everything, SQLite
cargo test -p tinicut-model                                 # one crate
cargo test -p tinicut-desktop timeline_view                 # tests whose name contains "timeline_view"
cargo test -p tinicut-desktop screenshot -- --ignored       # renders the UI off-screen to out/ui-*.png
```

### On PostgreSQL

The database tests run on a temporary SQLite file, and also on PostgreSQL when `TEST_POSTGRES_URL` is set (each test
gets its own schema):

```bash
docker run -d --name tinicut-pg -e POSTGRES_PASSWORD=postgres -p 55432:5432 postgres:17
TEST_POSTGRES_URL=postgres://postgres:postgres@localhost:55432/postgres cargo test -p db -p tinicut-store
```

Run them on PostgreSQL whenever you change the schema or a query. CI runs both.

## Tests first

- A bug fix or a new behaviour starts with a test that fails without the change.
- A test that passes at once proves nothing: break the code on purpose, watch it fail, put the code back.
- Not needed for documentation, configuration or purely visual changes; for a visual change, run the screenshot test and
  look at the pictures.

## Where tests go

| What | Where |
|---|---|
| Model edits, pure functions | `#[cfg(test)] mod tests` in the same file |
| `libs/*` public API | `libs/<lib>/tests/` |
| Store repositories (both databases) | `crates/tinicut-store/tests/repo_tests.rs` |
| Store services (in memory, fixed clock) | `crates/tinicut-store/tests/service_tests.rs` |
| Engine (GES) | in `crates/tinicut-engine/src/` |
| MCP over HTTP | in `crates/tinicut-mcp/src/lib.rs` |
| Desktop UI behaviour | in the module, with `egui_kittest` |

## Helpers

- `db::testing::test_databases()`: loop over it in every database test.
- `kernel::FixedClock`: any test that checks a time.
- `tinicut_store::testing::in_memory_service(clock)`: service tests without a database.
- `repo_root()` (engine and desktop tests): paths to `assets/` and `projects/`.
- `gst_test_lock()` (desktop): first line of any test that runs a GStreamer pipeline, so pipelines do not compete.

## Rules

- One behaviour per test, named after it.
- Compare error codes with the catalog constants, not string literals.
- No fixed sleeps: wait for a condition with a deadline.
- No network, and no files outside a temporary directory or `out/`; never the user's own library.
