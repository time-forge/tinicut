# Connect an AI agent

TiniCut can let an AI agent on your computer (Claude Code, Claude Desktop or another MCP client) see the project you
have open, and edit it: split, trim, move, delete and add clips, titles and layers, change volume, opacity and
placement.

## Turn it on

1. Click **Agent** in the top bar (on Home or in the editor) and turn the switch on. The same switch is under
   **Settings** on Home. Turn it on before you ask the agent to list, open or create projects.
2. Copy the command shown and run it in a terminal, for Claude Code:

   ```bash
   claude mcp add --transport http tinicut http://127.0.0.1:4517/mcp --header "Authorization: Bearer <token>"
   ```

   Other clients: add an HTTP MCP server with that URL and the `Authorization` header.
3. Ask the agent about your project, for example "What is on my timeline?", "Cut the first two seconds of the
   intro and add a title 'Day one' on top", or "Make a new vertical project, import the videos and songs in
   ~/renders, put them one after another with the music under them, and export it". You do not need to know file
   formats or commands: TiniCut tells the agent how to make and import media, for example "Make a 30 second intro
   video about n8n with a voice-over, subtitles, a wood knock at each scene change and soft music, then export it".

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
| `add_media_clip`, `add_text_clip` | add media from the project's library, or a title (size, position, colour) |
| `add_subtitles` | add subtitles from a list of lines or an SRT file, near the bottom of the frame, on their own track |
| `add_layer`, `delete_layer` | add a track on top, or delete one with its clips |
| `set_clip_properties` | volume, opacity, rotation, position and size; a title's words, size, position and colour |
| `list_projects`, `open_project`, `create_project` | see your projects, open one (the open one is saved first), or start a new one |
| `import_media` | add files to the project's media: **TiniCut asks you first** and lists the files |
| `export_video`, `export_status` | export to MP4 at a size and quality the agent suggests (720p to 4K, standard or high; you can change them): **you choose where to save it**; the agent can follow the progress |

Each edit shows a notice ("Agent: split") and is one step of undo: **⌘Z** takes it back. An agent cannot edit while
you are dragging a clip. It places only files that are in the project's media, and it adds new files there only
after you click **Add files**. It never chooses where an export goes: you pick the file in the save dialog, or click
**Cancel**.

## Safety

- Only programs on **this computer** can connect, and only with the token. Web pages cannot reach it.
- It is **off** until you turn it on, and stops when you turn it off or quit TiniCut.
- The token is kept in your data folder (`~/Library/Application Support/tinicut/mcp-token` on macOS). To make a new one
  (for example after sharing your screen with it), delete that file and turn the switch off and on.
- An agent can be misled by text it reads (a web page, a file name). Its edits go through the app like yours, so
  you see each one and **⌘Z** undoes it. Turn the switch off when you do not want an agent to edit.
