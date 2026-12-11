use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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
    mcp_call(project, "batch", arguments)
}

fn mcp_call(project: &Path, name: &str, arguments: &Value) -> Value {
    let mut child = command(project).arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    reply["result"].clone()
}

#[test]
fn editor_job_preserves_native_team_batch_across_mcp_and_cli_invocations() {
    let project = project("editor-job");
    let submitted = mcp_call(&project, "batch_submit", &json!({"id":"start-team","commands":[
        {"command":"batch","commands":[
            {"command":"create_team","name":"Recovered team"},
            {"command":"set_role","role":{"id":"lead","title":"Lead"}}
        ]}
    ]}));
    assert_eq!(submitted["structuredContent"]["result"]["id"], "start-team", "{submitted}");
    let status_request = json!({"command":"batch_status","id":"start-team"});
    let started = Instant::now();
    loop {
        let (ok, status) = cli(&project, &status_request);
        assert!(ok, "{status}");
        if status["result"]["state"] == "completed" {
            assert_eq!(status["result"]["saved_revision"], 1);
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "{status}");
        thread::sleep(Duration::from_millis(20));
    }
    let (ok, receipt) = cli(&project, &json!({"command":"batch_status","id":"start-team","reply":1}));
    assert!(ok, "{receipt}");
    assert_eq!(receipt["result"]["reply"]["ok"], true);
    let document = atk_agents::Document::load(&atk_agents::session_dir(&project, "test").unwrap()).unwrap();
    assert_eq!(document.revision, 1);
    assert!(document.roles.iter().any(|role| role.id == "lead"));
    let (ok, lease) = cli(&project, &json!({"command":"editor_lease","action":"close_when_idle"}));
    assert!(ok, "{lease}");
    assert_eq!(lease["result"]["closing"], true);
}

#[test]
fn delete_goal_cascades_and_cleans_references_without_removing_artifacts() {
    let project = project("delete-goal");
    let artifact = project.join("review.md");
    fs::write(&artifact, "Keep this review.").unwrap();
    let setup = json!([
        {"command":"create_team","name":"Survey project"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"set_role","role":{"id":"worker","title":"Worker","reports_to":"lead"}},
        {"command":"set_role","role":{"id":"reviewer","title":"Reviewer","reports_to":"lead"}},
        {"command":"propose_requirements","by":"worker","requirements":[{"id":"survey","statement":"Record points.","owner":"worker","priority":"must","acceptance":["Review points."]}]},
        {"command":"decide_requirement","id":"survey","by":"lead","ruling":"accept"},
        {"command":"create_goal","id":"retire","kind":"custom","statement":"Goal to delete.","by":"lead"},
        {"command":"create_goal","id":"keep","kind":"custom","statement":"Goal to preserve.","by":"lead"},
        {"command":"assign_work","id":"draft","role":"worker","task":"Draft.","goal":"retire","requirements":["survey"]},
        {"command":"assign_work","id":"active","role":"worker","task":"Claimed work.","goal":"retire"},
        {"command":"claim_work","id":"active","worker":"worker-run"},
        {"command":"assign_work","id":"keep-item","role":"worker","task":"Keep me.","goal":"keep","depends_on":["draft"]},
        {"command":"submit_work","id":"draft","summary":"Drafted.","evidence_files":["review.md"]},
        {"command":"review_work","id":"draft","by":"lead","ruling":"accept"},
        {"command":"submit_work","id":"keep-item","summary":"Preserve the submitted result.","evidence":["Survey result retained."]},
        {"command":"verify","requirement":"survey","by":"reviewer","verdict":"pass","evidence":["Review passed."],"work":"draft"},
        {"command":"link_document","document":{"id":"review","title":"Review","owner":"lead","kind":"file","purpose":"reference","location":"review.md","work":"draft"}},
        {"command":"propose_lesson","by":"worker","lesson":{"id":"retain-learning","guidance":"Record points.","why":"Useful.","kind":"do","source":"work:draft"}},
        {"command":"waive","rule":"goal.plan","target":"goal:retire/example","by":"lead","reason":"Fixture."},
        {"command":"waive","rule":"goal.plan","target":"goal:keep/example","by":"lead","reason":"Fixture."}
    ]);
    let (ok, reply) = cli(&project, &setup);
    assert!(ok, "{reply}");

    let dir = atk_agents::session_dir(&project, "test").unwrap();
    let document = dir.join("document.json");
    let saved = fs::read(&document).unwrap();
    let first = atk_agents::Document::load(&dir).unwrap();
    assert_eq!(first.work.iter().find(|item| item.id == "keep-item").unwrap().handoff_evidence[0].work, "draft");

    let invalid = json!({"command":"delete_goal","id":"retire","by":"worker"});
    let (ok, rejected) = cli(&project, &invalid);
    assert!(!ok, "{rejected}");
    let rejected_mcp = mcp_call(&project, "delete_goal", &json!({"id":"retire","by":"worker"}));
    assert_eq!(rejected_mcp["structuredContent"], rejected);
    assert_eq!(fs::read(&document).unwrap(), saved);

    let delete = json!({"command":"delete_goal","id":"retire","by":"lead"});
    let bad_batch = json!({"commands":[delete,{"command":"delete_work","id":"missing","by":"lead"}]});
    let (ok, rejected) = cli(&project, &bad_batch);
    assert!(!ok, "{rejected}");
    assert_eq!(rejected["failed_command"], 2);
    assert_eq!(mcp_batch(&project, &bad_batch)["structuredContent"], rejected);
    assert_eq!(fs::read(&document).unwrap(), saved);

    let dry_run = json!({"commands":[delete.clone()],"dry_run":true});
    let (ok, simulated) = cli(&project, &dry_run);
    assert!(ok, "{simulated}");
    assert_eq!(simulated["result"][0]["deleted_work"], json!(["draft","active"]));
    assert_eq!(fs::read(&document).unwrap(), saved);

    let (ok, reply) = cli(&project, &delete);
    assert!(ok, "{reply}");
    assert_eq!(reply["result"]["deleted_work"], json!(["draft","active"]));
    let reopened = atk_agents::Document::load(&dir).unwrap();
    assert_eq!(reopened.revision, first.revision + 1);
    assert_eq!(reopened.goals.len(), 1);
    assert_eq!(reopened.goals[0].id, "keep");
    assert_eq!(reopened.work.len(), 1);
    let kept = &reopened.work[0];
    assert_eq!(kept.id, "keep-item");
    assert!(kept.depends_on.is_empty());
    assert!(kept.handoff_evidence.is_empty());
    assert!(reopened.documents.iter().any(|entry| entry.id == "review" && entry.work.is_none()));
    assert_eq!(reopened.lessons[0].source, None);
    assert_eq!(reopened.waivers.len(), 1);
    assert_eq!(reopened.waivers[0].target, "goal:keep/example");
    assert!(reopened.requirements[0].verifications.is_empty());
    assert_eq!(json!(reopened.requirements[0].status), "accepted");
    assert_eq!(fs::read_to_string(artifact).unwrap(), "Keep this review.");
    fs::remove_dir_all(project).unwrap();
}

