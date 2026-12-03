use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn project(label: &str, template: &str) -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = std::env::temp_dir().join(format!("atk-agents-{label}-{}-{nonce}", std::process::id()));
    let session = atk_agents::session_dir(&project, "test").unwrap();
    fs::create_dir_all(&session).unwrap();
    let mut document = atk_agents::Document::new("Survey project".into(), template.into(), "Deliver a survey robot.".into()).unwrap();
    document.save(&session).unwrap();
    project
}

fn request(project: &Path, input: Value) -> Value {
    receipt(project, input)["result"].clone()
}

fn receipt(project: &Path, input: Value) -> Value {
    let request = project.join("request.json");
    fs::write(&request, input.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli"))
        .arg("--project").arg(project).arg("--session").arg("test").arg("--file").arg(request)
        .output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{reply}");
    reply
}

#[test]
fn compact_assignment_preserves_gap_actions_and_defers_the_brief() {
    let full_project = project("full-assignment", "general");
    let compact_project = project("compact-assignment", "general");
    let lead = json!({"command":"set_role","role":{"id":"lead","title":"Lead"}});
    request(&full_project, lead.clone());
    request(&compact_project, lead);

    let assignment = json!({"command":"assign_work","id":"survey","role":"lead","task":"Plan the survey"});
    let full = receipt(&full_project, assignment.clone());
    let mut compact_assignment = assignment;
    compact_assignment["compact"] = json!(true);
    let compact = receipt(&compact_project, compact_assignment);
    let brief_request = json!({"command":"brief","work":"survey","format":"execution"});

    assert!(full["result"]["brief"].as_str().unwrap().contains("Plan the survey"));
    assert_eq!(compact["result"], json!({"id":"survey","method":full["result"]["method"],"status":"open","brief_request":brief_request}));
    assert_eq!(compact["revision"], full["revision"]);
    for key in ["open", "blocking", "warnings", "more", "for_role"] {
        assert_eq!(compact["gaps"][key], full["gaps"][key]);
    }

    let full_next = full["gaps"]["next"].as_array().unwrap();
    let compact_next = compact["gaps"]["next"].as_array().unwrap();
    assert_eq!(compact_next.len(), full_next.len());
    assert!(compact_next.iter().any(|gap| gap["target"] == "work:survey" && gap["submit"] == "brief"));
    for (small, detailed) in compact_next.iter().zip(full_next) {
        assert_eq!(small.as_object().unwrap().len(), 6);
        for key in ["rule", "target", "actor", "severity", "ask", "submit"] {
            assert_eq!(small[key], detailed[key]);
        }
    }

    let execution = request(&compact_project, brief_request.clone());
    assert_eq!(execution, request(&full_project, brief_request.clone()));
    assert_eq!(execution["work"], "survey");
    assert_eq!(execution["agent"], json!({"role":"lead","codex":".codex/agents/lead.toml","claude":".claude/agents/lead.md"}));
    assert!(execution["brief"].as_str().unwrap().contains("Plan the survey"));

    let batch = receipt(&compact_project, json!({"compact":true,"commands":[
        {"command":"assign_work","id":"calibrate","role":"lead","task":"Calibrate the sensor"},
        brief_request,
        {"command":"inspect","work":"calibrate"}
    ]}));
    assert_eq!(batch["result"][0]["brief_request"]["work"], "calibrate");
    assert_eq!(batch["result"][1], execution);
    assert_eq!(batch["result"][2]["work"]["task"], "Calibrate the sensor");
    assert!(batch["gaps"]["next"].as_array().unwrap().iter().all(|gap| gap.get("context").is_none()));
}

#[test]
fn work_brief_scopes_requirements_documents_and_open_rework() {
    let project = project("scoped-brief", "general");
    fs::write(project.join("world.md"), "Designed for a frozen observatory.").unwrap();
    request(&project, json!([
        {"command":"set_role","role":{"id":"lead","title":"Lead"}},
        {"command":"set_role","role":{"id":"artist","title":"Artist","reports_to":"lead","mission":"Make the robot readable.","domains":["silhouette"],"review_focus":["Do the joints read at a distance?"],"tools":["atk-mesh"]}},
        {"command":"set_role","role":{"id":"planner","title":"Planner","reports_to":"lead"}},
        {"command":"set_pillar","id":"portable","statement":"Keep the asset portable."},
        {"command":"propose_requirements","by":"artist","requirements":[
            {"id":"parent","statement":"Preserve the silhouette.","owner":"planner","pillar":"portable","priority":"must"},
            {"id":"calibrated-rig","statement":"Define rotation axes.","owner":"planner","pillar":"portable","priority":"must"},
            {"id":"robot","statement":"Deliver the robot.","owner":"artist","parent":"parent","depends_on":["calibrated-rig"],"priority":"must","acceptance":["All links articulate."]},
            {"id":"alternative","statement":"Make a competing silhouette.","owner":"planner","pillar":"portable","conflicts_with":["robot"],"priority":"should"},
            {"id":"network-sync","statement":"Keep multiplayer in sync.","owner":"planner","pillar":"portable","priority":"should"}
        ]},
        {"command":"decide_requirement","id":"parent","by":"lead","ruling":"accept"},
        {"command":"decide_requirement","id":"calibrated-rig","by":"lead","ruling":"accept"},
        {"command":"decide_requirement","id":"robot","by":"lead","ruling":"accept"},
        {"command":"decide_requirement","id":"network-sync","by":"planner","ruling":"accept"},
        {"command":"link_document","document":{"id":"world","title":"World","owner":"planner","kind":"file","purpose":"canon","location":"world.md"}},
        {"command":"link_document","document":{"id":"silhouette-note","title":"Silhouette note","owner":"planner","kind":"other","purpose":"reference","location":"silhouette.png","covers":["parent"]}},
        {"command":"link_document","document":{"id":"network-note","title":"Network note","owner":"planner","kind":"other","location":"network-design","covers":["network-sync"]}},
        {"command":"review_document","id":"network-note","by":"lead","ruling":"accept"},
        {"command":"create_goal","id":"robot-goal","kind":"custom","statement":"Deliver a survey robot.","by":"lead"},
        {"command":"assign_work","id":"plan","role":"planner","task":"Plan the robot"},
        {"command":"submit_work","id":"plan","summary":"Mount points sized.","evidence":["look-development.md","`look-development.md` (lookdev)","camera-check.png"]},
        {"command":"review_work","id":"plan","by":"lead","ruling":"accept","notes":"Use the calibrated camera."},
        {"command":"link_document","document":{"id":"lookdev","title":"Look development","owner":"planner","kind":"other","purpose":"reference","location":"look-development.md","work":"plan"}}
    ]));

    let assigned = request(&project, json!({"command":"assign_work","id":"make","role":"artist","task":"Make the robot","goal":"robot-goal","requirements":["robot"],"depends_on":["plan"]}));
    let initial = request(&project, json!({"command":"brief","work":"make"}));
    assert_eq!(assigned["brief"], initial["brief"]);
    request(&project, json!([
        {"command":"submit_work","id":"make","summary":"First draft.","evidence":["draft-glb"]},
        {"command":"review_work","id":"make","by":"lead","ruling":"reject","notes":"Raise the shoulder mount."},
        {"command":"log_work","id":"make","note":"This progress log is not brief context."}
    ]));
    let reopened = request(&project, json!({"command":"brief","work":"make"}));
    let text = reopened["brief"].as_str().unwrap();
    let document = atk_agents::session_dir(&project, "test").unwrap().join("document.json");
    let before = fs::read(&document).unwrap();
    let execution = request(&project, json!({"command":"brief","work":"make","format":"execution"}));
    let execution = execution["brief"].as_str().unwrap();
    assert_eq!(before, fs::read(&document).unwrap());
    for expected in ["Brief for the Artist", "Make the robot readable.", "Domains: silhouette.", "Do the joints read at a distance?", "atk-mesh", "Deliver a survey robot.", "Keep the asset portable.", "frozen observatory", "All links articulate.", "Preserve the silhouette.", "Define rotation axes.", "Make a competing silhouette.", "silhouette.png", "Raise the shoulder mount.", "Mount points sized.", "Use the calibrated camera.", "camera-check.png", "Every acceptance criterion above has evidence"] {
        assert!(text.contains(expected), "Missing '{expected}' from {text}");
        assert!(execution.contains(expected), "Missing '{expected}' from {execution}");
    }
    assert_eq!(text.matches("look-development.md").count(), 1);
    assert!(text.contains("look-development.md (`lookdev`)"));
    assert!(execution.contains("look-development.md (`lookdev`)"));
    for excluded in ["network-sync", "network-design", "This progress log is not brief context."] {
        assert!(!text.contains(excluded), "Unexpected '{excluded}' in {text}");
        assert!(!execution.contains(excluded), "Unexpected '{excluded}' in {execution}");
    }
    for stock in ["## Commands for this work", "What you just did or found", "The product owner follows it live."] {
        assert!(text.contains(stock), "Missing '{stock}' from the full brief");
        assert!(!execution.contains(stock), "Unexpected '{stock}' in the execution brief");
    }
    assert!(execution.len() < text.len());
    assert_eq!(request(&project, json!({"command":"brief","work":"make"})), reopened);
    let help = request(&project, json!({"command":"help","topic":"brief"}));
    assert_eq!(help["schema"]["properties"]["format"]["enum"], json!(["execution"]));
    assert_eq!(help["schema"]["required"], json!([]));

    request(&project, json!({"command":"submit_work","id":"make","summary":"Raised the mount.","evidence":["revised-glb"]}));
    let submitted = request(&project, json!({"command":"brief","work":"make"}));
    assert!(!submitted["brief"].as_str().unwrap().contains("Raise the shoulder mount."));
}

#[test]
fn work_brief_uses_the_named_deliverable_dependency() {
    let project = project("named-brief", "game");
    request(&project, json!([
        {"command":"set_role","role":{"id":"creative-director","title":"Lead"}},
        {"command":"set_role","role":{"id":"narrative-director","title":"Writer","reports_to":"creative-director"}},
        {"command":"set_role","role":{"id":"art-director","title":"Artist","reports_to":"creative-director"}},
        {"command":"create_goal","id":"world","kind":"world-concept","statement":"Design the world.","by":"creative-director"}
    ]));
    let assigned = request(&project, json!({"command":"assign_work","id":"palette-task","role":"art-director","task":"Draw the palette.","goal":"world","deliverable":"palette"}));
    assert!(assigned["brief"].as_str().unwrap().contains("Deliverable `canon-facts` needs a work assignment."));

    request(&project, json!([
        {"command":"assign_work","id":"facts-task","role":"narrative-director","task":"Draft the facts.","goal":"world","deliverable":"canon-facts"},
        {"command":"submit_work","id":"facts-task","summary":"Facts drafted.","evidence":["draft-facts.md"]}
    ]));
    let pending = request(&project, json!({"command":"brief","work":"palette-task"}));
    let pending = pending["brief"].as_str().unwrap();
    assert!(pending.contains("Work `facts-task` needs acceptance."));
    assert!(!pending.contains("draft-facts.md"));

    request(&project, json!({"command":"review_work","id":"facts-task","by":"creative-director","ruling":"accept"}));
    let ready = request(&project, json!({"command":"brief","work":"palette-task"}));
    let ready = ready["brief"].as_str().unwrap();
    assert!(ready.contains("## Accepted predecessor handoffs"));
    assert!(ready.contains("draft-facts.md"));
    assert!(!ready.contains("needs acceptance"));

    let execution = request(&project, json!({"command":"brief","work":"palette-task","format":"execution"}));
    let execution = execution["brief"].as_str().unwrap();
    assert!(execution.contains("## Your deliverable: Colour palette"));
    assert!(execution.contains("Checked for colour-blind readability"));
    assert!(execution.contains("## How to produce it: atk-vector drawing"));
}
