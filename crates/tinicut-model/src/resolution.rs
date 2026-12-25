//! Export settings: the size to render at (bigger or smaller than the project, sharp at that size) and the quality
//! (the video bitrate that size needs).
//!
//! A size is named by the frame's short side (720p is 1280×720 for a 16:9 project and 720×1280 for a 9:16 one), so
//! the project's shape never changes. [`Project::scaled_to`] moves and resizes what is placed in pixels; titles and
//! clips without a placement already follow the frame size in the engine.

use crate::{MAX_FRAME, Output, Project};

/// The size an export renders at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    /// The project's own size.
    #[default]
    Project,
    Hd,
    FullHd,
    Qhd,
    Uhd,
}

impl Resolution {
    pub const ALL: [Resolution; 5] = [Self::Project, Self::Hd, Self::FullHd, Self::Qhd, Self::Uhd];

    /// The name agents use (`"project"`, `"720p"`, `"1080p"`, `"2k"`, `"4k"`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Hd => "720p",
            Self::FullHd => "1080p",
            Self::Qhd => "2k",
            Self::Uhd => "4k",
        }
    }

    /// The name people read in the export dialog.
    pub fn label(self) -> &'static str {
        match self {
            Self::Project => "Project size",
            Self::Hd => "HD 720p",
            Self::FullHd => "Full HD 1080p",
            Self::Qhd => "2K 1440p",
            Self::Uhd => "4K 2160p",
        }
    }

    /// Reads [`name`](Self::name), case ignored.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL.into_iter().find(|r| r.name().eq_ignore_ascii_case(name))
    }

    /// `"project, 720p, 1080p, 2k, 4k"`, for messages.
    pub fn names() -> String {
        Self::ALL.map(Self::name).join(", ")
    }

    /// The frame's short side, or `None` for the project's own size.
    pub fn short_side(self) -> Option<i32> {
        match self {
            Self::Project => None,
            Self::Hd => Some(720),
            Self::FullHd => Some(1080),
            Self::Qhd => Some(1440),
            Self::Uhd => Some(2160),
        }
    }

    /// Width and height for a project of this `output` size: same shape, even numbers (video encoders need them).
    pub fn size(self, output: &Output) -> (i32, i32) {
        let Some(short) = self.short_side() else {
            return (output.width, output.height);
        };
        let scale = f64::from(short) / f64::from(output.width.min(output.height).max(1));
        let even = |side: i32| ((f64::from(side) * scale / 2.0).round() as i32 * 2).max(2);
        (even(output.width), even(output.height))
    }

    /// Whether this size stays within the frame limit for `output` (a very wide project has no 4K).
    pub fn fits(self, output: &Output) -> bool {
        let (width, height) = self.size(output);
        width <= MAX_FRAME && height <= MAX_FRAME
    }
}

/// How much data the video gets: more is sharper in fast or detailed scenes, and a bigger file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// Good for sharing and the web.
    #[default]
    Standard,
    /// About 1.5 times the data: for editing further or archiving.
    High,
}

/// Video bitrate (kbit/s) per pixel of a 30 fps frame at standard quality: 12 Mbit/s for 1080p, 48 for 4K.
const KBPS_PER_PIXEL: f64 = 12_000.0 / (1920.0 * 1080.0);
/// The least a video gets, however small.
pub const MIN_VIDEO_KBPS: u32 = 1_000;

impl Quality {
    pub const ALL: [Quality; 2] = [Self::Standard, Self::High];

    /// The name agents use (`"standard"`, `"high"`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::High => "high",
        }
    }

    /// The name people read in the export dialog.
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::High => "High",
        }
    }

    /// Reads [`name`](Self::name), case ignored.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL.into_iter().find(|q| q.name().eq_ignore_ascii_case(name))
    }

    /// `"standard, high"`, for messages.
    pub fn names() -> String {
        Self::ALL.map(Self::name).join(", ")
    }

    /// The H.264 video bitrate in kbit/s for a `width`×`height` frame at `fps`: it grows with the pixels, by half
    /// again above 30 fps, and by half again at high quality; rounded to 100.
    pub fn video_kbps(self, width: i32, height: i32, fps: i32) -> u32 {
        let pixels = f64::from(width.max(0)) * f64::from(height.max(0));
        let motion = if fps > 30 { 1.5 } else { 1.0 };
        let quality = match self {
            Self::Standard => 1.0,
            Self::High => 1.5,
        };
        let kbps = (pixels * KBPS_PER_PIXEL * motion * quality / 100.0).round() * 100.0;
        (kbps.min(f64::from(u32::MAX)) as u32).max(MIN_VIDEO_KBPS)
    }
}

