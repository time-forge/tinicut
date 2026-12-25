# AGENTS.md

Instructions for coding agents working in this repository. Keep this file under 300 lines; topic-specific rules live
in `.claude/rules/` and load when you touch matching files. What is built and what comes next: `docs/roadmap.md`.

**Use English for all repository content** (code, comments, identifiers, docs, commit messages). Conversations with
the user may be in any language.

**Keep the impact on existing code as small as possible.** If a change touches code outside what was asked, or you are
not sure whether it does, ask the user before going on.

## What this is

TiniCut is an open-source **desktop video editor** in Rust: a layered timeline on GStreamer Editing Services (GES),
an egui UI, a project library in SQLite (Postgres optional, for teams), and an **embedded MCP server** so AI agents on
the same computer can work with the open project. Two binaries over the same crates:

- **`tinicut-desktop`**: the editor. Embeds the MCP server behind the **Agent** switch (off by default).
- **`tinicut`** (`apps/tinicut-cli`): renders a project file without a UI.

## Repository layout

```
libs/                     shared building blocks, nothing video specific             MIT OR Apache-2.0
  kernel/                   AppError, Clock, new_id (UUID v7), validation
  ddd/                      Entity, AggregateRoot, Repository<T>, delegate_repository!, paging
  db/                       SeaORM connect, SeaRepository<T>, testing::test_databases (SQLite + Postgres)
  web/                      axum glue (envelope, errors, extractors), for a future server
crates/                   TiniCut libraries                                          AGPL-3.0-or-later
  tinicut-model/            Project, layers, clips and the pure edits on them
  tinicut-engine/           GES: project -> timeline, live updates, MP4 render; the only GStreamer crate
  tinicut-store/            project library: domain / application / infra / migration modules
  tinicut-mcp/              MCP server (rmcp, Streamable HTTP, token), tools over a Workspace trait
apps/                     binaries, thin: wire crates together                       AGPL-3.0-or-later
  tinicut-desktop/          egui editor (+ preview, media, export and storage workers, Agent switch)
  tinicut-cli/              headless render
assets/                   generated sample media (scripts/make-assets.sh, git-ignored)
projects/                 sample project files (demo.json)
docs/                     roadmap.md, database.md (ERD; update with every schema change), media-pipeline.md,
                          libraries.md, mcp.md, ui.md, security.md (SEC-xx items with status)
  user-guide/               for people who edit videos with TiniCut; update when a user-facing flow changes
  developer-guide/          for people who change the code (setup, architecture, conventions, secure coding, testing)
.github/                  CI (ci.yml), dependabot; deny.toml at the root (cargo-deny: licenses, advisories)
```

Folder names equal crate names, one level deep. Versions of every dependency live in the root `Cargo.toml`
(`[workspace.dependencies]`); crates write `dep.workspace = true`. Commit `Cargo.lock`.

## Dependency rules

```
libs/kernel ◀── libs/ddd ◀── libs/db            libs/kernel ◀── libs/web
tinicut-model ◀── tinicut-engine
libs/* ◀── tinicut-store
tinicut-model ◀── tinicut-mcp (never engine or store)
model, engine, store, mcp ◀── tinicut-desktop          model, engine ◀── tinicut-cli
```

- Dependencies point inward only: `apps/* -> crates/* -> libs/*`. Check `Cargo.toml`, not only `use` lines
  (`cargo tree -p <crate> -e normal`).
- **`libs/*` never depends on `crates/*` or `apps/*`**, and no code is copied from `crates/` or `apps/` (AGPL) into
  `libs/` (MIT/Apache). See `.claude/rules/libs.md`.
- **`tinicut-model` stays pure**: serde, serde_json and anyhow only. No GStreamer, egui, sea-orm, tokio, axum, rmcp or
  network. Its only I/O is reading and writing a project file (`Project::load` / `save`). See `.claude/rules/model.md`.
- **Only `tinicut-engine` talks to GES/GStreamer**, plus the desktop's own media workers (`preview.rs`, `media.rs`,
  `export.rs`) that run pipelines on their own threads. See `.claude/rules/engine.md`.
- **`tinicut-mcp` tools are thin**: read arguments, call the app through the `Workspace` trait (later the model's edit
  commands), format the result. No business rules, no GStreamer, no database. See `.claude/rules/mcp.md`.
