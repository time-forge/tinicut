//! Project file model (JSON). Times are in seconds.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

mod edit;
mod id;
mod resolution;
mod subtitles;

pub use edit::{Applied, ClipProps, EditCommand, EditError, apply};
pub use id::{CLIP_PREFIX, Id, LAYER_PREFIX};
pub use resolution::{MIN_VIDEO_KBPS, Quality, Resolution};
pub use subtitles::{
    DEFAULT_SUBTITLE_SIZE, DEFAULT_SUBTITLE_Y, SUBTITLE_FONT, SUBTITLE_LAYER, Subtitle, parse_color, parse_srt,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub output: Output,
    /// `layers[0]` is the background; later layers are drawn on top.
    pub layers: Vec<Layer>,
    /// Imported media (the library panel), whether used on the timeline or not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library: Vec<PathBuf>,
    /// The number the next generated id gets, so ids of deleted clips are never handed out again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_id: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub path: PathBuf,
    pub width: i32,
    pub height: i32,
    #[serde(default = "default_fps")]
    pub fps: i32,
}

fn default_fps() -> i32 {
    30
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Stable name for commands ([`Id`]); filled in by [`Project::ensure_ids`].
    #[serde(default, skip_serializing_if = "Id::is_empty")]
    pub id: Id,
    #[serde(default)]
    pub name: String,
    /// Overlapping clips on the same layer get an automatic crossfade.
    #[serde(default)]
    pub auto_transition: bool,
    /// Video of this layer is not rendered.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Audio of this layer is not rendered.
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
    pub clips: Vec<Clip>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Video,
    Image,
    Audio,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Clip {
    /// Video file (its audio track is used too, unless muted).
    Video(MediaClip),
    /// Still image shown for `duration`.
    Image(MediaClip),
    /// Audio-only file.
    Audio(MediaClip),
    /// Full-frame text with a transparent background.
    Text(TextClip),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaClip {
    /// Stable name for commands ([`Id`]); filled in by [`Project::ensure_ids`].
    #[serde(default, skip_serializing_if = "Id::is_empty")]
    pub id: Id,
    pub path: PathBuf,
    pub start: f64,
    pub duration: f64,
    /// Offset into the source media.
    #[serde(default)]
    pub inpoint: f64,
    /// Position and size on the output frame (pixels). Defaults to the source's own placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<Rect>,
    /// Rotation around the picture's center in degrees, clockwise. Video and images only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// 0.0..=1.0
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
    /// 0.0 mutes the clip, 1.0 keeps the original level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    /// GStreamer effect bin descriptions, e.g. `"videobalance saturation=0"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextClip {
    /// Stable name for commands ([`Id`]); filled in by [`Project::ensure_ids`].
    #[serde(default, skip_serializing_if = "Id::is_empty")]
    pub id: Id,
    pub text: String,
    pub start: f64,
    pub duration: f64,
    #[serde(default = "default_font")]
    pub font: String,
    /// ARGB, e.g. `0xFFFFFFFF` for white.
    #[serde(default = "default_color")]
    pub color: u32,
    /// Relative position, 0.0..=1.0.
    #[serde(default = "default_pos")]
    pub x: f64,
    #[serde(default = "default_pos")]
    pub y: f64,
}

pub fn default_font() -> String {
    "Sans Bold 40".into()
}

pub fn default_color() -> u32 {
    0xFFFF_FFFF
}

fn default_pos() -> f64 {
    0.5
}

impl Default for Project {
    fn default() -> Self {
        Self {
            output: Output {
                path: "out.mp4".into(),
                width: 1280,
                height: 720,
                fps: 30,
            },
            layers: Vec::new(),
            library: Vec::new(),
            next_id: 0,
        }
    }
}

impl MediaClip {
    pub fn new(path: PathBuf, start: f64, duration: f64) -> Self {
        Self {
            id: Id::default(),
            path,
            start,
            duration,
            inpoint: 0.0,
            rect: None,
            rotation: None,
            alpha: None,
            volume: None,
            effects: Vec::new(),
        }
    }
}

impl TextClip {
    /// The size at the end of the font description (`"Sans Bold 40"` -> 40), or [`DEFAULT_FONT_SIZE`].
    pub fn font_size(&self) -> f64 {
        Self::split_font(&self.font).1.unwrap_or(DEFAULT_FONT_SIZE)
    }

    /// The font without its size (`"Sans Bold 40"` -> `"Sans Bold"`).
    pub fn font_family(&self) -> &str {
        Self::split_font(&self.font).0
    }

    /// Sets the size in the font description, to a tenth of a point and within the font size limits. `NaN` changes
    /// nothing.
    pub fn set_font_size(&mut self, size: f64) {
        if size.is_nan() {
            return;
        }
        let size = (size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) * 10.0).round() / 10.0;
        self.font = format!("{} {size}", self.font_family().trim());
    }

    fn split_font(font: &str) -> (&str, Option<f64>) {
        match font.rsplit_once(' ') {
            Some((family, size)) => match size.parse::<f64>() {
                Ok(n) if n.is_finite() => (family, Some(n)),
                _ => (font, None),
            },
            None => (font, None),
        }
    }

    pub fn new(text: impl Into<String>, start: f64, duration: f64) -> Self {
        Self {
            id: Id::default(),
            text: text.into(),
            start,
            duration,
            font: default_font(),
            color: default_color(),
            x: 0.5,
            y: 0.5,
        }
    }
}

impl Project {
    /// Loads a project and resolves media paths relative to the project file.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path).with_context(|| format!("reading project {}", path.display()))?;
        let mut project: Project = serde_json::from_str(&raw).context("parsing project JSON")?;
        let base = path.parent().unwrap_or(Path::new("."));
        // Absolute and without `..`, so one file always has one path (the store keys media by it).
        let base = std::path::absolute(base).unwrap_or_else(|_| base.to_owned());
        project.resolve_paths(&base);
        // Older projects have no library: list what the timeline uses.
        let used: Vec<PathBuf> = project.media_paths().cloned().collect();
        used.into_iter().for_each(|p| project.add_to_library(p));
        project.ensure_ids();
        project.validate()?;
        Ok(project)
    }

    /// Saves with absolute paths, so the file can be moved around.
    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
    }

    /// Makes every path absolute (relative ones are relative to `base`) and lexically normal.
    fn resolve_paths(&mut self, base: &Path) {
        let fix = |p: &mut PathBuf| *p = normalize(&base.join(&*p));
        fix(&mut self.output.path);
        self.library.iter_mut().for_each(fix);
        for layer in &mut self.layers {
            for clip in &mut layer.clips {
                if let Some(media) = clip.media_mut() {
                    fix(&mut media.path);
                }
            }
        }
    }

    /// Checks the GES rules and the limits (`MAX_*`). Called on load and before every preview or export, so a project
    /// from anywhere cannot hand GES values that break it.
    pub fn validate(&self) -> Result<()> {
        let out = &self.output;
        if !(1..=MAX_FRAME).contains(&out.width) || !(1..=MAX_FRAME).contains(&out.height) {
            bail!("output size must be between 1 and {MAX_FRAME} pixels on each side");
        }
        if !(1..=MAX_FPS).contains(&out.fps) {
            bail!("output frame rate must be between 1 and {MAX_FPS}");
        }
        if self.layers.len() > MAX_LAYERS {
            bail!("a project has at most {MAX_LAYERS} layers");
        }
        if self.layers.iter().map(|l| l.clips.len()).sum::<usize>() > MAX_CLIPS {
            bail!("a project has at most {MAX_CLIPS} clips");
        }
        for (i, layer) in self.layers.iter().enumerate() {
            let mut spans: Vec<(f64, f64)> = Vec::new();
            for clip in &layer.clips {
                let (start, duration) = clip.span();
                // Written so `NaN` fails too.
                if !(start >= 0.0 && duration > 0.0 && start + duration <= MAX_SECONDS) {
                    bail!(
                        "layer {}: clip start must be >= 0, duration > 0, and the clip must end within {} hours",
                        i + 1,
                        MAX_SECONDS / 3600.0
                    );
                }
                clip.check_limits().with_context(|| format!("layer {}", i + 1))?;
                spans.push((start, start + duration));
            }
            // GES rule: clips on one layer may only overlap partially, and only
            // to form a transition. Stack clips that play together on separate layers.
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            for pair in spans.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if b.0 < a.1 - 1e-6 {
                    if !layer.auto_transition {
                        bail!(
                            "layer {}: clips overlap at {:.2}s; enable auto transition or use another layer",
                            i + 1,
                            b.0
                        );
                    }
                    if b.1 <= a.1 || b.0 == a.0 {
                        bail!(
                            "layer {}: a clip fully covers another at {:.2}s; use another layer",
                            i + 1,
                            b.0
                        );
                    }
                }
            }
        }
        Ok(())
    }

    /// End of the last clip, in seconds.
    pub fn duration(&self) -> f64 {
        self.layers
            .iter()
            .flat_map(|l| &l.clips)
            .map(|c| {
                let (s, d) = c.span();
                s + d
            })
            .fold(0.0, f64::max)
    }

    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(|l| l.clips.is_empty())
    }

    /// Media files used on the timeline (with repeats).
    pub fn media_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.layers
            .iter()
            .flat_map(|l| &l.clips)
            .filter_map(|c| c.media())
            .map(|m| &m.path)
    }

    /// Adds a file to the library unless it is already there.
    pub fn add_to_library(&mut self, path: PathBuf) {
        if !self.library.contains(&path) {
            self.library.push(path);
        }
    }

    /// Whether any clip on the timeline uses this file.
    /// Whether `path` (in any spelling: `a/./b`) is in the project's library.
    pub fn is_imported(&self, path: &Path) -> bool {
        let path = normalize(path);
        self.library.iter().any(|p| normalize(p) == path)
    }

    pub fn is_used(&self, path: &Path) -> bool {
        self.media_paths().any(|p| p == path)
    }
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Id::default(),
            name: name.into(),
            auto_transition: false,
            hidden: false,
            muted: false,
            clips: Vec::new(),
        }
    }

    /// True when no clip on this layer overlaps `[start, end)`.
    pub fn is_free(&self, start: f64, end: f64) -> bool {
        self.clips.iter().all(|c| {
            let (s, d) = c.span();
            end <= s + 1e-6 || start >= s + d - 1e-6
        })
    }

    /// End of the last clip on this layer, in seconds.
    pub fn end(&self) -> f64 {
        self.clips
            .iter()
            .map(|c| {
                let (s, d) = c.span();
                s + d
            })
            .fold(0.0, f64::max)
    }
}

