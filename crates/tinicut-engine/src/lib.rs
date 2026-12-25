//! TiniCut's media engine on GStreamer Editing Services: builds a GES timeline
//! from a [`tinicut_model::Project`], keeps it in sync with edits, and renders it.

pub mod effects;
pub mod render;
pub mod timeline;

/// Initializes GStreamer and GES. Call once, from the thread that will use GES.
pub fn init() -> anyhow::Result<()> {
    gst::init()?;
    ges::init()?;
    Ok(())
}
