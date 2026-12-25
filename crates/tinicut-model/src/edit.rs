//! Edit commands: one path for every change to a project.
//!
//! The UI, MCP tools and a future API describe an edit as an [`EditCommand`] that names layers and clips by [`Id`],
//! and [`apply`] carries it out. `apply` is all or nothing: when the command cannot be done, or the result breaks a
//! rule of [`Project::validate`], the project is left exactly as it was.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    Clip, DEFAULT_SUBTITLE_SIZE, DEFAULT_SUBTITLE_Y, Id, Keep, Layer, MAX_FONT_SIZE, MIN_FONT_SIZE, Project, Rect,
    SUBTITLE_LAYER, Subtitle,
};

/// One change to a project. Times are seconds on the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditCommand {
    /// Splits a clip in two at `at`; the right part gets a new id ([`Applied::created`]).
    Split { clip: Id, at: f64 },
    /// Deletes the part of a clip left (`keep: right`) or right (`keep: left`) of `at`.
    Cut { clip: Id, at: f64, keep: Keep },
    /// Moves a clip's start and keeps its end; the media in-point moves with it.
    TrimStart { clip: Id, start: f64 },
    /// Sets a clip's length, keeping its start.
    SetDuration { clip: Id, duration: f64 },
    /// Moves a clip to `start`, onto `layer` when given.
    Move {
        clip: Id,
        start: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<Id>,
    },
    /// Deletes a clip.
    Delete { clip: Id },
    /// Deletes a clip and moves the clips after it on its layer left to close the gap.
    RippleDelete { clip: Id },
    /// Puts a video's sound on an audio clip of its own and mutes the video. The caller checks that the file has
    /// sound (the model does not read media). The audio clip's id is [`Applied::created`].
    ExtractAudio { clip: Id },
    /// Adds a clip to a layer; it gets a new id whatever id it carries.
    AddClip { layer: Id, clip: Clip },
    /// Adds an empty layer on top of the others.
    AddLayer { name: String },
    /// Deletes a layer and its clips.
    DeleteLayer { layer: Id },
    /// Changes properties of a clip; fields left out stay as they are.
    SetProps { clip: Id, props: ClipProps },
    /// Adds subtitle lines as text clips, on `layer` or (left out) on a new layer on top, which is
    /// [`Applied::created`]. All lines or none: one that overlaps another or has no length refuses the command.
    AddSubtitles {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<Id>,
        lines: Vec<Subtitle>,
        /// Default [`DEFAULT_SUBTITLE_SIZE`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_size: Option<f64>,
        /// Height of the lines' centre, 0 (top) to 1 (bottom); default [`DEFAULT_SUBTITLE_Y`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f64>,
    },
}

/// Properties [`EditCommand::SetProps`] can change. `None` leaves a value unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipProps {
    /// Media clips: 0 mutes, 1 keeps the original level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    /// Video and image clips: 0..=1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
    /// Video and image clips: position and size on the output frame, in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<Rect>,
    /// Video and image clips: degrees, clockwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// Text clips: the words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Text clips: font size (`MIN_FONT_SIZE..=MAX_FONT_SIZE`); the font family stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    /// Text clips: horizontal centre, 0 (left edge) to 1 (right edge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// Text clips: vertical centre, 0 (top) to 1 (bottom).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Text clips: ARGB colour (`0xFFFFFFFF` white); see [`crate::parse_color`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
}

/// What an applied command produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    /// The id of the clip or layer the command made (split, extract audio, add clip, add layer).
    pub created: Option<Id>,
}

/// Why a command was refused. The project is unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum EditError {
    ClipNotFound(Id),
    LayerNotFound(Id),
    /// The time is not inside the clip (split, cut).
    OutsideClip {
        clip: Id,
        at: f64,
    },
    /// The command needs another kind of clip (extract audio needs a video; `text` needs a text clip).
    WrongKind {
        clip: Id,
        needs: &'static str,
    },
    /// The result would break a rule of the project (overlap, limits): the message says which.
    Invalid(String),
}

