use crate::{DesignDocument, Document, DocumentKind, DocumentPurpose, DocumentStatus, Method, Priority, Requirement, Result, Role, Status, WorkItem, WorkStatus, read_document_file, recipe};
use serde_json::{Map, Value};
use std::{fmt::Write, path::Path};

const CANON_LIMIT: usize = 6000;

pub fn content_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn role_description(document: &Document, role: &Role) -> String {
    let mission = role.mission.trim();
    let delegation = format!("Delegate {} work for {} to this agent.", role.title, document.project.name);
    if mission.is_empty() {
        return delegation;
    }
    format!("{mission} {delegation}")
}

// ---------------------------------------------------------------- Agent files

pub fn agent_files(document: &Document) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for role in &document.roles {
        files.push((format!(".claude/agents/{}.md", role.id), render_claude_agent(document, role)));
        files.push((format!(".codex/agents/{}.toml", role.id), render_codex_agent(document, role)));
    }
    files
}

pub fn render_claude_agent(document: &Document, role: &Role) -> String {
    let mut text = String::from("---\n");
    writeln!(text, "name: {}", role.id).unwrap();
    writeln!(text, "description: {}", Value::from(role_description(document, role))).unwrap();
    for (key, value) in &role.claude {
        if value.is_null() {
            continue;
        }
        writeln!(text, "{key}: {}", yaml_value(key, value)).unwrap();
    }

    text.push_str("---\n\n");
    text.push_str(&role_instructions(document, role));
    text
}

fn yaml_value(key: &str, value: &Value) -> String {
    let list_field = matches!(key, "tools" | "disallowedTools");
    if let (true, Some(items)) = (list_field, value.as_array()) {
        let names: Vec<_> = items.iter().filter_map(Value::as_str).collect();
        return Value::from(names.join(", ")).to_string();
    }
    value.to_string()
}

pub fn render_codex_agent(document: &Document, role: &Role) -> String {
    let mut text = String::new();
    writeln!(text, "name = {}", Value::from(role.id.as_str())).unwrap();
    writeln!(text, "description = {}", Value::from(role_description(document, role))).unwrap();
    for (key, value) in &role.codex {
        if value.is_null() {
            continue;
        }
        writeln!(text, "{} = {}", toml_key(key), toml_value(value)).unwrap();
    }

    let instructions = role_instructions(document, role);
    if instructions.contains("'''") {
        writeln!(text, "developer_instructions = {}", Value::from(instructions)).unwrap();
        return text;
    }
    writeln!(text, "developer_instructions = '''\n{instructions}'''").unwrap();
    text
}

fn toml_key(key: &str) -> String {
    let bare = key.is_empty() == false && key.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'));
    if bare == true {
        return key.to_owned();
    }
    Value::from(key).to_string()
}

fn toml_value(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let parts: Vec<_> = items.iter().filter(|item| item.is_null() == false).map(toml_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(fields) => toml_table(fields),
        other => other.to_string(),
    }
}

fn toml_table(fields: &Map<String, Value>) -> String {
    let parts: Vec<_> = fields.iter().filter(|(_, value)| value.is_null() == false).map(|(key, value)| format!("{} = {}", toml_key(key), toml_value(value))).collect();
    format!("{{ {} }}", parts.join(", "))
}

