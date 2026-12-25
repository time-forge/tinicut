---
paths:
  - "crates/tinicut-model/**"
---

# Model rules (`tinicut-model`)

The project model and every edit on it. The UI, the MCP tools and a future API all change a project through this
crate, so the rules of an edit live here and nowhere else.

## Purity

- Dependencies: `serde`, `serde_json`, `anyhow`. Nothing else without asking the user. Never GStreamer, egui, SeaORM,
  tokio, axum, rmcp, threads or clocks.
- The only I/O is `Project::load` / `Project::save` (one JSON file). No probing of media here: when an edit needs a
  fact about a file (duration, has audio), the caller probes it (engine) and passes the value in.
- Functions are synchronous and deterministic: same input, same output. No randomness, no current time.

## Edits

- An edit is a method on `Project`, `Layer` or `Clip` that changes `&mut self` and returns what the caller needs to
  know (`bool` changed, the new index, the removed clip). It never panics on a bad index or time: it returns
  `false` / `None` and leaves the project unchanged.
- Keep the invariants after every edit:
  - clips on one layer do not overlap, except a partial overlap on a layer with `auto_transition` (a crossfade);
  - a clip is at least `MIN_CLIP` seconds long;
  - a media clip's `inpoint + duration` stays inside the file (callers pass the file length when they know it).
  `Project::validate` checks the invariants; a test for a new edit calls it afterwards.
- Times are `f64` seconds. Compare with a tolerance where rounding matters; never `==` on computed times.
- Layer order: `layers[0]` is the bottom (background); later layers draw on top. The engine maps this onto GES
  priorities; the model never knows about GES priority.
- Paths in a saved file are relative to the project file; `normalize` is the one place that cleans a path.
- **Ids and commands** (`id.rs`, `edit.rs`): every layer and clip has an `Id`; `Project::ensure_ids` gives missing
  or duplicate ones a new id from `next_id` (on load, in `apply`, after `extract_audio`; the desktop each frame).
  An edit that makes a clip leaves its id empty (`Clip::split`'s right part) and lets `ensure_ids` name it; never
  copy an id onto a new clip. `apply` works on a copy, validates and only then commits; a refused command is an
  `EditError` with a `code()`. A new edit gets a method (plain values, not UI types), an `EditCommand` variant and a
  test that a refused command leaves the project unchanged.
- **Subtitles** (`subtitles.rs`): `Subtitle` lines, `parse_srt`, `parse_color`, `AddSubtitles` (a new top layer or a
  given one; all lines or none). Pure string parsing: no file reading here, callers pass the SRT text.
- **Export settings** (`resolution.rs`): `Quality::video_kbps` gives the bitrate for a size; `Resolution` names a size
  by the short side; `Project::scaled_to` scales what is
  placed in pixels (`MediaClip::rect`). A new field in pixels must be scaled there too, with a test; titles and
  unplaced clips follow the frame size in the engine.

## Format compatibility

- The JSON format is a public interface (users keep project files). A new field gets `#[serde(default)]` (and
  `skip_serializing_if` when an empty value means "absent"), so older files still load. Renaming or removing a field
  needs `#[serde(alias = ...)]` and a note in the user guide.

## Tests

- Unit tests next to the code (`#[cfg(test)] mod tests`). One test per rule of an edit, plus the edge cases: at the
  clip edge, outside the clip, `MIN_CLIP`, empty layer, last layer.