impl EditError {
    pub const CLIP_NOT_FOUND: &'static str = "CLIP_NOT_FOUND";
    pub const LAYER_NOT_FOUND: &'static str = "LAYER_NOT_FOUND";
    pub const OUTSIDE_CLIP: &'static str = "OUTSIDE_CLIP";
    pub const WRONG_KIND: &'static str = "WRONG_KIND";
    pub const INVALID: &'static str = "INVALID";

    /// A stable code for callers that branch on the error (MCP results, a future API).
    pub fn code(&self) -> &'static str {
        match self {
            EditError::ClipNotFound(_) => Self::CLIP_NOT_FOUND,
            EditError::LayerNotFound(_) => Self::LAYER_NOT_FOUND,
            EditError::OutsideClip { .. } => Self::OUTSIDE_CLIP,
            EditError::WrongKind { .. } => Self::WRONG_KIND,
            EditError::Invalid(_) => Self::INVALID,
        }
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::ClipNotFound(id) => write!(f, "there is no clip with id `{id}`"),
            EditError::LayerNotFound(id) => write!(f, "there is no layer with id `{id}`"),
            EditError::OutsideClip { clip, at } => write!(f, "{at:.2} s is not inside clip `{clip}`"),
            EditError::WrongKind { clip, needs } => write!(f, "clip `{clip}` is not {needs}"),
            EditError::Invalid(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for EditError {}

/// Carries out `command` on `project`, all or nothing.
pub fn apply(project: &mut Project, command: &EditCommand) -> Result<Applied, EditError> {
    let mut draft = project.clone();
    draft.ensure_ids();
    let created = run(&mut draft, command)?;
    draft.ensure_ids();
    // The id `run` left empty for the clip or layer it made is filled in now.
    let created = created.map(|place| match place {
        Made::Clip(l, c) => draft.layers[l].clips[c].id().clone(),
        Made::Layer(l) => draft.layers[l].id.clone(),
    });
    draft.validate().map_err(|e| EditError::Invalid(format!("{e:#}")))?;
    *project = draft;
    Ok(Applied { created })
}

/// Where the thing a command made is, before its id is given.
enum Made {
    Clip(usize, usize),
    Layer(usize),
}

fn run(p: &mut Project, command: &EditCommand) -> Result<Option<Made>, EditError> {
    match command {
        EditCommand::Split { clip, at } => {
            let (l, c) = find(p, clip)?;
            let right = p.layers[l].clips[c].split(*at).ok_or_else(|| EditError::OutsideClip {
                clip: clip.clone(),
                at: *at,
            })?;
            p.layers[l].clips.insert(c + 1, right);
            Ok(Some(Made::Clip(l, c + 1)))
        }
        EditCommand::Cut { clip, at, keep } => {
            let (l, c) = find(p, clip)?;
            if !p.layers[l].cut(c, *at, *keep) {
                return Err(EditError::OutsideClip {
                    clip: clip.clone(),
                    at: *at,
                });
            }
            Ok(None)
        }
        EditCommand::TrimStart { clip, start } => {
            let (l, c) = find(p, clip)?;
            number(*start, "start")?;
            p.layers[l].clips[c].trim_start(*start);
            Ok(None)
        }
        EditCommand::SetDuration { clip, duration } => {
            let (l, c) = find(p, clip)?;
            p.layers[l].clips[c].set_duration(*duration);
            Ok(None)
        }
        EditCommand::Move { clip, start, layer } => {
            let (l, c) = find(p, clip)?;
            let target = match layer {
                Some(id) => p.find_layer(id).ok_or_else(|| EditError::LayerNotFound(id.clone()))?,
                None => l,
            };
            let mut moved = p.layers[l].clips.remove(c);
            moved.set_start(*start);
            p.layers[target].clips.push(moved);
            Ok(None)
        }
        EditCommand::Delete { clip } => {
            let (l, c) = find(p, clip)?;
            p.layers[l].clips.remove(c);
            Ok(None)
        }
        EditCommand::RippleDelete { clip } => {
            let (l, c) = find(p, clip)?;
            p.layers[l].ripple_delete(c);
            Ok(None)
        }
        EditCommand::ExtractAudio { clip } => {
            let (l, c) = find(p, clip)?;
            let (al, ac) = p.extract_audio(l, c).ok_or_else(|| EditError::WrongKind {
                clip: clip.clone(),
                needs: "a video",
            })?;
            Ok(Some(Made::Clip(al, ac)))
        }
        EditCommand::AddClip { layer, clip } => {
            let l = p
                .find_layer(layer)
                .ok_or_else(|| EditError::LayerNotFound(layer.clone()))?;
            let mut clip = clip.clone();
            *clip.id_mut() = Id::default(); // an id sent in is never trusted
            p.layers[l].clips.push(clip);
            Ok(Some(Made::Clip(l, p.layers[l].clips.len() - 1)))
        }
        EditCommand::AddLayer { name } => {
            p.layers.push(Layer::new(name.as_str()));
            Ok(Some(Made::Layer(p.layers.len() - 1)))
        }
        EditCommand::DeleteLayer { layer } => {
            let l = p
                .find_layer(layer)
                .ok_or_else(|| EditError::LayerNotFound(layer.clone()))?;
            p.layers.remove(l);
            Ok(None)
        }
        EditCommand::AddSubtitles {
            layer,
            lines,
            font_size,
            y,
        } => {
            if lines.is_empty() {
                return Err(EditError::Invalid("there are no subtitle lines".into()));
            }
            let size = font_size.unwrap_or(DEFAULT_SUBTITLE_SIZE);
            font_size_in_range(size)?;
            let l = match layer {
                Some(id) => p.find_layer(id).ok_or_else(|| EditError::LayerNotFound(id.clone()))?,
                None => {
                    p.layers.push(Layer::new(SUBTITLE_LAYER));
                    p.layers.len() - 1
                }
            };
            let y = y.unwrap_or(DEFAULT_SUBTITLE_Y);
            p.layers[l]
                .clips
                .extend(lines.iter().map(|line| Clip::Text(line.to_clip(size, y))));
            Ok(Some(Made::Layer(l)))
        }
        EditCommand::SetProps { clip, props } => {
            let (l, c) = find(p, clip)?;
            set_props(&mut p.layers[l].clips[c], clip, props)?;
            Ok(None)
        }
    }
}

fn find(p: &Project, clip: &Id) -> Result<(usize, usize), EditError> {
    p.find_clip(clip).ok_or_else(|| EditError::ClipNotFound(clip.clone()))
}

/// Refuses `NaN` and infinities before an edit clamps them into something that looks valid.
fn number(v: f64, what: &str) -> Result<(), EditError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(EditError::Invalid(format!("{what} must be a number")))
    }
}

