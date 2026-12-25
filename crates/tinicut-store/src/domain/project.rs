use chrono::{DateTime, Utc};
use ddd::{AggregateRoot, Entity};
use kernel::new_id;
use uuid::Uuid;

use super::db_precision;

/// Output size and frame rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub width: i32,
    pub height: i32,
    pub fps: i32,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
        }
    }
}

/// What the editor writes on every save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectContent {
    pub format: Format,
    pub duration_ms: i64,
    pub cover_path: Option<String>,
    pub document: String,
}

/// An editing project (a "draft"). The timeline itself is the editor's JSON `document`; the other
/// fields are what a project list needs without parsing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub format: Format,
    /// Timeline length, kept in step with `document`.
    pub duration_ms: i64,
    /// Media file whose first frame is the project's cover.
    pub cover_path: Option<String>,
    /// The editor's timeline (JSON). The store never interprets it; empty for a new project.
    pub document: String,
    /// File the project was imported from. Unique: importing the same file again finds this project.
    pub source_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub opened_at: Option<DateTime<Utc>>,
    /// Set while the project is in the trash.
    pub trashed_at: Option<DateTime<Utc>>,
}

impl Entity for Project {
    type Id = Uuid;

    fn id(&self) -> Uuid {
        self.id
    }
}

impl AggregateRoot for Project {}

impl Project {
    /// Same limits in the request validators and the migration.
    pub const NAME_MAX_LEN: usize = 100;
    pub const PATH_MAX_LEN: usize = 1024;

    /// A new, empty project. Inputs are already validated by the service.
    pub fn new(name: &str, format: Format, now: DateTime<Utc>) -> Self {
        let now = db_precision(now);
        Self {
            id: new_id(),
            name: name.trim().to_owned(),
            format,
            duration_ms: 0,
            cover_path: None,
            document: String::new(),
            source_path: None,
            created_at: now,
            updated_at: now,
            opened_at: None,
            trashed_at: None,
        }
    }

    pub fn is_trashed(&self) -> bool {
        self.trashed_at.is_some()
    }

    pub fn rename(&mut self, name: &str, now: DateTime<Utc>) {
        self.name = name.trim().to_owned();
        self.updated_at = db_precision(now);
    }

    pub fn save(&mut self, content: ProjectContent, now: DateTime<Utc>) {
        self.format = content.format;
        self.duration_ms = content.duration_ms;
        self.cover_path = content.cover_path;
        self.document = content.document;
        self.updated_at = db_precision(now);
    }

    /// Opening does not count as a change: the list stays sorted by the last edit.
    pub fn mark_opened(&mut self, now: DateTime<Utc>) {
        self.opened_at = Some(db_precision(now));
    }

    pub fn trash(&mut self, now: DateTime<Utc>) {
        let now = db_precision(now);
        self.trashed_at = Some(now);
        self.updated_at = now;
    }

    pub fn restore(&mut self, now: DateTime<Utc>) {
        self.trashed_at = None;
        self.updated_at = db_precision(now);
    }

    /// A copy with a new id and name; never linked to the source file.
    pub fn duplicate(&self, now: DateTime<Utc>) -> Self {
        let mut copy = Self::new(&copy_name(&self.name), self.format, now);
        copy.duration_ms = self.duration_ms;
        copy.cover_path = self.cover_path.clone();
        copy.document = self.document.clone();
        copy
    }
}

/// "Trip" -> "Trip (copy)", shortened so it still fits [`Project::NAME_MAX_LEN`].
fn copy_name(name: &str) -> String {
    const SUFFIX: &str = " (copy)";
    let keep = Project::NAME_MAX_LEN - SUFFIX.len();
    let base: String = name.chars().take(keep).collect();
    format!("{}{SUFFIX}", base.trim_end())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn t(s: i64) -> DateTime<Utc> {
        Utc.timestamp_opt(1_800_000_000 + s, 123_456_789).unwrap()
    }

    #[test]
    fn new_project_is_empty_and_trimmed() {
        let p = Project::new("  Trip  ", Format::default(), t(0));
        assert_eq!(p.name, "Trip");
        assert_eq!((p.duration_ms, p.document.as_str()), (0, ""));
        assert_eq!(
            p.created_at.timestamp_subsec_nanos(),
            123_456_000,
            "microsecond precision"
        );
        assert!(!p.is_trashed());
    }

    #[test]
    fn trash_and_restore_touch_updated_at() {
        let mut p = Project::new("Trip", Format::default(), t(0));
        p.trash(t(5));
        assert!(p.is_trashed());
        assert_eq!(p.updated_at, db_precision(t(5)));
        p.restore(t(9));
        assert!(!p.is_trashed());
        p.mark_opened(t(20));
        assert_eq!(p.updated_at, db_precision(t(9)), "opening is not an edit");
    }

    #[test]
    fn duplicate_gets_new_id_and_fitting_name() {
        let mut p = Project::new(&"x".repeat(100), Format::default(), t(0));
        p.document = "{\"layers\":[]}".into();
        p.source_path = Some("/a.json".into());
        let copy = p.duplicate(t(1));
        assert_ne!(copy.id, p.id);
        assert!(copy.name.ends_with(" (copy)") && copy.name.chars().count() <= Project::NAME_MAX_LEN);
        assert_eq!(copy.document, p.document);
        assert_eq!(copy.source_path, None);
    }
}
