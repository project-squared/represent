use crate::deck::{
    default_deck, parse_deck, set_align_in_source, set_background_in_source, set_valign_in_source,
    Deck, HorizontalAlign, VerticalAlign,
};
use eframe::egui::{self, ViewportCommand};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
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

pub struct SharedState {
    pub source: String,
    pub deck: Deck,
    pub active_slide: usize,
    pub current_file: Option<PathBuf>,
    pub dirty: bool,
    pub presenting: bool,
    pub status_message: Option<(String, Instant)>,
    pub version: u64,
}

impl Default for SharedState {
    fn default() -> Self {
        let source = default_deck();
        let deck = parse_deck(&source);
        Self {
            source,
            deck,
            active_slide: 0,
            current_file: None,
            dirty: false,
            presenting: false,
            status_message: None,
            version: 0,
        }
    }
}

impl SharedState {
    pub fn reparse(&mut self) {
        self.deck = parse_deck(&self.source);
        if self.active_slide >= self.deck.slides.len() {
            self.active_slide = self.deck.slides.len().saturating_sub(1);
        }
    }

    pub fn state_dto(&self) -> AppStateDto {
        let align = match self.deck.metadata.align {
            HorizontalAlign::Left => "left",
            HorizontalAlign::Center => "center",
            HorizontalAlign::Right => "right",
        };
        let valign = match self.deck.metadata.valign {
            VerticalAlign::Top => "top",
            VerticalAlign::Center => "center",
            VerticalAlign::Bottom => "bottom",
        };
        AppStateDto {
            source: self.source.clone(),
            slide_count: self.deck.slides.len(),
            active_slide: self.active_slide,
            presenting: self.presenting,
            dirty: self.dirty,
            current_file: self
                .current_file
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            metadata: MetadataDto {
                background: self.deck.metadata.background.clone(),
                align: align.to_string(),
                valign: valign.to_string(),
            },
        }
    }

