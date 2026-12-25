//! "Connect to AI agent": the embedded MCP server (`tinicut-mcp`), off by
//! default. When on, agents on this machine reach the open project at
//! `http://127.0.0.1:4517/mcp` with the app's token.
//!
//! The server runs on its own thread and only reads a snapshot the UI thread
//! refreshes when the project changes, so it never touches the UI's state.
//! An agent's edit is sent to the UI thread as a job; the UI loop applies it
//! like a user's edit (one undo step, a notice saying what the agent did) and
//! sends the answer back.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use eframe::egui;
use tinicut_mcp::{AppRequest, EditRefused, HttpServer, Workspace};
use tinicut_model::{Applied, Clip, EditCommand, Project};

use crate::app::StudioApp;
use crate::theme::{self, icon};

/// Port tried first, so agent configs keep working across launches.
pub const PORT: u16 = 4517;

/// How long an agent's edit waits for the UI loop.
const EDIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Where the answer to an agent's request goes.
pub type Reply = mpsc::Sender<Result<serde_json::Value, EditRefused>>;

/// An agent's edit or request on its way to the UI loop, with where to send the answer.
enum Job {
    Edit {
        command: EditCommand,
        reply: mpsc::Sender<Result<Applied, EditRefused>>,
    },
    Request {
        request: AppRequest,
        reply: Reply,
    },
}

/// What agents see: the open project's name and JSON, and the way to the UI loop for edits.
struct Snapshot {
    state: RwLock<(Option<String>, Option<serde_json::Value>)>,
    jobs: Mutex<mpsc::Sender<Job>>,
    /// Wakes the UI loop when a job comes in (egui draws only on input or request).
    repaint: Mutex<Option<egui::Context>>,
}

impl Snapshot {
    /// Sends `command` to the UI loop and waits up to `timeout` for its answer.
    fn edit_within(&self, command: EditCommand, timeout: Duration) -> Result<Applied, EditRefused> {
        if self.project_name().is_none() {
            return Err(EditRefused::NoProject);
        }
        let (reply, answer) = mpsc::channel();
        self.send(Job::Edit { command, reply })?;
        answer.recv_timeout(timeout).unwrap_or(Err(EditRefused::NoAnswer))
    }

    /// Sends `request` to the UI loop and waits for its answer: longer when the user has to answer.
    fn request_within(&self, request: AppRequest, timeout: Duration) -> Result<serde_json::Value, EditRefused> {
        let probe = matches!(request, AppRequest::ImportMedia { .. });
        let (reply, answer) = mpsc::channel();
        self.send(Job::Request { request, reply })?;
        let mut value = answer.recv_timeout(timeout).unwrap_or(Err(EditRefused::NoAnswer))?;
        if probe {
            add_durations(&mut value);
        }
        Ok(value)
    }

    fn send(&self, job: Job) -> Result<(), EditRefused> {
        self.jobs
            .lock()
            .map_err(|_| EditRefused::NoAnswer)?
            .send(job)
            .map_err(|_| EditRefused::NoAnswer)?;
        if let Some(ctx) = self.repaint.lock().ok().and_then(|c| c.clone()) {
            ctx.request_repaint();
        }
        Ok(())
    }
}

/// Each imported file's length in seconds (`null` for images), probed here on the agent's thread, not the UI's.
fn add_durations(value: &mut serde_json::Value) {
    let Some(files) = value.get_mut("imported").and_then(|v| v.as_array_mut()) else {
        return;
    };
    for file in files {
        let duration = file
            .get("path")
            .and_then(|p| p.as_str())
            .and_then(|p| tinicut_engine::timeline::probe_duration(Path::new(p)).ok().flatten());
        file["duration"] = serde_json::json!(duration);
    }
}

/// Requests the user answers in a dialog wait this long; the rest as long as an edit.
fn timeout_for(request: &AppRequest) -> Duration {
    match request {
        AppRequest::ImportMedia { .. } | AppRequest::Export { .. } => crate::agent_requests::ASK_TIMEOUT,
        _ => EDIT_TIMEOUT,
    }
}

impl Workspace for Snapshot {
    fn project_name(&self) -> Option<String> {
        self.state.read().ok()?.0.clone()
    }
    fn project(&self) -> Option<serde_json::Value> {
        self.state.read().ok()?.1.clone()
    }
    fn edit(&self, command: EditCommand) -> Result<Applied, EditRefused> {
        self.edit_within(command, EDIT_TIMEOUT)
    }
    fn request(&self, request: AppRequest) -> Result<serde_json::Value, EditRefused> {
        let timeout = timeout_for(&request);
        self.request_within(request, timeout)
    }
}

