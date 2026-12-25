//! Builds a GES timeline from a [`Project`] and keeps it in sync with edits.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ges::prelude::*;

use tinicut_model::{Clip, MediaClip, Output, Project, Rect, TextClip};

pub fn secs(s: f64) -> gst::ClockTime {
    gst::ClockTime::from_nseconds((s.max(0.0) * 1_000_000_000.0).round() as u64)
}

pub fn to_secs(t: gst::ClockTime) -> f64 {
    t.nseconds() as f64 / 1_000_000_000.0
}

pub fn file_uri(path: &Path) -> Result<String> {
    let abs = std::path::absolute(path)?;
    gst::glib::filename_to_uri(&abs, None)
        .map(|u| u.to_string())
        .map_err(|e| anyhow!("bad path {}: {e}", abs.display()))
}

/// Media duration in seconds (None for still images).
pub fn probe_duration(path: &Path) -> Result<Option<f64>> {
    let asset =
        ges::UriClipAsset::request_sync(&file_uri(path)?).with_context(|| format!("loading {}", path.display()))?;
    if ges::prelude::UriClipAssetExt::is_image(&asset) {
        return Ok(None);
    }
    Ok(ges::prelude::UriClipAssetExt::duration(&asset).map(to_secs))
}

/// Whether the media has a sound track.
pub fn has_audio(path: &Path) -> Result<bool> {
    let asset =
        ges::UriClipAsset::request_sync(&file_uri(path)?).with_context(|| format!("loading {}", path.display()))?;
    Ok(!ges::prelude::UriClipAssetExt::info(&asset).audio_streams().is_empty())
}

/// A GES timeline plus the GES clip for each project clip (`clips[layer][clip]`).
pub struct Built {
    pub timeline: ges::Timeline,
    pub clips: Vec<Vec<ges::Clip>>,
}

pub fn build(project: &Project) -> Result<Built> {
    check(project)?;
    let timeline = ges::Timeline::new_audio_video();

    // Fix the output frame size / rate on the video track.
    let out = &project.output;
    let caps = gst::Caps::builder("video/x-raw")
        .field("width", out.width)
        .field("height", out.height)
        .field("framerate", gst::Fraction::new(out.fps, 1))
        .build();
    for track in timeline.tracks() {
        if track.track_type() == ges::TrackType::VIDEO {
            track.set_restriction_caps(&caps);
        }
    }

    // GES draws the layer with the lowest priority on top, and append_layer()
    // hands out increasing priorities. Create all layers first, then map the
    // project's bottom-to-top order onto them in reverse.
    let ges_layers: Vec<ges::Layer> = project.layers.iter().map(|_| timeline.append_layer()).collect();
    let n = ges_layers.len();

    let mut clips = Vec::with_capacity(n);
    for (i, layer) in project.layers.iter().enumerate() {
        let ges_layer = &ges_layers[n - 1 - i];
        ges_layer.set_auto_transition(layer.auto_transition);
        set_layer_tracks(&timeline, ges_layer, layer);
        let mut row = Vec::with_capacity(layer.clips.len());
        for clip in &layer.clips {
            let ges_clip = add_clip(ges_layer, clip, layer.hidden, out)
                .with_context(|| format!("layer {} ({})", i + 1, layer.name))?;
            row.push(ges_clip);
        }
        clips.push(row);
    }

    timeline.commit_sync();
    Ok(Built { timeline, clips })
}

/// Muted layers render no audio. (Hidden layers are handled per clip with
/// alpha 0: deactivating a layer for the video track crashes GES 1.28.)
fn set_layer_tracks(timeline: &ges::Timeline, ges_layer: &ges::Layer, layer: &tinicut_model::Layer) {
    if !layer.muted {
        return;
    }
    let audio: Vec<ges::Track> = timeline
        .tracks()
        .into_iter()
        .filter(|t| t.track_type() == ges::TrackType::AUDIO)
        .collect();
    ges_layer.set_active_for_tracks(false, &audio);
}

