use crate::{Document, DocumentKind, DocumentPurpose, DocumentStatus, GoalStatus, LessonStatus, Method, PRODUCT_OWNER, Priority, Ruling, Status, Template, WorkStatus, content_hash, read_document_file, render::agent_files, requirement_fingerprint, rule_principle};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

const VAGUE_WORDS: &[&str] = &["feel", "feels", "good", "nice", "intuitive", "fast", "smooth", "engaging", "fun", "polished", "user-friendly", "appropriate", "easy", "responsive", "immersive", "clean", "better", "satisfying", "juicy", "cool"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Blocking,
    Warning,
    Info,
}

#[derive(Clone, Serialize)]
pub struct Gap {
    pub rule: &'static str,
    pub target: String,
    pub actor: String,
    pub severity: Severity,
    pub ask: &'static str,
    pub message: String,
    pub principle: &'static str,
    pub context: Value,
    pub submit: &'static str,
}

struct Finder {
    found: Vec<Gap>,
}

impl Finder {
    fn add(&mut self, rule: &'static str, target: String, actor: String, severity: Severity, ask: &'static str, submit: &'static str, message: String, context: Value) {
        let principle = rule_principle(rule);
        self.found.push(Gap { rule, target, actor, severity, ask, message, principle, context, submit });
    }
}

pub fn gaps(document: &Document, project: &Path) -> Vec<Gap> {
    let template = document.template();
    let mut finder = Finder { found: Vec::new() };
    project_gaps(document, template, &mut finder);
    role_gaps(document, template, &mut finder);
    pillar_gaps(document, &mut finder);
    requirement_gaps(document, &mut finder);
    phase_gaps(document, template, &mut finder);
    design_coverage_gaps(document, template, &mut finder);
    design_document_gaps(document, project, &mut finder);
    goal_gaps(document, template, &mut finder);
    work_gaps(document, &mut finder);
    lesson_gaps(document, &mut finder);
    playbook_gaps(document, &mut finder);
    process_gaps(document, template, &mut finder);
    export_gaps(document, &mut finder);

    let mut found = finder.found;
    found.retain(|gap| document.is_waived(gap.rule, &gap.target) == false);
    found.sort_by_key(|gap| gap.severity);
    found
}

pub fn gap_summary(found: &[Gap], actor: Option<&str>, include_next: bool) -> Value {
    let blocking = found.iter().filter(|gap| gap.severity == Severity::Blocking).count();
    let warnings = found.iter().filter(|gap| gap.severity == Severity::Warning).count();
    let mut summary = json!({"open":found.len(),"blocking":blocking,"warnings":warnings});
    summary["more"] = json!(format!("Send {{\"command\":\"status\"}}, optionally with \"role\", for all {} gaps", found.len()));
    if include_next == false {
        return summary;
    }

    let limit = if actor.is_some() { 5 } else { 3 };
    let next: Vec<_> = found.iter().filter(|gap| actor.is_none_or(|role| gap.actor == role)).take(limit).collect();
    summary["next"] = json!(next);
    if let Some(role) = actor {
        summary["for_role"] = json!(role);
    }
    summary
}

// ---------------------------------------------------------------- Vision

fn lead(document: &Document, template: &Template) -> String {
    let roots = document.root_roles();
    if let Some(root) = roots.first() {
        return root.id.clone();
    }

    let suggested = template.roles.iter().find(|role| role.reports_to.is_none());
    suggested.map(|role| role.id.clone()).unwrap_or_default()
}

fn project_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    let lead = lead(document, template);
    if document.project.summary.trim().is_empty() {
        let message = "The project has no concept summary. Write one before deriving pillars.".to_owned();
        finder.add("project.summary", "project".into(), lead.clone(), Severity::Blocking, "define", "set_project", message, json!({"name":document.project.name,"prompt":template.summary_prompt}));
    }

    let [minimum, maximum] = template.pillar_range;
    let count = document.pillars.len();
    let existing: Vec<_> = document.pillars.iter().map(|pillar| json!({"id":pillar.id,"statement":pillar.statement})).collect();
    if count < minimum {
        let message = format!("{count} of {minimum} to {maximum} pillars defined. Derive short, opinionated pillars from the summary that a role could use to reject an idea.");
        finder.add("vision.pillars", "pillars".into(), lead.clone(), Severity::Blocking, "derive", "set_pillar", message, json!({"summary":document.project.summary,"existing":existing}));
    }

    if count > maximum {
        let message = format!("{count} pillars exceed the {maximum} a team can hold in mind. Merge or cut the weakest.");
        finder.add("vision.pillars", "pillars".into(), lead.clone(), Severity::Warning, "refine", "set_pillar", message, json!({"existing":existing}));
    }
}