fn role_instructions(document: &Document, role: &Role) -> String {
    let project = &document.project;
    let mut text = String::new();
    writeln!(text, "You are the {} for {}.\n", role.title, project.name).unwrap();
    if role.mission.trim().is_empty() == false {
        writeln!(text, "{}\n", role.mission.trim()).unwrap();
    }

    writeln!(text, "## Project\n").unwrap();
    if project.summary.trim().is_empty() == false {
        writeln!(text, "{}\n", project.summary.trim()).unwrap();
    }
    writeln!(text, "Current phase: {}.\n", project.phase).unwrap();

    if document.pillars.is_empty() == false {
        writeln!(text, "## Pillars\n").unwrap();
        for pillar in &document.pillars {
            writeln!(text, "- **{}**: {}", pillar.id, pillar.statement).unwrap();
        }
        text.push('\n');
    }

    let canon: Vec<_> = document.documents.iter().filter(|linked| linked.purpose == DocumentPurpose::Canon).collect();
    if canon.is_empty() == false {
        writeln!(text, "## Canon\n\nBinding facts. Read these before producing anything:\n").unwrap();
        for linked in canon {
            writeln!(text, "- **{}**: {}", linked.title, linked.location).unwrap();
        }
        text.push('\n');
    }

    writeln!(text, "## Requirements you own\n").unwrap();
    let owned: Vec<_> = document.requirements.iter().filter(|requirement| requirement.owner == role.id && Document::is_live(requirement)).collect();
    if owned.is_empty() {
        writeln!(text, "None yet. Derive requirements for your domains from the pillars.").unwrap();
    }
    for requirement in owned {
        writeln!(text, "- **{}** ({}, {}): {}", requirement.id, priority_name(requirement.priority), status_name(requirement.status), requirement.statement).unwrap();
    }
    text.push('\n');

    let documents: Vec<_> = document.documents.iter().filter(|linked| linked.owner == role.id).collect();
    if documents.is_empty() == false {
        writeln!(text, "## Design documents you own\n").unwrap();
        for linked in documents {
            write_document_line(&mut text, linked);
        }
        text.push('\n');
    }

    if role.domains.is_empty() == false {
        writeln!(text, "## Domains\n\n{}\n", role.domains.join(", ")).unwrap();
    }

    let general = document.playbook(&role.id, None).filter(|playbook| playbook.status == crate::PlaybookStatus::Accepted);
    let lines: Vec<String> = match general {
        Some(playbook) => playbook.lines.clone(),
        None => document.playbook_lessons(&role.id, None).iter().rev().take(FALLBACK_LESSONS).map(|lesson| lesson.guidance.clone()).collect(),
    };
    if lines.is_empty() == false {
        writeln!(text, "## Playbook\n\nYour role's general playbook. Each brief adds the playbook for its method.\n").unwrap();
        for line in lines {
            writeln!(text, "- {line}").unwrap();
        }
        text.push('\n');
    }

    if role.review_focus.is_empty() == false {
        writeln!(text, "## When you review work\n").unwrap();
        for question in &role.review_focus {
            writeln!(text, "- {question}").unwrap();
        }
        text.push('\n');
    }

    writeln!(text, "## Authority\n").unwrap();
    match &role.reports_to {
        Some(manager) => writeln!(text, "You report to `{manager}`. Escalate conflicts outside your domains to it.").unwrap(),
        None => writeln!(text, "You hold final authority and arbitrate conflicts between roles.").unwrap(),
    }
    let reports: Vec<_> = document.roles.iter().filter(|other| other.reports_to.as_deref() == Some(role.id.as_str())).map(|other| format!("`{}`", other.id)).collect();
    if reports.is_empty() == false {
        writeln!(text, "Your direct reports: {}.", reports.join(", ")).unwrap();
    }
    text.push('\n');

    if role.tools.is_empty() == false {
        writeln!(text, "## Tools\n\nUse these ATK tools for your work: {}.\n", role.tools.join(", ")).unwrap();
    }

    writeln!(text, "## Working through atk-agents\n").unwrap();
    writeln!(text, "- Read your open gaps with `{{\"command\":\"status\",\"role\":\"{}\"}}`.", role.id).unwrap();
    writeln!(text, "- Propose new or refined requirements with `propose_requirements` and `\"by\":\"{}\"`. You cannot rule on your own proposals.", role.id).unwrap();
    writeln!(text, "- Submit finished work with `submit_work`, citing evidence for every acceptance criterion.").unwrap();
    writeln!(text, "- When work reveals an unwritten need, propose it with `\"origin\":\"discovered\"`.").unwrap();
    writeln!(text, "- Never verify work you delivered.").unwrap();
    text
}

// ---------------------------------------------------------------- Briefs

pub fn brief(document: &Document, project: &Path, role_id: &str, task: Option<&str>, requirement_ids: &[String], work: Option<&WorkItem>) -> Result<String> {
    render_brief(document, project, role_id, task, requirement_ids, work, true)
}