/// True when `b` can be applied to a timeline built from `a` with [`apply`],
/// i.e. only times and clip properties changed, not which clips exist.
pub fn same_structure(a: &Project, b: &Project) -> bool {
    a.output == b.output
        && a.layers.len() == b.layers.len()
        && a.layers.iter().zip(&b.layers).all(|(la, lb)| {
            la.auto_transition == lb.auto_transition
                && la.hidden == lb.hidden
                && la.muted == lb.muted
                && la.clips.len() == lb.clips.len()
                && la.clips.iter().zip(&lb.clips).all(|(ca, cb)| {
                    ca.kind() == cb.kind()
                        && match (ca.media(), cb.media()) {
                            (Some(ma), Some(mb)) => {
                                // A rotation adds an effect; changing its angle does not.
                                ma.path == mb.path
                                    && ma.effects == mb.effects
                                    && ma.rotation.is_some() == mb.rotation.is_some()
                            }
                            _ => true,
                        }
                })
        })
}

/// The barrier for projects from outside (files, a shared library, agents): the model's limits, then every effect
/// description, before any of it reaches GES.
fn check(project: &Project) -> Result<()> {
    project.validate()?;
    for clip in project.layers.iter().flat_map(|l| &l.clips) {
        for desc in clip.media().map(|m| m.effects.as_slice()).unwrap_or_default() {
            crate::effects::check(desc)?;
        }
    }
    Ok(())
}

/// Pushes clip times and properties from `project` into an existing timeline
/// (see [`same_structure`]). Call `timeline.commit()` afterwards.
pub fn apply(built: &Built, project: &Project) -> Result<()> {
    check(project)?;
    for (layer, row) in project.layers.iter().zip(&built.clips) {
        for (clip, ges_clip) in layer.clips.iter().zip(row) {
            apply_clip(ges_clip, clip, layer.hidden, &project.output)?;
        }
    }
    Ok(())
}

fn add_clip(layer: &ges::Layer, clip: &Clip, hidden: bool, out: &Output) -> Result<ges::Clip> {
    let ges_clip = match clip {
        Clip::Video(m) | Clip::Image(m) => {
            let ges_clip = add_media(layer, m, ges::TrackType::UNKNOWN)?;
            if m.rotation.is_some() {
                add_rotation(&ges_clip)?;
            }
            ges_clip
        }
        Clip::Audio(m) => add_media(layer, m, ges::TrackType::AUDIO)?,
        Clip::Text(t) => add_text(layer, t)?,
    };
    apply_clip(&ges_clip, clip, hidden, out)?;
    Ok(ges_clip)
}

/// The picture's own size, from the media's discoverer info.
fn native_size(clip: &ges::Clip) -> Option<(f64, f64)> {
    let asset = clip.asset()?.downcast::<ges::UriClipAsset>().ok()?;
    let info = ges::prelude::UriClipAssetExt::info(&asset);
    let video = info.video_streams().into_iter().next()?;
    Some((video.width() as f64, video.height() as f64)).filter(|(w, h)| *w > 0.0 && *h > 0.0)
}

/// Transparent padding on each side (left/right, top/bottom) that turns a
/// `w`x`h` picture into a square as wide as its diagonal, so it can turn
/// freely without losing its corners.
pub fn rotation_padding(w: f64, h: f64) -> (f64, f64) {
    let side = w.hypot(h).ceil();
    (((side - w) / 2.0).ceil(), ((side - h) / 2.0).ceil())
}

/// GES has no rotation property, so a rotated picture gets an effect: pad it to
/// its diagonal with transparent borders, then turn it (`rotate`, angle set in
/// [`apply_clip`]). Off-edge pixels are clamped to the transparent border.
fn add_rotation(clip: &ges::Clip) -> Result<()> {
    let (w, h) = native_size(clip).context("unknown picture size, cannot rotate")?;
    let (px, py) = rotation_padding(w, h);
    let desc = format!(
        "videoconvert ! video/x-raw,format=AYUV ! videobox autocrop=false left={l} right={l} top={t} bottom={t} \
         border-alpha=0 ! rotate off-edge-pixels=clamp",
        l = -px,
        t = -py,
    );
    let effect = ges::Effect::new(&desc).context("rotation effect (needs `rotate` from gst-plugins-bad)")?;
    clip.add(&effect).context("adding rotation")?;
    Ok(())
}

