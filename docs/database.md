# Database: the project library

Projects, the media they use, and the export history live in one database. By default it is a SQLite file:

- `~/Library/Application Support/tinicut/tinicut.db` on macOS (other systems: the OS data folder from `dirs`);
- or the path in `$TINICUT_DB`.

**PostgreSQL** is supported by the same code and migrations, so a team can share one library. Every schema and query
must work on both; the tests run on both (see [Commands](#commands)). The desktop setting to pick a Postgres URL is not built yet
([roadmap](roadmap.md)). There is no edit locking: when two people save the same project, the last save wins.

The code is the [`tinicut-store`](../crates/tinicut-store) crate. It does not depend on GStreamer, and it follows TiniCut's
[architecture rules](developer-guide/architecture.md) on top of the shared libs `kernel`, `ddd` and `db`.

## Layers

```mermaid
flowchart TB
    subgraph app["tinicut-desktop"]
        ui["home.rs / app.rs<br/>(project list, editor, autosave)"]
        wrap["storage.rs<br/>Storage: tokio runtime + block()<br/>Project ⇄ requests mapping"]
    end

    subgraph store["tinicut-store"]
        boot["bootstrap.rs<br/>connect, migrate, wire"]
        svc["application<br/>StudioService / DefaultStudioService<br/>requests (validator), errors catalog"]
        dom["domain<br/>Project, MediaAsset, Export<br/>ProjectRepository, MediaRepository, ExportRepository"]
        infra["infra<br/>SeaProjectRepository, SeaMediaRepository, SeaExportRepository<br/>SeaORM entities"]
        mig["migration<br/>m20261224_000001_create_studio"]
        mem["testing<br/>in-memory repositories"]
    end

    subgraph core["libs/ (shared)"]
        kernel["kernel<br/>AppError, Clock, new_id"]
        ddd["ddd<br/>Repository&lt;T&gt;, delegate_repository!"]
        db["db<br/>connect, SeaRepository"]
    end

    sqlite[("SQLite")]

    ui --> wrap --> svc
    wrap -. "open(url)" .-> boot
    boot --> mig
    boot --> infra
    svc --> dom
    infra -. implements .-> dom
    mem -. implements .-> dom
    svc --> kernel
    dom --> ddd
    infra --> db
    db --> sqlite
    mig --> sqlite
```

| Rule (from the [conventions](developer-guide/conventions.md#database)) | Where |
|---|---|
| Services see repository traits only (`Arc<dyn …>`) | `DefaultStudioService::new` |
| Only the bootstrap names concrete types | `crates/tinicut-store/src/bootstrap.rs` |
| Common repository methods come from `SeaRepository` via `delegate_repository!` | `crates/tinicut-store/src/infra/repos.rs` |
| Duplicates are caught by unique indexes (`try_insert -> false`), never check-then-insert | media path, project source path, bin links |
| Requests are validated first; errors come from one catalog | `requests.rs`, `errors.rs` |
| Time from `Clock`, ids from `new_id()` (UUID v7), stored at microsecond precision | domain constructors |
| Migrations use the schema builder only | `crates/tinicut-store/src/migration/` |

The layers are modules of one crate rather than separate crates, so Cargo does not enforce "domain does not use
SeaORM" here as it does in the main app.

## Tables

```mermaid
erDiagram
    projects ||--o{ project_media : "has in its bin"
    media ||--o{ project_media : "is used by"
    projects ||--o{ exports : "was exported as"

    projects {
        uuid id PK
        string name
        int width
        int height
        int fps
        bigint duration_ms
        string cover_path "first picture of the timeline"
        text document "timeline JSON"
        string source_path UK "imported .json file"
        timestamptz created_at
        timestamptz updated_at
        timestamptz opened_at
        timestamptz trashed_at "set while in the trash"
    }
    media {
        uuid id PK
        string path UK "absolute, normalized"
        string kind "video, image, audio"
        bigint size_bytes
        bigint duration_ms
        int width
        int height
        timestamptz created_at
        timestamptz updated_at
    }
    project_media {
        uuid project_id PK, FK "cascade"
        uuid media_id PK, FK "cascade"
        timestamptz added_at "bin order"
    }
    exports {
        uuid id PK
        uuid project_id FK "cascade"
        string output_path
        int width
        int height
        int fps
        string status "running, done, failed, cancelled"
        string error
        timestamptz started_at
        timestamptz finished_at
    }
```

Indexes: `ix_projects_trashed_updated` (the list, newest first), `ux_projects_source_path`, `ux_media_path`,
`ix_project_media_media`, `ix_exports_project_started`.

**Why the timeline is one JSON document:** the editor always loads and saves the whole timeline, and GES rebuilds it
from the document anyway. The list only needs a few fields (name, format, duration, cover), so those are columns.
Media is relational, so one file is one `media` row shared by every project.

## Use cases

| `StudioService` method | Rule |
|---|---|
| `create_project`, `import_project` | Importing the same file again returns the existing project (unique `source_path`) and keeps its edits |
| `list_projects` | Regular list or trash, case-insensitive search, newest edit first |
| `open_project` | Refused for a trashed project; records `opened_at` (not an edit) |
| `save_project` | Writes the document and makes the media bin exactly the given list |
| `rename_project`, `duplicate_project` | A duplicate shares the media bin and is not linked to the source file |
| `trash_project`, `restore_project`, `delete_project` | Only a trashed project can be deleted for good; its bin links and exports go with it, media rows stay |
| `import_media`, `remove_media` | One `media` row per path, merged probe values |
| `start_export`, `finish_export`, `list_exports` | An export finishes once, as done, failed or cancelled |

## How a save works

```mermaid
sequenceDiagram
    participant E as Editor (app.rs)
    participant S as storage.rs
    participant Svc as StudioService
    participant R as Repositories
    participant DB as SQLite

    E->>E: edit, then 1 s without changes (or Home, ⌘S, window close)
    E->>S: save_request(project, media cache)
    S-->>E: document JSON, duration, cover, format, bin with probes
    E->>S: block(save_project(id, request))
    S->>Svc: save_project
    Svc->>Svc: validate request
    Svc->>R: find project (404 / 409 if trashed)
    Svc->>R: update project
    R->>DB: UPDATE projects
    loop each bin file
        Svc->>R: find_by_path, or try_insert (unique path)
        Svc->>R: link(project, media)
    end
    Svc->>R: unlink files no longer in the bin
    Svc-->>E: saved project
    E->>E: saved = project ("Saved to library")
```

The app also saves when background analysis learns a file's duration or size, so the `media` columns fill in.

## Commands

```bash
cargo test -p tinicut-store                               # domain, service and repository tests (SQLite)
docker run -d --name tinicut-pg -e POSTGRES_PASSWORD=postgres -p 55432:5432 postgres:17
TEST_POSTGRES_URL=postgres://postgres:postgres@localhost:55432/postgres cargo test -p db -p tinicut-store   # + Postgres
TINICUT_DB=/tmp/try.db cargo run -p tinicut-desktop      # the app on a scratch database
sqlite3 ~/Library/Application\ Support/tinicut/tinicut.db \
  'select name, duration_ms, trashed_at from projects'
```
