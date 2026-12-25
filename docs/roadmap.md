# Roadmap

TiniCut is an open-source desktop video editor in Rust that AI agents can work with. This page says what exists and
what comes next. Larger items get a design before code.

## Built

| Area | What |
|---|---|
| Timeline | layers (tracks) of video, image, audio and text clips; move (also between tracks), trim either edge, split, cut left/right of the playhead, ripple delete, extract audio, crossfades, show/hide, mute, reorder tracks, snapping, zoom |
| Player | preview through GES, direct manipulation: move, scale, rotate, snap guides, nudge with arrow keys |
| Inspector | transform (scale, position, rotation, align), opacity, volume, effects, text style, project format |
| Undo | snapshot undo/redo, one step per gesture |
| Library | home screen, project list in SQLite, autosave, import/export of project files, trash, duplicate |
| Export | MP4 (H.264 + AAC) in the background with progress and cancel; resolution 720p to 4K (rendered at that size), standard or high quality (bitrate set on every H.264 encoder); export history |
| CLI | headless render of a project file |
| MCP | embedded server (off by default): `app_info`, `get_timeline`, 12 editing tools applied through the UI loop with undo, project tools (list, open, create), `import_media` and `export_video` (both need the user's OK in the app), `export_status`; token, loopback, Origin checks |
| Database | SQLite by default; store code, migrations and tests also run on PostgreSQL |
| Edits | stable ids on layers and clips; `EditCommand` + `apply` in the model, used by the desktop's split, cut, delete, ripple delete and extract audio |
| Security | project files checked on load and before GES sees them: limits on every value, an allow-list of effects; MCP token file private to the user |

## Next

1. **MCP undo/redo tools**, and the project format (size, fps) as an edit an agent can make.
2. **Team library on PostgreSQL** in the desktop:
   - a database URL setting (environment variable first, then a field in the app; password from the environment or
     the keychain, SEC-09);
   - the last save wins: two people editing the same project at once overwrite each other (decided: no version
     check);
   - media paths shared by the team (same mount on every machine) and a "relink media" dialog for missing files;
   - a user guide page for teams.
3. **stdio MCP** (`tinicut mcp`) for clients that only start a process.
4. **Packaging**: macOS app bundle with GStreamer inside, signed and notarized; Linux AppImage or Flatpak; Windows
   installer. Release workflow on GitHub.
5. More editing: keyframes, speed changes, more transitions, captions, audio ducking.

## Later, maybe

- An HTTP API (the `web` lib is ready for it) over the same services.
- Generated clips: render a web page or a template into a clip.
- A Pro build with features that are not open source (needs the contribution terms in [GOVERNANCE.md](../GOVERNANCE.md)).
