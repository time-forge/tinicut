# TiniCut

A multi-layer video editor for the desktop, written in Rust on
[GStreamer Editing Services](https://gstreamer.freedesktop.org/documentation/gst-editing-services/) (GES) and
[egui](https://github.com/emilk/egui), that AI agents can work with over MCP.

- Layered timeline: video, image, audio and text clips; move, trim either edge, split, cut left/right of the
  playhead, delete and close the gap, extract audio, crossfades.
- Player with direct manipulation: drag to move, corners to scale, a handle to rotate, snap guides.
- Projects in a local SQLite library (PostgreSQL supported for teams) with autosave and export history; MP4 export
  (H.264 + AAC).
- **Connect to AI agent**: an MCP server embedded in the app (off by default) lets agents on the same computer
  read and edit the open project; each agent edit is one undo step.

Status: early. Docs: [user guide](docs/user-guide/README.md), [developer guide](docs/developer-guide/README.md),
[roadmap](docs/roadmap.md).

## Setup (macOS)

```bash
brew install gstreamer      # includes GES and the plugins
./scripts/make-assets.sh    # sample media into assets/ (needs ffmpeg), used by the demo and the tests
```

Linux and Windows: [developer guide, Setup](docs/developer-guide/setup.md).

## Run

```bash
cargo run --release -p tinicut-desktop                        # opens on the project list
cargo run --release -p tinicut-desktop -- projects/demo.json  # imports and opens the demo
cargo run --release -p tinicut-cli -- projects/demo.json      # renders out/demo.mp4 without the UI
```

## Repository layout

```text
libs/        shared building blocks, not video specific      MIT OR Apache-2.0
  kernel/      AppError, Clock, ids (UUID v7), validation
  ddd/         Entity, AggregateRoot, Repository<T>, paging
  db/          SeaORM connection + generic repository (SQLite, Postgres)
  web/         axum glue (envelope, errors, extractors), for a future server
crates/      TiniCut's libraries                              AGPL-3.0-or-later
  tinicut-model/    project model and edits (pure, no engine, no UI)
  tinicut-engine/   GES: project -> timeline, live updates, rendering
  tinicut-store/    SQLite project library (domain / application / infra / migration)
  tinicut-mcp/      MCP server (tools over the open project), embedded by the desktop app
apps/        programs
  tinicut-desktop/  the editor (egui)
  tinicut-cli/      headless render
assets/ projects/ scripts/ docs/
```

Rules for where code goes: [architecture](docs/developer-guide/architecture.md).

## Using the app

Library on the left, player in the middle, inspector on the right, timeline at the bottom. The
[user guide](docs/user-guide/README.md) covers it all:

- [Projects](docs/user-guide/projects.md): the project list, autosave, project files
- [Timeline](docs/user-guide/timeline.md): add, move, trim, split, cut parts out (S / ⌘B, Q, W, ⇧⌘D), tracks, undo
- [Player and canvas](docs/user-guide/canvas.md): move, scale and rotate pictures and text in the frame
- [Audio](docs/user-guide/audio.md): volume, extract audio, cutting a song
- [Export](docs/user-guide/export.md): MP4 in the background
- [Connect an AI agent](docs/user-guide/ai-agent.md): the **Agent** switch and its MCP server
- [Keyboard shortcuts](docs/user-guide/shortcuts.md)

Projects live in a local SQLite library (`~/Library/Application Support/tinicut/tinicut.db` on macOS, or
`$TINICUT_DB`). PostgreSQL is supported by the storage code for teams; the setting in the app is on the
[roadmap](docs/roadmap.md).

## Project format

```jsonc
{
  "output": { "path": "../out/demo.mp4", "width": 1280, "height": 720, "fps": 30 },
  "layers": [                       // layers[0] = background, later layers on top
    {
      "name": "main video",
      "auto_transition": true,      // overlapping clips on this layer crossfade
      "clips": [
        { "type": "video", "path": "a.mp4", "start": 0, "duration": 6, "inpoint": 0, "volume": 0.5 },
        { "type": "image", "path": "logo.png", "start": 1, "duration": 9,
          "rect": { "x": 940, "y": 20, "width": 320, "height": 180 }, "alpha": 0.85 },
        { "type": "audio", "path": "music.wav", "start": 0, "duration": 11, "volume": 0.6 },
        { "type": "text", "text": "Hello", "start": 0, "duration": 3,
          "font": "Sans Bold 40", "color": 4294967295, "x": 0.5, "y": 0.1 }
      ]
    }
  ]
}
```

- Times are seconds; paths are relative to the project file.
- Layers and clips may carry an `"id"` (`"l1"`, `"c3"`); a file without ids gets them when it opens, and they are kept
  on save.
- `effects` takes GStreamer effect descriptions from an allowed list, e.g. `"videobalance saturation=0"`,
  `"videoflip method=horizontal-flip"`, `"agingtv"`, `"audioecho delay=200000000"`. Anything else (elements that
  write files or reach the network, unknown properties, parser syntax) is refused; the list is in
  [docs/media-pipeline.md](docs/media-pipeline.md#effects).
- Values have limits (8K frames, 120 fps, 24 hours, 256 layers, ...); a file past them does not open.
- `color` is ARGB (`0xFFFFFFFF` = 4294967295 = white).

## GES rules worth knowing

- **Clips on one layer must not overlap**, except partially with `auto_transition` (that makes a crossfade).
  Anything that plays at the same time as something else goes on its own layer (track).
  `Project::validate` checks this before GES does.
- The layer with the lowest GES priority is drawn on top; `timeline.rs` maps the project's bottom-to-top order onto that.
- Text uses `TitleClip` (a full-frame source with a transparent background), not `TextOverlayClip`: an overlay is an
  operation that attaches to the clip beneath it and inherits its size and position.

## Contributing

Bug reports, ideas and code are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the
[developer guide](docs/developer-guide/README.md). Security problems: [SECURITY.md](SECURITY.md), never a public issue.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                                   # run scripts/make-assets.sh first for the GStreamer tests
```

## License

`libs/` is MIT OR Apache-2.0; everything else is AGPL-3.0-or-later. See [LICENSE](LICENSE).
