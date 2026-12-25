# UI: layout, components and theme

The desktop app is egui / eframe with a dark theme, the Inter font and Phosphor icons. This page is for people who
change the UI; how to use it is in the [user guide](user-guide/README.md).

## Layout

```
┌──────────────────── top bar: Home, open file, save, save as file · project name · Agent, Export ────────────────────┐
│ Library (left)              │ Player (middle)                                 │ Inspector (right)                   │
│ Media · Audio · Text ·      │ frame + canvas handles (move, scale, rotate)    │ tabs per clip kind, folding         │
│ Effects cards               │ time, play/pause, aspect ratio, frame rate      │ sections, ↺ reset                   │
├─────────────────────────────┴─────────────────────────────────────────────────┴─────────────────────────────────────┤
│ Timeline: toolbar (undo, redo, split, delete, cut left/right, ripple delete, extract audio, move up/down, zoom)     │
│ track headers (eye, speaker, crossfade, …) │ ruler + playhead │ clips with thumbnails / waveforms                   │
└─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

The app opens on **Home** (`home.rs`): the project list with create, import, search, trash.

## Modules

| File | Owns |
|---|---|
| `app.rs` | `StudioApp`: the open project, selection, playhead, layout, keyboard shortcuts, autosave |
| `home.rs` | project list |
| `timeline_view.rs` | tracks, clips, grips (body, head, tail), toolbar, clip context menu |
| `canvas.rs` | direct manipulation in the player: boxes, handles, snapping, guides |
| `inspector.rs` | right panel; returns actions instead of changing app state itself |
| `library.rs` | left panel cards |
| `widgets.rs` | custom controls |
| `theme.rs` | palette, fonts, spacing |
| `history.rs` | snapshot undo/redo |

## Theme (`theme.rs`)

| Token | Colour | Use |
|---|---|---|
| `BG` | `#121215` | window background |
| `PANEL` | `#1B1B1F` | panels |
| `SURFACE` / `SURFACE_HI` | `#24242A` / `#2E2E35` | cards, fields, hover |
| `BORDER` | `#303037` | separators |
| `TEXT` / `TEXT_DIM` | `#E8E8EC` / `#8C8C96` | text, secondary text |
| `ACCENT` / `ACCENT_DARK` | `#1FD5E0` / `#0B2E33` | primary buttons, selection, playhead |
| `DANGER` / `SUCCESS` | `#FF5C5C` / `#4ADE80` | errors, overlaps / done |
| `CLIP_VIDEO`, `CLIP_IMAGE`, `CLIP_AUDIO`, `CLIP_TEXT` | blue, violet, green, amber | clip bodies by kind |
| `WAVE` | `#5EE6B4` | waveforms |

Text styles: small 11, body and buttons 13.5, heading 16 (Inter semibold, `theme::heading`), monospace 12.5. Controls
are 26 px high. Use the tokens; do not write colours in panels.

Fonts: `apps/tinicut-desktop/fonts/Inter-Variable.ttf` (OFL), embedded with `include_bytes!`. Icons:
`egui_phosphor::regular`, re-exported as `theme::icon`.

## Widgets (`widgets.rs`)

| Widget | What it is |
|---|---|
| `number(ui, id, &mut v, Num::new(range, step))` | number field that takes typing ("120", "50%") with ▲▼ steppers; `.decimals`, `.suffix`, `.width` |
| `slider`, `slider_row` | slider, and a labelled slider with a number field |
| `switch`, `check` | toggle switch, checkbox |
| `section(ui, title, resettable, ...)` | folding inspector section with an optional ↺ reset |
| `text_tabs`, `category_tabs` | tab rows (inspector, library) |
| `badge` | small label painted on a card (resolution, "Added") |
| `field_label` | label in front of a field |

## Rules

- The UI thread never blocks; slow work runs on workers and is polled each frame.
- One gesture is one undo step.
- Plain-key shortcuts act only without ⌘/Alt and never while a text field has focus.

## Screenshots

`cargo test -p tinicut-desktop screenshot -- --ignored` renders the home screen and the editor off-screen to
`out/ui-*.png`. Look at them after a UI change.