pub fn execution_brief(document: &Document, project: &Path, item: &WorkItem, requirement_ids: &[String]) -> Result<String> {
    render_brief(document, project, &item.role, None, requirement_ids, Some(item), false)
}

fn render_brief(document: &Document, project: &Path, role_id: &str, task: Option<&str>, requirement_ids: &[String], work: Option<&WorkItem>, include_administration: bool) -> Result<String> {
    let role = document.role(work.map(|item| item.role.as_str()).unwrap_or(role_id))?;
    let task = work.map(|item| item.task.as_str()).or(task);
    let selected = work.map(|item| item.requirements.as_slice()).filter(|ids| ids.is_empty() == false).unwrap_or(requirement_ids);
    let requirements: Vec<&Requirement> = if selected.is_empty() {
        document.requirements.iter().filter(|requirement| requirement.owner == role.id && matches!(requirement.status, Status::Accepted | Status::Failed)).collect()
    } else {
        selected.iter().map(|id| document.requirement(id)).collect::<Result<_>>()?
    };
    let related = related_requirements(document, &requirements);
    let (dependencies, unplanned) = work.map(|item| document.dependencies(item)).unwrap_or_default();
    let predecessors: Vec<_> = dependencies.iter().copied().filter(|item| item.status == WorkStatus::Accepted).collect();

    let mut text = String::new();
    writeln!(text, "# Brief for the {}\n", role.title).unwrap();
    if let Some(task) = task {
        writeln!(text, "**Task:** {task}\n").unwrap();
    }
    writeln!(text, "**Project:** {} ({} phase)\n", document.project.name, document.project.phase).unwrap();
    if role.mission.trim().is_empty() == false {
        writeln!(text, "**Your mission:** {}\n", role.mission.trim()).unwrap();
    }

    if let Some(item) = work {
        write_goal(&mut text, document, item);
        if let Some(claim) = &item.claim {
            writeln!(text, "**Active worker:** `{}`\n", claim.worker).unwrap();
        }
        write_rework(&mut text, item);
        write_checkpoint(&mut text, item);
    }
    if let Some(item) = work {
        let evidence = document.evidence_blockers(project, item);
        if evidence.is_empty() == false {
            writeln!(text, "## Handoff evidence needs review\n").unwrap();
            for issue in evidence {
                writeln!(text, "- {}.", issue.message()).unwrap();
            }
            text.push('\n');
        }
    }

    write_handoffs(&mut text, document, &predecessors);
    write_waiting_on(&mut text, &dependencies, &unplanned);

    write_canon(&mut text, document, project);

    let pillar_ids: Vec<&str> = requirements.iter().chain(&related).filter_map(|requirement| requirement.pillar.as_deref()).collect();
    let pillars: Vec<_> = document.pillars.iter().filter(|pillar| pillar_ids.is_empty() || pillar_ids.contains(&pillar.id.as_str())).collect();
    if pillars.is_empty() == false {
        writeln!(text, "## Pillars to honour\n").unwrap();
        for pillar in pillars {
            writeln!(text, "- **{}**: {}", pillar.id, pillar.statement).unwrap();
        }
        text.push('\n');
    }

    writeln!(text, "## Requirements\n").unwrap();
    if requirements.is_empty() {
        writeln!(text, "No accepted requirements are in scope. Propose requirements before starting work.\n").unwrap();
    }
    for requirement in &requirements {
        write_requirement(&mut text, document, requirement);
    }

    write_related_requirements(&mut text, &related);

    let covering = |linked: &&DesignDocument| {
        if predecessors.iter().any(|item| linked.work.as_deref() == Some(item.id.as_str())) {
            return false;
        }
        let linked_to_work = work.is_some_and(|item| linked.work.as_deref() == Some(item.id.as_str()));
        let linked_to_requirements = requirements.iter().chain(&related).any(|requirement| linked.covers.contains(&requirement.id));
        linked_to_work || linked_to_requirements
    };
    let designs: Vec<_> = document.documents.iter().filter(|linked| linked.purpose == DocumentPurpose::Design).filter(covering).collect();
    if designs.is_empty() == false {
        writeln!(text, "## Design documents\n").unwrap();
        writeln!(text, "Approved documents are binding. Drafts and reviewed documents are not yet approved by the product owner.\n").unwrap();
        for linked in designs {
            write_document_line(&mut text, linked);
        }
        text.push('\n');
    }

    let references: Vec<_> = document.documents.iter().filter(|linked| linked.purpose == DocumentPurpose::Reference).filter(covering).collect();
    if references.is_empty() == false {
        writeln!(text, "## References\n\nInspiration and earlier exploration. Not binding.\n").unwrap();
        for linked in references {
            write_document_line(&mut text, linked);
        }
        text.push('\n');
    }
    writeln!(text, "Use `inspect` with a requirement, work, or document ID for additional context.\n").unwrap();

    if include_administration || role.domains.is_empty() == false || role.review_focus.is_empty() == false {
        writeln!(text, "## Your expertise\n").unwrap();
    }
    if role.domains.is_empty() == false {
        writeln!(text, "Domains: {}.\n", role.domains.join(", ")).unwrap();
    }
    if role.review_focus.is_empty() == false {
        writeln!(text, "Judge your own work by the questions your reviewers will ask:\n").unwrap();
        for question in &role.review_focus {
            writeln!(text, "- {question}").unwrap();
        }
        text.push('\n');
    }

    let method = work.and_then(|item| item.method.as_deref());
    write_lessons(&mut text, document, &role.id, method);
    match (method, role.tools.is_empty()) {
        (Some(method), true) => writeln!(text, "## Tools\n\nThis deliverable's method: {method}.\n").unwrap(),
        (Some(method), false) => writeln!(text, "## Tools\n\nThis deliverable's method: {method}. Tools your role usually uses: {}.\n", role.tools.join(", ")).unwrap(),
        (None, false) => writeln!(text, "## Tools\n\n{}\n", role.tools.join(", ")).unwrap(),
        (None, true) => {}
    }

    if let Some(item) = work {
        write_recipe(&mut text, item);
        if include_administration {
            write_commands(&mut text, item);
        }
    }

    writeln!(text, "## Done means\n").unwrap();
    writeln!(text, "- Every acceptance criterion above has evidence: a capture, render, measurement or file path.").unwrap();
    writeln!(text, "- A criterion this deliverable cannot meet yet, such as one needing in-engine captures, is named in the evidence as not yet met, never claimed.").unwrap();
    if include_administration == false {
        writeln!(text, "- Propose discovered requirements before expanding the assignment.\n").unwrap();
        writeln!(text, "Use `help` with a workflow command name as `topic` for its fields and example.").unwrap();
        return Ok(text);
    }

    if let Some(item) = work {
        writeln!(text, "- Progress is logged as you go with `log_work` and `\"id\":\"{}\"`: what you started, what you found, what you changed. The product owner follows it live.", item.id).unwrap();
        writeln!(text, "- Every document you link sets `\"work\":\"{}\"`, so it shows on this work item as soon as it exists.", item.id).unwrap();
        writeln!(text, "- Work is submitted with `submit_work` and `\"id\":\"{}\"`, listing that evidence and the IDs of the documents you linked.", item.id).unwrap();
    } else {
        writeln!(text, "- Work is submitted with `submit_work`, listing that evidence.").unwrap();
    }
    writeln!(text, "- Needs you discovered are proposed with `propose_requirements` and `\"origin\":\"discovered\"`, not silently built.").unwrap();
    Ok(text)
}