// ---------------------------------------------------------------- Team

fn role_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    let lead = lead(document, template);
    let roots = document.root_roles();
    if document.roles.is_empty() == false && roots.len() != 1 {
        let ids: Vec<_> = roots.iter().map(|role| role.id.as_str()).collect();
        let message = format!("{} roles report to nobody. Choose one final authority and set reports_to on the others.", roots.len());
        finder.add("roles.root", "roles".into(), lead.clone(), Severity::Blocking, "decide", "set_role", message, json!({"roots":ids}));
    }

    if document.roles.is_empty() && template.roles.is_empty() {
        let message = "Derive a small team from the project summary. Add one accountable lead and the roles that report to them. Ask the user about ownership choices that materially affect the work.".to_owned();
        finder.add("roles.root", "roles".into(), lead.clone(), Severity::Blocking, "define", "set_role", message, json!({"summary":document.project.summary}));
    }

    for suggested in &template.roles {
        if document.roles.iter().any(|role| role.id == suggested.id) {
            continue;
        }

        let severity = if suggested.reports_to.is_none() { Severity::Blocking } else { Severity::Warning };
        let message = format!("The {} template expects a {}. Add the role, adapting its mission to this project, or waive this gap with a reason.", template.id, suggested.title);
        finder.add("roles.template", format!("role:{}", suggested.id), lead.clone(), severity, "define", "set_role", message, json!({"suggested":suggested}));
    }

    for role in &document.roles {
        let missing_mission = role.mission.trim().is_empty();
        let missing_focus = role.review_focus.is_empty();
        if missing_mission == true || missing_focus == true {
            let message = format!("{} needs a mission and review questions so its delegated work can be judged.", role.title);
            finder.add("roles.charter", format!("role:{}", role.id), role.id.clone(), Severity::Warning, "refine", "set_role", message, json!({"role":role.id,"missing_mission":missing_mission,"missing_review_focus":missing_focus}));
        }
    }

    if document.roles.len() > template.max_roles {
        let message = format!("{} roles exceed the {} one team can coordinate. Group roles under leads with set_role reports_to.", document.roles.len(), template.max_roles);
        finder.add("team.size", "roles".into(), lead.clone(), Severity::Warning, "split", "set_role", message, json!({}));
    }

    for role in &document.roles {
        let open = document.requirements.iter().filter(|requirement| requirement.owner == role.id && matches!(requirement.status, Status::Proposed | Status::Accepted | Status::Failed)).count();
        if open > template.max_open_per_role {
            let message = format!("{} owns {open} open requirements. Split the domain or hand some to a new report.", role.title);
            finder.add("role.load", format!("role:{}", role.id), role.reports_to.clone().unwrap_or_else(|| role.id.clone()), Severity::Warning, "split", "set_role", message, json!({"open":open,"limit":template.max_open_per_role}));
        }
    }

    if document.pillars.is_empty() {
        return;
    }

    for role in &document.roles {
        let owns = document.requirements.iter().any(|requirement| requirement.owner == role.id && Document::is_live(requirement));
        if owns == true {
            continue;
        }

        let pillars: Vec<_> = document.pillars.iter().map(|pillar| json!({"id":pillar.id,"statement":pillar.statement})).collect();
        let message = format!("{} owns no requirements. Derive what the pillars demand within its domains.", role.title);
        finder.add("role.coverage", format!("role:{}", role.id), role.id.clone(), Severity::Info, "derive", "propose_requirements", message, json!({"role":role.id,"domains":role.domains,"pillars":pillars}));
    }
}

