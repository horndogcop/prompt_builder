use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GrammarBranch {
    pub pattern: String,
    #[serde(default = "default_weight")]
    pub weight: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VocabEntry {
    pub value: String,
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ThemeConfig {
    #[serde(default)]
    pub tag_multipliers: HashMap<String, f64>,
    #[serde(default)]
    pub exclude_tags: Vec<String>,
    #[serde(default)]
    pub rule_overrides: HashMap<String, Vec<GrammarBranch>>,
}

pub type GrammarMap = HashMap<String, Vec<GrammarBranch>>;
pub type VocabMap = HashMap<String, Vec<VocabEntry>>;
pub type ThemeMap = HashMap<String, ThemeConfig>;

#[derive(Debug, Clone, Serialize)]
pub struct GeneratedPrompt {
    pub seed: u64,
    pub length: String,
    pub theme: String,
    pub themes_raw: Vec<String>,
    pub word_count: usize,
    pub slots_used: Vec<String>,
    pub tags_used: Vec<String>,
    pub template: String,
    pub prompt: String,
}

fn default_weight() -> f64 {
    1.0
}
