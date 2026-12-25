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
//! This is a placeholder: the tools only read. Edits will go through the same
//! edit commands as the UI once those exist, so agent edits get undo too.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use tokio_util::sync::CancellationToken;

/// What the server can see of the running app. The desktop app implements it
/// over a snapshot it refreshes when the project changes.
pub trait Workspace: Send + Sync + 'static {
    /// The open project's name, `None` on the home screen.
    fn project_name(&self) -> Option<String>;
    /// The open project (layers, clips, output format) as JSON.
    fn project(&self) -> Option<serde_json::Value>;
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
}

#[tool_handler]
impl ServerHandler for TinicutMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tinicut", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "TiniCut is a desktop video editor. These tools see the project open in the app. \
                 Start with get_timeline to learn its layers and clips.",
            )
    }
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
