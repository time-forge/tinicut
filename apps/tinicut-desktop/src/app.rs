//! App state, top bar, preview, toasts, file drops and syncing the project into GES.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use tinicut_engine::timeline;
use tinicut_model::{
    Applied, Clip, ClipKind, EditCommand, EditError, Id, Keep, Layer, MediaClip, Project, TextClip, kind_for_path,
};
use tinicut_store::ExportStatus;
use tinicut_store::requests::{FinishExportRequest, FormatInput, ImportProjectRequest, StartExportRequest};
use uuid::Uuid;

use crate::export::ExportJob;
use crate::export_dialog::ExportSettings;
use crate::history::History;
use crate::home::Home;
use crate::media::MediaCache;
use crate::preview::{FrameSlot, Preview};
use crate::storage::{self, Storage};
use crate::theme::{self, icon};
use crate::timeline_view::fmt_time;

/// Save this long after the last change.
const AUTOSAVE_AFTER: Duration = Duration::from_secs(1);

pub const OUTPUT_PRESETS: &[(&str, i32, i32)] = &[
    ("16:9  1280x720", 1280, 720),
    ("16:9  1920x1080", 1920, 1080),
    ("9:16  1080x1920", 1080, 1920),
    ("1:1  1080x1080", 1080, 1080),
    ("4:5  1080x1350", 1080, 1350),
];

pub struct StudioApp {
    pub project: Project,
    /// The embedded MCP server for AI agents ("Agent" in the top bar).
    pub agent: crate::agent::Agent,
    /// The .json file the project came from when there is no database.
    project_path: Option<PathBuf>,
    /// Project database; `None` in tests, or when it could not be opened.
    pub storage: Option<Storage>,
    /// The open project's id in the database.
    pub project_id: Option<Uuid>,
    pub project_name: String,
    /// The project list, shown instead of the editor.
    pub home: Option<Home>,
    /// Export history of the open project, newest first.
    pub exports: Vec<tinicut_store::Export>,
    /// Database record of the running export.
    export_record: Option<Uuid>,
    /// Bin files whose probe (duration, size) has been written to the database.
    probed: std::collections::HashSet<PathBuf>,
    /// The project state the preview currently reflects.
    applied: Option<Project>,
    preview: Option<Preview>,
    frames: FrameSlot,
    texture: Option<egui::TextureHandle>,
    pub selected: Option<(usize, usize)>,
    pub selected_layer: Option<usize>,
    pub playhead: f64,
    /// Pixels per second on the timeline.
    pub zoom: f32,
    pub error: Option<String>,
    /// Transient success message and when it was shown.
    pub notice: Option<(String, Instant)>,
    pub media: MediaCache,
    /// Left panel tab: media, audio, text, effects.
    pub left_tab: usize,
    /// Inspector tab for the current selection.
    pub inspector_tab: usize,
    pub search: String,
    /// Project as last opened or saved, for the "unsaved" marker.
    pub(crate) saved: Project,
    /// Snap clip edges while dragging.
    pub snap: bool,
    /// Keep width and height scale together in the inspector.
    pub uniform_scale: bool,
    pub(crate) export: Option<ExportJob>,
    pub drag: Option<crate::timeline_view::Drag>,
    /// Moving or scaling a picture in the player.
    pub canvas_drag: Option<crate::canvas::CanvasDrag>,
    /// Title sizes as the preview drew them, for their boxes in the player.
    pub text_sizes: crate::canvas::TextSizes,
    /// An agent's request waiting for the user (import, export).
    pub agent_ask: Option<crate::agent_requests::PendingAsk>,
    /// The Export dialog is open, with the size chosen so far.
    pub export_setup: Option<ExportSettings>,
    /// How the last export of this session ended, for agents asking.
    pub last_export: Option<(PathBuf, Result<(), String>)>,
    /// Cached media lengths (seconds) by file.
    pub media_lengths: HashMap<PathBuf, Option<f64>>,
    history: History<Project>,
    /// Last seen project and when it changed (groups typing into one undo step).
    last_edit: Option<(Project, Instant)>,
    pub(crate) ctx: egui::Context,
}

impl StudioApp {
    /// The app: with a database it starts on the project list, and a .json
    /// given on the command line is imported and opened.
    pub fn new(cc: &eframe::CreationContext<'_>, storage: Option<Storage>, project_path: Option<PathBuf>) -> Self {
        theme::install(&cc.egui_ctx);
        let mut app = Self::with_context(cc.egui_ctx.clone(), None);
        app.storage = storage;
        match project_path {
            Some(path) => app.import_project_file(path),
            None if app.storage.is_some() => app.go_home(),
            None => {}
        }
        app
    }

    pub fn with_context(ctx: egui::Context, project_path: Option<PathBuf>) -> Self {
        let mut app = Self {
            project: Project::default(),
            agent: crate::agent::Agent::default(),
            project_path: None,
            storage: None,
            project_id: None,
            project_name: "Untitled".into(),
            home: None,
            exports: Vec::new(),
            export_record: None,
            probed: Default::default(),
            applied: None,
            preview: None,
            frames: Arc::new(Mutex::new(None)),
            texture: None,
            selected: None,
            text_sizes: Default::default(),
            agent_ask: None,
            export_setup: None,
            last_export: None,
            selected_layer: None,
            playhead: 0.0,
            zoom: 60.0,
            error: None,
            notice: None,
            media: MediaCache::new(ctx.clone()),
            left_tab: 0,
            inspector_tab: 0,
            search: String::new(),
            saved: Project::default(),
            snap: true,
            uniform_scale: true,
            export: None,
            drag: None,
            canvas_drag: None,
            media_lengths: HashMap::new(),
            history: History::new(Project::default()),
            last_edit: None,
            ctx,
        };
        if let Some(path) = project_path {
            app.open_project(path);
        }
        app
    }

    // ---- project actions -------------------------------------------------

