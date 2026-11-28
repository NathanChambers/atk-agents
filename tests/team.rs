use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn request(project: &Path, command: Value, success: bool) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli")).arg("--project").arg(project).arg("--session").arg("knell").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(command.to_string().as_bytes()).unwrap();

    let output = child.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.success(), success, "{reply}");
    reply
}

fn fresh_project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("atk-agents-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn all_gap_rules(project: &Path) -> Vec<String> {
    let status = request(project, json!({"command":"status"}), true);
    let found = status["result"]["gaps"].as_array().unwrap();
    found.iter().map(|gap| format!("{}@{}", gap["rule"].as_str().unwrap(), gap["target"].as_str().unwrap())).collect()
}

fn gap_rules(reply: &Value) -> Vec<String> {
    let next = reply["gaps"]["next"].as_array().unwrap();
    next.iter().map(|gap| format!("{}@{}", gap["rule"].as_str().unwrap(), gap["target"].as_str().unwrap())).collect()
}

fn template_role(id: &str, reports_to: Option<&str>) -> Value {
    let mut role = json!({"id":id,"title":id,"mission":format!("Own {id} outcomes."),"review_focus":["Does it serve a pillar?"]});
    if let Some(manager) = reports_to {
        role["reports_to"] = json!(manager);
    }
    role
}

fn build_team(root: &Path) {
    let session = atk_agents::session_dir(root, "knell").unwrap();
    fs::create_dir_all(&session).unwrap();
    let mut document = atk_agents::Document::new("Night Knell".into(), "game".into(), "A melancholy bell-ringer explores a drowned town at night.".into()).unwrap();
    document.save(&session).unwrap();
    let pillars = json!([
        {"command":"set_pillar","id":"hand-made","statement":"Everything feels hand-made and tactile."},
        {"command":"set_pillar","id":"quiet-dread","statement":"Silence is the main source of tension."},
        {"command":"set_pillar","id":"one-bell","statement":"The bell is the only tool and the only voice."}
    ]);
    request(root, pillars, true);

    let mut roles = vec![json!({"command":"set_role","role":template_role("creative-director", None)})];
    for id in ["producer", "game-designer", "art-director", "audio-director", "tech-lead", "narrative-director"] {
        roles.push(json!({"command":"set_role","role":template_role(id, Some("creative-director"))}));
    }
    roles.push(json!({"command":"set_role","role":template_role("qa-lead", Some("producer"))}));
    request(root, Value::Array(roles), true);
}

#[test]
fn new_session_guides_toward_create_team() {
    let root = fresh_project("missing");
    let reply = request(&root, json!({"command":"status"}), true);
    assert_eq!(reply["result"]["gaps"][0]["rule"], "team.missing");

    let rejected = request(&root, json!({"command":"set_pillar","id":"a","statement":"b"}), false);
    assert!(rejected["error"].as_str().unwrap().contains("create_team"));

    let rejected = request(&root, json!({"command":"create_team","name":"Night Knell","template":"game"}), false);
    assert!(rejected["error"].as_str().unwrap().contains("unknown field `template`"));
}

#[test]
fn gaps_advance_from_vision_to_requirements() {
    let root = fresh_project("gaps");
    let created = request(&root, json!({"command":"create_team","name":"Night Knell"}), true);
    let rules = gap_rules(&created);
    assert!(rules.contains(&"project.summary@project".to_owned()), "{rules:?}");
    assert!(rules.contains(&"roles.root@roles".to_owned()), "{rules:?}");
    assert!(rules.iter().all(|rule| rule.starts_with("roles.template@") == false), "{rules:?}");
    let catalog = request(&root, json!({"command":"rules"}), true);
    assert_eq!(catalog["result"]["template"]["id"], "general");
    assert!(rules.contains(&"vision.pillars@pillars".to_owned()), "{rules:?}");

    let _ = fs::remove_dir_all(&root);
    build_team(&root);
    let status = request(&root, json!({"command":"status"}), true);
    let found = status["result"]["gaps"].as_array().unwrap();
    let pillar_gaps = found.iter().filter(|gap| gap["rule"] == "pillar.coverage").count();
    assert_eq!(pillar_gaps, 3);
    assert!(found.iter().all(|gap| gap["rule"] != "roles.template"));

    let audio = request(&root, json!({"command":"status","role":"audio-director"}), true);
    let audio_gaps = audio["result"]["gaps"].as_array().unwrap();
    assert!(audio_gaps.iter().all(|gap| gap["actor"] == "audio-director"));
    assert!(audio_gaps.iter().any(|gap| gap["rule"] == "phase.anticipate") == false);
}

#[test]
fn authority_and_independent_verification_are_enforced() {
    let root = fresh_project("authority");
    build_team(&root);

    let proposal = json!({"command":"propose_requirements","by":"audio-director","requirements":[{
        "id":"bell-voice","statement":"Every bell strike feels satisfying.","owner":"audio-director","pillar":"one-bell","priority":"must","topics":["audio-direction"]
    }]});
    request(&root, proposal, true);
    let rules = all_gap_rules(&root);
    assert!(rules.iter().any(|rule| rule.starts_with("requirement.ruling@requirement:bell-voice")), "{rules:?}");

    let self_ruling = request(&root, json!({"command":"decide_requirement","id":"bell-voice","by":"audio-director","ruling":"accept"}), false);
    assert!(self_ruling["error"].as_str().unwrap().contains("creative-director"));
    request(&root, json!({"command":"decide_requirement","id":"bell-voice","by":"creative-director","ruling":"accept"}), true);

    let status = request(&root, json!({"command":"status","role":"audio-director"}), true);
    let rules: Vec<_> = status["result"]["gaps"].as_array().unwrap().iter().map(|gap| gap["rule"].as_str().unwrap().to_owned()).collect();
    assert!(rules.contains(&"requirement.acceptance".to_owned()), "{rules:?}");
    assert!(rules.contains(&"requirement.vague".to_owned()), "{rules:?}");

    let criteria = json!({"command":"update_requirement","id":"bell-voice","by":"audio-director","changes":{"acceptance":[{"text":"Strike reaches -14 LUFS short-term within 50 ms","method":"measure"},"Creative director judges it against the reference bell"]}});
    request(&root, criteria, true);

    let assigned = request(&root, json!({"command":"assign_work","id":"bell-strike","role":"audio-director","task":"Design the bell strike","requirements":["bell-voice"]}), true);
    assert!(assigned["result"]["brief"].as_str().unwrap().contains("-14 LUFS"));

    request(&root, json!({"command":"submit_work","id":"bell-strike","summary":"Three layered strikes","evidence":[]}), false);
    request(&root, json!({"command":"submit_work","id":"bell-strike","summary":"Three layered strikes","evidence":[".audio/bell.wav loudness report"]}), true);
    request(&root, json!({"command":"review_work","id":"bell-strike","by":"audio-director","ruling":"accept"}), false);
    request(&root, json!({"command":"review_work","id":"bell-strike","by":"creative-director","ruling":"accept"}), true);

    let maker = request(&root, json!({"command":"verify","requirement":"bell-voice","by":"audio-director","verdict":"pass","evidence":["report"]}), false);
    assert!(maker["error"].as_str().unwrap().contains("cannot verify"));
    let verified = request(&root, json!({"command":"verify","requirement":"bell-voice","by":"qa-lead","verdict":"pass","evidence":["loudness report","reference comparison"]}), true);
    assert_eq!(verified["result"]["status"], "verified");
}

