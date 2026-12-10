use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[cfg(feature = "arc-str")]
pub type Text = std::sync::Arc<str>;

#[cfg(not(feature = "arc-str"))]
pub type Text = String;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GrammarBranch {
    pub pattern: Text,
    #[serde(default = "default_weight")]
    pub weight: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VocabEntry {
    pub value: Text,
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default)]
    pub tags: Vec<Text>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ThemeConfig {
    #[serde(default)]
    pub tag_multipliers: HashMap<Text, f64>,
    #[serde(default)]
    pub exclude_tags: Vec<Text>,
    #[serde(default)]
    pub rule_overrides: HashMap<Text, Vec<GrammarBranch>>,
}

pub type GrammarMap = HashMap<Text, Vec<GrammarBranch>>;
pub type VocabMap = HashMap<Text, Vec<VocabEntry>>;
pub type ThemeMap = HashMap<Text, ThemeConfig>;

#[allow(dead_code)]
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
