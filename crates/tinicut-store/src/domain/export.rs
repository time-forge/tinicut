use chrono::{DateTime, Utc};
use ddd::{AggregateRoot, Entity};
use kernel::new_id;
use uuid::Uuid;

use super::{Format, db_precision};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportStatus {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// One render of a project to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub id: Uuid,
    pub project_id: Uuid,
    pub output_path: String,
    pub format: Format,
    pub status: ExportStatus,
    /// Why it failed (only for `Failed`).
    pub error: Option<String>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl Entity for Export {
    type Id = Uuid;

    fn id(&self) -> Uuid {
        self.id
    }
}

impl AggregateRoot for Export {}

impl Export {
    pub const ERROR_MAX_LEN: usize = 1000;

    pub fn start(project_id: Uuid, output_path: &str, format: Format, now: DateTime<Utc>) -> Self {
        Self {
            id: new_id(),
            project_id,
            output_path: output_path.to_owned(),
            format,
            status: ExportStatus::Running,
            error: None,
            started_at: db_precision(now),
            finished_at: None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.status != ExportStatus::Running
    }

    /// `status` is never `Running` (the service checks). The error is kept only for `Failed`.
    pub fn finish(&mut self, status: ExportStatus, error: Option<&str>, now: DateTime<Utc>) {
        self.status = status;
        self.error = error
            .filter(|_| status == ExportStatus::Failed)
            .map(|e| e.chars().take(Self::ERROR_MAX_LEN).collect());
        self.finished_at = Some(db_precision(now));
    }

    /// Render time, once finished.
    pub fn elapsed_ms(&self) -> Option<i64> {
        self.finished_at.map(|f| (f - self.started_at).num_milliseconds())
    }
}
