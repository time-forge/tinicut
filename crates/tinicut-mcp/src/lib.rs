//! TiniCut's MCP server: lets AI agents (Claude, Cursor, …) work with the
//! project open in the desktop app, the way the app's own UI does.
//!
//! The desktop app embeds it and serves it over Streamable HTTP on loopback
//! only (`http://127.0.0.1:<port>/mcp`) while the user has turned it on. Every
//! request must carry the app's token (`Authorization: Bearer …`), only
//! loopback `Host` values are accepted, and any request with an `Origin` header
//! (i.e. from a web page) is refused, so a website cannot drive the app (DNS
//! rebinding).
//!
//! Editing tools are thin: each builds one [`EditCommand`] naming clips and
//! layers by the ids `get_timeline` shows, and hands it to the app
//! ([`Workspace::edit`]), which applies it on its UI loop like a user's edit
//! (undo, preview). The rules of an edit live in `tinicut-model`.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;
use tinicut_model::{
    Applied, Clip, ClipKind, ClipProps, EditCommand, EditError, Id, Keep, MediaClip, Quality, Rect, Resolution,
    Subtitle, TextClip,
};
use tokio_util::sync::CancellationToken;

/// What the server can see of the running app. The desktop app implements it
/// over a snapshot it refreshes when the project changes.
pub trait Workspace: Send + Sync + 'static {
    /// The open project's name, `None` on the home screen.
    fn project_name(&self) -> Option<String>;
    /// The open project (layers, clips, output format) as JSON.
    fn project(&self) -> Option<serde_json::Value>;
    /// Applies an agent's edit in the app, the way a user's edit is applied (undo, preview), and waits for the
    /// result. Called off the async runtime ([`tokio::task::spawn_blocking`]), so it may block.
    fn edit(&self, command: EditCommand) -> Result<Applied, EditRefused>;
    /// Asks the app for something that is not a timeline edit (projects, media, export) and waits for its answer,
    /// as JSON. Requests that read or write files the user has not chosen wait for the user to agree. Called off the
    /// async runtime, so it may block.
    fn request(&self, request: AppRequest) -> Result<serde_json::Value, EditRefused>;
}

/// What an agent can ask of the app besides timeline edits.
#[derive(Debug, Clone, PartialEq)]
pub enum AppRequest {
    /// The projects in the library (not the trash).
    ListProjects,
    /// Opens a project from the library (the open one is saved first).
    OpenProject { id: String },
    /// Makes an empty project in the library and opens it. Format fields left out take the app's default.
    CreateProject {
        name: String,
        width: Option<i32>,
        height: Option<i32>,
        fps: Option<i32>,
    },
    /// Adds media files to the open project's library, once the user agrees.
    ImportMedia { paths: Vec<String> },
    /// Renders the open project to MP4 where the user chooses (the agent suggests a file name and a size).
    Export {
        file_name: Option<String>,
        resolution: Resolution,
        quality: Quality,
    },
    /// The running or last export: progress, path, result.
    ExportStatus,
}

/// Why the app did not apply an agent's edit.
#[derive(Debug, Clone, PartialEq)]
pub enum EditRefused {
    /// The user is on the home screen.
    NoProject,
    /// The app did not answer in time (busy, or its window is not drawing).
    NoAnswer,
    /// The app does not let agents do this (the message says why and what to ask the user).
    NotAllowed(String),
    /// The model refused the command.
    Refused(EditError),
    /// The user said no (import, export).
    Declined,
}

impl EditRefused {
    pub const NO_PROJECT: &'static str = "NO_PROJECT";
    pub const NO_ANSWER: &'static str = "NO_ANSWER";
    pub const NOT_ALLOWED: &'static str = "NOT_ALLOWED";
    pub const DECLINED: &'static str = "USER_DECLINED";

    /// A stable code agents can branch on; the model's own code for a refused command.
    pub fn code(&self) -> &'static str {
        match self {
            EditRefused::NoProject => Self::NO_PROJECT,
            EditRefused::NoAnswer => Self::NO_ANSWER,
            EditRefused::NotAllowed(_) => Self::NOT_ALLOWED,
            EditRefused::Refused(e) => e.code(),
            EditRefused::Declined => Self::DECLINED,
        }
    }

    fn message(&self) -> String {
        match self {
            EditRefused::NoProject => "No project is open in TiniCut. Ask the user to open one.".into(),
            EditRefused::NoAnswer => "TiniCut did not answer in time. Ask the user to bring its window to the front, \
                                      then try again."
                .into(),
            EditRefused::NotAllowed(why) => why.clone(),
            EditRefused::Refused(e) => e.to_string(),
            EditRefused::Declined => "The user said no in TiniCut. Do not ask again unless they tell you to.".into(),
        }
    }
}

