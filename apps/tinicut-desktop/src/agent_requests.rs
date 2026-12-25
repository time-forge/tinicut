//! What agents ask of the app besides timeline edits (`tinicut_mcp::AppRequest`): the project list, opening and
//! creating projects, importing media and exporting. They run on the UI loop like edits (`agent.rs` sends them).
//!
//! Two of them touch files the user has not chosen, so they wait for the user (`PendingAsk`, a dialog):
//! importing reads new files into the project, and exporting writes a file, only where the user picks it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, CornerRadius, FontId, RichText, Sense, Vec2};
use serde_json::{Value, json};
use tinicut_mcp::{AppRequest, EditRefused};
use tinicut_model::{ClipKind, MAX_FRAME};
use tinicut_store::requests::{CreateProjectRequest, FormatInput, ListProjectsQuery};
use uuid::Uuid;

use crate::agent::Reply;
use crate::app::StudioApp;
use crate::export::EXPORT_EXTENSION;
use crate::export_dialog::ExportSettings;
use crate::theme::{self, icon};
use crate::timeline_view::{clip_color, kind_icon};
use crate::widgets;

/// How long a request that needs the user waits for an answer.
pub const ASK_TIMEOUT: Duration = Duration::from_secs(300);
/// Files one import may name.
pub const MAX_IMPORT: usize = 50;
/// Characters kept of a suggested export file name.
const MAX_FILE_NAME: usize = 100;

/// What the agent wants the user to agree to.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Add these media files to the project.
    Import(Vec<PathBuf>),
    /// Export the project at these settings; the file name the agent suggests (a name only, never a folder).
    Export { name: String, settings: ExportSettings },
}

/// A request waiting for the user, with where its answer goes.
pub struct PendingAsk {
    pub ask: Ask,
    reply: Reply,
    deadline: Instant,
}

impl PendingAsk {
    pub fn new(ask: Ask, reply: Reply) -> Self {
        Self {
            ask,
            reply,
            deadline: Instant::now() + ASK_TIMEOUT,
        }
    }
}

/// The user's answer to a [`PendingAsk`].
pub enum Answer {
    Allow,
    /// Export to this file (picked in the save dialog).
    ExportTo(PathBuf),
    Decline,
}

/// The app's answer to a request: now, or once the user has answered.
enum Handled {
    Now(Value),
    Ask(Ask),
}

impl StudioApp {
    /// Handles one request from an agent; `reply` gets the answer now or after the user's.
    pub fn agent_request(&mut self, request: &AppRequest, reply: Reply) {
        match self.handle_request(request) {
            Ok(Handled::Now(value)) => {
                let _ = reply.send(Ok(value));
            }
            Ok(Handled::Ask(_)) if self.agent_ask.is_some() => {
                let busy = "TiniCut is already asking the user something; try again once they have answered.";
                let _ = reply.send(Err(EditRefused::NotAllowed(busy.into())));
            }
            Ok(Handled::Ask(ask)) => {
                self.agent_ask = Some(PendingAsk::new(ask, reply));
                self.ctx.request_repaint();
            }
            Err(refused) => {
                let _ = reply.send(Err(refused));
            }
        }
    }

