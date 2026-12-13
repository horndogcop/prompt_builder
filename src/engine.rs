use crate::model::{GeneratedPrompt, GrammarBranch, GrammarMap, Text, ThemeMap, VocabEntry, VocabMap};
use anyhow::{anyhow, bail, Context, Result};
use rand::distributions::WeightedIndex;
use rand::prelude::*;
use regex::{Captures, Regex};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, RwLock};
use std::path::Path;

#[cfg(feature = "native")]
pub const EMBEDDED_DATA_ZST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/embedded_data.bin.zst"));

const ARTIST_SUFFIXES: [&str; 2] = ["_ARTIST", "_DIRECTOR_STYLE"];

pub struct PromptEngine {
    pub base_grammar: GrammarMap,
    pub base_vocab: VocabMap,
    pub themes: ThemeMap,
    pub tag_balance: f64,
    tag_doc_freq: HashMap<String, usize>,
    median_tag_freq: f64,
    rule_re: Regex,
    slot_re: Regex,
    space_re: Regex,
    punct_re: Regex,
    sentence_re: Regex,
    theme_cache: RwLock<HashMap<String, Arc<(GrammarMap, VocabMap)>>>,
}

impl PromptEngine {
    pub fn load(
        grammar_path: Option<&Path>,
        vocab_path: Option<&Path>,
        themes_path: Option<&Path>,
        tag_balance: f64,
    ) -> Result<Self> {
        let (mut base_grammar, mut base_vocab, mut themes): (GrammarMap, VocabMap, ThemeMap) =
            if grammar_path.is_none() && vocab_path.is_none() && themes_path.is_none() {
                #[cfg(feature = "native")]
                {
                    let raw_bin = zstd::decode_all(EMBEDDED_DATA_ZST)
                        .context("Failed to decompress embedded zstd dataset")?;
                    bincode::deserialize(&raw_bin)
                        .context("Deserializing embedded binary dataset")?
                }
                #[cfg(not(feature = "native"))]
                {
                    bail!("Wasm build requires init_wasm_dataset(bytes) from DecompressionStream('gzip')");
                }
            } else {
                // Only decode embedded fallback if at least one path is omitted
                if grammar_path.is_none() || vocab_path.is_none() || themes_path.is_none() {
                    #[cfg(feature = "native")]
                    {
                        let raw_bin = zstd::decode_all(EMBEDDED_DATA_ZST)
                            .context("Failed to decompress embedded zstd dataset")?;
                        bincode::deserialize(&raw_bin)
                            .context("Deserializing embedded binary dataset")?
                    }
                    #[cfg(not(feature = "native"))]
                    {
                        bail!("Wasm build requires explicit dataset bytes");
                    }
                } else {
                    (HashMap::new(), HashMap::new(), HashMap::new())
                }
            };

        if let Some(p) = grammar_path {
            let s = fs::read_to_string(p).with_context(|| format!("Reading {}", p.display()))?;
            base_grammar = serde_json::from_str(&s).context("Parsing grammar JSON")?;
        }
        if let Some(p) = vocab_path {
            let s = fs::read_to_string(p).with_context(|| format!("Reading {}", p.display()))?;
            base_vocab = serde_json::from_str(&s).context("Parsing vocab JSON")?;
        }
        if let Some(p) = themes_path {
            let s = fs::read_to_string(p).with_context(|| format!("Reading {}", p.display()))?;
            themes = serde_json::from_str(&s).context("Parsing themes JSON")?;
        }

        let mut tag_doc_freq: HashMap<String, usize> = HashMap::new();
        for entries in base_vocab.values() {
            for entry in entries {
                for t in &entry.tags {
                    let norm = t.trim().to_lowercase();
                    *tag_doc_freq.entry(norm).or_insert(0) += 1;
                }
            }
        }

        let mut freqs: Vec<usize> = tag_doc_freq.values().copied().collect();
        freqs.sort_unstable();
        let median_tag_freq = if freqs.is_empty() {
            1.0
        } else if freqs.len() % 2 == 1 {
            freqs[freqs.len() / 2] as f64
        } else {
            (freqs[freqs.len() / 2 - 1] + freqs[freqs.len() / 2]) as f64 / 2.0
        };

        Ok(Self {
            base_grammar,
            base_vocab,
            themes,
            tag_balance: tag_balance.clamp(0.0, 1.0),
            tag_doc_freq,
            median_tag_freq,
            rule_re: Regex::new(r"<([A-Z0-9_]+)>").unwrap(),
            slot_re: Regex::new(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}").unwrap(),
            space_re: Regex::new(r"\s+").unwrap(),
            punct_re: Regex::new(r"\s+([,.!?;:])").unwrap(),
            sentence_re: Regex::new(r"([.!?]\s+)").unwrap(),
            theme_cache: RwLock::new(HashMap::new()),
        })
    }