// ---------------------------------------------------------------- Pillars

fn pillar_gaps(document: &Document, finder: &mut Finder) {
    if document.roles.is_empty() {
        return;
    }

    let lead = lead(document, document.template());

    for pillar in &document.pillars {
        let served = document.requirements.iter().any(|requirement| requirement.pillar.as_deref() == Some(pillar.id.as_str()) && Document::is_live(requirement));
        if served == true {
            continue;
        }

        let roles: Vec<_> = document.roles.iter().map(|role| json!({"id":role.id,"domains":role.domains})).collect();
        let message = format!("No requirement serves pillar '{}'. Derive requirements from it for each role whose domains it touches.", pillar.id);
        finder.add("pillar.coverage", format!("pillar:{}", pillar.id), lead.clone(), Severity::Blocking, "derive", "propose_requirements", message, json!({"pillar":pillar.statement,"roles":roles}));
    }
}

// ---------------------------------------------------------------- Requirements

fn requirement_gaps(document: &Document, finder: &mut Finder) {
    for requirement in document.requirements.iter().filter(|requirement| Document::is_live(requirement)) {
        let target = format!("requirement:{}", requirement.id);
        let summary = json!({"id":requirement.id,"statement":requirement.statement,"owner":requirement.owner});

        if requirement.status == Status::Proposed {
            let approver = document.approver(requirement);
            let message = format!("Proposed by {}. {approver} must accept or reject it after checking it against the pillars and its review questions.", requirement.proposed_by);
            finder.add("requirement.ruling", target.clone(), approver.clone(), Severity::Warning, "decide", "decide_requirement", message, json!({"requirement":summary,"approver":approver}));
        }

        if requirement.pillar.is_none() && requirement.parent.is_none() {
            let message = "Traces to no pillar or parent requirement. Link it, or reject it if nothing justifies it.".to_owned();
            finder.add("requirement.trace", target.clone(), requirement.owner.clone(), Severity::Warning, "refine", "update_requirement", message, json!({"requirement":summary}));
        }

        if requirement.acceptance.is_empty() {
            let severity = if requirement.status == Status::Proposed { Severity::Warning } else { Severity::Blocking };
            let message = "No acceptance criteria. Add at least one that a different role could check, preferring measurable ones.".to_owned();
            finder.add("requirement.acceptance", target.clone(), requirement.owner.clone(), severity, "refine", "update_requirement", message, json!({"requirement":summary}));
        }

        let vague = vague_words(&requirement.statement);
        let measured = requirement.acceptance.iter().any(|criterion| criterion.method == Method::Measure);
        if vague.is_empty() == false && measured == false {
            let message = format!("Subjective wording ({}) without a measured criterion. Add a measurable threshold or name the reference a judge compares against.", vague.join(", "));
            finder.add("requirement.vague", target.clone(), requirement.owner.clone(), Severity::Warning, "refine", "update_requirement", message, json!({"requirement":summary,"words":vague}));
        }

        for dependency in &requirement.depends_on {
            let rejected = document.requirement(dependency).is_ok_and(|found| found.status == Status::Rejected);
            if rejected == true {
                let message = format!("Depends on rejected requirement '{dependency}'. Remove the dependency or rethink this requirement.");
                finder.add("requirement.dependency", target.clone(), requirement.owner.clone(), Severity::Warning, "refine", "update_requirement", message, json!({"requirement":summary,"dependency":dependency}));
            }
        }

        if requirement.status == Status::Accepted && requirement.acceptance.is_empty() == false {
            let makers: Vec<_> = document.makers(&requirement.id).into_iter().collect();
            let verifier = suggested_verifier(document, &requirement.owner, &makers);
            let message = format!("Accepted but not verified. {verifier} should check each acceptance criterion and record evidence.");
            finder.add("requirement.verify", target.clone(), verifier.clone(), Severity::Info, "verify", "verify", message, json!({"requirement":summary,"makers":makers,"suggested_verifier":verifier}));
        }

        if requirement.status == Status::Failed {
            let notes = requirement.verifications.last().map(|verification| verification.notes.clone()).unwrap_or_default();
            let message = "Verification failed. Assign rework, or refine the requirement if the failure revealed it was wrong.".to_owned();
            finder.add("requirement.failed", target.clone(), requirement.owner.clone(), Severity::Warning, "refine", "assign_work", message, json!({"requirement":summary,"notes":notes}));
        }
    }

    conflict_gaps(document, finder);
}