    /// Opens a .json project without a database.
    fn open_project(&mut self, path: PathBuf) {
        match Project::load(&path) {
            Ok(project) => {
                self.project_name = path
                    .file_stem()
                    .map_or("Untitled".into(), |n| n.to_string_lossy().into_owned());
                self.set_project(project);
                self.project_path = Some(path);
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Makes `project` the edited one, with fresh selection, preview and history.
    fn set_project(&mut self, project: Project) {
        self.project = project;
        self.project_path = None;
        self.project_id = None;
        self.exports.clear();
        self.probed.clear();
        self.selected = None;
        self.selected_layer = None;
        self.playhead = 0.0;
        self.applied = None;
        self.preview = None;
        self.texture = None;
        self.drag = None;
        self.canvas_drag = None;
        self.history.reset(self.project.clone());
        self.saved = self.project.clone();
        self.last_edit = None;
    }

    /// Opens a .json project: imported into the database when there is one
    /// (importing the same file again reopens that project).
    pub fn import_project_file(&mut self, path: PathBuf) {
        // One file, one key: `projects/demo.json` and `./projects/demo.json` are the same project.
        let path = std::path::absolute(&path).map_or(path, |p| tinicut_model::normalize(&p));
        let Some(store) = &self.storage else {
            self.open_project(path);
            return;
        };
        let imported = (|| -> anyhow::Result<Uuid> {
            let project = Project::load(&path)?;
            let request = ImportProjectRequest {
                source_path: path.to_string_lossy().into_owned(),
                name: path
                    .file_stem()
                    .map_or("Imported".into(), |n| n.to_string_lossy().into_owned()),
                content: storage::save_request(&project, &self.media)?,
            };
            Ok(store.block(store.svc().import_project(request))?.id)
        })();
        match imported {
            Ok(id) => self.open_stored(id),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Opens a project from the database in the editor.
    pub fn open_stored(&mut self, id: Uuid) {
        let Some(store) = &self.storage else { return };
        let loaded = store
            .block(store.svc().open_project(id))
            .and_then(|details| Ok((storage::load(&details)?, details.project.name)));
        match loaded {
            Ok((project, name)) => {
                self.set_project(project);
                self.project_id = Some(id);
                self.project_name = name;
                self.home = None;
                self.refresh_exports();
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Creates an empty project in the database and opens it.
    pub fn create_project(&mut self) {
        let Some(store) = &self.storage else { return };
        let request = tinicut_store::requests::CreateProjectRequest {
            name: format!("Project {}", chrono::Local::now().format("%m%d-%H%M")),
            format: FormatInput::default(),
        };
        match store.block(store.svc().create_project(request)) {
            Ok(project) => self.open_stored(project.id),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Saves the open project to the database. False when there is nothing to save to.
    pub fn save_to_db(&mut self, quiet: bool) -> bool {
        let (Some(store), Some(id)) = (&self.storage, self.project_id) else {
            return false;
        };
        let saved = storage::save_request(&self.project, &self.media)
            .and_then(|request| store.block(store.svc().save_project(id, request)));
        match saved {
            Ok(_) => {
                self.saved = self.project.clone();
                if !quiet {
                    self.notify("Saved");
                }
                true
            }
            Err(e) => {
                self.error = Some(format!("Save failed: {e:#}"));
                false
            }
        }
    }

    /// Saves a little while after the last change, once no drag is going on;
    /// also when background analysis has learned more about a bin file.
    fn autosave(&mut self, pointer_down: bool) {
        if self.project_id.is_none() || pointer_down || self.drag.is_some() || self.canvas_drag.is_some() {
            return;
        }
        let probed: Vec<PathBuf> = self
            .project
            .library
            .iter()
            .filter(|p| !self.probed.contains(*p) && self.media.is_ready(p))
            .cloned()
            .collect();
        if !probed.is_empty() && self.project == self.saved {
            if self.save_to_db(true) {
                self.probed.extend(probed);
            }
            return;
        }
        if self.project == self.saved {
            return;
        }
        match &self.last_edit {
            Some((_, at)) if at.elapsed() < AUTOSAVE_AFTER => self.ctx.request_repaint_after(AUTOSAVE_AFTER),
            _ => {
                self.save_to_db(true);
            }
        }
    }

    /// Back to the project list, saving first.
    pub fn go_home(&mut self) {
        if self.project_id.is_some() && self.project != self.saved && !self.save_to_db(true) {
            return; // keep the editor open rather than lose changes
        }
        if self.storage.is_none() {
            return;
        }
        self.set_project(Project::default());
        self.project_name = "Untitled".into();
        let mut home = Home::default();
        home.refresh(self.storage.as_ref(), &mut self.error);
        self.home = Some(home);
    }

    pub fn refresh_exports(&mut self) {
        let (Some(store), Some(id)) = (&self.storage, self.project_id) else {
            return;
        };
        match store.block(store.svc().list_exports(id)) {
            Ok(list) => self.exports = list,
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    fn save_project(&mut self, save_as: bool) {
        if !save_as && self.save_to_db(false) {
            return;
        }
        let path = match (&self.project_path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Project", &["json"])
                .set_file_name(format!("{}.json", self.project_name))
                .save_file(),
        };
        let Some(path) = path else { return };
        match self.project.save(&path) {
            Ok(()) => {
                self.notify(format!("Saved {}", path.display()));
                if self.project_id.is_none() {
                    self.saved = self.project.clone();
                    self.project_path = Some(path);
                }
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Adds files one after another, starting at the playhead.
    pub fn add_media_files(&mut self, paths: Vec<PathBuf>) {
        let playhead = self.playhead;
        for path in paths {
            match self.add_media(path) {
                Ok(()) => {
                    if let Some((l, c)) = self.selected {
                        let (s, d) = self.project.layers[l].clips[c].span();
                        self.playhead = s + d;
                    }
                }
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
        self.seek(playhead);
    }

    /// Puts the media at the playhead: on the selected layer if free there, else on a new top layer.
    pub fn add_media(&mut self, path: PathBuf) -> anyhow::Result<()> {
        let (start, layer) = (self.playhead, self.selected_layer);
        self.add_media_at(path, start, layer)
    }

    /// Adds media at `start`: on `layer` if it is free there, otherwise on a
    /// new layer on top. The file is also added to the library.
    pub fn add_media_at(&mut self, path: PathBuf, start: f64, layer: Option<usize>) -> anyhow::Result<()> {
        let kind = kind_for_path(&path).ok_or_else(|| anyhow::anyhow!("unsupported file: {}", path.display()))?;
        let duration = match kind {
            ClipKind::Image => 5.0,
            _ => self
                .media
                .duration(&path)
                .or(timeline::probe_duration(&path)?)
                .unwrap_or(5.0),
        };
        self.project.add_to_library(path.clone());
        let media = MediaClip::new(path, start, duration);
        let clip = match kind {
            ClipKind::Video => Clip::Video(media),
            ClipKind::Image => Clip::Image(media),
            ClipKind::Audio => Clip::Audio(media),
            ClipKind::Text => unreachable!(),
        };
        self.place_clip(clip, layer);
        Ok(())
    }

    pub fn add_text_preset_at(&mut self, preset: usize, start: f64, layer: Option<usize>) {
        let p = &crate::library::TEXT_PRESETS[preset];
        let mut text = TextClip::new(p.text, start, 3.0);
        text.font = p.font.into();
        text.color = p.color;
        text.y = p.y;
        self.place_clip(Clip::Text(text), layer);
    }

    /// Puts a clip on `layer` if its span is free there, else on a new top layer; selects it.
    fn place_clip(&mut self, clip: Clip, layer: Option<usize>) {
        let (start, duration) = clip.span();
        let index = match layer {
            Some(i)
                if self
                    .project
                    .layers
                    .get(i)
                    .is_some_and(|l| l.is_free(start, start + duration)) =>
            {
                i
            }
            _ => {
                let name = match clip.kind() {
                    ClipKind::Video => "Video",
                    ClipKind::Image => "Image",
                    ClipKind::Audio => "Audio",
                    ClipKind::Text => "Text",
                };
                self.project
                    .layers
                    .push(Layer::new(format!("{name} {}", self.project.layers.len() + 1)));
                self.project.layers.len() - 1
            }
        };
        let clips = &mut self.project.layers[index].clips;
        clips.push(clip);
        self.selected = Some((index, clips.len() - 1));
        self.selected_layer = Some(index);
    }

    fn add_text(&mut self) {
        let at = self.playhead;
        self.add_text_preset_at(0, at, None);
    }

    pub fn add_layer(&mut self) {
        let n = self.project.layers.len();
        self.project.layers.push(Layer::new(format!("Layer {}", n + 1)));
        self.selected_layer = Some(n);
        self.selected = None;
    }

    /// The id of the selected clip (giving ids first, in case the clip was added since the last frame).
    pub(crate) fn selected_id(&mut self) -> Option<Id> {
        self.project.ensure_ids();
        let (l, c) = self.selected?;
        Some(self.project.layers.get(l)?.clips.get(c)?.id().clone())
    }

    /// Runs an edit through the model's one edit path; on success, selects the clip it made.
    fn edit(&mut self, command: EditCommand) -> Result<Applied, EditError> {
        let done = tinicut_model::apply(&mut self.project, &command)?;
        if let Some((l, c)) = done.created.as_ref().and_then(|id| self.project.find_clip(id)) {
            self.selected = Some((l, c));
            self.selected_layer = Some(l);
        }
        Ok(done)
    }

    /// Shows a refused edit: the app's own sentence for the common cases, the model's message otherwise.
    fn refused(&mut self, err: EditError, outside: &str) {
        match err {
            EditError::OutsideClip { .. } => self.notify(outside),
            other => self.error = Some(other.to_string()),
        }
    }

    pub fn delete_selected(&mut self) {
        let Some(clip) = self.selected_id() else { return };
        self.selected = None;
        if let Err(e) = self.edit(EditCommand::Delete { clip }) {
            self.refused(e, "");
        }
    }

    pub fn split_selected(&mut self) {
        let Some(clip) = self.selected_id() else { return };
        if let Err(e) = self.edit(EditCommand::Split {
            clip,
            at: self.playhead,
        }) {
            self.refused(e, "Put the playhead inside the selected clip to split it");
        }
    }

    /// Deletes the part of the selected clip left (`Keep::Right`, Q) or right
    /// (`Keep::Left`, W) of the playhead.
    pub fn cut_selected(&mut self, keep: Keep) {
        let Some(clip) = self.selected_id() else { return };
        if let Err(e) = self.edit(EditCommand::Cut {
            clip,
            at: self.playhead,
            keep,
        }) {
            self.refused(e, "Put the playhead inside the selected clip to cut it");
        }
    }

    /// Deletes the selected clip and moves the clips after it on its track left.
    pub fn ripple_delete_selected(&mut self) {
        let Some(clip) = self.selected_id() else { return };
        self.selected = None;
        if let Err(e) = self.edit(EditCommand::RippleDelete { clip }) {
            self.refused(e, "");
        }
    }

    /// Moves the selected video's sound onto an audio track of its own.
    pub fn extract_audio_selected(&mut self) {
        self.project.ensure_ids();
        let Some((l, c)) = self.selected else { return };
        let Some(Clip::Video(m)) = self.project.layers.get(l).and_then(|layer| layer.clips.get(c)) else {
            self.notify("Select a video clip to extract its audio");
            return;
        };
        match tinicut_engine::timeline::has_audio(&m.path) {
            Ok(true) => {}
            Ok(false) => return self.notify("This video has no sound"),
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                return;
            }
        }
        let clip = m.id.clone();
        match self.edit(EditCommand::ExtractAudio { clip }) {
            Ok(_) => self.notify("Audio extracted; the video is muted"),
            Err(e) => self.refused(e, ""),
        }
    }

    pub fn move_layer(&mut self, from: usize, to: usize) {
        if to >= self.project.layers.len() || from >= self.project.layers.len() {
            return;
        }
        self.project.layers.swap(from, to);
        let remap = |i: usize| {
            if i == from {
                to
            } else if i == to {
                from
            } else {
                i
            }
        };
        self.selected = self.selected.map(|(l, c)| (remap(l), c));
        self.selected_layer = self.selected_layer.map(remap);
    }

    pub fn delete_layer(&mut self, index: usize) {
        if index >= self.project.layers.len() {
            return;
        }
        self.project.layers.remove(index);
        self.selected = None;
        self.selected_layer = None;
    }

    /// Moves the selected clip to the layer above (`up`) or below.
    pub fn move_clip_layer(&mut self, up: bool) {
        let Some((l, c)) = self.selected else { return };
        let target = if up { l + 1 } else { l.wrapping_sub(1) };
        if target >= self.project.layers.len() {
            if !up {
                return;
            }
            self.project.layers.push(Layer::new(format!("Layer {}", target + 1)));
        }
        let clip = self.project.layers[l].clips.remove(c);
        self.project.layers[target].clips.push(clip);
        self.selected = Some((target, self.project.layers[target].clips.len() - 1));
        self.selected_layer = Some(target);
    }

    // ---- undo / redo -----------------------------------------------------

    /// Commits the project to history once the current edit is finished:
    /// no pointer button held (a whole drag is one step) and, while typing,
    /// half a second without changes.
    pub fn commit_history(&mut self, pointer_down: bool, typing: bool) {
        if pointer_down || self.drag.is_some() || self.canvas_drag.is_some() {
            return;
        }
        if self.last_edit.as_ref().is_none_or(|(p, _)| *p != self.project) {
            self.last_edit = Some((self.project.clone(), Instant::now()));
        }
        let quiet = self
            .last_edit
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(500));
        if !typing || quiet {
            self.history.commit(&self.project);
        } else {
            self.ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Records the project as one undo step now (an edit that is not a gesture, e.g. an agent's).
    pub(crate) fn commit_step(&mut self) {
        self.history.commit(&self.project);
        self.last_edit = None;
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo(&self.project)
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        if let Some(state) = self.history.undo(&self.project) {
            self.restore(state);
        }
    }

    pub fn redo(&mut self) {
        if let Some(state) = self.history.redo(&self.project) {
            self.restore(state);
        }
    }

    fn restore(&mut self, state: Project) {
        self.project = state;
        self.drag = None;
        self.canvas_drag = None;
        let layers = &self.project.layers;
        self.selected = self
            .selected
            .filter(|&(l, c)| layers.get(l).is_some_and(|layer| c < layer.clips.len()));
        self.selected_layer = self.selected_layer.filter(|&l| l < layers.len());
    }

    // ---- playback --------------------------------------------------------

    pub fn toggle_play(&mut self) {
        let duration = self.project.duration();
        if let Some(p) = &mut self.preview {
            if p.is_playing() {
                p.pause();
            } else {
                p.play(duration);
            }
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        self.playhead = seconds.clamp(0.0, self.project.duration().max(0.0));
        if let Some(p) = &self.preview {
            p.seek(self.playhead);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.preview.as_ref().is_some_and(Preview::is_playing)
    }

    /// Pushes project edits into GES: live update when only times/properties
    /// changed, full rebuild when clips, layers or output changed.
    pub fn sync_preview(&mut self) {
        if self.applied.as_ref() == Some(&self.project) {
            return;
        }
        if let Err(e) = self.project.validate() {
            self.error = Some(format!("{e:#}"));
            return;
        }
        let structure_same = self
            .applied
            .as_ref()
            .is_some_and(|a| timeline::same_structure(a, &self.project));
        if !structure_same && self.drag.is_some() {
            // A clip is being dragged across layers: rebuild once it is dropped.
            return;
        }
        let result = match &mut self.preview {
            Some(p) if structure_same => p.update(&self.project),
            _ => self.rebuild_preview(),
        };
        self.error = result.err().map(|e| format!("{e:#}"));
        self.applied = Some(self.project.clone());
    }

    /// Learns the drawn size of the titles on the current frame from the preview (a few property reads).
    pub fn measure_texts(&mut self) {
        let Some(preview) = &self.preview else { return };
        let out_w = self.project.output.width as f64;
        for (l, c) in crate::canvas::visible_at(&self.project, self.playhead) {
            if let Clip::Text(t) = &self.project.layers[l].clips[c]
                && let Some(drawn) = preview.text_drawn(l, c)
                && drawn.text == t.text
                && drawn.font == t.font
            {
                let unit = t.font_size() * out_w;
                let key = (t.text.clone(), t.font_family().to_string());
                self.text_sizes.insert(key, (drawn.width / unit, drawn.height / unit));
            }
        }
    }

    fn rebuild_preview(&mut self) -> anyhow::Result<()> {
        let was_playing = self.is_playing();
        self.preview = None;
        *self.frames.lock().unwrap() = None;
        self.texture = None;
        if self.project.is_empty() {
            return Ok(());
        }
        let mut preview = Preview::new(&self.project, self.frames.clone(), self.ctx.clone(), self.playhead)?;
        if was_playing {
            preview.play(self.project.duration());
        }
        self.preview = Some(preview);
        Ok(())
    }

    // ---- UI --------------------------------------------------------------

    pub fn notify(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Instant::now()));
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        ui.horizontal(|ui| {
            if self.storage.is_some() {
                if ui
                    .add(egui::Button::new(format!("{}  Home", icon::HOUSE)).frame_when_inactive(false))
                    .on_hover_text("Save and go back to all projects")
                    .clicked()
                {
                    self.go_home();
                    return;
                }
            } else {
                ui.label(egui::RichText::new(icon::FILM_SLATE).size(20.0).color(theme::ACCENT));
                ui.label(egui::RichText::new("TiniCut").font(theme::heading(14.5)));
            }
            ui.add_space(10.0);
            if ui
                .add(theme::icon_button(icon::FOLDER_OPEN))
                .on_hover_text("Open a project file (.json)")
                .clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("Project", &["json"]).pick_file()
            {
                self.import_project_file(path);
            }
            if ui
                .add(theme::icon_button(icon::FLOPPY_DISK))
                .on_hover_text("Save project")
                .clicked()
            {
                self.save_project(false);
            }
            if ui
                .add(theme::icon_button(icon::FILE_PLUS))
                .on_hover_text("Export the project as a .json file…")
                .clicked()
            {
                self.save_project(true);
            }
            let status = match (self.project == self.saved, self.project_id.is_some()) {
                (true, true) => format!("{}  Saved to library", icon::CHECK),
                (true, false) => "Saved".to_string(),
                (false, true) => "Saving…".to_string(),
                (false, false) => "● Unsaved changes".to_string(),
            };
            ui.label(egui::RichText::new(status).small().color(theme::TEXT_DIM));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match &self.export {
                    Some(job) => {
                        if ui
                            .add(theme::icon_button(icon::X))
                            .on_hover_text("Cancel export")
                            .clicked()
                        {
                            job.cancel();
                        }
                        ui.add(
                            egui::ProgressBar::new(job.progress())
                                .desired_width(170.0)
                                .fill(theme::ACCENT)
                                .show_percentage(),
                        );
                        ui.label(egui::RichText::new("Exporting").color(theme::TEXT_DIM));
                    }
                    None => {
                        let enabled = !self.project.is_empty() && self.project.validate().is_ok();
                        if ui
                            .add_enabled(enabled, theme::primary_button(format!("{}  Export", icon::EXPORT)))
                            .on_hover_text("Render to MP4 (H.264 + AAC)")
                            .clicked()
                        {
                            self.start_export();
                        }
                    }
                }
                ui.add_space(6.0);
                self.agent_button(ui);
            });
        });
        // Project name centered over the whole bar.
        let name = self.project_name.clone();
        ui.painter().text(
            full.center_top() + egui::vec2(0.0, 15.0),
            egui::Align2::CENTER_CENTER,
            name,
            theme::heading(13.5),
            theme::TEXT,
        );
    }

    /// Per-frame housekeeping before drawing: bus messages, playhead, export.
    pub fn tick(&mut self) {
        if let Some(p) = &mut self.preview {
            if let Some(err) = p.poll() {
                self.error = Some(err);
            }
            if p.refresh_pending() {
                // Waiting for a refresh seek to land; come back for the next one.
                self.ctx.request_repaint_after(Duration::from_millis(16));
            }
            if p.is_playing() {
                self.playhead = p.position();
                self.ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        self.poll_export();
    }

    /// Opens the Export dialog (`export_dialog.rs`).
    fn start_export(&mut self) {
        self.export_setup = Some(ExportSettings::default());
    }

    /// Exports to `path`, a file the user picked, at `settings` (the project itself keeps its size).
    pub(crate) fn start_export_to(&mut self, path: PathBuf, settings: ExportSettings) {
        let (width, height) = settings.resolution.size(&self.project.output);
        let project = self.project.scaled_to(width, height);
        if let Err(e) = project.validate() {
            self.error = Some(format!("{e:#}"));
            return;
        }
        if let Some(p) = &mut self.preview {
            p.pause();
        }
        self.export_record = None;
        if let (Some(store), Some(id)) = (&self.storage, self.project_id) {
            let out = &project.output;
            let request = StartExportRequest {
                output_path: path.to_string_lossy().into_owned(),
                format: FormatInput {
                    width: out.width,
                    height: out.height,
                    fps: out.fps,
                },
            };
            match store.block(store.svc().start_export(id, request)) {
                Ok(record) => self.export_record = Some(record.id),
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
        let video_kbps = settings.quality.video_kbps(width, height, project.output.fps);
        self.export = Some(ExportJob::start(&project, path, video_kbps, self.ctx.clone()));
    }

    /// Writes how an export ended into its history record.
    fn record_export_end(&mut self, result: &Result<(), String>) {
        let (Some(store), Some(record)) = (&self.storage, self.export_record.take()) else {
            return;
        };
        let (status, error) = match result {
            Ok(()) => (ExportStatus::Done, None),
            Err(e) if e.contains("cancelled") => (ExportStatus::Cancelled, None),
            Err(e) => (ExportStatus::Failed, Some(e.chars().take(1000).collect())),
        };
        if let Err(e) = store.block(store.svc().finish_export(record, FinishExportRequest { status, error })) {
            self.error = Some(format!("{e:#}"));
        }
        self.refresh_exports();
    }

    fn poll_export(&mut self) {
        let Some(job) = &self.export else { return };
        if let Some(result) = job.finished() {
            let path = job.path.clone();
            self.export = None;
            self.record_export_end(&result);
            self.last_export = Some((path.clone(), result.clone()));
            match result {
                Ok(()) => self.notify(format!("Exported {}", path.display())),
                Err(e) => self.error = Some(format!("Export failed: {e}")),
            }
        }
    }

    fn preview_area(&mut self, ui: &mut egui::Ui) {
        if let Some(frame) = self.frames.lock().unwrap().take() {
            let image = egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba);
            match &mut self.texture {
                Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                None => self.texture = Some(ui.ctx().load_texture("preview", image, egui::TextureOptions::LINEAR)),
            }
        }

        egui::Panel::top("player-header")
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .stroke(egui::Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Player").font(theme::heading(13.5)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(icon::LIST).color(theme::TEXT_DIM));
                    });
                });
            });
        egui::Panel::bottom("transport")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 8)))
            .show(ui, |ui| self.transport_bar(ui));

        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, theme::BG);
        let avail = area.shrink(12.0);
        let aspect = self.project.output.width as f32 / self.project.output.height as f32;
        let mut size = egui::vec2(avail.width(), avail.width() / aspect);
        if size.y > avail.height() {
            size = egui::vec2(avail.height() * aspect, avail.height());
        }
        let rect = egui::Rect::from_center_size(avail.center(), size);
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, egui::Color32::BLACK);
        match &self.texture {
            Some(t) => {
                painter.image(
                    t.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            None => {
                painter.text(
                    rect.center() - egui::vec2(0.0, 14.0),
                    egui::Align2::CENTER_CENTER,
                    icon::FILM_STRIP,
                    egui::FontId::proportional(40.0),
                    theme::TEXT_DIM,
                );
                painter.text(
                    rect.center() + egui::vec2(0.0, 26.0),
                    egui::Align2::CENTER_CENTER,
                    "Import media on the left, then drag it onto the timeline",
                    egui::FontId::proportional(14.0),
                    theme::TEXT_DIM,
                );
            }
        }
        self.canvas(ui, rect);
    }

    /// Time on the left, play in the middle, ratio and frame rate on the right.
    fn transport_bar(&mut self, ui: &mut egui::Ui) {
        let row = egui::Rect::from_min_size(
            ui.available_rect_before_wrap().min,
            egui::vec2(ui.available_width(), 30.0),
        );
        ui.allocate_rect(row, egui::Sense::hover());

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.label(
                    egui::RichText::new(fmt_time(self.playhead))
                        .font(egui::FontId::monospace(12.5))
                        .color(theme::ACCENT),
                );
                ui.label(
                    egui::RichText::new(format!("/  {}", fmt_time(self.project.duration())))
                        .font(egui::FontId::monospace(12.5))
                        .color(theme::TEXT),
                );
            },
        );

        let center = egui::Rect::from_center_size(row.center(), egui::vec2(120.0, 30.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(center)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                if ui
                    .add(theme::icon_button(icon::SKIP_BACK))
                    .on_hover_text("Go to start")
                    .clicked()
                {
                    self.seek(0.0);
                }
                let glyph = if self.is_playing() { icon::PAUSE } else { icon::PLAY };
                let play = egui::Button::new(egui::RichText::new(glyph).size(22.0))
                    .frame_when_inactive(false)
                    .min_size(egui::vec2(34.0, 30.0));
                if ui
                    .add_enabled(self.preview.is_some(), play)
                    .on_hover_text("Play / pause (Space)")
                    .clicked()
                {
                    self.toggle_play();
                }
                if ui
                    .add(theme::icon_button(icon::SKIP_FORWARD))
                    .on_hover_text("Go to end")
                    .clicked()
                {
                    let end = self.project.duration();
                    self.seek(end);
                }
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                let out = &mut self.project.output;
                egui::ComboBox::from_id_salt("fps")
                    .width(70.0)
                    .selected_text(format!("{} fps", out.fps))
                    .show_ui(ui, |ui| {
                        for fps in [24, 25, 30, 60] {
                            ui.selectable_value(&mut out.fps, fps, format!("{fps} fps"));
                        }
                    });
                let current = OUTPUT_PRESETS
                    .iter()
                    .find(|(_, w, h)| *w == out.width && *h == out.height)
                    .map(|(n, _, _)| n.split_whitespace().next().unwrap_or(n).to_string())
                    .unwrap_or_else(|| format!("{}×{}", out.width, out.height));
                egui::ComboBox::from_id_salt("ratio")
                    .width(70.0)
                    .selected_text(format!("{}  {current}", icon::CROP))
                    .show_ui(ui, |ui| {
                        for (name, w, h) in OUTPUT_PRESETS {
                            if ui
                                .selectable_label(out.width == *w && out.height == *h, *name)
                                .clicked()
                            {
                                out.width = *w;
                                out.height = *h;
                            }
                        }
                    });
            },
        );
    }

    /// Floating messages: success fades after a few seconds, errors stay until closed or fixed.
    fn toasts(&mut self, ctx: &egui::Context) {
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(4))
        {
            self.notice = None;
        }
        let (glyph, color, text, is_error) = match (&self.error, &self.notice) {
            (Some(e), _) => (icon::WARNING_CIRCLE, theme::DANGER, e.clone(), true),
            (None, Some((n, _))) => (icon::CHECK_CIRCLE, theme::SUCCESS, n.clone(), false),
            _ => return,
        };
        if !is_error {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 58.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::SURFACE_HI)
                    .stroke(egui::Stroke::new(1.0, color.linear_multiply(0.6)))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(120),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(glyph).size(17.0).color(color));
                            ui.add(egui::Label::new(text).wrap());
                            if ui.add(theme::icon_button(icon::X)).clicked() {
                                if is_error {
                                    self.error = None;
                                } else {
                                    self.notice = None;
                                }
                            }
                        });
                    });
            });
    }

    /// Files dragged in from Finder: an overlay while hovering, added at the playhead on drop.
    fn file_drops(&mut self, ctx: &egui::Context) {
        let (hovering, dropped) = ctx.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect::<Vec<PathBuf>>(),
            )
        });
        if hovering {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            let screen = ctx.content_rect();
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(170));
            let card = egui::Rect::from_center_size(screen.center(), egui::vec2(420.0, 160.0));
            painter.rect(
                card,
                16.0,
                theme::SURFACE,
                egui::Stroke::new(2.0, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
            painter.text(
                card.center() - egui::vec2(0.0, 20.0),
                egui::Align2::CENTER_CENTER,
                icon::DOWNLOAD_SIMPLE,
                egui::FontId::proportional(36.0),
                theme::ACCENT,
            );
            painter.text(
                card.center() + egui::vec2(0.0, 28.0),
                egui::Align2::CENTER_CENTER,
                format!("Drop to add at {}", fmt_time(self.playhead)),
                theme::heading(16.0),
                theme::TEXT,
            );
        }
        if !dropped.is_empty() {
            let (supported, skipped): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| kind_for_path(p).is_some());
            if !skipped.is_empty() {
                self.error = Some(format!(
                    "Unsupported file(s): {}",
                    skipped
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            self.add_media_files(supported);
        }
    }

    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            // Text fields keep their own ⌘Z.
            return;
        }
        let (undo, redo) = ctx.input_mut(|i| {
            let redo = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
            (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
        });
        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
        // ⌘B splits, ⌘⇧D deletes and closes the gap.
        let (split_b, ripple) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::B),
                i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::D),
            )
        });
        // Single keys only without ⌘/Ctrl/Alt, so ⌘W and friends stay the system's.
        let (space, split, text, delete, cut_left, cut_right) = ctx.input(|i| {
            let plain = |key| i.key_pressed(key) && !i.modifiers.command && !i.modifiers.alt;
            (
                plain(egui::Key::Space),
                plain(egui::Key::S),
                plain(egui::Key::T),
                plain(egui::Key::Delete) || plain(egui::Key::Backspace),
                plain(egui::Key::Q),
                plain(egui::Key::W),
            )
        });
        let split = split || split_b;
        if ripple {
            self.ripple_delete_selected();
        }
        if cut_left {
            self.cut_selected(Keep::Right);
        }
        if cut_right {
            self.cut_selected(Keep::Left);
        }
        if space {
            self.toggle_play();
        }
        if split {
            self.split_selected();
        }
        if text {
            self.add_text();
        }
        if delete {
            self.delete_selected();
        }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.run_agent_edits();
        if self.home.is_some() {
            self.home_screen(ui);
            self.toasts(&ctx);
            return;
        }
        // Clips added by drags, drops and the library get their ids here, so every command can name them.
        self.project.ensure_ids();
        self.tick();
        self.shortcuts(&ctx);
        self.file_drops(&ctx);

        let panel = |margin: i8| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::same(margin))
        };
        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(12, 7)),
            )
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("timeline")
            .resizable(true)
            .default_size(340.0)
            .min_size(180.0)
            .frame(panel(6).stroke(egui::Stroke::new(1.0, theme::BORDER)))
            .show(ui, |ui| self.timeline_panel(ui));
        egui::Panel::left("library")
            .resizable(true)
            .default_size(360.0)
            .min_size(260.0)
            .frame(panel(10).stroke(egui::Stroke::new(1.0, theme::BORDER)))
            .show(ui, |ui| self.library_panel(ui));
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(340.0)
            .min_size(280.0)
            .frame(panel(14).stroke(egui::Stroke::new(1.0, theme::BORDER)))
            .show(ui, |ui| self.inspector(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::PANEL))
            .show(ui, |ui| self.preview_area(ui));
        self.toasts(&ctx);
        self.export_dialog(&ctx);
        self.agent_ask_dialog(&ctx);

        let pointer_down = ctx.input(|i| i.pointer.any_down());
        self.commit_history(pointer_down, ctx.egui_wants_keyboard_input());
        self.autosave(pointer_down);
        self.sync_preview();
        self.measure_texts();
        self.sync_agent();
    }

    fn on_exit(&mut self) {
        if self.project_id.is_some() && self.project != self.saved {
            self.save_to_db(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn assets() -> Option<PathBuf> {
        let dir = crate::repo_root().join("assets");
        dir.join("logo.png").exists().then_some(dir)
    }

    fn app() -> StudioApp {
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        StudioApp::with_context(egui::Context::default(), None)
    }

    /// A database in a fresh temporary folder.
    fn temp_storage() -> Storage {
        let dir = std::env::temp_dir().join(format!("tinicut-test-{}", uuid::Uuid::now_v7()));
        Storage::open(&dir.join("studio.db")).unwrap()
    }

    fn app_with_db() -> StudioApp {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        app.storage = Some(temp_storage());
        app
    }

    #[test]
    fn projects_persist_in_the_database() {
        let mut app = app_with_db();
        app.go_home();
        assert!(app.home.as_ref().unwrap().projects.is_empty());

        app.create_project();
        assert!(app.home.is_none(), "the new project opens in the editor");
        let id = app.project_id.unwrap();
        app.add_text();
        app.project.library.push("/m/clip.mp4".into());
        assert!(app.save_to_db(true));

        app.go_home();
        let listed = &app.home.as_ref().unwrap().projects;
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id, listed[0].duration_ms), (id, 3000));

        app.open_stored(id);
        assert_eq!(app.project.layers.len(), 1);
        assert_eq!(
            app.project.library,
            [PathBuf::from("/m/clip.mp4")],
            "the bin comes back from project_media"
        );
        assert_eq!(app.project, app.saved, "freshly opened = nothing to save");
    }

    #[test]
    fn going_home_saves_pending_edits() {
        let mut app = app_with_db();
        app.create_project();
        let id = app.project_id.unwrap();
        app.add_text();
        app.go_home(); // no explicit save
        app.open_stored(id);
        assert_eq!(app.project.layers.len(), 1);
    }

    #[test]
    fn importing_a_file_twice_reopens_the_same_project() {
        let demo = crate::repo_root().join("projects/demo.json");
        let mut app = app_with_db();
        app.import_project_file(demo.clone());
        let first = app.project_id.unwrap();
        assert_eq!(app.project_name, "demo");
        assert_eq!(app.project.layers.len(), 5);
        app.project.layers.pop();
        app.save_to_db(true);

        app.import_project_file(demo);
        assert_eq!(app.project_id, Some(first));
        assert_eq!(app.project.layers.len(), 4, "edits kept");
    }

    #[test]
    fn export_outcome_is_recorded() {
        let mut app = app_with_db();
        app.create_project();
        let id = app.project_id.unwrap();
        for outcome in [
            Ok(()),
            Err("export cancelled".to_string()),
            Err("no encoder".to_string()),
        ] {
            let store = app.storage.as_ref().unwrap();
            let request = StartExportRequest {
                output_path: "/out/a.mp4".into(),
                format: FormatInput::default(),
            };
            app.export_record = Some(store.block(store.svc().start_export(id, request)).unwrap().id);
            app.record_export_end(&outcome);
        }
        let statuses: Vec<_> = app.exports.iter().map(|e| (e.status, e.error.clone())).collect();
        assert_eq!(
            statuses,
            [
                (ExportStatus::Failed, Some("no encoder".into())),
                (ExportStatus::Cancelled, None),
                (ExportStatus::Done, None)
            ]
        );
    }

    /// Plays for a while; returns the playhead reached.
    fn play_for(app: &mut StudioApp, ms: u64) -> f64 {
        app.toggle_play();
        for _ in 0..ms / 50 {
            std::thread::sleep(Duration::from_millis(50));
            app.tick();
        }
        app.playhead
    }

    #[test]
    fn image_alone_plays() {
        let Some(dir) = assets() else { return };
        let mut app = app();
        app.add_media(dir.join("logo.png")).unwrap();
        app.sync_preview();
        assert_eq!(app.error, None);
        assert!(
            app.is_playing() || play_for(&mut app, 1000) > 0.5,
            "playhead did not move"
        );
    }

    #[test]
    fn media_goes_to_the_playhead() {
        let Some(dir) = assets() else { return };
        let mut app = app();
        app.add_media(dir.join("logo.png")).unwrap(); // layer 0: 0..5
        app.selected_layer = Some(0);
        app.playhead = 3.0;
        app.add_media(dir.join("logo.png")).unwrap(); // 3..8 overlaps -> new layer
        assert_eq!(app.project.layers.len(), 2);
        assert_eq!(app.project.layers[1].clips[0].span(), (3.0, 5.0));

        app.selected_layer = Some(0);
        app.playhead = 6.0;
        app.add_media(dir.join("logo.png")).unwrap(); // 6..11 free on layer 0
        assert_eq!(app.project.layers.len(), 2);
        assert_eq!(app.project.layers[0].clips[1].span(), (6.0, 5.0));
    }

    #[test]
    fn undo_redo_restores_project_and_selection() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        app.add_text();
        app.commit_history(false, false);
        app.project.layers[0].clips[0].set_start(2.0);
        // Still dragging: nothing is committed yet.
        app.commit_history(true, false);
        assert!(app.can_undo());

        app.undo(); // pending move is committed, then undone
        assert_eq!(app.project.layers[0].clips[0].span().0, 0.0);
        app.undo();
        assert!(app.project.layers.is_empty());
        assert_eq!(app.selected, None);
        assert!(!app.can_undo());

        app.redo();
        app.redo();
        assert_eq!(app.project.layers[0].clips[0].span().0, 2.0);
        assert!(!app.can_redo());
    }

    /// Renders the real UI off-screen to `out/ui-*.png` (wgpu, no window).
    #[test]
    #[ignore = "writes screenshots; run with `cargo test -p tinicut-desktop screenshot -- --ignored`"]
    fn screenshot() {
        let Some(_) = assets() else { return };
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let root = crate::repo_root();
        let demo = root.join("projects/demo.json");
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .with_accessibility_check(false)
            .wgpu()
            .build_eframe(|cc| StudioApp::new(cc, Some(temp_storage()), Some(demo)));
        let settle = |harness: &mut egui_kittest::Harness<'_, StudioApp>| {
            for _ in 0..40 {
                harness.step();
                std::thread::sleep(Duration::from_millis(50));
            }
        };

        harness.state_mut().seek(6.0);
        settle(&mut harness);
        std::fs::create_dir_all(root.join("out")).unwrap();
        harness.render().unwrap().save(root.join("out/ui-project.png")).unwrap();

        harness.state_mut().selected = Some((0, 1));
        harness.state_mut().selected_layer = Some(0);
        settle(&mut harness);
        harness.render().unwrap().save(root.join("out/ui-clip.png")).unwrap();

        harness.state_mut().selected = Some((4, 0));
        harness.state_mut().selected_layer = Some(4);
        settle(&mut harness);
        harness.render().unwrap().save(root.join("out/ui-text.png")).unwrap();

        // The logo turned: the selection box must sit on the turned picture.
        {
            let app = harness.state_mut();
            if let Clip::Image(m) = &mut app.project.layers[1].clips[0] {
                m.rotation = Some(-20.0);
            }
            app.selected = Some((1, 0));
            app.selected_layer = Some(1);
        }
        settle(&mut harness);
        harness.render().unwrap().save(root.join("out/ui-rotate.png")).unwrap();

        // What an agent's import and export look like to the user.
        let (reply, _answers) = std::sync::mpsc::channel();
        let files = ["clip2.mp4", "logo.png", "music.wav"]
            .map(|f| tinicut_model::normalize(&root.join("assets").join(f)))
            .to_vec();
        let ask = crate::agent_requests::Ask::Import(files);
        harness.state_mut().agent_ask = Some(crate::agent_requests::PendingAsk::new(ask, reply.clone()));
        settle(&mut harness);
        harness
            .render()
            .unwrap()
            .save(root.join("out/ui-agent-import.png"))
            .unwrap();
        let ask = crate::agent_requests::Ask::Export {
            name: "n8n intro.mp4".into(),
            settings: ExportSettings {
                resolution: tinicut_model::Resolution::Uhd,
                ..ExportSettings::default()
            },
        };
        harness.state_mut().agent_ask = Some(crate::agent_requests::PendingAsk::new(ask, reply));
        settle(&mut harness);
        harness
            .render()
            .unwrap()
            .save(root.join("out/ui-agent-export.png"))
            .unwrap();
        harness.state_mut().agent_ask = None;
        harness.state_mut().export_setup = Some(ExportSettings {
            resolution: tinicut_model::Resolution::Qhd,
            quality: tinicut_model::Quality::High,
        });
        settle(&mut harness);
        harness.render().unwrap().save(root.join("out/ui-export.png")).unwrap();
        harness.state_mut().export_setup = None;

        // The project list, with a few more projects and one in the trash.
        {
            let app = harness.state_mut();
            let store = app.storage.as_ref().unwrap();
            let svc = store.svc();
            let id = app.project_id.unwrap();
            let copy = store.block(svc.duplicate_project(id)).unwrap();
            let rename = tinicut_store::requests::RenameProjectRequest {
                name: "Product teaser".into(),
            };
            store.block(svc.rename_project(copy.id, rename)).unwrap();
            let request = tinicut_store::requests::CreateProjectRequest {
                name: "Empty draft".into(),
                format: FormatInput::default(),
            };
            let empty = store.block(svc.create_project(request)).unwrap();
            let request = tinicut_store::requests::CreateProjectRequest {
                name: "Old test".into(),
                format: FormatInput::default(),
            };
            let old = store.block(svc.create_project(request)).unwrap();
            store.block(svc.trash_project(old.id)).unwrap();
            let _ = empty;
            app.go_home();
        }
        settle(&mut harness);
        harness.render().unwrap().save(root.join("out/ui-home.png")).unwrap();

        harness.state_mut().home.as_mut().unwrap().settings = true;
        settle(&mut harness);
        harness
            .render()
            .unwrap()
            .save(root.join("out/ui-settings.png"))
            .unwrap();
    }
}
