use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

pub const DEFAULT_PORT: u16 = 19840;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliArgs {
    pub initial_file: Option<PathBuf>,
    pub port: u16,
}

/// Parses `--port <PORT>` and optional positional deck file from CLI args,
/// falling back to `REPRESENT_PORT` and `DEFAULT_PORT`.
pub fn parse_cli_args<I, S>(args: I, env_port: Option<&str>) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut initial_file = None;
    let mut cli_port: Option<u16> = None;
    let mut iter = args.into_iter().skip(1);

    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        if s == "--port" {
            if let Some(val) = iter.next() {
                if let Ok(p) = val.as_ref().parse::<u16>() {
                    cli_port = Some(p);
                }
            }
        } else if let Some(val) = s.strip_prefix("--port=") {
            if let Ok(p) = val.parse::<u16>() {
                cli_port = Some(p);
            }
        } else if !s.starts_with('-') && initial_file.is_none() {
            initial_file = Some(PathBuf::from(s));
        }
    }

    let port = cli_port
        .or_else(|| env_port.and_then(|v| v.parse::<u16>().ok()))
        .unwrap_or(DEFAULT_PORT);

    CliArgs { initial_file, port }
}

#[derive(Debug, Clone, Serialize)]
pub struct SlideDto {
    pub index: usize,
    pub markdown: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetadataDto {
    pub background: Option<String>,
    pub align: String,
    pub valign: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppStateDto {
    pub source: String,
    pub slide_count: usize,
    pub active_slide: usize,
    pub presenting: bool,
    pub dirty: bool,
    pub current_file: Option<String>,
    pub metadata: MetadataDto,
}

#[derive(Debug)]
pub enum ApiCommand {
    GetState,
    ListSlides,
    GetSlide { index: usize },
    SetDeck { source: String },
    GoToSlide { index: usize },
    SetPresenting { presenting: bool },
    SetMetadata {
        background: Option<String>,
        align: Option<String>,
        valign: Option<String>,
    },
    OpenFile { path: String },
    SaveFile { path: Option<String> },
}

pub struct ApiRequest {
    pub command: ApiCommand,
    pub reply: mpsc::Sender<ApiResponse>,
}

#[derive(Debug)]
pub struct ApiResponse {
    pub status: u16,
    pub body: serde_json::Value,
}

impl ApiResponse {
    pub fn ok(body: serde_json::Value) -> Self {
        Self { status: 200, body }
    }

    pub fn err(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            body: serde_json::json!({ "error": message.into() }),
        }
    }
}

#[derive(Deserialize)]
struct SetDeckBody {
    source: String,
}

#[derive(Deserialize)]
struct GoToSlideBody {
    index: usize,
}

#[derive(Deserialize)]
struct SetPresentingBody {
    presenting: bool,
}

#[derive(Deserialize)]
struct SetMetadataBody {
    background: Option<String>,
    align: Option<String>,
    valign: Option<String>,
}

#[derive(Deserialize)]
struct OpenFileBody {
    path: String,
}

#[derive(Deserialize, Default)]
struct SaveFileBody {
    path: Option<String>,
}

/// Spawns the embedded local HTTP server on `127.0.0.1:<port>`.
pub fn start_server(
    port: u16,
    tx: mpsc::Sender<ApiRequest>,
    ctx: egui::Context,
    online: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let addr = format!("127.0.0.1:{port}");
        let server = match Server::http(&addr) {
            Ok(s) => {
                online.store(true, Ordering::Relaxed);
                ctx.request_repaint();
                s
            }
            Err(err) => {
                online.store(false, Ordering::Relaxed);
                eprintln!("[represent-api] Failed to bind {addr}: {err}");
                return;
            }
        };

        for mut request in server.incoming_requests() {
            let response = handle_request(&mut request, &tx, &ctx);
            let json = serde_json::to_string(&response.body)
                .unwrap_or_else(|_| r#"{"error":"serialization failed"}"#.to_string());
            let mut http_resp =
                Response::from_string(json).with_status_code(StatusCode(response.status));
            if let Ok(header) = Header::from_bytes("Content-Type", "application/json") {
                http_resp = http_resp.with_header(header);
            }
            let _ = request.respond(http_resp);
        }
        online.store(false, Ordering::Relaxed);
    });
}