// Tool arguments. Doc comments become the descriptions agents read.

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ClipAt {
    /// Id of the clip (from get_timeline), e.g. "c3".
    pub clip: String,
    /// Time on the timeline, in seconds; must be inside the clip.
    pub at: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CutClip {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// Time on the timeline, in seconds; must be inside the clip.
    pub at: f64,
    /// Which part to keep: "left" (before `at`) or "right" (from `at`). The kept part does not move.
    pub keep: Side,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TrimStart {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// New start in seconds. The end stays; the media in-point moves with the start.
    pub start: f64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetDuration {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// New length in seconds; the start stays.
    pub duration: f64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveClip {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// New start in seconds.
    pub start: f64,
    /// Id of the layer to move it to, e.g. "l2"; leave out to stay on its layer.
    #[serde(default)]
    pub layer: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteClip {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// true: also move the later clips on its layer left to close the gap.
    #[serde(default)]
    pub ripple: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ClipOnly {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LayerOnly {
    /// Id of the layer, e.g. "l2".
    pub layer: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddLayer {
    /// Name shown in the app.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddMedia {
    /// Id of the layer, e.g. "l1".
    pub layer: String,
    /// Path of a video, image or audio file the user imported into the project (the project's `library`).
    pub path: String,
    /// Start on the timeline, in seconds.
    pub start: f64,
    /// Length in seconds.
    pub duration: f64,
    /// Seconds into the file where the clip begins (video and audio).
    #[serde(default)]
    pub inpoint: f64,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AddText {
    /// Id of the layer, e.g. "l3".
    pub layer: String,
    /// The words to show.
    pub text: String,
    /// Start on the timeline, in seconds.
    pub start: f64,
    /// Length in seconds.
    pub duration: f64,
    /// Font size, 6 to 300 (default 40). Sizes scale with the frame width; subtitles read well at 16.
    #[serde(default)]
    pub font_size: Option<f64>,
    /// Horizontal centre, 0 (left edge) to 1 (right edge); default 0.5.
    #[serde(default)]
    pub x: Option<f64>,
    /// Vertical centre, 0 (top) to 1 (bottom); default 0.5. Subtitles sit around 0.9.
    #[serde(default)]
    pub y: Option<f64>,
    /// Colour as "#RRGGBB" or "#AARRGGBB"; default white.
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct SubtitleLine {
    /// The words, at most about 55 characters per line at the default size; "\n" breaks the line.
    pub text: String,
    /// When it shows, in seconds.
    pub start: f64,
    /// When it goes, in seconds.
    pub end: f64,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AddSubtitles {
    /// The lines, each with its words and start and end in seconds. Give `lines` or `srt`, not both.
    #[serde(default)]
    pub lines: Option<Vec<SubtitleLine>>,
    /// The contents of an SRT file (not a path).
    #[serde(default)]
    pub srt: Option<String>,
    /// Id of the layer to put them on; leave out for a new "Subtitles" layer on top.
    #[serde(default)]
    pub layer: Option<String>,
    /// Font size, 6 to 300; default 16 (a line of about 60 characters fits across).
    #[serde(default)]
    pub font_size: Option<f64>,
    /// Vertical centre of the lines, 0 (top) to 1 (bottom); default 0.9.
    #[serde(default)]
    pub y: Option<f64>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetProps {
    /// Id of the clip, e.g. "c3".
    pub clip: String,
    /// Video and audio: 0 mutes, 1 is the original level, at most 10.
    #[serde(default)]
    pub volume: Option<f64>,
    /// Video and image: opacity 0..1.
    #[serde(default)]
    pub alpha: Option<f64>,
    /// Video and image: degrees, clockwise.
    #[serde(default)]
    pub rotation: Option<f64>,
    /// Video and image: position and size on the output frame, in pixels.
    #[serde(default)]
    pub rect: Option<Placement>,
    /// Text clips: the words.
    #[serde(default)]
    pub text: Option<String>,
    /// Text clips: font size, 6 to 300.
    #[serde(default)]
    pub font_size: Option<f64>,
    /// Text clips: horizontal centre, 0 (left) to 1 (right).
    #[serde(default)]
    pub x: Option<f64>,
    /// Text clips: vertical centre, 0 (top) to 1 (bottom).
    #[serde(default)]
    pub y: Option<f64>,
    /// Text clips: colour as "#RRGGBB" or "#AARRGGBB".
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProjectId {
    /// Id of the project, from list_projects.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateProject {
    /// Name shown in the project list (1 to 100 characters).
    pub name: String,
    /// Output width in pixels (16 to 7680); default 1280.
    #[serde(default)]
    pub width: Option<i32>,
    /// Output height in pixels (16 to 7680); default 720.
    #[serde(default)]
    pub height: Option<i32>,
    /// Frames per second (1 to 120); default 30.
    #[serde(default)]
    pub fps: Option<i32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImportMedia {
    /// Absolute paths of video, image or audio files (at most 50).
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExportVideo {
    /// Suggested file name, e.g. "intro.mp4"; the user picks the folder and may change it.
    #[serde(default)]
    pub file_name: Option<String>,
    /// Size to render at: "project" (default, the project's own size), "720p", "1080p", "2k" or "4k". Named by
    /// the short side, so a portrait project stays portrait. The user may change it.
    #[serde(default)]
    pub resolution: Option<String>,
    /// "standard" (default, for sharing) or "high" (about 1.5 times the bitrate, a bigger file). The bitrate grows
    /// with the resolution by itself. The user may change it.
    #[serde(default)]
    pub quality: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The MCP tools, over a [`Workspace`].
#[derive(Clone)]
pub struct TinicutMcp {
    workspace: Arc<dyn Workspace>,
}

#[tool_router]
impl TinicutMcp {
    pub fn new(workspace: Arc<dyn Workspace>) -> Self {
        Self { workspace }
    }

    #[tool(description = "The TiniCut app and the project open in it: name, or that the user is on the home screen.")]
    async fn app_info(&self) -> String {
        match self.workspace.project_name() {
            Some(name) => format!("TiniCut {} is open on project \"{name}\".", env!("CARGO_PKG_VERSION")),
            None => format!(
                "TiniCut {} is on the home screen: no project is open. Ask the user to open one.",
                env!("CARGO_PKG_VERSION")
            ),
        }
    }

    #[tool(
        description = "The open project's timeline as JSON: output format (width, height, fps) and layers \
                       from bottom to top, each with its clips (type, file, start and duration in seconds, \
                       position, rotation, …). Upper layers are drawn on top."
    )]
    async fn get_timeline(&self) -> Result<CallToolResult, ErrorData> {
        let Some(project) = self.workspace.project() else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "No project is open in TiniCut. Ask the user to open one.",
            )]));
        };
        let text =
            serde_json::to_string_pretty(&project).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
    }

    #[tool(
        description = "Splits a clip in two at a time inside it (seconds). The left part keeps the id; returns \
                          the new id of the right part as `created`."
    )]
    async fn split_clip(&self, Parameters(p): Parameters<ClipAt>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::Split {
            clip: p.clip.into(),
            at: p.at,
        })
        .await
    }

    #[tool(
        description = "Cuts a clip at a time inside it (seconds) and deletes one side: keep \"left\" or \
                          \"right\". Nothing moves to fill the gap."
    )]
    async fn cut_clip(&self, Parameters(p): Parameters<CutClip>) -> Result<CallToolResult, ErrorData> {
        let keep = match p.keep {
            Side::Left => Keep::Left,
            Side::Right => Keep::Right,
        };
        self.edit(EditCommand::Cut {
            clip: p.clip.into(),
            at: p.at,
            keep,
        })
        .await
    }

    #[tool(
        description = "Moves a clip's start (seconds) and keeps its end, like dragging its left edge; the media \
                          in-point moves with it."
    )]
    async fn trim_clip_start(&self, Parameters(p): Parameters<TrimStart>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::TrimStart {
            clip: p.clip.into(),
            start: p.start,
        })
        .await
    }

    #[tool(description = "Sets a clip's length in seconds; its start stays.")]
    async fn set_clip_duration(&self, Parameters(p): Parameters<SetDuration>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::SetDuration {
            clip: p.clip.into(),
            duration: p.duration,
        })
        .await
    }

    #[tool(
        description = "Moves a clip to a new start (seconds), onto another layer when `layer` is given. Clips on \
                          one layer may not overlap."
    )]
    async fn move_clip(&self, Parameters(p): Parameters<MoveClip>) -> Result<CallToolResult, ErrorData> {
        let command = EditCommand::Move {
            clip: p.clip.into(),
            start: p.start,
            layer: p.layer.map(Id::new),
        };
        self.edit(command).await
    }

    #[tool(
        description = "Deletes a clip. With `ripple: true` the later clips on its layer move left to close the \
                          gap."
    )]
    async fn delete_clip(&self, Parameters(p): Parameters<DeleteClip>) -> Result<CallToolResult, ErrorData> {
        let clip = p.clip.into();
        self.edit(if p.ripple {
            EditCommand::RippleDelete { clip }
        } else {
            EditCommand::Delete { clip }
        })
        .await
    }

    #[tool(
        description = "Puts a video clip's sound on an audio clip of its own (returned as `created`) and mutes \
                          the video."
    )]
    async fn extract_audio(&self, Parameters(p): Parameters<ClipOnly>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::ExtractAudio { clip: p.clip.into() }).await
    }

    #[tool(
        description = "Adds a video, image or audio clip to a layer. Only files the user imported into the \
                          project can be used. Times in seconds; returns the new clip's id as `created`."
    )]
    async fn add_media_clip(&self, Parameters(p): Parameters<AddMedia>) -> Result<CallToolResult, ErrorData> {
        let path = std::path::PathBuf::from(&p.path);
        let mut media = MediaClip::new(path.clone(), p.start, p.duration);
        media.inpoint = p.inpoint;
        let clip = match tinicut_model::kind_for_path(&path) {
            Some(ClipKind::Video) => Clip::Video(media),
            Some(ClipKind::Image) => Clip::Image(media),
            Some(ClipKind::Audio) => Clip::Audio(media),
            Some(ClipKind::Text) | None => {
                return Ok(error_result(
                    EditRefused::NOT_ALLOWED,
                    "That is not a video, image or audio file TiniCut can use.".into(),
                ));
            }
        };
        self.edit(EditCommand::AddClip {
            layer: p.layer.into(),
            clip,
        })
        .await
    }

    #[tool(
        description = "Adds a title (text clip) to a layer. Times in seconds; returns the new clip's id as \
                          `created`."
    )]
    async fn add_text_clip(&self, Parameters(p): Parameters<AddText>) -> Result<CallToolResult, ErrorData> {
        let color = match p.color.as_deref().map(color) {
            Some(Err(bad)) => return Ok(bad),
            Some(Ok(c)) => Some(c),
            None => None,
        };
        let mut text = TextClip::new(p.text, p.start, p.duration);
        // Out of range sizes clamp here; positions are checked by the model.
        if let Some(size) = p.font_size {
            text.set_font_size(size);
        }
        text.x = p.x.unwrap_or(text.x);
        text.y = p.y.unwrap_or(text.y);
        text.color = color.unwrap_or(text.color);
        self.edit(EditCommand::AddClip {
            layer: p.layer.into(),
            clip: Clip::Text(text),
        })
        .await
    }

    #[tool(
        description = "Adds subtitles: `lines` (each {text, start, end} in seconds) or `srt` (the contents of an \
                          SRT file). They go on a new \"Subtitles\" layer on top (its id is `created`) or on `layer`, \
                          centred near the bottom (y 0.9), size 16. All lines or none: overlapping lines are \
                          refused."
    )]
    async fn add_subtitles(&self, Parameters(p): Parameters<AddSubtitles>) -> Result<CallToolResult, ErrorData> {
        let lines = match (p.lines, p.srt) {
            (Some(lines), None) => lines
                .into_iter()
                .map(|l| Subtitle {
                    text: l.text,
                    start: l.start,
                    end: l.end,
                })
                .collect(),
            (None, Some(srt)) => match tinicut_model::parse_srt(&srt) {
                Ok(lines) => lines,
                Err(why) => {
                    return Ok(error_result(
                        EditError::INVALID,
                        format!("The SRT text does not read: {why}."),
                    ));
                }
            },
            _ => return Ok(error_result(EditError::INVALID, "Give either `lines` or `srt`.".into())),
        };
        self.edit(EditCommand::AddSubtitles {
            layer: p.layer.map(Id::new),
            lines,
            font_size: p.font_size,
            y: p.y,
        })
        .await
    }

    #[tool(description = "Adds an empty layer on top of the others; returns its id as `created`.")]
    async fn add_layer(&self, Parameters(p): Parameters<AddLayer>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::AddLayer { name: p.name }).await
    }

    #[tool(description = "Deletes a layer and every clip on it.")]
    async fn delete_layer(&self, Parameters(p): Parameters<LayerOnly>) -> Result<CallToolResult, ErrorData> {
        self.edit(EditCommand::DeleteLayer { layer: p.layer.into() }).await
    }

    #[tool(
        description = "Changes a clip's volume, opacity, rotation, placement or (text clips) words. Leave a field \
                          out to keep it."
    )]
    async fn set_clip_properties(&self, Parameters(p): Parameters<SetProps>) -> Result<CallToolResult, ErrorData> {
        let props = ClipProps {
            volume: p.volume,
            alpha: p.alpha,
            rect: p.rect.map(|r| Rect {
                x: r.x,
                y: r.y,
                width: r.width,
                height: r.height,
            }),
            rotation: p.rotation,
            text: p.text,
            font_size: p.font_size,
            x: p.x,
            y: p.y,
            color: match p.color.as_deref().map(color) {
                Some(Err(bad)) => return Ok(bad),
                Some(Ok(c)) => Some(c),
                None => None,
            },
        };
        self.edit(EditCommand::SetProps {
            clip: p.clip.into(),
            props,
        })
        .await
    }

    #[tool(
        description = "The projects in the user's library: id, name, format (width, height, fps), duration in \
                          seconds, last change; and which one is open."
    )]
    async fn list_projects(&self) -> Result<CallToolResult, ErrorData> {
        self.ask(AppRequest::ListProjects).await
    }

    #[tool(description = "Opens a project from list_projects in the editor. The open project is saved first.")]
    async fn open_project(&self, Parameters(p): Parameters<ProjectId>) -> Result<CallToolResult, ErrorData> {
        self.ask(AppRequest::OpenProject { id: p.id }).await
    }

    #[tool(
        description = "Makes a new empty project in the library and opens it. Optional output format: width and \
                          height in pixels (e.g. 1080 x 1920 for a vertical video), fps. Returns its id."
    )]
    async fn create_project(&self, Parameters(p): Parameters<CreateProject>) -> Result<CallToolResult, ErrorData> {
        self.ask(AppRequest::CreateProject {
            name: p.name,
            width: p.width,
            height: p.height,
            fps: p.fps,
        })
        .await
    }

    #[tool(
        description = "Adds video, image or audio files (absolute paths; formats in the server instructions) to \
                          the open project's media, after the user agrees in TiniCut (they may take a while). \
                          Returns each file's kind and duration in seconds; then place them with add_media_clip."
    )]
    async fn import_media(&self, Parameters(p): Parameters<ImportMedia>) -> Result<CallToolResult, ErrorData> {
        self.ask(AppRequest::ImportMedia { paths: p.paths }).await
    }

    #[tool(
        description = "Renders the open project to an MP4 file, at its own size or a resolution (720p, 1080p, \
                          2k, 4k), standard or high quality. TiniCut asks the user where to save it (your file name is the suggestion; they may \
                          change the size); the export then runs in the background: follow it with export_status."
    )]
    async fn export_video(&self, Parameters(p): Parameters<ExportVideo>) -> Result<CallToolResult, ErrorData> {
        let resolution = match p.resolution.as_deref().map(Resolution::from_name) {
            None => Resolution::Project,
            Some(Some(r)) => r,
            Some(None) => {
                let message = format!("Unknown resolution: use one of {}.", Resolution::names());
                return Ok(error_result(EditError::INVALID, message));
            }
        };
        let quality = match p.quality.as_deref().map(Quality::from_name) {
            None => Quality::Standard,
            Some(Some(q)) => q,
            Some(None) => {
                let message = format!("Unknown quality: use one of {}.", Quality::names());
                return Ok(error_result(EditError::INVALID, message));
            }
        };
        self.ask(AppRequest::Export {
            file_name: p.file_name,
            resolution,
            quality,
        })
        .await
    }

    #[tool(
        description = "The running or last export of this session: state (idle, running, done, failed), \
                          progress 0..1, the file and the error if it failed."
    )]
    async fn export_status(&self) -> Result<CallToolResult, ErrorData> {
        self.ask(AppRequest::ExportStatus).await
    }
}

