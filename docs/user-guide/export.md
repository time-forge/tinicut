# Export

Click **Export** (top right) and pick a **resolution**, then click **Export…** and choose where to save the video.
TiniCut renders an **MP4** (H.264 video, AAC sound) at the project's frame rate.

| Resolution | 16:9 project | 9:16 project |
|---|---|---|
| Project size | the project's own size | the project's own size |
| HD 720p | 1280 × 720 | 720 × 1280 |
| Full HD 1080p | 1920 × 1080 | 1080 × 1920 |
| 2K 1440p | 2560 × 1440 | 1440 × 2560 |
| 4K 2160p | 3840 × 2160 | 2160 × 3840 |

The name counts the short side, so the video keeps the project's shape. TiniCut renders at that size directly:
titles, positions and sizes scale with it, so a 4K export of a 720p project has sharp text. Media smaller than the
export (a 720p clip in a 4K export) is enlarged and looks as sharp as its source. Bigger sizes take longer to render
(4K takes several times as long as 720p). The project itself keeps its size.

**Quality** sets how much data the video gets (its bitrate): more data keeps fast or detailed scenes sharp, and makes
a bigger file. The bitrate follows the resolution by itself; the dialog shows it with the file size to expect.

| Quality | Use it for | 1080p at 30 fps | 4K at 30 fps |
|---|---|---|---|
| Standard | sharing, the web | 12 Mbit/s (about 90 MB a minute) | 48 Mbit/s |
| High | editing further, keeping | 18 Mbit/s | 72 Mbit/s |

Above 30 fps the video gets half as much again.

The export runs in the background with a progress bar, so you can keep looking around; **Cancel** stops it. When it is
done, TiniCut tells you where the file is. Past exports are listed in the inspector (**Exports**) when nothing is
selected.

If an export fails, the message names the clip or file that caused it; often a media file was moved or a GStreamer
plugin is missing ([Install](install.md#if-something-does-not-work)).
