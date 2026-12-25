# Security plan

What could hurt TiniCut users, and what is done about it. One item per risk, with its status. A change that works on an
item updates its line here in the same change. Report a problem privately: [SECURITY.md](../SECURITY.md).

Status: ✅ done · 🔄 in progress · ⏳ open · ➖ accepted (with the reason)

## Threat model in short

TiniCut runs on the user's computer with their rights. Attackers can reach it through **files the user opens**
(project files, media), through **text an AI agent reads** and then acts on (prompt injection), through **other
programs on the same machine**, and through **web pages** open in the user's browser. Nothing in TiniCut listens on the
network.

## Items

| Id | Risk | Status | Notes |
|---|---|---|---|
| SEC-01 | **Effect descriptions in project files** are parsed as GStreamer bin descriptions (`ges::Effect::new`). A shared project could name elements that write files or open network connections. | ✅ | 2026-12-25: allow-list of elements and properties, plain values only, at most 4 elements (`tinicut_engine::effects`), checked at the start of `timeline::build` / `apply` for every path in. Tests: `filesink`, `multifilesink`, `souphttpsrc`, `tcpclientsink`, `tee`, element references, quotes, caps, unknown properties; the build refuses before GES runs; every effect the inspector offers passes. |
| SEC-02 | **MCP server reachable by web pages** (DNS rebinding, CSRF from a browser). | ✅ | Loopback bind, loopback `Host` only, any `Origin` refused, bearer token; tests in `tinicut-mcp`. |
| SEC-03 | **MCP server reachable by other local programs.** | ✅ | Off by default; bearer token in a file under the user's data folder. Token comparison is a plain string compare: ➖ accepted for loopback (timing is not measurable enough to matter here); revisit if the server ever listens beyond loopback. |
| SEC-04 | **Token file permissions**: on a shared computer, another account could read `mcp-token`. | ✅ | 2026-12-25: created with mode `0600` (no moment where it is readable by others); an existing file is set back to `0600` when it is read. Windows: the profile folder is private by default. Test: `the_token_file_is_private_to_the_user`. |
| SEC-05 | **Agents writing files**: MCP tools (export, save) could write anywhere if they took a path. | ✅ | 2026-12-25: `export_video` takes only a suggested file name (folders and odd characters dropped); the user picks the folder and file in the save dialog, or cancels. No tool takes a path to write to. `import_media` (reading new files) asks the user first and accepts only absolute paths to existing video, image and audio files. |
| SEC-06 | **Agent edits the user did not want** (prompt injection through clip names or titles). | ✅ | 2026-12-25: every agent edit is an `EditCommand` applied on the UI loop: validated by the model (all or nothing), one undo step, a notice "Agent: ..." the user sees; no edit while the user drags; agents may add only media already in the project's library, so they cannot pull other files of the user's into a video. The Agent switch (off by default) turns it all off. |
| SEC-07 | **Hostile numbers in project files** (huge sizes, negative or `NaN` times) crash or exhaust memory. | ✅ | 2026-12-25: `Project::validate` refuses values past the model's `MAX_*` limits (frame 7680 px, 120 fps, 24 h, placement, opacity, volume, rotation, text and font length, font size 6–300, 256 layers, 10 000 clips, 16 effects) and `NaN`; it runs on load and in the engine before every build or update. Before, a `NaN` start passed. |
| SEC-08 | **Media decoders** (GStreamer plugins, FFmpeg via gst-libav) parse untrusted files. | ➖ | Accepted: we use the system's GStreamer; users keep it updated. Packaged builds must ship current plugin versions. |
| SEC-09 | **Database password** of a team's PostgreSQL ending up in logs or files. | ⏳ | When the database URL setting is built: read it from the environment or the OS keychain; never log it. |
| SEC-10 | **Vulnerable or wrongly licensed dependencies.** | ✅ | `cargo deny check` (advisories, licenses, sources; `deny.toml`) in CI; Dependabot for Cargo and GitHub Actions. One ignored advisory: `chrono` is unmaintained (RUSTSEC-2026-0543), ➖ accepted because SeaORM depends on it; revisit when SeaORM moves off it. |
