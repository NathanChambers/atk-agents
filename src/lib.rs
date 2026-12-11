mod evidence;
mod gaps;
mod render;
mod template;
pub mod viewer_context;

pub use evidence::{EvidenceIssue, EvidenceReview, FileEvidence, HandoffEvidence};
pub use gaps::{Gap, Severity, gap_summary, gaps};
pub use render::{agent_files, brief, content_hash, execution_brief, render_claude_agent, render_codex_agent, role_description, workspace_instructions};
pub use template::{DEFAULT_TEMPLATE, Ceremony, Deliverable, GoalKind, Phase, Recipe, Template, TemplateRole, Topic, recipe, recipe_methods, rule_catalog, rule_principle, template, template_ids};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn session_dir(project: &Path, session: &str) -> Result<PathBuf> {
    let valid = session.is_empty() == false && session.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'));
    if valid == false {
        return Err("Session IDs allow letters, digits, hyphens and underscores".into());
    }
    Ok(project.join(".team").join("sessions").join(session))
}

pub fn valid_id(id: &str) -> bool {
    let shaped = id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    id.is_empty() == false && id.len() <= 64 && shaped && id.starts_with('-') == false
}

// ---------------------------------------------------------------- Model

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Must,
    #[default]
    Should,
    Could,
    Wont,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Authored,
    Derived,
    Refined,
    Discovered,
    Anticipated,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Proposed,
    Accepted,
    Rejected,
    Verified,
    Failed,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Measure,
    Inspect,
    #[default]
    Judge,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ruling {
    Accept,
    Reject,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkStatus {
    Open,
    Submitted,
    Accepted,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "CriterionInput")]