    pub fn from_bincode_bytes(raw_bin: &[u8], tag_balance: f64) -> Result<Self> {
        let (base_grammar, base_vocab, themes): (GrammarMap, VocabMap, ThemeMap) =
            bincode::deserialize(raw_bin).context("Deserializing bincode dataset bytes")?;

        let mut tag_doc_freq: HashMap<String, usize> = HashMap::new();
        for entries in base_vocab.values() {
            for entry in entries {
                for t in &entry.tags {
                    let norm = t.trim().to_lowercase();
                    *tag_doc_freq.entry(norm).or_insert(0) += 1;
                }
            }
        }

        let mut freqs: Vec<usize> = tag_doc_freq.values().copied().collect();
        freqs.sort_unstable();
        let median_tag_freq = if freqs.is_empty() {
            1.0
        } else if freqs.len() % 2 == 1 {
            freqs[freqs.len() / 2] as f64
        } else {
            (freqs[freqs.len() / 2 - 1] + freqs[freqs.len() / 2]) as f64 / 2.0
        };

        Ok(Self {
            base_grammar,
            base_vocab,
            themes,
            tag_balance: tag_balance.clamp(0.0, 1.0),
            tag_doc_freq,
            median_tag_freq,
            rule_re: Regex::new(r"<([A-Z0-9_]+)>").unwrap(),
            slot_re: Regex::new(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}").unwrap(),
            space_re: Regex::new(r"\s+").unwrap(),
            punct_re: Regex::new(r"\s+([,.!?;:])").unwrap(),
            sentence_re: Regex::new(r"([.!?]\s+)").unwrap(),
            theme_cache: RwLock::new(HashMap::new()),
        })
    }

    pub fn resolve_themes<R: Rng>(
        &self,
        theme_spec: Option<&str>,
        rng: &mut R,
    ) -> Result<Vec<(String, f64)>> {
        let Some(spec) = theme_spec.map(str::trim).filter(|s| !s.is_empty() && *s != "none") else {
            return Ok(Vec::new());
        };

        if self.themes.is_empty() {
            bail!("No themes defined in themes.json.");
        }

        let mut available: Vec<String> = self.themes.keys().map(|k| k.to_string()).collect();
        available.sort();

        let mut raw_entries: Vec<(String, f64)> = Vec::new();
        for part in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            let tokens: Vec<&str> = part.split(':').collect();
            let name_tok = tokens[0].trim();

            if name_tok.eq_ignore_ascii_case("random") {
                let mut count = 1usize;
                let mut weight = 1.0f64;

                match tokens.len() {
                    1 => {}
                    2 => {
                        let val = tokens[1].trim();
                        if let Ok(n) = val.parse::<usize>() {
                            if n >= 2 {
                                count = n;
                            } else {
                                weight = parse_weight(val, part)?;
                            }
                        } else {
                            weight = parse_weight(val, part)?;
                        }
                    }
                    3 => {
                        count = tokens[1]
                            .trim()
                            .parse::<usize>()
                            .map_err(|_| anyhow!("Invalid random count in '{}'", part))?
                            .max(1);
                        weight = parse_weight(tokens[2].trim(), part)?;
                    }
                    _ => bail!("Invalid theme specification '{}'", part),
                }

                let already: HashSet<String> =
                    raw_entries.iter().map(|(n, _)| n.clone()).collect();
                let mut pool: Vec<String> = available
                    .iter()
                    .filter(|t| !already.contains(*t))
                    .cloned()
                    .collect();
                if pool.is_empty() {
                    pool = available.clone();
                }
                pool.shuffle(rng);
                for picked in pool.into_iter().take(count) {
                    raw_entries.push((picked, weight));
                }
            } else {
                if tokens.len() > 2 {
                    bail!("Invalid theme weight syntax in '{}'", part);
                }
                let weight = if tokens.len() == 2 {
                    parse_weight(tokens[1].trim(), part)?
                } else {
                    1.0
                };
                if !self.themes.contains_key(name_tok) {
                    bail!("Unknown theme '{}'. Use --list-themes to see available themes.", name_tok);
                }
                raw_entries.push((name_tok.to_string(), weight));
            }
        }