#[test]
fn conflicts_need_a_recorded_decision_from_a_common_authority() {
    let root = fresh_project("conflict");
    build_team(&root);
    let proposals = json!([
        {"command":"propose_requirements","by":"audio-director","requirements":[{"id":"ambient-bed","statement":"A constant water ambience plays in every scene.","owner":"audio-director","pillar":"hand-made","acceptance":["Ambience never drops below -40 LUFS"]}]},
        {"command":"propose_requirements","by":"game-designer","requirements":[{"id":"true-silence","statement":"Stealth scenes have full silence.","owner":"game-designer","pillar":"quiet-dread","acceptance":["Output below -70 dBFS"],"conflicts_with":["ambient-bed"]}]}
    ]);
    request(&root, proposals, true);
    assert!(all_gap_rules(&root).contains(&"requirement.conflict@conflict:ambient-bed+true-silence".to_owned()));

    let wrong = request(&root, json!({"command":"decide","id":"silence-wins","by":"audio-director","statement":"Silence wins","resolves":["ambient-bed","true-silence"]}), false);
    assert!(wrong["error"].as_str().unwrap().contains("creative-director"));
    request(&root, json!({"command":"decide","id":"silence-wins","by":"creative-director","statement":"Stealth silence wins","resolves":["ambient-bed","true-silence"],"reject":["ambient-bed"]}), true);

    let status = request(&root, json!({"command":"status"}), true);
    assert!(status["result"]["gaps"].as_array().unwrap().iter().all(|gap| gap["rule"] != "requirement.conflict"));
}

#[test]
fn export_writes_agent_files_and_protects_hand_edits() {
    let root = fresh_project("export");
    build_team(&root);
    let settings = json!({"command":"set_role","role":{"id":"audio-director","title":"Audio Director","mission":"Own the sound.","reports_to":"creative-director","review_focus":["Readable?"],"tools":["atk-audio"],"claude":{"tools":["Read","Bash"],"model":"sonnet"},"codex":{"model_reasoning_effort":"high"}}});
    request(&root, settings, true);

    let exported = request(&root, json!({"command":"export_agents"}), true);
    assert_eq!(exported["result"]["written"].as_array().unwrap().len(), 18);
    assert!(gap_rules(&exported).iter().all(|rule| rule.starts_with("agents.export") == false));

    let claude = fs::read_to_string(root.join(".claude/agents/audio-director.md")).unwrap();
    assert!(claude.starts_with("---\nname: audio-director\ndescription: \"Own the sound."));
    assert!(claude.contains("tools: \"Read, Bash\"\nmodel: \"sonnet\"\n---"));

    let codex = fs::read_to_string(root.join(".codex/agents/audio-director.toml")).unwrap();
    assert!(codex.contains("name = \"audio-director\"\n"));
    assert!(codex.contains("model_reasoning_effort = \"high\"\n"));
    assert!(codex.contains("developer_instructions = '''\nYou are the Audio Director for Night Knell."));

    fs::write(root.join(".claude/agents/audio-director.md"), "hand edit").unwrap();
    request(&root, json!({"command":"set_pillar","id":"one-bell","statement":"The bell is the only voice."}), true);
    let blocked = request(&root, json!({"command":"export_agents"}), false);
    assert!(blocked["error"].as_str().unwrap().contains(".claude/agents/audio-director.md"));
    assert!(fs::read_to_string(root.join(".codex/agents/audio-director.toml")).unwrap().contains("only tool") == true);

    request(&root, json!({"command":"export_agents","overwrite":true}), true);
    request(&root, json!({"command":"remove_role","id":"qa-lead"}), true);
    let retired = request(&root, json!({"command":"export_agents"}), true);
    assert_eq!(retired["result"]["deleted"].as_array().unwrap().len(), 2);
    assert!(root.join(".codex/agents/qa-lead.toml").exists() == false);
}

