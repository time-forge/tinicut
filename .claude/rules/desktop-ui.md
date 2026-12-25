---
paths:
  - "apps/tinicut-desktop/**"
---

# Desktop UI rules (`tinicut-desktop`, egui)

Look and components: `docs/ui.md`. What the user sees and does: `docs/user-guide/`.

## Modules

| File | Owns |
|---|---|
| `main.rs` | startup, window, `repo_root()` / `gst_test_lock()` for tests |
| `app.rs` | `StudioApp`: the open project, selection, playhead, panels layout, `shortcuts`, autosave |
| `home.rs` | project list (library), Settings page |
| `timeline_view.rs` | tracks, clips, grips (`Grip::{Body, Head, Tail}`), toolbar, clip context menu |
| `canvas.rs` | direct manipulation in the player: move, scale, rotate, snap guides |
| `inspector.rs` | right panel; returns `Action`s instead of editing app state it does not own |
| `library.rs` | left panel: media, audio, text, effects cards |
| `widgets.rs`, `theme.rs` | custom controls, colours, fonts, spacing |
| `history.rs` | snapshot undo/redo |
| `preview.rs`, `media.rs`, `export.rs`, `storage.rs` | workers (GStreamer, database) polled each frame |
| `export_dialog.rs` | Export dialog and the resolution picker (also in the agent's export ask) |
| `agent.rs` | Agent button and panel (`agent_panel`, also on Settings), MCP snapshot, agent edits on the UI loop |
| `agent_requests.rs` | agent requests (projects, import, export) and the dialog that asks the user |

## Rules

- **Never block the UI thread**: no probing, decoding, rendering, database or network call in `update`. Send a job to a
  worker, poll its channel each frame, `ctx.request_repaint()` while something is pending. A blocking probe is
  allowed only when it is cheap and cached (`max_clip_len` probes only while dragging a tail grip).
- **Edits go through the model**: UI code calls `tinicut_model` methods; it does not compute clip times itself beyond
  turning pointer positions into seconds.
- **Undo**: call `history.commit(&project)` once a gesture ends (pointer released, typing paused 0.5 s), so a whole
  drag is one step. Opening another project calls `history.reset`.
- **Shortcuts** live in `StudioApp::shortcuts`. Plain keys (S, T, Q, W, Space, Delete) act only without ⌘/Alt and
  never while a text field has focus; ⌘ combinations follow common editors (⌘B split, ⇧⌘D ripple delete, ⌘Z/⇧⌘Z).
  A new shortcut is added to `docs/user-guide/shortcuts.md`.
- **Look**: colours, sizes and fonts come from `theme.rs`; controls from `widgets.rs`. Icons are Phosphor
  (`egui_phosphor::regular::*`). No raw `Color32::from_rgb` in panels.
- User-facing messages are short sentences ("This clip has no sound."), shown with the app's notice, never `println!`.

## Tests

- Interaction tests use `egui_kittest`: `Harness::builder().with_context_setup(crate::theme::install)` (the fonts hold
  the Phosphor glyphs), `new_ui_state` with `app.shortcuts(&ui.ctx().clone())` for keys.
- Pure geometry (`canvas.rs` boxes, snapping, `timeline_view` time ↔ x) gets plain unit tests.
- Visual check: `cargo test -p tinicut-desktop screenshot -- --ignored` writes `out/ui-*.png`; look at the pictures
  after a UI change.
