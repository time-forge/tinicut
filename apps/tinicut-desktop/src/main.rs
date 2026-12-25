//! TiniCut desktop: a multi-layer video editor on GES + egui.
//!
//! Usage: `tinicut-desktop [project.json]`
//!
//! Projects live in a SQLite database (see `storage.rs`); a .json given on the
//! command line is imported into it and opened.

mod agent;
mod agent_requests;
mod app;
mod canvas;
mod export;
mod export_dialog;
mod history;
mod home;
mod inspector;
mod library;
mod media;
mod preview;
mod storage;
mod theme;
mod timeline_view;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if let Err(e) = tinicut_engine::init() {
        eprintln!("GStreamer init failed: {e}");
        std::process::exit(1);
    }
    let project_path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let db = storage::Storage::default_path();
    let storage = match storage::Storage::open(&db) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("Project library unavailable ({e:#}); working with .json files only.");
            None
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TiniCut")
            .with_inner_size([1600.0, 1000.0])
            .with_min_inner_size([1100.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "TiniCut",
        options,
        Box::new(move |cc| Ok(Box::new(app::StudioApp::new(cc, storage, project_path)))),
    )
}

/// The repository root, where `assets/` and `projects/` live (for tests).
#[cfg(test)]
pub fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Held by tests that run real GStreamer pipelines (preview, export): run in
/// parallel they compete for the decoders and time out on a busy machine.
#[cfg(test)]
pub fn gst_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
