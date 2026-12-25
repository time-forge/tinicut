//! Renders a GES timeline to an MP4 file (H.264 + AAC).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use ges::prelude::*;

fn mp4_profile() -> gst_pbutils::EncodingContainerProfile {
    let video = gst_pbutils::EncodingVideoProfile::builder(
        &gst::Caps::builder("video/x-h264").field("profile", "high").build(),
    )
    .presence(1)
    .build();
    let audio = gst_pbutils::EncodingAudioProfile::builder(
        &gst::Caps::builder("audio/mpeg").field("mpegversion", 4i32).build(),
    )
    .presence(1)
    .build();
    gst_pbutils::EncodingContainerProfile::builder(
        &gst::Caps::builder("video/quicktime").field("variant", "iso").build(),
    )
    .name("mp4")
    .add_profile(video)
    .add_profile(audio)
    .build()
}

/// Renders `timeline` to `out_uri`, blocking until done.
/// `progress(position, duration)` is called about twice a second; setting
/// `cancel` stops the render and returns an error.
pub fn render(
    timeline: &ges::Timeline,
    out_uri: &str,
    cancel: Option<Arc<AtomicBool>>,
    mut progress: impl FnMut(gst::ClockTime, gst::ClockTime),
) -> Result<()> {
    let duration = timeline.duration();
    if duration.is_zero() {
        bail!("timeline is empty");
    }

    let pipeline = ges::Pipeline::new();
    pipeline.set_timeline(timeline)?;
    pipeline.set_render_settings(out_uri, &mp4_profile())?;
    pipeline.set_mode(ges::PipelineFlags::RENDER)?;
    pipeline.set_state(gst::State::Playing)?;
    let bus = pipeline.bus().context("pipeline has no bus")?;

    let result = loop {
        if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            break Err(anyhow!("export cancelled"));
        }
        let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(500)) else {
            if let Some(pos) = pipeline.query_position::<gst::ClockTime>() {
                progress(pos, duration);
            }
            continue;
        };
        use gst::MessageView;
        match msg.view() {
            MessageView::Eos(..) => {
                progress(duration, duration);
                break Ok(());
            }
            MessageView::Error(err) => {
                break Err(anyhow!(
                    "{} ({})",
                    err.error(),
                    err.debug().map(|d| d.to_string()).unwrap_or_default()
                ));
            }
            _ => {}
        }
    };
    pipeline.set_state(gst::State::Null)?;
    result
}
