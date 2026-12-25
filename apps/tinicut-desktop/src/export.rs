//! Background MP4 export. The worker builds its own GES timeline on its own
//! thread (GES objects stay on the thread that created them).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui;
use tinicut_engine::{render, timeline};
use tinicut_model::Project;

/// Extension of exported files (MP4: H.264 + AAC).
pub const EXPORT_EXTENSION: &str = "mp4";

pub struct ExportJob {
    pub path: PathBuf,
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<(), String>>>>,
}

impl ExportJob {
    /// Renders `project` to `path` with `video_kbps` (kbit/s) for the picture, on its own thread.
    pub fn start(project: &Project, path: PathBuf, video_kbps: u32, ctx: egui::Context) -> Self {
        let progress = Arc::new(AtomicU32::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));

        let mut project = project.clone();
        project.output.path = path.clone();
        let (p, c, r) = (progress.clone(), cancel.clone(), result.clone());
        std::thread::spawn(move || {
            let outcome = (|| -> anyhow::Result<()> {
                let built = timeline::build(&project)?;
                // GStreamer's file sink does not create folders.
                if let Some(dir) = project.output.path.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| anyhow::anyhow!("creating the folder {}: {e}", dir.display()))?;
                }
                let uri = timeline::file_uri(&project.output.path)?;
                render::render(&built.timeline, &uri, video_kbps, Some(c), |pos, dur| {
                    let permille = pos.nseconds() * 1000 / dur.nseconds().max(1);
                    p.store(permille.min(1000) as u32, Ordering::Relaxed);
                    ctx.request_repaint();
                })
            })();
            *r.lock().unwrap() = Some(outcome.map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });

        Self {
            path,
            progress,
            cancel,
            result,
        }
    }

    /// 0.0..=1.0
    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// `Some` once the export finished (or failed).
    pub fn finished(&self) -> Option<Result<(), String>> {
        self.result.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// Needs GStreamer and `scripts/make-assets.sh`; skipped without the assets.
    #[test]
    fn exports_on_a_worker_thread() {
        let dir = crate::repo_root();
        if !dir.join("assets/clip1.mp4").exists() {
            eprintln!("skipped: run scripts/make-assets.sh first");
            return;
        }
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let project = Project::load(&dir.join("projects/demo.json")).unwrap();
        // A folder that does not exist yet (as `out/` on a fresh checkout): the export creates it.
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("new-folder/test-export.mp4");

        let job = ExportJob::start(&project, out.clone(), 2_000, egui::Context::default());
        let deadline = Instant::now() + Duration::from_secs(120);
        let result = loop {
            if let Some(r) = job.finished() {
                break r;
            }
            assert!(Instant::now() < deadline, "export timed out");
            std::thread::sleep(Duration::from_millis(100));
        };
        result.unwrap();
        assert_eq!(job.progress(), 1.0);
        assert!(std::fs::metadata(&out).unwrap().len() > 100_000);
    }
}
