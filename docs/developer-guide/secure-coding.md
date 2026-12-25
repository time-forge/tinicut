# Secure coding

TiniCut runs with the user's rights on their computer. The risk is a **value that comes from outside** reaching
something powerful: a GStreamer pipeline, a file path, a query, an AI agent. Open items are tracked in the
[security plan](../security.md).

## Where values come from

| Source | Why it is not trusted |
|---|---|
| Project files | People share and download them; a file can be written by anyone |
| MCP tool arguments | An agent can be steered by text it read elsewhere (prompt injection) |
| Requests to the MCP server | Until the token is checked, anyone on the machine could send them |
| Media files | Decoders parse them; keep GStreamer up to date |
| A shared PostgreSQL library | As trusted as the team that writes to it |

## Rules

- **Never build a GStreamer description from outside text.** Effect descriptions in project files go through the
  engine's allow-list (`tinicut_engine::effects::check`): known filter elements, known properties, plain values. A new
  effect is added to that list, never by loosening the check.
- **Limits**: `Project::validate` refuses values past the `MAX_*` constants of `tinicut-model` (frame size, frame rate,
  times, placement, volume, text length, number of layers, clips and effects). The engine runs it, and the effect
  check, before every build or update, so every path in (file, library, a future agent) is covered.
- **Read anywhere, write only where the user chose.** A project may point to media anywhere (that is its job), but
  TiniCut writes only to a path the user picked or typed, never to one taken from a project file or an agent without
  asking.
- **No string-built SQL**; use the query builder.
- **The MCP server** listens on `127.0.0.1` only, accepts only loopback `Host` values, refuses requests with an
  `Origin` header (web pages) and requires the bearer token. None of these may be weakened.
- **Secrets** (MCP token, database passwords) are never logged, printed, saved in a project file or sent to an agent.

## Tests

For every outside value a change touches, add a test with a hostile value: `../` and absolute paths, a directory or a
device, a very long string, `NaN` or negative or huge numbers, an effect with a sink element, a request with an
`Origin` header or a wrong token, an id that does not exist.

## Reporting

Found a problem? Report it privately: [SECURITY.md](../../SECURITY.md).
