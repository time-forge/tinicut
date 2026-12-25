# Install and open TiniCut

TiniCut has no packaged release yet: you build it from source. Packages for macOS, Linux and Windows are planned.

## What you need

- **GStreamer** 1.24 or newer, with its plugins. On macOS: `brew install gstreamer`. On Linux, your distribution's
  GStreamer packages (`gstreamer1.0-plugins-good`, `-bad`, `-ugly`, `-libav` and `libges-1.0-0`).
- **Rust**, from [rustup.rs](https://rustup.rs).

## Build and open

```bash
git clone https://github.com/time-forge/tinicut.git && cd tinicut
cargo run --release -p tinicut-desktop
```

The first build takes a few minutes. TiniCut opens on **Home**, the list of your projects.

To try the demo project, generate the sample media (needs `ffmpeg`) and open it:

```bash
./scripts/make-assets.sh
cargo run --release -p tinicut-desktop -- projects/demo.json
```

## Where your projects are kept

In a library file on your computer:

- macOS: `~/Library/Application Support/tinicut/tinicut.db`
- Linux: `~/.local/share/tinicut/tinicut.db`

Your media files stay where they are; projects point to them. If you move or rename a media file, the project cannot
find it any more.

## If something does not work

- **"no element …" or a missing plugin**: install the GStreamer plugin set the message names (often
  `gst-plugins-bad` for rotation, `gst-libav` for some video formats).
- **A video does not play**: check that GStreamer can play it: `gst-play-1.0 /path/to/video.mp4`.