#[test]
fn documents_need_team_review_then_product_owner_approval_and_go_stale() {
    let root = fresh_project("documents");
    build_team(&root);
    let proposal = json!({"command":"propose_requirements","by":"creative-director","requirements":[{"id":"station-lore","statement":"The station's history is told through the environment.","owner":"narrative-director","pillar":"hand-made","priority":"must","acceptance":["Every system has a clue to its failure"]}]});
    request(&root, proposal, true);
    request(&root, json!({"command":"decide_requirement","id":"station-lore","by":"narrative-director","ruling":"accept"}), true);
    request(&root, json!({"command":"set_project","phase":"pre-production"}), true);

    let status = request(&root, json!({"command":"status","role":"narrative-director"}), true);
    assert!(status["result"]["gaps"].as_array().unwrap().iter().any(|gap| gap["rule"] == "design.coverage"));

    let escape = request(&root, json!({"command":"link_document","document":{"id":"lore","title":"Lore","owner":"narrative-director","kind":"file","location":"../outside.md"}}), false);
    assert!(escape["error"].as_str().unwrap().contains("inside the project"));

    let link = json!({"command":"link_document","document":{"id":"lore","title":"Lore bible","owner":"narrative-director","kind":"file","location":"design/lore.md","covers":["station-lore"]}});
    let linked = request(&root, link, true);
    assert!(gap_rules(&linked).contains(&"document.missing@document:lore".to_owned()), "{:?}", gap_rules(&linked));

    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/lore.md"), "# Lore\nThe station froze.").unwrap();
    request(&root, json!({"command":"approve_document","id":"lore","ruling":"accept"}), false);
    request(&root, json!({"command":"review_document","id":"lore","by":"narrative-director","ruling":"accept"}), false);
    request(&root, json!({"command":"review_document","id":"lore","by":"creative-director","ruling":"accept","notes":"Fits the pillars"}), true);

    let queue = request(&root, json!({"command":"status","role":"product-owner"}), true);
    assert_eq!(queue["result"]["gaps"][0]["rule"], "document.approval");
    request(&root, json!({"command":"approve_document","id":"lore","ruling":"accept"}), true);

    let brief = request(&root, json!({"command":"brief","role":"narrative-director","requirements":["station-lore"]}), true);
    assert!(brief["result"]["brief"].as_str().unwrap().contains("**Lore bible** (approved): design/lore.md"));

    fs::write(root.join("design/lore.md"), "# Lore\nThe station froze after the quake.").unwrap();
    request(&root, json!({"command":"update_requirement","id":"station-lore","by":"creative-director","changes":{"statement":"The station's history is told only through the environment."}}), true);
    let stale = request(&root, json!({"command":"status","role":"narrative-director"}), true);
    let gap = stale["result"]["gaps"].as_array().unwrap().iter().find(|gap| gap["rule"] == "document.stale").cloned().unwrap();
    let changed: Vec<_> = gap["context"]["changed"].as_array().unwrap().iter().map(|value| value.as_str().unwrap().to_owned()).collect();
    assert_eq!(changed, vec!["requirement station-lore".to_owned(), "the file design/lore.md".to_owned()]);
}

#[test]
fn reference_documents_never_need_review_or_count_as_design() {
    let root = fresh_project("reference");
    build_team(&root);
    let proposal = json!({"command":"propose_requirements","by":"creative-director","requirements":[{"id":"bell-look","statement":"The bell reads as hand-forged.","owner":"art-director","pillar":"hand-made","priority":"must","acceptance":["Judged against the reference sheet"]}]});
    request(&root, proposal, true);
    request(&root, json!({"command":"decide_requirement","id":"bell-look","by":"art-director","ruling":"accept"}), true);
    request(&root, json!({"command":"set_project","phase":"pre-production"}), true);

    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/bells.png"), b"png").unwrap();
    let link = json!({"command":"link_document","document":{"id":"bells","title":"Bell references","owner":"art-director","kind":"file","purpose":"reference","location":"design/bells.png","covers":["bell-look"]}});
    request(&root, link, true);

    let status = request(&root, json!({"command":"status"}), true);
    let found = status["result"]["gaps"].as_array().unwrap();
    assert!(found.iter().all(|gap| gap["target"] != "document:bells"), "{found:?}");
    assert!(found.iter().any(|gap| gap["rule"] == "design.coverage" && gap["actor"] == "art-director"));

    let review = request(&root, json!({"command":"review_document","id":"bells","by":"creative-director","ruling":"accept"}), false);
    assert!(review["error"].as_str().unwrap().contains("reference"));
    request(&root, json!({"command":"approve_document","id":"bells","ruling":"accept"}), false);
}

#[test]
fn goals_break_into_deliverables_delegated_to_responsible_roles() {
    let root = fresh_project("goals");
    build_team(&root);
    let requirement = json!({"command":"propose_requirements","by":"creative-director","requirements":[{"id":"cold-look","statement":"Dead areas are dark and frozen.","owner":"art-director","pillar":"quiet-dread","priority":"must","acceptance":["Judged against the palette"]}]});
    request(&root, requirement, true);
    request(&root, json!({"command":"decide_requirement","id":"cold-look","by":"art-director","ruling":"accept"}), true);

    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/facts.md"), "# Facts\nSunlight is one percent of Earth's.").unwrap();
    request(&root, json!({"command":"link_document","document":{"id":"facts","title":"World facts","owner":"narrative-director","kind":"file","purpose":"canon","location":"design/facts.md"}}), true);

    let created = request(&root, json!({"command":"create_goal","id":"world","kind":"world-concept","statement":"Concept the world","by":"creative-director"}), true);
    assert_eq!(created["result"]["deliverables"].as_array().unwrap().len(), 6);
    let status = request(&root, json!({"command":"status","role":"creative-director"}), true);
    let plans: Vec<_> = status["result"]["gaps"].as_array().unwrap().iter().filter(|gap| gap["rule"] == "goal.plan").map(|gap| gap["target"].as_str().unwrap().to_owned()).collect();
    assert!(plans.contains(&"goal:world/palette".to_owned()), "{plans:?}");
    assert_eq!(plans.len(), 6);

    let wrong = request(&root, json!({"command":"assign_work","id":"palette-1","role":"audio-director","task":"Palette","goal":"world","deliverable":"palette"}), false);
    assert!(wrong["error"].as_str().unwrap().contains("art-director"));

    let assigned = request(&root, json!({"command":"assign_work","id":"palette-1","role":"art-director","task":"Draw the world palette","goal":"world","deliverable":"palette","requirements":["cold-look"]}), true);
    let brief = assigned["result"]["brief"].as_str().unwrap();
    assert_eq!(assigned["result"]["method"], "atk-vector");
    assert!(brief.contains("## Your deliverable: Colour palette"), "{brief}");
    assert!(brief.contains("Sunlight is one percent"), "{brief}");
    assert!(brief.contains("## How to produce it: atk-vector drawing"), "{brief}");
    assert!(brief.contains("design/concepts/world/"), "{brief}");
    assert!(brief.contains("### Consult") && brief.contains("(`tech-lead`)"), "{brief}");

    let open = request(&root, json!({"command":"status","role":"art-director"}), true);
    assert!(open["result"]["gaps"].as_array().unwrap().iter().any(|gap| gap["rule"] == "work.blocked" && gap["target"] == "work:palette-1"));
    let again = request(&root, json!({"command":"brief","work":"palette-1"}), true);
    assert_eq!(again["result"]["brief"], assigned["result"]["brief"]);

    request(&root, json!({"command":"close_goal","id":"world","by":"creative-director"}), false);
    request(&root, json!({"command":"create_goal","id":"bad","kind":"space-opera","statement":"x","by":"creative-director"}), false);
}