    fn handle_request(&mut self, request: &AppRequest) -> Result<Handled, EditRefused> {
        if self.drag.is_some() || self.canvas_drag.is_some() {
            return Err(not_allowed(
                "The user is editing in TiniCut right now; try again in a moment.",
            ));
        }
        match request {
            AppRequest::ListProjects => self.list_projects().map(Handled::Now),
            AppRequest::OpenProject { id } => {
                let id = Uuid::parse_str(id).map_err(|_| not_allowed(format!("`{id}` is not a project id.")))?;
                self.leave_project()?;
                self.open_for_agent(id).map(Handled::Now)
            }
            AppRequest::CreateProject {
                name,
                width,
                height,
                fps,
            } => {
                let store = self.storage.as_ref().ok_or_else(no_library)?;
                let default = FormatInput::default();
                let request = CreateProjectRequest {
                    name: name.trim().to_string(),
                    format: FormatInput {
                        width: width.unwrap_or(default.width),
                        height: height.unwrap_or(default.height),
                        fps: fps.unwrap_or(default.fps),
                    },
                };
                // The store checks the request first: a refused one (a bad size) changes nothing.
                let created = store
                    .block(store.svc().create_project(request))
                    .map_err(|e| not_allowed(format!("{e:#}")))?;
                self.leave_project()?;
                self.open_for_agent(created.id).map(Handled::Now)
            }
            AppRequest::ImportMedia { paths } => self.ask_import(paths),
            AppRequest::Export {
                file_name,
                resolution,
                quality,
            } => {
                if self.home.is_some() {
                    return Err(EditRefused::NoProject);
                }
                if self.project.is_empty() {
                    return Err(not_allowed("The project is empty: there is nothing to export."));
                }
                if self.export.is_some() {
                    return Err(not_allowed(
                        "An export is already running; follow it with export_status.",
                    ));
                }
                if !resolution.fits(&self.project.output) {
                    let (w, h) = resolution.size(&self.project.output);
                    return Err(not_allowed(format!(
                        "{} would be {w}×{h} for this project, past the {MAX_FRAME}-pixel limit: choose a smaller size.",
                        resolution.name()
                    )));
                }
                let name = export_file_name(file_name.as_deref(), &self.project_name);
                let settings = ExportSettings {
                    resolution: *resolution,
                    quality: *quality,
                };
                Ok(Handled::Ask(Ask::Export { name, settings }))
            }
            AppRequest::ExportStatus => Ok(Handled::Now(self.export_status())),
        }
    }

    fn list_projects(&self) -> Result<Value, EditRefused> {
        let store = self.storage.as_ref().ok_or_else(no_library)?;
        let list = store
            .block(store.svc().list_projects(ListProjectsQuery::default()))
            .map_err(|e| not_allowed(format!("{e:#}")))?;
        let projects: Vec<Value> = list
            .iter()
            .map(|p| {
                json!({
                    "id": p.id.to_string(),
                    "name": p.name,
                    "width": p.format.width,
                    "height": p.format.height,
                    "fps": p.format.fps,
                    "duration": p.duration_ms as f64 / 1000.0,
                    "updated_at": p.updated_at.to_rfc3339(),
                })
            })
            .collect();
        let open = self.home.is_none().then_some(self.project_id).flatten();
        Ok(json!({ "open": open.map(|id| id.to_string()), "projects": projects }))
    }

    /// Saves the open project before another one replaces it.
    fn leave_project(&mut self) -> Result<(), EditRefused> {
        if self.home.is_none() && self.project_id.is_some() && self.project != self.saved && !self.save_to_db(true) {
            return Err(not_allowed(
                "TiniCut could not save the open project, so it stays open.",
            ));
        }
        Ok(())
    }

    fn open_for_agent(&mut self, id: Uuid) -> Result<Value, EditRefused> {
        if self.storage.is_none() {
            return Err(no_library());
        }
        self.open_stored(id);
        if self.project_id != Some(id) || self.home.is_some() {
            self.error = None; // the agent gets the message instead
            return Err(not_allowed(format!(
                "There is no project with id {id}; see list_projects."
            )));
        }
        self.notify(format!("Agent opened “{}”", self.project_name));
        Ok(json!({ "opened": id.to_string(), "name": self.project_name }))
    }