pub struct Criterion {
    pub text: String,
    pub method: Method,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CriterionInput {
    Text(String),
    Full {
        text: String,
        #[serde(default)]
        method: Method,
    },
}

impl From<CriterionInput> for Criterion {
    fn from(input: CriterionInput) -> Self {
        match input {
            CriterionInput::Text(text) => Self { text, method: Method::Judge },
            CriterionInput::Full { text, method } => Self { text, method },
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub name: String,
    pub template: String,
    #[serde(default)]
    pub summary: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceremony: Option<Ceremony>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pillar {
    pub id: String,
    pub statement: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub mission: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub review_focus: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub claude: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub codex: Map<String, Value>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    pub by: String,
    pub verdict: Verdict,
    pub evidence: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub id: String,
    pub statement: String,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pillar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub acceptance: Vec<Criterion>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub conflicts_with: Vec<String>,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub origin: Origin,
    pub status: Status,
    pub proposed_by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ruling_note: String,
    #[serde(default)]
    pub verifications: Vec<Verification>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementInput {
    pub id: String,
    pub statement: String,
    pub owner: String,
    pub pillar: Option<String>,
    pub parent: Option<String>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub acceptance: Vec<Criterion>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub conflicts_with: Vec<String>,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub origin: Origin,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementPatch {
    pub statement: Option<String>,
    pub owner: Option<String>,
    pub pillar: Option<String>,
    pub parent: Option<String>,
    pub priority: Option<Priority>,
    pub topics: Option<Vec<String>>,
    pub acceptance: Option<Vec<Criterion>>,
    pub depends_on: Option<Vec<String>>,
    pub conflicts_with: Option<Vec<String>>,
    pub rationale: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkItem {
    pub id: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_by: Option<String>,
    pub task: String,
    pub requirements: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliverable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    pub status: WorkStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<WorkClaim>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_files: Vec<FileEvidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handoff_evidence: Vec<HandoffEvidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prior_evidence_reviews: Vec<EvidenceReview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub review_notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<LogEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<WorkCheckpoint>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkCheckpoint {
    pub at: u64,
    pub progress: String,
    pub next_action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkClaim {
    pub worker: String,
    pub at: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEntry {
    pub at: u64,
    pub by: String,
    pub note: String,
}

pub fn unix_seconds() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub by: String,
    pub statement: String,
    pub resolves: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiver {
    pub rule: String,
    pub target: String,
    pub by: String,
    pub reason: String,
}

pub const PRODUCT_OWNER: &str = "product-owner";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    File,
    Url,
    AtkAudio,
    AtkMesh,
    AtkUi,
    AtkVector,
    Other,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentPurpose {
    #[default]
    Design,
    Reference,
    Canon,
}

impl DocumentPurpose {
    pub fn needs_approval(self) -> bool {
        self == DocumentPurpose::Design
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonKind {
    Do,
    Avoid,
    Check,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatus {
    Proposed,
    Accepted,
    Retired,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub id: String,
    pub guidance: String,
    pub why: String,
    pub kind: LessonKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default)]
    pub portable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub status: LessonStatus,
    pub proposed_by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ruling_note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonInput {
    pub id: String,
    pub guidance: String,
    pub why: String,
    pub kind: LessonKind,
    pub role: Option<String>,
    pub method: Option<String>,
    #[serde(default)]
    pub portable: bool,
    pub source: Option<String>,
}

pub const PLAYBOOK_LINES: usize = 8;
pub const PLAYBOOK_LINE_LENGTH: usize = 240;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybookStatus {
    Proposed,
    Accepted,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Playbook {
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    pub lines: Vec<String>,
    pub based_on: BTreeMap<String, String>,
    pub status: PlaybookStatus,
    pub written_by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ruling_note: String,
}

pub fn lesson_fingerprint(lesson: &Lesson) -> String {
    let kind = match lesson.kind {
        LessonKind::Do => "do",
        LessonKind::Avoid => "avoid",
        LessonKind::Check => "check",
    };
    content_hash(&format!("{kind}\n{}", lesson.guidance))
}

pub const PACKAGE_FORMAT: &str = "atk-agents-team";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamPackage {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub template: Template,
    pub roles: Vec<Role>,
    pub lessons: Vec<Lesson>,
    #[serde(default)]
    pub playbooks: Vec<Playbook>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    Open,
    Closed,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub id: String,
    pub kind: String,
    pub statement: String,
    pub by: String,
    pub status: GoalStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkInput {
    pub id: String,
    pub role: String,
    pub task: String,
    #[serde(default)]
    pub requirements: Vec<String>,
    pub goal: Option<String>,
    pub deliverable: Option<String>,
    pub method: Option<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStatus {
    Draft,
    Reviewed,
    Approved,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentReview {
    pub by: String,
    pub ruling: Ruling,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignDocument {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub kind: DocumentKind,
    #[serde(default)]
    pub purpose: DocumentPurpose,
    pub location: String,
    #[serde(default)]
    pub covers: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    pub status: DocumentStatus,
    #[serde(default)]
    pub reviews: Vec<DocumentReview>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub owner_notes: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_approved: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub approved_against: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentInput {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub kind: DocumentKind,
    #[serde(default)]
    pub purpose: DocumentPurpose,
    pub location: String,
    #[serde(default)]
    pub covers: Vec<String>,
    #[serde(default)]
    pub summary: String,
    pub preview: Option<String>,
    pub work: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub version: u32,
    #[serde(default)]
    pub revision: u64,
    pub project: Project,
    #[serde(default)]
    pub pillars: Vec<Pillar>,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired_roles: Vec<Role>,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    #[serde(default)]
    pub work: Vec<WorkItem>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
    #[serde(default)]
    pub waivers: Vec<Waiver>,
    #[serde(default)]
    pub documents: Vec<DesignDocument>,
    #[serde(default)]
    pub goals: Vec<Goal>,
    #[serde(default)]
    pub lessons: Vec<Lesson>,
    #[serde(default)]
    pub playbooks: Vec<Playbook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_template: Option<Template>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exports: BTreeMap<String, String>,
}

// ---------------------------------------------------------------- Storage

impl Document {
    pub fn new(name: String, template_id: String, summary: String) -> Result<Self> {
        let source = template(&template_id).ok_or_else(|| format!("Unknown template '{template_id}'. Available: {}", template_ids().join(", ")))?;
        let phase = source.phases[0].id.clone();
        let project = Project { name, template: template_id, summary, phase, ceremony: None };

        let document = Self { version: 1, revision: 0, project, pillars: Vec::new(), roles: Vec::new(), retired_roles: Vec::new(), requirements: Vec::new(), work: Vec::new(), decisions: Vec::new(), waivers: Vec::new(), documents: Vec::new(), goals: Vec::new(), lessons: Vec::new(), playbooks: Vec::new(), team_template: None, exports: BTreeMap::new() };
        document.validate()?;
        Ok(document)
    }

    pub fn from_package(name: String, summary: String, package: TeamPackage) -> Result<Self> {
        if package.format != PACKAGE_FORMAT || package.version != 1 {
            return Err(format!("Not an atk-agents team package (expected format {PACKAGE_FORMAT}, version 1)").into());
        }

        let phase = package.template.phases.first().ok_or("The package's template has no phases")?.id.clone();
        let project = Project { name, template: package.template.id.clone(), summary, phase, ceremony: None };
        let document = Self { version: 1, revision: 0, project, pillars: Vec::new(), roles: package.roles, retired_roles: Vec::new(), requirements: Vec::new(), work: Vec::new(), decisions: Vec::new(), waivers: Vec::new(), documents: Vec::new(), goals: Vec::new(), lessons: package.lessons, playbooks: package.playbooks, team_template: Some(package.template), exports: BTreeMap::new() };
        document.validate()?;
        Ok(document)
    }

    pub fn team_package(&self, name: &str, description: String) -> Result<TeamPackage> {
        if valid_id(name) == false {
            return Err("Package names use lowercase letters, digits and hyphens".into());
        }

        let mut template = self.template().clone();
        template.id = name.to_owned();
        template.title = format!("{} team", self.project.name);
        template.roles = self.roles.iter().map(|role| TemplateRole { id: role.id.clone(), title: role.title.clone(), mission: role.mission.clone(), reports_to: role.reports_to.clone(), domains: role.domains.clone(), review_focus: role.review_focus.clone(), tools: role.tools.clone() }).collect();

        let lessons = self.lessons.iter().filter(|lesson| lesson.status == LessonStatus::Accepted && lesson.portable == true).map(|lesson| {
            let mut copy = lesson.clone();
            copy.source = Some(format!("{}{}", self.project.name, lesson.source.as_deref().map(|source| format!(": {source}")).unwrap_or_default()));
            copy
        }).collect();
        let portable: HashSet<&str> = self.lessons.iter().filter(|lesson| lesson.status == LessonStatus::Accepted && lesson.portable == true).map(|lesson| lesson.id.as_str()).collect();
        let playbooks = self.playbooks.iter().filter(|playbook| playbook.status == PlaybookStatus::Accepted && playbook.based_on.keys().all(|id| portable.contains(id.as_str()))).cloned().collect();
        Ok(TeamPackage { format: PACKAGE_FORMAT.to_owned(), version: 1, name: name.to_owned(), description, template, roles: self.roles.clone(), lessons, playbooks })
    }

    pub fn lock_session(dir: &Path) -> Result<fs::File> {
        fs::create_dir_all(dir)?;
        let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("write.lock"))?;
        file.lock()?;
        Ok(file)
    }

    pub fn save(&mut self, dir: &Path) -> Result<()> {
        self.revision += 1;

        let temp = dir.join("document.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, dir.join("document.json"))?;
        Ok(())
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let bytes = fs::read(dir.join("document.json"))?;
        let document: Self = serde_json::from_slice(&bytes)?;
        if document.version != 1 {
            return Err("Unsupported team document version".into());
        }

        document.validate()?;
        Ok(document)
    }

    pub fn template(&self) -> &Template {
        if let Some(own) = &self.team_template {
            return own;
        }
        template(&self.project.template).expect("validated template")
    }
}

// ---------------------------------------------------------------- Validation

impl Document {
    pub fn validate(&self) -> Result<()> {
        let source = self.team_template.as_ref().or_else(|| template(&self.project.template)).ok_or("Unknown project template")?;
        if let Some(own) = &self.team_template {
            if own.id != self.project.template {
                return Err("The team's own template does not match the project's template ID".into());
            }
        }
        if self.project.name.trim().is_empty() {
            return Err("Project name is required".into());
        }

        if source.phases.iter().any(|phase| phase.id == self.project.phase) == false {
            return Err(format!("Unknown phase '{}'", self.project.phase).into());
        }

        unique_ids("pillar", self.pillars.iter().map(|pillar| pillar.id.as_str()))?;
        unique_ids("role", self.roles.iter().chain(&self.retired_roles).map(|role| role.id.as_str()))?;
        unique_ids("requirement", self.requirements.iter().map(|requirement| requirement.id.as_str()))?;
        unique_ids("work item", self.work.iter().map(|item| item.id.as_str()))?;
        unique_ids("decision", self.decisions.iter().map(|decision| decision.id.as_str()))?;

        for pillar in &self.pillars {
            required_text("Pillar statement", &pillar.statement)?;
        }

        for role in &self.roles {
            self.validate_role(role)?;
        }

        for requirement in &self.requirements {
            self.validate_requirement(requirement)?;
        }

        unique_ids("lesson", self.lessons.iter().map(|lesson| lesson.id.as_str()))?;
        for lesson in &self.lessons {
            required_text("Lesson guidance", &lesson.guidance)?;
            required_text("Lesson reason", &lesson.why)?;
            if let Some(role) = &lesson.role {
                self.role(role)?;
            }

            if let Some(method) = &lesson.method {
                if recipe(method).is_none() {
                    return Err(format!("Unknown method '{method}'. Use one of: {}", recipe_methods().join(", ")).into());
                }
            }
        }

        let mut scopes = HashSet::new();
        for playbook in &self.playbooks {
            self.role(&playbook.role)?;
            if scopes.insert((playbook.role.as_str(), playbook.method.as_deref())) == false {
                return Err(format!("Role '{}' has two playbooks for the same method", playbook.role).into());
            }

            if playbook.lines.is_empty() || playbook.lines.len() > PLAYBOOK_LINES {
                return Err(format!("A playbook has 1 to {PLAYBOOK_LINES} lines").into());
            }

            for line in &playbook.lines {
                required_text("Playbook line", line)?;
                if line.chars().count() > PLAYBOOK_LINE_LENGTH {
                    return Err(format!("Playbook lines are at most {PLAYBOOK_LINE_LENGTH} characters; shorten: {line}").into());
                }
            }
        }

        unique_ids("goal", self.goals.iter().map(|goal| goal.id.as_str()))?;
        for goal in &self.goals {
            self.role(&goal.by)?;
            required_text("Goal statement", &goal.statement)?;
            if goal.kind != "custom" && source.goal_kind(&goal.kind).is_none() {
                return Err(format!("Unknown goal kind '{}'. Use custom or one of: {}", goal.kind, source.goals.iter().map(|kind| kind.id.as_str()).collect::<Vec<_>>().join(", ")).into());
            }
        }

        for item in &self.work {
            self.role(&item.role)?;
            if let Some(role) = &item.delivered_by {
                self.historical_role(role)?;
            }
            required_text("Work task", &item.task)?;
            if let Some(claim) = &item.claim {
                if item.status != WorkStatus::Open || valid_id(&claim.worker) == false {
                    return Err(format!("Work item '{}' has an invalid active claim", item.id).into());
                }
            }
            for id in &item.requirements {
                self.requirement(id)?;
            }
            self.validate_work_goal(item)?;
            for dependency in &item.depends_on {
                if dependency == &item.id {
                    return Err(format!("Work item '{}' cannot depend on itself", item.id).into());
                }
                self.work_index(dependency)?;
            }
        }
        self.validate_work_cycles()?;

        for decision in &self.decisions {
            self.historical_role(&decision.by)?;
            for id in &decision.resolves {
                self.requirement(id)?;
            }
        }

        for waiver in &self.waivers {
            self.historical_role(&waiver.by)?;
            required_text("Waiver reason", &waiver.reason)?;
        }

        unique_ids("document", self.documents.iter().map(|document| document.id.as_str()))?;
        for document in &self.documents {
            self.validate_document(document)?;
        }
        Ok(())
    }

    fn validate_document(&self, document: &DesignDocument) -> Result<()> {
        required_text("Document title", &document.title)?;
        required_text("Document location", &document.location)?;
        self.role(&document.owner)?;
        if let Some(work) = &document.work {
            self.work_index(work)?;
        }
        for id in &document.covers {
            self.requirement(id)?;
        }

        for review in &document.reviews {
            self.historical_role(&review.by)?;
        }

        if document.kind == DocumentKind::File {
            project_relative(&document.location)?;
        }

        if let Some(preview) = &document.preview {
            project_relative(preview)?;
            if image_mime(preview).is_none() {
                return Err(format!("Preview '{preview}' must be a PNG, JPEG, GIF, WebP or SVG image").into());
            }
        }
        Ok(())
    }

    fn validate_role(&self, role: &Role) -> Result<()> {
        required_text("Role title", &role.title)?;
        if let Some(manager) = &role.reports_to {
            self.role(manager)?;
        }

        let mut seen = HashSet::new();
        let mut current = role.reports_to.as_deref();
        while let Some(id) = current {
            if id == role.id || seen.insert(id) == false {
                return Err(format!("Role '{}' has a reporting cycle", role.id).into());
            }
            current = self.role(id)?.reports_to.as_deref();
        }

        for key in role.claude.keys() {
            if matches!(key.as_str(), "name" | "description") {
                return Err(format!("Claude setting '{key}' is generated from the role").into());
            }
        }

        for key in role.codex.keys() {
            if matches!(key.as_str(), "name" | "description" | "developer_instructions") {
                return Err(format!("Codex setting '{key}' is generated from the role").into());
            }
        }
        Ok(())
    }

    fn validate_work_goal(&self, item: &WorkItem) -> Result<()> {
        if let Some(method) = &item.method {
            if recipe(method).is_none() {
                return Err(format!("Unknown method '{method}'. Use one of: {}", recipe_methods().join(", ")).into());
            }
        }

        let Some(goal_id) = &item.goal else {
            if item.deliverable.is_some() {
                return Err(format!("Work item '{}' names a deliverable without a goal", item.id).into());
            }
            return Ok(());
        };

        let goal = self.goal(goal_id)?;
        let Some(deliverable_id) = &item.deliverable else {
            return Ok(());
        };

        let kind = self.template().goal_kind(&goal.kind).ok_or_else(|| format!("Goal '{goal_id}' is custom and has no deliverable catalogue"))?;
        kind.deliverables.iter().find(|deliverable| &deliverable.id == deliverable_id).ok_or_else(|| format!("Goal kind '{}' has no deliverable '{deliverable_id}'", goal.kind))?;
        Ok(())
    }

    fn validate_work_cycles(&self) -> Result<()> {
        fn visit<'a>(document: &'a Document, item: &'a WorkItem, path: &mut Vec<&'a str>, done: &mut HashSet<&'a str>) -> Result<()> {
            if done.contains(item.id.as_str()) {
                return Ok(());
            }

            if path.contains(&item.id.as_str()) {
                path.push(&item.id);
                return Err(format!("Work dependencies form a cycle: {}", path.join(" -> ")).into());
            }

            path.push(&item.id);
            for dependency in document.dependencies(item).0 {
                visit(document, dependency, path, done)?;
            }
            path.pop();
            done.insert(&item.id);
            Ok(())
        }

        let mut done = HashSet::new();
        for item in &self.work {
            visit(self, item, &mut Vec::new(), &mut done)?;
        }
        Ok(())
    }

    fn validate_requirement(&self, requirement: &Requirement) -> Result<()> {
        required_text("Requirement statement", &requirement.statement)?;
        self.role(&requirement.owner)?;
        self.historical_role(&requirement.proposed_by)?;
        if let Some(pillar) = &requirement.pillar {
            self.pillar(pillar)?;
        }

        if let Some(parent) = &requirement.parent {
            if parent == &requirement.id {
                return Err(format!("Requirement '{}' cannot refine itself", requirement.id).into());
            }
            self.requirement(parent)?;
        }

        for id in requirement.depends_on.iter().chain(&requirement.conflicts_with) {
            if id == &requirement.id {
                return Err(format!("Requirement '{}' cannot relate to itself", requirement.id).into());
            }
            self.requirement(id)?;
        }

        for criterion in &requirement.acceptance {
            required_text("Acceptance criterion", &criterion.text)?;
        }

        for verification in &requirement.verifications {
            self.historical_role(&verification.by)?;
        }
        Ok(())
    }
}

fn unique_ids<'a>(kind: &str, ids: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut seen = HashSet::new();
    for id in ids {
        if valid_id(id) == false {
            return Err(format!("Invalid {kind} ID '{id}'. Use lowercase letters, digits and hyphens").into());
        }

        if seen.insert(id) == false {
            return Err(format!("Duplicate {kind} ID '{id}'").into());
        }
    }
    Ok(())
}

pub fn project_relative(location: &str) -> Result<PathBuf> {
    let path = PathBuf::from(location.replace('\\', "/"));
    let escapes = path.components().any(|component| matches!(component, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)));
    if escapes == true || path.as_os_str().is_empty() {
        return Err(format!("File documents need a path inside the project, such as design/station.md, not '{location}'").into());
    }
    Ok(path)
}

pub fn image_mime(path: &str) -> Option<&'static str> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

pub fn audio_mime(path: &str) -> Option<&'static str> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "wav" => Some("audio/wav"),
        "mp3" => Some("audio/mpeg"),
        "ogg" => Some("audio/ogg"),
        "flac" => Some("audio/flac"),
        _ => None,
    }
}

pub fn sibling_audio(path: &str) -> Vec<String> {
    let stem = Path::new(path).with_extension("");
    let stem = stem.to_string_lossy().replace('\\', "/");
    ["wav", "ogg", "mp3", "flac"].iter().map(|extension| format!("{stem}.{extension}")).collect()
}

pub fn resolve_reference(location: &str, reference: &str) -> Option<String> {
    let base = Path::new(location).parent().unwrap_or(Path::new(""));
    let mut parts: Vec<String> = Vec::new();
    for component in base.join(reference.replace('\\', "/")).components() {
        match component {
            std::path::Component::Normal(part) => parts.push(part.to_str()?.to_owned()),
            std::path::Component::ParentDir => {
                parts.pop()?;
            }
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }

    let joined = parts.join("/");
    project_relative(&joined).ok()?;
    Some(joined)
}

fn required_text(label: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(format!("{label} must not be empty").into());
    }
    Ok(())
}

// ---------------------------------------------------------------- Queries

impl Document {
    pub fn role(&self, id: &str) -> Result<&Role> {
        let found = self.roles.iter().find(|role| role.id == id);
        found.ok_or_else(|| format!("Unknown role '{id}'").into())
    }

    fn historical_role(&self, id: &str) -> Result<&Role> {
        self.roles.iter().chain(&self.retired_roles).find(|role| role.id == id)
            .ok_or_else(|| format!("Unknown role '{id}'").into())
    }

    pub fn pillar(&self, id: &str) -> Result<&Pillar> {
        let found = self.pillars.iter().find(|pillar| pillar.id == id);
        found.ok_or_else(|| format!("Unknown pillar '{id}'").into())
    }

    pub fn requirement(&self, id: &str) -> Result<&Requirement> {
        let found = self.requirements.iter().find(|requirement| requirement.id == id);
        found.ok_or_else(|| format!("Unknown requirement '{id}'").into())
    }

    fn requirement_index(&self, id: &str) -> Result<usize> {
        let found = self.requirements.iter().position(|requirement| requirement.id == id);
        found.ok_or_else(|| format!("Unknown requirement '{id}'").into())
    }

    pub fn goal(&self, id: &str) -> Result<&Goal> {
        let found = self.goals.iter().find(|goal| goal.id == id);
        found.ok_or_else(|| format!("Unknown goal '{id}'").into())
    }

    pub fn deliverable(&self, goal_id: &str, deliverable_id: &str) -> Option<&Deliverable> {
        let goal = self.goal(goal_id).ok()?;
        let kind = self.template().goal_kind(&goal.kind)?;
        kind.deliverables.iter().find(|deliverable| deliverable.id == deliverable_id)
    }

    pub fn dependencies(&self, item: &WorkItem) -> (Vec<&WorkItem>, Vec<String>) {
        let mut found: Vec<&WorkItem> = item.depends_on.iter().filter_map(|id| self.work.iter().find(|other| &other.id == id)).collect();
        let mut unplanned = Vec::new();
        let (Some(goal), Some(deliverable)) = (&item.goal, &item.deliverable) else {
            return (found, unplanned);
        };

        let Some(spec) = self.deliverable(goal, deliverable) else {
            return (found, unplanned);
        };

        for after in &spec.after {
            let planned: Vec<_> = self.work.iter().filter(|other| other.goal.as_deref() == Some(goal.as_str()) && other.deliverable.as_deref() == Some(after.as_str())).collect();
            let waived = self.is_waived("goal.plan", &format!("goal:{goal}/{after}"));
            if planned.is_empty() && waived == false {
                unplanned.push(after.clone());
            }

            for other in planned {
                if found.iter().any(|existing| existing.id == other.id) == false {
                    found.push(other);
                }
            }
        }
        (found, unplanned)
    }

    pub fn blockers(&self, item: &WorkItem) -> Vec<String> {
        let (work, deliverables) = self.unsettled_dependencies(item);
        work.iter().map(|id| format!("work {id}")).chain(deliverables.iter().map(|id| format!("deliverable {id} (not assigned yet)"))).collect()
    }

    fn unsettled_dependencies(&self, item: &WorkItem) -> (Vec<&str>, Vec<String>) {
        let (dependencies, unplanned) = self.dependencies(item);
        let work = dependencies.iter().filter(|other| other.status != WorkStatus::Accepted).map(|other| other.id.as_str()).collect();
        (work, unplanned)
    }

    pub fn schedule(&self, goal: Option<&str>) -> (Vec<Vec<&WorkItem>>, Vec<&WorkItem>) {
        self.schedule_in_project(Path::new("."), goal)
    }

    pub fn schedule_in_project(&self, project: &Path, goal: Option<&str>) -> (Vec<Vec<&WorkItem>>, Vec<&WorkItem>) {
        let mut pending: Vec<&WorkItem> = self.work.iter().filter(|item| item.status == WorkStatus::Open && item.claim.is_none() && (goal.is_none() || item.goal.as_deref() == goal)).collect();
        let mut placed: HashSet<&str> = HashSet::new();
        let mut waves = Vec::new();
        loop {
            let wave: Vec<&WorkItem> = pending.iter().copied().filter(|item| {
                let (dependencies, unplanned) = self.dependencies(item);
                let settled = dependencies.iter().all(|other| other.status == WorkStatus::Accepted || placed.contains(other.id.as_str()));
                unplanned.is_empty() && settled && self.evidence_blockers(project, item).is_empty()
            }).collect();
            if wave.is_empty() {
                break;
            }

            for item in &wave {
                placed.insert(&item.id);
            }
            pending.retain(|item| placed.contains(item.id.as_str()) == false);
            waves.push(wave);
        }
        (waves, pending)
    }

    fn work_index(&self, id: &str) -> Result<usize> {
        let found = self.work.iter().position(|item| item.id == id);
        found.ok_or_else(|| format!("Unknown work item '{id}'").into())
    }

    pub fn root_roles(&self) -> Vec<&Role> {
        self.roles.iter().filter(|role| role.reports_to.is_none()).collect()
    }

    pub fn chain(&self, role: &str) -> Vec<String> {
        let mut chain = vec![role.to_owned()];
        let mut current = self.role(role).ok().and_then(|role| role.reports_to.clone());
        while let Some(id) = current {
            current = self.role(&id).ok().and_then(|role| role.reports_to.clone());
            chain.push(id);
        }
        chain
    }

    pub fn has_authority(&self, by: &str, role: &str) -> bool {
        self.chain(role).iter().any(|id| id == by)
    }

    pub fn common_authority(&self, roles: &[&str]) -> Option<String> {
        let first = roles.first()?;
        let chain = self.chain(first);
        chain.into_iter().find(|candidate| roles.iter().all(|role| self.has_authority(candidate, role)))
    }

    pub fn ceremony(&self) -> Ceremony {
        if let Some(level) = self.project.ceremony {
            return level;
        }
        let phase = self.template().phases.iter().find(|phase| phase.id == self.project.phase);
        phase.and_then(|phase| phase.ceremony).unwrap_or_default()
    }

    pub fn owner_may_accept(&self, requirement: &Requirement) -> bool {
        self.ceremony() != Ceremony::Strict && requirement.priority != Priority::Must
    }

    pub fn needs_product_owner(&self, document: &DesignDocument) -> bool {
        if self.ceremony() == Ceremony::Strict {
            return true;
        }
        document.covers.iter().any(|id| self.requirement(id).is_ok_and(|requirement| requirement.priority == Priority::Must))
    }

    pub fn approver(&self, requirement: &Requirement) -> String {
        if self.owner_may_accept(requirement) == true {
            return requirement.owner.clone();
        }
        let owner = self.role(&requirement.owner).ok();
        let manager = owner.and_then(|role| role.reports_to.clone());
        if requirement.proposed_by == requirement.owner {
            return manager.unwrap_or_else(|| requirement.owner.clone());
        }
        requirement.owner.clone()
    }

    pub fn makers(&self, requirement: &str) -> HashSet<String> {
        let delivered = self.work.iter().filter(|item| item.status != WorkStatus::Open);
        let covering = delivered.filter(|item| item.requirements.iter().any(|id| id == requirement));
        covering.map(|item| item.delivered_by.as_ref().unwrap_or(&item.role).clone()).collect()
    }

    pub fn is_live(requirement: &Requirement) -> bool {
        requirement.status != Status::Rejected
    }

    pub fn is_waived(&self, rule: &str, target: &str) -> bool {
        self.waivers.iter().any(|waiver| waiver.rule == rule && waiver.target == target)
    }

    pub fn resolved(&self, pair: [&str; 2]) -> bool {
        self.decisions.iter().any(|decision| pair.iter().all(|id| decision.resolves.iter().any(|resolved| resolved == id)))
    }
}

// ---------------------------------------------------------------- Team edits

impl Document {
    pub fn set_ceremony(&mut self, ceremony: Option<Ceremony>) {
        self.project.ceremony = ceremony;
    }

    pub fn set_project(&mut self, name: Option<String>, summary: Option<String>, phase: Option<String>) -> Result<()> {
        if let Some(name) = name {
            self.project.name = name;
        }

        if let Some(summary) = summary {
            self.project.summary = summary;
        }

        if let Some(phase) = phase {
            self.project.phase = phase;
        }
        self.validate()
    }

    pub fn set_pillar(&mut self, id: String, statement: String) -> Result<()> {
        let pillar = Pillar { id, statement };
        match self.pillars.iter_mut().find(|existing| existing.id == pillar.id) {
            Some(existing) => *existing = pillar,
            None => self.pillars.push(pillar),
        }
        self.validate()
    }

    pub fn remove_pillar(&mut self, id: &str) -> Result<()> {
        self.pillar(id)?;
        let users: Vec<_> = self.requirements.iter().filter(|requirement| requirement.pillar.as_deref() == Some(id)).map(|requirement| requirement.id.as_str()).collect();
        if users.is_empty() == false {
            return Err(format!("Pillar '{id}' is traced by {}. Retrace them first", users.join(", ")).into());
        }

        self.pillars.retain(|pillar| pillar.id != id);
        Ok(())
    }

    pub fn set_role(&mut self, role: Role) -> Result<()> {
        match self.roles.iter_mut().find(|existing| existing.id == role.id) {
            Some(existing) => *existing = role,
            None => self.roles.push(role),
        }
        self.validate()
    }

    pub fn remove_role(&mut self, id: &str) -> Result<()> {
        self.role(id)?;
        let reports = self.roles.iter().filter(|role| role.reports_to.as_deref() == Some(id)).map(|role| format!("role {}", role.id));
        let owned = self.requirements.iter().filter(|requirement| requirement.owner == id || requirement.proposed_by == id).map(|requirement| format!("requirement {}", requirement.id));
        let assigned = self.work.iter().filter(|item| item.role == id).map(|item| format!("work {}", item.id));
        let documents = self.documents.iter().filter(|document| document.owner == id).map(|document| format!("document {}", document.id));
        let users: Vec<_> = reports.chain(owned).chain(assigned).chain(documents).collect();
        if users.is_empty() == false {
            return Err(format!("Role '{id}' is still referenced by {}. Reassign them first", users.join(", ")).into());
        }

        self.roles.retain(|role| role.id != id);
        Ok(())
    }

    pub fn retire_role(&mut self, id: &str, successor: &str, by: &str, reason: &str) -> Result<()> {
        let retiring = self.role(id)?.clone();
        self.role(successor)?;
        self.role(by)?;
        required_text("Retirement reason", reason)?;
        if id == successor || id == by || !self.has_authority(by, id) || !self.has_authority(by, successor) {
            return Err(format!("Retiring '{id}' requires a different successor and authority over both roles").into());
        }

        let mut candidate = self.clone();
        for role in &mut candidate.roles {
            if role.reports_to.as_deref() == Some(id) {
                role.reports_to = Some(successor.to_owned());
            }
        }
        for requirement in &mut candidate.requirements {
            if requirement.owner == id {
                requirement.owner = successor.to_owned();
            }
        }
        for item in &mut candidate.work {
            if item.role != id {
                continue;
            }
            if item.claim.is_some() || item.status == WorkStatus::Submitted {
                return Err(format!("Resolve the claim or review for work '{}' before retiring '{id}'", item.id).into());
            }
            if item.status == WorkStatus::Accepted && item.delivered_by.is_none() {
                item.delivered_by = Some(id.to_owned());
            }
            item.role = successor.to_owned();
            let note = format!("Transferred from '{id}' to '{successor}' on role retirement: {reason}");
            item.log.push(LogEntry { at: unix_seconds(), by: by.to_owned(), note });
        }
        for document in &mut candidate.documents {
            if document.owner == id {
                document.owner = successor.to_owned();
            }
        }
        for goal in &mut candidate.goals {
            if goal.by == id {
                goal.by = successor.to_owned();
            }
        }
        for lesson in &mut candidate.lessons {
            if lesson.role.as_deref() == Some(id) {
                lesson.role = Some(successor.to_owned());
            }
        }
        for playbook in &mut candidate.playbooks {
            if playbook.role == id {
                playbook.role = successor.to_owned();
            }
        }

        candidate.roles.retain(|role| role.id != id);
        candidate.retired_roles.push(retiring);
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    pub fn waive(&mut self, rule: String, target: String, by: String, reason: String) -> Result<()> {
        self.waivers.retain(|waiver| waiver.rule != rule || waiver.target != target);
        self.waivers.push(Waiver { rule, target, by, reason });
        self.validate()
    }

    pub fn unwaive(&mut self, rule: &str, target: &str) -> Result<()> {
        let before = self.waivers.len();
        self.waivers.retain(|waiver| waiver.rule != rule || waiver.target != target);
        if self.waivers.len() == before {
            return Err(format!("No waiver for {rule} on {target}").into());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- Requirement edits

impl Document {
    pub fn propose(&mut self, by: &str, inputs: Vec<RequirementInput>) -> Result<Vec<String>> {
        self.role(by)?;
        if inputs.is_empty() {
            return Err("Propose at least one requirement".into());
        }

        let mut ids = Vec::new();
        for input in inputs {
            if self.requirements.iter().any(|requirement| requirement.id == input.id) {
                return Err(format!("Requirement '{}' exists. Use update_requirement to refine it", input.id).into());
            }

            ids.push(input.id.clone());
            self.requirements.push(Requirement {
                id: input.id,
                statement: input.statement,
                owner: input.owner,
                pillar: input.pillar,
                parent: input.parent,
                priority: input.priority,
                topics: input.topics,
                acceptance: input.acceptance,
                depends_on: input.depends_on,
                conflicts_with: input.conflicts_with,
                rationale: input.rationale,
                origin: input.origin,
                status: Status::Proposed,
                proposed_by: by.to_owned(),
                ruling_note: String::new(),
                verifications: Vec::new(),
            });
        }
        self.validate()?;
        Ok(ids)
    }

    pub fn update_requirement(&mut self, id: &str, by: &str, patch: RequirementPatch) -> Result<()> {
        let index = self.requirement_index(id)?;
        let owner = self.requirements[index].owner.clone();
        if self.has_authority(by, &owner) == false {
            return Err(format!("'{by}' has no authority over '{owner}'. Propose a refinement instead").into());
        }

        if let Some(new_owner) = &patch.owner {
            if self.has_authority(by, new_owner) == false {
                return Err(format!("'{by}' cannot hand ownership to '{new_owner}' outside its authority").into());
            }
        }

        let requirement = &mut self.requirements[index];
        let content_changed = patch.statement.is_some() || patch.acceptance.is_some();
        apply_patch(requirement, patch);

        if content_changed == true && matches!(requirement.status, Status::Verified | Status::Failed) {
            requirement.status = Status::Accepted;
        }

        if requirement.status == Status::Rejected {
            requirement.status = Status::Proposed;
            requirement.proposed_by = by.to_owned();
        }
        self.validate()
    }

    pub fn rule_on(&mut self, id: &str, by: &str, ruling: Ruling, note: String) -> Result<()> {
        let index = self.requirement_index(id)?;
        let requirement = &self.requirements[index];
        if requirement.status != Status::Proposed {
            return Err(format!("Requirement '{id}' is not awaiting a ruling").into());
        }

        let approver = self.approver(requirement);
        if self.has_authority(by, &approver) == false {
            return Err(format!("'{id}' must be ruled on by '{approver}' or a role above it").into());
        }

        let solo_root = requirement.proposed_by == requirement.owner && approver == requirement.owner;
        if by == requirement.proposed_by && solo_root == false {
            return Err(format!("'{by}' proposed '{id}' and cannot rule on it. Ask '{approver}'").into());
        }

        let self_ruled = by == requirement.owner && requirement.proposed_by == requirement.owner && self.owner_may_accept(requirement);
        let level = self.ceremony();
        let requirement = &mut self.requirements[index];
        requirement.status = match ruling {
            Ruling::Accept => Status::Accepted,
            Ruling::Reject => Status::Rejected,
        };
        requirement.ruling_note = match (self_ruled, note.is_empty()) {
            (true, true) => format!("Accepted by its owner: a {} requirement under the {} process.", render::priority_name(requirement.priority), ceremony_name(level)),
            _ => note,
        };
        Ok(())
    }

    pub fn decide(&mut self, id: String, by: String, statement: String, resolves: Vec<String>, reject: Vec<String>) -> Result<()> {
        if resolves.is_empty() {
            return Err("A decision must resolve at least one requirement".into());
        }

        let owners: Vec<String> = resolves.iter().map(|id| self.requirement(id).map(|requirement| requirement.owner.clone())).collect::<Result<_>>()?;
        let owner_refs: Vec<&str> = owners.iter().map(String::as_str).collect();
        let arbiter = self.common_authority(&owner_refs).ok_or("The requirements have no common authority")?;
        if self.has_authority(&by, &arbiter) == false {
            return Err(format!("This decision belongs to '{arbiter}' or a role above it").into());
        }

        for rejected in &reject {
            if resolves.contains(rejected) == false {
                return Err(format!("'{rejected}' must be listed in resolves to be rejected").into());
            }
        }

        for rejected in &reject {
            let index = self.requirement_index(rejected)?;
            self.requirements[index].status = Status::Rejected;
            self.requirements[index].ruling_note = format!("Rejected by decision {id}");
        }

        self.decisions.push(Decision { id, by, statement, resolves });
        self.validate()
    }

    pub fn verify(&mut self, id: &str, verification: Verification) -> Result<()> {
        self.role(&verification.by)?;
        let index = self.requirement_index(id)?;
        let requirement = &self.requirements[index];
        if matches!(requirement.status, Status::Proposed | Status::Rejected) {
            return Err(format!("Requirement '{id}' must be accepted before verification").into());
        }

        if requirement.acceptance.is_empty() {
            return Err(format!("Requirement '{id}' has no acceptance criteria to verify against").into());
        }

        if self.makers(id).contains(&verification.by) {
            return Err(format!("'{}' delivered work for '{id}' and cannot verify it", verification.by).into());
        }

        if verification.verdict == Verdict::Pass && verification.evidence.is_empty() {
            return Err("A pass needs evidence for the acceptance criteria".into());
        }

        if let Some(work) = &verification.work {
            let item = &self.work[self.work_index(work)?];
            if item.requirements.iter().any(|requirement| requirement == id) == false {
                return Err(format!("Work '{work}' does not cover requirement '{id}'").into());
            }

            if verification.verdict == Verdict::Pass && item.status == WorkStatus::Open {
                return Err(format!("Work '{work}' must be submitted before it can pass verification").into());
            }
        }

        let requirement = &mut self.requirements[index];
        requirement.status = match verification.verdict {
            Verdict::Pass => Status::Verified,
            Verdict::Fail => Status::Failed,
        };
        requirement.verifications.push(verification);
        self.validate()
    }
}

fn apply_patch(requirement: &mut Requirement, patch: RequirementPatch) {
    if let Some(statement) = patch.statement {
        requirement.statement = statement;
    }

    if let Some(owner) = patch.owner {
        requirement.owner = owner;
    }

    if let Some(pillar) = patch.pillar {
        requirement.pillar = Some(pillar).filter(|id| id.is_empty() == false);
    }

    if let Some(parent) = patch.parent {
        requirement.parent = Some(parent).filter(|id| id.is_empty() == false);
    }

    if let Some(priority) = patch.priority {
        requirement.priority = priority;
    }

    if let Some(topics) = patch.topics {
        requirement.topics = topics;
    }

    if let Some(acceptance) = patch.acceptance {
        requirement.acceptance = acceptance;
    }

    if let Some(depends_on) = patch.depends_on {
        requirement.depends_on = depends_on;
    }

    if let Some(conflicts_with) = patch.conflicts_with {
        requirement.conflicts_with = conflicts_with;
    }

    if let Some(rationale) = patch.rationale {
        requirement.rationale = rationale;
    }
}

// ---------------------------------------------------------------- Design documents

pub fn requirement_fingerprint(requirement: &Requirement) -> String {
    let mut text = requirement.statement.clone();
    for criterion in &requirement.acceptance {
        text.push('\n');
        text.push_str(&criterion.text);
    }
    content_hash(&text)
}

pub fn read_document_file(project: &Path, location: &str) -> Result<Option<String>> {
    let path = project.join(project_relative(location)?);
    read_existing(&path)
}

impl Document {
    pub fn design_document(&self, id: &str) -> Result<&DesignDocument> {
        let found = self.documents.iter().find(|document| document.id == id);
        found.ok_or_else(|| format!("Unknown document '{id}'").into())
    }

    fn document_index(&self, id: &str) -> Result<usize> {
        let found = self.documents.iter().position(|document| document.id == id);
        found.ok_or_else(|| format!("Unknown document '{id}'").into())
    }

    pub fn link_document(&mut self, input: DocumentInput) -> Result<DocumentStatus> {
        let existing = self.documents.iter().position(|document| document.id == input.id);
        let Some(index) = existing else {
            self.documents.push(DesignDocument { id: input.id, title: input.title, owner: input.owner, kind: input.kind, purpose: input.purpose, location: input.location, covers: input.covers, summary: input.summary, preview: input.preview, work: input.work, status: DocumentStatus::Draft, reviews: Vec::new(), owner_notes: String::new(), auto_approved: false, approved_against: BTreeMap::new() });
            self.validate()?;
            return Ok(DocumentStatus::Draft);
        };

        let document = &mut self.documents[index];
        let moved = document.kind != input.kind || document.location != input.location || document.covers != input.covers || document.purpose != input.purpose;
        document.title = input.title;
        document.purpose = input.purpose;
        document.owner = input.owner;
        document.kind = input.kind;
        document.location = input.location;
        document.covers = input.covers;
        document.summary = input.summary;
        document.preview = input.preview;
        document.work = input.work;

        if moved == true {
            document.status = DocumentStatus::Draft;
            document.approved_against.clear();
        }

        let status = document.status;
        self.validate()?;
        Ok(status)
    }

    pub fn unlink_document(&mut self, id: &str) -> Result<()> {
        let index = self.document_index(id)?;
        self.documents.remove(index);
        Ok(())
    }

    pub fn review_document(&mut self, project: &Path, id: &str, by: &str, ruling: Ruling, notes: String) -> Result<DocumentStatus> {
        self.role(by)?;
        let index = self.document_index(id)?;
        if self.documents[index].purpose.needs_approval() == false {
            return Err(format!("'{id}' is a reference or canon document and needs no review").into());
        }

        if self.documents[index].owner == by {
            return Err(format!("'{by}' owns '{id}' and cannot review it").into());
        }

        let settle = ruling == Ruling::Accept && self.needs_product_owner(&self.documents[index]) == false;
        let snapshot = if settle { self.approval_snapshot(project, &self.documents[index])? } else { BTreeMap::new() };
        let document = &mut self.documents[index];
        document.status = match (ruling, settle) {
            (Ruling::Accept, true) => DocumentStatus::Approved,
            (Ruling::Accept, false) => DocumentStatus::Reviewed,
            (Ruling::Reject, _) => DocumentStatus::Draft,
        };
        document.auto_approved = settle;
        document.approved_against = snapshot;
        document.reviews.push(DocumentReview { by: by.to_owned(), ruling, notes });
        Ok(document.status)
    }

    pub fn approve_document(&mut self, project: &Path, id: &str, ruling: Ruling, notes: String) -> Result<DocumentStatus> {
        let index = self.document_index(id)?;
        if self.documents[index].purpose.needs_approval() == false {
            return Err(format!("'{id}' is a reference or canon document and needs no approval").into());
        }

        if self.documents[index].status != DocumentStatus::Reviewed {
            return Err(format!("'{id}' must be reviewed by a team role before the product owner rules on it").into());
        }

        let mut snapshot = BTreeMap::new();
        if ruling == Ruling::Accept {
            snapshot = self.approval_snapshot(project, &self.documents[index])?;
        }

        let document = &mut self.documents[index];
        document.owner_notes = notes;
        document.auto_approved = false;
        document.approved_against = snapshot;
        document.status = match ruling {
            Ruling::Accept => DocumentStatus::Approved,
            Ruling::Reject => DocumentStatus::Draft,
        };
        Ok(document.status)
    }

    pub fn approval_snapshot(&self, project: &Path, document: &DesignDocument) -> Result<BTreeMap<String, String>> {
        let mut snapshot = BTreeMap::new();
        for id in &document.covers {
            let requirement = self.requirement(id)?;
            snapshot.insert(format!("requirement:{id}"), requirement_fingerprint(requirement));
        }

        if document.kind == DocumentKind::File {
            let text = read_document_file(project, &document.location)?.ok_or_else(|| format!("'{}' does not exist yet", document.location))?;
            snapshot.insert("file".into(), content_hash(&text));
        }
        Ok(snapshot)
    }

    pub(crate) fn approval_drift(&self, document: &DesignDocument, file_text: Option<&str>) -> Vec<String> {
        let mut changes = Vec::new();
        for id in &document.covers {
            let key = format!("requirement:{id}");
            let current = self.requirement(id).ok();
            let rejected = current.is_some_and(|requirement| requirement.status == Status::Rejected);
            let fingerprint = current.map(requirement_fingerprint);
            if rejected == true || document.approved_against.get(&key) != fingerprint.as_ref() {
                changes.push(format!("requirement {id}"));
            }
        }

        if document.kind == DocumentKind::File && document.approved_against.get("file") != file_text.map(content_hash).as_ref() {
            changes.push(format!("the file {}", document.location));
        }

        if document.auto_approved && self.needs_product_owner(document) {
            changes.push("the approval policy".to_owned());
        }
        changes
    }
}

// ---------------------------------------------------------------- Lessons

impl Document {
    pub fn lesson_target(&self, lesson: &Lesson) -> Option<String> {
        if let Some(role) = &lesson.role {
            return Some(role.clone());
        }
        self.root_roles().first().map(|role| role.id.clone())
    }

    pub fn lesson_approver(&self, lesson: &Lesson) -> Option<String> {
        let target = self.lesson_target(lesson)?;
        if lesson.proposed_by != target {
            return Some(target);
        }
        let manager = self.role(&target).ok().and_then(|role| role.reports_to.clone());
        Some(manager.unwrap_or(target))
    }

    pub fn propose_lesson(&mut self, by: &str, input: LessonInput) -> Result<()> {
        self.role(by)?;
        if self.lessons.iter().any(|lesson| lesson.id == input.id) {
            return Err(format!("Lesson '{}' exists", input.id).into());
        }

        let from_owner = input.source.as_deref().and_then(|source| source.strip_prefix("document:")).and_then(|id| self.documents.iter().find(|document| document.id == id)).is_some_and(|document| document.owner_notes.is_empty() == false);
        let automatic = from_owner && self.ceremony() == Ceremony::Light;
        let status = if automatic { LessonStatus::Accepted } else { LessonStatus::Proposed };
        let ruling_note = if automatic { "Accepted automatically: it comes from product owner feedback, under the light process.".to_owned() } else { String::new() };
        self.lessons.push(Lesson { id: input.id, guidance: input.guidance, why: input.why, kind: input.kind, role: input.role, method: input.method, portable: input.portable, source: input.source, status, proposed_by: by.to_owned(), ruling_note });
        self.validate()
    }

    fn lesson_index(&self, id: &str) -> Result<usize> {
        let found = self.lessons.iter().position(|lesson| lesson.id == id);
        found.ok_or_else(|| format!("Unknown lesson '{id}'").into())
    }

    pub fn decide_lesson(&mut self, id: &str, by: &str, ruling: Ruling, note: String) -> Result<LessonStatus> {
        let index = self.lesson_index(id)?;
        let lesson = &self.lessons[index];
        if lesson.status != LessonStatus::Proposed {
            return Err(format!("Lesson '{id}' is not awaiting a ruling").into());
        }

        let approver = self.lesson_approver(lesson).ok_or("The team has no roles to rule on lessons")?;
        if self.has_authority(by, &approver) == false {
            return Err(format!("Lesson '{id}' must be ruled on by '{approver}' or a role above it").into());
        }

        let solo_root = approver == lesson.proposed_by;
        if by == lesson.proposed_by && solo_root == false {
            return Err(format!("'{by}' proposed '{id}' and cannot rule on it. Ask '{approver}'").into());
        }

        let lesson = &mut self.lessons[index];
        lesson.status = match ruling {
            Ruling::Accept => LessonStatus::Accepted,
            Ruling::Reject => LessonStatus::Retired,
        };
        lesson.ruling_note = note;
        Ok(lesson.status)
    }

    pub fn retire_lesson(&mut self, id: &str, by: &str, reason: String) -> Result<()> {
        let index = self.lesson_index(id)?;
        let target = self.lesson_target(&self.lessons[index]).ok_or("The team has no roles")?;
        if self.has_authority(by, &target) == false {
            return Err(format!("'{by}' has no authority over '{target}'").into());
        }

        required_text("Retirement reason", &reason)?;
        let lesson = &mut self.lessons[index];
        lesson.status = LessonStatus::Retired;
        lesson.ruling_note = reason;
        Ok(())
    }

    pub fn playbook_lessons(&self, role: &str, method: Option<&str>) -> Vec<&Lesson> {
        let applies = |lesson: &&Lesson| lesson.status == LessonStatus::Accepted && lesson.role.as_deref().is_none_or(|target| target == role) && lesson.method.as_deref() == method;
        self.lessons.iter().filter(applies).collect()
    }

    pub fn playbook(&self, role: &str, method: Option<&str>) -> Option<&Playbook> {
        self.playbooks.iter().find(|playbook| playbook.role == role && playbook.method.as_deref() == method)
    }

    pub fn playbook_changes(&self, playbook: &Playbook) -> usize {
        let current: BTreeMap<String, String> = self.playbook_lessons(&playbook.role, playbook.method.as_deref()).into_iter().map(|lesson| (lesson.id.clone(), lesson_fingerprint(lesson))).collect();
        let added_or_changed = current.iter().filter(|(id, print)| playbook.based_on.get(*id) != Some(print)).count();
        let removed = playbook.based_on.keys().filter(|id| current.contains_key(*id) == false).count();
        added_or_changed + removed
    }

    pub fn write_playbook(&mut self, by: &str, role: &str, method: Option<String>, lines: Vec<String>, lessons: Vec<String>) -> Result<PlaybookStatus> {
        self.role(by)?;
        self.role(role)?;
        if self.has_authority(by, role) == false {
            return Err(format!("'{by}' cannot write the playbook for '{role}'").into());
        }

        let mut based_on = BTreeMap::new();
        for id in &lessons {
            let lesson = self.lessons.iter().find(|lesson| &lesson.id == id).ok_or_else(|| format!("Unknown lesson '{id}'"))?;
            let fits = lesson.status == LessonStatus::Accepted && lesson.role.as_deref().is_none_or(|target| target == role) && lesson.method == method;
            if fits == false {
                return Err(format!("Lesson '{id}' is not an accepted lesson for {role}{}", method.as_deref().map(|value| format!(" using {value}")).unwrap_or_default()).into());
            }
            based_on.insert(id.clone(), lesson_fingerprint(lesson));
        }

        let own = by == role && self.ceremony() != Ceremony::Strict;
        let root = self.role(role).is_ok_and(|found| found.reports_to.is_none());
        let status = if own || root { PlaybookStatus::Accepted } else { PlaybookStatus::Proposed };
        let playbook = Playbook { role: role.to_owned(), method: method.clone(), lines, based_on, status, written_by: by.to_owned(), ruling_note: String::new() };
        self.playbooks.retain(|existing| existing.role != role || existing.method != method);
        self.playbooks.push(playbook);
        self.validate()?;
        Ok(status)
    }

    pub fn decide_playbook(&mut self, role: &str, method: Option<&str>, by: &str, ruling: Ruling, note: String) -> Result<()> {
        let index = self.playbooks.iter().position(|playbook| playbook.role == role && playbook.method.as_deref() == method).ok_or("No playbook for that role and method")?;
        if self.playbooks[index].status != PlaybookStatus::Proposed {
            return Err("That playbook is not awaiting a ruling".into());
        }

        let manager = self.role(role)?.reports_to.clone().unwrap_or_else(|| role.to_owned());
        if self.has_authority(by, &manager) == false || by == self.playbooks[index].written_by {
            return Err(format!("The playbook must be ruled on by '{manager}' or a role above it, not its writer").into());
        }

        if ruling == Ruling::Reject {
            self.playbooks.remove(index);
            return Ok(());
        }
        self.playbooks[index].status = PlaybookStatus::Accepted;
        self.playbooks[index].ruling_note = note;
        Ok(())
    }

    pub fn lessons_for(&self, role: &str, method: Option<&str>) -> Vec<&Lesson> {
        let applies = |lesson: &&Lesson| {
            let role_fits = lesson.role.as_deref().is_none_or(|target| target == role);
            let method_fits = lesson.method.as_deref().is_none_or(|target| Some(target) == method);
            lesson.status == LessonStatus::Accepted && role_fits && method_fits
        };
        self.lessons.iter().filter(applies).collect()
    }
}

// ---------------------------------------------------------------- Agent export

pub struct ExportPlan {
    pub write: Vec<(String, String)>,
    pub delete: Vec<String>,
    pub unchanged: Vec<String>,
    pub kept_modified: Vec<String>,
}

pub const WORKSPACE_FILES: [&str; 2] = ["CLAUDE.md", "AGENTS.md"];
const BLOCK_BEGIN: &str = "<!-- atk-agents:begin -->";
const BLOCK_END: &str = "<!-- atk-agents:end -->";

fn existing_block(text: &str) -> Option<(usize, usize)> {
    let start = text.find(BLOCK_BEGIN)?;
    let end = text[start..].find(BLOCK_END)? + start + BLOCK_END.len();
    Some((start, end))
}

fn merge_block(current: Option<&str>, block: &str) -> String {
    let Some(current) = current else {
        return format!("{block}\n");
    };

    if let Some((start, end)) = existing_block(current) {
        return format!("{}{block}{}", &current[..start], &current[end..]);
    }

    let separator = if current.is_empty() { "" } else if current.ends_with("\n\n") { "" } else if current.ends_with('\n') { "\n" } else { "\n\n" };
    format!("{current}{separator}{block}\n")
}

impl Document {
    pub fn plan_export(&mut self, project: &Path, session: &str, overwrite: bool) -> Result<ExportPlan> {
        let files = agent_files(self);
        let mut plan = ExportPlan { write: Vec::new(), delete: Vec::new(), unchanged: Vec::new(), kept_modified: Vec::new() };
        let mut conflicts = Vec::new();
        let block = format!("{BLOCK_BEGIN}\n{}{BLOCK_END}", workspace_instructions(self, session));
        let mut block_records = Vec::new();
        for path in WORKSPACE_FILES {
            let current = read_existing(&project.join(path))?;
            let record_key = format!("{path}#atk-agents");
            let found = current.as_deref().and_then(|text| existing_block(text).map(|(start, end)| text[start..end].to_owned()));
            if found.as_deref() == Some(block.as_str()) {
                plan.unchanged.push(path.to_owned());
                block_records.push(record_key);
                continue;
            }

            let edited = found.as_ref().is_some_and(|existing| self.exports.get(&record_key) != Some(&content_hash(existing)));
            if edited == true && overwrite == false {
                conflicts.push(format!("{path} (the atk-agents section)"));
                continue;
            }

            plan.write.push((path.to_owned(), merge_block(current.as_deref(), &block)));
            block_records.push(record_key);
        }

        for (path, content) in files.iter() {
            let current = read_existing(&project.join(path))?;
            let expected = content_hash(content);
            let Some(current) = current else {
                plan.write.push((path.clone(), content.clone()));
                continue;
            };

            let current_hash = content_hash(&current);
            if current_hash == expected {
                plan.unchanged.push(path.clone());
                continue;
            }

            let ours = self.exports.get(path) == Some(&current_hash);
            if ours == false && overwrite == false {
                conflicts.push(path.clone());
                continue;
            }
            plan.write.push((path.clone(), content.clone()));
        }

        if conflicts.is_empty() == false {
            return Err(format!("These agent files were edited outside atk-agents or were not written by it: {}. Move the edits into the role (set_role claude/codex settings or mission), or export with \"overwrite\":true to replace them", conflicts.join(", ")).into());
        }

        let retired: Vec<_> = self.exports.iter().filter(|(path, _)| path.ends_with("#atk-agents") == false && files.iter().any(|(expected, _)| expected == *path) == false).map(|(path, hash)| (path.clone(), hash.clone())).collect();
        for (path, hash) in retired {
            match read_existing(&project.join(&path))? {
                Some(current) if content_hash(&current) == hash => plan.delete.push(path.clone()),
                Some(_) => plan.kept_modified.push(path.clone()),
                None => {}
            }
            self.exports.remove(&path);
        }

        for (path, content) in &files {
            self.exports.insert(path.clone(), content_hash(content));
        }

        for key in block_records {
            self.exports.insert(key, content_hash(&block));
        }
        Ok(plan)
    }
}

impl ExportPlan {
    pub fn apply(&self, project: &Path) -> Result<()> {
        for (path, content) in &self.write {
            let target = project.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(target, content)?;
        }

        for path in &self.delete {
            fs::remove_file(project.join(path))?;
        }
        Ok(())
    }
}

fn read_existing(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

// ---------------------------------------------------------------- Work edits

pub(crate) enum GoalClosureBlocker<'a> {
    NoWork,
    Unassigned(&'a Deliverable),
    Unaccepted(&'a WorkItem),
    Dependencies(&'a WorkItem, Vec<String>),
    StaleEvidence(&'a WorkItem, Vec<EvidenceIssue>),
    Verification(&'a Requirement),
    Approval(&'a DesignDocument),
}

impl GoalClosureBlocker<'_> {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::NoWork => "no assigned work".to_owned(),
            Self::Unassigned(deliverable) => format!("required deliverable '{}' is unassigned", deliverable.id),
            Self::Unaccepted(work) => format!("work '{}' has not been accepted", work.id),
            Self::Dependencies(work, blockers) => format!("work '{}' still waits for {}", work.id, blockers.join(", ")),
            Self::StaleEvidence(work, issues) => {
                let reasons: Vec<_> = issues.iter().map(EvidenceIssue::message).collect();
                format!("work '{}' needs current evidence: {}", work.id, reasons.join(", "))
            }
            Self::Verification(requirement) => format!("requirement '{}' needs an independent passing verification for this goal", requirement.id),
            Self::Approval(document) => format!("design '{}' needs current approval", document.id),
        }
    }

    fn summary(&self) -> Value {
        let mut reply = match self {
            Self::NoWork => json!({"kind":"no_work"}),
            Self::Unassigned(deliverable) => json!({"kind":"unassigned_deliverable","deliverable":deliverable.id}),
            Self::Unaccepted(work) => json!({"kind":"unaccepted_work","work":work.id}),
            Self::Dependencies(work, blocked_by) => json!({"kind":"work_dependencies","work":work.id,"blocked_by":blocked_by}),
            Self::StaleEvidence(work, evidence) => json!({"kind":"stale_evidence","work":work.id,"evidence":evidence}),
            Self::Verification(requirement) => json!({"kind":"verification","requirement":requirement.id}),
            Self::Approval(document) => json!({"kind":"approval","document":document.id}),
        };
        reply["message"] = json!(self.message());
        reply
    }
}

impl Document {
    pub fn goal_readiness(&self, project: &Path, id: &str) -> Result<Value> {
        let goal = self.goal(id)?;
        let mut runnable = Vec::new();
        let mut review_blockers = Vec::new();
        let mut blocked_work = Vec::new();
        let mut close_blockers = Vec::new();
        if goal.status == GoalStatus::Open {
            for item in self.work.iter().filter(|item| item.goal.as_deref() == Some(id) && item.status != WorkStatus::Accepted) {
                let (work, deliverables) = self.unsettled_dependencies(item);
                let evidence = self.evidence_blockers(project, item);
                if work.is_empty() && deliverables.is_empty() && evidence.is_empty() {
                    if item.status == WorkStatus::Open && item.claim.is_none() {
                        runnable.push(&item.id);
                    }
                } else {
                    let blocked_by: Vec<_> = work.iter().map(|id| json!({"work":id})).chain(deliverables.iter().map(|id| json!({"deliverable":id}))).collect();
                    let mut entry = json!({"work":item.id,"blocked_by":blocked_by});
                    if evidence.is_empty() == false {
                        entry["evidence"] = json!(evidence);
                    }
                    blocked_work.push(entry);
                }

                if item.status == WorkStatus::Open && self.work_reviewer(item).is_none() {
                    review_blockers.push(json!({"work":item.id,"blocker":"no_independent_reviewer"}));
                }
            }
            close_blockers = self.checked_goal_closure_blockers(project, goal).iter().map(GoalClosureBlocker::summary).collect();
        }
        let pending_reviews = if goal.status == GoalStatus::Open { self.pending_work_reviews_in_project(project, Some(id)) } else { Vec::new() };
        let mut result = json!({"goal":id,"status":goal.status,"runnable":runnable,"pending_reviews":pending_reviews,"review_blockers":review_blockers,"blocked_work":blocked_work,"close_blockers":close_blockers});
        let claimed_work = self.claimed_work(Some(id));
        if claimed_work.is_empty() == false {
            result["claimed_work"] = json!(claimed_work);
        }
        Ok(result)
    }

    pub fn claimed_work(&self, goal: Option<&str>) -> Vec<Value> {
        let work = self.work.iter().filter(|item| goal.is_none() || item.goal.as_deref() == goal);
        work.filter_map(|item| item.claim.as_ref().map(|claim| json!({"work":item.id,"worker":claim.worker,"at":claim.at}))).collect()
    }

    pub fn pending_work_reviews(&self, goal: Option<&str>) -> Vec<Value> {
        self.pending_work_reviews_in_project(Path::new("."), goal)
    }

    pub fn pending_work_reviews_in_project(&self, project: &Path, goal: Option<&str>) -> Vec<Value> {
        let pending = self.work.iter().filter(|item| item.status == WorkStatus::Submitted && (goal.is_none() || item.goal.as_deref() == goal));
        pending.map(|item| {
            let Some(actor) = self.work_reviewer(item) else {
                return json!({"work":item.id,"blocker":"no_independent_reviewer"});
            };

            let blocked_by = self.blockers(item);
            if blocked_by.is_empty() == false {
                return json!({"work":item.id,"actor":actor,"blocker":"unaccepted_dependencies","blocked_by":blocked_by});
            }
            let mut evidence = item.file_evidence_issues(project);
            evidence.extend(self.evidence_blockers(project, item));
            if evidence.is_empty() == false {
                return json!({"work":item.id,"actor":actor,"blocker":"stale_evidence","evidence":evidence});
            }
            json!({"work":item.id,"actor":actor})
        }).collect()
    }

    pub fn create_goal(&mut self, id: String, kind: String, statement: String, by: String) -> Result<()> {
        if self.goals.iter().any(|goal| goal.id == id) {
            return Err(format!("Goal '{id}' exists").into());
        }

        self.goals.push(Goal { id, kind, statement, by, status: GoalStatus::Open, note: String::new() });
        self.validate()
    }

    pub(crate) fn goal_closure_blockers(&self, project: &Path, goal: &Goal) -> Vec<GoalClosureBlocker<'_>> {
        let work: Vec<_> = self.work.iter().filter(|item| item.goal.as_deref() == Some(goal.id.as_str())).collect();
        let mut blockers = Vec::new();
        if let Some(kind) = self.template().goal_kind(&goal.kind) {
            for deliverable in &kind.deliverables {
                let assigned = work.iter().any(|item| item.deliverable.as_deref() == Some(deliverable.id.as_str()));
                let target = format!("goal:{}/{}", goal.id, deliverable.id);
                if assigned == false && self.is_waived("goal.plan", &target) == false {
                    blockers.push(GoalClosureBlocker::Unassigned(deliverable));
                }
            }
        } else if work.is_empty() {
            blockers.push(GoalClosureBlocker::NoWork);
        }

        for item in &work {
            if item.status != WorkStatus::Accepted {
                blockers.push(GoalClosureBlocker::Unaccepted(item));
                continue;
            }

            let dependencies = self.blockers(item);
            if dependencies.is_empty() == false {
                blockers.push(GoalClosureBlocker::Dependencies(item, dependencies));
            }
        }

        let scoped: HashSet<_> = work.iter().flat_map(|item| &item.requirements).collect();
        for requirement in &self.requirements {
            let required = scoped.contains(&requirement.id) && requirement.priority == Priority::Must && Self::is_live(requirement) && requirement.acceptance.is_empty() == false;
            if required == false {
                continue;
            }

            let current_pass = requirement.verifications.last().is_some_and(|verification| {
                let goal_work = verification.work.as_deref().is_none_or(|id| work.iter().any(|item| item.id == id && item.requirements.contains(&requirement.id)));
                verification.verdict == Verdict::Pass && verification.evidence.is_empty() == false && goal_work
            });
            if requirement.status != Status::Verified || current_pass == false {
                blockers.push(GoalClosureBlocker::Verification(requirement));
            }
        }

        for document in &self.documents {
            let goal_work = document.work.as_deref().is_some_and(|id| work.iter().any(|item| item.id == id));
            if goal_work == false || document.purpose.needs_approval() == false {
                continue;
            }

            if document.status != DocumentStatus::Approved {
                blockers.push(GoalClosureBlocker::Approval(document));
                continue;
            }

            let file_text = if document.kind == DocumentKind::File { read_document_file(project, &document.location).ok().flatten() } else { None };
            let file_missing = document.kind == DocumentKind::File && file_text.is_none();
            if file_missing || self.approval_drift(document, file_text.as_deref()).is_empty() == false {
                blockers.push(GoalClosureBlocker::Approval(document));
            }
        }
        blockers
    }

    fn checked_goal_closure_blockers(&self, project: &Path, goal: &Goal) -> Vec<GoalClosureBlocker<'_>> {
        let mut blockers = self.goal_closure_blockers(project, goal);
        for item in self.work.iter().filter(|item| item.goal.as_deref() == Some(goal.id.as_str())) {
            let mut evidence = item.file_evidence_issues(project);
            evidence.extend(self.evidence_blockers(project, item));
            if evidence.is_empty() == false {
                blockers.push(GoalClosureBlocker::StaleEvidence(item, evidence));
            }
        }
        blockers
    }

    /// Close a goal using the current working directory to resolve project files.
    pub fn close_goal(&mut self, id: &str, by: &str, note: String) -> Result<()> {
        self.close_goal_in_project(Path::new("."), id, by, note)
    }

    pub fn close_goal_in_project(&mut self, project: &Path, id: &str, by: &str, note: String) -> Result<()> {
        let goal = self.goal(id)?;
        if self.has_authority(by, &goal.by) == false {
            return Err(format!("'{by}' has no authority over '{}', who leads this goal", goal.by).into());
        }

        if goal.status != GoalStatus::Closed {
            let blockers = self.checked_goal_closure_blockers(project, goal);
            if blockers.is_empty() == false {
                let reasons: Vec<_> = blockers.iter().map(GoalClosureBlocker::message).collect();
                return Err(format!("Goal '{id}' cannot close: {}", reasons.join("; ")).into());
            }
        }

        let index = self.goals.iter().position(|goal| goal.id == id).expect("goal exists");
        self.goals[index].status = GoalStatus::Closed;
        self.goals[index].note = note;
        Ok(())
    }

    pub fn delete_goal(&mut self, id: &str, by: &str) -> Result<Vec<String>> {
        let goal = self.goal(id)?;
        if self.has_authority(by, &goal.by) == false {
            return Err(format!("'{by}' has no authority over '{}', who leads this goal", goal.by).into());
        }

        let deleted: Vec<_> = self.work.iter()
            .filter(|item| item.goal.as_deref() == Some(id))
            .map(|item| item.id.clone())
            .collect();
        self.remove_work_items(&deleted, Some(id));
        self.goals.retain(|goal| goal.id != id);
        Ok(deleted)
    }

    pub fn delete_work(&mut self, id: &str, by: &str) -> Result<()> {
        let item = &self.work[self.work_index(id)?];
        if self.has_authority(by, &item.role) == false {
            return Err(format!("'{by}' has no authority over '{}', who owns work '{id}'", item.role).into());
        }

        self.remove_work_items(&[id.to_owned()], None);
        Ok(())
    }

    fn remove_work_items(&mut self, ids: &[String], goal: Option<&str>) {
        let removed: HashSet<_> = ids.iter().map(String::as_str).collect();
        self.work.retain(|item| removed.contains(item.id.as_str()) == false);
        for item in &mut self.work {
            item.depends_on.retain(|id| removed.contains(id.as_str()) == false);
            item.handoff_evidence.retain(|evidence| removed.contains(evidence.work.as_str()) == false);
            for review in &mut item.prior_evidence_reviews {
                review.handoffs.retain(|evidence| removed.contains(evidence.work.as_str()) == false);
            }
        }

        for document in &mut self.documents {
            if document.work.as_deref().is_some_and(|id| removed.contains(id)) {
                document.work = None;
            }
        }

        let references_deleted_work = |verification: &Verification| {
            verification.work.as_deref().is_some_and(|id| removed.contains(id))
        };
        for requirement in &mut self.requirements {
            if requirement.verifications.last().is_some_and(references_deleted_work)
                && matches!(requirement.status, Status::Verified | Status::Failed)
            {
                requirement.status = Status::Accepted;
            }
            requirement.verifications.retain(|verification| references_deleted_work(verification) == false);
        }

        let removed_target = |target: &str| {
            let base = target.split('/').next().unwrap_or(target);
            base.strip_prefix("work:").is_some_and(|id| removed.contains(id))
                || base.strip_prefix("goal:").is_some_and(|id| Some(id) == goal)
        };
        self.waivers.retain(|waiver| removed_target(&waiver.target) == false);
        for lesson in &mut self.lessons {
            if lesson.source.as_deref().is_some_and(removed_target) {
                lesson.source = None;
            }
        }
    }

    pub fn assign(&mut self, input: WorkInput) -> Result<()> {
        let WorkInput { id, role, task, requirements, goal, deliverable, method, depends_on } = input;
        if self.work.iter().any(|item| item.id == id) {
            return Err(format!("Work item '{id}' exists").into());
        }

        if let Some(goal_id) = &goal {
            if self.goal(goal_id)?.status == GoalStatus::Closed {
                return Err(format!("Goal '{goal_id}' is closed").into());
            }
        }

        let spec = match (&goal, &deliverable) {
            (Some(goal_id), Some(deliverable_id)) => Some(self.deliverable(goal_id, deliverable_id).ok_or_else(|| format!("Goal '{goal_id}' has no deliverable '{deliverable_id}'"))?),
            _ => None,
        };
        if let Some(spec) = spec {
            if spec.involves(&role) == false {
                let mut allowed = vec![spec.owner.clone()];
                allowed.extend(spec.contributors.iter().cloned());
                return Err(format!("'{}' is delivered by {}; '{role}' is not responsible for it", spec.title, allowed.join(" or ")).into());
            }
        }
        let method = method.or_else(|| spec.map(|spec| spec.method.clone()));

        for requirement in &requirements {
            let status = self.requirement(requirement)?.status;
            if matches!(status, Status::Proposed | Status::Rejected) {
                return Err(format!("Requirement '{requirement}' is not accepted. Rule on it before assigning work").into());
            }
        }

        self.work.push(WorkItem { id, role, delivered_by: None, task, requirements, goal, deliverable, method, depends_on, status: WorkStatus::Open, claim: None, summary: String::new(), evidence: Vec::new(), evidence_files: Vec::new(), handoff_evidence: Vec::new(), prior_evidence_reviews: Vec::new(), reviewed_by: None, review_notes: String::new(), log: Vec::new(), checkpoint: None });
        self.validate()
    }

    pub fn reassign_work(&mut self, id: &str, role: &str, by: &str, reason: &str) -> Result<()> {
        self.role(role)?;
        required_text("Reassignment reason", reason)?;
        let index = self.work_index(id)?;
        let item = &self.work[index];
        if !self.has_authority(by, &item.role) || !self.has_authority(by, role) {
            return Err(format!("'{by}' must have authority over '{}' and '{role}'", item.role).into());
        }

        if item.status != WorkStatus::Open || item.claim.is_some() {
            return Err(format!("Work item '{id}' must be open and unclaimed to reassign it").into());
        }

        if let (Some(goal), Some(deliverable)) = (&item.goal, &item.deliverable) {
            if self.deliverable(goal, deliverable).is_some_and(|spec| !spec.involves(role)) {
                return Err(format!("'{role}' is not responsible for deliverable '{deliverable}'").into());
            }
        }

        if item.role == role {
            return Ok(());
        }

        let previous_role = std::mem::replace(&mut self.work[index].role, role.to_owned());
        if let Err(error) = self.validate() {
            self.work[index].role = previous_role;
            return Err(error);
        }

        let note = format!("Reassigned from '{previous_role}' to '{role}': {reason}");
        self.work[index].log.push(LogEntry { at: unix_seconds(), by: by.to_owned(), note });
        Ok(())
    }

    pub fn claim_work(&mut self, project: &Path, id: &str, worker: String) -> Result<()> {
        if valid_id(&worker) == false {
            return Err("Worker IDs allow lowercase letters, digits and hyphens, up to 64 characters".into());
        }

        let index = self.work_index(id)?;
        let item = &self.work[index];
        if item.status != WorkStatus::Open {
            return Err(format!("Work item '{id}' is not open").into());
        }

        let mut blockers = self.blockers(item);
        blockers.extend(self.evidence_blockers(project, item).iter().map(EvidenceIssue::message));
        if blockers.is_empty() == false {
            return Err(format!("Cannot claim work '{id}' while it waits for {}", blockers.join(", ")).into());
        }

        if let Some(claim) = &item.claim {
            if claim.worker != worker {
                return Err(format!("Work item '{id}' is already claimed by '{}'", claim.worker).into());
            }
            return Ok(());
        }

        self.work[index].claim = Some(WorkClaim { worker, at: unix_seconds() });
        Ok(())
    }

    pub fn release_work(&mut self, id: &str, worker: &str, by: Option<&str>, reason: Option<String>) -> Result<bool> {
        let index = self.work_index(id)?;
        let item = &self.work[index];
        if let Some(by) = by {
            if self.has_authority(by, &item.role) == false {
                return Err(format!("'{by}' has no authority over '{}', who owns work '{id}'", item.role).into());
            }
            required_text("Recovery reason", reason.as_deref().unwrap_or_default())?;
        }

        let Some(claim) = &item.claim else {
            return Ok(false);
        };
        if claim.worker != worker {
            return Err(format!("Work item '{id}' is claimed by '{}', not '{worker}'", claim.worker).into());
        }

        let item = &mut self.work[index];
        item.claim = None;
        if let Some(reason) = reason {
            let by = by.unwrap_or(&item.role).to_owned();
            let note = format!("Released claim held by '{worker}': {reason}");
            item.log.push(LogEntry { at: unix_seconds(), by, note });
        }
        Ok(true)
    }

    pub fn require_work_worker(&self, id: &str, worker: Option<&str>) -> Result<()> {
        let item = &self.work[self.work_index(id)?];
        match (&item.claim, worker) {
            (Some(claim), worker) if worker != Some(claim.worker.as_str()) => {
                Err(format!("Work item '{id}' is claimed by '{}'; send that worker to change it", claim.worker).into())
            }
            (None, Some(_)) => Err(format!("Work item '{id}' has no active claim").into()),
            _ => Ok(()),
        }
    }

    pub fn checkpoint_work(&mut self, id: &str, progress: String, next_action: String, blocker: Option<String>, context: Option<String>, worker: Option<String>) -> Result<&WorkCheckpoint> {
        let index = self.work_index(id)?;
        self.require_work_worker(id, worker.as_deref())?;
        let item = &mut self.work[index];
        if item.status != WorkStatus::Open {
            return Err(format!("Work item '{id}' is not open").into());
        }

        required_text("Checkpoint progress", &progress)?;
        required_text("Checkpoint next action", &next_action)?;
        for (label, value) in [("Checkpoint blocker", &blocker), ("Checkpoint context", &context), ("Checkpoint worker", &worker)] {
            if let Some(value) = value {
                required_text(label, value)?;
            }
        }

        let checkpoint = WorkCheckpoint { at: unix_seconds(), progress, next_action, blocker, context, worker };
        Ok(item.checkpoint.insert(checkpoint))
    }

    pub fn log_work(&mut self, id: &str, note: String) -> Result<()> {
        self.log_work_as_worker(id, None, note)
    }

    pub fn log_work_as_worker(&mut self, id: &str, worker: Option<&str>, note: String) -> Result<()> {
        let index = self.work_index(id)?;
        if self.work[index].status == WorkStatus::Accepted {
            return Err(format!("Work item '{id}' is already accepted").into());
        }

        self.require_work_worker(id, worker)?;
        required_text("Progress note", &note)?;
        let item = &mut self.work[index];
        let by = item.role.clone();
        item.log.push(LogEntry { at: unix_seconds(), by, note });
        Ok(())
    }

    pub fn submit(&mut self, id: &str, summary: String, evidence: Vec<String>) -> Result<()> {
        self.submit_in_project(Path::new("."), id, None, summary, evidence, Vec::new())
    }

    pub fn submit_in_project(&mut self, project: &Path, id: &str, worker: Option<&str>, summary: String, evidence: Vec<String>, evidence_files: Vec<String>) -> Result<()> {
        let index = self.work_index(id)?;
        if self.work[index].status != WorkStatus::Open {
            return Err(format!("Work item '{id}' is not open").into());
        }

        self.require_work_worker(id, worker)?;
        let item = &self.work[index];
        let mut blockers = self.blockers(item);
        blockers.extend(self.upstream_evidence_issues(project, item).iter().map(EvidenceIssue::message));
        if blockers.is_empty() == false {
            return Err(format!("Cannot submit work '{id}' while it waits for {}", blockers.join(", ")).into());
        }

        if evidence.is_empty() && evidence_files.is_empty() {
            return Err("Submit evidence for the acceptance criteria, such as captures, renders or measurements".into());
        }

        let files = evidence::fingerprint_evidence_files(project, evidence_files)?;
        let handoffs = self.current_handoff_evidence(item);
        self.invalidate_work_verifications(index);
        let item = &mut self.work[index];
        item.status = WorkStatus::Submitted;
        item.claim = None;
        item.summary = summary;
        item.evidence = evidence;
        item.evidence_files = files;
        item.handoff_evidence = handoffs;
        Ok(())
    }

    pub fn review(&mut self, project: &Path, id: &str, by: &str, ruling: Ruling, notes: String) -> Result<Vec<String>> {
        let index = self.work_index(id)?;
        let item = &self.work[index];
        if item.status != WorkStatus::Submitted {
            return Err(format!("Work item '{id}' has not been submitted").into());
        }

        self.work_review_authority(item, by)?;

        if ruling == Ruling::Accept {
            let mut blockers = self.blockers(item);
            blockers.extend(item.file_evidence_issues(project).iter().map(EvidenceIssue::message));
            blockers.extend(self.evidence_blockers(project, item).iter().map(EvidenceIssue::message));
            if blockers.is_empty() == false {
                return Err(format!("Cannot accept work '{id}' while it waits for {}", blockers.join(", ")).into());
            }
        }

        let item = &mut self.work[index];
        item.status = match ruling {
            Ruling::Accept => WorkStatus::Accepted,
            Ruling::Reject => WorkStatus::Open,
        };
        item.reviewed_by = Some(by.to_owned());
        item.review_notes = notes;
        if ruling == Ruling::Reject {
            self.invalidate_work_verifications(index);
            return Ok(Vec::new());
        }

        let pending: Vec<String> = self.documents.iter().filter(|document| document.work.as_deref() == Some(id) && document.purpose == DocumentPurpose::Design && document.status == DocumentStatus::Draft && document.reviews.is_empty() && document.owner != by).map(|document| document.id.clone()).collect();
        for document in &pending {
            self.review_document(project, document, by, Ruling::Accept, format!("Reviewed together with work item {id}."))?;
        }
        Ok(pending)
    }

    pub(crate) fn work_reviewer(&self, item: &WorkItem) -> Option<String> {
        let manager = self.chain(&item.role).into_iter().skip(1).find(|id| self.work_review_authority(item, id).is_ok());
        let requirement_reviewer = || {
            item.requirements.iter().filter_map(|id| self.requirement(id).ok()).flat_map(|requirement| self.chain(&requirement.owner)).find(|id| self.work_review_authority(item, id).is_ok())
        };
        manager.or_else(requirement_reviewer)
    }

    fn work_review_authority(&self, item: &WorkItem, by: &str) -> Result<()> {
        if item.role == by {
            return Err(format!("'{by}' made this work and cannot review it").into());
        }

        let manages_worker = self.has_authority(by, &item.role);
        let owns_requirement = item.requirements.iter().any(|requirement| self.requirement(requirement).is_ok_and(|found| self.has_authority(by, &found.owner)));
        if manages_worker == false && owns_requirement == false {
            return Err(format!("'{by}' neither manages '{}' nor owns its requirements", item.role).into());
        }
        Ok(())
    }

    fn invalidate_work_verifications(&mut self, index: usize) {
        let item = &self.work[index];
        for requirement in &mut self.requirements {
            let covered = requirement.status == Status::Verified && item.requirements.contains(&requirement.id);
            let same_delivery = requirement.verifications.last().is_some_and(|verification| verification.work.as_deref().is_none_or(|id| id == item.id));
            if covered && same_delivery {
                requirement.status = Status::Accepted;
            }
        }
    }

    pub fn auto_link_evidence(&mut self, project: &Path, id: &str) -> Result<Vec<String>> {
        let index = self.work_index(id)?;
        let item = self.work[index].clone();
        let mut linked = Vec::new();
        for entry in &item.evidence {
            let candidate = entry.split(" (").next().unwrap_or("").trim().trim_matches('`').replace('\\', "/");
            if candidate.contains('*') || project_relative(&candidate).is_err() || project.join(&candidate).is_file() == false {
                continue;
            }

            if self.documents.iter().any(|document| document.location.replace('\\', "/") == candidate) {
                continue;
            }

            let stem = Path::new(&candidate).file_stem().and_then(|stem| stem.to_str()).unwrap_or("file").to_ascii_lowercase();
            let slug: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let mut document_id = format!("{id}-{}", slug.trim_matches('-'));
            let mut suffix = 2;
            while self.documents.iter().any(|document| document.id == document_id) {
                document_id = format!("{id}-{}-{suffix}", slug.trim_matches('-'));
                suffix += 1;
            }

            let markdown = candidate.to_ascii_lowercase().ends_with(".md");
            let preview = image_mime(&candidate).map(|_| candidate.clone());
            let purpose = if markdown { DocumentPurpose::Design } else { DocumentPurpose::Reference };
            let input = DocumentInput { id: document_id.clone(), title: stem.replace(['-', '_'], " "), owner: item.role.clone(), kind: DocumentKind::File, purpose, location: candidate.clone(), covers: item.requirements.clone(), summary: format!("Linked automatically from the evidence of work item {id}."), preview, work: Some(id.to_owned()) };
            self.link_document(input)?;
            linked.push(document_id);
        }
        Ok(linked)
    }

    pub fn goal_overhead(&self, goal: &str) -> (usize, usize) {
        let work: Vec<_> = self.work.iter().filter(|item| item.goal.as_deref() == Some(goal)).collect();
        let outputs = self.documents.iter().filter(|document| document.work.as_deref().is_some_and(|id| work.iter().any(|item| item.id == id))).count();
        let documents = self.documents.iter().filter(|document| document.work.as_deref().is_some_and(|id| work.iter().any(|item| item.id == id)));
        let reviews: usize = documents.map(|document| document.reviews.len()).sum();
        let process = work.iter().map(|item| item.log.len() + usize::from(item.reviewed_by.is_some())).sum::<usize>() + reviews;
        (process, outputs)
    }
}

pub fn ceremony_name(level: Ceremony) -> &'static str {
    match level {
        Ceremony::Light => "light",
        Ceremony::Standard => "standard",
        Ceremony::Strict => "strict",
    }
}