impl Clip {
    pub fn kind(&self) -> ClipKind {
        match self {
            Clip::Video(_) => ClipKind::Video,
            Clip::Image(_) => ClipKind::Image,
            Clip::Audio(_) => ClipKind::Audio,
            Clip::Text(_) => ClipKind::Text,
        }
    }

    pub fn media(&self) -> Option<&MediaClip> {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => Some(m),
            Clip::Text(_) => None,
        }
    }

    pub fn media_mut(&mut self) -> Option<&mut MediaClip> {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => Some(m),
            Clip::Text(_) => None,
        }
    }

    pub fn id(&self) -> &Id {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => &m.id,
            Clip::Text(t) => &t.id,
        }
    }

    pub fn id_mut(&mut self) -> &mut Id {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => &mut m.id,
            Clip::Text(t) => &mut t.id,
        }
    }

    pub fn span(&self) -> (f64, f64) {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => (m.start, m.duration),
            Clip::Text(t) => (t.start, t.duration),
        }
    }

    /// The `MAX_*` limits of one clip's own values (times are checked by `Project::validate`).
    fn check_limits(&self) -> Result<()> {
        fn within(v: f64, min: f64, max: f64) -> bool {
            v >= min && v <= max // false for NaN
        }
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => {
                if !within(m.inpoint, 0.0, MAX_SECONDS) {
                    bail!("clip in-point must be between 0 and {} hours", MAX_SECONDS / 3600.0);
                }
                if let Some(r) = m.rect {
                    let pos = -MAX_RECT..=MAX_RECT;
                    let size = 0..=MAX_RECT;
                    if !pos.contains(&r.x)
                        || !pos.contains(&r.y)
                        || !size.contains(&r.width)
                        || !size.contains(&r.height)
                    {
                        bail!("clip placement must be within {MAX_RECT} pixels");
                    }
                }
                if m.alpha.is_some_and(|a| !within(a, 0.0, 1.0)) {
                    bail!("clip opacity must be between 0 and 1");
                }
                if m.volume.is_some_and(|v| !within(v, 0.0, MAX_VOLUME)) {
                    bail!("clip volume must be between 0 and {MAX_VOLUME}");
                }
                if m.rotation.is_some_and(|d| !within(d, -360.0, 360.0)) {
                    bail!("clip rotation must be between -360 and 360 degrees");
                }
                if m.effects.len() > MAX_EFFECTS {
                    bail!("a clip has at most {MAX_EFFECTS} effects");
                }
                if m.effects.iter().any(|e| e.chars().count() > MAX_EFFECT_LEN) {
                    bail!("an effect description has at most {MAX_EFFECT_LEN} characters");
                }
            }
            Clip::Text(t) => {
                if t.text.chars().count() > MAX_TEXT {
                    bail!("a text clip has at most {MAX_TEXT} characters");
                }
                if t.font.chars().count() > MAX_FONT {
                    bail!("a font description has at most {MAX_FONT} characters");
                }
                if !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&t.font_size()) {
                    bail!("font size must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE}");
                }
                if !within(t.x, -1.0, 2.0) || !within(t.y, -1.0, 2.0) {
                    bail!("text position must be between -1 and 2 (0 and 1 are the frame edges)");
                }
            }
        }
        Ok(())
    }

    pub fn set_start(&mut self, start: f64) {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => m.start = start,
            Clip::Text(t) => t.start = start,
        }
    }

    pub fn set_duration(&mut self, duration: f64) {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => m.duration = duration,
            Clip::Text(t) => t.duration = duration,
        }
    }

    /// Display label: file name or text.
    pub fn label(&self) -> String {
        match self {
            Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => m
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Clip::Text(t) => format!("T  {}", t.text),
        }
    }

    /// Seconds of media before the clip's in-point that a left trim can bring back
    /// (`None`: no limit, for images and text).
    fn head_room(&self) -> Option<f64> {
        match self {
            Clip::Video(m) | Clip::Audio(m) => Some(m.inpoint),
            Clip::Image(_) | Clip::Text(_) => None,
        }
    }

    /// Moves the clip's start to `new_start` and keeps its end, as dragging the
    /// left edge does: the media in-point moves with it, so the same moment of
    /// the media stays at the same place on the timeline. Clamped so the clip
    /// keeps at least `MIN_CLIP` and does not start before its media (or 0).
    /// Returns the start it got.
    pub fn trim_start(&mut self, new_start: f64) -> f64 {
        let (start, duration) = self.span();
        let end = start + duration;
        let earliest = match self.head_room() {
            Some(room) => (start - room).max(0.0),
            None => 0.0,
        };
        let new_start = new_start.clamp(earliest, end - MIN_CLIP);
        let delta = new_start - start;
        self.set_start(new_start);
        self.set_duration(end - new_start);
        if let Clip::Video(m) | Clip::Audio(m) = self {
            m.inpoint = (m.inpoint + delta).max(0.0);
        }
        new_start
    }

    /// Splits the clip at absolute time `at`; `self` keeps the left part.
    /// Returns `None` when `at` is not strictly inside the clip.
    pub fn split(&mut self, at: f64) -> Option<Clip> {
        let (start, duration) = self.span();
        let offset = at - start;
        if offset <= 0.01 || offset >= duration - 0.01 {
            return None;
        }
        let mut right = self.clone();
        *right.id_mut() = Id::default(); // a new clip: `Project::ensure_ids` names it
        self.set_duration(offset);
        right.set_start(at);
        right.set_duration(duration - offset);
        if let Clip::Video(m) | Clip::Audio(m) = &mut right {
            m.inpoint += offset;
        }
        Some(right)
    }
}

