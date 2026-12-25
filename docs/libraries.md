# Libraries

Versions are the ones in `Cargo.lock` and on the development machine (macOS, Homebrew) as of 2026-12-24.

## Overview

```mermaid
flowchart TB
    subgraph crates["Our crates"]
        studio["tinicut-desktop<br/>(desktop app, bin)"]
        cli["tinicut-cli<br/>(CLI, bin)"]
        lib["ges_editor<br/>(lib: project, timeline, render)"]
        store["tinicut-store<br/>(storage crate)"]
    end

    subgraph core["Shared libs (libs/)"]
        kernel["kernel"]
        ddd["ddd"]
        dbc["db"]
    end

    subgraph rust["Rust crates"]
        gstrs["gstreamer-rs 0.25<br/>gstreamer, -editing-services,<br/>-pbutils, -app, -video, -audio"]
        egui["eframe / egui 0.38"]
        phos["egui-phosphor 0.15"]
        rfd["rfd 0.18"]
        seaorm["sea-orm 2.0<br/>+ sea-orm-migration"]
        tokio["tokio 1.55"]
        misc["serde, serde_json, anyhow,<br/>chrono, uuid, dirs, validator"]
    end

    subgraph system["System libraries (Homebrew)"]
        gstc["GStreamer 1.28 + GES"]
        plugins["Plugins: base, good, bad, ugly,<br/>gst-libav (FFmpeg)"]
        sqlite[("SQLite<br/>(bundled by sqlx)")]
    end

    studio --> lib
    cli --> lib
    studio --> store
    studio --> egui
    studio --> phos
    studio --> rfd
    studio --> tokio
    lib --> gstrs
    studio --> gstrs
    store --> kernel
    store --> ddd
    store --> dbc
    store --> seaorm
    dbc --> seaorm
    gstrs -.->|FFI| gstc
    gstc --> plugins
    seaorm -.->|sqlx| sqlite
```

## Media: GStreamer and GES

| Crate | Version | What it is | Used for here |
|---|---|---|---|
| `gstreamer` | 0.25.4 | Rust bindings to GStreamer, a multimedia framework: you connect *elements* (read, decode, filter, encode, write, play) into *pipelines* | Every media task: preview, export, thumbnails, waveforms, probing duration and size |
| `gstreamer-editing-services` (`ges`) | 0.25.4, feature `v1_24` | Bindings to **GES**, the editing library on top of GStreamer: `Timeline`, `Layer`, `Clip`, transitions, effects | The project's layers and clips become a GES timeline ([timeline.rs](../crates/tinicut-engine/src/timeline.rs)) |
| `gstreamer-pbutils` | 0.25 | Encoding profiles and discovery helpers | The MP4 export profile: H.264 (high) + AAC in an ISO MP4 container ([render.rs](../crates/tinicut-engine/src/render.rs)) |
| `gstreamer-app` | 0.25 | `appsink`: pull frames out of a pipeline into our code | Preview frames, thumbnails, waveform samples |
| `gstreamer-video` | 0.25 | Video caps and frame access | RGBA caps, reading frame planes, picture size |
| `gstreamer-audio` | 0.25 | Audio caps | F32 mono caps for waveforms |

**System side:** Homebrew formula `gstreamer` **1.28.10**. It bundles the GStreamer core, GES and the plugin sets
(base, good, bad, ugly, libav). Install it with `brew install gstreamer`.

### Codecs: where FFmpeg fits

The app code never calls FFmpeg. GStreamer loads **codec plugins**, and one plugin set, `gst-libav`, wraps FFmpeg's
libavcodec. GStreamer picks a plugin for each format by *rank*:

| Task | Plugins available | Notes |
|---|---|---|
| Decode H.264 | `avdec_h264` (FFmpeg, primary), `vtdec` (Apple VideoToolbox, secondary) | FFmpeg also decodes most other formats |
| Encode H.264 (export) | `x264enc` (libx264), `vtenc_h264` (VideoToolbox) | Chosen by `encodebin` from the profile |
| Encode AAC (export) | `faac` (secondary), `avenc_aac` (FFmpeg, rank none) | `faac` wins |
| Mux MP4 | `mp4mux` / `qtmux` | |

The **`ffmpeg` command** is used by [scripts/make-assets.sh](../scripts/make-assets.sh) only, to generate the
test media in `assets/`. The app does not need it.

## User interface

