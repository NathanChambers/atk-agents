use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Serialize, Deserialize)]
pub struct Topic {
    pub id: String,
    pub owner: String,
    pub prompt: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ceremony {
    Light,
    #[default]
    Standard,
    Strict,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Phase {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub topics: Vec<Topic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceremony: Option<Ceremony>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TemplateRole {
    pub id: String,
    pub title: String,
    pub mission: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    pub domains: Vec<String>,
    pub review_focus: Vec<String>,
    pub tools: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Deliverable {
    pub id: String,
    pub title: String,
    pub owner: String,
    #[serde(default)]
    pub contributors: Vec<String>,
    pub method: String,
    pub purpose: String,
    #[serde(default)]
    pub done: Vec<String>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub after: Vec<String>,
}

impl Deliverable {
    pub fn involves(&self, role: &str) -> bool {
        self.owner == role || self.contributors.iter().any(|contributor| contributor == role)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GoalKind {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub deliverables: Vec<Deliverable>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub title: String,
    pub steps: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub title: String,
    pub summary_prompt: String,
    pub pillar_range: [usize; 2],
    pub max_roles: usize,
    pub max_open_per_role: usize,
    pub roles: Vec<TemplateRole>,
    pub phases: Vec<Phase>,
    #[serde(default)]
    pub goals: Vec<GoalKind>,
}

impl Template {
    pub fn goal_kind(&self, id: &str) -> Option<&GoalKind> {
        self.goals.iter().find(|kind| kind.id == id)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub principle: String,
    pub source: String,
}

pub const DEFAULT_TEMPLATE: &str = "general";

const TEMPLATE_SOURCES: &[&str] = &[include_str!("templates/general.json"), include_str!("templates/game.json")];

fn templates() -> &'static [Template] {
    static TEMPLATES: OnceLock<Vec<Template>> = OnceLock::new();
    TEMPLATES.get_or_init(|| TEMPLATE_SOURCES.iter().map(|source| serde_json::from_str(source).expect("embedded template")).collect())
}

pub fn template(id: &str) -> Option<&'static Template> {
    templates().iter().find(|template| template.id == id)
}

pub fn template_ids() -> Vec<&'static str> {
    templates().iter().map(|template| template.id.as_str()).collect()
}

pub fn rule_catalog() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| serde_json::from_str(include_str!("templates/rules.json")).expect("embedded rules"))
}

pub fn recipe(method: &str) -> Option<&'static Recipe> {
    static RECIPES: OnceLock<std::collections::BTreeMap<String, Recipe>> = OnceLock::new();
    let recipes = RECIPES.get_or_init(|| serde_json::from_str(include_str!("templates/recipes.json")).expect("embedded recipes"));
    recipes.get(method)
}

pub fn recipe_methods() -> Vec<&'static str> {
    vec!["image-gen", "atk-vector", "atk-audio", "atk-mesh", "document"]
}

pub fn rule_principle(id: &str) -> &'static str {
    let rule = rule_catalog().iter().find(|rule| rule.id == id);
    rule.map(|rule| rule.principle.as_str()).unwrap_or("")
}
