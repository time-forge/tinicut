//! Background thumbnails (video / image) and audio waveforms for the timeline.
//!
//! One worker thread runs plain GStreamer pipelines (no GES), one file at a
//! time, and stores results the UI turns into textures on demand.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use eframe::egui;
use gst::prelude::*;
use gst_video::prelude::*;
use tinicut_engine::timeline::{file_uri, secs, to_secs};
use tinicut_model::ClipKind;

/// Thumbnail height in pixels (rendered at up to ~2x on HiDPI timelines).
const THUMB_H: i32 = 90;
const MAX_THUMBS: usize = 48;
/// Waveform resolution.
pub const PEAKS_PER_SEC: f64 = 100.0;
const WAVE_RATE: i32 = 8000;

pub struct Thumb {
    /// Source media time, seconds.
    pub time: f64,
    pub image: egui::ColorImage,
}

#[derive(Default)]
pub struct MediaInfo {
    pub thumbs: Vec<Thumb>,
    /// Peak level (0..=1) per 1/PEAKS_PER_SEC seconds of source media.
    pub peaks: Option<Arc<Vec<f32>>>,
    /// Seconds (None for still images).
    pub duration: Option<f64>,
    /// Width / height of the picture.
    pub aspect: Option<f32>,
    /// Source picture size in pixels.
    pub size: Option<(u32, u32)>,
}

enum Entry {
    Pending,
    Ready(MediaInfo),
    Failed,
}

type Store = Arc<Mutex<HashMap<PathBuf, Entry>>>;

pub struct MediaCache {
    store: Store,
    jobs: Sender<(PathBuf, ClipKind)>,
    textures: HashMap<PathBuf, Arc<Vec<(f64, egui::TextureHandle)>>>,
}

impl MediaCache {
    pub fn new(ctx: egui::Context) -> Self {
        let store: Store = Arc::default();
        let (jobs, rx) = channel::<(PathBuf, ClipKind)>();
        let worker_store = store.clone();
        std::thread::Builder::new()
            .name("media-worker".into())
            .spawn(move || {
                for (path, kind) in rx {
                    let entry = match analyze(&path, kind) {
                        Ok(info) => Entry::Ready(info),
                        Err(e) => {
                            eprintln!("media analysis failed for {}: {e:#}", path.display());
                            Entry::Failed
                        }
                    };
                    worker_store.lock().unwrap().insert(path, entry);
                    ctx.request_repaint();
                }
            })
            .expect("spawning media worker");
        Self {
            store,
            jobs,
            textures: HashMap::new(),
        }
    }

    /// Queues analysis of a file the first time it is seen.
    pub fn request(&self, path: &Path, kind: ClipKind) {
        if kind == ClipKind::Text {
            return;
        }
        let mut store = self.store.lock().unwrap();
        if !store.contains_key(path) {
            store.insert(path.to_path_buf(), Entry::Pending);
            let _ = self.jobs.send((path.to_path_buf(), kind));
        }
    }

    /// Thumbnail textures `(source time, texture)`, sorted by time.
    pub fn thumbs(&mut self, ctx: &egui::Context, path: &Path) -> Option<Arc<Vec<(f64, egui::TextureHandle)>>> {
        if let Some(t) = self.textures.get(path) {
            return Some(t.clone());
        }
        let mut store = self.store.lock().unwrap();
        let Some(Entry::Ready(info)) = store.get_mut(path) else {
            return None;
        };
        if info.thumbs.is_empty() {
            return None;
        }
        let textures: Vec<_> = std::mem::take(&mut info.thumbs)
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let name = format!("thumb:{}:{i}", path.display());
                (t.time, ctx.load_texture(name, t.image, egui::TextureOptions::LINEAR))
            })
            .collect();
        let textures = Arc::new(textures);
        self.textures.insert(path.to_path_buf(), textures.clone());
        Some(textures)
    }

    pub fn peaks(&self, path: &Path) -> Option<Arc<Vec<f32>>> {
        match self.store.lock().unwrap().get(path) {
            Some(Entry::Ready(info)) => info.peaks.clone(),
            _ => None,
        }
    }

    /// Media duration in seconds, once analyzed (None for images).
    pub fn duration(&self, path: &Path) -> Option<f64> {
        match self.store.lock().unwrap().get(path) {
            Some(Entry::Ready(info)) => info.duration,
            _ => None,
        }
    }

    /// Picture width / height, once analyzed.
    /// Analysis finished (thumbnails, waveform, duration, size are known).
    pub fn is_ready(&self, path: &Path) -> bool {
        matches!(self.store.lock().unwrap().get(path), Some(Entry::Ready(_)))
    }

    pub fn size(&self, path: &Path) -> Option<(u32, u32)> {
        match self.store.lock().unwrap().get(path) {
            Some(Entry::Ready(info)) => info.size,
            _ => None,
        }
    }

    pub fn aspect(&self, path: &Path) -> Option<f32> {
        match self.store.lock().unwrap().get(path) {
            Some(Entry::Ready(info)) => info.aspect,
            _ => None,
        }
    }

    pub fn is_failed(&self, path: &Path) -> bool {
        matches!(self.store.lock().unwrap().get(path), Some(Entry::Failed))
    }

    pub fn is_pending(&self, path: &Path) -> bool {
        matches!(self.store.lock().unwrap().get(path), Some(Entry::Pending))
    }
}