#[test]
fn export_maintains_a_workspace_section_without_touching_other_text() {
    let root = fresh_project("workspace");
    build_team(&root);
    fs::write(root.join("CLAUDE.md"), "# My notes\n\nKeep this.\n").unwrap();
    let exported = request(&root, json!({"command":"export_agents"}), true);
    assert!(gap_rules(&exported).iter().all(|rule| rule.starts_with("agents.export") == false), "{:?}", gap_rules(&exported));

    let claude = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(claude.starts_with("# My notes\n\nKeep this.\n\n<!-- atk-agents:begin -->"), "{claude}");
    assert!(claude.contains("session `knell`") && claude.contains("create_goal"), "{claude}");
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("<!-- atk-agents:end -->"));
    assert!(agents.contains(r#"{"command":"status"}"#), "{agents}");
    assert!(agents.contains("goal-scoped `inspect` and `goal_readiness` with `compact: true`"), "{agents}");
    assert!(agents.contains("Resume matching open work"), "{agents}");
    assert!(agents.contains("requests with multiple deliverables"), "{agents}");
    assert!(agents.contains("OS temporary directory"), "{agents}");
    assert!(agents.contains("link usable outputs"), "{agents}");

    let edited = claude.replace("For work this team owns", "Maybe start");
    fs::write(root.join("CLAUDE.md"), format!("{edited}More notes.\n")).unwrap();
    request(&root, json!({"command":"set_project","phase":"pre-production"}), true);
    let blocked = request(&root, json!({"command":"export_agents"}), false);
    assert!(blocked["error"].as_str().unwrap().contains("CLAUDE.md"));

    fs::write(root.join("CLAUDE.md"), format!("{claude}More notes.\n")).unwrap();
    request(&root, json!({"command":"export_agents"}), true);
    let refreshed = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(refreshed.contains("Phase: pre-production") && refreshed.ends_with("More notes.\n"), "{refreshed}");
}

#[test]
fn schedule_orders_work_into_parallel_waves_and_refuses_cycles() {
    let root = fresh_project("schedule");
    build_team(&root);
    request(&root, json!({"command":"create_goal","id":"world","kind":"world-concept","statement":"Concept the world","by":"creative-director"}), true);
    let assign = |id: &str, role: &str, deliverable: &str| json!({"command":"assign_work","id":id,"role":role,"task":id,"goal":"world","deliverable":deliverable});
    request(&root, json!([assign("story", "narrative-director", "environmental-storytelling"), assign("site", "game-designer", "site-layout"), assign("palette", "art-director", "palette")]), true);

    let early = request(&root, json!({"command":"schedule","goal":"world"}), true);
    assert_eq!(early["result"]["waves"].as_array().unwrap().len(), 0, "{early}");
    let blocked = early["result"]["blocked"].as_array().unwrap();
    assert!(blocked.iter().any(|item| item["id"] == "site" && item["blocked_by"][0] == "deliverable canon-facts (not assigned yet)"), "{early}");
    let readiness = request(&root, json!({"command":"goal_readiness","goal":"world"}), true);
    let blockers = readiness["result"]["blocked_work"].as_array().unwrap();
    assert!(blockers.iter().any(|item| item["work"] == "site" && item["blocked_by"] == json!([{"deliverable":"canon-facts"}])), "{readiness}");

    request(&root, assign("facts", "narrative-director", "canon-facts"), true);
    let plan = request(&root, json!({"command":"schedule","goal":"world"}), true);
    let waves: Vec<Vec<String>> = plan["result"]["waves"].as_array().unwrap().iter().map(|wave| wave["work"].as_array().unwrap().iter().map(|item| item["id"].as_str().unwrap().to_owned()).collect()).collect();
    assert_eq!(waves, vec![vec!["facts".to_owned()], vec!["site".to_owned(), "palette".to_owned()], vec!["story".to_owned()]]);

    let status = request(&root, json!({"command":"status","role":"game-designer"}), true);
    assert!(status["result"]["gaps"].as_array().unwrap().iter().any(|gap| gap["rule"] == "work.blocked" && gap["target"] == "work:site"));
    request(&root, json!([{"command":"submit_work","id":"facts","summary":"done","evidence":["facts.md"]},{"command":"review_work","id":"facts","by":"creative-director","ruling":"accept"}]), true);
    let ready = request(&root, json!({"command":"status","role":"game-designer"}), true);
    assert!(ready["result"]["gaps"].as_array().unwrap().iter().any(|gap| gap["rule"] == "work.open" && gap["target"] == "work:site"));

    let cycle = request(&root, json!({"command":"assign_work","id":"loop","role":"narrative-director","task":"loop","depends_on":["story"],"goal":"world"}), true);
    assert!(cycle["ok"] == true);
    let refused = request(&root, json!({"command":"assign_work","id":"loop-2","role":"game-designer","task":"x","depends_on":["loop-2"]}), false);
    assert!(refused["error"].as_str().unwrap().contains("itself"));
}

#[test]
fn goal_readiness_routes_reviews_and_keeps_submissions_out_of_runnable_waves() {
    let root = fresh_project("readiness-routing");
    build_team(&root);
    request(&root, json!([
        {"command":"create_goal","id":"delivery","kind":"custom","statement":"Deliver the work","by":"creative-director"},
        {"command":"propose_requirements","by":"art-director","requirements":[{"id":"rollout","statement":"Review the rollout.","owner":"art-director","pillar":"hand-made","priority":"must"}]},
        {"command":"decide_requirement","id":"rollout","by":"creative-director","ruling":"accept"},
        {"command":"assign_work","id":"unreviewable","role":"creative-director","task":"Root work without a reviewer","goal":"delivery"},
        {"command":"assign_work","id":"root-delivery","role":"creative-director","task":"Lead the rollout","requirements":["rollout"],"goal":"delivery"},
        {"command":"assign_work","id":"follow-up","role":"tech-lead","task":"Follow the rollout","goal":"delivery","depends_on":["root-delivery"]},
        {"command":"assign_work","id":"elsewhere","role":"game-designer","task":"Unrelated work"},
    ]), true);

    let query = json!({"command":"goal_readiness","goal":"delivery"});
    let before = request(&root, query.clone(), true);
    assert_eq!(before["result"]["runnable"], json!(["unreviewable","root-delivery"]));
    assert_eq!(before["result"]["review_blockers"], json!([{"work":"unreviewable","blocker":"no_independent_reviewer"}]));

    request(&root, json!([
        {"command":"submit_work","id":"unreviewable","summary":"Ready","evidence":["notes"]},
        {"command":"submit_work","id":"root-delivery","summary":"Ready","evidence":["rollout report"]},
    ]), true);
    let submitted = request(&root, query.clone(), true);
    let reviews = json!([{"work":"unreviewable","blocker":"no_independent_reviewer"},{"work":"root-delivery","actor":"art-director"}]);
    assert_eq!(submitted["result"]["runnable"], json!([]));
    assert_eq!(submitted["result"]["pending_reviews"], reviews);
    assert_eq!(submitted["result"]["blocked_work"], json!([{"work":"follow-up","blocked_by":[{"work":"root-delivery"}]}]));
    let schedule = request(&root, json!({"command":"schedule","goal":"delivery"}), true);
    assert_eq!(schedule["result"]["waves"], json!([]));
    assert_eq!(schedule["result"]["pending_reviews"], reviews);
    assert_eq!(schedule["result"]["blocked"][0]["id"], "follow-up");

    request(&root, json!({"command":"review_work","id":"root-delivery","by":"art-director","ruling":"accept"}), true);
    let ready = request(&root, query, true);
    assert_eq!(ready["result"]["runnable"], json!(["follow-up"]));
    let schedule = request(&root, json!({"command":"schedule","goal":"delivery"}), true);
    assert_eq!(schedule["result"]["waves"][0]["parallel"], 1);
    assert_eq!(schedule["result"]["waves"][0]["work"][0]["id"], "follow-up");
    request(&root, json!({"command":"goal_readiness","goal":"missing"}), false);
}

#[test]
fn work_items_record_progress_and_their_outputs() {
    let root = fresh_project("progress");
    build_team(&root);
    request(&root, json!({"command":"create_goal","id":"empty","kind":"custom","statement":"Prepare a release","by":"creative-director"}), true);
    let premature = request(&root, json!({"command":"close_goal","id":"empty","by":"creative-director"}), false);
    assert!(premature["error"].as_str().unwrap().contains("no assigned work"));

    request(&root, json!({"command":"assign_work","id":"sketch","role":"art-director","task":"Sketch the bell"}), true);
    request(&root, json!({"command":"log_work","id":"sketch","note":"Started thumbnails"}), true);
    request(&root, json!({"command":"log_work","id":"sketch","note":"  "}), false);
    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/bell.md"), "# Bell").unwrap();
    request(&root, json!({"command":"link_document","document":{"id":"bell","title":"Bell","owner":"art-director","kind":"file","location":"design/bell.md","work":"sketch"}}), true);
    request(&root, json!({"command":"link_document","document":{"id":"ghost","title":"Ghost","owner":"art-director","kind":"file","location":"design/bell.md","work":"missing"}}), false);

    let team = request(&root, json!({"command":"inspect"}), true);
    let item = team["result"]["work"].as_array().unwrap().iter().find(|item| item["id"] == "sketch").unwrap().clone();
    assert_eq!(item["log"][0]["note"], "Started thumbnails");
    assert_eq!(item["log"][0]["by"], "art-director");
    assert!(item["log"][0]["at"].as_u64().unwrap() > 1_700_000_000);
    let bell = team["result"]["documents"].as_array().unwrap().iter().find(|d| d["id"] == "bell").unwrap().clone();
    assert_eq!(bell["work"], "sketch");

    let brief = request(&root, json!({"command":"brief","work":"sketch"}), true);
    let brief = brief["result"]["brief"].as_str().unwrap();
    assert!(brief.contains("log_work"));
    assert!(brief.contains(r#""purpose":"reference""#));
    assert!(!brief.contains("How to produce it: Design document"));
}

#[test]
fn replies_stay_focused_and_inspect_and_help_narrow_down() {
    let root = fresh_project("focus");
    build_team(&root);
    let proposal = json!({"command":"propose_requirements","by":"audio-director","requirements":[{"id":"bell-voice","statement":"The bell strike is clear.","owner":"audio-director","pillar":"one-bell","acceptance":["Peaks at -12 dBFS"]}]});
    let reply = request(&root, proposal, true);
    assert_eq!(reply["gaps"]["for_role"], "audio-director");
    assert!(reply["gaps"]["next"].as_array().unwrap().iter().all(|gap| gap["actor"] == "audio-director"));

    let read = request(&root, json!({"command":"rules"}), true);
    assert!(read["gaps"].get("next").is_none());

    let narrow = request(&root, json!({"command":"inspect","requirement":"bell-voice"}), true);
    assert_eq!(narrow["result"]["requirement"]["id"], "bell-voice");
    assert!(narrow["result"].get("roles").is_none());
    let unknown = request(&root, json!({"command":"inspect","requirement":"nope"}), false);
    assert!(unknown["error"].as_str().unwrap().contains("nope"));

    let help = request(&root, json!({"command":"help","topic":"link_document"}), true);
    assert_eq!(help["result"]["example"]["document"]["work"], "world-palette");
    assert!(help["result"]["schema"]["properties"]["document"].is_object());

    request(&root, json!({"command":"decide_requirement","id":"bell-voice","by":"creative-director","ruling":"accept"}), true);
    request(&root, json!({"command":"assign_work","id":"strike","role":"audio-director","task":"Design the strike","requirements":["bell-voice"]}), true);
    let brief = request(&root, json!({"command":"brief","work":"strike"}), true);
    let text = brief["result"]["brief"].as_str().unwrap();
    assert!(text.contains("## Commands for this work") && text.contains("\"work\":\"strike\""), "{text}");
}

#[test]
fn lessons_are_captured_ruled_on_and_carried_into_briefs() {
    let root = fresh_project("lessons");
    build_team(&root);
    request(&root, json!({"command":"set_project","ceremony":"strict"}), true);
    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/sound.md"), "# Sound").unwrap();
    request(&root, json!([
        {"command":"link_document","document":{"id":"sound","title":"Sound","owner":"audio-director","kind":"file","location":"design/sound.md"}},
        {"command":"review_document","id":"sound","by":"creative-director","ruling":"accept"},
        {"command":"approve_document","id":"sound","ruling":"reject","notes":"The samples all sound the same."}
    ]), true);
    assert!(all_gap_rules(&root).contains(&"lesson.capture@capture:document:sound".to_owned()));

    let lesson = json!({"command":"propose_lesson","by":"audio-director","lesson":{"id":"name-sources","guidance":"Name the real-world source of every synthesised sound.","why":"Abstract synthesis read as bleeps.","kind":"do","role":"audio-director","method":"atk-audio","portable":true,"source":"document:sound"}});
    let proposed = request(&root, lesson, true);
    assert_eq!(proposed["result"]["approver"], "creative-director");
    assert!(all_gap_rules(&root).contains(&"lesson.capture@capture:document:sound".to_owned()) == false);
    request(&root, json!({"command":"decide_lesson","id":"name-sources","by":"audio-director","ruling":"accept"}), false);
    request(&root, json!({"command":"decide_lesson","id":"name-sources","by":"creative-director","ruling":"accept"}), true);
    request(&root, json!({"command":"propose_lesson","by":"creative-director","lesson":{"id":"local-only","guidance":"Bells ring in E.","why":"House style.","kind":"do","role":"audio-director"}}), true);
    request(&root, json!({"command":"decide_lesson","id":"local-only","by":"audio-director","ruling":"accept"}), true);

    request(&root, json!([
        {"command":"assign_work","id":"ambience","role":"audio-director","task":"Ambience","method":"atk-audio"},
        {"command":"assign_work","id":"memo","role":"audio-director","task":"Memo","method":"document"}
    ]), true);
    let audio_brief = request(&root, json!({"command":"brief","work":"ambience"}), true);
    assert!(audio_brief["result"]["brief"].as_str().unwrap().contains("- Name the real-world source"));
    let memo_brief = request(&root, json!({"command":"brief","work":"memo"}), true);
    assert!(memo_brief["result"]["brief"].as_str().unwrap().contains("Name the real-world source") == false);

    let exported = request(&root, json!({"command":"export_team","name":"bell-team","path":"packages/bell-team.json","description":"A bell game team"}), true);
    assert_eq!(exported["result"]["lessons"], 1);

    let next = fresh_project("lessons-next");
    fs::copy(root.join("packages/bell-team.json"), next.join("bell-team.json")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli")).arg("--project").arg(&next).arg("--session").arg("next").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(json!({"command":"create_team","name":"Second Game","package":"bell-team.json"}).to_string().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{reply}");
    assert_eq!(reply["result"]["template"], "bell-team");

    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-agents-cli")).arg("--project").arg(&next).arg("--session").arg("next").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(json!({"command":"inspect","role":"audio-director"}).to_string().as_bytes()).unwrap();
    let inspected: Value = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
    let lessons = inspected["result"]["lessons"].as_array().unwrap();
    assert_eq!(lessons.len(), 1);
    assert_eq!(lessons[0]["status"], "accepted");
    assert!(lessons[0]["source"].as_str().unwrap().starts_with("Night Knell"));
}

#[test]
fn ceremony_scales_gates_and_automation_removes_admin() {
    let root = fresh_project("ceremony");
    build_team(&root);
    let reply = request(&root, json!({"command":"set_project","ceremony":"phase"}), true);
    assert_eq!(reply["result"]["ceremony"], "light");
    request(&root, json!({"command":"set_project","ceremony":"loose"}), false);

    request(&root, json!({"command":"propose_requirements","by":"art-director","requirements":[
        {"id":"nice-frost","statement":"Frost sparkles under the headlamp.","owner":"art-director","pillar":"hand-made","priority":"should","acceptance":["Visible in a capture"]},
        {"id":"core-look","statement":"Dead areas are dark.","owner":"art-director","pillar":"hand-made","priority":"must","acceptance":["Visible in a capture"]}
    ]}), true);
    let own = request(&root, json!({"command":"decide_requirement","id":"nice-frost","by":"art-director","ruling":"accept"}), true);
    assert_eq!(own["result"]["status"], "accepted");
    request(&root, json!({"command":"decide_requirement","id":"core-look","by":"art-director","ruling":"accept"}), false);
    request(&root, json!({"command":"decide_requirement","id":"core-look","by":"creative-director","ruling":"accept"}), true);

    fs::create_dir_all(root.join("design")).unwrap();
    fs::write(root.join("design/frost.md"), "# Frost").unwrap();
    fs::write(root.join("design/look.md"), "# Look").unwrap();
    fs::write(root.join("design/frost.png"), b"png").unwrap();
    request(&root, json!({"command":"assign_work","id":"frost","role":"art-director","task":"Frost study","requirements":["nice-frost"]}), true);
    let submitted = request(&root, json!({"command":"submit_work","id":"frost","summary":"Study","evidence":["design/frost.md (findings)","design/frost.png","design/missing.png"]}), true);
    assert_eq!(submitted["result"]["linked_automatically"].as_array().unwrap().len(), 2);
    let reviewed = request(&root, json!({"command":"review_work","id":"frost","by":"creative-director","ruling":"accept"}), true);
    assert_eq!(reviewed["result"]["documents_reviewed"][0]["status"], "approved");
    assert_eq!(reviewed["result"]["documents_reviewed"][0]["auto_approved"], true);

    request(&root, json!({"command":"link_document","document":{"id":"look","title":"Look","owner":"art-director","kind":"file","location":"design/look.md","covers":["core-look"]}}), true);
    let look = request(&root, json!({"command":"review_document","id":"look","by":"creative-director","ruling":"accept"}), true);
    assert_eq!(look["result"]["status"], "reviewed");
    request(&root, json!({"command":"approve_document","id":"look","ruling":"reject","notes":"Too bright."}), true);
    let lesson = request(&root, json!({"command":"propose_lesson","by":"art-director","lesson":{"id":"darker","guidance":"Keep dead areas below the canon light level.","why":"Too bright.","kind":"check","role":"art-director","source":"document:look"}}), true);
    assert_eq!(lesson["result"]["status"], "proposed");
    let team = request(&root, json!({"command":"inspect","role":"art-director"}), true);
    assert_eq!(team["result"]["lessons"][0]["status"], "accepted");

    let digest = request(&root, json!({"command":"digest"}), true);
    assert_eq!(digest["result"]["approved_without_you"].as_array().unwrap().len(), 1);
    assert_eq!(digest["result"]["requirements_accepted_by_owners"][0]["id"], "nice-frost");
    assert_eq!(digest["result"]["lessons_accepted_automatically"][0]["id"], "darker");

    for target in ["a", "b", "c"] {
        request(&root, json!({"command":"waive","rule":"phase.anticipate","target":format!("topic:{target}"),"by":"creative-director","reason":"Not needed"}), true);
    }
    assert!(all_gap_rules(&root).contains(&"process.prune@rule:phase.anticipate".to_owned()));
}

#[test]
fn playbooks_distil_lessons_and_go_stale_when_lessons_change() {
    let root = fresh_project("playbooks");
    build_team(&root);
    let lesson = |id: &str, guidance: &str| json!({"command":"propose_lesson","by":"art-director","lesson":{"id":id,"guidance":guidance,"why":"A long story about why this matters, which briefs should not carry.","kind":"do","role":"art-director","method":"image-gen","portable":true}});
    request(&root, json!([lesson("one", "First rule."), lesson("two", "Second rule."), lesson("three", "Third rule.")]), true);
    for id in ["one", "two", "three"] {
        request(&root, json!({"command":"decide_lesson","id":id,"by":"creative-director","ruling":"accept"}), true);
    }
    assert!(all_gap_rules(&root).contains(&"playbook.missing@playbook:art-director/image-gen".to_owned()));

    request(&root, json!({"command":"assign_work","id":"mood","role":"art-director","task":"Mood","method":"image-gen"}), true);
    let fallback = request(&root, json!({"command":"brief","work":"mood"}), true);
    let text = fallback["result"]["brief"].as_str().unwrap();
    assert!(text.contains("## Playbook") && text.contains("- Third rule.") && text.contains("A long story") == false, "{text}");

    let too_long = "x".repeat(300);
    request(&root, json!({"command":"write_playbook","by":"art-director","role":"art-director","method":"image-gen","lines":[too_long],"lessons":["one"]}), false);
    let written = request(&root, json!({"command":"write_playbook","by":"art-director","role":"art-director","method":"image-gen","lines":["Merged first and second rules.","Third rule, shortened."],"lessons":["one","two","three"]}), true);
    assert_eq!(written["result"]["status"], "accepted");
    let brief = request(&root, json!({"command":"brief","work":"mood"}), true);
    let text = brief["result"]["brief"].as_str().unwrap();
    assert!(text.contains("- Merged first and second rules.") && text.contains("- First rule.") == false, "{text}");
    assert!(all_gap_rules(&root).iter().all(|rule| rule.starts_with("playbook.") == false));

    request(&root, json!({"command":"retire_lesson","id":"two","by":"creative-director","reason":"No longer true"}), true);
    assert!(all_gap_rules(&root).contains(&"playbook.stale@playbook:art-director/image-gen".to_owned()));

    request(&root, json!({"command":"set_project","ceremony":"strict"}), true);
    let proposed = request(&root, json!({"command":"write_playbook","by":"art-director","role":"art-director","method":"image-gen","lines":["Merged rule."],"lessons":["one","three"]}), true);
    assert_eq!(proposed["result"]["status"], "proposed");
    request(&root, json!({"command":"decide_playbook","role":"art-director","method":"image-gen","by":"art-director","ruling":"accept"}), false);
    request(&root, json!({"command":"decide_playbook","role":"art-director","method":"image-gen","by":"creative-director","ruling":"accept"}), true);

    let exported = request(&root, json!({"command":"export_team","name":"art-team","path":"art-team.json"}), true);
    assert_eq!(exported["ok"], true);
    let package: Value = serde_json::from_str(&fs::read_to_string(root.join("art-team.json")).unwrap()).unwrap();
    assert_eq!(package["playbooks"][0]["lines"][0], "Merged rule.");
}

#[test]
fn blocked_work_cannot_be_submitted_or_accepted() {
    let root = fresh_project("readiness-dependency");
    build_team(&root);
    request(&root, json!([
        {"command":"create_goal","id":"release","kind":"custom","statement":"Prepare a release","by":"creative-director"},
        {"command":"assign_work","id":"draft","role":"art-director","task":"Make the draft","goal":"release"},
        {"command":"assign_work","id":"package","role":"tech-lead","task":"Package the draft","goal":"release","depends_on":["draft"]},
    ]), true);

    let submit = json!({"command":"submit_work","id":"package","summary":"Ready","evidence":["Package report"]});
    let blocked = request(&root, submit.clone(), false);
    assert!(blocked["error"].as_str().unwrap().contains("waits for work draft"));
    assert!(all_gap_rules(&root).contains(&"work.blocked@work:package".to_owned()));

    let saved = atk_agents::session_dir(&root, "knell").unwrap().join("document.json");
    let mut legacy: Value = serde_json::from_slice(&fs::read(&saved).unwrap()).unwrap();
    let package = legacy["work"].as_array_mut().unwrap().iter_mut().find(|item| item["id"] == "package").unwrap();
    package["status"] = json!("submitted");
    package["evidence"] = json!(["Legacy package report"]);
    fs::write(saved, serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();

    let accept = json!({"command":"review_work","id":"package","by":"creative-director","ruling":"accept"});
    let blocked = request(&root, accept.clone(), false);
    assert!(blocked["error"].as_str().unwrap().contains("waits for work draft"));
    assert!(all_gap_rules(&root).contains(&"work.blocked@work:package".to_owned()));
    request(&root, json!({"command":"review_work","id":"package","by":"creative-director","ruling":"reject","notes":"Wait for the draft"}), true);

    request(&root, json!([
        {"command":"submit_work","id":"draft","summary":"Ready","evidence":["Draft report"]},
        {"command":"review_work","id":"draft","by":"creative-director","ruling":"accept"},
        submit,
        accept,
    ]), true);
    assert!(all_gap_rules(&root).contains(&"goal.complete@goal:release".to_owned()));
    request(&root, json!({"command":"close_goal","id":"release","by":"creative-director"}), true);
}

#[test]
fn named_goal_requires_each_deliverable_or_waiver() {
    let root = fresh_project("readiness-named");
    build_team(&root);
    request(&root, json!([
        {"command":"create_goal","id":"world","kind":"world-concept","statement":"Design the world","by":"creative-director"},
        {"command":"assign_work","id":"facts","role":"narrative-director","task":"Record the canon","goal":"world","deliverable":"canon-facts"},
        {"command":"submit_work","id":"facts","summary":"Ready","evidence":["Canon report"]},
        {"command":"review_work","id":"facts","by":"creative-director","ruling":"accept"},
    ]), true);

    let close = json!({"command":"close_goal","id":"world","by":"creative-director"});
    let blocked = request(&root, close.clone(), false);
    assert!(blocked["error"].as_str().unwrap().contains("required deliverable 'palette' is unassigned"));
    assert!(all_gap_rules(&root).contains(&"goal.plan@goal:world/palette".to_owned()));

    let kind = atk_agents::template("game").unwrap().goal_kind("world-concept").unwrap();
    let waivers: Vec<_> = kind.deliverables.iter().filter(|deliverable| deliverable.id != "canon-facts").map(|deliverable| {
        json!({"command":"waive","rule":"goal.plan","target":format!("goal:world/{}", deliverable.id),"by":"creative-director","reason":"This fixture only checks canon"})
    }).collect();
    request(&root, json!(waivers), true);
    assert!(all_gap_rules(&root).contains(&"goal.complete@goal:world".to_owned()));
    request(&root, close, true);
}

#[test]
fn closure_checks_current_verification_and_goal_design_approval() {
    let root = fresh_project("readiness-closure");
    build_team(&root);
    fs::write(root.join("design.md"), "# Goal design").unwrap();
    request(&root, json!([
        {"command":"propose_requirements","by":"art-director","requirements":[{"id":"shape","statement":"Retain the round silhouette.","owner":"art-director","pillar":"hand-made","priority":"must","acceptance":["Compare the outline with the reference."]}]},
        {"command":"decide_requirement","id":"shape","by":"creative-director","ruling":"accept"},
        {"command":"create_goal","id":"model","kind":"custom","statement":"Deliver the model","by":"creative-director"},
        {"command":"assign_work","id":"form","role":"art-director","task":"Build the model","goal":"model","requirements":["shape"]},
        {"command":"link_document","document":{"id":"design","title":"Goal design","owner":"art-director","kind":"file","location":"design.md","covers":["shape"],"work":"form"}},
        {"command":"link_document","document":{"id":"background","title":"Unrelated draft","owner":"art-director","kind":"url","location":"https://example.invalid/ideas","covers":["shape"]}},
        {"command":"submit_work","id":"form","summary":"Ready","evidence":["Design report"]},
        {"command":"review_work","id":"form","by":"creative-director","ruling":"accept"},
    ]), true);

    let close = json!({"command":"close_goal","id":"model","by":"creative-director"});
    let blocked = request(&root, close.clone(), false);
    let error = blocked["error"].as_str().unwrap();
    assert!(error.contains("requirement 'shape' needs an independent passing verification"), "{error}");
    assert!(error.contains("design 'design' needs current approval"), "{error}");
    assert!(error.contains("background") == false, "{error}");
    let query = json!({"command":"goal_readiness","goal":"model"});
    let readiness = request(&root, query.clone(), true);
    assert_eq!(readiness["result"]["close_blockers"], json!([
        {"kind":"verification","requirement":"shape","message":"requirement 'shape' needs an independent passing verification for this goal"},
        {"kind":"approval","document":"design","message":"design 'design' needs current approval"},
    ]));
    let rules = all_gap_rules(&root);
    assert!(rules.contains(&"goal.blocked@goal:model".to_owned()));
    assert!(rules.contains(&"goal.complete@goal:model".to_owned()) == false);

    request(&root, json!([
        {"command":"verify","requirement":"shape","by":"qa-lead","verdict":"pass","evidence":["Outline measurement"],"work":"form"},
        {"command":"approve_document","id":"design","ruling":"accept","notes":"Test product-owner approval"},
    ]), true);
    assert!(all_gap_rules(&root).contains(&"goal.complete@goal:model".to_owned()));
    fs::write(root.join("design.md"), "# Changed after approval").unwrap();
    let stale = request(&root, close.clone(), false);
    assert!(stale["error"].as_str().unwrap().contains("design 'design' needs current approval"));
    let readiness = request(&root, query.clone(), true);
    assert_eq!(readiness["result"]["close_blockers"][0]["document"], "design");
    assert!(all_gap_rules(&root).contains(&"document.stale@document:design".to_owned()));

    request(&root, json!([
        {"command":"review_document","id":"design","by":"qa-lead","ruling":"accept"},
        {"command":"approve_document","id":"design","ruling":"accept","notes":"Test approval of revision"},
        close,
    ]), true);
    let readiness = request(&root, query, true);
    assert_eq!(readiness["result"]["status"], "closed");
    assert_eq!(readiness["result"]["close_blockers"], json!([]));
    let goal = request(&root, json!({"command":"inspect","goal":"model"}), true);
    assert_eq!(goal["result"]["goal"]["status"], "closed");
}

#[test]
fn rejecting_a_verified_submission_requires_a_fresh_verdict() {
    let root = fresh_project("readiness-rework-verification");
    build_team(&root);
    request(&root, json!([
        {"command":"propose_requirements","by":"art-director","requirements":[{"id":"shape","statement":"Retain the round silhouette.","owner":"art-director","pillar":"hand-made","priority":"must","acceptance":["Compare the outline with the reference."]}]},
        {"command":"decide_requirement","id":"shape","by":"creative-director","ruling":"accept"},
        {"command":"create_goal","id":"model","kind":"custom","statement":"Deliver the model","by":"creative-director"},
        {"command":"assign_work","id":"form","role":"art-director","task":"Build the model","goal":"model","requirements":["shape"]},
    ]), true);

    let verification = json!({"command":"verify","requirement":"shape","by":"qa-lead","verdict":"pass","evidence":["Outline measurement"],"work":"form"});
    let early = request(&root, verification.clone(), false);
    assert!(early["error"].as_str().unwrap().contains("must be submitted"));
    let submit = json!({"command":"submit_work","id":"form","summary":"Ready","evidence":["Design report"]});
    request(&root, json!([
        submit.clone(),
        verification.clone(),
        {"command":"review_work","id":"form","by":"creative-director","ruling":"reject","notes":"Redo the outline"},
        submit,
        {"command":"review_work","id":"form","by":"creative-director","ruling":"accept"},
    ]), true);

    let close = json!({"command":"close_goal","id":"model","by":"creative-director"});
    let unverified = request(&root, close.clone(), false);
    assert!(unverified["error"].as_str().unwrap().contains("requirement 'shape' needs an independent passing verification"));
    request(&root, json!([verification, close]), true);
}