/// Where to place a picture on the output frame: its own rect, or GES's default
/// (fit inside the frame, centered).
fn placement(clip: &ges::Clip, m: &MediaClip, out: &Output) -> Option<Rect> {
    m.rect.or_else(|| {
        let (w, h) = native_size(clip)?;
        let s = (out.width as f64 / w).min(out.height as f64 / h);
        let (fw, fh) = (w * s, h * s);
        Some(Rect {
            x: ((out.width as f64 - fw) / 2.0).round() as i32,
            y: ((out.height as f64 - fh) / 2.0).round() as i32,
            width: fw.round() as i32,
            height: fh.round() as i32,
        })
    })
}

/// The rect a rotated picture's padded square takes so that the picture itself
/// fills `r` (before turning): the padding is scaled like the picture.
pub fn padded_rect(r: Rect, (w, h): (f64, f64)) -> Rect {
    let (px, py) = rotation_padding(w, h);
    let (sx, sy) = (r.width as f64 / w, r.height as f64 / h);
    let (pw, ph) = ((w + 2.0 * px) * sx, (h + 2.0 * py) * sy);
    let (cx, cy) = (r.x as f64 + r.width as f64 / 2.0, r.y as f64 + r.height as f64 / 2.0);
    Rect {
        x: (cx - pw / 2.0).round() as i32,
        y: (cy - ph / 2.0).round() as i32,
        width: pw.round() as i32,
        height: ph.round() as i32,
    }
}

fn add_media(layer: &ges::Layer, m: &MediaClip, tracks: ges::TrackType) -> Result<ges::Clip> {
    let uri = file_uri(&m.path)?;
    let asset = ges::UriClipAsset::request_sync(&uri).with_context(|| format!("loading {}", m.path.display()))?;

    let clip = layer
        .add_asset(&asset, secs(m.start), secs(m.inpoint), secs(m.duration), tracks)
        .with_context(|| format!("adding {}", m.path.display()))?;

    for desc in &m.effects {
        let effect = ges::Effect::new(desc).with_context(|| format!("effect `{desc}`"))?;
        clip.add(&effect).with_context(|| format!("adding effect `{desc}`"))?;
    }
    Ok(clip)
}

/// Text is a full-frame `TitleClip` with a transparent background, so it is
/// composited like any other layer. (`TextOverlayClip` is an operation and gets
/// attached to the clip underneath it, inheriting that clip's size and position.)
fn add_text(layer: &ges::Layer, t: &TextClip) -> Result<ges::Clip> {
    let clip = ges::TitleClip::new().context("creating text clip")?;
    clip.set_start(secs(t.start));
    clip.set_duration(secs(t.duration));
    layer.add_clip(&clip).context("adding text clip")?;
    Ok(clip.upcast())
}