impl TinicutMcp {
    /// Hands `request` to the app off the async runtime; its JSON answer is the tool result.
    async fn ask(&self, request: AppRequest) -> Result<CallToolResult, ErrorData> {
        let workspace = self.workspace.clone();
        let answer = tokio::task::spawn_blocking(move || workspace.request(request))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(match answer {
            Ok(body) => CallToolResult::success(vec![ContentBlock::text(body.to_string())]),
            Err(refused) => error_result(refused.code(), refused.message()),
        })
    }

    /// Hands `command` to the app off the async runtime and turns the answer into a tool result.
    async fn edit(&self, command: EditCommand) -> Result<CallToolResult, ErrorData> {
        let workspace = self.workspace.clone();
        let answer = tokio::task::spawn_blocking(move || workspace.edit(command))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(match answer {
            Ok(done) => {
                let body = serde_json::json!({ "ok": true, "created": done.created.map(|id| id.to_string()) });
                CallToolResult::success(vec![ContentBlock::text(body.to_string())])
            }
            Err(refused) => error_result(refused.code(), refused.message()),
        })
    }
}

/// A colour argument as ARGB, or the error result for one that does not read.
fn color(text: &str) -> Result<u32, CallToolResult> {
    tinicut_model::parse_color(text).ok_or_else(|| {
        error_result(
            EditError::INVALID,
            format!("`{text}` is not a colour; use \"#RRGGBB\" or \"#AARRGGBB\"."),
        )
    })
}

