---
paths:
  - "**/tests/**"
  - "**/*_tests.rs"
  - "scripts/**"
---

# Testing rules

Main rules in `docs/developer-guide/testing.md`; this file has the details.

## Where a test goes

| What | Where |
|---|---|
| a model edit, a pure function | `#[cfg(test)] mod tests` in the same file |
| a `libs/*` public API | `libs/<lib>/tests/*_tests.rs` |
| store repositories | `crates/tinicut-store/tests/repo_tests.rs` (both databases) |
| store services | `crates/tinicut-store/tests/service_tests.rs` (in-memory + clock) |
| engine (GES) | unit tests in `crates/tinicut-engine/src/*.rs`, needs `assets/` |
| MCP over HTTP | unit tests in `crates/tinicut-mcp/src/lib.rs` |
| desktop UI behaviour | unit tests in the module, `egui_kittest` |

## Helpers

- `db::testing::test_databases()`: loop over it in every database test (SQLite always, Postgres with
  `TEST_POSTGRES_URL`).
- `kernel::FixedClock::new(t)` and `.advance(d)`: any test that checks a timestamp.
- `tinicut_store::testing::in_memory_service(clock)`: service tests without a database.
- `crate::repo_root()` (engine and desktop tests): build paths to `assets/` and `projects/` from it, never from the
  current directory.
- `crate::gst_test_lock()` (desktop): first line of any test that runs a GStreamer pipeline.
- Media: `scripts/make-assets.sh` writes `assets/clip1.mp4`, `clip2.mp4`, `logo.png`, `music.wav`. Tests that need them
  return early with a "skipped: run scripts/make-assets.sh first" message when they are missing. CI generates them.

## Rules

- Tests first for a fix or new behaviour (`AGENTS.md` "Tests first"), and break the code once to see the test fail.
- One behaviour per test, named after it (`trim_start_keeps_the_rest_in_place`, not `test_trim2`).
- Assert error codes with the catalog constants (`codes::PROJECT_NOT_FOUND`), never string literals.
- No fixed `sleep` to wait for work: loop on the condition with a deadline.
- No network, no files outside a `tempfile` directory or `out/`, no dependence on the user's data folder (set
  `TINICUT_DB` / `TINICUT_MCP_TOKEN_FILE` to temp paths when a test touches them).
- `#[ignore]` only for tests that write artifacts on purpose (screenshots); say how to run them in a comment.
