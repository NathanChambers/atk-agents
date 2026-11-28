use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn project() -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = std::env::temp_dir().join(format!("atk-agents-evidence-{}-{nonce}", std::process::id()));
    fs::create_dir(&project).unwrap();
    fs::canonicalize(project).unwrap()
}

fn command(project: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli"));
    command.arg("--project").arg(project).arg("--session").arg("test");
    command
}

fn cli(project: &Path, request: Value, ok: bool) -> Value {
    let output = command(project).arg("--command").arg(request.to_string()).output().unwrap();
    assert_eq!(output.status.success(), ok, "{}", String::from_utf8_lossy(&output.stdout));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn mcp(project: &Path, name: &str, arguments: Value) -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    let mut child = command(project).arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    reply["result"]["structuredContent"].clone()
}

fn setup(project: &Path) {
    cli(project, json!([
        {"command":"create_team","name":"Greenhouse"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"set_role","role":{"id":"worker","title":"Worker","reports_to":"lead"}},
        {"command":"create_goal","id":"greenhouse","kind":"custom","statement":"Build an enclosure.","by":"lead"},
        {"command":"assign_work","id":"outline","goal":"greenhouse","role":"worker","task":"Export the outline."},
        {"command":"assign_work","id":"mesh","goal":"greenhouse","role":"worker","task":"Extrude the outline.","depends_on":["outline"]},
        {"command":"assign_work","id":"ui","goal":"greenhouse","role":"worker","task":"Display the mesh.","depends_on":["mesh"]},
        {"command":"assign_work","id":"unrelated","goal":"greenhouse","role":"worker","task":"Write a caption."}
    ]), true);
}

fn readiness(project: &Path) -> Value {
    cli(project, json!({"command":"goal_readiness","goal":"greenhouse"}), true)["result"].clone()
}

fn review(id: &str) -> Value {
    json!({"command":"review_work","id":id,"by":"lead","ruling":"accept","notes":"Verified the submitted delivery."})
}

#[test]
fn changed_file_blocks_transitive_handoffs_until_each_used_version_is_reviewed() {
    let project = project();
    setup(&project);
    let contour = project.join("contour.json");
    fs::write(&contour, b"hello").unwrap();
    cli(&project, json!({"command":"submit_work","id":"outline","summary":"Exported the contour.","evidence_files":["contour.json"]}), true);
    cli(&project, review("outline"), true);
    cli(&project, json!({"command":"submit_work","id":"mesh","summary":"Extruded it.","evidence":["Render checked."]}), true);
    cli(&project, review("mesh"), true);

    let initial = readiness(&project);
    assert_eq!(initial["runnable"], json!(["ui","unrelated"]));
    let outline = cli(&project, json!({"command":"inspect","work":"outline"}), true);
    let original = outline["result"]["work"]["evidence_files"].clone();
    assert_eq!(original[0]["sha256"], "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");

    cli(&project, json!({"command":"log_work","id":"unrelated","note":"First draft."}), true);
    assert_eq!(readiness(&project), initial);

    fs::write(&contour, b"hello world").unwrap();
    let state = readiness(&project);
    assert_eq!(state["runnable"], json!(["unrelated"]));
    assert_eq!(state["blocked_work"][0]["work"], "ui");
    assert_eq!(state["blocked_work"][0]["evidence"], json!([{"work":"outline","path":"contour.json","reason":"changed"}]));
    assert!(state["close_blockers"].as_array().unwrap().iter().any(|blocker| blocker["work"] == "outline" && blocker["kind"] == "stale_evidence"));

    let brief = cli(&project, json!({"command":"brief","work":"ui","format":"execution"}), true);
    assert!(brief["result"]["brief"].as_str().unwrap().contains("work 'outline' evidence 'contour.json' changed since submission"));
    let schedule = cli(&project, json!({"command":"schedule","goal":"greenhouse"}), true);
    assert_eq!(schedule["result"]["runnable"], json!(["unrelated"]));
    let submit = cli(&project, json!({"command":"submit_work","id":"ui","summary":"Displayed.","evidence":["Render"]}), false);
    assert!(submit["error"].as_str().unwrap().contains("contour.json"));
    let close = cli(&project, json!({"command":"close_goal","id":"greenhouse","by":"lead"}), false);
    assert!(close["error"].as_str().unwrap().contains("contour.json"));

    cli(&project, json!({"command":"refresh_work_evidence","id":"outline","by":"worker","note":"New export."}), false);
    cli(&project, json!({"command":"refresh_work_evidence","id":"mesh","by":"lead","note":"Needs new input."}), false);
    cli(&project, json!({"command":"refresh_work_evidence","id":"outline","by":"lead","note":"Contour width revised."}), true);
    let refreshing = readiness(&project);
    assert_eq!(refreshing["runnable"], json!(["unrelated"]));
    assert_eq!(refreshing["blocked_work"][0]["evidence"][0]["reason"], "awaiting_review");
    let outline = cli(&project, json!({"command":"inspect","work":"outline"}), true);
    let work = &outline["result"]["work"];
    assert_eq!(work["status"], "submitted");
    assert_ne!(work["evidence_files"], original);
    assert_eq!(work["prior_evidence_reviews"][0]["files"], original);
    assert_eq!(work["prior_evidence_reviews"][0]["reviewed_by"], "lead");
    assert_eq!(work["prior_evidence_reviews"][0]["review_notes"], "Verified the submitted delivery.");
    cli(&project, review("outline"), true);

    let state = readiness(&project);
    assert_eq!(state["runnable"], json!(["unrelated"]));
    assert_eq!(state["blocked_work"][0]["evidence"][0]["reason"], "different_version");
    cli(&project, json!({"command":"refresh_work_evidence","id":"mesh","by":"lead","note":"Rechecked the new contour."}), true);
    assert_eq!(readiness(&project)["runnable"], json!(["unrelated"]));
    cli(&project, review("mesh"), true);
    assert_eq!(readiness(&project)["runnable"], json!(["ui","unrelated"]));
    fs::remove_dir_all(project).unwrap();
}