    fn ask_import(&mut self, paths: &[String]) -> Result<Handled, EditRefused> {
        if self.home.is_some() {
            return Err(EditRefused::NoProject);
        }
        if paths.is_empty() || paths.len() > MAX_IMPORT {
            return Err(not_allowed(format!("Name 1 to {MAX_IMPORT} files.")));
        }
        let mut files = Vec::new();
        let mut bad = Vec::new();
        for raw in paths {
            match media_file(Path::new(raw)) {
                Some(path) => files.push(path),
                None => bad.push(raw.as_str()),
            }
        }
        if !bad.is_empty() {
            return Err(not_allowed(format!(
                "TiniCut cannot read these: {}. Give absolute paths to existing files in one of these formats ({}); \
                 convert others first, e.g. with ffmpeg.",
                bad.join(", "),
                tinicut_model::media_formats()
            )));
        }
        files.dedup();
        if files.iter().all(|f| self.project.is_imported(f)) {
            return Ok(Handled::Now(imported(&files)));
        }
        Ok(Handled::Ask(Ask::Import(files)))
    }

    fn export_status(&self) -> Value {
        if let Some(job) = &self.export {
            return json!({ "state": "running", "progress": job.progress(), "path": job.path });
        }
        match &self.last_export {
            Some((path, Ok(()))) => json!({ "state": "done", "path": path }),
            Some((path, Err(e))) => json!({ "state": "failed", "path": path, "error": e }),
            None => json!({ "state": "idle" }),
        }
    }

    /// Carries out the user's answer to the pending request and tells the agent.
    pub fn answer_ask(&mut self, answer: Answer) {
        let Some(PendingAsk { ask, reply, .. }) = self.agent_ask.take() else {
            return;
        };
        let result = match (ask, answer) {
            (Ask::Import(files), Answer::Allow) => {
                for f in &files {
                    self.project.add_to_library(f.clone());
                }
                self.commit_step();
                self.notify(format!("Agent added {} file(s) to the media", files.len()));
                Ok(imported(&files))
            }
            (Ask::Export { settings, .. }, Answer::ExportTo(path)) => {
                self.start_export_to(path.clone(), settings);
                if self.export.is_some() {
                    self.notify("Agent: exporting");
                    let output = &self.project.output;
                    let (width, height) = settings.resolution.size(output);
                    let video_kbps = settings.video_kbps(output);
                    Ok(json!({ "exporting": path, "width": width, "height": height, "video_kbps": video_kbps }))
                } else {
                    Err(not_allowed(
                        self.error.clone().unwrap_or_else(|| "The export did not start.".into()),
                    ))
                }
            }
            _ => Err(EditRefused::Declined),
        };
        let _ = reply.send(result);
    }

    /// The dialog for a pending request, over everything else. Closes by itself once the agent stopped waiting.
    pub fn agent_ask_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.agent_ask else { return };
        if Instant::now() >= pending.deadline {
            self.agent_ask = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let mut ask = pending.ask.clone();
        let output = self.project.output.clone();
        let seconds = self.project.duration();
        let left = pending.deadline.saturating_duration_since(Instant::now()).as_secs();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("agent-ask"))
            .frame(theme::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.horizontal(|ui| {
                    badge(ui, icon::ROBOT);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("An AI agent asks").font(theme::heading(15.0)));
                        ui.label(
                            RichText::new(format!(
                                "It waits for your answer · {}:{:02} left",
                                left / 60,
                                left % 60
                            ))
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                    });
                });
                ui.add_space(14.0);
                match &mut ask {
                    Ask::Import(files) => {
                        let count = match files.len() {
                            1 => "1 file".to_string(),
                            n => format!("{n} files"),
                        };
                        ui.label(format!("Add {count} to this project's media?"));
                        ui.add_space(6.0);
                        widgets::well(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                for file in files {
                                    file_row(ui, file);
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("The files stay where they are; the project links to them.")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                        let (yes, no) = widgets::dialog_buttons(ui, "Add files", "Don't add");
                        if yes {
                            answer = Some(Answer::Allow);
                        } else if no {
                            answer = Some(Answer::Decline);
                        }
                    }
                    Ask::Export { name, settings } => {
                        ui.label("Export this project to a video file?");
                        ui.add_space(6.0);
                        widgets::well(ui, |ui| file_row(ui, Path::new(name)));
                        ui.add_space(10.0);
                        crate::export_dialog::settings_picker(ui, settings, &output, seconds);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("You choose the folder and the name in the next step.")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                        let (yes, no) = widgets::dialog_buttons(ui, "Choose where…", "Cancel");
                        if yes
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("MP4", &[EXPORT_EXTENSION])
                                .set_file_name(name.as_str())
                                .save_file()
                        {
                            answer = Some(Answer::ExportTo(path));
                        } else if no {
                            answer = Some(Answer::Decline);
                        }
                    }
                }
            });
        if let Some(pending) = &mut self.agent_ask {
            pending.ask = ask; // the size the user picked
        }
        if answer.is_none() && modal.should_close() {
            answer = Some(Answer::Decline);
        }
        if let Some(answer) = answer {
            self.answer_ask(answer);
        }
    }
}

