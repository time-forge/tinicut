//! CLI: renders a JSON project to MP4.
//!
//! Usage: `tinicut <project.json>`
//! Renders to `output.path` and saves the timeline next to it as `.xges`
//! (openable with `ges-launch-1.0 -l`).

use std::io::Write as _;
use std::path::PathBuf;

use anyhow::{Context, Result};
use ges::prelude::*;
use tinicut_engine::{render, timeline};
use tinicut_model::{Project, Quality};

fn main() -> Result<()> {
    let path: PathBuf = std::env::args()
        .nth(1)
        .map(Into::into)
        .context("usage: tinicut <project.json>")?;

    tinicut_engine::init()?;
    let project = Project::load(&path)?;
    let built = timeline::build(&project)?;

    let out = &project.output.path;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }

    let xges = out.with_extension("xges");
    built
        .timeline
        .save_to_uri(&timeline::file_uri(&xges)?, None::<&ges::Asset>, true)
        .context("saving .xges")?;
    println!("timeline saved: {}", xges.display());

    println!("rendering {} ({}) ...", out.display(), built.timeline.duration());
    let (out_w, out_h, fps) = (project.output.width, project.output.height, project.output.fps);
    let video_kbps = Quality::Standard.video_kbps(out_w, out_h, fps);
    render::render(
        &built.timeline,
        &timeline::file_uri(out)?,
        video_kbps,
        None,
        |pos, dur| {
            let pct = pos.nseconds() as f64 / dur.nseconds().max(1) as f64 * 100.0;
            print!("\r  {pct:5.1}%  {pos} / {dur}");
            std::io::stdout().flush().ok();
        },
    )?;
    println!("\ndone: {}", out.display());
    Ok(())
}