fn conflict_gaps(document: &Document, finder: &mut Finder) {
    let live: Vec<_> = document.requirements.iter().filter(|requirement| Document::is_live(requirement)).collect();
    for requirement in &live {
        for other_id in &requirement.conflicts_with {
            let Some(other) = live.iter().find(|candidate| &candidate.id == other_id) else {
                continue;
            };

            let pair = ordered_pair(&requirement.id, &other.id);
            let reported = finder.found.iter().any(|gap| gap.rule == "requirement.conflict" && gap.target == format!("conflict:{}+{}", pair[0], pair[1]));
            if reported == true || document.resolved(pair) == true {
                continue;
            }

            let arbiter = document.common_authority(&[requirement.owner.as_str(), other.owner.as_str()]).unwrap_or_default();
            let message = format!("'{}' and '{}' conflict. {arbiter} must decide which holds and record it with decide.", pair[0], pair[1]);
            let context = json!({"requirements":[{"id":requirement.id,"statement":requirement.statement,"owner":requirement.owner},{"id":other.id,"statement":other.statement,"owner":other.owner}],"arbiter":arbiter});
            finder.add("requirement.conflict", format!("conflict:{}+{}", pair[0], pair[1]), arbiter.clone(), Severity::Blocking, "reconcile", "decide", message, context);
        }
    }
}

fn ordered_pair<'a>(first: &'a str, second: &'a str) -> [&'a str; 2] {
    if first <= second {
        return [first, second];
    }
    [second, first]
}

fn vague_words(statement: &str) -> Vec<&'static str> {
    let lower = statement.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| c.is_alphanumeric() == false && c != '-').collect();
    VAGUE_WORDS.iter().copied().filter(|vague| words.contains(vague)).collect()
}

fn suggested_verifier(document: &Document, owner: &str, makers: &[String]) -> String {
    let independent = |role: &str| makers.iter().any(|maker| maker == role) == false;
    let quality = document.roles.iter().find(|role| role.domains.iter().any(|domain| domain == "verification") && independent(&role.id));
    if let Some(role) = quality {
        return role.id.clone();
    }

    let chain = document.chain(owner);
    let checker = chain.into_iter().find(|role| independent(role));
    checker.unwrap_or_else(|| owner.to_owned())
}

// ---------------------------------------------------------------- Phases

fn phase_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    if document.pillars.is_empty() || document.roles.is_empty() {
        return;
    }

    let lead = lead(document, template);
    let current = template.phases.iter().position(|phase| phase.id == document.project.phase).unwrap_or(0);
    let mut current_covered = true;
    for (index, phase) in template.phases.iter().enumerate().take(current + 1) {
        for topic in &phase.topics {
            let covered = document.requirements.iter().any(|requirement| Document::is_live(requirement) && requirement.topics.iter().any(|id| id == &topic.id));
            if covered == true {
                continue;
            }

            if index == current {
                current_covered = false;
            }

            let owner = document.roles.iter().find(|role| role.id == topic.owner).map(|role| role.id.clone());
            let message = format!("The {} phase usually needs a requirement on '{}'. Draft one with topics [\"{}\"] and origin anticipated, or waive it.", phase.title, topic.id, topic.id);
            finder.add("phase.anticipate", format!("topic:{}", topic.id), owner.clone().unwrap_or_else(|| lead.clone()), Severity::Info, "anticipate", "propose_requirements", message, json!({"phase":phase.id,"question":topic.prompt,"suggested_owner":owner}));
        }
    }

    let Some(next) = template.phases.get(current + 1) else {
        return;
    };

    if current_covered == true {
        let message = format!("Every {} topic has a requirement. Once must-have requirements are verified, advance to {} with set_project.", template.phases[current].title, next.title);
        finder.add("phase.advance", "phase".into(), lead.clone(), Severity::Info, "decide", "set_project", message, json!({"next":next.id,"goal":next.goal}));
    }
}

