# MCP server for AI agents

TiniCut embeds an [MCP](https://modelcontextprotocol.io) server, so an AI agent on the same computer (Claude Code,
Claude Desktop, any MCP client) can work with the project open in the app. Users turn it on with the **Agent** button
(top bar of Home and the editor) or under **Settings** on Home ([user guide](user-guide/ai-agent.md)). The code is the [`tinicut-mcp`](../crates/tinicut-mcp) crate; the desktop side is
`apps/tinicut-desktop/src/agent.rs`.

## Shape

```mermaid
flowchart LR
    agent([Agent]) -- "HTTP + Bearer token<br/>127.0.0.1:4517/mcp" --> auth["require_token<br/>(axum middleware)"]
    auth --> rmcp["rmcp StreamableHttpService<br/>Host + Origin checks"]
    rmcp --> tools["TinicutMcp tools<br/>read + edit"]
    tools --> ws["Workspace trait"]
    ws -. "implemented by" .-> snap["agent.rs Snapshot<br/>(RwLock, refreshed by the UI loop)"]
    ui["Desktop UI loop"] -- "sync_agent()" --> snap
    snap -- "edit: EditCommand job (channel)" --> ui
    ui -- "run_agent_edits(): apply, undo step, notice" --> snap
```

- **Transport:** Streamable HTTP (rmcp `transport-streamable-http-server`), served by axum on a tokio runtime in its own
  thread. `serve_http` returns an `HttpServer`; dropping it cancels the server and joins the thread.
- **Port:** 4517; if it is taken, the OS picks a free one and the Agent popup shows the real URL.
- **State:** tools read a `Workspace` (`project_name`, `project` as JSON). The desktop's `Snapshot` implements it and the
  UI loop refreshes it, so a reading tool never touches egui state or waits for the UI.
- **Edits:** an editing tool builds one `tinicut_model::EditCommand` and calls `Workspace::edit` (off the async
  runtime). The desktop sends it to the UI loop, which applies it with `tinicut_model::apply` at the start of the next
  frame, records one undo step, shows "Agent: ..." and refreshes the snapshot before answering. No answer within 10 s
  is `NO_ANSWER`.

## Security

| Check | Where | Why |
|---|---|---|
| Listen on `127.0.0.1` only | `serve_http` | nothing on the network can connect |
| Only loopback `Host` values | rmcp `allowed_hosts` (default) | DNS rebinding: a web page cannot reach it through a name it controls |
| Refuse any `Origin` header | `enforce_origin_validation()` | browsers always send `Origin`, agents do not: web pages are shut out |
| Bearer token on every request | `require_token` | other programs and users on the machine need the token |
| Off by default | Agent switch | nothing listens until the user asks |

The token is random (`new_token`), stored in `<data dir>/tinicut/mcp-token` (or `$TINICUT_MCP_TOKEN_FILE`), shown only in
the Agent popup and never logged. Deleting the file and turning the server off and on again makes a new one.

## Tools