fn related_requirements<'a>(document: &'a Document, in_scope: &[&Requirement]) -> Vec<&'a Requirement> {
    document.requirements.iter().filter(|candidate| {
        let assigned = in_scope.iter().any(|requirement| requirement.id == candidate.id);
        let related = in_scope.iter().any(|requirement| {
            let parent = requirement.parent.as_deref() == Some(candidate.id.as_str());
            let dependency = requirement.depends_on.contains(&candidate.id);
            let conflict = requirement.conflicts_with.contains(&candidate.id) || candidate.conflicts_with.contains(&requirement.id);
            parent || dependency || conflict
        });
        assigned == false && related
    }).collect()
}

fn write_related_requirements(text: &mut String, related: &[&Requirement]) {
    if related.is_empty() {
        return;
    }

    writeln!(text, "## Related requirements\n").unwrap();
    for requirement in related {
        writeln!(text, "- `{}` ({}, {}): {}", requirement.id, requirement.owner, status_name(requirement.status), requirement.statement).unwrap();
    }
    text.push('\n');
}

fn write_rework(text: &mut String, item: &WorkItem) {
    let notes = item.review_notes.trim();
    if item.status != WorkStatus::Open || notes.is_empty() {
        return;
    }

    if let Some(reviewer) = &item.reviewed_by {
        writeln!(text, "## Review feedback\n\n`{reviewer}` requested changes to `{}`.\n\n{notes}\n", item.id).unwrap();
    }
}

