use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn project(label: &str) -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = std::env::temp_dir().join(format!("atk-agents-{label}-{}-{nonce}", std::process::id()));
    fs::create_dir(&project).unwrap();
    fs::canonicalize(project).unwrap()
}

fn command(project: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli"));
    command.arg("--project").arg(project).arg("--session").arg("test");
    command
}

fn cli(project: &Path, request: &Value) -> (bool, Value) {
    let output = command(project).arg("--command").arg(request.to_string()).output().unwrap();
    (output.status.success(), serde_json::from_slice(&output.stdout).unwrap())
}

fn mcp_batch(project: &Path, arguments: &Value) -> Value {
    let mut child = command(project).arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"batch","arguments":arguments}});
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    reply["result"].clone()
}

#[test]
fn command_failures_report_the_member_and_keep_the_saved_state() {
    let project = project("indexed-batch");
    let (ok, reply) = cli(&project, &json!({"command":"create_team","name":"Survey project"}));
    assert!(ok, "{reply}");
    let document = atk_agents::session_dir(&project, "test").unwrap().join("document.json");
    let saved = fs::read(&document).unwrap();

    let (ok, reply) = cli(&project, &json!([]));
    assert!(ok, "{reply}");
    assert_eq!(reply["result"], json!([]));
    assert_eq!(fs::read(&document).unwrap(), saved);
    let mcp = mcp_batch(&project, &json!({"commands":[]}));
    assert_eq!(mcp["isError"], true);

    for (member, name, error) in [
        (json!({"id":"requirements"}), None, "missing field"),
        (json!({"command":"set_pillar","id":"requirements"}), Some("set_pillar"), "missing field"),
        (json!({"command":"remove_pillar","id":"missing"}), Some("remove_pillar"), "missing"),
    ] {
        let arguments = json!({"commands":[{"command":"set_project","name":"Unsaved name"}, member]});
        let (ok, reply) = cli(&project, &arguments["commands"]);
        assert!(!ok, "{reply}");
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["failed_command"], 2);
        assert_eq!(reply["command"].as_str(), name);
        assert_eq!(reply["document_saved"], false);
        assert!(reply["error"].as_str().unwrap().contains(error), "{reply}");

        let mcp = mcp_batch(&project, &arguments);
        assert_eq!(mcp["isError"], true);
        assert_eq!(mcp["structuredContent"], reply);
        let text: Value = serde_json::from_str(mcp["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, reply);
        assert_eq!(fs::read(&document).unwrap(), saved);
    }

    let arguments = json!({"commands":[{"command":"set_project","name":"Saved name"}]});
    let (ok, reply) = cli(&project, &arguments);
    assert!(ok, "{reply}");
    let reopened = atk_agents::Document::load(document.parent().unwrap()).unwrap();
    assert_eq!(reopened.project.name, "Saved name");
    assert_eq!(reply["revision"], reopened.revision);

    fs::remove_dir_all(project).unwrap();
}

#[test]
fn dry_run_uses_simulated_edits_without_creating_session_or_export_files() {
    let project = project("dry-run-batch");
    let arguments = json!({"dry_run":true,"commands":[
        {"command":"create_team","name":"Survey project"},
        {"command":"set_project","summary":"Deliver a survey robot."},
        {"command":"export_team","name":"survey","path":"packages/survey.json"},
        {"command":"export_agents"},
        {"command":"status"}
    ]});
    let (ok, reply) = cli(&project, &arguments);
    assert!(ok, "{reply}");
    assert_eq!(reply["dry_run"], true);
    assert_eq!(reply["document_saved"], false);
    assert_eq!(reply["result"][1]["project"]["summary"], "Deliver a survey robot.");
    assert!(reply["result"][3]["written"].as_array().unwrap().contains(&json!("AGENTS.md")));
    assert!(reply["result"][4]["gaps"].as_array().unwrap().iter().all(|gap| gap["rule"] != "project.summary"));

    let mcp = mcp_batch(&project, &arguments);
    assert_eq!(mcp["isError"], false);
    assert_eq!(mcp["structuredContent"], reply);
    assert!(fs::read_dir(&project).unwrap().next().is_none());

    fs::remove_dir_all(project).unwrap();
}