fn analyze(path: &Path, kind: ClipKind) -> Result<MediaInfo> {
    let uri = file_uri(path)?;
    let mut info = MediaInfo::default();
    match kind {
        ClipKind::Image => (info.thumbs, _, info.size) = thumbnails(&uri, true)?,
        ClipKind::Video => {
            let (thumbs, duration, size) = thumbnails(&uri, false)?;
            info.thumbs = thumbs;
            info.duration = duration;
            info.size = size;
            // Videos without an audio track simply get no waveform.
            info.peaks = waveform(&uri).ok().map(Arc::new);
        }
        ClipKind::Audio => {
            let peaks = waveform(&uri)?;
            info.duration = Some(peaks.len() as f64 / PEAKS_PER_SEC);
            info.peaks = Some(Arc::new(peaks));
        }
        ClipKind::Text => {}
    }
    info.aspect = info.thumbs.first().map(|t| {
        let [w, h] = t.image.resolution();
        w as f32 / h.max(1) as f32
    });
    Ok(info)
}

/// `playbin` flags: video only / audio only.
const FLAG_VIDEO: u32 = 0x1;
const FLAG_AUDIO: u32 = 0x2;

fn playbin(uri: &str, flags: u32) -> Result<gst::Element> {
    let playbin = gst::ElementFactory::make("playbin").property("uri", uri).build()?;
    playbin.set_property_from_str("flags", &flags.to_string());
    Ok(playbin)
}

fn wait_paused(pipeline: &gst::Element) -> Result<()> {
    let (res, _, _) = pipeline.state(gst::ClockTime::from_seconds(10));
    res.map(|_| ()).map_err(|_| anyhow!("could not preroll"))
}

/// Thumbnails, duration (seconds) and source picture size.
type Frames = (Vec<Thumb>, Option<f64>, Option<(u32, u32)>);

/// Evenly spaced frames across the media (a single one for images), the
/// duration and the source picture size.
fn thumbnails(uri: &str, still: bool) -> Result<Frames> {
    let caps = gst_video::VideoCapsBuilder::new()
        .format(gst_video::VideoFormat::Rgba)
        .height(THUMB_H)
        .pixel_aspect_ratio(gst::Fraction::new(1, 1))
        .build();
    let sink = gst_app::AppSink::builder().caps(&caps).build();
    let scale = gst::parse::bin_from_description("videoconvert ! videoscale", true)?;
    let bin = gst::Bin::new();
    bin.add_many([scale.upcast_ref::<gst::Element>(), sink.upcast_ref()])?;
    scale.link(&sink)?;
    let pad = scale.static_pad("sink").context("no sink pad")?;
    bin.add_pad(&gst::GhostPad::with_target(&pad)?)?;

    let pipeline = playbin(uri, FLAG_VIDEO)?;
    pipeline.set_property("video-sink", &bin);
    let _guard = NullOnDrop(pipeline.clone());
    pipeline.set_state(gst::State::Paused)?;
    wait_paused(&pipeline)?;

    // The decoded stream's caps, before playbin scales them for our sink.
    let size = pipeline
        .emit_by_name::<Option<gst::Pad>>("get-video-pad", &[&0i32])
        .and_then(|pad| pad.current_caps())
        .and_then(|caps| gst_video::VideoInfo::from_caps(&caps).ok())
        .map(|info| (info.width(), info.height()));
    let duration = pipeline
        .query_duration::<gst::ClockTime>()
        .map(to_secs)
        .filter(|d| !still && *d > 0.0);
    let duration_secs = duration.unwrap_or(0.0);
    let times: Vec<f64> = if duration_secs <= 0.0 {
        vec![0.0]
    } else {
        let step = (duration_secs / MAX_THUMBS as f64).max(1.0);
        let n = ((duration_secs / step).ceil() as usize).clamp(1, MAX_THUMBS);
        (0..n)
            .map(|i| (i as f64 * step).min(duration_secs - 0.05).max(0.0))
            .collect()
    };

    let mut thumbs = Vec::with_capacity(times.len());
    for (i, &time) in times.iter().enumerate() {
        if i > 0 || time > 0.0 {
            pipeline.seek_simple(
                gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT | gst::SeekFlags::SNAP_NEAREST,
                secs(time),
            )?;
            wait_paused(&pipeline)?;
        }
        let sample = sink.pull_preroll().map_err(|_| anyhow!("no frame at {time:.1}s"))?;
        if let Some(image) = to_image(&sample) {
            thumbs.push(Thumb { time, image });
        }
    }
    Ok((thumbs, duration, size))
}

