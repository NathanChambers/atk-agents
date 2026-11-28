use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn project() -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("atk-agents-claims-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).unwrap();
    root
}

fn command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli"));
    command.arg("--project").arg(root).arg("--session").arg("claim-test");
    command
}

fn request(root: &Path, value: Value, expected: bool) -> Value {
    let output = command(root).arg("--command").arg(value.to_string()).output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.success(), expected, "{reply}");
    reply
}

fn racer(root: &Path, worker: &str) -> Child {
    let mut child = command(root).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let command = json!({"command":"claim_work","id":"outline","worker":worker});
    writeln!(child.stdin.take().unwrap(), "{command}").unwrap();
    child
}

fn mcp(root: &Path, name: &str, arguments: Value) -> Value {
    let mut child = command(root).arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let command = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    writeln!(child.stdin.take().unwrap(), "{command}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    reply["result"].clone()
}

#[test]
fn workers_race_recover_and_submit_through_the_same_session() {
    let root = project();
    request(&root, json!([
        {"command":"create_team","name":"Enclosure"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"set_role","role":{"id":"designer","title":"Designer","reports_to":"lead"}},
        {"command":"set_role","role":{"id":"observer","title":"Observer","reports_to":"lead"}},
        {"command":"create_goal","id":"enclosure","kind":"custom","statement":"Design an enclosure.","by":"lead"},
        {"command":"assign_work","id":"outline","role":"designer","task":"Draw the outline.","goal":"enclosure"},
        {"command":"assign_work","id":"model","role":"designer","task":"Model the enclosure.","goal":"enclosure","depends_on":["outline"]}
    ]), true);

    let state_dir = atk_agents::session_dir(&root, "claim-test").unwrap();
    let saved = state_dir.join("document.json");
    let before_failed_claim = fs::read(&saved).unwrap();
    let blocked = request(&root, json!({"command":"claim_work","id":"model","worker":"run-a"}), false);
    let blocked_mcp = mcp(&root, "claim_work", json!({"id":"model","worker":"run-a"}));
    assert_eq!(blocked_mcp["isError"], true);
    assert_eq!(blocked_mcp["structuredContent"], blocked);
    let preview = request(&root, json!({"commands":[{"command":"claim_work","id":"outline","worker":"run-a"}],"dry_run":true}), true);
    assert_eq!(preview["document_saved"], false);
    assert_eq!(fs::read(&saved).unwrap(), before_failed_claim);

    let lock = atk_agents::Document::lock_session(&state_dir).unwrap();
    let left = racer(&root, "run-a");
    let right = racer(&root, "run-b");
    drop(lock);
    let results = [left.wait_with_output().unwrap(), right.wait_with_output().unwrap()];
    assert_eq!(results.iter().filter(|output| output.status.success()).count(), 1);
    let winner = results.iter().find(|output| output.status.success()).unwrap();
    let loser = results.iter().find(|output| output.status.success() == false).unwrap();
    let reply: Value = serde_json::from_slice(&winner.stdout).unwrap();
    let denied: Value = serde_json::from_slice(&loser.stdout).unwrap();
    assert!(denied["error"].as_str().unwrap().contains("already claimed"));
    let worker = reply["result"]["claim"]["worker"].as_str().unwrap();
    assert_eq!(reply["result"]["role"], "designer");
    assert!(reply["result"]["brief"].as_str().unwrap().contains(worker));

    let readiness = request(&root, json!({"command":"goal_readiness","goal":"enclosure"}), true);
    assert_eq!(readiness["result"]["runnable"], json!([]));
    assert_eq!(readiness["result"]["claimed_work"][0]["worker"], worker);
    assert_eq!(readiness["result"]["blocked_work"][0]["work"], "model");
    let schedule = request(&root, json!({"command":"schedule","goal":"enclosure"}), true);
    assert_eq!(schedule["result"]["waves"], json!([]));
    assert_eq!(schedule["result"]["claimed_work"], readiness["result"]["claimed_work"]);

    let retry = request(&root, json!({"command":"claim_work","id":"outline","worker":worker}), true);
    assert_eq!(retry["result"]["claim"], reply["result"]["claim"]);
    let before_bad_edit = fs::read(&saved).unwrap();
    request(&root, json!({"command":"log_work","id":"outline","note":"Try the legacy write against a claim."}), false);
    request(&root, json!({"command":"submit_work","id":"outline","worker":"different","summary":"Done.","evidence":["dimensions"]}), false);
    request(&root, json!({"command":"release_work","id":"outline","worker":worker,"by":"observer","reason":"Worker disconnected."}), false);
    assert_eq!(fs::read(&saved).unwrap(), before_bad_edit);

    request(&root, json!({"command":"release_work","id":"outline","worker":worker,"by":"lead","reason":"Worker disconnected."}), true);
    request(&root, json!({"command":"log_work","id":"outline","worker":worker,"note":"Retry after being released."}), false);
    let recovered = mcp(&root, "claim_work", json!({"id":"outline","worker":"replacement"}));
    assert_eq!(recovered["isError"], false);
    assert_eq!(recovered["structuredContent"]["result"]["claim"]["worker"], "replacement");
    let before_stale_release = fs::read(&saved).unwrap();
    request(&root, json!({"command":"release_work","id":"outline","worker":worker,"by":"lead","reason":"Retry old recovery."}), false);
    assert_eq!(fs::read(&saved).unwrap(), before_stale_release);

    request(&root, json!({"command":"log_work","id":"outline","worker":"replacement","note":"Confirmed dimensions."}), true);
    request(&root, json!({"command":"submit_work","id":"outline","worker":"replacement","summary":"Outline ready.","evidence":["dimensions"]}), true);
    let submitted = request(&root, json!({"command":"goal_readiness","goal":"enclosure"}), true);
    assert_eq!(submitted["result"]["runnable"], json!([]));
    assert!(submitted["result"].get("claimed_work").is_none());
    assert_eq!(submitted["result"]["pending_reviews"][0]["work"], "outline");
    request(&root, json!({"command":"review_work","id":"outline","by":"lead","ruling":"reject","notes":"Adjust the dimensions."}), true);
    let returned = request(&root, json!({"command":"goal_readiness","goal":"enclosure"}), true);
    assert_eq!(returned["result"]["runnable"], json!(["outline"]));

    request(&root, json!({"command":"log_work","id":"outline","note":"Adjust the dimensions in an unclaimed session."}), true);
    request(&root, json!({"command":"submit_work","id":"outline","summary":"Outline adjusted.","evidence":["dimensions"]}), true);
    request(&root, json!({"command":"review_work","id":"outline","by":"lead","ruling":"accept"}), true);
    let accepted = request(&root, json!({"command":"goal_readiness","goal":"enclosure"}), true);
    assert_eq!(accepted["result"]["runnable"], json!(["model"]));
}