fn apply_clip(ges_clip: &ges::Clip, clip: &Clip, hidden: bool, out: &Output) -> Result<()> {
    let (start, duration) = clip.span();
    let inpoint = clip
        .media()
        .filter(|_| !matches!(clip, Clip::Image(_)))
        .map(|m| m.inpoint);
    set_times(ges_clip, secs(start), inpoint.map(secs), secs(duration))?;

    match clip {
        Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => {
            let rect = match (m.rotation, matches!(clip, Clip::Audio(_))) {
                (Some(degrees), false) => {
                    // `rotate` turns counter-clockwise for positive angles.
                    ges_clip
                        .set_child_property("angle", (-degrees).to_radians().to_value())
                        .map_err(|e| anyhow!("setting the rotation: {e}"))?;
                    let size = native_size(ges_clip).context("unknown picture size, cannot rotate")?;
                    placement(ges_clip, m, out).map(|r| padded_rect(r, size))
                }
                _ => m.rect,
            };
            if let Some(r) = rect {
                set_child(ges_clip, "posx", r.x)?;
                set_child(ges_clip, "posy", r.y)?;
                set_child(ges_clip, "width", r.width)?;
                set_child(ges_clip, "height", r.height)?;
            }
            if hidden {
                set_child(ges_clip, "alpha", 0.0f64)?;
            } else if let Some(alpha) = m.alpha {
                set_child(ges_clip, "alpha", alpha.clamp(0.0, 1.0))?;
            }
            if let Some(volume) = m.volume {
                set_child(ges_clip, "volume", volume.max(0.0))?;
            }
        }
        Clip::Text(t) => {
            let source = ges_clip
                .children(false)
                .into_iter()
                .find_map(|c| c.downcast::<ges::TitleSource>().ok())
                .context("text clip has no title source")?;
            source.set_text(Some(&t.text));
            source.set_font_desc(Some(&t.font));
            source.set_text_color(t.color);
            source.set_background_color(0x0000_0000);
            source.set_halignment(ges::TextHAlign::Position);
            source.set_valignment(ges::TextVAlign::Position);
            source.set_xpos(t.x);
            source.set_ypos(t.y);
            if hidden {
                set_child(ges_clip, "alpha", 0.0f64)?;
            }
        }
    }
    Ok(())
}

/// Sets start / inpoint / duration, only where they changed. Inpoint and
/// duration are bounded together by the media length, so if one order is
/// rejected the other is tried.
fn set_times(
    clip: &ges::Clip,
    start: gst::ClockTime,
    inpoint: Option<gst::ClockTime>,
    duration: gst::ClockTime,
) -> Result<()> {
    if clip.start() != start && !clip.set_start(start) {
        bail!("cannot move clip to {start}");
    }
    let inpoint_ok = |c: &ges::Clip| inpoint.is_none_or(|i| c.inpoint() == i || c.set_inpoint(i));
    let duration_ok = |c: &ges::Clip| c.duration() == duration || c.set_duration(duration);
    if !(duration_ok(clip) && inpoint_ok(clip)) && !(inpoint_ok(clip) && duration_ok(clip)) {
        bail!("cannot set clip length to {duration} (longer than the media?)");
    }
    Ok(())
}