        let mut combined: HashMap<String, f64> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for (name, w) in raw_entries {
            if !combined.contains_key(&name) {
                order.push(name.clone());
            }
            *combined.entry(name).or_insert(0.0) += w;
        }

        let total: f64 = combined.values().sum();
        if total <= 0.0 {
            bail!("Total theme blend weight must be greater than zero.");
        }

        Ok(order
            .into_iter()
            .map(|n| {
                let r = combined[&n] / total;
                (n, r)
            })
            .collect())
    }

    fn pattern_has_artist_slot(&self, pattern: &str) -> bool {
        self.slot_re.captures_iter(pattern).any(|cap| {
            let slot = &cap[1];
            ARTIST_SUFFIXES.iter().any(|sfx| slot.ends_with(sfx))
        })
    }

    fn idf_factor(&self, tag: &str) -> f64 {
        if self.tag_balance <= 0.0 {
            return 1.0;
        }
        let Some(&freq) = self.tag_doc_freq.get(tag) else {
            return 1.0;
        };
        let ratio = self.median_tag_freq / (freq.max(1) as f64);
        ratio.powf(self.tag_balance)
    }

    pub fn apply_themes(
        &self,
        weighted_themes: &[(String, f64)],
        extra_excludes: &HashSet<String>,
        exclude_artists: bool,
        group_only: bool,
    ) -> Arc<(GrammarMap, VocabMap)> {
        let cache_key = build_theme_cache_key(
            weighted_themes,
            extra_excludes,
            exclude_artists,
            group_only,
        );
        if let Ok(guard) = self.theme_cache.read() {
            if let Some(cached) = guard.get(&cache_key) {
                return Arc::clone(cached);
            }
        }
        let mut grammar = self.base_grammar.clone();
        let mut vocab = self.base_vocab.clone();

        if !weighted_themes.is_empty() {
            let mut merged_overrides: HashMap<Text, Vec<GrammarBranch>> = HashMap::new();
            for (name, ratio) in weighted_themes {
                if let Some(theme) = self.themes.get(name.as_str()) {
                    for (rule_key, patterns) in &theme.rule_overrides {
                        let rule_total: f64 = patterns
                            .iter()
                            .map(|p| p.weight.max(0.0))
                            .sum::<f64>()
                            .max(1e-9);
                        let target = merged_overrides.entry(rule_key.clone()).or_default();
                        for item in patterns {
                            let scaled = (item.weight.max(0.0) / rule_total) * ratio;
                            if let Some(existing) =
                                target.iter_mut().find(|x| x.pattern == item.pattern)
                            {
                                existing.weight += scaled;
                            } else {
                                target.push(GrammarBranch {
                                    pattern: item.pattern.clone(),
                                    weight: scaled,
                                });
                            }
                        }
                    }
                }
            }
            for (rule_key, patterns) in merged_overrides {
                grammar.insert(rule_key, patterns);
            }
        }

        if exclude_artists {
            for branches in grammar.values_mut() {
                let filtered: Vec<GrammarBranch> = branches
                    .iter()
                    .filter(|b| !self.pattern_has_artist_slot(&b.pattern))
                    .cloned()
                    .collect();
                if !filtered.is_empty() {
                    *branches = filtered;
                }
            }
        }

        if group_only {
            let group_tokens = [
                "<GROUP_GATHERING>",
                "<ENSEMBLE_INTERACTION>",
                "<SOCIAL_DYNAMIC>",
                "<MULTI_GROUP_PANORAMA>",
                "<DUAL_SUBJECT_INTERACTION>",
                "{CROWD_OR_GROUP",
            ];
            for tier in ["PROMPT_SHORT", "PROMPT_MEDIUM", "PROMPT_LONG", "PROMPT_MAX"] {
                if let Some(branches) = grammar.get_mut(tier) {
                    let filtered: Vec<GrammarBranch> = branches
                        .iter()
                        .filter(|b| group_tokens.iter().any(|tok| b.pattern.contains(tok)))
                        .cloned()
                        .collect();
                    if !filtered.is_empty() {
                        *branches = filtered;
                    }
                }
            }
        }

        let mut tag_deltas: HashMap<String, f64> = HashMap::new();
        let mut explicitly_boosted: HashSet<String> = HashSet::new();
        let mut theme_excludes: HashSet<String> = HashSet::new();

        for (name, ratio) in weighted_themes {
            if let Some(theme) = self.themes.get(name.as_str()) {
                for (tag, &mult) in &theme.tag_multipliers {
                    let norm = tag.trim().to_lowercase();
                    *tag_deltas.entry(norm.clone()).or_insert(0.0) += (mult - 1.0) * ratio;
                    if mult > 1.0 {
                        explicitly_boosted.insert(norm);
                    }
                }
                for ex in &theme.exclude_tags {
                    theme_excludes.insert(ex.trim().to_lowercase());
                }
            }
        }

        let mut effective_excludes: HashSet<String> =
            theme_excludes.difference(&explicitly_boosted).cloned().collect();
        for ex in extra_excludes {
            effective_excludes.insert(ex.trim().to_lowercase());
        }

        let blended_mults: HashMap<String, f64> = tag_deltas
            .into_iter()
            .map(|(k, d)| (k, (1.0 + d).max(0.05)))
            .collect();

        for entries in vocab.values_mut() {
            let mut filtered: Vec<VocabEntry> = Vec::with_capacity(entries.len());
            for mut entry in entries.clone() {
                let norm_tags: Vec<String> =
                    entry.tags.iter().map(|t| t.trim().to_lowercase()).collect();
                if !effective_excludes.is_empty()
                    && norm_tags.iter().any(|t| effective_excludes.contains(t))
                {
                    continue;
                }

                if !norm_tags.is_empty() && self.tag_balance > 0.0 {
                    let avg_idf: f64 =
                        norm_tags.iter().map(|t| self.idf_factor(t)).sum::<f64>()
                            / (norm_tags.len() as f64);
                    entry.weight *= avg_idf;
                }

                let matched: Vec<f64> = norm_tags
                    .iter()
                    .filter_map(|t| blended_mults.get(t).copied())
                    .collect();
                if !matched.is_empty() {
                    let max_m = matched.iter().cloned().fold(0.0_f64, f64::max);
                    let boost = max_m * (1.0 + 0.08 * ((matched.len() - 1) as f64));
                    entry.weight *= boost;
                }

                filtered.push(entry);
            }
            if !filtered.is_empty() {
                *entries = filtered;
            }
        }

        let packed = Arc::new((grammar, vocab));
        if let Ok(mut guard) = self.theme_cache.write() {
            if guard.len() >= 64 {
                guard.clear();
            }
            guard.insert(cache_key, Arc::clone(&packed));
        }
        packed
    }

    pub fn build_template<R: Rng>(
        &self,
        length: &str,
        grammar: &GrammarMap,
        max_depth: usize,
        rng: &mut R,
    ) -> Result<String> {
        let start_rule = match length.to_lowercase().as_str() {
            "simple" => "PROMPT_SIMPLE",
            "short" => "PROMPT_SHORT",
            "medium" => "PROMPT_MEDIUM",
            "long" => "PROMPT_LONG",
            "max" => "PROMPT_MAX",
            _ => "PROMPT_MEDIUM",
        };
        if !grammar.contains_key(start_rule) {
            bail!("Start rule <{}> not found in grammar.json", start_rule);
        }

        let mut template = format!("<{}>", start_rule);
        let mut used_patterns: HashSet<Text> = HashSet::new();
        let mut rule_counts: HashMap<String, usize> = HashMap::new();

        for _ in 0..80 {
            let matches: Vec<(usize, usize, String)> = self
                .rule_re
                .captures_iter(&template)
                .map(|cap| {
                    let m = cap.get(0).unwrap();
                    (m.start(), m.end(), cap[1].to_string())
                })
                .collect();

            if matches.is_empty() {
                return Ok(template);
            }

            for (start, end, rule_name) in matches.into_iter().rev() {
                let candidates = grammar
                    .get(rule_name.as_str())
                    .ok_or_else(|| anyhow!("Undefined grammar rule: <{}>", rule_name))?;

                let count = rule_counts.entry(rule_name.clone()).or_insert(0);
                *count += 1;

                let self_ref = format!("<{}>", rule_name);
                let pool: Vec<&GrammarBranch> = if *count >= max_depth {
                    let base: Vec<&GrammarBranch> = candidates
                        .iter()
                        .filter(|c| !c.pattern.contains(&self_ref))
                        .collect();
                    if base.is_empty() {
                        candidates.iter().collect()
                    } else {
                        base
                    }
                } else {
                    let unused: Vec<&GrammarBranch> = candidates
                        .iter()
                        .filter(|c| !used_patterns.contains(&c.pattern))
                        .collect();
                    if unused.is_empty() {
                        candidates.iter().collect()
                    } else {
                        unused
                    }
                };

                let chosen = weighted_choice(&pool, |b| b.weight, rng);
                used_patterns.insert(chosen.pattern.clone());
                template.replace_range(start..end, &chosen.pattern);
            }
        }

        bail!("Max grammar expansion iterations exceeded.")
    }

    pub fn fill_template<R: Rng>(
        &self,
        template: &str,
        vocab: &VocabMap,
        prefer_long: bool,
        rng: &mut R,
    ) -> Result<(String, Vec<String>, Vec<String>)> {
        let mut used_values: HashSet<String> = HashSet::new();
        let mut slots_used: Vec<String> = Vec::new();
        let mut tags_used: Vec<String> = Vec::new();
        let mut err: Option<anyhow::Error> = None;

        let filled = self.slot_re.replace_all(template, |caps: &Captures| {
            if err.is_some() {
                return String::new();
            }
            let slot_key = &caps[1];
            let raw_mods = &caps[2];
            let mods: Vec<&str> = raw_mods.split('.').filter(|s| !s.is_empty()).collect();

            let Some(candidates) = vocab.get(slot_key) else {
                err = Some(anyhow!("Undefined vocabulary slot: {{{}}}", slot_key));
                return String::new();
            };

            let unused: Vec<&VocabEntry> = candidates
                .iter()
                .filter(|c| !used_values.contains(&c.value.to_lowercase()))
                .collect();
            let pool: Vec<&VocabEntry> = if unused.is_empty() {
                candidates.iter().collect()
            } else {
                unused
            };

            let chosen = weighted_choice(
                &pool,
                |item| {
                    if prefer_long {
                        let wc = item.value.split_whitespace().count() as f64;
                        item.weight * (1.0 + 0.5 * wc)
                    } else {
                        item.weight
                    }
                },
                rng,
            );

            used_values.insert(chosen.value.to_lowercase());
            slots_used.push(slot_key.to_string());
            tags_used.extend(chosen.tags.iter().map(|t| t.to_string()));

            apply_modifiers(&chosen.value, &mods)
        });

        if let Some(e) = err {
            return Err(e);
        }

        Ok((self.clean_prose(&filled), slots_used, tags_used))
    }

    pub fn clean_prose(&self, text: &str) -> String {
        let collapsed = self.space_re.replace_all(text.trim(), " ");
        let de_spaced = self.punct_re.replace_all(&collapsed, "$1");
        let mut out = String::with_capacity(de_spaced.len());
        let mut capitalize_next = true;

        let mut last = 0;
        for m in self.sentence_re.find_iter(&de_spaced) {
            let chunk = &de_spaced[last..m.start()];
            out.push_str(&cap_first_if(chunk, capitalize_next));
            out.push_str(m.as_str());
            capitalize_next = true;
            last = m.end();
        }
        if last < de_spaced.len() {
            out.push_str(&cap_first_if(&de_spaced[last..], capitalize_next));
        }
        out
    }

    pub fn generate<R: Rng>(
        &self,
        length: &str,
        theme_spec: Option<&str>,
        locked_template: Option<&str>,
        extra_excludes: &HashSet<String>,
        exclude_artists: bool,
        group_only: bool,
        max_depth: usize,
        seed: u64,
        rng: &mut R,
    ) -> Result<GeneratedPrompt> {
        let weighted = self.resolve_themes(theme_spec, rng)?;
        let applied =
            self.apply_themes(&weighted, extra_excludes, exclude_artists, group_only);
        let (grammar, vocab) = (&applied.0, &applied.1);

        let template = match locked_template {
            Some(t) => t.to_string(),
            None => self.build_template(length, &grammar, max_depth, rng)?,
        };

        let prefer_long = length.eq_ignore_ascii_case("max");
        let (prompt, slots_used, mut tags_used) =
            self.fill_template(&template, &vocab, prefer_long, rng)?;

        tags_used.sort();
        tags_used.dedup();

        let theme_label = if weighted.is_empty() {
            "none".to_string()
        } else {
            weighted
                .iter()
                .map(|(n, r)| format!("{} ({:.0}%)", n, r * 100.0))
                .collect::<Vec<_>>()
                .join(" + ")
        };

        let word_count = prompt.split_whitespace().count();
        Ok(GeneratedPrompt {
            seed,
            length: length.to_string(),
            theme: theme_label,
            themes_raw: weighted.into_iter().map(|(n, _)| n).collect(),
            word_count,
            slots_used,
            tags_used,
            template,
            prompt,
        })
    }

    pub fn parse_slot_spans(&self, template: &str) -> Vec<(usize, usize, String, Vec<String>)> {
        self.slot_re
            .captures_iter(template)
            .map(|cap| {
                let m = cap.get(0).unwrap();
                let mods = cap[2]
                    .split('.')
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
                (m.start(), m.end(), cap[1].to_string(), mods)
            })
            .collect()
    }
}