| Tool | Arguments (`?` optional) | Returns |
|---|---|---|
| `app_info` | — | the app version and the open project's name, or that the user is on the home screen |
| `get_timeline` | — | the open project as JSON: output format and layers from bottom to top with their clips (times in seconds), each layer and clip with its `id`; an error result when no project is open |
| `split_clip` | `clip`, `at` | splits; the right part's new id is `created` |
| `cut_clip` | `clip`, `at`, `keep` (`left` / `right`) | deletes one side of `at` |
| `trim_clip_start` | `clip`, `start` | moves the start, keeps the end |
| `set_clip_duration` | `clip`, `duration` | keeps the start |
| `move_clip` | `clip`, `start`, `layer`? | moves in time, onto another layer when given |
| `delete_clip` | `clip`, `ripple`? | `ripple: true` closes the gap |
| `extract_audio` | `clip` | the audio clip's id is `created`; refused when the video has no sound |
| `add_media_clip` | `layer`, `path`, `start`, `duration`, `inpoint`? | only files in the project's library |
| `add_text_clip` | `layer`, `text`, `start`, `duration`, `font_size`?, `x`?, `y`?, `color`? (`"#RRGGBB"`) | the new clip's id is `created` |
| `add_subtitles` | `lines` (`[{text, start, end}]`) or `srt` (file contents), `layer`?, `font_size`? (16), `y`? (0.9) | all lines as text clips, one undo step; a new "Subtitles" layer on top unless `layer` is given (its id is `created`) |
| `add_layer` | `name` | on top; its id is `created` |
| `delete_layer` | `layer` | with its clips |
| `set_clip_properties` | `clip`, `volume`?, `alpha`?, `rotation`?, `rect`? (pictures); `text`?, `font_size`?, `x`?, `y`?, `color`? (titles) | fields left out stay |
| `list_projects` | — | `{"open": id, "projects": [{id, name, width, height, fps, duration, updated_at}]}` |
| `open_project` | `id` | saves the open project, opens this one |
| `create_project` | `name`, `width`?, `height`?, `fps`? | a new empty project, opened; its id |
| `import_media` | `paths` (absolute, at most 50) | **asks the user**; then `{"imported": [{path, kind, duration}]}` |
| `export_video` | `file_name`?, `resolution`? (`project`, `720p`, `1080p`, `2k`, `4k`), `quality`? (`standard`, `high`) | **the user picks where to save** (and may change the settings); then `{"exporting": path, "width", "height", "video_kbps"}` |
| `export_status` | — | `{"state": "idle" / "running" / "done" / "failed", progress, path, error}` |

Editing tools answer `{"ok": true, "created": "c12" | null}`, or an error result `{"error": CODE, "message": ...}`.
Codes: the model's (`CLIP_NOT_FOUND`, `LAYER_NOT_FOUND`, `OUTSIDE_CLIP`, `WRONG_KIND`, `INVALID`) and the app's
(`NO_PROJECT`, `NO_ANSWER`, `NOT_ALLOWED`, `USER_DECLINED`). Times are seconds; ids come from `get_timeline`.

Requests that touch files the user has not chosen wait for the user, up to 5 minutes
(`apps/tinicut-desktop/src/agent_requests.rs`): `import_media` shows the files and asks; `export_video` shows the
size the agent asked for (the user may change it), then lets the user pick the folder and file in a save dialog (the
agent's name is only a suggestion, without folders). A size past the frame limit is refused before asking. Imported files
must be absolute paths to existing video, image or audio files; their durations are probed on the agent's thread,
not the UI's.

## Instructions for agents

On `initialize` the server sends instructions (`instructions()` in `tinicut-mcp`): the steps to make a video with
these tools, the media formats (from `tinicut_model::media_formats`, so they never drift from what loads), how to
make a voice-over without a service, and to skip `add_subtitles` when a video already shows subtitles. A user can
ask for "a 30 second intro about X with a voice-over and subtitles" without knowing formats or commands. When a
tool or a rule changes, change the instructions with it; `the_instructions_teach_an_agent_the_workflow` checks the
key points.

## Adding a tool

1. The rule of the action lives in `tinicut-model` (an edit) or a service, with its own tests. A tool never holds a
   rule.
2. Add a method with `#[tool(description = ...)]` to `TinicutMcp`. The description is what agents read: say what it
   does, the units and what it returns.
3. Expected failures ("no project is open", "no clip with this id") return `CallToolResult::error` with a sentence an
   agent can act on; protocol or internal problems return `ErrorData`.
4. Test it over HTTP through `router()`: the result and each error result.
5. Add it to the table above and to the [user guide](user-guide/ai-agent.md).

## Next

Undo and redo tools, and a stdio transport (`tinicut mcp`) for clients that only start a process is planned as well. See the
[roadmap](roadmap.md).
