//! Renders a GES timeline to an MP4 file (H.264 + AAC).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use ges::prelude::*;

/// H.264 encoders GStreamer may pick, and the bitrate property each takes. Which one runs depends on the machine
/// (VideoToolbox on a Mac, x264 on Linux), so each gets the bitrate in its own unit.
const ENCODER_BITRATES: &[(&str, BitrateUnit)] = &[
    ("x264enc", BitrateUnit::Kbps),
    ("vtenc_h264", BitrateUnit::Kbps),
    ("vtenc_h264_hw", BitrateUnit::Kbps),
    ("openh264enc", BitrateUnit::Bps),
];
/// VideoToolbox ignores `bitrate` in its default average mode (it follows `quality` instead); constant bitrate
/// makes it keep to the bitrate, as x264 does.
const VTENC_RATE_CONTROL_CBR: i32 = 1;

#[derive(Clone, Copy)]
enum BitrateUnit {
    Kbps,
    Bps,
}

/// Properties for whichever H.264 encoder encodebin picks: the video bitrate `video_kbps` (kbit/s).
fn encoder_properties(video_kbps: u32) -> gst_pbutils::ElementProperties {
    let mut map = gst_pbutils::ElementProperties::builder_map();
    for (factory, unit) in ENCODER_BITRATES {
        let bitrate = match unit {
            BitrateUnit::Kbps => video_kbps,
            BitrateUnit::Bps => video_kbps.saturating_mul(1000),
        };
        let item = gst_pbutils::ElementPropertiesMapItem::builder(factory).field("bitrate", bitrate);
        let item = if factory.starts_with("vtenc") {
            item.field("rate-control", VTENC_RATE_CONTROL_CBR)
        } else {
            item
        };
        map = map.item(item.build());
    }
    map.build()
}

fn mp4_profile(video_kbps: u32) -> gst_pbutils::EncodingContainerProfile {
    let video = gst_pbutils::EncodingVideoProfile::builder(
        &gst::Caps::builder("video/x-h264").field("profile", "high").build(),
    )
    .presence(1)
    .element_properties(encoder_properties(video_kbps))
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

/// Renders `timeline` to `out_uri` with `video_kbps` (kbit/s) for the picture, blocking until done.
/// `progress(position, duration)` is called about twice a second; setting
/// `cancel` stops the render and returns an error.
pub fn render(
    timeline: &ges::Timeline,
    out_uri: &str,
    video_kbps: u32,
    cancel: Option<Arc<AtomicBool>>,
    mut progress: impl FnMut(gst::ClockTime, gst::ClockTime),
) -> Result<()> {
    let duration = timeline.duration();
    if duration.is_zero() {
        bail!("timeline is empty");
    }

    let pipeline = ges::Pipeline::new();
    pipeline.set_timeline(timeline)?;
    pipeline.set_render_settings(out_uri, &mp4_profile(video_kbps))?;
    pipeline.set_mode(ges::PipelineFlags::RENDER)?;
    let bus = pipeline.bus().context("pipeline has no bus")?;
    if pipeline.set_state(gst::State::Playing).is_err() {
        // The bus says which element failed and why; the state change error alone does not.
        let detail = bus
            .pop_filtered(&[gst::MessageType::Error])
            .and_then(|msg| match msg.view() {
                gst::MessageView::Error(err) => Some(format!("{}: {}", err.error(), err.debug().unwrap_or_default())),
                _ => None,
            })
            .unwrap_or_else(|| "no detail from GStreamer".into());
        let _ = pipeline.set_state(gst::State::Null);
        bail!("the export pipeline did not start ({detail})");
    }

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

#[cfg(test)]
mod tests {
    use gst_pbutils::prelude::*;

    use super::*;

    #[test]
    fn every_h264_encoder_gets_the_bitrate_in_its_unit() {
        crate::init().unwrap();
        let profile = mp4_profile(12_000);
        let video = profile
            .profiles()
            .into_iter()
            .find(|p| p.is::<gst_pbutils::EncodingVideoProfile>())
            .unwrap();
        let items = video.element_properties().unwrap().map().unwrap();
        let bitrate = |factory: &str| {
            let item = items.iter().find(|i| i.name() == factory).unwrap();
            item.get::<u32>("bitrate").unwrap()
        };
        assert_eq!(bitrate("x264enc"), 12_000);
        assert_eq!(bitrate("vtenc_h264"), 12_000);
        assert_eq!(bitrate("openh264enc"), 12_000_000, "bits per second");
        let vtenc = items.iter().find(|i| i.name() == "vtenc_h264").unwrap();
        assert_eq!(
            vtenc.get::<i32>("rate-control"),
            Ok(VTENC_RATE_CONTROL_CBR),
            "or it ignores the bitrate"
        );
    }
}
