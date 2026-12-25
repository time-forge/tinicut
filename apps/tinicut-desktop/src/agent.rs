//! "Connect to AI agent": the embedded MCP server (`tinicut-mcp`), off by
//! default. When on, agents on this machine reach the open project at
//! `http://127.0.0.1:4517/mcp` with the app's token.
//!
//! The server runs on its own thread and only reads a snapshot the UI thread
//! refreshes when the project changes, so it never touches the UI's state.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use eframe::egui;
use tinicut_mcp::{HttpServer, Workspace};
use tinicut_model::Project;

use crate::app::StudioApp;
use crate::theme::{self, icon};

/// Port tried first, so agent configs keep working across launches.
pub const PORT: u16 = 4517;

/// What agents see: the open project's name and JSON.
#[derive(Default)]
struct Snapshot {
    state: RwLock<(Option<String>, Option<serde_json::Value>)>,
}

impl Workspace for Snapshot {
    fn project_name(&self) -> Option<String> {
        self.state.read().ok()?.0.clone()
    }
    fn project(&self) -> Option<serde_json::Value> {
        self.state.read().ok()?.1.clone()
    }
}

#[derive(Default)]
pub struct Agent {
    snapshot: Arc<Snapshot>,
    /// What the snapshot holds, to refresh it only on change.
    shown: Option<(String, Project)>,
    server: Option<HttpServer>,
    error: Option<String>,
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
                ui.label(egui::RichText::new("Connect to AI agent").font(theme::heading(13.5)));
                ui.label(
                    egui::RichText::new(
                        "Lets AI agents on this computer (Claude Code, Cursor, …) read the open project over \
                         MCP. Only this machine can connect, with the token below.",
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
            });
    }

    /// Per frame: keep the agents' view of the project current.
    pub fn sync_agent(&mut self) {
        let open = self
            .home
            .is_none()
            .then_some((self.project_name.as_str(), &self.project));
        self.agent.sync(open);
    }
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
