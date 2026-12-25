# Conventions

The rules a reviewer checks. When unsure, look at finished code: the cut and trim edits in `tinicut-model`, the store's
project use cases, the `get_timeline` MCP tool.

## General

- Everything in the repository is in English.
- One topic per pull request; touch as little existing code as possible.
- No magic strings: a value with a meaning (error code, kind, status, env var, file name) is a `const` next to the type
  that owns it.
- `unsafe` is forbidden in the whole workspace.
- Format with `rustfmt` (`rustfmt.toml`), no clippy warnings.

## Model

- Edits are methods on `Project`, `Layer` or `Clip`: pure, synchronous, deterministic. A bad index or time returns
  `false` / `None` and leaves the project unchanged; never panic.
- After every edit the invariants hold: clips on a layer do not overlap (except a crossfade on an `auto_transition`
  layer), a clip is at least `MIN_CLIP` long, a media clip stays inside its file. `Project::validate` checks them.
- Times are `f64` seconds. `layers[0]` is the bottom layer.
- The project JSON is a public format: new fields get `#[serde(default)]` so older files still load.
- Layers and clips have stable ids (`"l3"`, `"c12"`), never reused within a project. An edit from the UI, an agent or
  an API is an `EditCommand` that names clips by id; `tinicut_model::apply` carries it out on a copy, checks the
  result with `Project::validate` and only then keeps it, so a refused command changes nothing. A new edit gets a
  method with plain-value arguments, a command variant and a test that a refused command leaves the project as it
  was. A clip an edit makes gets a new id, never a copy of another clip's.

## Engine

- `build` creates the GES timeline; `apply` changes it in place. A field GES can change live goes in `apply`; one that
  adds or removes GES objects makes `same_structure` false (rebuild).
- Errors use `anyhow` with context naming the clip, file or element, so the user can act on them.
- GStreamer never runs on the UI thread.

## Desktop UI

- The UI thread never blocks: slow work runs on a worker; the UI polls a channel each frame.
- One gesture = one undo step: commit to the history when the pointer is released or typing pauses.
- Colours, fonts and sizes come from `theme.rs`, controls from `widgets.rs`, icons from Phosphor. See [ui.md](../ui.md).
- A new keyboard shortcut goes in the [user guide](../user-guide/shortcuts.md).

## Database

- `tinicut-store` is layered: `domain` (aggregates, repository traits), `application` (service trait and
  implementation, requests, errors), `infra` (SeaORM), `migration`, `testing` (in-memory repositories).
- **Every schema and query works on SQLite and PostgreSQL.** No raw SQL, no provider-specific types or functions.
- Repositories answer queries only, one trait per aggregate. Duplicates are caught by a unique index (`try_insert`
  returns `false`), never by checking first.
- Services take their repositories as `Arc<dyn Trait>`, validate the request first, get time from `Clock` and ids from
  `new_id()` (UUID v7).
- Migrations use the schema builder and are never edited once released.
- [database.md](../database.md) is updated with every new table, column or index.

## Errors

- Every error a caller can see (UI notice, MCP result, future API) comes from the crate's `errors.rs` catalog: a code
  constant (`PROJECT_NOT_FOUND`) and one function that builds the error with a message a person can act on.
- Internal plumbing uses `anyhow` with `.context(...)`.

## MCP

- Tools are thin: read arguments, call the app, format the result. Edit rules stay in the model.
- Expected failures are tool error results with a sentence an agent can act on.
- The server's checks (loopback only, loopback `Host`, no `Origin`, bearer token) are never weakened. See
  [mcp.md](../mcp.md).

## Docs

- Users: [user guide](../user-guide/README.md), updated when something changes for them. Contributors: this guide.
- `README.md`, `CONTRIBUTING.md` and `docs/` do not link to the coding-agent files; the rules are written here.
