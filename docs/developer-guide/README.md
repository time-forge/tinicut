# TiniCut developer guide

For people who change the code of TiniCut. To use TiniCut, read the [user guide](../user-guide/README.md); to report a
problem or send a change, start with [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Start here

1. [Setup](setup.md): requirements, sample media, run the apps and the tests
2. [Architecture](architecture.md): the crates, what may depend on what, how an edit flows, threads
3. [Conventions](conventions.md): how model, engine, store, MCP and UI code is written
4. [Secure coding](secure-coding.md): handling values that come from outside (project files, agents, paths)
5. [Testing](testing.md): run the tests, write new ones

## How the parts work

| Topic | Document |
|---|---|
| Media pipelines: preview, export, thumbnails, waveforms | [media-pipeline.md](../media-pipeline.md) |
| Project library: layers, tables, how a save works | [database.md](../database.md) |
| MCP server for AI agents | [mcp.md](../mcp.md) |
| UI layout, components and theme | [ui.md](../ui.md) |
| Every library and system dependency | [libraries.md](../libraries.md) |
| Security plan | [security.md](../security.md) |
| What is built and what comes next | [roadmap.md](../roadmap.md) |
