# Setup

## Requirements

- **Rust** stable (edition 2024): install with [rustup](https://rustup.rs).
- **GStreamer 1.24 or newer** with GES and the good, bad, ugly and libav plugin sets.
- **ffmpeg** (only to generate the sample media).
- Optional: **Docker**, to run the store tests on PostgreSQL; **cargo-deny**, to check licenses and advisories.

### macOS

```bash
brew install gstreamer ffmpeg
```

The Homebrew formula bundles the core, GES and all plugin sets.

### Linux (Debian / Ubuntu)

```bash
sudo apt install libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libges-1.0-dev \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav \
  gstreamer1.0-tools ffmpeg pkg-config
```

### Windows

Not tested yet. Install the MSVC runtime *and* development packages from
[gstreamer.freedesktop.org](https://gstreamer.freedesktop.org/download/) and set `PKG_CONFIG_PATH` to its
`lib/pkgconfig`.

Check that an element exists with `gst-inspect-1.0 <element>` (for example `gst-inspect-1.0 rotate`).

## Sample media

```bash
./scripts/make-assets.sh     # writes assets/clip1.mp4, clip2.mp4, logo.png, music.wav
```

The demo project and the GStreamer tests use them. Tests that need them are skipped (with a message) when they are
missing.

## Run

```bash
cargo run --release -p tinicut-desktop                        # opens on the project list
cargo run --release -p tinicut-desktop -- projects/demo.json  # imports and opens the demo
cargo run --release -p tinicut-cli -- projects/demo.json      # renders out/demo.mp4 without the UI
TINICUT_DB=/tmp/try.db cargo run -p tinicut-desktop           # on a scratch library
```

With `make` (macOS, Linux), the same commands are shorter; `make` alone lists them all:

```bash
make dev                                      # debug build: quick to compile, slower playback
make dev PROJECT=projects/demo.json           # opens a project file
make dev DB=/tmp/try.db                       # on a scratch library
make run                                      # release build
make render PROJECT=projects/demo.json        # MP4 without the UI
make check                                    # format, clippy, tests and cargo deny, as CI runs them
```

Each target is one cargo command (see the `Makefile`), so on Windows run the cargo line directly.

| Variable | Default | Meaning |
|---|---|---|
| `TINICUT_DB` | `<data dir>/tinicut/tinicut.db` | SQLite file of the project library |
| `TINICUT_MCP_TOKEN_FILE` | `<data dir>/tinicut/mcp-token` | where the MCP token is kept |
| `TEST_POSTGRES_URL` | unset | run the database tests on PostgreSQL too |

`<data dir>` is `~/Library/Application Support` on macOS, `~/.local/share` on Linux.

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check             # cargo install --locked cargo-deny
```

More in [Testing](testing.md).

## Editor

Any editor with rust-analyzer. The workspace sets `unsafe_code = "forbid"` and clippy's default lints as warnings;
CI treats warnings as errors.

## Coding agents

The repository has instructions for AI coding agents: `AGENTS.md` (read by most agents), `CLAUDE.md` and `.claude/`
(Claude Code: topic rules that load by path, a `verify-change` skill, a `convention-reviewer` subagent, and settings that
stop agents from committing). They state the same rules as this guide in more detail. If you use Claude Code, install
the `superpowers` plugin once per clone (`/plugin install superpowers@claude-plugins-official`); the committed settings
turn it on.

When you change a rule here, change it in the agent files too (and the other way round).
