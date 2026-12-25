# Connect an AI agent

TiniCut can let an AI agent on your computer (Claude Code, Claude Desktop or another MCP client) see the project you
have open, and edit it: split, trim, move, delete and add clips, titles and layers, change volume, opacity and
placement.

## Turn it on

1. Click **Agent** in the top bar and turn the switch on.
2. Copy the command shown and run it in a terminal, for Claude Code:

   ```bash
   claude mcp add --transport http tinicut http://127.0.0.1:4517/mcp --header "Authorization: Bearer <token>"
   ```

   Other clients: add an HTTP MCP server with that URL and the `Authorization` header.
3. Ask the agent about your project, for example "What is on my timeline?" or "Cut the first two seconds of the
   intro and add a title 'Day one' on top".

The address is `127.0.0.1:4517` unless that port is taken; the popup always shows the right one.

## What an agent can do

| Tool | What it does |
|---|---|
| `app_info` | tells which project is open |
| `get_timeline` | reads the open project: format, tracks and clips with their times and ids |
| `split_clip`, `cut_clip` | split a clip, or cut away the part before or after a time |
| `trim_clip_start`, `set_clip_duration` | change where a clip starts or how long it is |
| `move_clip` | move a clip in time or to another track |
| `delete_clip` | delete a clip, optionally closing the gap |
| `extract_audio` | put a video's sound on its own track and mute the video |
| `add_media_clip`, `add_text_clip` | add media from the project's library, or a title |
| `add_layer`, `delete_layer` | add a track on top, or delete one with its clips |
| `set_clip_properties` | volume, opacity, rotation, position and size, or a title's words |

Each edit shows a notice ("Agent: split") and is one step of undo: **⌘Z** takes it back. An agent cannot edit while
you are dragging a clip, and it can only add files you imported into the project yourself. It cannot export or
save files.

## Safety

- Only programs on **this computer** can connect, and only with the token. Web pages cannot reach it.
- It is **off** until you turn it on, and stops when you turn it off or quit TiniCut.
- The token is kept in your data folder (`~/Library/Application Support/tinicut/mcp-token` on macOS). To make a new one
  (for example after sharing your screen with it), delete that file and turn the switch off and on.
- An agent can be misled by text it reads (a web page, a file name). Its edits go through the app like yours, so
  you see each one and **⌘Z** undoes it. Turn the switch off when you do not want an agent to edit.
