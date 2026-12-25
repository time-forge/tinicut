# TiniCut docs

TiniCut is a multi-layer video editor: a desktop app (`tinicut-desktop`) and a command-line renderer (`tinicut-cli`).

**Using TiniCut?** Read the [user guide](user-guide/README.md). **Changing the code?** Start with the
[developer guide](developer-guide/README.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

| Document | Read it to learn |
|---|---|
| [user-guide/](user-guide/README.md) | How to edit videos with TiniCut |
| [developer-guide/](developer-guide/README.md) | Setup, architecture, conventions, secure coding, testing |
| [roadmap.md](roadmap.md) | What is built and what comes next |
| [media-pipeline.md](media-pipeline.md) | How video and audio move: preview, export, thumbnails and waveforms, with the GStreamer pipelines |
| [database.md](database.md) | The project library (SQLite or PostgreSQL): layers, tables, and how a save works |
| [mcp.md](mcp.md) | The MCP server for AI agents: shape, security, tools, adding a tool |
| [ui.md](ui.md) | UI layout, modules, theme and widgets |
| [libraries.md](libraries.md) | Every library and system dependency: what it does here, its version, and where it is used |
| [security.md](security.md) | The security plan: risks and their status |

## The big picture

```mermaid
flowchart LR
    user([User])

    subgraph app["tinicut-desktop (desktop app)"]
        ui["UI<br/>egui / eframe"]
        state["Editor state<br/>Project, undo history"]
        worker["Media worker thread<br/>thumbnails, waveforms"]
    end

    subgraph media["Media engine"]
        ges["GES timeline<br/>layers, clips, effects"]
        gst["GStreamer pipelines<br/>decode, composite, encode"]
        codecs["Codec plugins<br/>FFmpeg (gst-libav), x264,<br/>faac, Apple VideoToolbox"]
    end

    subgraph storage["tinicut-store"]
        svc["StudioService"]
        db[("SQLite (tinicut.db)<br/>or PostgreSQL")]
    end

    files[("Media files<br/>.mp4 .png .wav")]
    out[("Exported .mp4")]

    user <--> ui
    ui <--> state
    state -- "build / apply" --> ges
    ges --> gst
    gst --> codecs
    codecs <--> files
    gst -- "RGBA frames" --> ui
    gst -- render --> out
    state -- "save / open" --> svc
    svc --> db
    worker -- playbin --> gst
    worker -- "thumbs, peaks" --> ui
```

In one sentence: **egui** draws the editor, **GES** (on **GStreamer**) turns the project into video for the preview and
the export, codec plugins (some of them **FFmpeg**) read and write the files, and **SQLite** (or PostgreSQL for a
team, through the shared `libs/`) keeps the projects.