fn write_handoffs(text: &mut String, document: &Document, predecessors: &[&WorkItem]) {
    if predecessors.is_empty() {
        return;
    }

    writeln!(text, "## Accepted predecessor handoffs\n").unwrap();
    for predecessor in predecessors {
        writeln!(text, "### `{}` ({})\n", predecessor.id, predecessor.role).unwrap();
        if predecessor.summary.trim().is_empty() == false {
            writeln!(text, "{}\n", predecessor.summary.trim()).unwrap();
        }
        if let Some(reviewer) = &predecessor.reviewed_by {
            writeln!(text, "Accepted by `{reviewer}`.").unwrap();
            if predecessor.review_notes.trim().is_empty() == false {
                writeln!(text, "{}", predecessor.review_notes.trim()).unwrap();
            }
            text.push('\n');
        }

        let linked_documents: Vec<_> = document.documents.iter().filter(|linked| linked.work.as_deref() == Some(predecessor.id.as_str()) && linked.purpose != DocumentPurpose::Canon).collect();
        for linked in &linked_documents {
            writeln!(text, "- **{}** ({}): {} (`{}`)", linked.title, document_status(linked), linked.location, linked.id).unwrap();
        }
        for file in &predecessor.evidence_files {
            writeln!(text, "- Version-bound evidence: {} (SHA-256 {})", file.path, file.sha256).unwrap();
        }
        for evidence in &predecessor.evidence {
            let already_listed = linked_documents.iter().any(|linked| {
                let suffix = format!(" ({})", linked.id);
                let path = evidence.strip_suffix(&suffix).unwrap_or(evidence).trim().trim_matches('`').replace('\\', "/");
                path == linked.location.replace('\\', "/")
            });
            if already_listed == false {
                writeln!(text, "- {evidence}").unwrap();
            }
        }
        text.push('\n');
    }
}

fn write_checkpoint(text: &mut String, item: &WorkItem) {
    if item.status != WorkStatus::Open {
        return;
    }

    let Some(checkpoint) = &item.checkpoint else { return };
    writeln!(text, "## Latest checkpoint\n").unwrap();
    writeln!(text, "**Progress:** {}\n", checkpoint.progress).unwrap();
    writeln!(text, "**Next action:** {}\n", checkpoint.next_action).unwrap();
    if let Some(blocker) = &checkpoint.blocker {
        writeln!(text, "**Blocker:** {blocker}\n").unwrap();
    }
    if let Some(context) = &checkpoint.context {
        writeln!(text, "**Context:** {context}\n").unwrap();
    }
}

fn write_waiting_on(text: &mut String, dependencies: &[&WorkItem], unplanned: &[String]) {
    let work: Vec<_> = dependencies.iter().filter(|item| item.status != WorkStatus::Accepted).collect();
    if work.is_empty() && unplanned.is_empty() {
        return;
    }

    writeln!(text, "## Waiting on\n").unwrap();
    for item in work {
        writeln!(text, "- Work `{}` needs acceptance.", item.id).unwrap();
    }
    for deliverable in unplanned {
        writeln!(text, "- Deliverable `{deliverable}` needs a work assignment.").unwrap();
    }
    text.push('\n');
}