    pub fn slides_dto(&self) -> Vec<SlideDto> {
        self.deck
            .slides
            .iter()
            .enumerate()
            .map(|(index, s)| SlideDto {
                index,
                markdown: s.markdown.clone(),
                start_line: s.start_line,
                end_line: s.end_line,
            })
            .collect()
    }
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
    ctx: egui::Context,
    online: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedState>>,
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
            let response = handle_request(&mut request, &ctx, &shared);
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

fn handle_request(
    request: &mut Request,
    ctx: &egui::Context,
    shared: &Arc<Mutex<SharedState>>,
) -> ApiResponse {
    let method = request.method().clone();
    let url = request.url().split('?').next().unwrap_or("/").to_string();

    match (method, url.as_str()) {
        (Method::Get, "/health") => ApiResponse::ok(serde_json::json!({
            "status": "ok",
            "app": "represent"
        })),
        (Method::Get, "/state") => match shared.lock() {
            Ok(s) => ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default()),
            Err(_) => ApiResponse::err(500, "State lock poisoned"),
        },
        (Method::Get, "/slides") => match shared.lock() {
            Ok(s) => ApiResponse::ok(serde_json::json!({ "slides": s.slides_dto() })),
            Err(_) => ApiResponse::err(500, "State lock poisoned"),
        },
        (Method::Get, path) if path.starts_with("/slides/") => {
            let idx_str = &path["/slides/".len()..];
            match idx_str.parse::<usize>() {
                Ok(index) => match shared.lock() {
                    Ok(s) => match s.slides_dto().get(index) {
                        Some(slide) => {
                            ApiResponse::ok(serde_json::to_value(slide).unwrap_or_default())
                        }
                        None => ApiResponse::err(404, format!("Slide {index} out of range")),
                    },
                    Err(_) => ApiResponse::err(500, "State lock poisoned"),
                },
                Err(_) => ApiResponse::err(400, "Invalid slide index"),
            }
        }
        (Method::Put, "/deck") => match read_json_body::<SetDeckBody>(request) {
            Ok(body) => match shared.lock() {
                Ok(mut s) => {
                    s.source = body.source;
                    s.dirty = true;
                    s.reparse();
                    s.status_message = Some(("Deck updated via API".to_string(), Instant::now()));
                    s.version = s.version.wrapping_add(1);
                    ctx.request_repaint();
                    ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                }
                Err(_) => ApiResponse::err(500, "State lock poisoned"),
            },
            Err(resp) => resp,
        },
        (Method::Post, "/navigation/slide") => match read_json_body::<GoToSlideBody>(request) {
            Ok(body) => match shared.lock() {
                Ok(mut s) => {
                    if s.deck.slides.is_empty() {
                        return ApiResponse::err(400, "Deck has no slides");
                    }
                    if body.index >= s.deck.slides.len() {
                        return ApiResponse::err(
                            404,
                            format!(
                                "Slide {} out of range (0..{})",
                                body.index,
                                s.deck.slides.len()
                            ),
                        );
                    }
                    s.active_slide = body.index;
                    s.version = s.version.wrapping_add(1);
                    ctx.request_repaint();
                    ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                }
                Err(_) => ApiResponse::err(500, "State lock poisoned"),
            },
            Err(resp) => resp,
        },
        (Method::Post, "/presentation") => match read_json_body::<SetPresentingBody>(request) {
            Ok(body) => match shared.lock() {
                Ok(mut s) => {
                    s.presenting = body.presenting;
                    s.version = s.version.wrapping_add(1);
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(body.presenting));
                    ctx.request_repaint();
                    ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                }
                Err(_) => ApiResponse::err(500, "State lock poisoned"),
            },
            Err(resp) => resp,
        },
        (Method::Patch, "/metadata") => match read_json_body::<SetMetadataBody>(request) {
            Ok(body) => match shared.lock() {
                Ok(mut s) => {
                    if let Some(bg) = body.background {
                        s.source = set_background_in_source(&s.source, &bg);
                    }
                    if let Some(a) = body.align {
                        let parsed = match a.to_lowercase().as_str() {
                            "left" => Some(HorizontalAlign::Left),
                            "center" => Some(HorizontalAlign::Center),
                            "right" => Some(HorizontalAlign::Right),
                            _ => None,
                        };
                        if let Some(h) = parsed {
                            s.source = set_align_in_source(&s.source, h);
                        } else {
                            return ApiResponse::err(400, format!("Invalid align: {a}"));
                        }
                    }
                    if let Some(v) = body.valign {
                        let parsed = match v.to_lowercase().as_str() {
                            "top" => Some(VerticalAlign::Top),
                            "center" => Some(VerticalAlign::Center),
                            "bottom" => Some(VerticalAlign::Bottom),
                            _ => None,
                        };
                        if let Some(va) = parsed {
                            s.source = set_valign_in_source(&s.source, va);
                        } else {
                            return ApiResponse::err(400, format!("Invalid valign: {v}"));
                        }
                    }
                    s.dirty = true;
                    s.reparse();
                    s.version = s.version.wrapping_add(1);
                    ctx.request_repaint();
                    ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                }
                Err(_) => ApiResponse::err(500, "State lock poisoned"),
            },
            Err(resp) => resp,
        },
        (Method::Post, "/file/open") => match read_json_body::<OpenFileBody>(request) {
            Ok(body) => match std::fs::read_to_string(&body.path) {
                Ok(contents) => match shared.lock() {
                    Ok(mut s) => {
                        s.source = contents;
                        s.current_file = Some(PathBuf::from(&body.path));
                        s.dirty = false;
                        s.active_slide = 0;
                        s.reparse();
                        s.status_message = Some((format!("Opened {}", body.path), Instant::now()));
                        s.version = s.version.wrapping_add(1);
                        ctx.request_repaint();
                        ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                    }
                    Err(_) => ApiResponse::err(500, "State lock poisoned"),
                },
                Err(err) => ApiResponse::err(400, format!("Failed to open {}: {err}", body.path)),
            },
            Err(resp) => resp,
        },
        (Method::Post, "/file/save") => {
            let body: SaveFileBody = read_json_body(request).unwrap_or_default();
            match shared.lock() {
                Ok(mut s) => {
                    let target = body
                        .path
                        .map(PathBuf::from)
                        .or_else(|| s.current_file.clone());
                    let Some(target_path) = target else {
                        return ApiResponse::err(
                            400,
                            "No file path specified and no current file open",
                        );
                    };
                    match std::fs::write(&target_path, &s.source) {
                        Ok(()) => {
                            s.current_file = Some(target_path.clone());
                            s.dirty = false;
                            s.status_message = Some((
                                format!("Saved {}", target_path.display()),
                                Instant::now(),
                            ));
                            s.version = s.version.wrapping_add(1);
                            ctx.request_repaint();
                            ApiResponse::ok(serde_json::to_value(s.state_dto()).unwrap_or_default())
                        }
                        Err(err) => ApiResponse::err(
                            500,
                            format!("Failed to save {}: {err}", target_path.display()),
                        ),
                    }
                }
                Err(_) => ApiResponse::err(500, "State lock poisoned"),
            }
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