#[test]
fn delete_work_and_goal_use_the_same_cli_and_mcp_batch_contract() {
    let cli_project = project("delete-cli");
    let mcp_project = project("delete-mcp");
    let setup = json!([
        {"command":"create_team","name":"Survey project"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"create_goal","id":"survey","kind":"custom","statement":"Survey the terrain.","by":"lead"},
        {"command":"assign_work","id":"survey-map","role":"lead","task":"Map.","goal":"survey"},
        {"command":"assign_work","id":"survey-points","role":"lead","task":"Add points.","goal":"survey"},
        {"command":"assign_work","id":"unrelated","role":"lead","task":"Unrelated."}
    ]);
    for project in [&cli_project, &mcp_project] {
        let (ok, reply) = cli(project, &setup);
        assert!(ok, "{reply}");
    }

    let single = json!({"command":"delete_work","id":"survey-map","by":"lead"});
    let (ok, reply) = cli(&cli_project, &single);
    assert!(ok, "{reply}");
    let mcp = mcp_call(&mcp_project, "delete_work", &json!({"id":"survey-map","by":"lead"}));
    assert_eq!(mcp["isError"], false);
    assert_eq!(mcp["structuredContent"], reply);
    let commands = json!({"commands":[
        {"command":"delete_goal","id":"survey","by":"lead"},
        {"command":"delete_work","id":"unrelated","by":"lead"}
    ]});
    let (ok, reply) = cli(&cli_project, &commands);
    assert!(ok, "{reply}");
    let mcp = mcp_batch(&mcp_project, &commands);
    assert_eq!(mcp["isError"], false);
    assert_eq!(mcp["structuredContent"], reply);
    assert_eq!(reply["result"][0]["deleted_work"], json!(["survey-points"]));
    for project in [cli_project, mcp_project] {
        let dir = atk_agents::session_dir(&project, "test").unwrap();
        let reopened = atk_agents::Document::load(&dir).unwrap();
        assert!(reopened.goals.is_empty());
        assert!(reopened.work.is_empty());
        fs::remove_dir_all(project).unwrap();
    }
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

#[test]
fn work_checkpoint_reopens_and_replaces_only_open_work() {
    let project = project("work-checkpoint");
    let setup = json!([
        {"command":"create_team","name":"Survey project"},
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"set_role","role":{"id":"worker","title":"Worker","reports_to":"lead"}},
        {"command":"assign_work","id":"survey","role":"worker","task":"Survey the terrain"},
        {"command":"log_work","id":"survey","note":"Free-text progress"}
    ]);
    let (ok, reply) = cli(&project, &setup);
    assert!(ok, "{reply}");
    let document = atk_agents::session_dir(&project, "test").unwrap().join("document.json");

    let (ok, legacy) = cli(&project, &json!({"command":"inspect","work":"survey"}));
    assert!(ok, "{legacy}");
    assert!(legacy["result"]["work"].get("checkpoint").is_none());
    assert_eq!(legacy["result"]["work"]["log"][0]["note"], "Free-text progress");

    let first = json!({"command":"checkpoint_work","id":"survey","progress":"First pass","next_action":"Inspect the contour","blocker":"Need a render","context":"Saved the source"});
    let (ok, reply) = cli(&project, &first);
    assert!(ok, "{reply}");
    let (ok, reopened) = cli(&project, &json!({"command":"inspect","work":"survey"}));
    assert!(ok, "{reopened}");
    assert_eq!(reopened["result"]["work"]["checkpoint"], reply["result"]["checkpoint"]);
    assert_eq!(reopened["result"]["work"]["checkpoint"]["blocker"], "Need a render");
    assert_eq!(reopened["result"]["work"]["checkpoint"]["context"], "Saved the source");

    let blank = json!({"command":"checkpoint_work","id":"survey","progress":"First pass","next_action":"  "});
    let saved = fs::read(&document).unwrap();
    let (ok, rejected) = cli(&project, &json!([blank.clone()]));
    assert!(!ok, "{rejected}");
    assert!(rejected["error"].as_str().unwrap().contains("next action must not be empty"));
    let mcp = mcp_batch(&project, &json!({"commands":[blank]}));
    assert_eq!(mcp["structuredContent"], rejected);
    assert_eq!(fs::read(&document).unwrap(), saved);

    let second = json!({"command":"checkpoint_work","id":"survey","progress":"Second pass","next_action":"Compare clearances"});
    let mcp = mcp_batch(&project, &json!({"commands":[second]}));
    assert_eq!(mcp["isError"], false, "{mcp}");
    let checkpoint = &mcp["structuredContent"]["result"][0]["checkpoint"];
    assert_eq!(checkpoint["next_action"], "Compare clearances");
    assert!(checkpoint.get("blocker").is_none());

    for request in [json!({"command":"brief","work":"survey"}), json!({"command":"brief","work":"survey","format":"execution"})] {
        let (ok, reply) = cli(&project, &request);
        assert!(ok, "{reply}");
        let brief = reply["result"]["brief"].as_str().unwrap();
        assert!(brief.contains("## Latest checkpoint"));
        assert!(brief.contains("Second pass"));
        assert!(brief.contains("Compare clearances"));
        assert!(!brief.contains("First pass"));
        assert!(!brief.contains("Free-text progress"));
    }

    let submission = json!({"command":"submit_work","id":"survey","summary":"Finished survey","evidence":["Map checked"]});
    let (ok, reply) = cli(&project, &submission);
    assert!(ok, "{reply}");
    for status in ["submitted", "accepted"] {
        if status == "accepted" {
            let (ok, review) = cli(&project, &json!({"command":"review_work","id":"survey","by":"lead","ruling":"accept"}));
            assert!(ok, "{review}");
        }
        let saved = fs::read(&document).unwrap();
        let (ok, reply) = cli(&project, &first);
        assert!(!ok, "{reply}");
        assert!(reply["error"].as_str().unwrap().contains("is not open"));
        assert_eq!(fs::read(&document).unwrap(), saved);
    }

    let (ok, reply) = cli(&project, &json!({"command":"inspect","work":"survey"}));
    assert!(ok, "{reply}");
    assert_eq!(&reply["result"]["work"]["checkpoint"], checkpoint);
    assert_eq!(reply["result"]["work"]["log"][0]["note"], "Free-text progress");
    fs::remove_dir_all(project).unwrap();
}