const FALLBACK_LESSONS: usize = 6;

fn write_lessons(text: &mut String, document: &Document, role: &str, method: Option<&str>) {
    let mut scopes = vec![None];
    if method.is_some() {
        scopes.push(method);
    }

    let mut sections = Vec::new();
    let mut total = 0;
    for scope in scopes {
        let lessons = document.playbook_lessons(role, scope);
        total += lessons.len();
        let title = scope.map(|value| format!("When using {value}")).unwrap_or_else(|| "General".to_owned());
        let accepted = document.playbook(role, scope).filter(|playbook| playbook.status == crate::PlaybookStatus::Accepted);
        let lines: Vec<String> = match accepted {
            Some(playbook) => playbook.lines.clone(),
            None => lessons.iter().rev().take(FALLBACK_LESSONS).map(|lesson| lesson.guidance.clone()).collect(),
        };
        if lines.is_empty() == false {
            sections.push((title, lines));
        }
    }

    if sections.is_empty() {
        return;
    }

    writeln!(text, "## Playbook\n\nDistilled from {total} lessons the team has learned. Follow it. For the reasons behind any line, use `inspect` with `\"role\":\"{role}\"`.\n").unwrap();
    for (title, lines) in sections {
        writeln!(text, "**{title}**\n").unwrap();
        for line in lines {
            writeln!(text, "- {line}").unwrap();
        }
        text.push('\n');
    }
}

fn write_commands(text: &mut String, item: &WorkItem) {
    let (purpose, location) = if item.method.is_some() { ("design", "design/...") } else { ("reference", "path/to/output") };
    writeln!(text, "## Commands for this work\n\nExact shapes. Send `help` with a command name as `topic` for every field.\n").unwrap();
    writeln!(text, "```json").unwrap();
    let worker = item.claim.as_ref().map(|claim| format!(",\"worker\":{}", serde_json::json!(claim.worker))).unwrap_or_default();
    writeln!(text, "{{\"command\":\"log_work\",\"id\":\"{}\",\"note\":\"What you just did or found\"{worker}}}", item.id).unwrap();
    writeln!(text, "{{\"command\":\"link_document\",\"document\":{{\"id\":\"...\",\"title\":\"...\",\"owner\":\"{}\",\"kind\":\"file\",\"purpose\":\"{purpose}\",\"location\":\"{location}\",\"covers\":[\"...\"],\"summary\":\"...\",\"work\":\"{}\"}}}}", item.role, item.id).unwrap();
    writeln!(text, "{{\"command\":\"propose_requirements\",\"by\":\"{}\",\"requirements\":[{{\"id\":\"...\",\"statement\":\"...\",\"owner\":\"...\",\"pillar\":\"...\",\"priority\":\"should\",\"origin\":\"discovered\",\"rationale\":\"...\",\"acceptance\":[{{\"text\":\"...\",\"method\":\"inspect\"}}]}}]}}", item.role).unwrap();
    writeln!(text, "{{\"command\":\"submit_work\",\"id\":\"{}\",\"summary\":\"...\",\"evidence\":[\"path (document id)\"]{worker}}}", item.id).unwrap();
    writeln!(text, "```\n").unwrap();
}

fn write_goal(text: &mut String, document: &Document, item: &WorkItem) {
    let Some(goal_id) = &item.goal else {
        return;
    };

    let Ok(goal) = document.goal(goal_id) else {
        return;
    };
    writeln!(text, "## Goal\n\nThis deliverable is one part of a larger goal: {} (`{}`, led by `{}`).\n", goal.statement, goal.id, goal.by).unwrap();

    let Some(deliverable) = item.deliverable.as_deref().and_then(|id| document.deliverable(goal_id, id)) else {
        return;
    };
    writeln!(text, "## Your deliverable: {}\n\n{}\n", deliverable.title, deliverable.purpose).unwrap();
    if deliverable.done.is_empty() == false {
        writeln!(text, "Done when:\n").unwrap();
        for criterion in &deliverable.done {
            writeln!(text, "- {criterion}").unwrap();
        }
        text.push('\n');
    }

    let consult: Vec<_> = deliverable.contributors.iter().chain(std::iter::once(&deliverable.owner)).filter(|id| **id != item.role).filter_map(|id| document.role(id).ok()).collect();
    if consult.is_empty() == false {
        writeln!(text, "### Consult\n\nThese roles share this deliverable. Check your work against their questions too.\n").unwrap();
        for other in consult {
            writeln!(text, "- **{}** (`{}`): {}", other.title, other.id, other.review_focus.join(" ")).unwrap();
        }
        text.push('\n');
    }
}