pub fn weighted_choice<'a, T, F, R>(items: &'a [&'a T], weight_fn: F, rng: &mut R) -> &'a T
where
    F: Fn(&'a T) -> f64,
    R: Rng,
{
    let weights: Vec<f64> = items.iter().map(|i| weight_fn(i).max(0.0)).collect();
    if let Ok(dist) = WeightedIndex::new(&weights) {
        items[dist.sample(rng)]
    } else {
        items[rng.gen_range(0..items.len())]
    }
}

pub fn apply_modifiers(word: &str, modifiers: &[&str]) -> String {
    let mut res = word.to_string();
    for &m in modifiers {
        match m {
            "plural" => res = pluralize(&res),
            "article" => {
                let first = res.chars().next().unwrap_or('b').to_ascii_lowercase();
                let art = if matches!(first, 'a' | 'e' | 'i' | 'o' | 'u') {
                    "an"
                } else {
                    "a"
                };
                res = format!("{} {}", art, res);
            }
            "cap" => res = cap_first_if(&res, true),
            "upper" => res = res.to_uppercase(),
            "lower" => res = res.to_lowercase(),
            _ => {}
        }
    }
    res
}

fn cap_first_if(s: &str, do_cap: bool) -> String {
    if !do_cap || s.is_empty() {
        return s.to_string();
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() => {
            first.to_uppercase().collect::<String>() + chars.as_str()
        }
        _ => s.to_string(),
    }
}

fn pluralize(phrase: &str) -> String {
    let mut words: Vec<String> = phrase.split_whitespace().map(ToString::to_string).collect();
    let Some(last) = words.pop() else {
        return phrase.to_string();
    };
    let lower = last.to_lowercase();
    let plural = match lower.as_str() {
        "mouse" => "mice".to_string(),
        "fox" => "foxes".to_string(),
        "man" => "men".to_string(),
        "woman" => "women".to_string(),
        "child" => "children".to_string(),
        "foot" => "feet".to_string(),
        "tooth" => "teeth".to_string(),
        "person" => "people".to_string(),
        "leaf" => "leaves".to_string(),
        "wolf" => "wolves".to_string(),
        "staff" => "staves".to_string(),
        _ if lower.ends_with('s')
            || lower.ends_with('x')
            || lower.ends_with('z')
            || lower.ends_with("ch")
            || lower.ends_with("sh") =>
        {
            format!("{}es", last)
        }
        _ if lower.ends_with('y')
            && last.len() > 1
            && !matches!(
                lower.as_bytes()[lower.len() - 2] as char,
                'a' | 'e' | 'i' | 'o' | 'u'
            ) =>
        {
            format!("{}ies", &last[..last.len() - 1])
        }
        _ => format!("{}s", last),
    };
    words.push(plural);
    words.join(" ")
}

fn parse_weight(raw: &str, ctx: &str) -> Result<f64> {
    let val: f64 = raw
        .parse()
        .map_err(|_| anyhow!("Invalid numeric weight '{}' in '{}'", raw, ctx))?;
    if val <= 0.0 {
        bail!("Theme weight must be positive in '{}', got {}", ctx, val);
    }
    Ok(val)
}

fn build_theme_cache_key(
    weighted_themes: &[(String, f64)],
    extra_excludes: &HashSet<String>,
    exclude_artists: bool,
    group_only: bool,
) -> String {
    let mut key = String::with_capacity(96);
    for (name, ratio) in weighted_themes {
        key.push_str(name);
        key.push(':');
        key.push_str(&format!("{:.6}", ratio));
        key.push('+');
    }
    key.push('|');
    let mut sorted_ex: Vec<&str> = extra_excludes.iter().map(String::as_str).collect();
    sorted_ex.sort_unstable();
    for ex in sorted_ex {
        key.push_str(ex);
        key.push(',');
    }
    key.push('|');
    key.push(if exclude_artists { '1' } else { '0' });
    key.push(if group_only { '1' } else { '0' });
    key
}