/// Sets a child property (e.g. `posx`, `alpha`, `volume`) if the clip has it:
/// images have no `volume`, audio clips have no `posx`.
fn set_child<V: ToValue>(clip: &ges::Clip, name: &str, value: V) -> Result<()> {
    if clip.lookup_child(name).is_none() {
        return Ok(());
    }
    clip.set_child_property(name, value.to_value())
        .map_err(|e| anyhow!("setting `{name}`: {e}"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use tinicut_model::Layer;

    /// The repository root, where `assets/` lives.
    fn repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A project with one video clip that uses `effect`. The file does not exist: the check must come first.
    fn with_effect(effect: &str) -> Project {
        let mut project = Project::default();
        let mut clip = MediaClip::new("/nonexistent/clip.mp4".into(), 0.0, 2.0);
        clip.effects = vec![effect.into()];
        project.layers.push(Layer::new("v"));
        project.layers[0].clips.push(Clip::Video(clip));
        project
    }

    #[test]
    fn build_refuses_effects_that_could_write_files() {
        crate::init().unwrap();
        let err = build(&with_effect("filesink location=/tmp/tinicut-sec01"))
            .err()
            .expect("refused");
        assert!(format!("{err:#}").contains("not an allowed effect"), "{err:#}");
    }

    #[test]
    fn build_refuses_projects_past_the_limits() {
        crate::init().unwrap();
        let mut project = with_effect("agingtv");
        project.output.width = 100_000;
        let err = build(&project).err().expect("refused");
        assert!(format!("{err:#}").contains("output size"), "{err:#}");
    }

    #[test]
    fn padding_makes_a_square_as_wide_as_the_diagonal() {
        // 320x180: diagonal 367.2 -> 368 wide.
        assert_eq!(rotation_padding(320.0, 180.0), (24.0, 94.0));
        let r = padded_rect(
            Rect {
                x: 100,
                y: 100,
                width: 640,
                height: 360,
            },
            (320.0, 180.0),
        );
        // Twice the native size, same center (420, 280).
        assert_eq!(
            r,
            Rect {
                x: 52,
                y: -88,
                width: 736,
                height: 736
            }
        );
    }

    /// Needs GStreamer (with gst-plugins-bad) and `scripts/make-assets.sh`.
    #[test]
    fn rotation_adds_an_effect_and_turns_live() {
        let logo = repo_root().join("assets/logo.png");
        if !logo.exists() {
            eprintln!("skipped: run scripts/make-assets.sh first");
            return;
        }
        crate::init().unwrap();
        let mut clip = MediaClip::new(logo, 0.0, 2.0);
        clip.rect = Some(Rect {
            x: 940,
            y: 20,
            width: 320,
            height: 180,
        });
        clip.rotation = Some(30.0);
        let mut layer = Layer::new("logo");
        layer.clips.push(Clip::Image(clip));
        let mut project = Project::default();
        project.layers.push(layer);

        let built = build(&project).unwrap();
        let ges_clip = &built.clips[0][0];
        let get = |name: &str| ges_clip.child_property(name).unwrap();
        // Clockwise in the project, counter-clockwise for `rotate`.
        assert!((get("angle").get::<f64>().unwrap() + 30f64.to_radians()).abs() < 1e-9);
        // The padded square (368x368) is centered where the logo was.
        assert_eq!(get("posx").get::<i32>().unwrap(), 940 + 160 - 184);
        assert_eq!(get("width").get::<i32>().unwrap(), 368);

        // A new angle keeps the structure and is applied in place.
        let mut turned = project.clone();
        if let Clip::Image(m) = &mut turned.layers[0].clips[0] {
            m.rotation = Some(-45.0);
        }
        assert!(same_structure(&project, &turned));
        apply(&built, &turned).unwrap();
        assert!((get("angle").get::<f64>().unwrap() - 45f64.to_radians()).abs() < 1e-9);

        // Removing the rotation removes the effect: a rebuild.
        if let Clip::Image(m) = &mut turned.layers[0].clips[0] {
            m.rotation = None;
        }
        assert!(!same_structure(&project, &turned));
    }

    /// Needs GStreamer and `scripts/make-assets.sh`.
    #[test]
    fn extracted_audio_builds_and_the_video_is_muted() {
        let assets = repo_root().join("assets");
        if !assets.join("clip1.mp4").exists() {
            eprintln!("skipped: run scripts/make-assets.sh first");
            return;
        }
        crate::init().unwrap();
        assert!(has_audio(&assets.join("clip1.mp4")).unwrap());
        assert!(!has_audio(&assets.join("logo.png")).unwrap());

        let mut video = MediaClip::new(assets.join("clip1.mp4"), 0.5, 3.0);
        video.inpoint = 1.0;
        let mut layer = Layer::new("main");
        layer.clips.push(Clip::Video(video));
        let mut project = Project::default();
        project.layers.push(layer);
        assert_eq!(project.extract_audio(0, 0), Some((0, 0)));

        let built = build(&project).unwrap();
        let audio = &built.clips[0][0];
        let tracks: Vec<_> = audio
            .children(false)
            .into_iter()
            .filter_map(|c| c.downcast::<ges::TrackElement>().ok())
            .map(|t| t.track_type())
            .collect();
        assert_eq!(tracks, [ges::TrackType::AUDIO], "audio only");
        assert_eq!((audio.start(), audio.inpoint()), (secs(0.5), secs(1.0)));
        let muted: f64 = built.clips[1][0].child_property("volume").unwrap().get().unwrap();
        assert_eq!(muted, 0.0);
    }
}