/// Shortest clip an edit leaves, in seconds.
pub const MIN_CLIP: f64 = 0.1;

// Limits `Project::validate` enforces. Project files come from anywhere, so a value past these is refused before it
// reaches GES (huge frames exhaust memory, `NaN` breaks every comparison).

/// Longest output side in pixels (8K).
pub const MAX_FRAME: i32 = 7680;
/// Highest frame rate.
pub const MAX_FPS: i32 = 120;
/// Largest picture placement, in pixels: a picture may be scaled past the frame and moved off it.
pub const MAX_RECT: i32 = 8 * MAX_FRAME;
/// Longest time anywhere in a project (start, end, in-point), in seconds: 24 hours.
pub const MAX_SECONDS: f64 = 24.0 * 3600.0;
/// Loudest volume (1.0 = original level).
pub const MAX_VOLUME: f64 = 10.0;
/// Characters in a text clip.
pub const MAX_TEXT: usize = 10_000;
/// Characters in a font description.
pub const MAX_FONT: usize = 200;
/// Font sizes (points; the text overlay scales them with the frame width, 640 px = as given).
pub const MIN_FONT_SIZE: f64 = 6.0;
pub const MAX_FONT_SIZE: f64 = 300.0;
/// The size of a font description without one.
pub const DEFAULT_FONT_SIZE: f64 = 40.0;
pub const MAX_LAYERS: usize = 256;
pub const MAX_CLIPS: usize = 10_000;
pub const MAX_EFFECTS: usize = 16;
/// Characters in one effect description.
pub const MAX_EFFECT_LEN: usize = 256;

