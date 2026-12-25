//! Live preview: a GES pipeline whose video goes to an appsink as RGBA frames.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use eframe::egui;
use ges::prelude::*;
use gst_video::prelude::*;
use tinicut_engine::timeline::{self, Built};
use tinicut_model::Project;

/// Longest side of the preview frame, in pixels.
const PREVIEW_MAX: i32 = 960;
/// An edit whose frame has not arrived after this long is not waited for.
const REFRESH_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub type FrameSlot = Arc<Mutex<Option<Frame>>>;

/// What the text overlay drew for a text clip on the last frame, in output pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDrawn {
    pub text: String,
    pub font: String,
    pub width: f64,
    pub height: f64,
}

pub struct Preview {
    built: Built,
    pipeline: ges::Pipeline,
    playing: bool,
    /// Frames the sink has delivered so far.
    delivered: Arc<AtomicU64>,
    /// The last edit sent to GES: the frame count then, and when.
    in_flight: Option<(u64, Instant)>,
    /// The newest edit that arrived while one was in flight.
    pending: Option<Project>,
}

impl Preview {
    /// Builds the timeline and a paused pipeline at `position` seconds.
    pub fn new(project: &Project, frames: FrameSlot, ctx: egui::Context, position: f64) -> Result<Self> {
        let built = timeline::build(project)?;
        let pipeline = ges::Pipeline::new();
        pipeline.set_timeline(&built.timeline)?;
        let delivered = Arc::new(AtomicU64::new(0));
        pipeline.set_property("video-sink", video_sink(project, frames, delivered.clone(), ctx)?);

        let preview = Self {
            built,
            pipeline,
            playing: false,
            delivered,
            in_flight: None,
            pending: None,
        };
        preview
            .pipeline
            .set_state(gst::State::Paused)
            .context("starting preview")?;
        let (res, _, _) = preview.pipeline.state(gst::ClockTime::from_seconds(5));
        res.map_err(|_| anyhow!("preview failed to start (check the media files)"))?;
        preview.seek(position);
        Ok(preview)
    }

    /// Applies property / time edits that keep the timeline structure.
    ///
    /// Showing an edit while paused means a flushing seek that decodes the current
    /// frame again, which takes a while (from the last keyframe: ~160 ms for the
    /// demo clips). A drag edits
    /// every frame, and each seek would cancel the one before it, so nothing
    /// would show until the drag ends. Instead, while one edit is on its way, only
    /// the newest is kept and sent once its frame has arrived (see [`Self::poll`]).
    pub fn update(&mut self, project: &Project) -> Result<()> {
        if self.busy() {
            self.pending = Some(project.clone());
            return Ok(());
        }
        self.pending = None;
        timeline::apply(&self.built, project)?;
        self.built.timeline.commit();
        if !self.playing {
            // Re-seek so the paused frame shows the edit (a commit does not always).
            self.seek(self.position());
        }
        self.in_flight = Some((self.delivered.load(Ordering::Acquire), Instant::now()));
        Ok(())
    }

    /// The last edit's frame has not arrived yet.
    fn busy(&self) -> bool {
        self.in_flight
            .is_some_and(|(n, t)| self.delivered.load(Ordering::Acquire) == n && t.elapsed() < REFRESH_TIMEOUT)
    }

    /// The size the text overlay drew text clip `(layer, clip)` at, with the text and font it drew, so the caller
    /// can tell whether it still matches the clip. `None` while an edit is on its way (the numbers would be from
    /// the frame before it) or when the clip is not on the current frame.
    pub fn text_drawn(&self, layer: usize, clip: usize) -> Option<TextDrawn> {
        if self.busy() || self.pending.is_some() {
            return None;
        }
        let ges_clip = self.built.clips.get(layer)?.get(clip)?;
        ges_clip.downcast_ref::<ges::TitleClip>()?;
        let get = |name: &str| ges_clip.child_property(name);
        let width = get("text-width")?.get::<u32>().ok()? as f64;
        let height = get("text-height")?.get::<u32>().ok()? as f64;
        // 1 x 1 is the overlay's value before it has drawn anything.
        if width <= 1.0 || height <= 1.0 {
            return None;
        }
        Some(TextDrawn {
            text: get("text")?.get::<Option<String>>().ok()??,
            font: get("font-desc")?.get::<Option<String>>().ok()??,
            width,
            height,
        })
    }

    /// An edit is waiting to be sent: keep calling [`Self::poll`].
    pub fn refresh_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn play(&mut self, duration: f64) {
        if self.position() >= duration - 0.05 {
            self.seek(0.0);
        }
        if self.pipeline.set_state(gst::State::Playing).is_ok() {
            self.playing = true;
        }
    }

