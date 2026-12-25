//! Inputs of [`StudioService`](super::StudioService), validated by the service before use.
//! Limits match the domain constants and the migration.

use validator::Validate;

use crate::domain::{ExportStatus, Format, MediaKind, MediaProbe, ProjectContent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Validate)]
pub struct FormatInput {
    #[validate(range(min = 16, max = 7680))]
    pub width: i32,
    #[validate(range(min = 16, max = 7680))]
    pub height: i32,
    #[validate(range(min = 1, max = 120))]
    pub fps: i32,
}

impl Default for FormatInput {
    fn default() -> Self {
        Format::default().into()
    }
}

impl From<Format> for FormatInput {
    fn from(f: Format) -> Self {
        Self {
            width: f.width,
            height: f.height,
            fps: f.fps,
        }
    }
}

impl From<FormatInput> for Format {
    fn from(f: FormatInput) -> Self {
        Self {
            width: f.width,
            height: f.height,
            fps: f.fps,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct CreateProjectRequest {
    #[validate(length(min = 1, max = 100))]
    pub name: String,
    #[validate(nested)]
    pub format: FormatInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct RenameProjectRequest {
    #[validate(length(min = 1, max = 100))]
    pub name: String,
}

/// A media file as the editor knows it.
#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct MediaInput {
    #[validate(length(min = 1, max = 1024))]
    pub path: String,
    pub kind: MediaKind,
    pub probe: MediaProbe,
}

/// Everything a save writes: the timeline document, the list fields, and the media bin.
#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct SaveProjectRequest {
    #[validate(nested)]
    pub format: FormatInput,
    #[validate(range(min = 0))]
    pub duration_ms: i64,
    #[validate(length(min = 1, max = 1024))]
    pub cover_path: Option<String>,
    pub document: String,
    /// The whole bin: media missing here is taken out of the project.
    #[validate(nested)]
    pub media: Vec<MediaInput>,
}

impl SaveProjectRequest {
    pub(crate) fn content(&self) -> ProjectContent {
        ProjectContent {
            format: self.format.into(),
            duration_ms: self.duration_ms,
            cover_path: self.cover_path.clone(),
            document: self.document.clone(),
        }
    }
}

/// A project file opened from disk. Importing the same file again returns the same project.
#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct ImportProjectRequest {
    #[validate(length(min = 1, max = 1024))]
    pub source_path: String,
    #[validate(length(min = 1, max = 100))]
    pub name: String,
    #[validate(nested)]
    pub content: SaveProjectRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct ListProjectsQuery {
    pub trashed: bool,
    #[validate(length(max = 100))]
    pub search: Option<String>,
    #[validate(range(min = 1))]
    pub page: u64,
    #[validate(range(min = 1, max = 200))]
    pub page_size: u64,
}

impl Default for ListProjectsQuery {
    fn default() -> Self {
        Self {
            trashed: false,
            search: None,
            page: 1,
            page_size: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct StartExportRequest {
    #[validate(length(min = 1, max = 1024))]
    pub output_path: String,
    #[validate(nested)]
    pub format: FormatInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Validate)]
pub struct FinishExportRequest {
    pub status: ExportStatus,
    #[validate(length(max = 1000))]
    pub error: Option<String>,
}
