mod build_identity;
mod markdown;

use atk_agents::{DesignDocument, Document, DocumentKind, Result, audio_mime, gaps, image_mime, project_relative, read_document_file, resolve_reference, session_dir, sibling_audio, viewer_context};
use serde_json::json;
use std::{
    collections::BTreeMap,
    env,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    thread,
    time::{Duration, Instant},
};

const CHANGE_EVENT: &[u8] = b"event: change\ndata: {}\n\n";
const MAX_CAPTURE_BODY: usize = 16 * 1024;

fn main() -> Result<()> {
    let mut project = PathBuf::from(".");
    let mut session = String::from("default");
    let mut port = 0;
    let mut lan = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "--version" | "-V") {
            build_identity::print_version()?;
            return Ok(());
        }

        if arg == "--help" || arg == "-h" {
            println!("atk-agents [--project DIR] [--session ID] [--port PORT] [--lan] [--headless]\nThe viewer prints its URL on startup. --headless is accepted for compatibility.\nUse --lan to allow connections to the read-only viewer from other devices.\nOmit --port or pass 0 for an available port. Use --version or -V for build identity.");
            return Ok(());
        }

        if arg == "--headless" {
            continue;
        }
        if arg == "--lan" {
            lan = true;
            continue;
        }

        let value = args.next().ok_or("Missing option value")?;
        match arg.as_str() {
            "--project" => project = value.into(),
            "--session" => session = value,
            "--port" => port = value.parse()?,
            _ => return Err(format!("Unknown option {arg}").into()),
        }
    }

    session_dir(&project, &session)?;
    let host = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let listener = TcpListener::bind((host, port))?;
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}");
    println!("Team viewer for {} at {url}", project.display());
    if lan {
        println!("LAN access: http://<LAN-IP>:{port}");
    }

    let (events, subscribers) = mpsc::sync_channel(32);
    let watched_project = project.clone();
    thread::spawn(move || stream_changes(watched_project, subscribers));
    for stream in listener.incoming() {
        if let Err(error) = serve(stream?, &project, &session, &events) {
            eprintln!("{error}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Change events

fn stream_changes(project: PathBuf, incoming: Receiver<(String, TcpStream)>) {
    let mut subscribers = Vec::<(String, TcpStream)>::new();
    let mut previous = BTreeMap::new();
    let mut last_heartbeat = Instant::now();
    loop {
        let next = if subscribers.is_empty() { incoming.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { incoming.recv_timeout(Duration::from_millis(250)) };
        match next {
            Ok((session, mut stream)) => {
                if subscribers.len() < 32 && start_event_stream(&mut stream).is_ok() {
                    subscribers.push((session, stream));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        if subscribers.is_empty() {
            previous.clear();
            continue;
        }

        let current: BTreeMap<_, _> = saved_sessions(&project).map(|(id, metadata)| (id, (metadata.modified().ok(), metadata.len()))).collect();
        let catalog_changed = previous.keys().ne(current.keys());
        let heartbeat = last_heartbeat.elapsed() >= Duration::from_secs(10);
        subscribers.retain_mut(|(session, stream)| {
            if catalog_changed || previous.get(session) != current.get(session) {
                return stream.write_all(CHANGE_EVENT).is_ok();
            }
            heartbeat == false || stream.write_all(b": heartbeat\n\n").is_ok()
        });

        if heartbeat == true {
            last_heartbeat = Instant::now();
        }
        previous = current;
    }
}

fn start_event_stream(stream: &mut TcpStream) -> std::io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_millis(250)))?;
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    stream.write_all(CHANGE_EVENT)?;
    stream.set_nonblocking(true)
}

fn saved_sessions(project: &Path) -> impl Iterator<Item = (String, std::fs::Metadata)> + '_ {
    let root = project.join(".team").join("sessions");
    std::fs::read_dir(root).into_iter().flatten().filter_map(|entry| {
        let entry = entry.ok()?;
        if entry.file_type().ok()?.is_dir() == false {
            return None;
        }

        let id = entry.file_name().into_string().ok()?;
        let dir = session_dir(project, &id).ok()?;
        let metadata = std::fs::metadata(dir.join("document.json")).ok()?;
        metadata.is_file().then_some((id, metadata))
    })
}

// ---------------------------------------------------------------- Routes

struct Reply {
    status: &'static str,
    mime: &'static str,
    body: Vec<u8>,
    content_range: Option<String>,
}

impl Reply {
    fn text(status: &'static str, mime: &'static str, body: String) -> Self {
        Self { status, mime, body: body.into_bytes(), content_range: None }
    }
}

fn serve(mut stream: TcpStream, project: &Path, session: &str, events: &SyncSender<(String, TcpStream)>) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut request = String::new();
    let mut reader = BufReader::new(&stream);
    reader.by_ref().take(4096).read_line(&mut request)?;

    let mut parts = request.split_whitespace();
    let method = parts.next();
    let target = parts.next().unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let snapshot_path = matches!(path, "/api/viewer-context" | "/api/viewer-snapshots");

    let mut range = None;
    let mut capture_headers = BTreeMap::new();
    let mut duplicate_capture_header = false;
    let mut header_limit = reader.by_ref().take(32 * 1024);
    loop {
        let mut line = String::new();
        let read = header_limit.read_line(&mut line)?;
        if read == 0 || line.trim().is_empty() {
            break;
        }

        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_owned());
            }
            if snapshot_path {
                let key = name.trim().to_ascii_lowercase();
                if capture_headers.insert(key, value.trim().to_owned()).is_some() {
                    duplicate_capture_header = true;
                }
            }
        }
    }

    let requested = query_value(query, "session").unwrap_or_else(|| session.to_owned());
    let selected = if session_dir(project, &requested).is_ok() { requested.as_str() } else { session };

    if method == Some("GET") && path == "/api/events" {
        drop(reader);
        if let Err(mpsc::TrySendError::Full((_, mut stream))) = events.try_send((selected.to_owned(), stream)) {
            stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        }
        return Ok(());
    }

    let reply = if snapshot_path {
        let host = capture_headers.get("host").map(String::as_str).unwrap_or("");
        let port = stream.local_addr()?.port();
        let local_host = [format!("127.0.0.1:{port}"), format!("localhost:{port}")].iter().any(|valid| valid.eq_ignore_ascii_case(host))
            || (port == 80 && (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")));
        let local = stream.peer_addr()?.ip().is_loopback() && local_host && !duplicate_capture_header;
        if !local {
            capture_reply("403 Forbidden", Err("Viewer captures are only available at the local viewer address".into()))
        } else if method == Some("POST") && path == "/api/viewer-context" {
            let origin = format!("http://{host}");
            if capture_headers.get("origin").is_none_or(|value| !value.eq_ignore_ascii_case(&origin)) {
                capture_reply("403 Forbidden", Err("Viewer capture requires a same-origin request".into()))
            } else {
                let result = update_capture(project, &capture_headers, &mut reader);
                match result {
                    Ok(value) => capture_reply("200 OK", Ok(value)),
                    Err(error) => capture_reply("400 Bad Request", Err(error)),
                }
            }
        } else if method == Some("GET") && path == "/api/viewer-snapshots" {
            let result = match query_value(query, "id") {
                Some(id) => viewer_context::get(project, Some(&id), true),
                None => viewer_context::list(project, true),
            };
            match result {
                Ok(value) => capture_reply("200 OK", Ok(value)),
                Err(error) => capture_reply("400 Bad Request", Err(error)),
            }
        } else {
            capture_reply("405 Method Not Allowed", Err("Unsupported viewer capture request".into()))
        }
    } else { match (method, path) {
        (Some("GET"), "/") => Reply::text("200 OK", "text/html; charset=utf-8", include_str!("../web/index.html").to_string()),
        (Some("GET"), "/api/sessions") => {
            let mut sessions: Vec<_> = saved_sessions(project).map(|(id, _)| id).collect();
            sessions.sort();
            Reply::text("200 OK", "application/json", json!({"sessions":sessions,"initial":session}).to_string())
        }
        (Some("GET"), "/api/view") => view(project, selected),
        (Some("GET"), "/api/document") => document_reply(project, selected, &query_value(query, "id").unwrap_or_default()),
        (Some("GET"), "/api/brief") => brief_reply(project, selected, &query_value(query, "work").unwrap_or_default()),
        (Some("GET"), "/api/asset") => asset(project, &query_value(query, "path").unwrap_or_default(), range.as_deref()),
        _ => Reply::text("404 Not Found", "text/plain; charset=utf-8", "Unknown route".into()),
    }};

    let sandbox = if reply.mime == "image/svg+xml" { "Content-Security-Policy: sandbox\r\n" } else { "" };
    let ranges = if reply.mime.starts_with("audio/") { "Accept-Ranges: bytes\r\n" } else { "" };
    let content_range = reply.content_range.as_deref().map(|value| format!("Content-Range: {value}\r\n")).unwrap_or_default();
    write!(stream, "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\n{sandbox}{ranges}{content_range}Cache-Control: no-store\r\nConnection: close\r\n\r\n", reply.status, reply.mime, reply.body.len())?;
    stream.write_all(&reply.body)?;
    Ok(())
}

fn capture_reply(status: &'static str, result: Result<serde_json::Value>) -> Reply {
    let body = match result {
        Ok(value) => json!({"ok":true,"result":value}),
        Err(error) => json!({"ok":false,"error":error.to_string()}),
    };
    Reply::text(status, "application/json", body.to_string())
}

fn update_capture(project: &Path, headers: &BTreeMap<String, String>, request: &mut impl Read) -> Result<serde_json::Value> {
    if headers.contains_key("transfer-encoding") {
        return Err("Viewer capture requires a fixed request length".into());
    }

    if headers.get("content-type").and_then(|value| value.split(';').next()).is_none_or(|value| !value.trim().eq_ignore_ascii_case("application/json")) {
        return Err("Viewer capture requires a JSON request".into());
    }

    let length: usize = headers.get("content-length").ok_or("Viewer capture has no request length")?.parse()?;
    if length > MAX_CAPTURE_BODY {
        return Err("Viewer capture is too large".into());
    }

    let mut body = vec![0; length];
    request.read_exact(&mut body)?;
    let request = serde_json::from_slice(&body)?;
    viewer_context::update(project, request)
}

fn query_value(query: &str, key: &str) -> Option<String> {
    let raw = query.split('&').find_map(|pair| pair.split_once('=').filter(|(name, _)| *name == key).map(|(_, value)| value))?;
    markdown::percent_decode(raw)
}

fn view(project: &Path, session: &str) -> Reply {
    let dir = match session_dir(project, session) {
        Ok(dir) => dir,
        Err(_) => return Reply::text("400 Bad Request", "text/plain; charset=utf-8", "Invalid session ID".into()),
    };

    match Document::load(&dir) {
        Ok(document) => {
            let found = gaps(&document, project);
            let body = json!({"session":session,"document":document,"template":document.template(),"gaps":found});
            Reply::text("200 OK", "application/json", body.to_string())
        }
        Err(error) if error.downcast_ref::<std::io::Error>().is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => Reply::text("404 Not Found", "text/plain; charset=utf-8", "Waiting for create_team".into()),
        Err(error) => Reply::text("500 Internal Server Error", "text/plain; charset=utf-8", error.to_string()),
    }
}

// ---------------------------------------------------------------- Documents and images

fn document_reply(project: &Path, session: &str, id: &str) -> Reply {
    let loaded = session_dir(project, session).and_then(|dir| Document::load(&dir));
    let Ok(team) = loaded else {
        return Reply::text("404 Not Found", "text/plain; charset=utf-8", "No team in this session".into());
    };

    let Ok(linked) = team.design_document(id) else {
        return Reply::text("404 Not Found", "text/plain; charset=utf-8", "Unknown document".into());
    };

    let body = match document_view(project, &team, linked) {
        Ok(body) => body,
        Err(error) => json!({"kind":"missing","message":error.to_string()}),
    };
    Reply::text("200 OK", "application/json", body.to_string())
}

fn document_view(project: &Path, team: &Document, linked: &DesignDocument) -> Result<serde_json::Value> {
    if linked.kind != DocumentKind::File {
        let preview = linked.preview.as_deref().map(asset_url);
        let audio = linked.preview.as_deref().and_then(|path| existing_recording(project, path));
        return Ok(json!({"kind":"reference","location":linked.location,"document_kind":linked.kind,"preview":preview,"audio":audio}));
    }

    if image_mime(&linked.location).is_some() {
        return Ok(json!({"kind":"image","url":asset_url(&linked.location)}));
    }

    if audio_mime(&linked.location).is_some() {
        return Ok(json!({"kind":"audio","url":asset_url(&linked.location)}));
    }

    let text = read_document_file(project, &linked.location)?.ok_or_else(|| format!("{} does not exist yet", linked.location))?;
    if text.len() > 1_048_576 {
        return Err("Document is larger than 1 MB".into());
    }

    let lower = linked.location.to_ascii_lowercase();
    if lower.ends_with(".md") == false && lower.ends_with(".markdown") == false {
        return Ok(json!({"kind":"text","text":text}));
    }

    let location = linked.location.clone();
    let image = |reference: &str| {
        let resolved = resolve_reference(&location, reference)?;
        image_mime(&resolved)?;
        Some(asset_url(&resolved))
    };
    let document = |reference: &str| {
        let resolved = resolve_reference(&location, reference)?;
        let found = team.documents.iter().find(|other| other.kind == DocumentKind::File && other.location.replace('\\', "/") == resolved);
        found.map(|other| other.id.clone())
    };
    let audio = |reference: &str| {
        let resolved = resolve_reference(&location, reference)?;
        audio_mime(&resolved)?;
        Some(asset_url(&resolved))
    };
    let recording = |reference: &str| {
        let resolved = resolve_reference(&location, reference)?;
        image_mime(&resolved)?;
        existing_recording(project, &resolved)
    };
    let html = markdown::render(&text, &markdown::Links { image: &image, document: &document, audio: &audio, recording: &recording });
    Ok(json!({"kind":"markdown","html":html}))
}

fn brief_reply(project: &Path, session: &str, work: &str) -> Reply {
    let loaded = session_dir(project, session).and_then(|dir| Document::load(&dir));
    let Ok(team) = loaded else {
        return Reply::text("404 Not Found", "text/plain; charset=utf-8", "No team in this session".into());
    };

    let Some(item) = team.work.iter().find(|item| item.id == work) else {
        return Reply::text("404 Not Found", "text/plain; charset=utf-8", "Unknown work item".into());
    };

    match atk_agents::brief(&team, project, &item.role, None, &[], Some(item)) {
        Ok(text) => {
            let none = |_: &str| None;
            let html = markdown::render(&text, &markdown::Links { image: &none, document: &none, audio: &none, recording: &none });
            Reply::text("200 OK", "application/json", json!({"html":html}).to_string())
        }
        Err(error) => Reply::text("500 Internal Server Error", "text/plain; charset=utf-8", error.to_string()),
    }
}

fn asset_url(path: &str) -> String {
    format!("/api/asset?path={}", markdown::percent_encode(&path.replace('\\', "/")))
}

fn existing_recording(project: &Path, image: &str) -> Option<String> {
    let found = sibling_audio(image).into_iter().find(|candidate| project_relative(candidate).is_ok_and(|relative| project.join(relative).is_file()));
    found.map(|path| asset_url(&path))
}

fn asset(project: &Path, path: &str, range: Option<&str>) -> Reply {
    let Some(mime) = image_mime(path).or_else(|| audio_mime(path)) else {
        return Reply::text("400 Bad Request", "text/plain; charset=utf-8", "Only images and audio can be served".into());
    };

    let Ok(relative) = project_relative(path) else {
        return Reply::text("400 Bad Request", "text/plain; charset=utf-8", "Media must be inside the project".into());
    };

    let bytes = match std::fs::read(project.join(relative)) {
        Ok(bytes) if bytes.len() <= 64 * 1_048_576 => bytes,
        Ok(_) => return Reply::text("413 Payload Too Large", "text/plain; charset=utf-8", "File is larger than 64 MB".into()),
        Err(_) => return Reply::text("404 Not Found", "text/plain; charset=utf-8", "File not found".into()),
    };

    let Some((start, end)) = range.and_then(|range| byte_range(range, bytes.len())) else {
        return Reply { status: "200 OK", mime, body: bytes, content_range: None };
    };
    let total = bytes.len();
    Reply { status: "206 Partial Content", mime, body: bytes[start..=end].to_vec(), content_range: Some(format!("bytes {start}-{end}/{total}")) }
}

fn byte_range(header: &str, length: usize) -> Option<(usize, usize)> {
    let spec = header.strip_prefix("bytes=")?;
    let (first, last) = spec.split_once('-')?;
    if length == 0 {
        return None;
    }

    if first.is_empty() {
        let suffix: usize = last.parse().ok()?;
        return Some((length.saturating_sub(suffix), length - 1));
    }

    let start: usize = first.parse().ok()?;
    let end = if last.is_empty() { length - 1 } else { last.parse::<usize>().ok()?.min(length - 1) };
    if start > end {
        return None;
    }
    Some((start, end))
}