    pub fn pause(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Paused);
        self.playing = false;
    }

    pub fn seek(&self, seconds: f64) {
        let _ = self.pipeline.seek_simple(
            gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
            timeline::secs(seconds),
        );
    }

    pub fn position(&self) -> f64 {
        self.pipeline
            .query_position::<gst::ClockTime>()
            .map(timeline::to_secs)
            .unwrap_or(0.0)
    }

    /// Handles bus messages; returns an error message if the pipeline failed.
    pub fn poll(&mut self) -> Option<String> {
        let bus = self.pipeline.bus()?;
        while let Some(msg) = bus.pop() {
            match msg.view() {
                gst::MessageView::Eos(..) => self.pause(),
                gst::MessageView::Error(err) => {
                    self.pause();
                    return Some(format!("preview: {}", err.error()));
                }
                _ => {}
            }
        }
        if !self.busy()
            && let Some(project) = self.pending.take()
            && let Err(e) = self.update(&project)
        {
            return Some(format!("preview: {e:#}"));
        }
        None
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// `videoconvert ! videoscale ! appsink(RGBA, preview size)` wrapped in a bin.
fn video_sink(
    project: &Project,
    frames: FrameSlot,
    delivered: Arc<AtomicU64>,
    ctx: egui::Context,
) -> Result<gst::Element> {
    let (w, h) = preview_size(project.output.width, project.output.height);
    let caps = gst_video::VideoCapsBuilder::new()
        .format(gst_video::VideoFormat::Rgba)
        .width(w)
        .height(h)
        .pixel_aspect_ratio(gst::Fraction::new(1, 1))
        .build();
    let sink = gst_app::AppSink::builder()
        .caps(&caps)
        .max_buffers(1)
        .drop(true)
        .build();

    let on_sample = move |sample: gst::Sample| -> Result<gst::FlowSuccess, gst::FlowError> {
        let frame = to_frame(&sample).ok_or(gst::FlowError::Error)?;
        *frames.lock().unwrap() = Some(frame);
        delivered.fetch_add(1, Ordering::Release);
        ctx.request_repaint();
        Ok(gst::FlowSuccess::Ok)
    };
    let on_preroll = on_sample.clone();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |s| on_sample(s.pull_sample().map_err(|_| gst::FlowError::Eos)?))
            .new_preroll(move |s| on_preroll(s.pull_preroll().map_err(|_| gst::FlowError::Eos)?))
            .build(),
    );

    let convert = gst::ElementFactory::make("videoconvert").build()?;
    let scale = gst::ElementFactory::make("videoscale").build()?;
    let bin = gst::Bin::new();
    bin.add_many([&convert, &scale, sink.upcast_ref()])?;
    gst::Element::link_many([&convert, &scale, sink.upcast_ref()])?;
    let pad = convert.static_pad("sink").context("videoconvert has no sink pad")?;
    bin.add_pad(&gst::GhostPad::with_target(&pad)?)?;
    Ok(bin.upcast())
}

fn preview_size(width: i32, height: i32) -> (i32, i32) {
    let scale = (PREVIEW_MAX as f64 / width.max(height) as f64).min(1.0);
    let even = |v: f64| ((v * scale / 2.0).round() as i32 * 2).max(2);
    (even(width as f64), even(height as f64))
}

/// Copies a frame out of the sample, dropping row padding.
fn to_frame(sample: &gst::Sample) -> Option<Frame> {
    let buffer = sample.buffer()?;
    let info = gst_video::VideoInfo::from_caps(sample.caps()?).ok()?;
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).ok()?;
    let (width, height) = (info.width() as usize, info.height() as usize);
    let stride = frame.plane_stride()[0] as usize;
    let data = frame.plane_data(0).ok()?;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        rgba.extend_from_slice(&data[row * stride..row * stride + width * 4]);
    }
    Some(Frame { width, height, rgba })
}

#[cfg(test)]
mod tests {

    use super::*;
    use tinicut_model::Clip;

    impl Preview {
        /// The width GES has for a clip's picture.
        fn applied_width(&self, layer: usize, clip: usize) -> Option<i32> {
            self.built.clips[layer][clip]
                .child_property("width")
                .and_then(|v| v.get().ok())
        }
    }

