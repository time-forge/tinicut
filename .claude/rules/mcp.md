---
paths:
  - "crates/tinicut-mcp/**"
  - "apps/tinicut-desktop/src/agent.rs"
  - "apps/tinicut-desktop/src/agent_requests.rs"
---

# MCP rules (`tinicut-mcp`, the Agent switch)

The desktop embeds an MCP server so agents on the same computer can read and edit the open project. Guide for
users: `docs/user-guide/ai-agent.md`; for developers: `docs/mcp.md`.

## Shape

- `TinicutMcp` holds an `Arc<dyn Workspace>`; the app implements `Workspace` (`agent.rs` `Snapshot`) and refreshes it
  from the UI loop (`sync_agent`). Tools read the snapshot; they never reach into egui state or block on the UI thread.
- **Tools are thin**: parse arguments into an `EditCommand` (clips and layers by id), call `Workspace::edit` through
  `TinicutMcp::edit` (it runs the call in `spawn_blocking`), format the answer (`{"ok":true,"created":...}` or
  `{"error":CODE,"message":...}`). Rules of an edit live in `tinicut-model`, never in a tool.
- **Edits run on the UI loop**: `Snapshot::edit` sends a job over a channel, wakes egui and waits (`EDIT_TIMEOUT`);
  `StudioApp::run_agent_edits` applies it at the start of a frame with `agent_edit`: one undo step, a notice
  "Agent: ...", the snapshot refreshed before the answer. App policy for agents lives in `agent_may` (only media in
  the project's library; extract audio probes for sound; no edit while the user drags), not in the tool.
- **Requests** (`AppRequest`: projects, import, export) go the same way through `Workspace::request` and
  `agent_requests.rs`. One that touches files the user has not chosen becomes a `PendingAsk` (a modal; one at a time,
  `ASK_TIMEOUT`) and is answered with `answer_ask`. Slow work for a request (probing imported files) runs in
  `Snapshot::request_within` on the agent's thread, never on the UI loop.
- Tool names are `snake_case` verbs (`get_timeline`, `split_clip`). Each has a doc comment (it becomes the tool
  description agents read) that says what it does, its units (seconds) and what it returns.
- Expected failures ("no project is open", "no clip with this id") are `CallToolResult::error` with a sentence an
  agent can act on. `ErrorData` is for protocol or internal errors only.
- Results are JSON text (`serde_json`) with stable field names; never `{:?}` output.
- `instructions()` (sent on `initialize`) is the agent's guide to the whole workflow. A new tool, a changed rule or a
  new media format updates it in the same change; formats come from `tinicut_model::media_formats()`, never a copy.

## Security (do not weaken)

- Bind `127.0.0.1` only. `allowed_hosts` stays loopback (rmcp default), `enforce_origin_validation()` stays on, so any
  request with an `Origin` header (a web page) is refused.
- Every request needs `Authorization: Bearer <token>`, checked by `require_token` before rmcp sees it. The token is
  random (`new_token`), stored in `<data dir>/tinicut/mcp-token` (or `$TINICUT_MCP_TOKEN_FILE`), shown only in the
  Agent popup, never logged.
- The server is off until the user turns it on and stops when it is turned off or the app exits (`HttpServer` drop
  cancels and joins).
- No tool takes a path to write to. `export_video` takes a file name suggestion only (`export_file_name` drops
  folders); the user picks the file in a save dialog. A new tool that writes follows the same pattern.
- `import_media` asks the user (`Ask::Import`) and takes only absolute paths to existing media files (`media_file`).
- Agents add only media already in the project's library (`Project::is_imported`); never loosen this to any path.

## Tests

- Over HTTP against `router()`: no token or a wrong one → 401; an `Origin` header → refused; `initialize` with the token
  → 200; each tool through `tools/call`, including its error result. A new tool adds its own test.