/// What a cut at the playhead keeps of a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keep {
    /// Delete what is left of the playhead (the Q key).
    Right,
    /// Delete what is right of the playhead (the W key).
    Left,
}

impl Layer {
    /// Cuts clip `index` at `at` and drops one side. The kept part stays where
    /// it was (no gap is closed). `false` when `at` is not inside the clip.
    pub fn cut(&mut self, index: usize, at: f64, keep: Keep) -> bool {
        let Some(clip) = self.clips.get_mut(index) else {
            return false;
        };
        let (start, duration) = clip.span();
        if at - start < MIN_CLIP / 2.0 || start + duration - at < MIN_CLIP / 2.0 {
            return false;
        }
        match keep {
            Keep::Right => {
                clip.trim_start(at);
            }
            Keep::Left => clip.set_duration(at - start),
        }
        true
    }

    /// Deletes clip `index` and closes the gap: every clip that starts at or after
    /// its end moves left by its length ("delete and close the gap").
    pub fn ripple_delete(&mut self, index: usize) -> Option<Clip> {
        if index >= self.clips.len() {
            return None;
        }
        let removed = self.clips.remove(index);
        let (start, duration) = removed.span();
        let end = start + duration;
        for clip in &mut self.clips {
            let s = clip.span().0;
            if s >= end - 1e-6 {
                clip.set_start((s - duration).max(0.0));
            }
        }
        Some(removed)
    }
}

