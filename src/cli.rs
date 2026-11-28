mod build_identity;
#[allow(dead_code)]
mod mcp;

use atk_agents::{DEFAULT_TEMPLATE, Document, DocumentInput, LessonInput, TeamPackage, WorkInput, recipe, recipe_methods, RequirementInput, RequirementPatch, Result, Role, Ruling, Verdict, Verification, brief, execution_brief, gap_summary, gaps, render_claude_agent, render_codex_agent, rule_catalog, session_dir, template};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AgentTarget {
    Claude,
    Codex,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum BriefFormat {
    Execution,
}

macro_rules! define_commands {
    ($($variant:ident $( { $($(#[$attribute:meta])* $field:ident: $kind:ty),* $(,)? } )?),* $(,)?) => {
        #[derive(Deserialize)]
        #[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
        enum Command {
            $($variant $( { $($(#[$attribute])* $field: $kind),* } )?),*
        }

        fn command_names() -> Vec<String> {
            vec![$(command_name(stringify!($variant))),*]
        }

        fn command_catalog() -> Value {
            let mut commands = serde_json::Map::new();
            $(
                #[allow(unused_mut)]
                let mut properties = serde_json::Map::new();
                #[allow(unused_mut)]
                let mut required = Vec::<&str>::new();
                $($(
                    describe_field(&mut properties, &mut required, stringify!($field), stringify!($kind));
                )*)?
                let name = command_name(stringify!($variant));
                commands.insert(name, json!({"type":"object","properties":properties,"required":required}));
            )*
            Value::Object(commands)
        }
    };
}

fn command_name(variant: &str) -> String {
    let mut name = String::new();
    for (index, letter) in variant.chars().enumerate() {
        if index > 0 && letter.is_ascii_uppercase() {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

fn describe_field(properties: &mut serde_json::Map<String, Value>, required: &mut Vec<&'static str>, name: &'static str, kind: &str) {
    let optional = kind.strip_prefix("Option<").and_then(|kind| kind.strip_suffix('>'));
    let schema = match optional.unwrap_or(kind) {
        "String" => json!({"type":"string"}),
        "bool" => json!({"type":"boolean"}),
        "Vec<String>" => json!({"type":"array","items":{"type":"string"}}),
        "Ruling" => json!({"type":"string","enum":["accept","reject"]}),
        "Verdict" => json!({"type":"string","enum":["pass","fail"]}),
        "AgentTarget" => json!({"type":"string","enum":["claude","codex"]}),
        "BriefFormat" => json!({"type":"string","enum":["execution"],"description":"With work set, return the execution brief with task context and guidance. Omit format for the full brief."}),
        "Role" => json!({"type":"object","description":"Complete role: id, title, mission, reports_to, domains, review_focus, tools, and optional claude and codex agent settings.","required":["id","title"]}),
        "Vec<RequirementInput>" => json!({"type":"array","minItems":1,"items":{"type":"object","description":"id, statement, owner, pillar, parent, priority (must|should|could|wont), topics, acceptance ([{text, method: measure|inspect|judge}] or strings), depends_on, conflicts_with, rationale, origin (authored|derived|refined|discovered|anticipated).","required":["id","statement","owner"]}}),
        "LessonInput" => json!({"type":"object","description":"id, guidance (one imperative sentence), why, kind (do|avoid|check), role (optional: the role it applies to), method (optional: image-gen|atk-vector|atk-audio|atk-mesh|document), portable (true when it is craft knowledge worth taking to another project), source (optional: what taught it, such as document:world-sound or work:world-mood).","required":["id","guidance","why","kind"]}),
        "DocumentInput" => json!({"type":"object","description":"id, title, owner (role), kind (file|url|atk_audio|atk_mesh|atk_ui|atk_vector|other), purpose (design, the default, goes through review and product owner approval; reference marks inspiration, sketches, test sheets or source files that never need approval), location (project-relative path for files, a URL, or a tool session such as atk-ui:hud), covers (requirement IDs), work (the work item that produced it, so it shows on that work item), summary, preview (optional project-relative image shown in the viewer, such as an export of a tool session).","required":["id","title","owner","kind","location"]}),
        "RequirementPatch" => json!({"type":"object","description":"Any of statement, owner, pillar, parent, priority, topics, acceptance, depends_on, conflicts_with, rationale. An empty pillar or parent clears it."}),
        _ => json!({}),
    };
    properties.insert(name.into(), schema);
    if optional.is_none() {
        required.push(name);
    }
}

define_commands! {
    CreateTeam {
        name: String,
        package: Option<String>,
        summary: Option<String>,
    },
    ProposeLesson {
        by: String,
        lesson: LessonInput,
    },
    DecideLesson {
        id: String,
        by: String,
        ruling: Ruling,
        note: Option<String>,
    },
    RetireLesson {
        id: String,
        by: String,
        reason: String,
    },
    WritePlaybook {
        by: String,
        role: String,
        method: Option<String>,
        lines: Vec<String>,
        lessons: Vec<String>,
    },
    DecidePlaybook {
        role: String,
        method: Option<String>,
        by: String,
        ruling: Ruling,
        note: Option<String>,
    },
    ExportTeam {
        name: String,
        path: String,
        description: Option<String>,
    },
    SetProject {
        name: Option<String>,
        summary: Option<String>,
        phase: Option<String>,
        ceremony: Option<String>,
    },
    Digest {
        goal: Option<String>,
    },
    SetPillar {
        id: String,
        statement: String,
    },
    RemovePillar {
        id: String,
    },
    SetRole {
        role: Role,
    },
    RemoveRole {
        id: String,
    },
    ProposeRequirements {
        by: String,
        requirements: Vec<RequirementInput>,
    },
    UpdateRequirement {
        id: String,
        by: String,
        changes: RequirementPatch,
    },
    DecideRequirement {
        id: String,
        by: String,
        ruling: Ruling,
        note: Option<String>,
    },
    Decide {
        id: String,
        by: String,
        statement: String,
        resolves: Vec<String>,
        reject: Option<Vec<String>>,
    },
    CreateGoal {
        id: String,
        kind: String,
        statement: String,
        by: String,
    },
    CloseGoal {
        id: String,
        by: String,
        note: Option<String>,
    },
    AssignWork {
        id: String,
        role: String,
        task: String,
        requirements: Option<Vec<String>>,
        goal: Option<String>,
        deliverable: Option<String>,
        method: Option<String>,
        depends_on: Option<Vec<String>>,
    },
    Schedule {
        goal: Option<String>,
    },
    LogWork {
        id: String,
        note: String,
    },
    SubmitWork {
        id: String,
        summary: String,
        evidence: Vec<String>,
    },
    ReviewWork {
        id: String,
        by: String,
        ruling: Ruling,
        notes: Option<String>,
    },
    Verify {
        requirement: String,
        by: String,
        verdict: Verdict,
        evidence: Option<Vec<String>>,
        notes: Option<String>,
        work: Option<String>,
    },
    Waive {
        rule: String,
        target: String,
        by: String,
        reason: String,
    },
    Unwaive {
        rule: String,
        target: String,
    },
    LinkDocument {
        document: DocumentInput,
    },
    UnlinkDocument {
        id: String,
    },
    ReviewDocument {
        id: String,
        by: String,
        ruling: Ruling,
        notes: Option<String>,
    },
    ApproveDocument {
        id: String,
        ruling: Ruling,
        notes: Option<String>,
    },
    ExportAgents {
        overwrite: Option<bool>,
    },
    Status {
        role: Option<String>,
    },
    Inspect {
        requirement: Option<String>,
        work: Option<String>,
        document: Option<String>,
        role: Option<String>,
        goal: Option<String>,
    },
    Brief {
        role: Option<String>,
        work: Option<String>,
        task: Option<String>,
        requirements: Option<Vec<String>>,
        format: Option<BriefFormat>,
    },
    RenderAgent {
        role: String,
        target: AgentTarget,
    },
    Rules,
    Help {
        topic: Option<String>,
    },
}

impl Command {
    fn edits(&self) -> bool {
        let reading = matches!(self, Command::Status { .. } | Command::Schedule { .. } | Command::Digest { .. } | Command::Inspect { .. } | Command::Brief { .. } | Command::RenderAgent { .. } | Command::Rules | Command::Help { .. });
        reading == false
    }
}

// ---------------------------------------------------------------- Entry point

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let flag = arguments.next();
    let version = flag.is_some_and(|flag| flag == "--version" || flag == "-V") && arguments.next().is_none();
    if version {
        return match build_identity::print_version() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                println!("{}", json!({"ok":false,"error":error.to_string()}));
                ExitCode::FAILURE
            }
        };
    }

    let mcp_mode = env::args().any(|argument| argument == "--mcp");
    match run() {
        Ok(reply) => {
            if env::args().any(|argument| argument == "--commands") {
                println!("{reply}");
            } else if mcp_mode == false {
                println!("{}", envelope(reply));
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            let reply = json!({"ok":false,"error":error.to_string()});
            if mcp_mode == true {
                eprintln!("{reply}");
            } else {
                println!("{reply}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Value> {
    let mut project = PathBuf::from(".");
    let mut session = String::from("default");
    let mut input = None;
    let mut mcp_mode = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--mcp" {
            mcp_mode = true;
            continue;
        }

        if arg == "--commands" {
            return Ok(json!({"tools":mcp_catalog()}));
        }

        if arg == "--help" || arg == "-h" {
            return Ok(json!("atk-agents-cli [--project DIR] [--session ID] [--file FILE | --command JSON]; accepts JSON commands or arrays via stdin. Use --mcp for stdio MCP or --commands for machine-readable help. Use --version or -V for build identity."));
        }

        let value = args.next().ok_or("Missing option value")?;
        match arg.as_str() {
            "--project" => project = value.into(),
            "--session" => session = value,
            "--command" if input.is_none() => input = Some(value),
            "--file" if input.is_none() => input = Some(fs::read_to_string(value)?),
            _ => return Err(format!("Unknown or repeated option {arg}").into()),
        }
    }

    if mcp_mode == true {
        project = fs::canonicalize(&project)?;
        env::set_current_dir(&project)?;
        let catalog = mcp_catalog();
        mcp::serve("atk-agents", &catalog, true, |name, arguments| {
            if name == "batch" {
                mcp::batch_commands(arguments)?;
            }
            mcp_execute(&project, &session, name, arguments).map(envelope)
        })?;
        return Ok(Value::Null);
    }

    let source = match input {
        Some(source) => source,
        None => {
            let mut source = String::new();
            io::stdin().read_to_string(&mut source)?;
            source
        }
    };
    let request: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
    Ok(mcp::call_local(request, "batch", |name, arguments| mcp_execute(&project, &session, name, arguments))?)
}

fn envelope(reply: Value) -> Value {
    let Value::Object(fields) = reply else {
        return json!({"ok":true,"result":reply});
    };

    if fields.contains_key("result") == false {
        return json!({"ok":true,"result":fields});
    }

    let mut wrapped = serde_json::Map::new();
    wrapped.insert("ok".into(), json!(true));
    wrapped.extend(fields);
    Value::Object(wrapped)
}

fn mcp_execute(project: &Path, session: &str, name: &str, arguments: &Value) -> std::result::Result<Value, String> {
    let request = if name == "batch" {
        arguments.get("commands").filter(|value| value.is_array()).cloned().ok_or("Expected commands array")?
    } else {
        mcp::native_command(name, arguments)?
    };
    execute_request(project, session, request).map_err(|error| error.to_string())
}

fn mcp_catalog() -> Vec<Value> {
    let definitions = command_catalog();
    let mut tools: Vec<_> = definitions.as_object().unwrap().iter().map(|(name, schema)| mcp::tool(name, schema.clone())).collect();
    tools.push(mcp::batch_tool("batch"));
    tools
}

// ---------------------------------------------------------------- Execution

fn execute_request(project: &Path, session: &str, request: Value) -> Result<Value> {
    let batch = request.is_array();
    let commands: Vec<Command> = if batch { serde_json::from_value(request)? } else { vec![serde_json::from_value(request)?] };

    let status_only = matches!(commands.as_slice(), [Command::Status { .. }]);
    let dir = session_dir(project, session)?;
    let editing = commands.iter().any(Command::edits);
    let _lock = if editing { Some(Document::lock_session(&dir)?) } else { None };
    let mut document = if dir.join("document.json").try_exists()? { Some(Document::load(&dir)?) } else { None };

    let mut replies = Vec::new();
    let mut exports = Vec::new();
    let mut actor = None;
    for command in commands {
        actor = command_actor(&command, document.as_ref()).or(actor);
        replies.push(apply(project, session, &mut document, command, &mut exports)?);
    }

    for plan in &exports {
        plan.apply(project)?;
    }

    if let (true, Some(document)) = (editing, document.as_mut()) {
        document.save(&dir)?;
    }

    let result = if batch { json!(replies) } else { replies.remove(0) };
    if status_only == true {
        return Ok(json!({"result":result}));
    }

    let Some(document) = &document else {
        return Ok(json!({"result":result,"gaps":missing_team_gaps(session)}));
    };
    let found = gaps(document, project);
    Ok(json!({"result":result,"revision":document.revision,"gaps":gap_summary(&found, actor.as_deref(), editing)}))
}

fn command_actor(command: &Command, document: Option<&Document>) -> Option<String> {
    let work_role = |id: &str| document.and_then(|team| team.work.iter().find(|item| item.id == id)).map(|item| item.role.clone());
    match command {
        Command::ProposeRequirements { by, .. } | Command::UpdateRequirement { by, .. } | Command::DecideRequirement { by, .. } | Command::Decide { by, .. } => Some(by.clone()),
        Command::ReviewWork { by, .. } | Command::Verify { by, .. } | Command::Waive { by, .. } | Command::ReviewDocument { by, .. } => Some(by.clone()),
        Command::CreateGoal { by, .. } | Command::CloseGoal { by, .. } => Some(by.clone()),
        Command::AssignWork { role, .. } => Some(role.clone()),
        Command::LogWork { id, .. } | Command::SubmitWork { id, .. } => work_role(id),
        Command::LinkDocument { document: input } => Some(input.owner.clone()),
        Command::ProposeLesson { by, .. } | Command::DecideLesson { by, .. } | Command::RetireLesson { by, .. } => Some(by.clone()),
        Command::WritePlaybook { by, .. } | Command::DecidePlaybook { by, .. } => Some(by.clone()),
        Command::ApproveDocument { .. } => Some(atk_agents::PRODUCT_OWNER.to_owned()),
        _ => None,
    }
}

fn missing_team_gaps(session: &str) -> Value {
    let message = format!("Session '{session}' has no team. Check the project path and session ID. When starting a fresh team, use the user's brief to send create_team with a name and summary. Ask about material details that are still missing.");
    json!({"open":1,"blocking":1,"warnings":0,"next":[{"rule":"team.missing","target":"team","severity":"blocking","ask":"define","message":message,"submit":"create_team"}]})
}

fn apply(project: &Path, session: &str, slot: &mut Option<Document>, command: Command, exports: &mut Vec<atk_agents::ExportPlan>) -> Result<Value> {
    if let Command::CreateTeam { name, package, summary } = command {
        if slot.is_some() {
            return Err(format!("Session '{session}' already has a team. Use set_project to change it").into());
        }

        let created = match package {
            Some(path) => {
                let file = project.join(&path);
                let text = fs::read_to_string(&file).map_err(|error| format!("Cannot read package {}: {error}", file.display()))?;
                let parsed: TeamPackage = serde_json::from_str(&text)?;
                Document::from_package(name, summary.unwrap_or_default(), parsed)?
            }
            None => Document::new(name, DEFAULT_TEMPLATE.into(), summary.unwrap_or_default())?,
        };
        let reply = json!({"team":created.project.name,"template":created.project.template,"phase":created.project.phase});
        *slot = Some(created);
        return Ok(reply);
    }

    match &command {
        Command::Rules => return Ok(rules_reply(slot.as_ref())),
        Command::Help { topic } => return Ok(help_reply(topic.as_deref())),
        _ => {}
    }

    let Some(document) = slot.as_mut() else {
        if let Command::Status { .. } = command {
            return Ok(json!({"gaps":missing_team_gaps(session)["next"]}));
        }
        return Err(format!("Session '{session}' has no team. Send create_team first").into());
    };

    let reply = match command {
        Command::CreateTeam { .. } | Command::Rules | Command::Help { .. } => unreachable!(),
        Command::ProposeLesson { by, lesson } => {
            let id = lesson.id.clone();
            document.propose_lesson(&by, lesson)?;
            json!({"id":id,"status":"proposed","approver":document.lessons.iter().find(|lesson| lesson.id == id).and_then(|lesson| document.lesson_approver(lesson))})
        }
        Command::DecideLesson { id, by, ruling, note } => {
            let status = document.decide_lesson(&id, &by, ruling, note.unwrap_or_default())?;
            json!({"id":id,"status":status})
        }
        Command::RetireLesson { id, by, reason } => {
            document.retire_lesson(&id, &by, reason)?;
            json!({"id":id,"status":"retired"})
        }
        Command::WritePlaybook { by, role, method, lines, lessons } => {
            let status = document.write_playbook(&by, &role, method.clone(), lines, lessons)?;
            json!({"role":role,"method":method,"status":status})
        }
        Command::DecidePlaybook { role, method, by, ruling, note } => {
            document.decide_playbook(&role, method.as_deref(), &by, ruling, note.unwrap_or_default())?;
            json!({"role":role,"method":method})
        }
        Command::ExportTeam { name, path, description } => {
            let package = document.team_package(&name, description.unwrap_or_default())?;
            let file = project.join(&path);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&file, serde_json::to_vec_pretty(&package)?)?;
            json!({"path":file,"roles":package.roles.len(),"lessons":package.lessons.len(),"goal_kinds":package.template.goals.len()})
        }
        Command::SetProject { name, summary, phase, ceremony } => {
            if let Some(level) = ceremony {
                let parsed = match level.as_str() {
                    "light" => Some(atk_agents::Ceremony::Light),
                    "standard" => Some(atk_agents::Ceremony::Standard),
                    "strict" => Some(atk_agents::Ceremony::Strict),
                    "phase" => None,
                    other => return Err(format!("Unknown ceremony '{other}'. Use light, standard, strict, or phase to follow the phase default").into()),
                };
                document.set_ceremony(parsed);
            }
            document.set_project(name, summary, phase)?;
            json!({"project":document.project,"ceremony":atk_agents::ceremony_name(document.ceremony())})
        }
        Command::SetPillar { id, statement } => {
            document.set_pillar(id.clone(), statement)?;
            json!({"id":id})
        }
        Command::RemovePillar { id } => {
            document.remove_pillar(&id)?;
            json!({"id":id})
        }
        Command::SetRole { role } => {
            let id = role.id.clone();
            document.set_role(role)?;
            json!({"id":id})
        }
        Command::RemoveRole { id } => {
            document.remove_role(&id)?;
            json!({"id":id})
        }
        Command::ProposeRequirements { by, requirements } => {
            let ids = document.propose(&by, requirements)?;
            json!({"proposed":ids})
        }
        Command::UpdateRequirement { id, by, changes } => {
            document.update_requirement(&id, &by, changes)?;
            let status = document.requirement(&id)?.status;
            json!({"id":id,"status":status})
        }
        Command::DecideRequirement { id, by, ruling, note } => {
            document.rule_on(&id, &by, ruling, note.unwrap_or_default())?;
            json!({"id":id,"status":document.requirement(&id)?.status})
        }
        Command::Decide { id, by, statement, resolves, reject } => {
            document.decide(id.clone(), by, statement, resolves, reject.unwrap_or_default())?;
            json!({"id":id})
        }
        Command::CreateGoal { id, kind, statement, by } => {
            document.create_goal(id.clone(), kind.clone(), statement, by)?;
            let deliverables: Vec<_> = document.template().goal_kind(&kind).map(|found| found.deliverables.iter().map(|deliverable| json!({"id":deliverable.id,"title":deliverable.title,"owner":deliverable.owner,"contributors":deliverable.contributors,"method":deliverable.method})).collect()).unwrap_or_default();
            json!({"id":id,"kind":kind,"deliverables":deliverables})
        }
        Command::CloseGoal { id, by, note } => {
            document.close_goal_in_project(project, &id, &by, note.unwrap_or_default())?;
            json!({"id":id,"status":"closed"})
        }
        Command::AssignWork { id, role, task, requirements, goal, deliverable, method, depends_on } => {
            document.assign(WorkInput { id: id.clone(), role: role.clone(), task, requirements: requirements.unwrap_or_default(), goal, deliverable, method, depends_on: depends_on.unwrap_or_default() })?;
            let item = document.work.iter().find(|item| item.id == id).expect("assigned work");
            let text = brief(document, project, &role, None, &[], Some(item))?;
            json!({"id":id,"method":item.method,"brief":text})
        }
        Command::LogWork { id, note } => {
            document.log_work(&id, note)?;
            json!({"id":id,"entries":document.work.iter().find(|item| item.id == id).map(|item| item.log.len())})
        }
        Command::SubmitWork { id, summary, evidence } => {
            document.submit(&id, summary, evidence)?;
            let linked = document.auto_link_evidence(project, &id)?;
            json!({"id":id,"linked_automatically":linked})
        }
        Command::ReviewWork { id, by, ruling, notes } => {
            let reviewed = document.review(project, &id, &by, ruling, notes.unwrap_or_default())?;
            let documents: Vec<_> = reviewed.iter().filter_map(|other| document.design_document(other).ok()).map(|found| json!({"id":found.id,"status":found.status,"auto_approved":found.auto_approved})).collect();
            json!({"id":id,"documents_reviewed":documents})
        }
        Command::Verify { requirement, by, verdict, evidence, notes, work } => {
            let verification = Verification { by, verdict, evidence: evidence.unwrap_or_default(), notes: notes.unwrap_or_default(), work };
            document.verify(&requirement, verification)?;
            json!({"id":requirement,"status":document.requirement(&requirement)?.status})
        }
        Command::Waive { rule, target, by, reason } => {
            document.waive(rule.clone(), target.clone(), by, reason)?;
            json!({"rule":rule,"target":target})
        }
        Command::Unwaive { rule, target } => {
            document.unwaive(&rule, &target)?;
            json!({"rule":rule,"target":target})
        }
        Command::LinkDocument { document: input } => {
            let id = input.id.clone();
            let status = document.link_document(input)?;
            json!({"id":id,"status":status})
        }
        Command::UnlinkDocument { id } => {
            document.unlink_document(&id)?;
            json!({"id":id})
        }
        Command::ReviewDocument { id, by, ruling, notes } => {
            let status = document.review_document(project, &id, &by, ruling, notes.unwrap_or_default())?;
            let auto = document.design_document(&id).map(|found| found.auto_approved).unwrap_or(false);
            json!({"id":id,"status":status,"auto_approved":auto})
        }
        Command::ApproveDocument { id, ruling, notes } => {
            let status = document.approve_document(project, &id, ruling, notes.unwrap_or_default())?;
            json!({"id":id,"status":status})
        }
        Command::ExportAgents { overwrite } => {
            let plan = document.plan_export(project, session, overwrite.unwrap_or(false))?;
            let written: Vec<_> = plan.write.iter().map(|(path, _)| path.clone()).collect();
            let reply = json!({"written":written,"unchanged":plan.unchanged,"deleted":plan.delete,"kept_modified":plan.kept_modified});
            exports.push(plan);
            reply
        }
        Command::Status { role } => {
            let mut found = gaps(document, project);
            if let Some(role) = &role {
                found.retain(|gap| &gap.actor == role);
            }
            json!({"phase":document.project.phase,"gaps":found})
        }
        Command::Schedule { goal } => {
            let (waves, blocked) = document.schedule(goal.as_deref());
            let describe = |item: &atk_agents::WorkItem| json!({"id":item.id,"role":item.role,"task":item.task,"goal":item.goal,"deliverable":item.deliverable,"method":item.method,"status":item.status});
            let waves: Vec<_> = waves.iter().enumerate().map(|(position, wave)| json!({"wave":position + 1,"parallel":wave.len(),"work":wave.iter().map(|item| describe(item)).collect::<Vec<_>>()})).collect();
            let blocked: Vec<_> = blocked.iter().map(|item| json!({"id":item.id,"role":item.role,"blocked_by":document.blockers(item)})).collect();
            json!({"waves":waves,"blocked":blocked,"guidance":"Run every open item in wave 1 at the same time, one subagent per item, each acting as its role from brief with work set. Start the next wave once the earlier wave's work is accepted."})
        }
        Command::Digest { goal } => digest_reply(document, goal.as_deref()),
        Command::Inspect { requirement, work, document: linked, role, goal } => inspect_reply(document, requirement, work, linked, role, goal)?,
        Command::Brief { role, work, task, requirements, format } => {
            let item = match &work {
                Some(id) => Some(document.work.iter().find(|item| &item.id == id).ok_or_else(|| format!("Unknown work item '{id}'"))?),
                None => None,
            };
            let requirements = requirements.unwrap_or_default();
            let text = match format {
                Some(BriefFormat::Execution) => {
                    let item = item.ok_or("brief format 'execution' needs a work item")?;
                    execution_brief(document, project, item, &requirements)?
                }
                None => {
                    let role = role.or_else(|| item.map(|item| item.role.clone())).ok_or("brief needs a role or a work item")?;
                    brief(document, project, &role, task.as_deref(), &requirements, item)?
                }
            };
            json!({"brief":text})
        }
        Command::RenderAgent { role, target } => {
            let found = document.role(&role)?;
            let text = match target {
                AgentTarget::Claude => render_claude_agent(document, found),
                AgentTarget::Codex => render_codex_agent(document, found),
            };
            json!({"role":role,"text":text})
        }
    };
    Ok(reply)
}

fn digest_reply(team: &Document, goal: Option<&str>) -> Value {
    let in_goal = |work: Option<&str>| goal.is_none() || work.is_some_and(|id| team.work.iter().any(|item| item.id == id && item.goal.as_deref() == goal));
    let auto_documents: Vec<_> = team.documents.iter().filter(|document| document.auto_approved == true && in_goal(document.work.as_deref())).map(|document| json!({"id":document.id,"title":document.title,"owner":document.owner,"reviewed_by":document.reviews.last().map(|review| review.by.clone())})).collect();
    let auto_lessons: Vec<_> = team.lessons.iter().filter(|lesson| lesson.ruling_note.starts_with("Accepted automatically")).map(|lesson| json!({"id":lesson.id,"guidance":lesson.guidance,"role":lesson.role})).collect();
    let owner_accepted: Vec<_> = team.requirements.iter().filter(|requirement| requirement.ruling_note.starts_with("Accepted by its owner")).map(|requirement| json!({"id":requirement.id,"statement":requirement.statement,"owner":requirement.owner})).collect();
    let waiting = team.documents.iter().filter(|document| document.status == atk_agents::DocumentStatus::Reviewed && in_goal(document.work.as_deref())).count();
    let overhead = goal.map(|id| {
        let (process, outputs) = team.goal_overhead(id);
        json!({"process_steps":process,"outputs":outputs})
    });
    json!({"ceremony":atk_agents::ceremony_name(team.ceremony()),"waiting_for_you":waiting,"approved_without_you":auto_documents,"lessons_accepted_automatically":auto_lessons,"requirements_accepted_by_owners":owner_accepted,"overhead":overhead})
}

fn inspect_reply(team: &Document, requirement: Option<String>, work: Option<String>, linked: Option<String>, role: Option<String>, goal: Option<String>) -> Result<Value> {
    let documents_for = |filter: &dyn Fn(&atk_agents::DesignDocument) -> bool| team.documents.iter().filter(|document| filter(document)).map(|document| json!({"id":document.id,"title":document.title,"purpose":document.purpose,"status":document.status,"location":document.location})).collect::<Vec<_>>();
    if let Some(id) = requirement {
        let found = team.requirement(&id)?;
        let children: Vec<_> = team.requirements.iter().filter(|other| other.parent.as_deref() == Some(id.as_str())).map(|other| other.id.clone()).collect();
        let dependents: Vec<_> = team.requirements.iter().filter(|other| other.depends_on.contains(&id)).map(|other| other.id.clone()).collect();
        let work_items: Vec<_> = team.work.iter().filter(|item| item.requirements.contains(&id)).map(|item| json!({"id":item.id,"role":item.role,"status":item.status})).collect();
        return Ok(json!({"requirement":found,"refined_by":children,"needed_by":dependents,"documents":documents_for(&|document| document.covers.contains(&id)),"work":work_items}));
    }

    if let Some(id) = work {
        let item = team.work.iter().find(|item| item.id == id).ok_or_else(|| format!("Unknown work item '{id}'"))?;
        return Ok(json!({"work":item,"blocked_by":team.blockers(item),"documents":documents_for(&|document| document.work.as_deref() == Some(id.as_str()))}));
    }

    if let Some(id) = linked {
        return Ok(json!({"document":team.design_document(&id)?}));
    }

    if let Some(id) = role {
        let found = team.role(&id)?;
        let owned: Vec<_> = team.requirements.iter().filter(|other| other.owner == id).map(|other| json!({"id":other.id,"status":other.status})).collect();
        let work_items: Vec<_> = team.work.iter().filter(|item| item.role == id).map(|item| json!({"id":item.id,"task":item.task,"status":item.status})).collect();
        let lessons: Vec<_> = team.lessons.iter().filter(|lesson| lesson.role.as_deref().is_none_or(|target| target == id)).collect();
        let playbooks: Vec<_> = team.playbooks.iter().filter(|playbook| playbook.role == id).collect();
        return Ok(json!({"role":found,"requirements":owned,"work":work_items,"documents":documents_for(&|document| document.owner == id),"lessons":lessons,"playbooks":playbooks}));
    }

    if let Some(id) = goal {
        let found = team.goal(&id)?;
        let work_items: Vec<_> = team.work.iter().filter(|item| item.goal.as_deref() == Some(id.as_str())).map(|item| json!({"id":item.id,"role":item.role,"deliverable":item.deliverable,"status":item.status})).collect();
        let kind = team.template().goal_kind(&found.kind);
        return Ok(json!({"goal":found,"kind":kind,"work":work_items}));
    }
    Ok(serde_json::to_value(team)?)
}

fn rules_reply(document: Option<&Document>) -> Value {
    let effective_template = document.map(Document::template).or_else(|| template(DEFAULT_TEMPLATE));
    let recipes: serde_json::Map<String, Value> = recipe_methods().into_iter().filter_map(|method| recipe(method).map(|found| (method.to_owned(), json!(found)))).collect();
    json!({"rules":rule_catalog(),"template":effective_template,"recipes":recipes})
}

fn command_example(name: &str) -> Option<Value> {
    let example = match name {
        "create_goal" => json!({"command":"create_goal","id":"world","kind":"world-concept","statement":"Concept the world","by":"creative-director"}),
        "assign_work" => json!({"command":"assign_work","id":"world-palette","role":"art-director","task":"Fix the world palette","goal":"world","deliverable":"palette","requirements":["grounded-near-future"],"depends_on":[]}),
        "schedule" => json!({"command":"schedule","goal":"world"}),
        "brief" => json!({"command":"brief","work":"world-palette"}),
        "log_work" => json!({"command":"log_work","id":"world-palette","note":"Exported the first sheet; checking colour-blind readability next."}),
        "link_document" => json!({"command":"link_document","document":{"id":"world-palette","title":"World palette","owner":"art-director","kind":"file","purpose":"design","location":"design/concepts/world/palette.md","covers":["grounded-near-future"],"summary":"One sentence.","work":"world-palette","preview":"design/concepts/world/palette.png"}}),
        "propose_requirements" => json!({"command":"propose_requirements","by":"art-director","requirements":[{"id":"legible-labels","statement":"Labels are readable at their designed distance.","owner":"art-director","pillar":"readable-machines","parent":"component-language","priority":"should","origin":"discovered","rationale":"Found while drawing the palette.","acceptance":[{"text":"Labels read at 1 m in a 1080p capture","method":"inspect"}],"depends_on":[],"topics":[]}]}),
        "submit_work" => json!({"command":"submit_work","id":"world-palette","summary":"What was produced.","evidence":["design/concepts/world/palette.md (document world-palette)"]}),
        "review_work" => json!({"command":"review_work","id":"world-palette","by":"creative-director","ruling":"accept","notes":"Why."}),
        "review_document" => json!({"command":"review_document","id":"world-palette","by":"tech-lead","ruling":"accept","notes":"Why."}),
        "approve_document" => json!({"command":"approve_document","id":"world-palette","ruling":"accept","notes":"The product owner's own words."}),
        "decide_requirement" => json!({"command":"decide_requirement","id":"legible-labels","by":"art-director","ruling":"accept","note":"Why."}),
        "propose_lesson" => json!({"command":"propose_lesson","by":"art-director","lesson":{"id":"dead-scenes-no-lights","guidance":"In prompts for unpowered scenes, forbid lit windows, lamps and screens explicitly.","why":"Image generators add working lights by default, which contradicted the dead station.","kind":"avoid","role":"art-director","method":"image-gen","portable":true,"source":"work:world-mood"}}),
        "decide_lesson" => json!({"command":"decide_lesson","id":"dead-scenes-no-lights","by":"creative-director","ruling":"accept","note":"Why."}),
        "write_playbook" => json!({"command":"write_playbook","by":"art-director","role":"art-director","method":"image-gen","lines":["Forbid lights in unpowered scenes; name the only allowed sources.","Keep interiors sealed: airlock doors, small thick windows."],"lessons":["dead-scenes-no-lights","sealed-interiors"]}),
        "export_team" => json!({"command":"export_team","name":"game-dev-team","path":"team-package.json","description":"What this team is good at."}),
        "inspect" => json!({"command":"inspect","requirement":"grounded-near-future"}),
        "status" => json!({"command":"status","role":"art-director"}),
        "digest" => json!({"command":"digest","goal":"world"}),
        "set_project" => json!({"command":"set_project","ceremony":"light"}),
        _ => return None,
    };
    Some(example)
}

fn help_reply(topic: Option<&str>) -> Value {
    if let Some(name) = topic {
        let catalog = command_catalog();
        if let Some(schema) = catalog.get(name) {
            return json!({"command":name,"schema":schema,"example":command_example(name)});
        }
    }

    match topic {
        Some("command-api") => command_catalog(),
        Some("workflow") => json!([
            "Start with status in the project’s named session. For a fresh team, use the user’s brief to send create_team with a name and summary. Ask about material details that are still missing.",
            "Use the relevant gaps and project summary to derive pillars, roles and requirements. Follow the live ceremony and approver for requirement decisions.",
            "Resume a matching open work item with brief and work set. Use assign_work for new work and create_goal for requests with multiple deliverables. On custom goals, set goal on each work item and omit deliverable.",
            "Use the OS temporary directory for disposable validation. Submit work with evidence and link useful outputs. Review and verify through the accountable roles, then record decisions and follow-up work before closing the goal.",
            "Link design documents with link_document. A role other than the author reviews them with review_document. Only the user, as product owner, decides with approve_document.",
            "export_agents writes role agents and adds the team session and workflow to AGENTS.md and CLAUDE.md."
        ]),
        _ => json!({"commands":command_names(),"topics":["workflow","command-api","<any command name> for its fields and an example"]}),
    }
}