fn write_canon(text: &mut String, document: &Document, project: &Path) {
    let canon: Vec<_> = document.documents.iter().filter(|linked| linked.purpose == DocumentPurpose::Canon).collect();
    if canon.is_empty() {
        return;
    }

    writeln!(text, "## Canon\n\nBinding facts for this project. Everything you produce must agree with them.\n").unwrap();
    for linked in canon {
        let content = match linked.kind {
            DocumentKind::File => read_document_file(project, &linked.location).ok().flatten(),
            _ => None,
        };
        let Some(content) = content else {
            write_document_line(text, linked);
            continue;
        };

        writeln!(text, "### {} ({})\n", linked.title, linked.location).unwrap();
        let excerpt: String = content.chars().take(CANON_LIMIT).collect();
        let nested: Vec<String> = excerpt.lines().map(|line| if line.starts_with('#') { format!("###{line}") } else { line.to_owned() }).collect();
        writeln!(text, "{}\n", nested.join("\n").trim_end()).unwrap();
        if content.chars().count() > CANON_LIMIT {
            writeln!(text, "(Truncated. Read the full file at {}.)\n", linked.location).unwrap();
        }
    }
}

fn write_recipe(text: &mut String, item: &WorkItem) {
    let Some(recipe) = item.method.as_deref().and_then(recipe) else {
        return;
    };

    let goal = item.goal.as_deref().unwrap_or("general");
    let deliverable = item.deliverable.as_deref().unwrap_or(item.id.as_str());
    writeln!(text, "## How to produce it: {}\n", recipe.title).unwrap();
    for (position, step) in recipe.steps.iter().enumerate() {
        let step = step.replace("<goal>", goal).replace("<deliverable>", deliverable);
        writeln!(text, "{}. {step}", position + 1).unwrap();
    }
    text.push('\n');
}

pub fn workspace_instructions(document: &Document, session: &str) -> String {
    let mut text = String::new();
    writeln!(text, "## How work runs in this project\n").unwrap();
    writeln!(text, "Generated by atk-agents `export_agents`. Change the team through the tool rather than editing this section.\n").unwrap();
    writeln!(text, "{} is run by a team recorded in atk-agents, session `{session}`. Use the atk-agents MCP tools attached to this project, or run `atk-agents-cli --project . --session {session}` from the directory containing this file. Send JSON through stdin or `--file`.\n", document.project.name).unwrap();
    let mut kinds: Vec<_> = document.template().goals.iter().map(|kind| format!("`{}`", kind.id)).collect();
    kinds.push("`custom`".to_owned());
    writeln!(text, "1. For work this team owns, use the named session and follow project-specific preflight instructions. When the goal ID is known, batch goal-scoped `inspect` and `goal_readiness` with `compact: true`. Use `{{\"command\":\"status\"}}` to discover goals or check team-wide gaps. If saved state is unavailable, check the project path and report the missing state before making team changes.").unwrap();
    writeln!(text, "2. Resume matching open work using `brief` with `work` set. If the work is new, use `assign_work` with its role and accepted requirements. Use `create_goal` for requests with multiple deliverables (available kinds: {}). Assign each deliverable to its responsible role.", kinds.join(", ")).unwrap();
    writeln!(text, "3. Use `schedule` for multi-item goals. Start ready work from its brief using the exported role agents in `.claude/agents/` or `.codex/agents/` when delegation is available. Keep other backlog items outside the current request.").unwrap();
    writeln!(text, "4. Run disposable validation projects and agent trials under the OS temporary directory. Log meaningful progress with `log_work` and link durable outputs to their work item. File supporting evidence as `reference`, binding facts as `canon`, and designs that make decisions as `design`.").unwrap();
    writeln!(text, "5. Submit finished work with evidence for review and independent verification. Only the product owner can approve a design that needs their explicit decision.").unwrap();
    writeln!(text, "6. Before closing a goal, link usable outputs, record decisions, and assign supported follow-up work or record its deferral. Capture a lesson when a review or check reveals a reusable correction.\n").unwrap();

    writeln!(text, "Process: {} ceremony. In light and standard ceremony, owners accept their own could and should requirements, and design documents that cover no must-have requirement are approved by team review alone; the product owner sees them in the digest (`digest`).\n", crate::ceremony_name(document.ceremony())).unwrap();
    writeln!(text, "Phase: {}. Pillars: {}.\n", document.project.phase, document.pillars.iter().map(|pillar| format!("`{}`", pillar.id)).collect::<Vec<_>>().join(", ")).unwrap();
    writeln!(text, "Team:\n").unwrap();
    for role in &document.roles {
        let reports = role.reports_to.as_deref().map(|manager| format!(", reports to `{manager}`")).unwrap_or_else(|| ", final authority".to_owned());
        writeln!(text, "- {} (`{}`{reports})", role.title, role.id).unwrap();
    }
    text
}