impl Project {
    /// This project made for a `width`×`height` frame: placements scaled to match, the rest unchanged.
    pub fn scaled_to(&self, width: i32, height: i32) -> Project {
        let mut project = self.clone();
        let sx = f64::from(width) / f64::from(self.output.width.max(1));
        let sy = f64::from(height) / f64::from(self.output.height.max(1));
        let scale = |v: i32, s: f64| (f64::from(v) * s).round() as i32;
        for clip in project.layers.iter_mut().flat_map(|l| l.clips.iter_mut()) {
            if let Some(r) = clip.media_mut().and_then(|m| m.rect.as_mut()) {
                r.x = scale(r.x, sx);
                r.y = scale(r.y, sy);
                r.width = scale(r.width, sx);
                r.height = scale(r.height, sy);
            }
        }
        project.output.width = width;
        project.output.height = height;
        project
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Layer, MediaClip, Rect, TextClip};

    fn output(width: i32, height: i32) -> Output {
        Output {
            width,
            height,
            ..Project::default().output
        }
    }

    #[test]
    fn sizes_keep_the_projects_shape() {
        let wide = output(1280, 720);
        assert_eq!(Resolution::Project.size(&wide), (1280, 720));
        assert_eq!(Resolution::FullHd.size(&wide), (1920, 1080));
        assert_eq!(Resolution::Qhd.size(&wide), (2560, 1440));
        assert_eq!(Resolution::Uhd.size(&wide), (3840, 2160));
        let tall = output(1080, 1920);
        assert_eq!(Resolution::Hd.size(&tall), (720, 1280));
        assert_eq!(Resolution::Uhd.size(&tall), (2160, 3840));
        assert_eq!(Resolution::Hd.size(&output(1000, 1000)), (720, 720));
        // 4:3 at 720p is 960×720; an odd shape rounds to even numbers.
        assert_eq!(Resolution::Hd.size(&output(320, 240)), (960, 720));
        assert_eq!(Resolution::FullHd.size(&output(1001, 700)), (1544, 1080));
    }

    #[test]
    fn a_size_past_the_frame_limit_does_not_fit() {
        assert!(Resolution::Uhd.fits(&output(1920, 1080)));
        let banner = output(7680, 720);
        assert!(Resolution::Project.fits(&banner));
        assert!(!Resolution::FullHd.fits(&banner), "would be 11520 wide, past MAX_FRAME");
    }

    #[test]
    fn names_round_trip() {
        for r in Resolution::ALL {
            assert_eq!(Resolution::from_name(r.name()), Some(r));
        }
        assert_eq!(Resolution::from_name(" 4K "), Some(Resolution::Uhd));
        assert_eq!(Resolution::from_name("8k"), None);
        assert_eq!(Resolution::names(), "project, 720p, 1080p, 2k, 4k");
    }

    #[test]
    fn the_bitrate_grows_with_the_size_the_frame_rate_and_the_quality() {
        let standard = |w, h, fps| Quality::Standard.video_kbps(w, h, fps);
        assert_eq!(standard(1920, 1080, 30), 12_000);
        assert_eq!(standard(1280, 720, 30), 5_300);
        assert_eq!(standard(3840, 2160, 30), 48_000);
        assert_eq!(standard(2160, 3840, 25), 48_000, "portrait: the same pixels");
        assert_eq!(standard(1920, 1080, 60), 18_000);
        assert_eq!(Quality::High.video_kbps(1920, 1080, 30), 18_000);
        assert_eq!(standard(320, 240, 30), MIN_VIDEO_KBPS);
    }

    #[test]
    fn quality_names_round_trip() {
        for q in Quality::ALL {
            assert_eq!(Quality::from_name(q.name()), Some(q));
        }
        assert_eq!(Quality::from_name("HIGH"), Some(Quality::High));
        assert_eq!(Quality::from_name("ultra"), None);
    }

    #[test]
    fn scaling_moves_and_resizes_placed_clips_only() {
        let mut project = Project::default();
        project.output.width = 1280;
        project.output.height = 720;
        let mut layer = Layer::new("main");
        let mut placed = MediaClip::new("/a.mp4".into(), 0.0, 5.0);
        placed.rect = Some(Rect {
            x: 10,
            y: -20,
            width: 640,
            height: 361,
        });
        layer.clips.push(Clip::Video(placed));
        layer.clips.push(Clip::Image(MediaClip::new("/b.png".into(), 5.0, 2.0)));
        layer.clips.push(Clip::Text(TextClip::new("Hi", 0.0, 2.0)));
        project.layers.push(layer);

        let big = project.scaled_to(3840, 2160);
        assert_eq!((big.output.width, big.output.height), (3840, 2160));
        let clips = &big.layers[0].clips;
        assert_eq!(
            clips[0].media().unwrap().rect,
            Some(Rect {
                x: 30,
                y: -60,
                width: 1920,
                height: 1083
            })
        );
        assert_eq!(
            clips[1], project.layers[0].clips[1],
            "no placement: the engine fits it to the frame"
        );
        assert_eq!(
            clips[2], project.layers[0].clips[2],
            "titles follow the frame size by themselves"
        );
        assert_eq!(big.output.fps, project.output.fps);
        assert_eq!(project.scaled_to(1280, 720), project);
    }
}
