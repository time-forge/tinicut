---
paths:
  - "crates/tinicut-engine/**"
  - "apps/tinicut-desktop/src/preview.rs"
  - "apps/tinicut-desktop/src/media.rs"
  - "apps/tinicut-desktop/src/export.rs"
  - "apps/tinicut-cli/**"
---

# Engine rules (GES / GStreamer)

`tinicut-engine` turns a `Project` into a GES timeline (`timeline::build`), applies later edits to it
(`timeline::apply`) and renders it (`render::render`). The desktop runs the preview, thumbnails, waveforms and export
pipelines on worker threads. Pipelines and why they look like this: `docs/media-pipeline.md`.

## Boundaries

- Only this crate and the desktop's `preview.rs`, `media.rs`, `export.rs` use `gst`, `ges` or other GStreamer crates.
  `tinicut-model`, `tinicut-store`, `tinicut-mcp` and the UI modules never do.
- Call `tinicut_engine::init()` once before any GStreamer use (it is idempotent). Tests call it too.
- GStreamer work never runs on the UI thread. A worker owns its pipeline; the UI talks to it through channels and
  reads results each frame.

## Building and applying

- `build` creates everything from the project; `apply` changes properties of the existing GES objects in place. Use
  `apply` whenever `same_structure(old, new)` is true; otherwise rebuild. When you add a field, decide which it is:
  a property GES can change live (position, alpha, volume, angle) goes in `apply`; anything that adds or removes GES
  objects (a clip, a layer, an effect, rotation on/off) belongs in `same_structure`.
- Project layer 0 is the bottom; GES draws the *lowest* priority on top. `build` maps the order; keep it in one place.
- Text uses `TitleClip` (full frame, transparent background), never `TextOverlayClip`.
- Rotation: `rotation_padding` + `add_rotation` add `videobox` (pad to the diagonal, transparent) + `rotate`
  (`off-edge-pixels=clamp`); the compositor rect is `padded_rect`. The `rotate` angle is `-degrees` in radians
  (project rotation is clockwise, `rotate` turns counter-clockwise). Caps are forced to `AYUV` so the padding is
  transparent, not black.
- `timeline::check` runs first in `build` and `apply`: `Project::validate`, then `effects::check` on every effect
  description. Keep it the first line of any new function that hands a project to GES.
- Effects from a project file pass the allow-list in `effects.rs` (`ALLOWED`: element → properties). A new effect in
  the inspector's `EFFECTS` must be added there; `every_offered_effect_passes_the_engine_check` fails otherwise.
- Errors: `anyhow` with `.context(...)` naming the clip, file or element (`"effect `agingtv`"`), so a user can act.
  A missing plugin names the package that has it.

## Preview (`preview.rs`)

- A paused seek takes ~160 ms (decode from the keyframe). **Only one edit is in flight**: the appsink callback counts
  delivered frames (`delivered`), an edit waits until a new frame arrives or `REFRESH_TIMEOUT` passes, and edits that
  arrive meanwhile keep only the newest (`pending`), sent by `poll()`. Do not seek on every UI frame.
- After `timeline.commit()` while paused, still seek to the playhead: `commit` alone does not always render a frame.

## Export and media workers

- Export runs `render` on its own thread with progress and cancel through channels; the UI never waits for it.
- `render` takes the video bitrate; `ENCODER_BITRATES` sets it on every H.264 encoder `encodebin` may pick (each in its
  own unit; VideoToolbox also needs `rate-control=cbr` or it ignores the bitrate). A new encoder goes in that list.
- Thumbnails and waveforms (`media.rs`) use plain pipelines (`uridecodebin` → `appsink`), one job at a time, and cache
  results by path.

## Tests

- Tests that need media check `assets/clip1.mp4` first and return early with `eprintln!("skipped: run
  scripts/make-assets.sh first")` when it is missing.
- Desktop GStreamer tests take `let _gst = crate::gst_test_lock();` first: parallel pipelines under a loaded machine
  made frame-timing tests flaky.
- A timing test waits for a condition with a deadline (loop until N frames or 5 s), never a fixed `sleep`.