| Crate | Version | What it is | Used for here |
|---|---|---|---|
| `eframe` / `egui` | 0.38.1 | Immediate-mode GUI. `eframe` opens the window and renders with **wgpu** | The whole desktop UI: panels, timeline canvas, custom widgets ([apps/tinicut-desktop/src/](../apps/tinicut-desktop/src)) |
| `egui-phosphor` | 0.15.0 | The Phosphor icon font for egui | Every icon (play, scissors, eye, magnet…) |
| `rfd` | 0.18.0 | Native file dialogs | Import media, open/export `.json`, choose the export file |
| Inter (font file) | variable, OFL | UI typeface, in [fonts/](../apps/tinicut-desktop/fonts) | Text, at weights 430 and 600. Its private-use glyphs are removed so they do not hide the icons |

Custom controls (number field with stepper, slider, switch, collapsible section) are our own code in
[widgets.rs](../apps/tinicut-desktop/src/widgets.rs), not a library.

## Storage

| Crate | Version | What it is | Used for here |
|---|---|---|---|
| `kernel` (libs/) | path | `AppError` / `AppResult`, `Clock`, `new_id()` (UUID v7), `validation_error()` | Errors, time and ids in `tinicut-store` |
| `ddd` (libs/) | path | `Entity`, `AggregateRoot`, `Repository<T>`, `delegate_repository!`, `InMemoryRepository` | Aggregates and repository traits; in-memory repos for service tests |
| `db` (libs/) | path, feature `sqlite` | `connect()` by URL, `SeaRepository<E, T>` (generic CRUD), unique-violation helper, test databases | Opening the database; the common repository methods |
| `sea-orm` | 2.0.4 | Async ORM (on **sqlx**) | Entities and queries in [crates/tinicut-store/src/infra/](../crates/tinicut-store/src/infra) |
| `sea-orm-migration` | 2.0.4 | Schema migrations with a schema builder | [crates/tinicut-store/src/migration/](../crates/tinicut-store/src/migration) |
| `sqlx` | 0.9.1 (via sea-orm) | Database driver; ships SQLite | The actual SQLite connection |
| `validator` | 0.21.0 | Derive-based input validation | Request structs in [crates/tinicut-store/src/application/requests.rs](../crates/tinicut-store/src/application/requests.rs) |
| `async-trait` | 0.1 | Async methods in traits | Repository and service traits |
| `tokio` | 1.55.0 | Async runtime | One background runtime in the app, so the sync UI can call the async store ([storage.rs](../apps/tinicut-desktop/src/storage.rs)) |
| `dirs` | 6.0.0 | Standard folders per OS | Default database path: `~/Library/Application Support/tinicut/tinicut.db` |

Details: [database.md](database.md).

## AI agents (MCP)

| Library | Version | What it is | Used for |
|---|---|---|---|
| `rmcp` | 3.17.0, features `server`, `macros`, `transport-streamable-http-server` | The official Rust SDK for the Model Context Protocol | The tools agents call (`#[tool]` methods) and the Streamable HTTP transport, with loopback `Host` and `Origin` checks ([tinicut-mcp](../crates/tinicut-mcp/src/lib.rs)) |
| `axum` | 0.8.9 | HTTP server on tokio and tower | Serves `/mcp` on `127.0.0.1` behind the token check |
| `tokio-util` | 0.7 | Tokio helpers | `CancellationToken` to stop the server when the user turns it off |

## General purpose

| Crate | Version | Used for |
|---|---|---|
| `serde` / `serde_json` | 1.0 | The project file format and the timeline document stored in the database |
| `anyhow` | 1.0 | Error handling in the app and the CLI |
| `chrono` | 0.4.46 | Timestamps in the store; "edited 5 min ago" on the home screen |
| `uuid` | 1.30.0 | Project, media and export ids (v7, time-ordered) |

## Development only

| Crate | Version | Used for |
|---|---|---|
| `egui_kittest` | 0.38.1 (wgpu, snapshot) | Rendering the real UI off-screen to `out/ui-*.png`, and widget tests |
| `tokio` (macros) | 1.55.0 | Async tests in `tinicut-store` |
| `db` feature `testing` | path | Repository tests on a temporary SQLite file, and on Postgres when `TEST_POSTGRES_URL` is set |

## Why these choices

| Need | Chosen | Main alternative | Why |
|---|---|---|---|
| Multi-layer timeline and rendering | GES | `ffmpeg-next` + own compositor on wgpu | GES already has layers, clips, transitions, effects, preview and export. A custom engine gives full control, but means writing the timeline, compositing and A/V sync ourselves |
| Codecs | GStreamer plugins (FFmpeg, x264, VideoToolbox) | Linking FFmpeg directly | Comes with GStreamer; hardware encoders are available too |
| Desktop UI | egui | Tauri + web UI, Slint, iced | Pure Rust, easy custom drawing (timeline canvas), fast to iterate |
| Storage | SQLite through the shared libs | JSON files only | One library of projects with search, trash and history, and it exercises `kernel` / `ddd` / `db` |