    /// Waits for the appsink to deliver a frame.
    fn next_frame(frames: &FrameSlot) -> Frame {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(f) = frames.lock().unwrap().take() {
                return f;
            }
            assert!(Instant::now() < deadline, "no preview frame");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Needs GStreamer and `scripts/make-assets.sh`; skipped without the assets.
    #[test]
    fn preview_delivers_frames_and_applies_edits() {
        let path = crate::repo_root().join("projects/demo.json");
        if !path.with_file_name("../assets/clip1.mp4").exists() {
            eprintln!("skipped: run scripts/make-assets.sh first");
            return;
        }
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let mut project = Project::load(&path).unwrap();
        let frames: FrameSlot = Arc::new(Mutex::new(None));
        let mut preview = Preview::new(&project, frames.clone(), egui::Context::default(), 1.0).unwrap();

        let first = next_frame(&frames);
        assert_eq!((first.width, first.height), (960, 540));
        assert_eq!(first.rgba.len(), 960 * 540 * 4);

        preview.seek(8.0);
        let later = next_frame(&frames);
        assert_ne!(first.rgba, later.rgba, "seeking should change the frame");

        // Live edit: fade the sticker out; the paused frame must change.
        if let Clip::Image(m) = &mut project.layers[1].clips[0] {
            m.alpha = Some(0.0);
        }
        preview.update(&project).unwrap();
        let edited = next_frame(&frames);
        assert_ne!(later.rgba, edited.rgba, "live edit should change the frame");
    }

    /// The text overlay reports the size of what it drew; the canvas box uses it.
    #[test]
    fn text_size_comes_from_what_gstreamer_drew() {
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let mut title = tinicut_model::TextClip::new("Baby Shark", 0.0, 3.0);
        title.font = "Sans Bold 40".into();
        let mut layer = tinicut_model::Layer::new("title");
        layer.clips.push(Clip::Text(title));
        let mut project = Project::default();
        project.layers.push(layer);
        let frames: FrameSlot = Arc::new(Mutex::new(None));
        let mut preview = Preview::new(&project, frames.clone(), egui::Context::default(), 1.0).unwrap();
        next_frame(&frames);
        let drawn = wait_for(|| preview.text_drawn(0, 0)).expect("a measured title");
        assert_eq!(
            (drawn.text.as_str(), drawn.font.as_str()),
            ("Baby Shark", "Sans Bold 40")
        );
        let (w, h) = (drawn.width, drawn.height);
        assert!(w > 200.0 && w < 1280.0 && h > 40.0 && h < 400.0, "{w} x {h}");

        // Twice the font: about twice the size, once the new frame is drawn.
        if let Clip::Text(t) = &mut project.layers[0].clips[0] {
            t.font = "Sans Bold 80".into();
        }
        preview.update(&project).unwrap();
        let bigger =
            wait_for(|| preview.text_drawn(0, 0).filter(|d| d.font == "Sans Bold 80")).expect("measured again");
        assert!((bigger.height / h - 2.0).abs() < 0.3, "{} vs {h}", bigger.height);
    }

    /// Polls `f` (with the preview's bus handled) until it gives a value, for up to 5 s.
    fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Some(v) = f() {
                return Some(v);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// A drag edits the project every frame (~60 Hz); the paused picture must keep
    /// following it, not only show up once the edits stop.
    #[test]
    fn continuous_edits_keep_delivering_frames() {
        let path = crate::repo_root().join("projects/demo.json");
        if !path.with_file_name("../assets/clip1.mp4").exists() {
            eprintln!("skipped: run scripts/make-assets.sh first");
            return;
        }
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let mut project = Project::load(&path).unwrap();
        let frames: FrameSlot = Arc::new(Mutex::new(None));
        let mut preview = Preview::new(&project, frames.clone(), egui::Context::default(), 2.0).unwrap();
        next_frame(&frames);

        // Edit every 16 ms, as a drag does, until 4 frames have come through (or 5 s pass:
        // before the fix, none ever did). ~160 ms per frame here when the machine is idle.
        let (mut delivered, mut width) = (0, 200);
        let deadline = Instant::now() + Duration::from_secs(5);
        while delivered < 4 && Instant::now() < deadline {
            width += 2;
            if let Clip::Image(m) = &mut project.layers[1].clips[0] {
                let r = m.rect.as_mut().unwrap();
                (r.width, r.height) = (width, width * 9 / 16);
            }
            preview.update(&project).unwrap();
            std::thread::sleep(Duration::from_millis(16));
            preview.poll();
            delivered += frames.lock().unwrap().take().is_some() as usize;
        }
        assert!(delivered >= 4, "only {delivered} frames in 5 s of continuous edits");

        // The last edit still lands once the drag stops.
        while preview.refresh_pending() {
            std::thread::sleep(Duration::from_millis(16));
            preview.poll();
        }
        assert_eq!(preview.applied_width(1, 0), Some(width));
    }
}
