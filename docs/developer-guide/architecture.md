# Architecture

TiniCut is a **modular monolith**: one Cargo workspace, crates with clear boundaries, one binary per app. Inside, it
follows **functional core, imperative shell**: the project model and its edits are pure Rust; the shell (UI, GStreamer,
database, MCP) is at the edges. The front ends (desktop UI, MCP, a future HTTP API) are adapters over the same core
(ports and adapters).

```mermaid
flowchart TB
    subgraph apps
        D[tinicut-desktop]
        C[tinicut-cli]
    end
    subgraph crates
        Mo[tinicut-model]
        E[tinicut-engine]
        St[tinicut-store]
        MCP[tinicut-mcp]
    end
    subgraph libs
        K[kernel]
        DDD[ddd]
        DB[db]
        W[web]
    end
    D --> MCP
    D --> E
    D --> St
    D --> Mo
    C --> E
    C --> Mo
    E --> Mo
    St --> K
    St --> DDD
    St --> DB
    DDD --> K
    DB --> DDD
    W --> K
```

## Folders and licenses

| Folder | What goes there | License |
|---|---|---|
| `libs/` | Building blocks with nothing video-specific: errors, clock, ids, DDD traits, database access, axum glue | MIT OR Apache-2.0 |
| `crates/` | TiniCut's libraries: model, engine, store, MCP | AGPL-3.0-or-later |
| `apps/` | Binaries: thin shells that wire the crates together | AGPL-3.0-or-later |

Folder names equal crate names, one level deep. Dependency versions live once in the root `Cargo.toml`
(`[workspace.dependencies]`).

## Dependency rules

- Dependencies point inward only: `apps/* -> crates/* -> libs/*`.
- **`libs/` never depends on `crates/` or `apps/`**, and no code moves from `crates/` or `apps/` (AGPL) into `libs/`
  (MIT/Apache) without its authors' agreement.
- **`tinicut-model` is pure**: serde, serde_json and anyhow only. Its only I/O is loading and saving a project file.
- **Only `tinicut-engine` uses GES/GStreamer**, plus the desktop's worker modules (`preview.rs`, `media.rs`,
  `export.rs`) that run pipelines on their own threads.
- **`tinicut-mcp` holds no business rules** and does not depend on the engine or the store; the app gives it what it
  needs through the `Workspace` trait.
- **`tinicut-store` knows nothing of GStreamer or egui.**
- A new dependency needs a license that `cargo deny check licenses` accepts (`deny.toml`).

## Crates

- **`tinicut-model`**: `Project`, layers and clips, and the pure edits on them (split, cut, trim either edge, ripple
  delete, extract audio). Synchronous, deterministic, easy to test. Every change to a project goes through here.
- **`tinicut-engine`**: turns a project into a GES timeline (`build`), applies later edits to it in place (`apply`, or a
  rebuild when the structure changed), renders to MP4. See [media-pipeline.md](../media-pipeline.md).
- **`tinicut-store`**: the project library, layered as domain / application / infra / migration on `libs/`
  (see [database.md](../database.md)). Async (SeaORM); the desktop calls it through a blocking wrapper on its own
  runtime. SQLite by default, PostgreSQL supported.
- **`tinicut-mcp`**: the MCP server (rmcp, Streamable HTTP, bearer token). See [mcp.md](../mcp.md).
- **`tinicut-desktop`**: the egui editor; embeds the MCP server behind the **Agent** switch. See [ui.md](../ui.md).
- **`tinicut-cli`**: headless render of a project file.

## How an edit flows

```mermaid
sequenceDiagram
    participant U as User / agent
    participant App as Desktop (app.rs)
    participant M as tinicut-model
    participant H as history.rs
    participant P as Preview worker
    participant G as GES

    U->>App: drag, key, menu (later: MCP command)
    App->>M: edit (e.g. Layer::cut)
    M-->>App: changed project
    App->>P: update(project)
    P->>G: apply in place, or rebuild
    G-->>P: new frame
    P-->>App: frame (polled each UI frame)
    U->>App: gesture ends
    App->>H: commit(project)  (one undo step)
    App->>App: autosave after 1 s (storage worker)
```

## Threads

| Thread | Work | Talks to the UI through |
|---|---|---|
| UI (main) | egui, model edits, undo | — |
| Preview | GES pipeline, seeking, frames | channels + an atomic frame counter |
| Media | thumbnails, waveforms, probes | channel, cache by path |
| Export | render to MP4 | channel (progress, done, error), cancel flag |
| Store | tokio runtime for SeaORM | `block()` on short calls, worker for saves |
| MCP | tokio runtime for axum + rmcp | a shared snapshot (`RwLock`) the UI refreshes |

The UI thread never waits for slow work.

## Next steps

1. Stable ids for layers and clips, so agents and the UI can name a clip across edits.
2. `EditCommand` + `apply(&mut Project, &EditCommand)` in `tinicut-model`: one path for every edit, used by the UI,
   the MCP tools and a future API.
3. MCP editing tools on top of it; edits from agents go through the UI loop so they get undo.

The full list is in the [roadmap](../roadmap.md).