#[test]
fn pending_review_checks_file_drift_and_mcp_preserves_the_same_contract() {
    let project = project();
    setup(&project);
    let outside = project.parent().unwrap().join(format!("{}-outside", project.file_name().unwrap().to_string_lossy()));
    fs::write(&outside, b"outside").unwrap();
    fs::write(project.join("contour.json"), b"first").unwrap();

    let state = atk_agents::session_dir(&project, "test").unwrap().join("document.json");
    let before = fs::read(&state).unwrap();
    let relative_escape = format!("../{}", outside.file_name().unwrap().to_string_lossy());
    let mut invalid_paths = vec![outside.to_string_lossy().to_string(), relative_escape];
    #[cfg(unix)]
    let symlink = std::os::unix::fs::symlink(&outside, project.join("external-link"));
    #[cfg(windows)]
    let symlink = std::os::windows::fs::symlink_file(&outside, project.join("external-link"));
    if symlink.is_ok() {
        invalid_paths.push("external-link".to_owned());
    }
    for path in invalid_paths {
        let cli_reply = cli(&project, json!({"command":"submit_work","id":"outline","summary":"Ready.","evidence_files":[path]}), false);
        let mcp_reply = mcp(&project, "submit_work", json!({"id":"outline","summary":"Ready.","evidence_files":[path]}));
        assert_eq!(mcp_reply, cli_reply);
        assert_eq!(fs::read(&state).unwrap(), before);
    }

    let submitted = mcp(&project, "submit_work", json!({"id":"outline","summary":"Ready.","evidence_files":["contour.json"]}));
    assert_eq!(submitted["ok"], true, "{submitted}");
    fs::remove_file(project.join("contour.json")).unwrap();

    let ready = readiness(&project);
    let pending = &ready["pending_reviews"][0];
    assert_eq!(pending["blocker"], "stale_evidence");
    assert_eq!(pending["evidence"][0]["reason"], "missing");
    let before = fs::read(&state).unwrap();
    let denied = cli(&project, review("outline"), false);
    assert!(denied["error"].as_str().unwrap().contains("contour.json"));
    assert_eq!(fs::read(&state).unwrap(), before);

    fs::write(project.join("contour.json"), b"first").unwrap();
    cli(&project, review("outline"), true);
    fs::remove_file(outside).unwrap();
    fs::remove_dir_all(project).unwrap();
}
