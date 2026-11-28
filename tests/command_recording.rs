use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn debug_records_mcp_success_and_failed_batch_and_replays_without_editing() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = std::env::temp_dir().join(format!("atk-agents-recording-{}-{nonce}", std::process::id()));
    fs::create_dir(&project).unwrap();
    let executable = env!("CARGO_BIN_EXE_atk-agents-cli");
    let mut child = Command::new(executable).arg("--project").arg(&project).args(["--session", "debug", "--mcp", "--debug"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let setup = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_team","arguments":{"name":"Recording test"}}});
    let failure = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"batch","arguments":{"commands":[
        {"command":"set_project","name":"Discard this name"},{"command":"brief","role":"unknown"}
    ]}}});
    let invalid = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"batch","arguments":{"commands":[]}}});
    writeln!(stdin, "{setup}\n{failure}\n{invalid}").unwrap();
    drop(stdin);

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let replies: Vec<Value> = String::from_utf8(output.stdout).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0]["result"]["isError"], false);
    assert_eq!(replies[1]["result"]["isError"], true);
    assert_eq!(replies[2]["result"]["isError"], true);

    let recordings = project.join(".team/recordings/debug");
    let mut entries = fs::read_dir(recordings).unwrap();
    let path = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    let original = fs::read(&path).unwrap();
    let document = atk_agents::session_dir(&project, "debug").unwrap().join("document.json");
    let before = fs::read(&document).unwrap();
    let replay = Command::new(executable).arg("--replay").arg(&path).output().unwrap();
    assert!(replay.status.success());
    assert_eq!(replay.stdout, original);
    assert_eq!(fs::read(&document).unwrap(), before);

    let events: Vec<Value> = String::from_utf8(original).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(events.len(), 7);
    assert_eq!(events[0]["session"], "debug");
    assert_eq!(events[1]["tool"], "create_team");
    assert_eq!(events[2]["revision_before"], Value::Null);
    assert_eq!(events[2]["revision_after"], 1);
    assert_eq!(events[3]["tool"], "batch");
    assert_eq!(events[4]["reply"]["failed_command"], 2);
    assert_eq!(events[4]["reply"], replies[1]["result"]["structuredContent"]);
    assert_eq!(events[4]["revision_before"], 1);
    assert_eq!(events[4]["revision_after"], 1);
    assert_eq!(events[5]["arguments"]["commands"], json!([]));
    assert_eq!(events[6]["reply"], replies[2]["result"]["structuredContent"]);
    assert_eq!(events[6]["revision_before"], Value::Null);
    assert_eq!(events[6]["revision_after"], Value::Null);
}
