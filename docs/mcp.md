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
    rmcp --> tools["TinicutMcp tools<br/>app_info, get_timeline"]
    tools --> ws["Workspace trait"]
    ws -. "implemented by" .-> snap["agent.rs Snapshot<br/>(RwLock, refreshed by the UI loop)"]
    ui["Desktop UI loop"] -- "sync_agent()" --> snap
```

- **Transport:** Streamable HTTP (rmcp `transport-streamable-http-server`), served by axum on a tokio runtime in its own
  thread. `serve_http` returns an `HttpServer`; dropping it cancels the server and joins the thread.
- **Port:** 4517; if it is taken, the OS picks a free one and the Agent popup shows the real URL.
- **State:** tools read a `Workspace` (`project_name`, `project` as JSON). The desktop's `Snapshot` implements it and the
  UI loop refreshes it, so a tool never touches egui state or waits for the UI.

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

| Tool | Returns |
|---|---|
| `app_info` | the app version and the open project's name, or that the user is on the home screen |
| `get_timeline` | the open project as JSON: output format and layers from bottom to top with their clips (times in seconds), each layer and clip with its `id`; an error result when no project is open |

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

Editing tools (split, trim, move, add, delete, export): each one builds an `EditCommand` that names clips by the ids
`get_timeline` returns, so a tool holds no rule of its own. An agent's edit will be sent to the UI loop and applied there, so it lands in undo history and the preview like a user's
edit. A stdio transport (`tinicut mcp`) for clients that only start a process is planned as well. See the
[roadmap](roadmap.md).