fn to_image(sample: &gst::Sample) -> Option<egui::ColorImage> {
    let buffer = sample.buffer()?;
    let info = gst_video::VideoInfo::from_caps(sample.caps()?).ok()?;
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).ok()?;
    let (w, h) = (info.width() as usize, info.height() as usize);
    let stride = frame.plane_stride()[0] as usize;
    let data = frame.plane_data(0).ok()?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        rgba.extend_from_slice(&data[row * stride..row * stride + w * 4]);
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// Decodes the whole audio track as fast as possible and keeps one peak per bucket.
fn waveform(uri: &str) -> Result<Vec<f32>> {
    let caps = gst_audio::AudioCapsBuilder::new_interleaved()
        .format(gst_audio::AudioFormat::F32le)
        .channels(1)
        .rate(WAVE_RATE)
        .build();
    let sink = gst_app::AppSink::builder().caps(&caps).sync(false).build();
    let convert = gst::parse::bin_from_description("audioconvert ! audioresample", true)?;
    let bin = gst::Bin::new();
    bin.add_many([convert.upcast_ref::<gst::Element>(), sink.upcast_ref()])?;
    convert.link(&sink)?;
    let pad = convert.static_pad("sink").context("no sink pad")?;
    bin.add_pad(&gst::GhostPad::with_target(&pad)?)?;

    let pipeline = playbin(uri, FLAG_AUDIO)?;
    pipeline.set_property("audio-sink", &bin);
    let _guard = NullOnDrop(pipeline.clone());
    pipeline.set_state(gst::State::Playing)?;

    let bucket = (WAVE_RATE as f64 / PEAKS_PER_SEC) as usize;
    let mut peaks = Vec::new();
    let (mut current, mut filled) = (0.0f32, 0usize);
    while let Ok(sample) = sink.pull_sample() {
        let Some(buffer) = sample.buffer() else { continue };
        let Ok(map) = buffer.map_readable() else { continue };
        for chunk in map.as_slice().chunks_exact(4) {
            let v = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]).abs();
            current = current.max(v);
            filled += 1;
            if filled == bucket {
                peaks.push(current.min(1.0));
                (current, filled) = (0.0, 0);
            }
        }
    }
    if let Some(bus) = pipeline.bus()
        && let Some(msg) = bus.pop_filtered(&[gst::MessageType::Error])
        && let gst::MessageView::Error(err) = msg.view()
    {
        return Err(anyhow!("{}", err.error()));
    }
    if peaks.is_empty() {
        return Err(anyhow!("no audio"));
    }
    // Normalize so quiet tracks are still visible.
    let max = peaks.iter().copied().fold(0.0f32, f32::max).max(1e-3);
    peaks.iter_mut().for_each(|p| *p = (*p / max).sqrt());
    Ok(peaks)
}

struct NullOnDrop(gst::Element);

impl Drop for NullOnDrop {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Option<PathBuf> {
        let p = crate::repo_root().join("assets").join(name);
        p.exists().then_some(p)
    }

    #[test]
    fn video_gets_thumbnails_and_waveform() {
        let Some(path) = asset("clip1.mp4") else { return };
        gst::init().unwrap();
        let info = analyze(&path, ClipKind::Video).unwrap();
        assert_eq!(info.thumbs.len(), 6, "one thumb per second of a 6s clip");
        assert_eq!(info.thumbs[0].image.resolution()[1], THUMB_H as usize);
        assert_eq!(info.thumbs[0].image.resolution()[0], 160, "16:9 aspect kept");
        let peaks = info.peaks.unwrap();
        assert!(
            (peaks.len() as f64 - 6.0 * PEAKS_PER_SEC).abs() < 10.0,
            "{} peaks",
            peaks.len()
        );
        assert!(peaks.iter().any(|p| *p > 0.5));
    }

    #[test]
    fn image_gets_one_thumbnail_and_audio_a_waveform() {
        let (Some(image), Some(audio)) = (asset("logo.png"), asset("music.wav")) else {
            return;
        };
        gst::init().unwrap();
        let info = analyze(&image, ClipKind::Image).unwrap();
        assert_eq!(info.thumbs.len(), 1);
        assert!(info.peaks.is_none());
        let info = analyze(&audio, ClipKind::Audio).unwrap();
        assert!(info.thumbs.is_empty());
        assert!(info.peaks.unwrap().len() > 1000);
    }

    #[test]
    fn reports_duration_and_aspect() {
        let (Some(video), Some(audio), Some(image)) = (asset("clip1.mp4"), asset("music.wav"), asset("logo.png"))
        else {
            return;
        };
        gst::init().unwrap();
        let v = analyze(&video, ClipKind::Video).unwrap();
        assert!((v.duration.unwrap() - 6.0).abs() < 0.1);
        assert!((v.aspect.unwrap() - 16.0 / 9.0).abs() < 0.02);
        assert_eq!(v.size, Some((1280, 720)));
        let a = analyze(&audio, ClipKind::Audio).unwrap();
        assert!((a.duration.unwrap() - 12.0).abs() < 0.1);
        assert_eq!(a.aspect, None);
        let i = analyze(&image, ClipKind::Image).unwrap();
        assert_eq!(i.duration, None);
        assert_eq!(i.size, Some((320, 180)));
    }
}