/// `{"error": CODE, "message": "..."}` as an error result an agent can act on.
fn error_result(code: &str, message: String) -> CallToolResult {
    let body = serde_json::json!({ "error": code, "message": message });
    CallToolResult::error(vec![ContentBlock::text(body.to_string())])
}

#[tool_handler]
impl ServerHandler for TinicutMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tinicut", env!("CARGO_PKG_VERSION")))
            .with_instructions(instructions())
    }
}

/// What an agent reads when it connects: how to make a video with these tools, from a request as short as "make a
/// 30 second intro about X", without the user knowing file formats or commands.
fn instructions() -> String {
    format!(
        "TiniCut is a desktop video editor; these tools see and edit the project open in the app. \
         Times are seconds; clips and layers are named by the ids get_timeline shows. Each edit is one undo step \
         for the user, who watches the timeline while you work.

To make a video:
1. create_project (or list_projects + open_project). Pick the size from the request: 1920x1080 landscape, \
   1080x1920 vertical.
2. Make the media as files on disk with your own tools (shell, scripts): pictures, voice-over, sound effects, \
   music. TiniCut reads these formats: {formats}. Files stay where they are (the project only points to them), \
   so put them in a folder that will last, not a temporary one. No voice-over service at hand? On macOS: \
   `say -o line1.wav --data-format=LEI16@22050 \"text\"` (plain `say -o x.aiff` makes a file TiniCut cannot \
   read). ffmpeg makes pictures (gradients, drawtext), tones and noise.
3. import_media with absolute paths; the user agrees in TiniCut. Its answer gives each file's duration: use it to \
   place clips one after another.
4. add_layer for each kind of content (layers are drawn bottom to top: pictures first, titles last), then \
   add_media_clip and add_text_clip. Clips on one layer must not overlap; put clips that play together on \
   different layers. set_clip_properties sets volume (music under speech about 0.2-0.3), opacity, position, \
   and a title's size, position and colour.
5. Subtitles: add_subtitles with each spoken line's words and times (keep a line under about 55 characters). \
   Skip it when the video already shows subtitles (made elsewhere and rendered in), or there will be two.
6. get_timeline to check, then export_video (the user picks where to save; pass resolution, e.g. \"1080p\" or \"4k\", \
   when the user asked for a size: titles and placed clips scale with it; quality \"high\" only when asked) and export_status until done.",
        formats = tinicut_model::media_formats()
    )
}

/// A running HTTP server. Dropping it stops the server.
pub struct HttpServer {
    pub addr: SocketAddr,
    pub token: String,
    cancel: CancellationToken,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HttpServer {
    /// The endpoint agents connect to.
    pub fn url(&self) -> String {
        format!("http://{}/mcp", self.addr)
    }

    /// A ready-to-paste command that adds this server to Claude Code.
    pub fn claude_command(&self) -> String {
        format!(
            "claude mcp add --transport http tinicut {} --header \"Authorization: Bearer {}\"",
            self.url(),
            self.token
        )
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Serves the tools on `127.0.0.1:port` (`port` 0: any free port) on a thread
/// of its own, requiring `token` on every request.
pub fn serve_http(workspace: Arc<dyn Workspace>, port: u16, token: String) -> Result<HttpServer> {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .with_context(|| format!("cannot listen on 127.0.0.1:{port}"))?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let cancel = CancellationToken::new();
    let router = router(workspace, token.clone(), cancel.clone());

    let stop = cancel.clone();
    let thread = std::thread::Builder::new().name("tinicut-mcp".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return eprintln!("MCP server: {e}"),
        };
        rt.block_on(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                return;
            };
            let shutdown = async move { stop.cancelled().await };
            if let Err(e) = axum::serve(listener, router).with_graceful_shutdown(shutdown).await {
                eprintln!("MCP server: {e}");
            }
        });
    })?;
    Ok(HttpServer {
        addr,
        token,
        cancel,
        thread: Some(thread),
    })
}