// ---------------------------------------------------------------- Design documents

fn design_coverage_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    let current = template.phases.iter().position(|phase| phase.id == document.project.phase).unwrap_or(0);
    if current == 0 {
        return;
    }

    let mut uncovered: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for requirement in &document.requirements {
        let settled = matches!(requirement.status, Status::Accepted | Status::Verified | Status::Failed);
        let covered = document.documents.iter().any(|linked| linked.purpose == DocumentPurpose::Design && linked.covers.iter().any(|id| id == &requirement.id));
        if requirement.priority == Priority::Must && settled == true && covered == false {
            uncovered.entry(requirement.owner.as_str()).or_default().push(requirement.id.as_str());
        }
    }

    for (owner, ids) in uncovered {
        let message = format!("{} must-have requirements owned by {owner} have no design document. Write or link one with link_document, or waive with a reason when the requirement needs none.", ids.len());
        finder.add("design.coverage", format!("design:{owner}"), owner.to_owned(), Severity::Info, "design", "link_document", message, json!({"requirements":ids}));
    }
}

fn design_document_gaps(document: &Document, project: &Path, finder: &mut Finder) {
    for linked in &document.documents {
        let target = format!("document:{}", linked.id);
        let summary = json!({"id":linked.id,"title":linked.title,"owner":linked.owner,"location":linked.location,"covers":linked.covers});
        let file_text = match linked.kind {
            DocumentKind::File => read_document_file(project, &linked.location).ok().flatten(),
            _ => None,
        };

        if linked.kind == DocumentKind::File && file_text.is_none() {
            let message = format!("'{}' is linked but {} does not exist yet. Write it before review.", linked.title, linked.location);
            finder.add("document.missing", target.clone(), linked.owner.clone(), Severity::Warning, "design", "link_document", message, json!({"document":summary}));
            continue;
        }

        if linked.purpose.needs_approval() == false {
            continue;
        }

        match linked.status {
            DocumentStatus::Draft => {
                let reviewer = document.role(&linked.owner).ok().and_then(|role| role.reports_to.clone()).unwrap_or_default();
                let rejection = linked.reviews.last().filter(|review| review.ruling == Ruling::Reject).map(|review| review.notes.clone());
                let feedback = if linked.owner_notes.is_empty() { rejection.unwrap_or_default() } else { linked.owner_notes.clone() };
                let message = match feedback.is_empty() {
                    true => format!("'{}' is a draft. A role other than {} should review it against the requirements it covers.", linked.title, linked.owner),
                    false => format!("'{}' was sent back: {feedback} Revise it, then have it reviewed again.", linked.title),
                };
                finder.add("document.review", target.clone(), reviewer.clone(), Severity::Warning, "review", "review_document", message, json!({"document":summary,"suggested_reviewer":reviewer,"feedback":feedback}));
            }
            DocumentStatus::Reviewed => {
                let message = format!("'{}' passed team review and awaits the product owner's decision. Present it to the user; send approve_document only with their answer.", linked.title);
                finder.add("document.approval", target.clone(), PRODUCT_OWNER.to_owned(), Severity::Warning, "decide", "approve_document", message, json!({"document":summary,"reviews":linked.reviews}));
            }
            DocumentStatus::Approved => {
                let changes = approval_drift(document, linked, file_text.as_deref());
                if changes.is_empty() == false {
                    let message = format!("'{}' was approved, but {} changed since. Revise it, then have it reviewed and approved again.", linked.title, changes.join(", "));
                    finder.add("document.stale", target.clone(), linked.owner.clone(), Severity::Warning, "refine", "review_document", message, json!({"document":summary,"changed":changes}));
                }
            }
        }
    }
}