fn write_requirement(text: &mut String, document: &Document, requirement: &Requirement) {
    writeln!(text, "### {} ({})\n\n{}\n", requirement.id, priority_name(requirement.priority), requirement.statement).unwrap();
    if requirement.rationale.trim().is_empty() == false {
        writeln!(text, "Why: {}\n", requirement.rationale.trim()).unwrap();
    }

    if requirement.acceptance.is_empty() == false {
        writeln!(text, "Acceptance:").unwrap();
        for criterion in &requirement.acceptance {
            writeln!(text, "- [{}] {}", method_name(criterion.method), criterion.text).unwrap();
        }
        text.push('\n');
    }

    if let Some(parent) = &requirement.parent {
        writeln!(text, "Refines `{parent}`.\n").unwrap();
    }
    let dependencies: Vec<_> = requirement.depends_on.iter().filter_map(|id| document.requirement(id).ok()).map(|found| format!("{} ({})", found.id, status_name(found.status))).collect();
    if dependencies.is_empty() == false {
        writeln!(text, "Depends on: {}\n", dependencies.join(", ")).unwrap();
    }
    if requirement.conflicts_with.is_empty() == false {
        writeln!(text, "Conflicts with: {}\n", requirement.conflicts_with.join(", ")).unwrap();
    }

    if let Some(failure) = requirement.verifications.last().filter(|_| requirement.status == Status::Failed) {
        writeln!(text, "Last verification failed ({}): {}\n", failure.by, failure.notes).unwrap();
    }
}

fn write_document_line(text: &mut String, linked: &DesignDocument) {
    writeln!(text, "- **{}** ({}): {}", linked.title, document_status(linked), linked.location).unwrap();
}

fn document_status(linked: &DesignDocument) -> &'static str {
    match (linked.purpose, linked.status) {
        (DocumentPurpose::Reference, _) => "reference only",
        (DocumentPurpose::Canon, _) => "canon",
        (_, DocumentStatus::Draft) => "draft",
        (_, DocumentStatus::Reviewed) => "reviewed, awaiting product owner",
        (_, DocumentStatus::Approved) => "approved",
    }
}

pub fn priority_name(priority: Priority) -> &'static str {
    match priority {
        Priority::Must => "must",
        Priority::Should => "should",
        Priority::Could => "could",
        Priority::Wont => "won't",
    }
}

pub fn status_name(status: Status) -> &'static str {
    match status {
        Status::Proposed => "proposed",
        Status::Accepted => "accepted",
        Status::Rejected => "rejected",
        Status::Verified => "verified",
        Status::Failed => "failed",
    }
}

fn method_name(method: Method) -> &'static str {
    match method {
        Method::Measure => "measure",
        Method::Inspect => "inspect",
        Method::Judge => "judge",
    }
}
