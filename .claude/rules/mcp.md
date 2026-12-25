---
paths:
  - "crates/tinicut-mcp/**"
  - "apps/tinicut-desktop/src/agent.rs"
---

# MCP rules (`tinicut-mcp`, the Agent switch)

The desktop embeds an MCP server so agents on the same computer can read (and later edit) the open project. Guide for
users: `docs/user-guide/ai-agent.md`; for developers: `docs/mcp.md`.

## Shape

- `TinicutMcp` holds an `Arc<dyn Workspace>`; the app implements `Workspace` (`agent.rs` `Snapshot`) and refreshes it
  from the UI loop (`sync_agent`). Tools read the snapshot; they never reach into egui state or block on the UI thread.
- **Tools are thin**: parse arguments, call `Workspace` (later: send an `EditCommand` to the UI loop and wait for the
  result), format the answer. Rules of an edit live in `tinicut-model`, never in a tool.
- Edits from agents will go through the UI loop so they land in undo history and the preview like a user's edit.
- Tool names are `snake_case` verbs (`get_timeline`, `split_clip`). Each has a doc comment (it becomes the tool
  description agents read) that says what it does, its units (seconds) and what it returns.
- Expected failures ("no project is open", "no clip with this id") are `CallToolResult::error` with a sentence an
  agent can act on. `ErrorData` is for protocol or internal errors only.
- Results are JSON text (`serde_json`) with stable field names; never `{:?}` output.

## Security (do not weaken)

- Bind `127.0.0.1` only. `allowed_hosts` stays loopback (rmcp default), `enforce_origin_validation()` stays on, so any
  request with an `Origin` header (a web page) is refused.
- Every request needs `Authorization: Bearer <token>`, checked by `require_token` before rmcp sees it. The token is
  random (`new_token`), stored in `<data dir>/tinicut/mcp-token` (or `$TINICUT_MCP_TOKEN_FILE`), shown only in the
  Agent popup, never logged.
- The server is off until the user turns it on and stops when it is turned off or the app exits (`HttpServer` drop
  cancels and joins).
- A tool that writes files (export, save) takes paths only inside places the user chose; see `secure-coding.md`.

## Tests

- Over HTTP against `router()`: no token or a wrong one → 401; an `Origin` header → refused; `initialize` with the token
  → 200; each tool through `tools/call`, including its error result. A new tool adds its own test.
