# Media pipeline

All media work runs on GStreamer. The editor's `Project` (JSON-friendly Rust structs) becomes a **GES timeline**. One
kind of pipeline plays that timeline for the preview, another renders it to MP4. Separate plain GStreamer pipelines
analyse files in the background.

## From project to GES timeline

[timeline.rs](../crates/tinicut-engine/src/timeline.rs) maps the project onto GES objects:

```mermaid
flowchart LR
    subgraph project["Project (our structs)"]
        out["output<br/>width, height, fps"]
        l0["layers[0] main video"]
        l1["layers[1] sticker"]
        lN["layers[n] titles"]
    end

    subgraph ges["GES timeline"]
        caps["restriction caps<br/>(output size, fps)"]
        g0["GES layer, priority n<br/>(drawn at the bottom)"]
        g1["GES layer, priority n-1"]
        gN["GES layer, priority 0<br/>(drawn on top)"]
    end

    out --> caps
    l0 --> g0
    l1 --> g1
    lN --> gN
```

| Project | GES |
|---|---|
| Video / image / audio clip | `UriClip` (from a `UriClipAsset`) |
| Text clip | `TitleClip` with a transparent background |
| `rect`, `alpha`, `volume` | child properties `posx`, `posy`, `width`, `height`, `alpha`, `volume` |
| `rotation` (degrees, clockwise) | An `Effect` that pads the picture to its diagonal with transparent borders (`videobox`) and turns it (`rotate`, angle as a child property); `posx`/`width`… cover the padded square |
| Effects (`"videobalance saturation=0"`) | `Effect` from a bin description, added to the clip |
| Layer `auto_transition` | Crossfade where two clips on the layer overlap |
| Hidden layer | Alpha 0 on its clips (turning the video track off crashes GES 1.28) |
| Muted layer | Audio track turned off for that layer |

Layer priority is reversed: in GES the **lowest** priority is drawn on top, while the project lists the background
first. GES does not allow one clip to fully cover another on the same layer; `Project::validate` checks this before
building.

**Live edits:** when an edit keeps the structure (same layers, clips, files and effects, and whether each picture is
rotated), `timeline::apply` updates times and properties on the existing GES objects and calls `commit()`. Adding or
removing clips, layers, effects or a rotation rebuilds the timeline.

While paused, each edit then needs a flushing seek, which decodes the current frame again from the last keyframe
(~160 ms for the demo clips). A drag edits every UI frame, and each seek cancels the one before it, so `Preview`
sends one edit at a time: edits that arrive while one is on its way are dropped except the newest, which goes out as
soon as the sink has delivered a frame (or after 500 ms).

## Effects

A clip's `effects` are GStreamer descriptions, but project files come from anywhere and GStreamer's parser accepts any
element: an effect could name a `filesink` that overwrites a file. So `tinicut_engine::effects::check` allows only these
elements and properties, with plain values (words and numbers, no quotes or parser syntax), at most 4 elements chained
with `!`:

| Element | Properties |
|---|---|
| `videobalance` | `brightness`, `contrast`, `saturation`, `hue` |
| `coloreffects` | `preset` |
| `videoflip` | `method`, `video-direction` |
| `agingtv` | `scratch-lines`, `color-aging`, `dusts`, `pits` |
| `gaussianblur` | `sigma` |
| `videoconvert` | — |
| `audioecho` | `delay`, `intensity`, `feedback`, `max-delay` |
| `audioamplify` | `amplification` |
| `audiopanorama` | `panorama` |
| `audioconvert` | — |

The check runs, with `Project::validate` (limits on every number and count), at the start of `timeline::build` and
`timeline::apply`, so it covers projects from files, from the library and from agents. A project that fails does not
reach GES; the app shows the reason. To offer a new effect, add its element and properties to `ALLOWED` in
`crates/tinicut-engine/src/effects.rs`.

## Preview

[preview.rs](../apps/tinicut-desktop/src/preview.rs)

```mermaid
flowchart LR
    tl["GES timeline"] --> pipe["ges::Pipeline<br/>(preview mode)"]
    pipe --> vbin
    pipe --> asink["audio sink<br/>(system output, also the clock)"]

    subgraph vbin["video-sink bin"]
        direction LR
        conv["videoconvert"] --> scale["videoscale"] --> app["appsink<br/>RGBA, max 960 px"]
    end

    app -- "frame callback" --> slot["FrameSlot<br/>(latest frame)"]
    slot --> tex["egui texture"] --> screen(["Player panel"])
```

- Play, pause and seek are pipeline state changes and `FLUSH | ACCURATE` seeks.
- The appsink keeps only the latest frame; the UI uploads it into a texture on the next repaint.
- The audio sink is the pipeline clock. If the system audio output hangs, playback does not advance.

## Export

[render.rs](../crates/tinicut-engine/src/render.rs), started from [export.rs](../apps/tinicut-desktop/src/export.rs) on a worker thread
(GES objects stay on the thread that created them, so the worker builds its own timeline).

```mermaid
flowchart LR
    tl["GES timeline<br/>(built on the worker)"] --> pipe["ges::Pipeline<br/>mode RENDER"]
    pipe --> enc

    subgraph enc["encodebin (from the MP4 profile)"]
        direction TB
        v["H.264 high<br/>x264enc or vtenc_h264"]
        a["AAC<br/>faac"]
        mux["mp4mux (ISO MP4)"]
        v --> mux
        a --> mux
    end

    mux --> file[("output.mp4")]
    pipe -. "position / duration" .-> progress["progress bar<br/>(per mille)"]
    cancel["Cancel button"] -. "AtomicBool" .-> pipe
```

The export renders at the size the user picked: the worker gets the project scaled with `Project::scaled_to`, so
titles and placements are drawn at that size, not enlarged afterwards.

**Bitrate.** The video bitrate comes from `Quality::video_kbps` (pixels, frame rate and quality; 12 Mbit/s for 1080p
at standard quality). Which H.264 encoder `encodebin` picks depends on the machine, so the MP4 profile sets the bitrate
for each one through `element-properties`: `x264enc` and `vtenc_h264` in kbit/s, `openh264enc` in bit/s. VideoToolbox
(`vtenc_h264`) ignores `bitrate` in its default average mode and follows `quality` instead, so it also gets
`rate-control=cbr`. Without these settings, x264 uses a fixed 2 Mbit/s and VideoToolbox about 2 Mbit/s at 720p,
whatever the size.

When the export ends, its outcome (done, failed, cancelled) is written to the `exports` table ([database.md](database.md)).

## Background media analysis

[media.rs](../apps/tinicut-desktop/src/media.rs) runs one worker thread. Each new file is analysed once, and the results are
cached.

```mermaid
sequenceDiagram
    participant UI as UI thread
    participant Cache as MediaCache
    participant W as media-worker
    participant G as GStreamer

    UI->>Cache: request(path, kind)
    Cache->>W: job (path, kind)
    W->>G: playbin (video only) + appsink RGBA, 90 px high
    G-->>W: up to 48 frames (key-unit seeks), duration, source size
    W->>G: playbin (audio only) + appsink F32 mono 8 kHz
    G-->>W: samples, reduced to 100 peaks per second
    W->>Cache: Ready(MediaInfo)
    W-->>UI: request_repaint()
    UI->>Cache: thumbs() / peaks() / duration() / size()
```

| Result | Shown as | Also saved |
|---|---|---|
| Thumbnails | Tiles on timeline clips, library cards, project covers | |
| Peaks | Waveforms on audio clips and under video clips | |
| Duration, source size | Clip length limits, inspector transform | `media.duration_ms`, `width`, `height` in SQLite |