impl Project {
    /// Puts the sound of video clip `(layer, clip)` on an audio clip of its own,
    /// at the same time and in-point, and mutes the video, as "Extract audio"
    /// does. The audio goes on the lowest audio track with room, else on a new
    /// track at the bottom. Returns where the audio clip landed.
    pub fn extract_audio(&mut self, layer: usize, clip: usize) -> Option<(usize, usize)> {
        let Some(Clip::Video(m)) = self.layers.get(layer)?.clips.get(clip) else {
            return None;
        };
        let audio = MediaClip {
            id: Id::default(),
            rect: None,
            rotation: None,
            alpha: None,
            effects: Vec::new(),
            ..m.clone()
        };
        let (start, end) = (audio.start, audio.start + audio.duration);
        let target = self.layers.iter().position(|l| {
            !l.clips.is_empty() && l.clips.iter().all(|c| c.kind() == ClipKind::Audio) && l.is_free(start, end)
        });
        let (target, layer) = match target {
            Some(t) => (t, layer),
            None => {
                // A new bottom track shifts the video's own track up by one.
                self.layers.insert(0, Layer::new("Extracted audio"));
                (0, layer + 1)
            }
        };
        if let Clip::Video(m) = &mut self.layers[layer].clips[clip] {
            m.volume = Some(0.0);
        }
        self.layers[target].clips.push(Clip::Audio(audio));
        self.ensure_ids();
        Some((target, self.layers[target].clips.len() - 1))
    }
}

/// Media kind from a file extension.
/// `a/./b/../c` -> `a/c`, without touching the file system (symlinks are kept).
pub fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

pub fn kind_for_path(path: &Path) -> Option<ClipKind> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let has = |list: &[&str]| list.contains(&ext.as_str());
    if has(VIDEO_EXTENSIONS) {
        Some(ClipKind::Video)
    } else if has(IMAGE_EXTENSIONS) {
        Some(ClipKind::Image)
    } else if has(AUDIO_EXTENSIONS) {
        Some(ClipKind::Audio)
    } else {
        None
    }
}

/// File extensions (lower case) TiniCut takes as each kind of media.
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov", "m4v", "mkv", "webm", "avi"];
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"];