fn approval_drift(document: &Document, linked: &crate::DesignDocument, file_text: Option<&str>) -> Vec<String> {
    let mut changes = Vec::new();
    for id in &linked.covers {
        let key = format!("requirement:{id}");
        let current = document.requirement(id).ok();
        let rejected = current.is_some_and(|requirement| requirement.status == Status::Rejected);
        let fingerprint = current.map(requirement_fingerprint);
        if rejected == true || linked.approved_against.get(&key) != fingerprint.as_ref() {
            changes.push(format!("requirement {id}"));
        }
    }

    if let Some(text) = file_text {
        let edited = linked.approved_against.get("file") != Some(&content_hash(text));
        if edited == true {
            changes.push(format!("the file {}", linked.location));
        }
    }
    changes
}

// ---------------------------------------------------------------- Lessons

fn lesson_gaps(document: &Document, finder: &mut Finder) {
    for lesson in document.lessons.iter().filter(|lesson| lesson.status == LessonStatus::Proposed) {
        let approver = document.lesson_approver(lesson).unwrap_or_default();
        let message = format!("Lesson proposed by {}: \"{}\" {approver} should accept it if it will make future work better, or reject it.", lesson.proposed_by, lesson.guidance);
        finder.add("lesson.ruling", format!("lesson:{}", lesson.id), approver.clone(), Severity::Info, "decide", "decide_lesson", message, json!({"lesson":lesson,"approver":approver}));
    }

    let mut setbacks: Vec<(String, String, String)> = Vec::new();
    for linked in document.documents.iter().filter(|linked| linked.status == DocumentStatus::Draft && linked.purpose.needs_approval() == true) {
        let rejected = linked.reviews.last().filter(|review| review.ruling == crate::Ruling::Reject).map(|review| review.notes.clone());
        let feedback = if linked.owner_notes.is_empty() { rejected } else { Some(linked.owner_notes.clone()) };
        if let Some(feedback) = feedback {
            setbacks.push((format!("document:{}", linked.id), linked.owner.clone(), feedback));
        }
    }

    for item in document.work.iter().filter(|item| item.status == WorkStatus::Open && item.reviewed_by.is_some()) {
        setbacks.push((format!("work:{}", item.id), item.role.clone(), item.review_notes.clone()));
    }

    for requirement in document.requirements.iter().filter(|requirement| requirement.status == Status::Failed) {
        let notes = requirement.verifications.last().map(|verification| verification.notes.clone()).unwrap_or_default();
        setbacks.push((format!("requirement:{}", requirement.id), requirement.owner.clone(), notes));
    }

    for (source, owner, feedback) in setbacks {
        let captured = document.lessons.iter().any(|lesson| lesson.source.as_deref() == Some(source.as_str()));
        if captured == true {
            continue;
        }

        let message = format!("{source} was sent back or failed: \"{feedback}\" Complete the draft lesson in the context (write the guidance) and send it, or waive this gap if there is nothing to learn.");
        let slug: String = source.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let draft = json!({"command":"propose_lesson","by":owner,"lesson":{"id":format!("lesson-{slug}"),"guidance":"<one imperative sentence: what to do differently>","why":feedback,"kind":"check","role":owner,"portable":true,"source":source}});
        finder.add("lesson.capture", format!("capture:{source}"), owner, Severity::Info, "learn", "propose_lesson", message, json!({"source":source,"feedback":feedback,"draft":draft}));
    }
}

// ---------------------------------------------------------------- Playbooks