/// A round accent badge with an icon, the dialog's mark.
fn badge(ui: &mut egui::Ui, glyph: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 19.0, theme::ACCENT_DARK);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(20.0),
        theme::ACCENT,
    );
}

/// One file: its kind as a coloured tile, its name, and the folder it is in.
fn file_row(ui: &mut egui::Ui, path: &Path) {
    let kind = tinicut_model::kind_for_path(path).unwrap_or(ClipKind::Video);
    let name = path
        .file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
    let folder = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(6), clip_color(kind));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            kind_icon(kind),
            FontId::proportional(16.0),
            theme::TEXT,
        );
        if folder.is_empty() {
            ui.add(egui::Label::new(RichText::new(name)).truncate());
            return;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(egui::Label::new(RichText::new(name)).truncate());
            ui.add(egui::Label::new(RichText::new(&folder).small().color(theme::TEXT_DIM)).truncate())
                .on_hover_text(path.display().to_string());
        });
    });
}

/// `path` cleaned, if it names an existing video, image or audio file by an absolute path.
fn media_file(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let path = tinicut_model::normalize(path);
    let kind = tinicut_model::kind_for_path(&path)?;
    (kind != ClipKind::Text && std::fs::metadata(&path).is_ok_and(|m| m.is_file())).then_some(path)
}

/// `{"imported": [{"path", "kind"}]}` (`agent.rs` adds each file's duration, off the UI thread).
fn imported(files: &[PathBuf]) -> Value {
    let list: Vec<Value> = files
        .iter()
        .map(|f| {
            let kind = match tinicut_model::kind_for_path(f) {
                Some(ClipKind::Video) => "video",
                Some(ClipKind::Image) => "image",
                Some(ClipKind::Audio) => "audio",
                _ => "unknown",
            };
            json!({ "path": f, "kind": kind })
        })
        .collect();
    json!({ "imported": list })
}

/// A plain file name for an export: the agent's suggestion without folders or odd characters, ending in `.mp4`.
pub fn export_file_name(suggested: Option<&str>, project_name: &str) -> String {
    let clean = |s: &str| -> String {
        let name = Path::new(s)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        name.chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
            .take(MAX_FILE_NAME)
            .collect::<String>()
            .trim_matches(|c: char| c == '.' || c.is_whitespace())
            .to_string()
    };
    let name = suggested.map(clean).filter(|n| !n.is_empty());
    let name = name.or_else(|| Some(clean(project_name)).filter(|n| !n.is_empty()));
    format!("{}.{EXPORT_EXTENSION}", name.as_deref().unwrap_or("export"))
}

fn not_allowed(why: impl Into<String>) -> EditRefused {
    EditRefused::NotAllowed(why.into())
}