/// A random token for [`serve_http`].
pub fn new_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// `/mcp`, behind the token check. Loopback `Host` only (rmcp's default) and
/// no `Origin` at all: agents send none, browsers always do.
fn router(workspace: Arc<dyn Workspace>, token: String, cancel: CancellationToken) -> axum::Router {
    let config = StreamableHttpServerConfig::default()
        .enforce_origin_validation()
        .with_cancellation_token(cancel);
    let service = StreamableHttpService::new(
        move || Ok(TinicutMcp::new(workspace.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    axum::Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn_with_state(Arc::new(token), require_token))
}

async fn require_token(State(token): State<Arc<String>>, request: Request, next: Next) -> Result<Response, StatusCode> {
    let expected = format!("Bearer {token}");
    let ok = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == expected);
    if ok {
        Ok(next.run(request).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    struct Fixed(Option<serde_json::Value>);

    impl Workspace for Fixed {
        fn project_name(&self) -> Option<String> {
            self.0.as_ref().map(|_| "Demo".into())
        }
        fn project(&self) -> Option<serde_json::Value> {
            self.0.clone()
        }
        fn edit(&self, _command: EditCommand) -> Result<Applied, EditRefused> {
            Err(EditRefused::NoProject)
        }
        fn request(&self, _request: AppRequest) -> Result<serde_json::Value, EditRefused> {
            Err(EditRefused::NoProject)
        }
    }

    fn app() -> axum::Router {
        let project = serde_json::json!({ "output": { "width": 1280 }, "layers": [] });
        router(
            Arc::new(Fixed(Some(project))),
            "secret".into(),
            CancellationToken::new(),
        )
    }

    fn initialize(auth: Option<&str>, origin: Option<&str>) -> Request {
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": { "name": "test", "version": "1" } }
        });
        let mut req = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::HOST, "127.0.0.1:4517")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");
        if let Some(a) = auth {
            req = req.header(header::AUTHORIZATION, a);
        }
        if let Some(o) = origin {
            req = req.header(header::ORIGIN, o);
        }
        req.body(Body::from(body.to_string())).unwrap()
    }

    /// An agent that only gets "make a video about X" learns the whole way from the server's instructions.
    #[test]
    fn the_instructions_teach_an_agent_the_workflow() {
        let info = TinicutMcp::new(Arc::new(Fixed(None))).get_info();
        let text = info.instructions.expect("instructions");
        for needed in [
            "create_project",
            "import_media",
            "absolute",
            "add_media_clip",
            "add_subtitles",
            "export_video",
            "say -o",
            "already",
            tinicut_model::media_formats().as_str(),
        ] {
            assert!(
                text.contains(needed),
                "the instructions should mention `{needed}`:\n{text}"
            );
        }
    }

    #[tokio::test]
    async fn requests_need_the_token() {
        let res = app().oneshot(initialize(None, None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let res = app().oneshot(initialize(Some("Bearer wrong"), None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn web_pages_are_refused() {
        let res = app()
            .oneshot(initialize(Some("Bearer secret"), Some("https://evil.example")))
            .await
            .unwrap();
        assert!(res.status().is_client_error(), "got {}", res.status());
    }

    #[tokio::test]
    async fn an_agent_with_the_token_can_initialize() {
        let res = app().oneshot(initialize(Some("Bearer secret"), None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("tinicut"), "{text}");
    }

    /// Records the commands it gets and answers with `answer`.
    struct Editing {
        open: bool,
        answer: Result<Applied, EditRefused>,
        got: std::sync::Mutex<Vec<EditCommand>>,
        requests: std::sync::Mutex<Vec<AppRequest>>,
        app_answer: Result<serde_json::Value, EditRefused>,
    }

    impl Editing {
        fn new(answer: Result<Applied, EditRefused>) -> Arc<Self> {
            Self::with(answer, Ok(serde_json::json!({ "ok": true })))
        }
        fn answering(app_answer: Result<serde_json::Value, EditRefused>) -> Arc<Self> {
            Self::with(Ok(Applied::default()), app_answer)
        }
        fn with(answer: Result<Applied, EditRefused>, app_answer: Result<serde_json::Value, EditRefused>) -> Arc<Self> {
            Arc::new(Self {
                open: true,
                answer,
                got: Default::default(),
                requests: Default::default(),
                app_answer,
            })
        }
        fn commands(&self) -> Vec<EditCommand> {
            self.got.lock().unwrap().clone()
        }
    }

    impl Workspace for Editing {
        fn project_name(&self) -> Option<String> {
            self.open.then(|| "Demo".into())
        }
        fn project(&self) -> Option<serde_json::Value> {
            self.open.then(|| serde_json::json!({ "layers": [] }))
        }
        fn edit(&self, command: EditCommand) -> Result<Applied, EditRefused> {
            self.got.lock().unwrap().push(command);
            self.answer.clone()
        }
        fn request(&self, request: AppRequest) -> Result<serde_json::Value, EditRefused> {
            self.requests.lock().unwrap().push(request);
            self.app_answer.clone()
        }
    }

    #[tokio::test]
    async fn subtitles_come_from_lines_or_srt() {
        let app = Editing::new(made("l9"));
        let mcp = TinicutMcp::new(app.clone());
        let lines = AddSubtitles {
            lines: Some(vec![SubtitleLine {
                text: "Meet n8n.".into(),
                start: 0.3,
                end: 4.0,
            }]),
            ..AddSubtitles::default()
        };
        let result = mcp.add_subtitles(Parameters(lines)).await.unwrap();
        assert_eq!(text_of(&result)["created"], "l9");
        let srt = AddSubtitles {
            srt: Some("1\n00:00:00,300 --> 00:00:04,000\nMeet n8n.\n".into()),
            layer: Some("l2".into()),
            font_size: Some(24.0),
            y: Some(0.85),
            ..AddSubtitles::default()
        };
        mcp.add_subtitles(Parameters(srt)).await.unwrap();
        let line = Subtitle {
            text: "Meet n8n.".into(),
            start: 0.3,
            end: 4.0,
        };
        assert_eq!(
            app.commands(),
            [
                EditCommand::AddSubtitles {
                    layer: None,
                    lines: vec![line.clone()],
                    font_size: None,
                    y: None
                },
                EditCommand::AddSubtitles {
                    layer: Some("l2".into()),
                    lines: vec![line],
                    font_size: Some(24.0),
                    y: Some(0.85)
                },
            ]
        );
    }

    #[tokio::test]
    async fn bad_subtitles_and_colors_never_reach_the_app() {
        let app = Editing::new(Ok(Applied::default()));
        let mcp = TinicutMcp::new(app.clone());
        for bad in [
            AddSubtitles::default(),
            AddSubtitles {
                srt: Some("not an srt".into()),
                ..AddSubtitles::default()
            },
            AddSubtitles {
                srt: Some("1\n00:00:00,000 --> 00:00:01,000\nA\n".into()),
                lines: Some(vec![]),
                ..AddSubtitles::default()
            },
        ] {
            let result = mcp.add_subtitles(Parameters(bad)).await.unwrap();
            assert_eq!(text_of(&result)["error"], EditError::INVALID);
        }
        let red = SetProps {
            clip: "c1".into(),
            color: Some("red".into()),
            ..SetProps::default()
        };
        assert_eq!(
            text_of(&mcp.set_clip_properties(Parameters(red)).await.unwrap())["error"],
            EditError::INVALID
        );
        assert!(app.commands().is_empty());
    }

    #[tokio::test]
    async fn exports_default_to_the_project_size_and_refuse_unknown_sizes() {
        let app = Editing::answering(Ok(serde_json::json!({})));
        let mcp = TinicutMcp::new(app.clone());
        mcp.export_video(Parameters(ExportVideo {
            file_name: None,
            resolution: None,
            quality: None,
        }))
        .await
        .unwrap();
        for (resolution, quality, hint) in [(Some("8k"), None, "4k"), (None, Some("ultra"), "high")] {
            let bad = ExportVideo {
                file_name: None,
                resolution: resolution.map(Into::into),
                quality: quality.map(Into::into),
            };
            let result = mcp.export_video(Parameters(bad)).await.unwrap();
            assert_eq!(text_of(&result)["error"], EditError::INVALID);
            assert!(text_of(&result)["message"].as_str().unwrap().contains(hint));
        }
        assert_eq!(
            *app.requests.lock().unwrap(),
            [AppRequest::Export {
                file_name: None,
                resolution: Resolution::Project,
                quality: Quality::Standard,
            }],
            "the unknown size never reached the app"
        );
    }

    #[tokio::test]
    async fn project_and_export_tools_ask_the_app() {
        let app = Editing::answering(Ok(serde_json::json!([{ "id": "p1", "name": "Intro" }])));
        let mcp = TinicutMcp::new(app.clone());
        let listed = mcp.list_projects().await.unwrap();
        assert_eq!(
            text_of(&listed),
            serde_json::json!([{ "id": "p1", "name": "Intro" }]),
            "the app's answer as is"
        );
        mcp.open_project(Parameters(ProjectId { id: "p1".into() }))
            .await
            .unwrap();
        let create = CreateProject {
            name: "Shark".into(),
            width: Some(1080),
            height: Some(1920),
            fps: None,
        };
        mcp.create_project(Parameters(create)).await.unwrap();
        mcp.import_media(Parameters(ImportMedia {
            paths: vec!["/r/intro.mp4".into(), "/r/song.mp3".into()],
        }))
        .await
        .unwrap();
        mcp.export_video(Parameters(ExportVideo {
            file_name: Some("shark.mp4".into()),
            resolution: Some("4K".into()),
            quality: Some("high".into()),
        }))
        .await
        .unwrap();
        mcp.export_status().await.unwrap();
        assert_eq!(
            *app.requests.lock().unwrap(),
            [
                AppRequest::ListProjects,
                AppRequest::OpenProject { id: "p1".into() },
                AppRequest::CreateProject {
                    name: "Shark".into(),
                    width: Some(1080),
                    height: Some(1920),
                    fps: None
                },
                AppRequest::ImportMedia {
                    paths: vec!["/r/intro.mp4".into(), "/r/song.mp3".into()]
                },
                AppRequest::Export {
                    file_name: Some("shark.mp4".into()),
                    resolution: Resolution::Uhd,
                    quality: Quality::High,
                },
                AppRequest::ExportStatus,
            ]
        );
    }

    #[tokio::test]
    async fn a_user_who_says_no_is_an_error_result() {
        let mcp = TinicutMcp::new(Editing::answering(Err(EditRefused::Declined)));
        let result = mcp
            .import_media(Parameters(ImportMedia {
                paths: vec!["/r/a.mp4".into()],
            }))
            .await
            .unwrap();
        assert_eq!(result.is_error, Some(true));
        assert_eq!(text_of(&result)["error"], EditRefused::DECLINED);
    }

    fn text_of(result: &CallToolResult) -> serde_json::Value {
        let text = result.content[0].as_text().expect("text").text.clone();
        serde_json::from_str(&text).unwrap_or_else(|_| panic!("JSON result: {text}"))
    }

    fn made(id: &str) -> Result<Applied, EditRefused> {
        Ok(Applied {
            created: Some(id.into()),
        })
    }

    #[tokio::test]
    async fn split_sends_one_command_and_names_the_new_clip() {
        let app = Editing::new(made("c7"));
        let mcp = TinicutMcp::new(app.clone());
        let result = mcp
            .split_clip(Parameters(ClipAt {
                clip: "c1".into(),
                at: 2.5,
            }))
            .await
            .unwrap();
        assert_eq!(result.is_error, Some(false));
        assert_eq!(text_of(&result), serde_json::json!({ "ok": true, "created": "c7" }));
        assert_eq!(
            app.commands(),
            [EditCommand::Split {
                clip: "c1".into(),
                at: 2.5
            }]
        );
    }

    #[tokio::test]
    async fn every_tool_builds_its_command() {
        let app = Editing::new(Ok(Applied::default()));
        let mcp = TinicutMcp::new(app.clone());
        let clip = || ClipOnly { clip: "c1".into() };
        mcp.cut_clip(Parameters(CutClip {
            clip: "c1".into(),
            at: 2.0,
            keep: Side::Right,
        }))
        .await
        .unwrap();
        mcp.trim_clip_start(Parameters(TrimStart {
            clip: "c1".into(),
            start: 1.0,
        }))
        .await
        .unwrap();
        mcp.set_clip_duration(Parameters(SetDuration {
            clip: "c1".into(),
            duration: 3.0,
        }))
        .await
        .unwrap();
        mcp.move_clip(Parameters(MoveClip {
            clip: "c1".into(),
            start: 4.0,
            layer: Some("l2".into()),
        }))
        .await
        .unwrap();
        mcp.delete_clip(Parameters(DeleteClip {
            clip: "c1".into(),
            ripple: true,
        }))
        .await
        .unwrap();
        mcp.extract_audio(Parameters(clip())).await.unwrap();
        mcp.add_layer(Parameters(AddLayer { name: "music".into() }))
            .await
            .unwrap();
        mcp.delete_layer(Parameters(LayerOnly { layer: "l2".into() }))
            .await
            .unwrap();
        let props = SetProps {
            clip: "c1".into(),
            volume: Some(0.5),
            ..SetProps::default()
        };
        mcp.set_clip_properties(Parameters(props)).await.unwrap();
        assert_eq!(
            app.commands(),
            [
                EditCommand::Cut {
                    clip: "c1".into(),
                    at: 2.0,
                    keep: Keep::Right
                },
                EditCommand::TrimStart {
                    clip: "c1".into(),
                    start: 1.0
                },
                EditCommand::SetDuration {
                    clip: "c1".into(),
                    duration: 3.0
                },
                EditCommand::Move {
                    clip: "c1".into(),
                    start: 4.0,
                    layer: Some("l2".into())
                },
                EditCommand::RippleDelete { clip: "c1".into() },
                EditCommand::ExtractAudio { clip: "c1".into() },
                EditCommand::AddLayer { name: "music".into() },
                EditCommand::DeleteLayer { layer: "l2".into() },
                EditCommand::SetProps {
                    clip: "c1".into(),
                    props: ClipProps {
                        volume: Some(0.5),
                        ..ClipProps::default()
                    }
                },
            ]
        );
    }

    #[tokio::test]
    async fn added_clips_get_their_kind_from_the_file() {
        let app = Editing::new(made("c9"));
        let mcp = TinicutMcp::new(app.clone());
        let media = AddMedia {
            layer: "l1".into(),
            path: "/media/a.mp4".into(),
            start: 1.0,
            duration: 2.0,
            inpoint: 0.5,
        };
        mcp.add_media_clip(Parameters(media)).await.unwrap();
        let text = AddText {
            layer: "l1".into(),
            text: "Hello".into(),
            start: 0.0,
            duration: 3.0,
            font_size: Some(30.0),
            y: Some(0.9),
            color: Some("#FFD700".into()),
            ..AddText::default()
        };
        mcp.add_text_clip(Parameters(text)).await.unwrap();
        let commands = app.commands();
        let [
            EditCommand::AddClip {
                clip: Clip::Video(video),
                ..
            },
            EditCommand::AddClip {
                clip: Clip::Text(words),
                ..
            },
        ] = commands.as_slice()
        else {
            panic!("{:?}", app.commands())
        };
        assert_eq!((video.start, video.duration, video.inpoint), (1.0, 2.0, 0.5));
        assert_eq!(words.text, "Hello");
        assert_eq!(
            (words.font_size(), words.x, words.y, words.color),
            (30.0, 0.5, 0.9, 0xFFFF_D700)
        );

        let unknown = AddMedia {
            layer: "l1".into(),
            path: "/etc/passwd".into(),
            start: 0.0,
            duration: 1.0,
            inpoint: 0.0,
        };
        let result = mcp.add_media_clip(Parameters(unknown)).await.unwrap();
        assert_eq!(result.is_error, Some(true));
        assert_eq!(
            app.commands().len(),
            2,
            "a file that is not media never reaches the app"
        );
    }

    #[tokio::test]
    async fn refused_edits_are_error_results_with_a_code() {
        let gone = Editing::new(Err(EditRefused::Refused(EditError::ClipNotFound("c1".into()))));
        let result = TinicutMcp::new(gone)
            .delete_clip(Parameters(DeleteClip {
                clip: "c1".into(),
                ripple: false,
            }))
            .await
            .unwrap();
        assert_eq!(result.is_error, Some(true));
        let body = text_of(&result);
        assert_eq!(body["error"], EditError::CLIP_NOT_FOUND);
        assert!(body["message"].as_str().unwrap().contains("c1"));

        for (refused, code) in [
            (EditRefused::NoProject, EditRefused::NO_PROJECT),
            (EditRefused::NoAnswer, EditRefused::NO_ANSWER),
            (EditRefused::NotAllowed("not imported".into()), EditRefused::NOT_ALLOWED),
        ] {
            let mcp = TinicutMcp::new(Editing::new(Err(refused)));
            let result = mcp
                .extract_audio(Parameters(ClipOnly { clip: "c1".into() }))
                .await
                .unwrap();
            assert_eq!(text_of(&result)["error"], code);
        }
    }

    /// The whole way an agent goes: initialize, then `tools/call` with the session id.
    #[tokio::test]
    async fn an_agent_can_call_an_editing_tool_over_http() {
        let app = Editing::new(made("c7"));
        let router = router(app.clone(), "secret".into(), CancellationToken::new());
        let res = router
            .clone()
            .oneshot(initialize(Some("Bearer secret"), None))
            .await
            .unwrap();
        let session = res.headers()["mcp-session-id"].to_str().unwrap().to_string();
        let post = |body: serde_json::Value| {
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header(header::HOST, "127.0.0.1:4517")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .header(header::AUTHORIZATION, "Bearer secret")
                .header("mcp-session-id", &session)
                .header("mcp-protocol-version", "2025-06-18")
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        let ready = serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        router.clone().oneshot(post(ready)).await.unwrap();
        let call = serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "split_clip", "arguments": { "clip": "c1", "at": 2.5 } }
        });
        let res = router.oneshot(post(call)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains(r#"\"created\":\"c7\""#), "{text}");
        assert_eq!(
            app.commands(),
            [EditCommand::Split {
                clip: "c1".into(),
                at: 2.5
            }]
        );
    }

    #[tokio::test]
    async fn timeline_tool_returns_the_project() {
        let mcp = TinicutMcp::new(Arc::new(Fixed(Some(serde_json::json!({ "layers": [] })))));
        let result = mcp.get_timeline().await.unwrap();
        assert_eq!(result.is_error, Some(false));
        let empty = TinicutMcp::new(Arc::new(Fixed(None)));
        assert_eq!(empty.get_timeline().await.unwrap().is_error, Some(true));
        assert!(empty.app_info().await.contains("home screen"));
    }
}
