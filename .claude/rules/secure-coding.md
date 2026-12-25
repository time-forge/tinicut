---
paths:
  - "crates/**/*.rs"
  - "apps/**/*.rs"
---

# Secure coding rules

Short version for contributors: `docs/developer-guide/secure-coding.md`. Open items: `docs/security.md`.

TiniCut runs with the user's rights on their computer. What can hurt them is a **value that comes from outside**
and ends up somewhere powerful: a GStreamer pipeline, a file path, a database query, an HTTP response, an agent.

## Where values come from

| Source | Trust | Examples |
|---|---|---|
| Project files (`.json`) | none: shared by others, downloaded | paths, effect descriptions, text, fonts, numbers |
| MCP tool arguments | none: an agent may follow a prompt injection from a video title or a web page | ids, times, paths, text |
| HTTP requests to the MCP server | none until the token checks | headers, body |
| Media files | none: decoders parse them | containers, metadata |
| User input in the UI | the user's own intent | file dialogs, typing |
| Database (Postgres shared by a team) | as trusted as the team | project documents written by others |

## Rules

- **GStreamer descriptions**: never build a pipeline or effect description by formatting an outside string into it.
  Effect descriptions from a project file pass `tinicut_engine::effects::check` (allow-list of elements and
  properties, plain values only) in `timeline::check`, before `ges::Effect::new`. Add a new effect to `ALLOWED`;
  never loosen `is_plain_value` or skip the check. Internal descriptions (rotation) are built from constants and
  numbers we computed, never from outside text.
- **Paths**: resolve relative paths against the project file's folder, then `normalize`. Reading media from any path
  the project names is accepted (that is what a project is); **writing** only to a path the user picked in a dialog or
  typed in the export field, never to a path taken from a project file or an agent without the user confirming it.
- **Numbers**: `Project::validate` refuses values past the model's `MAX_*` constants (negative or `NaN` times,
  100000×100000 frames, huge placements, counts). A new field with a number gets a limit there, with a test. Compare
  so `NaN` fails (`!(v >= min && v <= max)`), never `v < min || v > max`.
- **Text** (titles, names): shown as plain text. If a change ever turns on Pango markup for titles, escape outside text
  first (`glib::markup_escape_text`).
- **SQL**: SeaORM query builder only; no string-built SQL.
- **MCP**: the checks in `mcp.md` (loopback, Host, Origin, token) are not negotiable. Results never include the
  token, database URLs or files outside the project.
- **Secrets**: the MCP token and database passwords are never logged, printed, put in a project file or sent to an
  agent. Read a Postgres URL with a password from the environment or the OS keychain, not from a committed file.
- **Errors** shown to an agent or user name the problem, not internal paths of other users or stack traces.

## Tests: think like the attacker

For each outside value a change touches, add a test with a hostile value and assert it is refused or made harmless:
`../` and absolute paths, a path to a device or a directory, a very long string, `NaN` / negative / huge numbers, an
effect description with a sink (`filesink location=...`), a request with an `Origin` header, a wrong token, an id of
something that does not exist.