/// `set_font_size` clamps; a command refuses a size out of range instead, so the caller learns of it.
fn font_size_in_range(size: f64) -> Result<(), EditError> {
    if (MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&size) {
        Ok(())
    } else {
        Err(EditError::Invalid(format!(
            "font size must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE}"
        )))
    }
}

fn set_props(target: &mut Clip, id: &Id, props: &ClipProps) -> Result<(), EditError> {
    let ClipProps {
        volume,
        alpha,
        rect,
        rotation,
        text,
        font_size,
        x,
        y,
        color,
    } = props;
    match target {
        Clip::Text(t) => {
            if volume.is_some() || alpha.is_some() || rect.is_some() || rotation.is_some() {
                return Err(EditError::WrongKind {
                    clip: id.clone(),
                    needs: "a video, image or audio clip",
                });
            }
            if let Some(text) = text {
                t.text = text.clone();
            }
            if let Some(size) = *font_size {
                font_size_in_range(size)?;
                t.set_font_size(size);
            }
            // Positions are checked by `Project::validate` (NaN and far off the frame are refused).
            t.x = x.unwrap_or(t.x);
            t.y = y.unwrap_or(t.y);
            t.color = color.unwrap_or(t.color);
        }
        Clip::Video(m) | Clip::Image(m) | Clip::Audio(m) => {
            if text.is_some() || font_size.is_some() || x.is_some() || y.is_some() || color.is_some() {
                return Err(EditError::WrongKind {
                    clip: id.clone(),
                    needs: "a text clip",
                });
            }
            m.volume = volume.or(m.volume);
            m.alpha = alpha.or(m.alpha);
            m.rect = rect.or(m.rect);
            m.rotation = rotation.or(m.rotation);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClipKind, DEFAULT_SUBTITLE_SIZE, DEFAULT_SUBTITLE_Y, MediaClip, SUBTITLE_LAYER, Subtitle, TextClip};

    /// Layer `l1` (bottom): video `c1` 0–6 s (in-point 1), text `c2` 6–8 s. Layer `l2`: image `c3` 2–4 s.
    fn project() -> Project {
        let mut video = MediaClip::new("a.mp4".into(), 0.0, 6.0);
        video.id = "c1".into();
        video.inpoint = 1.0;
        let mut text = TextClip::new("hi", 6.0, 2.0);
        text.id = "c2".into();
        let mut image = MediaClip::new("logo.png".into(), 2.0, 2.0);
        image.id = "c3".into();
        let mut bottom = Layer::new("main");
        bottom.id = "l1".into();
        bottom.clips = vec![Clip::Video(video), Clip::Text(text)];
        let mut top = Layer::new("logo");
        top.id = "l2".into();
        top.clips = vec![Clip::Image(image)];
        Project {
            layers: vec![bottom, top],
            next_id: 10,
            ..Project::default()
        }
    }

    fn clip<'a>(project: &'a Project, id: &str) -> &'a Clip {
        let (l, c) = project.find_clip(&id.into()).unwrap_or_else(|| panic!("no clip {id}"));
        &project.layers[l].clips[c]
    }

    /// Applies a command that must fail, and checks the project did not change.
    fn refused(command: EditCommand) -> EditError {
        let mut p = project();
        let err = apply(&mut p, &command).expect_err("refused");
        assert_eq!(p, project(), "a refused command leaves the project unchanged");
        err
    }

    #[test]
    fn split_keeps_the_left_id_and_gives_the_right_part_a_new_one() {
        let mut p = project();
        let done = apply(
            &mut p,
            &EditCommand::Split {
                clip: "c1".into(),
                at: 2.5,
            },
        )
        .unwrap();
        let right = done.created.expect("the right part's id");
        assert_ne!(right, Id::from("c1"));
        assert_eq!(clip(&p, "c1").span(), (0.0, 2.5));
        assert_eq!(clip(&p, right.as_str()).span(), (2.5, 3.5));
        assert_eq!(clip(&p, right.as_str()).media().unwrap().inpoint, 3.5);
        p.validate().unwrap();
    }

    #[test]
    fn split_outside_the_clip_is_refused() {
        let err = refused(EditCommand::Split {
            clip: "c1".into(),
            at: 7.0,
        });
        assert_eq!(err.code(), EditError::OUTSIDE_CLIP);
    }

    #[test]
    fn unknown_ids_are_refused() {
        assert_eq!(
            refused(EditCommand::Delete { clip: "nope".into() }).code(),
            EditError::CLIP_NOT_FOUND
        );
        let to_nowhere = EditCommand::Move {
            clip: "c1".into(),
            start: 0.0,
            layer: Some("nope".into()),
        };
        assert_eq!(refused(to_nowhere).code(), EditError::LAYER_NOT_FOUND);
        assert_eq!(
            refused(EditCommand::DeleteLayer { layer: "nope".into() }).code(),
            EditError::LAYER_NOT_FOUND
        );
    }

    #[test]
    fn cut_keeps_the_chosen_side() {
        let mut p = project();
        apply(
            &mut p,
            &EditCommand::Cut {
                clip: "c1".into(),
                at: 2.0,
                keep: Keep::Right,
            },
        )
        .unwrap();
        assert_eq!(clip(&p, "c1").span(), (2.0, 4.0));
        assert_eq!(clip(&p, "c1").media().unwrap().inpoint, 3.0);
        let mut p = project();
        apply(
            &mut p,
            &EditCommand::Cut {
                clip: "c1".into(),
                at: 2.0,
                keep: Keep::Left,
            },
        )
        .unwrap();
        assert_eq!(clip(&p, "c1").span(), (0.0, 2.0));
        assert_eq!(
            refused(EditCommand::Cut {
                clip: "c1".into(),
                at: 9.0,
                keep: Keep::Left
            })
            .code(),
            EditError::OUTSIDE_CLIP
        );
    }

    #[test]
    fn trim_start_and_set_duration() {
        let mut p = project();
        apply(
            &mut p,
            &EditCommand::TrimStart {
                clip: "c1".into(),
                start: 1.5,
            },
        )
        .unwrap();
        assert_eq!(clip(&p, "c1").span(), (1.5, 4.5));
        apply(
            &mut p,
            &EditCommand::SetDuration {
                clip: "c3".into(),
                duration: 1.0,
            },
        )
        .unwrap();
        assert_eq!(clip(&p, "c3").span(), (2.0, 1.0));
        assert_eq!(
            refused(EditCommand::SetDuration {
                clip: "c3".into(),
                duration: f64::NAN
            })
            .code(),
            EditError::INVALID
        );
    }

    #[test]
    fn move_changes_time_and_layer_and_keeps_the_id() {
        let mut p = project();
        apply(
            &mut p,
            &EditCommand::Move {
                clip: "c3".into(),
                start: 9.0,
                layer: Some("l1".into()),
            },
        )
        .unwrap();
        assert_eq!(p.find_clip(&"c3".into()), Some((0, 2)));
        assert_eq!(clip(&p, "c3").span(), (9.0, 2.0));
        assert!(p.layers[1].clips.is_empty());
    }

    #[test]
    fn move_onto_another_clip_is_refused() {
        let onto_video = EditCommand::Move {
            clip: "c3".into(),
            start: 1.0,
            layer: Some("l1".into()),
        };
        assert_eq!(refused(onto_video).code(), EditError::INVALID);
    }

    #[test]
    fn delete_and_ripple_delete() {
        let mut p = project();
        apply(&mut p, &EditCommand::Delete { clip: "c1".into() }).unwrap();
        assert_eq!(p.find_clip(&"c1".into()), None);
        assert_eq!(clip(&p, "c2").span().0, 6.0, "a plain delete leaves the gap");
        let mut p = project();
        apply(&mut p, &EditCommand::RippleDelete { clip: "c1".into() }).unwrap();
        assert_eq!(clip(&p, "c2").span().0, 0.0, "the gap is closed");
    }

    #[test]
    fn extract_audio_names_the_new_clip_and_the_video_keeps_its_id() {
        let mut p = project();
        let done = apply(&mut p, &EditCommand::ExtractAudio { clip: "c1".into() }).unwrap();
        let audio = done.created.expect("the audio clip's id");
        assert_eq!(clip(&p, audio.as_str()).kind(), ClipKind::Audio);
        assert_eq!(clip(&p, audio.as_str()).span(), (0.0, 6.0));
        // A new bottom layer moved the video up one index; its id still finds it.
        assert_eq!(p.find_clip(&"c1".into()), Some((1, 0)));
        assert_eq!(clip(&p, "c1").media().unwrap().volume, Some(0.0));
        assert!(!p.layers[0].id.is_empty(), "the new layer has an id");
        assert_eq!(
            refused(EditCommand::ExtractAudio { clip: "c2".into() }).code(),
            EditError::WRONG_KIND
        );
    }

    #[test]
    fn added_clips_and_layers_get_new_ids() {
        let mut p = project();
        let layer = apply(&mut p, &EditCommand::AddLayer { name: "music".into() })
            .unwrap()
            .created
            .unwrap();
        assert_eq!(p.find_layer(&layer), Some(2), "on top");
        let mut music = MediaClip::new("m.wav".into(), 0.0, 3.0);
        music.id = "c1".into(); // taken: an id sent in is never trusted
        let added = apply(
            &mut p,
            &EditCommand::AddClip {
                layer: layer.clone(),
                clip: Clip::Audio(music),
            },
        )
        .unwrap();
        let id = added.created.unwrap();
        assert_ne!(id, Id::from("c1"));
        assert_eq!(p.find_clip(&id), Some((2, 0)));
        assert_eq!(p.find_clip(&"c1".into()), Some((0, 0)), "the old c1 is untouched");
    }

    #[test]
    fn delete_layer_removes_its_clips() {
        let mut p = project();
        apply(&mut p, &EditCommand::DeleteLayer { layer: "l2".into() }).unwrap();
        assert_eq!(p.layers.len(), 1);
        assert_eq!(p.find_clip(&"c3".into()), None);
    }

    #[test]
    fn set_props_changes_only_what_is_given() {
        let mut p = project();
        let props = ClipProps {
            volume: Some(0.5),
            rotation: Some(90.0),
            ..ClipProps::default()
        };
        apply(
            &mut p,
            &EditCommand::SetProps {
                clip: "c1".into(),
                props,
            },
        )
        .unwrap();
        let m = clip(&p, "c1").media().unwrap();
        assert_eq!((m.volume, m.rotation, m.alpha), (Some(0.5), Some(90.0), None));
        let words = ClipProps {
            text: Some("bye".into()),
            ..ClipProps::default()
        };
        apply(
            &mut p,
            &EditCommand::SetProps {
                clip: "c2".into(),
                props: words.clone(),
            },
        )
        .unwrap();
        assert!(matches!(clip(&p, "c2"), Clip::Text(t) if t.text == "bye"));
        assert_eq!(
            refused(EditCommand::SetProps {
                clip: "c1".into(),
                props: words
            })
            .code(),
            EditError::WRONG_KIND
        );
        let loud = ClipProps {
            volume: Some(1e9),
            ..ClipProps::default()
        };
        assert_eq!(
            refused(EditCommand::SetProps {
                clip: "c1".into(),
                props: loud
            })
            .code(),
            EditError::INVALID
        );
    }

    fn text_of<'a>(p: &'a Project, id: &str) -> &'a TextClip {
        match clip(p, id) {
            Clip::Text(t) => t,
            other => panic!("{id} is not text: {other:?}"),
        }
    }

    #[test]
    fn set_props_styles_text() {
        let mut p = project();
        let style = ClipProps {
            font_size: Some(60.0),
            x: Some(0.5),
            y: Some(0.9),
            color: Some(0xFFFF_D700),
            ..ClipProps::default()
        };
        apply(
            &mut p,
            &EditCommand::SetProps {
                clip: "c2".into(),
                props: style.clone(),
            },
        )
        .unwrap();
        let t = text_of(&p, "c2");
        assert_eq!(
            (t.font.as_str(), t.x, t.y, t.color),
            ("Sans Bold 60", 0.5, 0.9, 0xFFFF_D700)
        );
        assert_eq!(t.text, "hi", "the words stay");

        let on_video = EditCommand::SetProps {
            clip: "c1".into(),
            props: style,
        };
        assert_eq!(refused(on_video).code(), EditError::WRONG_KIND);
        for bad in [
            ClipProps {
                font_size: Some(1000.0),
                ..ClipProps::default()
            },
            ClipProps {
                font_size: Some(f64::NAN),
                ..ClipProps::default()
            },
            ClipProps {
                y: Some(f64::NAN),
                ..ClipProps::default()
            },
            ClipProps {
                x: Some(9.0),
                ..ClipProps::default()
            },
        ] {
            let command = EditCommand::SetProps {
                clip: "c2".into(),
                props: bad.clone(),
            };
            assert_eq!(refused(command).code(), EditError::INVALID, "{bad:?}");
        }
    }

    fn line(text: &str, start: f64, end: f64) -> Subtitle {
        Subtitle {
            text: text.into(),
            start,
            end,
        }
    }

    #[test]
    fn subtitles_go_on_a_new_top_layer_at_the_bottom_of_the_frame() {
        let mut p = project();
        let lines = vec![line("Meet n8n.", 0.3, 4.0), line("Connect your apps.", 4.5, 8.0)];
        let command = EditCommand::AddSubtitles {
            layer: None,
            lines,
            font_size: None,
            y: None,
        };
        let layer = apply(&mut p, &command).unwrap().created.expect("the new layer");
        let l = p.find_layer(&layer).unwrap();
        assert_eq!(l, p.layers.len() - 1, "on top of everything");
        assert_eq!(p.layers[l].name, SUBTITLE_LAYER);
        let texts: Vec<&TextClip> = p.layers[l]
            .clips
            .iter()
            .map(|c| match c {
                Clip::Text(t) => t,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(texts.len(), 2);
        assert_eq!(
            (texts[1].text.as_str(), texts[1].start, texts[1].duration),
            ("Connect your apps.", 4.5, 3.5)
        );
        assert_eq!(
            (texts[0].y, texts[0].font_size()),
            (DEFAULT_SUBTITLE_Y, DEFAULT_SUBTITLE_SIZE)
        );
        assert!(texts.iter().all(|t| !t.id.is_empty()), "every line has an id");
    }

    #[test]
    fn subtitles_can_go_on_a_given_layer_with_a_style() {
        let mut p = project();
        let command = EditCommand::AddSubtitles {
            layer: Some("l2".into()),
            lines: vec![line("Hi", 5.0, 6.0)],
            font_size: Some(30.0),
            y: Some(0.8),
        };
        assert_eq!(apply(&mut p, &command).unwrap().created, Some("l2".into()));
        let Clip::Text(t) = &p.layers[1].clips[1] else { panic!() };
        assert_eq!((t.font.as_str(), t.y), ("Sans Bold 30", 0.8));
    }

    #[test]
    fn bad_subtitles_add_nothing() {
        let add = |lines: Vec<Subtitle>| EditCommand::AddSubtitles {
            layer: None,
            lines,
            font_size: None,
            y: None,
        };
        assert_eq!(refused(add(vec![])).code(), EditError::INVALID, "no lines");
        assert_eq!(
            refused(add(vec![line("a", 0.0, 3.0), line("b", 2.0, 4.0)])).code(),
            EditError::INVALID,
            "overlap"
        );
        assert_eq!(
            refused(add(vec![line("a", 3.0, 3.0)])).code(),
            EditError::INVALID,
            "no length"
        );
        assert_eq!(refused(add(vec![line("a", f64::NAN, 1.0)])).code(), EditError::INVALID);
        let nowhere = EditCommand::AddSubtitles {
            layer: Some("nope".into()),
            lines: vec![line("a", 0.0, 1.0)],
            font_size: None,
            y: None,
        };
        assert_eq!(refused(nowhere).code(), EditError::LAYER_NOT_FOUND);
        let huge = EditCommand::AddSubtitles {
            layer: None,
            lines: vec![line("a", 0.0, 1.0)],
            font_size: Some(5000.0),
            y: None,
        };
        assert_eq!(refused(huge).code(), EditError::INVALID);
    }

    #[test]
    fn commands_read_and_write_as_json() {
        let json = r#"{"op":"split","clip":"c1","at":2.5}"#;
        let command: EditCommand = serde_json::from_str(json).unwrap();
        assert_eq!(
            command,
            EditCommand::Split {
                clip: "c1".into(),
                at: 2.5
            }
        );
        assert_eq!(serde_json::to_string(&command).unwrap(), json);
        let cut: EditCommand = serde_json::from_str(r#"{"op":"cut","clip":"c1","at":2,"keep":"right"}"#).unwrap();
        assert_eq!(
            cut,
            EditCommand::Cut {
                clip: "c1".into(),
                at: 2.0,
                keep: Keep::Right
            }
        );
    }
}
