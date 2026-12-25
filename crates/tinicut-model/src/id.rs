//! Stable ids for layers and clips.
//!
//! A clip's position (layer index, clip index) changes with almost every edit, so the UI, agents and a future API
//! name a clip by its id instead. Ids are short strings (`"c12"` for a clip, `"l3"` for a layer), kept in the project
//! file, never reused within a project: the project counts up in `next_id`, so an agent holding the id of a deleted
//! clip gets an error instead of editing another clip.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Clip, Project};

/// The stable name of a layer or a clip. Empty means "not given yet": [`Project::ensure_ids`] fills it in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id(String);

/// Prefix of generated clip ids.
pub const CLIP_PREFIX: &str = "c";
/// Prefix of generated layer ids.
pub const LAYER_PREFIX: &str = "l";

impl Id {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Id {
    fn from(id: &str) -> Self {
        Self::new(id)
    }
}

impl From<String> for Id {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl Project {
    /// Gives every layer and clip without an id (or with an id already used earlier in the project) a new one.
    /// Existing ids never change. Deterministic: the next number comes from `next_id`. Returns whether anything
    /// changed.
    pub fn ensure_ids(&mut self) -> bool {
        // Every id in use, so a new one never repeats an id given by hand (or a later duplicate).
        let mut taken: HashSet<Id> = HashSet::new();
        let mut next = self.next_id.max(1);
        for layer in &self.layers {
            for id in std::iter::once(&layer.id).chain(layer.clips.iter().map(Clip::id)) {
                if !id.is_empty() {
                    taken.insert(id.clone());
                    // Past every generated number, so ids of clips deleted before are not handed out again even
                    // when a file lost `next_id`.
                    if let Some(n) = generated_number(id) {
                        next = next.max(n.saturating_add(1));
                    }
                }
            }
        }
        let mut changed = next != self.next_id;
        let mut kept: HashSet<Id> = HashSet::new();
        let mut fresh = |prefix: &str, id: &mut Id| {
            if id.is_empty() || !kept.insert(id.clone()) {
                let new = loop {
                    let candidate = Id(format!("{prefix}{next}"));
                    next += 1;
                    if !taken.contains(&candidate) {
                        break candidate;
                    }
                };
                taken.insert(new.clone());
                kept.insert(new.clone());
                *id = new;
                changed = true;
            }
        };
        for layer in &mut self.layers {
            fresh(LAYER_PREFIX, &mut layer.id);
            for clip in &mut layer.clips {
                fresh(CLIP_PREFIX, clip.id_mut());
            }
        }
        self.next_id = next;
        changed
    }

    /// Where the clip with this id is: `(layer index, clip index)`.
    pub fn find_clip(&self, id: &Id) -> Option<(usize, usize)> {
        self.layers
            .iter()
            .enumerate()
            .find_map(|(l, layer)| layer.clips.iter().position(|c| c.id() == id).map(|c| (l, c)))
    }

    /// Index of the layer with this id.
    pub fn find_layer(&self, id: &Id) -> Option<usize> {
        self.layers.iter().position(|l| &l.id == id)
    }
}

/// `12` for `"c12"` or `"l12"`; `None` for an id not made by [`Project::ensure_ids`].
fn generated_number(id: &Id) -> Option<u64> {
    let s = id.as_str();
    let rest = s.strip_prefix(CLIP_PREFIX).or_else(|| s.strip_prefix(LAYER_PREFIX))?;
    rest.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, TextClip};

    fn project_without_ids() -> Project {
        let json = r#"{
            "output": { "path": "out.mp4", "width": 1280, "height": 720 },
            "layers": [
                { "clips": [
                    { "type": "video", "path": "a.mp4", "start": 0, "duration": 3 },
                    { "type": "text", "text": "Hi", "start": 3, "duration": 2 }
                ]},
                { "clips": [{ "type": "audio", "path": "c.wav", "start": 0, "duration": 5 }] }
            ]
        }"#;
        serde_json::from_str(json).unwrap()
    }

    fn all_ids(project: &Project) -> Vec<Id> {
        let layers = project.layers.iter().map(|l| l.id.clone());
        let clips = project.layers.iter().flat_map(|l| &l.clips).map(|c| c.id().clone());
        layers.chain(clips).collect()
    }

    #[test]
    fn older_files_without_ids_get_unique_ones() {
        let mut project = project_without_ids();
        assert!(project.ensure_ids());
        let ids = all_ids(&project);
        assert!(ids.iter().all(|id| !id.is_empty()));
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len(), "unique");
        assert!(project.layers[0].id.as_str().starts_with(LAYER_PREFIX));
        assert!(project.layers[0].clips[0].id().as_str().starts_with(CLIP_PREFIX));
    }

    #[test]
    fn ids_never_change_once_given() {
        let mut project = project_without_ids();
        project.ensure_ids();
        let before = all_ids(&project);
        assert!(!project.ensure_ids(), "nothing to do the second time");
        assert_eq!(all_ids(&project), before);
    }

    #[test]
    fn a_duplicate_id_keeps_the_first_and_renames_the_later() {
        let mut project = project_without_ids();
        project.ensure_ids();
        let first = project.layers[0].clips[0].id().clone();
        *project.layers[1].clips[0].id_mut() = first.clone();
        project.ensure_ids();
        assert_eq!(project.layers[0].clips[0].id(), &first);
        assert_ne!(project.layers[1].clips[0].id(), &first);
    }

    #[test]
    fn ids_of_deleted_clips_are_not_handed_out_again() {
        let mut project = project_without_ids();
        project.ensure_ids();
        let deleted = project.layers[0].clips.pop().unwrap();
        project.layers[0].clips.push(Clip::Text(TextClip::new("new", 3.0, 2.0)));
        project.ensure_ids();
        assert_ne!(project.layers[0].clips[1].id(), deleted.id());
    }

    #[test]
    fn ids_find_layers_and_clips_and_survive_a_save() {
        let mut project = project_without_ids();
        project.layers.push(Layer::new("top"));
        project.ensure_ids();
        let audio = project.layers[1].clips[0].id().clone();
        assert_eq!(project.find_clip(&audio), Some((1, 0)));
        assert_eq!(project.find_layer(&project.layers[2].id.clone()), Some(2));
        assert_eq!(project.find_clip(&"missing".into()), None);
        let json = serde_json::to_string(&project).unwrap();
        let again: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(again, project, "ids and next_id are saved");
    }
}