pub struct Agent {
    snapshot: Arc<Snapshot>,
    /// Edits agents sent, applied by `StudioApp::run_agent_edits`.
    jobs: mpsc::Receiver<Job>,
    /// What the snapshot holds, to refresh it only on change.
    shown: Option<(String, Project)>,
    server: Option<HttpServer>,
    error: Option<String>,
}

impl Default for Agent {
    fn default() -> Self {
        let (send, jobs) = mpsc::channel();
        let snapshot = Snapshot {
            state: RwLock::default(),
            jobs: Mutex::new(send),
            repaint: Mutex::new(None),
        };
        Self {
            snapshot: Arc::new(snapshot),
            jobs,
            shown: None,
            server: None,
            error: None,
        }
    }
}

impl Agent {
    pub fn is_on(&self) -> bool {
        self.server.is_some()
    }

    /// Starts or stops the server.
    pub fn set_on(&mut self, on: bool) {
        self.error = None;
        if !on {
            self.server = None;
            return;
        }
        if self.server.is_some() {
            return;
        }
        let token = stored_token();
        let workspace: Arc<dyn Workspace> = self.snapshot.clone();
        // The usual port, or any free one if something else holds it.
        let started = tinicut_mcp::serve_http(workspace.clone(), PORT, token.clone())
            .or_else(|_| tinicut_mcp::serve_http(workspace, 0, token));
        match started {
            Ok(server) => self.server = Some(server),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Refreshes what agents see: `None` on the home screen.
    pub fn sync(&mut self, open: Option<(&str, &Project)>) {
        let same = match (&self.shown, open) {
            (Some((n, p)), Some((name, project))) => n == name && p == project,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let state = open.map(|(name, project)| (Some(name.to_string()), serde_json::to_value(project).ok()));
        if let Ok(mut s) = self.snapshot.state.write() {
            *s = state.unwrap_or_default();
        }
        self.shown = open.map(|(name, project)| (name.to_string(), project.clone()));
    }
}

/// The token in `<data dir>/tinicut/mcp-token`, created on first use, so the
/// agent's config stays valid. Deleting the file revokes it.
fn stored_token() -> String {
    stored_token_at(token_path().as_deref())
}

/// Reads the token at `path`, or makes a new one and keeps it there.
fn stored_token_at(path: Option<&Path>) -> String {
    if let Some(t) = path
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.trim().to_string())
        .filter(|t| t.len() >= 32)
    {
        // Older versions wrote the file readable by every account on the computer.
        if let Some(p) = path {
            make_private(p);
        }
        return t;
    }
    let token = tinicut_mcp::new_token();
    if let Some(p) = path {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = write_private(p, &token);
    }
    token
}

/// Writes `contents` to a file only this user can read (mode 0600 on Unix), created that way so it is never readable
/// by others, not even for a moment.
fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(contents.as_bytes())?;
    make_private(path); // an existing file keeps its old mode on open
    Ok(())
}

#[cfg(unix)]
fn make_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

/// Windows: files under the user's profile folder are private to the user by default.
#[cfg(not(unix))]
fn make_private(_path: &Path) {}

fn token_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("TINICUT_MCP_TOKEN_FILE") {
        return Some(p.into());
    }
    Some(dirs::data_dir()?.join("tinicut/mcp-token"))
}