- **`tinicut-store` does not know GStreamer or egui**; the desktop reaches it through `storage.rs` (a blocking wrapper
  over a tokio runtime).
- A new dependency is added only when code needs it, to the root `[workspace.dependencies]`, and its license must pass
  `cargo deny check licenses` (`deny.toml`).

## Documentation: who reads it

- **Three audiences, three places:** people who edit videos `docs/user-guide/`; people who change the code
  `CONTRIBUTING.md` and `docs/developer-guide/`; coding agents `AGENTS.md`, `CLAUDE.md` and `.claude/`.
- **Only agent files link to agent files.** `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `GOVERNANCE.md` and
  everything in `docs/` never point to `AGENTS.md`, `CLAUDE.md` or `.claude/`; they link to the developer guide or another
  file in `docs/`. If a rule is only in an agent file, add its short version to the developer guide and link there.
  Exceptions: `docs/superpowers/` (specs and plans, history: leave as is) and `docs/developer-guide/setup.md` "Coding
  agents". Agent files may link to `docs/`.
- The developer guide holds the main rules and why; `.claude/rules/` holds the details. **A change of a rule that is in
  both updates both in the same change.**
- Code comments follow the same rule: never point to `.claude/`.

## Layering and patterns

- **Functional core, imperative shell.** Edits are pure functions on `tinicut_model::Project` (`Layer::cut`,
  `Clip::trim_start`, `Project::extract_audio`, ...). The desktop holds the project, applies the edit, commits a
  snapshot to `history.rs` once the gesture ends (undo), and hands the new project to the preview worker. The engine only *renders* a
  project; it never decides what an edit means.
- **One edit path:** layers and clips have stable ids (`Id`, `"l3"` / `"c12"`, never reused: `Project::next_id`),
  and an edit is an `EditCommand` carried out by `tinicut_model::apply` (all or nothing, validated). The desktop's
  split, cut, delete, ripple delete and extract audio and every MCP editing tool go through it; a future API will
  too.
  Drags still call the model methods directly (one command per frame would be wasteful).
- **Services** (store today): a trait (`StudioService`) and one implementation (`DefaultStudioService`) that takes its
  repositories as `Arc<dyn Trait>`. Only an app's startup code or `bootstrap.rs` names concrete types.
- **Errors**: every error a caller can see comes from the crate's `errors.rs` catalog (`codes::XXX` constants,
  UPPER_SNAKE_CASE, one function per error). No `AppError::conflict("text")` at call sites. Command methods validate
  the request (`validator`) as their first step. Engine and UI code use `anyhow` with `.context(...)`.
- **Repositories** (`tinicut-store`): `trait XxxRepository: ddd::Repository<Xxx>` with only the aggregate's own queries,
  implemented by wrapping `db::SeaRepository` / `ddd::testing::InMemoryRepository` with `ddd::delegate_repository!`.
  They answer queries only. Duplicates are caught by a unique index (`try_insert -> bool`), never check-then-insert.
  Details: `.claude/rules/database.md`.
- **Time and ids**: time from `kernel::Clock` (tests use a fixed clock), ids from `kernel::new_id()` (UUID v7).
- **No magic strings**: a value with a meaning is a `const` next to the type that owns it (error codes, kinds, statuses,
  file names, env var names).

## UI thread

- **The desktop never blocks the UI thread on slow work** (decoding, probing, rendering, database, network): run it on
  a worker thread and poll a channel each frame (`preview.rs`, `media.rs`, `export.rs`, `storage.rs`). Request a repaint
  while work is pending. Details: `.claude/rules/desktop-ui.md`.

## Decisions (agreed)

- **Media engine: GES on GStreamer**, not FFmpeg bindings. *Why:* layers, clips, transitions, live edits and rendering
  come built in; codecs come from plugins (some are FFmpeg via gst-libav), so no GPL code is linked into our binary.
- **UI: egui / eframe** with custom widgets (`widgets.rs`), dark theme, Inter + Phosphor icons. *Why:* pure Rust,
  immediate mode suits a timeline, testable off-screen with `egui_kittest`.
- **Project = one JSON document** (`tinicut-model`), stored whole in the library. *Why:* the editor always loads and
  saves the whole timeline, and GES rebuilds from it; the project list only needs a few columns.
- **Database: SQLite by default; Postgres optional** (2026-12-25) so a team can point TiniCut at a shared database.
  One set of migrations (schema builder) runs on both; every DB test runs on both when `TEST_POSTGRES_URL` is set.
  *Why:* a desktop app needs zero setup; a team needs one shared library. Not built yet in the desktop: the database
  URL setting (`docs/roadmap.md`). No optimistic-lock `version` column (decided 2026-12-25): the last save wins.
- **MCP is embedded in the desktop** (Streamable HTTP on `127.0.0.1:4517/mcp`, next free port if taken), off until the
  user turns it on; token in `<data dir>/tinicut/mcp-token`. *Why:* agents act on what the user has open, like design
  tools that embed an MCP server; nothing extra to install.
- **License in two parts**: `libs/` MIT OR Apache-2.0, everything else AGPL-3.0-or-later. *Why:* the building blocks are
  reusable by anyone; the editor stays open, also when offered as a service.
- **Rotation** is a GES effect (`videobox` pad to the diagonal + `rotate`), angle negated (project rotation is
  clockwise). *Why:* GES has no rotation property; padding keeps the corners inside the picture.
- **Preview edits are throttled by delivered frames**: one edit in flight, only the newest pending one is sent next.
  *Why:* a paused seek takes ~160 ms; edits at 60 Hz cancelled each other and nothing was drawn until the drag ended.
- **Project files are untrusted** (2026-12-25): `Project::validate` enforces the `MAX_*` limits and the engine's
  `check` (start of `timeline::build` / `apply`) runs it plus the effects allow-list (`tinicut_engine::effects`)
  before anything reaches GES. *Why:* projects are shared; GStreamer's parser accepts any element (a `filesink` in an
  effect writes files) and huge or `NaN` values exhaust memory.
- **Async only where a library needs it** (store via SeaORM, MCP via rmcp/axum), each on its own runtime thread. The
  model, engine and UI are synchronous. *Why:* the UI loop is frame based; async would not make GES faster.

## Commands

`make` wraps the common ones (`make` lists them: `dev`, `run`, `render`, `lint`, `test`, `check`, ...); keep each
target one plain cargo command so the list below stays the reference.

```bash
brew install gstreamer                 # macOS; Linux: docs/developer-guide/setup.md
./scripts/make-assets.sh               # sample media into assets/ (needs ffmpeg); GStreamer tests skip without it
cargo run --release -p tinicut-desktop [-- projects/demo.json]
cargo run --release -p tinicut-cli -- projects/demo.json
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                                     # SQLite
TEST_POSTGRES_URL=postgres://postgres:postgres@localhost:55432/postgres cargo test -p db -p tinicut-store  # + Postgres
cargo test -p tinicut-desktop screenshot -- --ignored      # renders the UI off-screen to out/ui-*.png
cargo deny check                                           # licenses + advisories (cargo install --locked cargo-deny)
```

Env vars: `TINICUT_DB` (SQLite file of the library), `TINICUT_MCP_TOKEN_FILE` (token file), `TEST_POSTGRES_URL`.

## Tests first

- A bug fix or a new behaviour starts with a failing test that shows the bug or the missing behaviour; then write the
  code that makes it pass, then run the suites of every crate touched (`verify-change` skill).
- A test that passes at once proves nothing yet: break the code on purpose, watch the test fail, put the code back.
- Not needed for docs, configuration, or visual-only changes (colours, spacing, layout); a UI change still runs the
  screenshot test and you look at the picture.
- Where tests go and the helpers to use: `.claude/rules/testing.md`.

## Git

- **Agents never commit, amend, merge, tag, rebase or push.** Leave every change uncommitted in the working tree; the
  user reviews the diff and commits. `.claude/settings.json` enforces it. This overrides any skill or workflow step
  that says "commit".

## Security rules

- **Read `.claude/rules/secure-coding.md` before writing code that takes a value from outside**: project files (they
  may come from anyone), media paths, effect descriptions, MCP tool arguments, HTTP requests, export file names.
- **The MCP server listens on loopback only, accepts loopback `Host` values only, rejects any request with an `Origin`
  header and requires the bearer token.** Never weaken one of these to make a client work.
- Never log or print secrets: the MCP token (shown only in the Agent popup), database URLs with passwords.
- The security plan is `docs/security.md`: work on a security item (`SEC-xx`) updates its status there in the same
  change.