fn read_json_body<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T, ApiResponse> {
    let mut buf = String::new();
    if let Err(err) = request.as_reader().read_to_string(&mut buf) {
        return Err(ApiResponse::err(400, format!("Failed to read body: {err}")));
    }
    serde_json::from_str(&buf).map_err(|err| ApiResponse::err(400, format!("Invalid JSON: {err}")))
}

fn dispatch(
    command: ApiCommand,
    tx: &mpsc::Sender<ApiRequest>,
    ctx: &egui::Context,
) -> ApiResponse {
    let (reply_tx, reply_rx) = mpsc::channel();
    if tx.send(ApiRequest { command, reply: reply_tx }).is_err() {
        return ApiResponse::err(503, "App channel closed");
    }
    ctx.request_repaint();
    match reply_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(resp) => resp,
        Err(_) => ApiResponse::err(504, "Timed out waiting for app state"),
    }
}

fn handle_request(
    request: &mut Request,
    tx: &mpsc::Sender<ApiRequest>,
    ctx: &egui::Context,
) -> ApiResponse {
    let method = request.method().clone();
    let url = request.url().split('?').next().unwrap_or("/").to_string();

    match (method, url.as_str()) {
        (Method::Get, "/health") => ApiResponse::ok(serde_json::json!({
            "status": "ok",
            "app": "represent"
        })),
        (Method::Get, "/state") => dispatch(ApiCommand::GetState, tx, ctx),
        (Method::Get, "/slides") => dispatch(ApiCommand::ListSlides, tx, ctx),
        (Method::Get, path) if path.starts_with("/slides/") => {
            let idx_str = &path["/slides/".len()..];
            match idx_str.parse::<usize>() {
                Ok(index) => dispatch(ApiCommand::GetSlide { index }, tx, ctx),
                Err(_) => ApiResponse::err(400, "Invalid slide index"),
            }
        }
        (Method::Put, "/deck") => match read_json_body::<SetDeckBody>(request) {
            Ok(body) => dispatch(ApiCommand::SetDeck { source: body.source }, tx, ctx),
            Err(resp) => resp,
        },
        (Method::Post, "/navigation/slide") => match read_json_body::<GoToSlideBody>(request) {
            Ok(body) => dispatch(ApiCommand::GoToSlide { index: body.index }, tx, ctx),
            Err(resp) => resp,
        },
        (Method::Post, "/presentation") => match read_json_body::<SetPresentingBody>(request) {
            Ok(body) => dispatch(
                ApiCommand::SetPresenting {
                    presenting: body.presenting,
                },
                tx,
                ctx,
            ),
            Err(resp) => resp,
        },
        (Method::Patch, "/metadata") => match read_json_body::<SetMetadataBody>(request) {
            Ok(body) => dispatch(
                ApiCommand::SetMetadata {
                    background: body.background,
                    align: body.align,
                    valign: body.valign,
                },
                tx,
                ctx,
            ),
            Err(resp) => resp,
        },
        (Method::Post, "/file/open") => match read_json_body::<OpenFileBody>(request) {
            Ok(body) => dispatch(ApiCommand::OpenFile { path: body.path }, tx, ctx),
            Err(resp) => resp,
        },
        (Method::Post, "/file/save") => {
            let body: SaveFileBody = read_json_body(request).unwrap_or_default();
            dispatch(ApiCommand::SaveFile { path: body.path }, tx, ctx)
        }
        _ => ApiResponse::err(404, "Not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_args_with_port_and_file() {
        let args = ["represent", "--port", "20000", "deck.md"];
        let parsed = parse_cli_args(args, Some("19999"));
        assert_eq!(parsed.port, 20000);
        assert_eq!(parsed.initial_file, Some(PathBuf::from("deck.md")));
    }

    #[test]
    fn falls_back_to_env_port_and_default() {
        let args = ["represent", "deck.md"];
        let parsed = parse_cli_args(args, Some("21000"));
        assert_eq!(parsed.port, 21000);
        assert_eq!(parsed.initial_file, Some(PathBuf::from("deck.md")));

        let default_parsed = parse_cli_args(["represent"], None);
        assert_eq!(default_parsed.port, DEFAULT_PORT);
        assert_eq!(default_parsed.initial_file, None);
    }
}
