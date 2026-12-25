# Connect an AI agent

TiniCut can let an AI agent on your computer (Claude Code, Claude Desktop or another MCP client) see the project you
have open. Today an agent can read the timeline; editing tools come next.

## Turn it on

1. Click **Agent** in the top bar and turn the switch on.
2. Copy the command shown and run it in a terminal, for Claude Code:

   ```bash
   claude mcp add --transport http tinicut http://127.0.0.1:4517/mcp --header "Authorization: Bearer <token>"
   ```

   Other clients: add an HTTP MCP server with that URL and the `Authorization` header.
3. Ask the agent about your project, for example "What is on my timeline?".

The address is `127.0.0.1:4517` unless that port is taken; the popup always shows the right one.

## What an agent can do

| Tool | What it does |
|---|---|
| `app_info` | tells which project is open |
| `get_timeline` | reads the open project: format, tracks and clips with their times |

## Safety

- Only programs on **this computer** can connect, and only with the token. Web pages cannot reach it.
- It is **off** until you turn it on, and stops when you turn it off or quit TiniCut.
- The token is kept in your data folder (`~/Library/Application Support/tinicut/mcp-token` on macOS). To make a new one
  (for example after sharing your screen with it), delete that file and turn the switch off and on.
- An agent can be misled by text it reads (a web page, a file name). When editing tools arrive, an agent's edits will
  go through the app like yours, so **⌘Z** undoes them.
