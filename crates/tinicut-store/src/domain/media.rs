use chrono::{DateTime, Utc};
use ddd::{AggregateRoot, Entity};
use kernel::new_id;
use uuid::Uuid;

use super::db_precision;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Video,
    Image,
    Audio,
}

/// What probing a file found. `None` means unknown (not probed yet, or not applicable).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaProbe {
    pub size_bytes: Option<i64>,
    /// None for still images.
    pub duration_ms: Option<i64>,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

/// An imported media file. Stored once per path and shared by every project that uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAsset {
    pub id: Uuid,
    /// Absolute path; unique.
    pub path: String,
    pub kind: MediaKind,
    pub probe: MediaProbe,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Entity for MediaAsset {
    type Id = Uuid;

    fn id(&self) -> Uuid {
        self.id
    }
}

impl AggregateRoot for MediaAsset {}

impl MediaAsset {
    pub fn new(path: &str, kind: MediaKind, probe: MediaProbe, now: DateTime<Utc>) -> Self {
        let now = db_precision(now);
        Self {
            id: new_id(),
            path: path.to_owned(),
            kind,
            probe,
            created_at: now,
            updated_at: now,
        }
    }

    /// Fills in what a newer probe knows; known values are never cleared. True when changed.
    pub fn merge_probe(&mut self, probe: MediaProbe, now: DateTime<Utc>) -> bool {
        let merged = MediaProbe {
            size_bytes: probe.size_bytes.or(self.probe.size_bytes),
            duration_ms: probe.duration_ms.or(self.probe.duration_ms),
            width: probe.width.or(self.probe.width),
            height: probe.height.or(self.probe.height),
        };
        if merged == self.probe {
            return false;
        }
        self.probe = merged;
        self.updated_at = db_precision(now);
        true
    }

    /// The file name, for display.
    pub fn name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_probe_keeps_known_values() {
        let now = Utc::now();
        let mut m = MediaAsset::new(
            "/v/a.mp4",
            MediaKind::Video,
            MediaProbe {
                size_bytes: Some(10),
                ..Default::default()
            },
            now,
        );
        assert!(!m.merge_probe(MediaProbe::default(), now));
        assert!(m.merge_probe(
            MediaProbe {
                duration_ms: Some(6000),
                width: Some(1280),
                height: Some(720),
                ..Default::default()
            },
            now
        ));
        assert_eq!(
            m.probe,
            MediaProbe {
                size_bytes: Some(10),
                duration_ms: Some(6000),
                width: Some(1280),
                height: Some(720)
            }
        );
        assert_eq!(m.name(), "a.mp4");
    }
}
