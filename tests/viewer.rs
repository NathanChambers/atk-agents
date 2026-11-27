use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

struct Viewer {
    child: Child,
    address: String,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn fresh_project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("atk-agents-viewer-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("design/concepts")).unwrap();
    root
}

fn request(project: &Path, command: Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli")).arg("--project").arg(project).arg("--session").arg("team").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(command.to_string().as_bytes()).unwrap();

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
}

fn start_viewer(project: &Path) -> Viewer {
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-agents")).arg("--project").arg(project).arg("--session").arg("team").arg("--headless").stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();

    let address = line.trim().rsplit("http://").next().unwrap().to_owned();
    Viewer { child, address }
}

fn get(viewer: &Viewer, target: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(&viewer.address).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();

    let split = response.windows(4).position(|window| window == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&response[..split]).into_owned();
    (head, response[split + 4..].to_vec())
}

#[test]
fn markdown_documents_render_safely_with_project_images() {
    let root = fresh_project("markdown");
    fs::write(root.join("design/concepts/sheet.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();
    fs::write(root.join("design/other.md"), "# Other").unwrap();
    fs::write(root.join("secret.txt"), "secret").unwrap();
    let markdown = "# Title\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![sheet](concepts/sheet.png)\n\n<script>alert(1)</script>\n\n[bad](javascript:alert(1)) [other](other.md) [web](https://example.com)\n";
    fs::write(root.join("design/notes.md"), markdown).unwrap();

    request(&root, json!([
        {"command":"create_team","name":"Viewer test"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"link_document","document":{"id":"notes","title":"Notes","owner":"lead","kind":"file","location":"design/notes.md"}},
        {"command":"link_document","document":{"id":"other","title":"Other","owner":"lead","kind":"file","location":"design/other.md"}},
        {"command":"link_document","document":{"id":"sheet","title":"Sheet","owner":"lead","kind":"atk_vector","location":"titan-sheet","preview":"design/concepts/sheet.png"}}
    ]));
    let viewer = start_viewer(&root);

    let (_, body) = get(&viewer, "/api/document?session=team&id=notes");
    let view: Value = serde_json::from_slice(&body).unwrap();
    let html = view["html"].as_str().unwrap();
    assert_eq!(view["kind"], "markdown");
    assert!(html.contains("<table>"), "{html}");
    assert!(html.contains(r#"src="/api/asset?path=design/concepts/sheet.png""#), "{html}");
    assert!(html.contains("&lt;script&gt;") && html.contains("<script>") == false, "{html}");
    assert!(html.contains("javascript:") == false, "{html}");
    assert!(html.contains(r##"href="#doc:other""##), "{html}");
    assert!(html.contains(r#"href="https://example.com""#), "{html}");

    let (_, body) = get(&viewer, "/api/document?session=team&id=sheet");
    let reference: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(reference["preview"], "/api/asset?path=design/concepts/sheet.png");

    let (head, body) = get(&viewer, "/api/asset?path=design%2Fconcepts%2Fsheet.png");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Type: image/png"), "{head}");
    assert!(body.starts_with(b"\x89PNG"));

    request(&root, json!({"command":"assign_work","id":"draw","role":"lead","task":"Draw it"}));
    let (_, body) = get(&viewer, "/api/brief?session=team&work=draw");
    let brief: Value = serde_json::from_slice(&body).unwrap();
    assert!(brief["html"].as_str().unwrap().contains("<h1>Brief for the Lead</h1>"), "{brief}");

    let (head, _) = get(&viewer, "/api/asset?path=secret.txt");
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");
    let (head, _) = get(&viewer, "/api/asset?path=..%2Foutside.png");
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");
}

fn get_range(viewer: &Viewer, target: &str, range: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(&viewer.address).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: localhost\r\nRange: {range}\r\n\r\n").unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();

    let split = response.windows(4).position(|window| window == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&response[..split]).into_owned();
    (head, response[split + 4..].to_vec())
}

#[test]
fn audio_embeds_play_and_support_seeking() {
    let root = fresh_project("audio");
    fs::create_dir_all(root.join("design/audio")).unwrap();
    fs::write(root.join("design/audio/clip.wav"), b"RIFF0123456789").unwrap();
    fs::write(root.join("design/audio/room.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();
    fs::write(root.join("design/audio/room.wav"), b"RIFFroom-audio").unwrap();
    fs::write(root.join("design/audio/silent.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();
    fs::write(root.join("design/sound.md"), "![Clip](audio/clip.wav)\n\n![Room](audio/room.png)\n\n![Silent](audio/silent.png)\n").unwrap();
    request(&root, json!([
        {"command":"create_team","name":"Audio test"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"link_document","document":{"id":"sound","title":"Sound","owner":"lead","kind":"file","location":"design/sound.md"}},
        {"command":"link_document","document":{"id":"room","title":"Room","owner":"lead","kind":"atk_audio","purpose":"reference","location":"titan-room","preview":"design/audio/room.png"}}
    ]));
    let viewer = start_viewer(&root);

    let (_, body) = get(&viewer, "/api/document?session=team&id=sound");
    let html = serde_json::from_slice::<Value>(&body).unwrap()["html"].as_str().unwrap().to_owned();
    assert!(html.contains(r#"<figcaption>Clip</figcaption><audio controls preload="none" src="/api/asset?path=design/audio/clip.wav">"#), "{html}");
    assert!(html.contains(r#"src="/api/asset?path=design/audio/room.wav""#) && html.contains("<summary>Spectrogram</summary>"), "{html}");
    assert!(html.contains(r#"<img src="/api/asset?path=design/audio/silent.png" alt="Silent""#), "{html}");

    let (_, body) = get(&viewer, "/api/document?session=team&id=room");
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["audio"], "/api/asset?path=design/audio/room.wav");

    let (head, body) = get(&viewer, "/api/asset?path=design%2Faudio%2Fclip.wav");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Type: audio/wav") && head.contains("Accept-Ranges: bytes"), "{head}");
    assert_eq!(body.len(), 14);
    let (head, body) = get_range(&viewer, "/api/asset?path=design%2Faudio%2Fclip.wav", "bytes=4-7");
    assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 4-7/14"), "{head}");
    assert_eq!(body, b"0123");
}
