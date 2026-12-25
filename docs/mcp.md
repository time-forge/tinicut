# MCP server for AI agents

TiniCut embeds an [MCP](https://modelcontextprotocol.io) server, so an AI agent on the same computer (Claude Code,
Claude Desktop, any MCP client) can work with the project open in the app. Users turn it on with the **Agent** button
([user guide](user-guide/ai-agent.md)). The code is the [`tinicut-mcp`](../crates/tinicut-mcp) crate; the desktop side is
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
| `add_text_clip` | `layer`, `text`, `start`, `duration` | the new clip's id is `created` |
| `add_layer` | `name` | on top; its id is `created` |
| `delete_layer` | `layer` | with its clips |
| `set_clip_properties` | `clip`, `volume`?, `alpha`?, `rotation`?, `rect`?, `text`? | fields left out stay |

Editing tools answer `{"ok": true, "created": "c12" | null}`, or an error result `{"error": CODE, "message": ...}`.
Codes: the model's (`CLIP_NOT_FOUND`, `LAYER_NOT_FOUND`, `OUTSIDE_CLIP`, `WRONG_KIND`, `INVALID`) and the app's
(`NO_PROJECT`, `NO_ANSWER`, `NOT_ALLOWED`). Times are seconds; ids come from `get_timeline`.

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

An `export` tool waits for SEC-05 ([security plan](security.md)): it writes a file, so the user must pick or confirm
where. A stdio transport (`tinicut mcp`) for clients that only start a process is planned as well. See the
[roadmap](roadmap.md).
