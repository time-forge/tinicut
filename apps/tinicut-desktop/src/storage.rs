//! The app's link to `tinicut-store` (SQLite): a blocking wrapper around the async
//! `StudioService`, and the mapping between the editor's `Project` and the store's requests.
//!
//! SQLite answers in about a millisecond, so calls simply block the UI thread.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use tinicut_model::{Clip, ClipKind, Project, kind_for_path};
use tinicut_store::requests::{FormatInput, MediaInput, SaveProjectRequest};
use tinicut_store::{MediaKind, MediaProbe, ProjectDetails, StudioService};

use crate::media::MediaCache;

pub struct Storage {
    rt: tokio::runtime::Runtime,
    svc: Arc<dyn StudioService>,
    /// Where the database lives, for display.
    pub path: PathBuf,
}

impl Storage {
    /// `$TINICUT_DB`, else `<data dir>/tinicut/tinicut.db`
    /// (`~/Library/Application Support/tinicut/tinicut.db` on macOS).
    pub fn default_path() -> PathBuf {
        if let Some(p) = std::env::var_os("TINICUT_DB") {
            return p.into();
        }
        dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("tinicut/tinicut.db")
    }

    /// Opens (creating if needed) and migrates the database file.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("tinicut-store")
            .enable_all()
            .build()?;
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let svc = rt
            .block_on(tinicut_store::bootstrap::open(&url))
            .with_context(|| format!("opening {}", path.display()))?;
        Ok(Self {
            rt,
            svc,
            path: path.to_owned(),
        })
    }

    pub fn svc(&self) -> &dyn StudioService {
        self.svc.as_ref()
    }

    /// Runs one service call to completion.
    pub fn block<T>(&self, call: impl Future<Output = kernel::AppResult<T>>) -> Result<T> {
        self.rt.block_on(call).map_err(|e| anyhow::anyhow!("{}", e.message))
    }
}

/// The editor's project as a save request: timeline JSON (without the bin, which the store
/// keeps in `project_media`), list fields, and the bin with what probing found so far.
pub fn save_request(project: &Project, media: &MediaCache) -> Result<SaveProjectRequest> {
    let mut document = project.clone();
    document.library.clear();
    Ok(SaveProjectRequest {
        format: FormatInput {
            width: project.output.width,
            height: project.output.height,
            fps: project.output.fps,
        },
        duration_ms: (project.duration() * 1000.0).round() as i64,
        cover_path: cover(project).map(|p| p.to_string_lossy().into_owned()),
        document: serde_json::to_string(&document)?,
        media: project
            .library
            .iter()
            .filter_map(|path| media_input(path, media))
            .collect(),
    })
}

/// The editor's project from a stored one. A new project has no document yet.
pub fn load(details: &ProjectDetails) -> Result<Project> {
    let mut project = if details.project.document.is_empty() {
        Project::default()
    } else {
        serde_json::from_str(&details.project.document).context("reading the stored timeline")?
    };
    let format = details.project.format;
    (project.output.width, project.output.height, project.output.fps) = (format.width, format.height, format.fps);
    project.library = details.media.iter().map(|m| PathBuf::from(&m.path)).collect();
    Ok(project)
}

/// The first picture of the timeline: the earliest video or image clip, bottom layer first.
pub fn cover(project: &Project) -> Option<&Path> {
    let clips = project.layers.iter().flat_map(|l| &l.clips);
    clips
        .filter_map(|c| match c {
            Clip::Video(m) | Clip::Image(m) => Some((c.span().0, m.path.as_path())),
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
        .or_else(|| {
            project
                .library
                .iter()
                .find(|p| matches!(kind_for_path(p), Some(ClipKind::Video | ClipKind::Image)))
                .map(PathBuf::as_path)
        })
}

fn media_input(path: &Path, media: &MediaCache) -> Option<MediaInput> {
    let kind = match kind_for_path(path)? {
        ClipKind::Video => MediaKind::Video,
        ClipKind::Image => MediaKind::Image,
        ClipKind::Audio => MediaKind::Audio,
        ClipKind::Text => return None,
    };
    let size = media.size(path);
    Some(MediaInput {
        path: path.to_string_lossy().into_owned(),
        kind,
        probe: MediaProbe {
            size_bytes: std::fs::metadata(path).ok().map(|m| m.len() as i64),
            duration_ms: media.duration(path).map(|d| (d * 1000.0).round() as i64),
            width: size.map(|s| s.0 as i32),
            height: size.map(|s| s.1 as i32),
        },
    })
}

#[cfg(test)]
mod tests {
    use tinicut_model::{Layer, MediaClip, TextClip};

    use super::*;

    #[test]
    fn cover_is_the_earliest_picture() {
        let mut p = Project::default();
        let mut bottom = Layer::new("main");
        bottom.clips.push(Clip::Text(TextClip::new("t", 0.0, 1.0)));
        bottom
            .clips
            .push(Clip::Video(MediaClip::new("/m/late.mp4".into(), 4.0, 2.0)));
        let mut top = Layer::new("top");
        top.clips
            .push(Clip::Image(MediaClip::new("/m/early.png".into(), 1.0, 2.0)));
        p.layers = vec![bottom, top];
        assert_eq!(cover(&p), Some(Path::new("/m/early.png")));

        p.layers.clear();
        p.library = vec!["/m/a.wav".into(), "/m/b.jpg".into()];
        assert_eq!(cover(&p), Some(Path::new("/m/b.jpg")), "falls back to the bin");
    }
}