impl StudioApp {
    /// The top-bar button and its panel.
    pub fn agent_button(&mut self, ui: &mut egui::Ui) {
        let on = self.agent.is_on();
        let label = egui::RichText::new(format!("{}  Agent", icon::ROBOT)).color(if on {
            theme::ACCENT
        } else {
            theme::TEXT_DIM
        });
        let button = ui
            .add(egui::Button::new(label).frame_when_inactive(false))
            .on_hover_text("Connect to AI agent (MCP)");
        egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(360.0);
                self.agent_panel(ui);
            });
    }

    /// The Agent settings: what it does, the switch, the URL and the command for Claude Code. Shown in the
    /// Agent popup and on the Settings page of the home screen.
    pub fn agent_panel(&mut self, ui: &mut egui::Ui) {
        let on = self.agent.is_on();
        ui.label(egui::RichText::new("Connect to AI agent").font(theme::heading(13.5)));
        ui.label(
            egui::RichText::new(
                "Lets AI agents on this computer (Claude Code, Cursor, …) work with your projects over MCP: \
                 list, open and create them, and edit the open one. Their edits show as notices and ⌘Z \
                 undoes them. Only this machine can connect, with the token below.",
            )
            .small()
            .color(theme::TEXT_DIM),
        );
        ui.add_space(6.0);
        let mut want = on;
        ui.horizontal(|ui| {
            crate::widgets::switch(ui, &mut want);
            ui.label(if on { "On" } else { "Off" });
        });
        if want != on {
            self.agent.set_on(want);
        }
        if let Some(e) = &self.agent.error {
            ui.label(egui::RichText::new(e).small().color(theme::DANGER));
        }
        if let Some(server) = &self.agent.server {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(server.url()).monospace());
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Add it to Claude Code:")
                    .small()
                    .color(theme::TEXT_DIM),
            );
            let command = server.claude_command();
            ui.add(
                egui::Label::new(egui::RichText::new(&command).monospace().small())
                    .wrap()
                    .selectable(true),
            );
            if ui.button(format!("{}  Copy command", icon::COPY)).clicked() {
                ui.ctx().copy_text(command);
                self.notify("Command copied");
            }
        }
    }

    /// Per frame: applies the edits and requests agents sent and answers them.
    pub fn run_agent_edits(&mut self) {
        let jobs: Vec<Job> = self.agent.jobs.try_iter().collect();
        for job in jobs {
            match job {
                Job::Edit { command, reply } => {
                    let answer = self.agent_edit(&command);
                    // The agent may have stopped waiting (timed out): nothing to do then.
                    let _ = reply.send(answer);
                }
                Job::Request { request, reply } => self.agent_request(&request, reply),
            }
        }
    }

    /// One agent edit, applied the way a user's edit is: through the model, as one undo step, with a notice.
    pub fn agent_edit(&mut self, command: &EditCommand) -> Result<Applied, EditRefused> {
        if self.home.is_some() {
            return Err(EditRefused::NoProject);
        }
        if self.drag.is_some() || self.canvas_drag.is_some() {
            return Err(EditRefused::NotAllowed(
                "The user is editing in TiniCut right now; try again in a moment.".into(),
            ));
        }
        self.project.ensure_ids();
        self.agent_may(command)?;
        let selected = self.selected_id();
        self.commit_step(); // an unfinished edit of the user's stays a step of its own
        let done = tinicut_model::apply(&mut self.project, command).map_err(EditRefused::Refused)?;
        self.commit_step();
        self.selected = selected.and_then(|id| self.project.find_clip(&id));
        self.selected_layer = self.selected_layer.filter(|&l| l < self.project.layers.len());
        self.notify(format!("Agent: {}", describe(command)));
        self.sync_agent(); // the agent's next get_timeline sees its edit
        Ok(done)
    }

    /// What the app does not let agents do, whatever the model allows.
    fn agent_may(&self, command: &EditCommand) -> Result<(), EditRefused> {
        match command {
            // Only media the user imported: an agent following a prompt injection cannot pull other files of the
            // user's into a video they may later export and share.
            EditCommand::AddClip { clip, .. } => match clip.media() {
                Some(m) if !self.project.is_imported(&m.path) => Err(EditRefused::NotAllowed(format!(
                    "{} is not in the project's media. Ask the user to import it first.",
                    m.path.display()
                ))),
                _ => Ok(()),
            },
            // The model does not read media: whether the video has sound is the app's to check.
            EditCommand::ExtractAudio { clip } => {
                let path = self
                    .project
                    .find_clip(clip)
                    .and_then(|(l, c)| match &self.project.layers[l].clips[c] {
                        Clip::Video(m) => Some(m.path.clone()),
                        _ => None,
                    });
                match path.map(|p| tinicut_engine::timeline::has_audio(&p)) {
                    Some(Ok(false)) => Err(EditRefused::NotAllowed("This video has no sound.".into())),
                    Some(Err(_)) => Err(EditRefused::NotAllowed("TiniCut could not read this video.".into())),
                    _ => Ok(()), // sound, or not a video: the model answers
                }
            }
            _ => Ok(()),
        }
    }

    /// Per frame: keep the agents' view of the project current.
    pub fn sync_agent(&mut self) {
        if let Ok(mut repaint) = self.agent.snapshot.repaint.lock()
            && repaint.is_none()
        {
            *repaint = Some(self.ctx.clone());
        }
        let open = self
            .home
            .is_none()
            .then_some((self.project_name.as_str(), &self.project));
        self.agent.sync(open);
    }
}

