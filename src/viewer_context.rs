use crate::{Document, Result, session_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const LIVE_SECONDS: u64 = 120;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Publish { id: String, context: Context },
    Save { id: String, name: Option<String>, context: Context },
    Delete { id: String },
    Close { id: String },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    session: String,
    revision: u64,
    mode: String,
    target_kind: Option<String>,
    target_id: Option<String>,
    route_query: String,
    filters: Value,
    scroll_top: f64,
    last_interaction_unix_ms: u64,
}

#[derive(Deserialize, Serialize)]
struct Capture {
    id: String,
    name: Option<String>,
    updated_unix_seconds: u64,
    context: Value,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn directory(project: &Path, saved: bool) -> Result<PathBuf> {
    if saved {
        return Ok(project.join(".team/viewer-snapshots"));
    }

    let project = fs::canonicalize(project)?;
    let key = Sha256::digest(project.as_os_str().as_encoded_bytes());
    Ok(std::env::temp_dir().join("atk-agents-viewer").join(format!("{key:x}")))
}

fn capture_path(directory: &Path, id: &str) -> Result<PathBuf> {
    let valid = id.len() == 36 && id.bytes().enumerate().all(|(index, byte)| {
        if matches!(index, 8 | 13 | 18 | 23) { byte == b'-' } else { byte.is_ascii_hexdigit() }
    });
    if !valid {
        return Err("Expected a viewer capture UUID".into());
    }
    Ok(directory.join(format!("{id}.json")))
}

fn replace_capture(path: &Path, capture: &Capture) -> Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{sequence}.tmp", std::process::id()));
    let bytes = serde_json::to_vec(capture)?;
    let mut file = fs::File::create_new(&temporary)?;
    let written = file.write_all(&bytes);
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    Ok(result?)
}

fn read_capture(path: &Path) -> Result<Capture> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn captures(project: &Path, saved: bool, prune: bool) -> Result<Vec<Capture>> {
    let directory = directory(project, saved)?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };

    let mut captures = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let Ok(capture) = read_capture(&path) else { continue };
        let age = now().saturating_sub(capture.updated_unix_seconds);
        if !saved && age > LIVE_SECONDS {
            if prune && age > 2 * LIVE_SECONDS {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        captures.push(capture);
    }
    captures.sort_by(|left, right| {
        right.updated_unix_seconds.cmp(&left.updated_unix_seconds).then_with(|| left.id.cmp(&right.id))
    });
    Ok(captures)
}

pub fn update(project: &Path, request: Request) -> Result<Value> {
    let (id, name, context) = match request {
        Request::Publish { id, context } => (id, None, context),
        Request::Save { id, name, context } => {
            let name = name.as_deref().unwrap_or_default().trim();
            if name.chars().count() > 80 || name.chars().any(char::is_control) {
                return Err("Snapshot names allow up to 80 printable characters".into());
            }
            (id, Some(name.to_owned()), context)
        }
        Request::Delete { id } => return remove(project, true, &id),
        Request::Close { id } => return remove(project, false, &id),
    };

    if !session_dir(project, &context.session)?.join("document.json").is_file() {
        return Err("Viewer context requires a saved team".into());
    }

    let saved = name.is_some();
    let directory = directory(project, saved)?;
    let path = capture_path(&directory, &id)?;
    fs::create_dir_all(&directory)?;

    let _name_lock = if saved {
        let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(directory.join("capture.lock"))?;
        lock.lock()?;
        Some(lock)
    } else {
        None
    };
    let name = match name {
        Some(name) if name.is_empty() => {
            let existing = captures(project, true, false)?;
            (1..).map(|number| format!("Snapshot {number}"))
                .find(|candidate| !existing.iter().any(|capture| capture.name.as_ref() == Some(candidate)))
        }
        name => name,
    };

    let mut context = serde_json::to_value(context)?;
    context["tool"] = json!("atk-agents");
    context["schema_version"] = json!(1);
    let capture = Capture { id, name, updated_unix_seconds: now(), context };
    replace_capture(&path, &capture)?;
    if !saved {
        let _ = captures(project, false, true);
    }
    Ok(json!({"id":capture.id,"name":capture.name}))
}

fn remove(project: &Path, saved: bool, id: &str) -> Result<Value> {
    let path = capture_path(&directory(project, saved)?, id)?;
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(json!({"id":id}))
}

pub fn list(project: &Path, saved: bool) -> Result<Value> {
    let entries = captures(project, saved, false)?;
    Ok(json!(entries.iter().map(|capture| json!({
        "id":capture.id,
        "name":capture.name,
        "session":capture.context["session"],
        "mode":capture.context["mode"],
        "last_interaction_unix_ms":capture.context["last_interaction_unix_ms"],
        "updated_unix_seconds":capture.updated_unix_seconds,
    })).collect::<Vec<_>>()))
}

pub fn get(project: &Path, id: Option<&str>, saved: bool) -> Result<Value> {
    let candidates;
    let id = match id {
        Some(id) => id,
        None => {
            candidates = captures(project, saved, false)?;
            match candidates.as_slice() {
                [capture] => &capture.id,
                [] => return Err("No viewer captures are available".into()),
                _ => return Err("Multiple viewer captures are available. List them and specify an ID".into()),
            }
        }
    };
    let capture = read_capture(&capture_path(&directory(project, saved)?, id)?)?;
    if !saved && now().saturating_sub(capture.updated_unix_seconds) > LIVE_SECONDS {
        return Err("Viewer context has expired".into());
    }
    let session = capture.context["session"].as_str().ok_or("Capture has no team session")?;
    let current = Document::load(&session_dir(project, session)?);
    let revision = current.ok().map(|document| document.revision);
    let mut result = json!(capture);
    result["stale"] = json!(revision.is_none() || revision != result["context"]["revision"].as_u64());
    Ok(result)
}