fn no_library() -> EditRefused {
    not_allowed("TiniCut is running without a project library; ask the user to open a project file.")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use tinicut_model::{Quality, Resolution};

    use super::*;

    fn app_with_db() -> (StudioApp, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        app.storage = Some(crate::storage::Storage::open(&dir.path().join("studio.db")).unwrap());
        app.go_home();
        (app, dir)
    }

    type Answered = Result<Value, EditRefused>;

    /// Sends a request and returns the answer if there is one now (`None`: it waits for the user).
    fn ask(app: &mut StudioApp, request: AppRequest) -> (Option<Answered>, mpsc::Receiver<Answered>) {
        let (reply, answer) = mpsc::channel();
        app.agent_request(&request, reply);
        (answer.try_recv().ok(), answer)
    }

    fn now(app: &mut StudioApp, request: AppRequest) -> Result<Value, EditRefused> {
        ask(app, request).0.expect("an answer without asking the user")
    }

    fn create(name: &str, size: Option<(i32, i32)>) -> AppRequest {
        AppRequest::CreateProject {
            name: name.into(),
            width: size.map(|s| s.0),
            height: size.map(|s| s.1),
            fps: None,
        }
    }

    #[test]
    fn agents_create_list_and_open_projects() {
        let (mut app, _dir) = app_with_db();
        let shark = now(&mut app, create("Shark", Some((1080, 1920)))).unwrap();
        assert!(app.home.is_none(), "the new project is open");
        assert_eq!((app.project.output.width, app.project.output.height), (1080, 1920));
        let shark_id = shark["opened"].as_str().unwrap().to_string();

        app.add_layer(); // an unsaved change, saved when the agent opens another project
        now(&mut app, create("Intro", None)).unwrap();
        assert_eq!(app.project_name, "Intro");

        let list = now(&mut app, AppRequest::ListProjects).unwrap();
        let names: Vec<&str> = list["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"Shark") && names.contains(&"Intro"));
        assert_eq!(
            list["open"].as_str(),
            Some(app.project_id.unwrap().to_string().as_str())
        );

        now(&mut app, AppRequest::OpenProject { id: shark_id }).unwrap();
        assert_eq!(app.project_name, "Shark");
        assert_eq!(
            app.project.layers.len(),
            1,
            "the change made before leaving it was saved"
        );
    }

    #[test]
    fn bad_project_requests_are_refused_and_change_nothing() {
        let (mut app, _dir) = app_with_db();
        let refused = |r: Result<Value, EditRefused>| r.unwrap_err().code();
        assert_eq!(
            refused(now(&mut app, AppRequest::OpenProject { id: "../etc".into() })),
            EditRefused::NOT_ALLOWED
        );
        let unknown = AppRequest::OpenProject {
            id: Uuid::now_v7().to_string(),
        };
        assert_eq!(refused(now(&mut app, unknown)), EditRefused::NOT_ALLOWED);
        assert_eq!(
            refused(now(&mut app, create("Huge", Some((100_000, 720))))),
            EditRefused::NOT_ALLOWED
        );
        assert_eq!(refused(now(&mut app, create("", None))), EditRefused::NOT_ALLOWED);
        assert!(app.home.is_some(), "still on the project list");
        assert!(app.error.is_none(), "the agent got the message, the user sees no error");

        let mut no_db = StudioApp::with_context(egui::Context::default(), None);
        assert_eq!(
            refused(now(&mut no_db, AppRequest::ListProjects)),
            EditRefused::NOT_ALLOWED
        );
    }

    #[test]
    fn importing_waits_for_the_user() {
        let (mut app, dir) = app_with_db();
        now(&mut app, create("Shark", None)).unwrap();
        let video = dir.path().join("intro.mp4");
        let song = dir.path().join("song.mp3");
        std::fs::write(&video, b"not really a video").unwrap();
        std::fs::write(&song, b"la la").unwrap();
        let paths = vec![
            video.to_string_lossy().into_owned(),
            song.to_string_lossy().into_owned(),
        ];

        let (answer, waiting) = ask(&mut app, AppRequest::ImportMedia { paths: paths.clone() });
        assert!(answer.is_none(), "nothing happens before the user answers");
        assert!(matches!(&app.agent_ask, Some(p) if p.ask == Ask::Import(vec![video.clone(), song.clone()])));
        assert!(!app.project.is_imported(&video));

        // A second request that needs the user while the first one waits.
        let (busy, _) = ask(&mut app, export(None, Resolution::Project));
        assert_eq!(busy.unwrap().unwrap_err().code(), EditRefused::NOT_ALLOWED);

        app.answer_ask(Answer::Allow);
        let done = waiting.try_recv().unwrap().unwrap();
        assert_eq!(done["imported"][1]["kind"], "audio");
        assert!(app.project.is_imported(&video) && app.project.is_imported(&song));

        // Already imported: no question.
        assert!(now(&mut app, AppRequest::ImportMedia { paths }).is_ok());
    }

    #[test]
    fn imports_that_are_not_media_files_are_refused_without_asking() {
        let (mut app, dir) = app_with_db();
        now(&mut app, create("Shark", None)).unwrap();
        let notes = dir.path().join("notes.txt");
        std::fs::write(&notes, b"secret").unwrap();
        let folder = dir.path().join("clips.mp4");
        std::fs::create_dir(&folder).unwrap();
        for path in [
            notes.to_string_lossy().into_owned(),
            folder.to_string_lossy().into_owned(),
            "relative/clip.mp4".into(),
            dir.path().join("missing.mp4").to_string_lossy().into_owned(),
        ] {
            let refused = now(
                &mut app,
                AppRequest::ImportMedia {
                    paths: vec![path.clone()],
                },
            );
            assert_eq!(refused.unwrap_err().code(), EditRefused::NOT_ALLOWED, "{path}");
        }
        assert!(app.agent_ask.is_none());
        let aiff = dir.path().join("voice.aiff");
        std::fs::write(&aiff, b"FORM").unwrap();
        let refused = now(
            &mut app,
            AppRequest::ImportMedia {
                paths: vec![aiff.to_string_lossy().into_owned()],
            },
        );
        let EditRefused::NotAllowed(why) = refused.unwrap_err() else {
            panic!()
        };
        assert!(
            why.contains("wav") && why.contains("voice.aiff"),
            "says what to use instead: {why}"
        );
        let too_many = vec![notes.to_string_lossy().into_owned(); MAX_IMPORT + 1];
        assert!(now(&mut app, AppRequest::ImportMedia { paths: too_many }).is_err());
    }

    #[test]
    fn exports_need_the_user_to_pick_the_file() {
        let (mut app, _dir) = app_with_db();
        now(&mut app, create("Shark", None)).unwrap();
        let empty = now(&mut app, export(None, Resolution::Project));
        assert_eq!(empty.unwrap_err().code(), EditRefused::NOT_ALLOWED, "nothing to export");

        app.project.layers.push(tinicut_model::Layer::new("title"));
        app.project.layers[0]
            .clips
            .push(tinicut_model::Clip::Text(tinicut_model::TextClip::new("Hi", 0.0, 1.0)));
        let (answer, waiting) = ask(&mut app, export(Some("../../.ssh/key"), Resolution::Uhd));
        assert!(answer.is_none());
        let asked = Ask::Export {
            name: "key.mp4".into(),
            settings: ExportSettings {
                resolution: Resolution::Uhd,
                quality: Quality::Standard,
            },
        };
        assert!(
            matches!(&app.agent_ask, Some(p) if p.ask == asked),
            "a name, no folder; the size the agent asked for"
        );
        app.answer_ask(Answer::Decline);
        assert_eq!(waiting.try_recv().unwrap().unwrap_err(), EditRefused::Declined);
        assert!(app.export.is_none());
        assert_eq!(now(&mut app, AppRequest::ExportStatus).unwrap()["state"], "idle");
    }

    /// The whole way: the user picks the file, GStreamer renders it, export_status follows it.
    #[test]
    fn an_export_the_user_allowed_renders_and_reports_done() {
        let _gst = crate::gst_test_lock();
        tinicut_engine::init().unwrap();
        let (mut app, dir) = app_with_db();
        now(&mut app, create("Shark", Some((320, 240)))).unwrap();
        app.project.layers.push(tinicut_model::Layer::new("title"));
        app.project.layers[0]
            .clips
            .push(tinicut_model::Clip::Text(tinicut_model::TextClip::new("Hi", 0.0, 1.0)));
        // Placed in pixels of the 320×240 frame: scaled with the export.
        let mut logo = tinicut_model::MediaClip::new(crate::repo_root().join("assets/logo.png"), 0.0, 1.0);
        logo.rect = Some(tinicut_model::Rect {
            x: 10,
            y: 10,
            width: 100,
            height: 50,
        });
        let mut logos = tinicut_model::Layer::new("logo");
        logos.clips.push(tinicut_model::Clip::Image(logo));
        app.project.layers.push(logos);
        let before = app.project.clone();
        let (_, waiting) = ask(&mut app, export(Some("shark"), Resolution::Hd));
        let out = dir.path().join("picked/shark.mp4");
        app.answer_ask(Answer::ExportTo(out.clone()));
        let started = waiting.try_recv().unwrap().unwrap();
        assert_eq!(started["exporting"], json!(out));
        assert_eq!(
            (started["width"].clone(), started["height"].clone()),
            (json!(960), json!(720))
        );
        let kbps = Quality::Standard.video_kbps(960, 720, app.project.output.fps);
        assert_eq!(started["video_kbps"], json!(kbps));
        assert_eq!(app.project, before, "the project keeps its own size");

        let deadline = Instant::now() + Duration::from_secs(60);
        let state = loop {
            app.tick();
            let status = now(&mut app, AppRequest::ExportStatus).unwrap();
            if status["state"] != "running" || Instant::now() > deadline {
                break status;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(state["state"], "done", "{state}");
        let uri = tinicut_engine::timeline::file_uri(&out).unwrap();
        let asset = ges::UriClipAsset::request_sync(&uri).unwrap();
        let info = ges::prelude::UriClipAssetExt::info(&asset);
        let video = &info.video_streams()[0];
        assert_eq!((video.width(), video.height()), (960, 720), "rendered at 720p");
        // Constant bitrate: the file is about bitrate × length (1 s), not the encoder's own default.
        let expected = u64::from(kbps) * 1000 / 8;
        let size = std::fs::metadata(&out).unwrap().len();
        assert!(
            size > expected / 2 && size < expected * 2,
            "{size} bytes for {expected} expected"
        );
    }

    #[test]
    fn a_size_too_big_for_the_project_is_refused() {
        let (mut app, _dir) = app_with_db();
        now(&mut app, create("Banner", Some((7680, 720)))).unwrap();
        app.project.layers.push(tinicut_model::Layer::new("title"));
        app.project.layers[0]
            .clips
            .push(tinicut_model::Clip::Text(tinicut_model::TextClip::new("Hi", 0.0, 1.0)));
        let refused = now(&mut app, export(None, Resolution::Uhd));
        assert_eq!(refused.unwrap_err().code(), EditRefused::NOT_ALLOWED);
        assert!(app.agent_ask.is_none());
    }

    fn export(file_name: Option<&str>, resolution: Resolution) -> AppRequest {
        AppRequest::Export {
            file_name: file_name.map(Into::into),
            resolution,
            quality: Quality::Standard,
        }
    }

    #[test]
    fn suggested_export_names_lose_folders_and_odd_characters() {
        assert_eq!(export_file_name(Some("/tmp/x/intro.mov"), "P"), "intro.mp4");
        assert_eq!(export_file_name(Some("a<b>|c.mp4"), "P"), "abc.mp4");
        assert_eq!(export_file_name(Some("..."), "Shark"), "Shark.mp4");
        assert_eq!(export_file_name(None, "/// "), "export.mp4");
        assert!(export_file_name(Some(&"x".repeat(500)), "P").len() <= MAX_FILE_NAME + 4);
    }
}