/// "split", "ripple delete", ...: the command's name in its JSON form.
fn describe(command: &EditCommand) -> String {
    serde_json::to_value(command)
        .ok()
        .and_then(|v| v.get("op")?.as_str().map(|op| op.replace('_', " ")))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_follows_the_open_project() {
        let mut agent = Agent::default();
        assert_eq!(agent.snapshot.project_name(), None);
        let project = Project::default();
        agent.sync(Some(("Demo", &project)));
        assert_eq!(agent.snapshot.project_name().as_deref(), Some("Demo"));
        assert!(agent.snapshot.project().unwrap().get("layers").is_some());
        agent.sync(None);
        assert_eq!(agent.snapshot.project(), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_token_file_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tinicut/mcp-token");
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;

        let token = stored_token_at(Some(&path));
        assert_eq!(mode(&path), 0o600, "a new token file");

        // A file left readable by others (older versions, a copy) is made private again.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(stored_token_at(Some(&path)), token);
        assert_eq!(mode(&path), 0o600, "an existing token file");
    }

    /// The app on a project with one layer `l1` holding a 6 s video `c1` (no real file: the edits below need none).
    fn app() -> StudioApp {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = tinicut_model::Layer::new("main");
        layer
            .clips
            .push(tinicut_model::Clip::Video(tinicut_model::MediaClip::new(
                "/m/a.mp4".into(),
                0.0,
                6.0,
            )));
        app.project.layers.push(layer);
        app.project.library.push("/m/a.mp4".into());
        app.project.ensure_ids();
        app.commit_step();
        app.sync_agent();
        app
    }

    fn split(at: f64) -> EditCommand {
        EditCommand::Split { clip: "c2".into(), at }
    }

    #[test]
    fn an_agent_edit_runs_on_the_ui_loop_and_is_one_undo_step() {
        let mut app = app();
        assert_eq!(app.project.layers[0].clips[0].id().as_str(), "c2");
        let workspace = app.agent.snapshot.clone();
        let agent = std::thread::spawn(move || workspace.edit(split(2.0)));
        // The UI loop: frames until the agent has its answer.
        while !agent.is_finished() {
            app.run_agent_edits();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let created = agent.join().unwrap().expect("applied").created.expect("the right part");
        assert_eq!(app.project.layers[0].clips.len(), 2);
        assert!(
            app.notice.as_ref().is_some_and(|(n, _)| n.contains("Agent")),
            "the user sees what the agent did"
        );
        let timeline = app.agent.snapshot.project().unwrap().to_string();
        assert!(timeline.contains(created.as_str()), "agents see the edit at once");
        app.undo();
        assert_eq!(app.project.layers[0].clips.len(), 1, "undo takes the agent's edit back");
    }

    #[test]
    fn refused_agent_edits_change_nothing() {
        let mut app = app();
        let before = app.project.clone();
        let outside = app.agent_edit(&split(9.0)).unwrap_err();
        assert_eq!(outside.code(), tinicut_model::EditError::OUTSIDE_CLIP);

        let mut song = tinicut_model::MediaClip::new("/home/me/secret.mp3".into(), 7.0, 2.0);
        song.id = "c2".into();
        let not_imported = EditCommand::AddClip {
            layer: "l1".into(),
            clip: tinicut_model::Clip::Audio(song),
        };
        assert_eq!(
            app.agent_edit(&not_imported).unwrap_err().code(),
            EditRefused::NOT_ALLOWED
        );
        assert_eq!(app.project, before);
        app.undo();
        assert!(
            app.project.layers.is_empty(),
            "no undo step was added: one undo goes back past the fixture"
        );

        app.home = Some(Default::default());
        assert_eq!(app.agent_edit(&split(2.0)), Err(EditRefused::NoProject));
    }

    #[test]
    fn imported_media_can_be_added() {
        let mut app = app();
        let video = tinicut_model::MediaClip::new("/m/./a.mp4".into(), 6.0, 2.0);
        let add = EditCommand::AddClip {
            layer: "l1".into(),
            clip: tinicut_model::Clip::Video(video),
        };
        app.agent_edit(&add).expect("a file from the library");
        assert_eq!(app.project.layers[0].clips.len(), 2);
    }

    #[test]
    fn an_app_that_does_not_answer_times_out() {
        let app = app();
        let started = std::time::Instant::now();
        let answer = app
            .agent
            .snapshot
            .edit_within(split(2.0), std::time::Duration::from_millis(50));
        assert_eq!(answer, Err(EditRefused::NoAnswer));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn the_server_starts_and_stops() {
        // Any free port, and a throwaway token (not the stored one).
        let mut agent = Agent::default();
        let token = tinicut_mcp::new_token();
        let server = tinicut_mcp::serve_http(agent.snapshot.clone(), 0, token).unwrap();
        assert!(server.url().starts_with("http://127.0.0.1:"));
        agent.server = Some(server);
        assert!(agent.is_on());
        agent.set_on(false);
        assert!(!agent.is_on());
    }
}