/// The media formats in one line, for messages and agent instructions: `video: mp4, mov, ...; image: ...`.
pub fn media_formats() -> String {
    format!(
        "video: {}; image: {}; audio: {}",
        VIDEO_EXTENSIONS.join(", "),
        IMAGE_EXTENSIONS.join(", "),
        AUDIO_EXTENSIONS.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_clip_kinds() {
        let json = r#"{
            "output": { "path": "out.mp4", "width": 1280, "height": 720 },
            "layers": [
                { "clips": [
                    { "type": "video", "path": "a.mp4", "start": 0, "duration": 3 },
                    { "type": "image", "path": "b.png", "start": 3, "duration": 2,
                      "rect": { "x": 0, "y": 0, "width": 320, "height": 180 }, "alpha": 0.5 }
                ]},
                { "clips": [{ "type": "audio", "path": "c.wav", "start": 0, "duration": 5, "volume": 0.3 }] },
                { "clips": [{ "type": "text", "text": "Hi", "start": 1, "duration": 2 }] }
            ]
        }"#;
        let project: Project = serde_json::from_str(json).unwrap();
        assert_eq!(project.output.fps, 30);
        assert_eq!(project.layers.len(), 3);
        assert!(matches!(project.layers[0].clips[1], Clip::Image(ref m) if m.alpha == Some(0.5)));
        assert!(matches!(project.layers[2].clips[0], Clip::Text(ref t) if t.x == 0.5));
        project.validate().unwrap();
        assert_eq!(project.duration(), 5.0);
    }

    #[test]
    fn save_round_trips() {
        let mut project = Project::default();
        project.layers.push(Layer::new("a"));
        project.layers[0].clips.push(Clip::Text(TextClip::new("hi", 1.0, 2.0)));
        let json = serde_json::to_string(&project).unwrap();
        assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    }

    #[test]
    fn rejects_zero_duration() {
        assert!(layer_with(false, &[(0.0, 0.0)]).validate().is_err());
    }

    fn layer_with(auto_transition: bool, spans: &[(f64, f64)]) -> Project {
        let mut project = Project::default();
        let mut layer = Layer::new("");
        layer.auto_transition = auto_transition;
        layer.clips = spans
            .iter()
            .map(|&(s, d)| Clip::Text(TextClip::new("x", s, d)))
            .collect();
        project.layers.push(layer);
        project
    }

    /// One video clip on one layer, changed by `edit`.
    fn with_media(edit: impl FnOnce(&mut MediaClip)) -> Project {
        let mut project = Project::default();
        let mut clip = MediaClip::new("a.mp4".into(), 0.0, 2.0);
        edit(&mut clip);
        project.layers.push(Layer::new("v"));
        project.layers[0].clips.push(Clip::Video(clip));
        project
    }

    fn with_text(edit: impl FnOnce(&mut TextClip)) -> Project {
        let mut project = layer_with(false, &[(0.0, 2.0)]);
        if let Clip::Text(t) = &mut project.layers[0].clips[0] {
            edit(t);
        }
        project
    }

    #[test]
    fn validate_refuses_times_that_are_not_finite() {
        assert!(with_media(|m| m.start = f64::NAN).validate().is_err());
        assert!(with_media(|m| m.duration = f64::NAN).validate().is_err());
        assert!(with_media(|m| m.duration = f64::INFINITY).validate().is_err());
        assert!(with_media(|m| m.inpoint = f64::NAN).validate().is_err());
        assert!(with_media(|m| m.inpoint = -1.0).validate().is_err());
        assert!(with_text(|t| t.start = f64::NAN).validate().is_err());
    }

    #[test]
    fn validate_refuses_times_past_the_longest_project() {
        assert!(with_media(|m| m.start = 1e300).validate().is_err());
        assert!(with_media(|m| m.duration = MAX_SECONDS + 1.0).validate().is_err());
        assert!(with_media(|m| m.inpoint = 1e300).validate().is_err());
    }

    #[test]
    fn validate_refuses_frames_that_would_exhaust_memory() {
        let mut project = Project::default();
        project.output.width = 100_000;
        project.output.height = 100_000;
        assert!(project.validate().is_err());
        let mut project = Project::default();
        project.output.fps = 100_000;
        assert!(project.validate().is_err());
        let huge = Rect {
            x: 0,
            y: 0,
            width: 1_000_000,
            height: 1_000_000,
        };
        assert!(with_media(|m| m.rect = Some(huge)).validate().is_err());
        let negative = Rect {
            x: 0,
            y: 0,
            width: -5,
            height: 10,
        };
        assert!(with_media(|m| m.rect = Some(negative)).validate().is_err());
        let far = Rect {
            x: i32::MAX,
            y: 0,
            width: 10,
            height: 10,
        };
        assert!(with_media(|m| m.rect = Some(far)).validate().is_err());
    }

    #[test]
    fn validate_refuses_properties_out_of_range() {
        assert!(with_media(|m| m.alpha = Some(f64::NAN)).validate().is_err());
        assert!(with_media(|m| m.alpha = Some(2.0)).validate().is_err());
        assert!(with_media(|m| m.volume = Some(1e9)).validate().is_err());
        assert!(with_media(|m| m.volume = Some(f64::NAN)).validate().is_err());
        assert!(with_media(|m| m.rotation = Some(f64::INFINITY)).validate().is_err());
        assert!(with_text(|t| t.x = f64::NAN).validate().is_err());
        assert!(with_text(|t| t.text = "x".repeat(MAX_TEXT + 1)).validate().is_err());
        assert!(with_text(|t| t.font = "x".repeat(MAX_FONT + 1)).validate().is_err());
    }

    #[test]
    fn validate_refuses_too_many_layers_clips_or_effects() {
        let project = Project {
            layers: vec![Layer::new(""); MAX_LAYERS + 1],
            ..Project::default()
        };
        assert!(project.validate().is_err());
        let many = vec!["agingtv".to_string(); MAX_EFFECTS + 1];
        assert!(with_media(|m| m.effects = many).validate().is_err());
        let long = vec!["x".repeat(MAX_EFFECT_LEN + 1)];
        assert!(with_media(|m| m.effects = long).validate().is_err());
    }

    #[test]
    fn validate_accepts_what_the_editor_can_make() {
        let big = Rect {
            x: -9000,
            y: -5000,
            width: 6400,
            height: 3600,
        }; // 500% of 1280×720, off-centre
        let project = with_media(|m| {
            m.rect = Some(big);
            m.alpha = Some(0.0);
            m.volume = Some(2.0);
            m.rotation = Some(-180.0);
            m.inpoint = 3.5;
            m.effects = vec!["videobalance saturation=0".into()];
        });
        project.validate().unwrap();
        let mut project = Project::default();
        project.output.width = 7680;
        project.output.height = 4320;
        project.output.fps = 120;
        project.validate().unwrap();
    }

    #[test]
    fn overlap_rules_follow_ges() {
        assert!(layer_with(false, &[(0.0, 2.0), (2.0, 2.0)]).validate().is_ok());
        assert!(layer_with(false, &[(0.0, 3.0), (2.0, 2.0)]).validate().is_err());
        assert!(layer_with(true, &[(0.0, 3.0), (2.0, 2.0)]).validate().is_ok());
        assert!(layer_with(true, &[(0.0, 9.0), (2.0, 2.0)]).validate().is_err());
    }

    #[test]
    fn library_dedupes_and_tracks_use() {
        let mut project = Project::default();
        project.add_to_library("a.mp4".into());
        project.add_to_library("a.mp4".into());
        project.add_to_library("b.png".into());
        assert_eq!(project.library.len(), 2);
        assert!(!project.is_used(Path::new("a.mp4")));
        project.layers.push(Layer::new("v"));
        project.layers[0]
            .clips
            .push(Clip::Video(MediaClip::new("a.mp4".into(), 0.0, 1.0)));
        assert!(project.is_used(Path::new("a.mp4")));
        assert!(!project.is_used(Path::new("b.png")));
    }

    #[test]
    fn layer_flags_default_off_and_round_trip() {
        let project: Project = serde_json::from_str(
            r#"{ "output": { "path": "o.mp4", "width": 2, "height": 2 }, "layers": [{ "clips": [], "muted": true }] }"#,
        )
        .unwrap();
        assert!(project.layers[0].muted && !project.layers[0].hidden);
        let json = serde_json::to_string(&project).unwrap();
        assert!(!json.contains("hidden") && !json.contains("library"));
        assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    }

    #[test]
    fn layer_free_span() {
        let layer = layer_with(false, &[(2.0, 2.0)]).layers.remove(0);
        assert!(layer.is_free(0.0, 2.0));
        assert!(layer.is_free(4.0, 9.0));
        assert!(!layer.is_free(3.0, 5.0));
        assert!(!layer.is_free(0.0, 9.0));
    }

    #[test]
    fn split_media_clip_moves_inpoint() {
        let mut clip = Clip::Video(MediaClip::new("a.mp4".into(), 2.0, 6.0));
        let right = clip.split(5.0).unwrap();
        assert_eq!(clip.span(), (2.0, 3.0));
        assert_eq!(right.span(), (5.0, 3.0));
        assert_eq!(right.media().unwrap().inpoint, 3.0);
        assert!(clip.split(2.0).is_none());
    }

    #[test]
    fn paths_are_normalized() {
        assert_eq!(
            normalize(Path::new("/a/projects/../assets/./x.mp4")),
            Path::new("/a/assets/x.mp4")
        );
        assert_eq!(normalize(Path::new("../x")), Path::new("../x"));
    }

    #[test]
    fn detects_kind_from_extension() {
        assert_eq!(kind_for_path(Path::new("a.MOV")), Some(ClipKind::Video));
        assert_eq!(kind_for_path(Path::new("a.jpg")), Some(ClipKind::Image));
        assert_eq!(kind_for_path(Path::new("a.mp3")), Some(ClipKind::Audio));
        assert_eq!(kind_for_path(Path::new("a.txt")), None);
    }

    /// A 4 s audio clip at 10 s that starts 3 s into its file.
    fn song() -> Clip {
        let mut m = MediaClip::new("/song.mp3".into(), 10.0, 4.0);
        m.inpoint = 3.0;
        Clip::Audio(m)
    }

    fn inpoint(c: &Clip) -> f64 {
        c.media().unwrap().inpoint
    }

    #[test]
    fn trimming_the_start_keeps_the_end_and_the_media_in_place() {
        let mut c = song();
        // Cut 1 s off the head: the same sound stays at 11 s.
        assert_eq!(c.trim_start(11.0), 11.0);
        assert_eq!((c.span(), inpoint(&c)), ((11.0, 3.0), 4.0));
        // Pull it back out: only 4 s of file exist before, so it stops at 7 s.
        assert_eq!(c.trim_start(2.0), 7.0);
        assert_eq!((c.span(), inpoint(&c)), ((7.0, 7.0), 0.0));
        // Never shorter than MIN_CLIP.
        c.trim_start(99.0);
        assert!((c.span().1 - MIN_CLIP).abs() < 1e-9);
        // Images have no in-point: free down to 0.
        let mut img = Clip::Image(MediaClip::new("/a.png".into(), 2.0, 3.0));
        assert_eq!(img.trim_start(-5.0), 0.0);
        assert_eq!(img.span(), (0.0, 5.0));
    }

    #[test]
    fn cutting_at_the_playhead_keeps_one_side_in_place() {
        let mut layer = Layer::new("music");
        layer.clips = vec![song(), song()];
        // Q at 11.5: the left 1.5 s go, the rest stays at 11.5.
        assert!(layer.cut(0, 11.5, Keep::Right));
        assert_eq!((layer.clips[0].span(), inpoint(&layer.clips[0])), ((11.5, 2.5), 4.5));
        // W at 12: the right part goes.
        assert!(layer.cut(1, 12.0, Keep::Left));
        assert_eq!((layer.clips[1].span(), inpoint(&layer.clips[1])), ((10.0, 2.0), 3.0));
        // Outside the clip: nothing happens.
        assert!(!layer.cut(1, 20.0, Keep::Left));
        assert_eq!(layer.clips[1].span(), (10.0, 2.0));
    }

    #[test]
    fn ripple_delete_closes_the_gap() {
        let mut layer = Layer::new("v");
        for (start, d) in [(0.0, 2.0), (2.0, 3.0), (5.0, 1.0), (8.0, 1.0)] {
            layer.clips.push(Clip::Text(TextClip::new("x", start, d)));
        }
        layer.ripple_delete(1).unwrap();
        let spans: Vec<_> = layer.clips.iter().map(Clip::span).collect();
        assert_eq!(spans, [(0.0, 2.0), (2.0, 1.0), (5.0, 1.0)]);
    }

    #[test]
    fn extracting_audio_mutes_the_video_and_adds_an_audio_clip() {
        let mut p = Project::default();
        let mut main = Layer::new("main");
        let mut v = MediaClip::new("/v.mp4".into(), 1.0, 4.0);
        v.inpoint = 2.0;
        v.volume = Some(0.8);
        v.rect = Some(Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        });
        main.clips.push(Clip::Video(v));
        p.layers.push(main);

        // No audio track yet: a new one at the bottom; the video moves up to track 1.
        assert_eq!(p.extract_audio(0, 0), Some((0, 0)));
        let Clip::Audio(a) = &p.layers[0].clips[0] else {
            panic!("not audio")
        };
        assert_eq!((a.start, a.duration, a.inpoint, a.volume), (1.0, 4.0, 2.0, Some(0.8)));
        assert_eq!(a.rect, None);
        assert_eq!(p.layers[1].clips[0].media().unwrap().volume, Some(0.0));
        p.validate().unwrap();

        // A second video later on reuses the audio track where there is room.
        p.layers[1]
            .clips
            .push(Clip::Video(MediaClip::new("/w.mp4".into(), 6.0, 2.0)));
        assert_eq!(p.extract_audio(1, 1), Some((0, 1)));
        assert_eq!(p.layers.len(), 2);
        // Only video can be extracted.
        assert_eq!(p.extract_audio(0, 0), None);
    }

    #[test]
    fn font_size_is_the_number_at_the_end_of_the_font() {
        let mut t = TextClip::new("hi", 0.0, 1.0);
        t.font = "Sans Bold 40".into();
        assert_eq!(t.font_size(), 40.0);
        t.set_font_size(61.44);
        assert_eq!(
            t.font, "Sans Bold 61.4",
            "a tenth of a point, so scrolling can grow it a little"
        );
        t.set_font_size(1e9);
        assert_eq!(t.font_size(), MAX_FONT_SIZE, "clamped");
        t.set_font_size(1.0);
        assert_eq!(t.font_size(), MIN_FONT_SIZE, "clamped");
        t.set_font_size(f64::NAN);
        assert_eq!(t.font_size(), MIN_FONT_SIZE, "NaN changes nothing");
        // No size in the font: the default, and setting one appends it.
        t.font = "Serif".into();
        assert_eq!(t.font_size(), DEFAULT_FONT_SIZE);
        t.set_font_size(30.0);
        assert_eq!((t.font.as_str(), t.font_family()), ("Serif 30", "Serif"));
    }

    #[test]
    fn validate_refuses_huge_font_sizes() {
        assert!(with_text(|t| t.font = "Sans 100000".into()).validate().is_err());
        assert!(with_text(|t| t.font = "Sans Bold 300".into()).validate().is_ok());
    }

    #[test]
    fn the_listed_formats_are_the_ones_that_load() {
        for (exts, kind) in [
            (VIDEO_EXTENSIONS, ClipKind::Video),
            (IMAGE_EXTENSIONS, ClipKind::Image),
            (AUDIO_EXTENSIONS, ClipKind::Audio),
        ] {
            for ext in exts {
                assert_eq!(kind_for_path(Path::new(&format!("a.{ext}"))), Some(kind), "{ext}");
                assert_eq!(
                    kind_for_path(Path::new(&format!("a.{}", ext.to_uppercase()))),
                    Some(kind)
                );
            }
        }
        assert_eq!(kind_for_path(Path::new("a.aiff")), None);
        let formats = media_formats();
        assert!(
            formats.contains("mp4") && formats.contains("png") && formats.contains("wav"),
            "{formats}"
        );
    }
}