fn playbook_gaps(document: &Document, finder: &mut Finder) {
    let mut scopes: Vec<(String, Option<String>)> = Vec::new();
    for role in &document.roles {
        let methods: std::collections::BTreeSet<Option<String>> = document.lessons.iter().filter(|lesson| lesson.status == LessonStatus::Accepted && lesson.role.as_deref().is_none_or(|target| target == role.id)).map(|lesson| lesson.method.clone()).collect();
        for method in methods {
            scopes.push((role.id.clone(), method));
        }
    }

    for (role, method) in scopes {
        let lessons = document.playbook_lessons(&role, method.as_deref());
        let scope = method.as_deref().map(|value| format!(" using {value}")).unwrap_or_default();
        let target = format!("playbook:{role}/{}", method.as_deref().unwrap_or("general"));
        let ids: Vec<_> = lessons.iter().map(|lesson| lesson.id.as_str()).collect();
        match document.playbook(&role, method.as_deref()) {
            Some(playbook) if playbook.status == crate::PlaybookStatus::Proposed => {
                let manager = document.role(&role).ok().and_then(|found| found.reports_to.clone()).unwrap_or_else(|| role.clone());
                let message = format!("A new playbook for {role}{scope} awaits a ruling.");
                finder.add("playbook.stale", target, manager, Severity::Info, "decide", "decide_playbook", message, json!({"playbook":playbook}));
            }
            Some(playbook) => {
                let changes = document.playbook_changes(playbook);
                if changes > 0 {
                    let message = format!("The playbook for {role}{scope} is out of date: {changes} of its lessons were added, changed or retired. Rewrite it with write_playbook, at most 8 short lines.");
                    finder.add("playbook.stale", target, role.clone(), Severity::Info, "distil", "write_playbook", message, json!({"lessons":ids,"current_lines":playbook.lines}));
                }
            }
            None if lessons.iter().filter(|lesson| lesson.role.as_deref() == Some(role.as_str())).count() >= 3 => {
                let guidance: Vec<_> = lessons.iter().map(|lesson| json!({"id":lesson.id,"kind":lesson.kind,"guidance":lesson.guidance})).collect();
                let message = format!("{role} has {} lessons{scope} but no playbook. Distil them into at most 8 short lines with write_playbook, so briefs stay short.", lessons.len());
                finder.add("playbook.missing", target, role.clone(), Severity::Info, "distil", "write_playbook", message, json!({"lessons":guidance}));
            }
            None => {}
        }
    }
}

// ---------------------------------------------------------------- Process weight

fn process_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    let lead = lead(document, template);
    for goal in document.goals.iter().filter(|goal| goal.status == GoalStatus::Open) {
        let (process, outputs) = document.goal_overhead(&goal.id);
        if outputs >= 2 && process > outputs * 3 && document.ceremony() != crate::Ceremony::Light {
            let message = format!("'{}' has taken {process} process steps for {outputs} outputs. Consider set_project with \"ceremony\":\"light\" while exploring.", goal.statement);
            finder.add("process.overhead", format!("goal:{}", goal.id), lead.clone(), Severity::Info, "simplify", "set_project", message, json!({"process_steps":process,"outputs":outputs}));
        }
    }

    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for waiver in &document.waivers {
        *counts.entry(waiver.rule.as_str()).or_default() += 1;
    }

    for (rule, count) in counts.into_iter().filter(|(_, count)| *count >= 3) {
        let message = format!("Rule {rule} has been waived {count} times. If it rarely applies here, capture a lesson about when it matters, or lighten the ceremony.");
        finder.add("process.prune", format!("rule:{rule}"), lead.clone(), Severity::Info, "simplify", "propose_lesson", message, json!({"rule":rule,"waivers":count}));
    }
}

// ---------------------------------------------------------------- Goals

fn goal_gaps(document: &Document, template: &Template, finder: &mut Finder) {
    for goal in document.goals.iter().filter(|goal| goal.status == GoalStatus::Open) {
        let work: Vec<_> = document.work.iter().filter(|item| item.goal.as_deref() == Some(goal.id.as_str())).collect();
        let Some(kind) = template.goal_kind(&goal.kind) else {
            if work.is_empty() {
                let message = format!("Goal '{}' has no work yet. Break it into deliverables and assign each to the role responsible, with goal set.", goal.statement);
                finder.add("goal.plan", format!("goal:{}", goal.id), goal.by.clone(), Severity::Warning, "delegate", "assign_work", message, json!({"goal":goal.id,"statement":goal.statement}));
            }
            complete_gap(goal, &work, true, finder);
            continue;
        };

        let mut planned_all = true;
        for deliverable in &kind.deliverables {
            let planned = work.iter().any(|item| item.deliverable.as_deref() == Some(deliverable.id.as_str()));
            let target = format!("goal:{}/{}", goal.id, deliverable.id);
            if planned == true || document.is_waived("goal.plan", &target) == true {
                continue;
            }

            planned_all = false;
            let team_has_owner = document.roles.iter().any(|role| role.id == deliverable.owner);
            let candidates: Vec<_> = document.requirements.iter().filter(|requirement| matches!(requirement.status, Status::Accepted | Status::Failed | Status::Verified) && deliverable.involves(&requirement.owner)).map(|requirement| requirement.id.as_str()).collect();
            let mut message = format!("'{}' needs {}: {} Assign it to {} with goal and deliverable set; the brief carries that role's expertise and the {} recipe.", goal.statement, deliverable.title, deliverable.purpose, deliverable.owner, deliverable.method);
            if team_has_owner == false {
                message = format!("{message} The team has no {}: add the role, or waive this deliverable with a reason.", deliverable.owner);
            }
            let context = json!({"goal":goal.id,"deliverable":deliverable,"candidate_requirements":candidates});
            finder.add("goal.plan", target, goal.by.clone(), Severity::Warning, "delegate", "assign_work", message, context);
        }
        complete_gap(goal, &work, planned_all, finder);
    }
}

fn complete_gap(goal: &crate::Goal, work: &[&crate::WorkItem], planned_all: bool, finder: &mut Finder) {
    let finished = work.is_empty() == false && work.iter().all(|item| item.status == WorkStatus::Accepted);
    if planned_all == false || finished == false {
        return;
    }

    let message = format!("Every deliverable for '{}' is accepted. Close the goal with close_goal, noting what it produced.", goal.statement);
    finder.add("goal.complete", format!("goal:{}", goal.id), goal.by.clone(), Severity::Info, "decide", "close_goal", message, json!({"goal":goal.id}));
}

// ---------------------------------------------------------------- Work and export

fn work_gaps(document: &Document, finder: &mut Finder) {
    for item in document.work.iter().filter(|item| item.status == WorkStatus::Open) {
        let method = item.method.as_deref();
        let blockers = document.blockers(item);
        if blockers.is_empty() == false {
            let message = format!("'{}' waits for {}. Start it once those are accepted.", item.task, blockers.join(", "));
            finder.add("work.blocked", format!("work:{}", item.id), item.role.clone(), Severity::Info, "wait", "schedule", message, json!({"work":item.id,"blocked_by":blockers}));
            continue;
        }

        let recipe = method.map(|method| format!(" with the {method} recipe")).unwrap_or_default();
        let message = format!("'{}' is assigned and open. Get its brief with brief and \"work\":\"{}\", complete the assigned task{recipe}, then submit_work with evidence.", item.task, item.id);
        finder.add("work.open", format!("work:{}", item.id), item.role.clone(), Severity::Info, "produce", "brief", message, json!({"work":item.id,"goal":item.goal,"deliverable":item.deliverable,"method":method}));
    }

    for item in document.work.iter().filter(|item| item.status == WorkStatus::Submitted) {
        let reviewer = document.role(&item.role).ok().and_then(|role| role.reports_to.clone()).unwrap_or_default();
        let message = format!("{} submitted '{}'. {reviewer} or a requirement owner should accept it or send it back with notes.", item.role, item.task);
        finder.add("work.review", format!("work:{}", item.id), reviewer.clone(), Severity::Warning, "review", "review_work", message, json!({"work":item.id,"evidence":item.evidence,"reviewer":reviewer}));
    }
}

fn export_gaps(document: &Document, finder: &mut Finder) {
    if document.roles.is_empty() {
        return;
    }

    let lead = lead(document, document.template());

    let files = agent_files(document);
    let stale: Vec<_> = files.iter().filter(|(path, content)| document.exports.get(path) != Some(&content_hash(content))).map(|(path, _)| path.clone()).collect();
    let removed: Vec<_> = document.exports.keys().filter(|path| path.ends_with("#atk-agents") == false && files.iter().any(|(expected, _)| expected == *path) == false).cloned().collect();
    if stale.is_empty() && removed.is_empty() {
        return;
    }

    let message = format!("{} agent files are missing or out of date. Run export_agents to write .claude/agents and .codex/agents.", stale.len() + removed.len());
    finder.add("agents.export", "agents".into(), lead.clone(), Severity::Info, "export", "export_agents", message, json!({"stale":stale,"removed":removed}));
}
