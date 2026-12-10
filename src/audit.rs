use crate::engine::PromptEngine;
use crate::model::Text;
use anyhow::Result;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const VALID_MODIFIERS: [&str; 5] = ["plural", "article", "cap", "upper", "lower"];
const REQUIRED_STARTS: [&str; 4] = ["PROMPT_SIMPLE", "PROMPT_SHORT", "PROMPT_MEDIUM", "PROMPT_LONG", "PROMPT_MAX"];

pub fn find_terminating_rules(engine: &PromptEngine, rule_re: &Regex) -> HashSet<String> {
    let mut terminating: HashSet<String> = HashSet::new();
    let mut changed = true;

    while changed {
        changed = false;
        for (rule_name, branches) in &engine.base_grammar {
            let r_str: &str = rule_name;
            if terminating.contains(r_str) {
                continue;
            }
            for branch in branches {
                if branch.weight <= 0.0 {
                    continue;
                }
                let sub_rules: Vec<String> = rule_re
                    .captures_iter(&branch.pattern)
                    .map(|c| c[1].to_string())
                    .collect();
                if sub_rules.iter().all(|sr| terminating.contains(sr.as_str())) {
                    terminating.insert(r_str.to_string());
                    changed = true;
                    break;
                }
            }
        }
    }
    terminating
}

pub fn run_lint(engine: &PromptEngine, strict: bool, use_ansi: bool) -> Result<bool> {
    let rule_re = Regex::new(r"<([A-Z0-9_]+)>").unwrap();
    let slot_re = Regex::new(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}").unwrap();

    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for req in REQUIRED_STARTS {
        if !engine.base_grammar.contains_key(req) {
            errors.push(format!("[grammar] Missing required start rule: <{}>", req));
        }
    }

    let mut referenced_rules: HashSet<String> =
        REQUIRED_STARTS.iter().map(|s| s.to_string()).collect();
    let mut referenced_slots: HashSet<String> = HashSet::new();
    let mut adjacency: HashMap<String, HashSet<String>> = HashMap::new();

    let mut sorted_rules: Vec<&Text> = engine.base_grammar.keys().collect();
    sorted_rules.sort();

    for rule_name in sorted_rules {
        let r_str: &str = rule_name;
        let branches = &engine.base_grammar[rule_name];
        if branches.is_empty() {
            errors.push(format!("[grammar] Rule <{}> must be non-empty.", r_str));
            continue;
        }
        let mut total_w = 0.0;
        let mut seen_pats: HashSet<String> = HashSet::new();

        for (idx, b) in branches.iter().enumerate() {
            let pat_str: &str = &b.pattern;
            total_w += b.weight.max(0.0);
            if b.weight <= 0.0 {
                warnings.push(format!(
                    "[grammar] <{}>[{}] has non-positive weight ({}).",
                    r_str, idx, b.weight
                ));
            }
            if !seen_pats.insert(pat_str.to_string()) {
                warnings.push(format!(
                    "[grammar] Duplicate pattern in <{}>: \"{}\"",
                    r_str, pat_str
                ));
            }

            for cap in rule_re.captures_iter(pat_str) {
                let target = cap[1].to_string();
                referenced_rules.insert(target.clone());
                adjacency
                    .entry(r_str.to_string())
                    .or_default()
                    .insert(target.clone());
                if !engine.base_grammar.contains_key(target.as_str()) {
                    errors.push(format!(
                        "[grammar] <{}> references undefined rule <{}>.",
                        r_str, target
                    ));
                }
            }

            for cap in slot_re.captures_iter(pat_str) {
                let slot = cap[1].to_string();
                referenced_slots.insert(slot.clone());
                if !engine.base_vocab.contains_key(slot.as_str()) {
                    errors.push(format!(
                        "[grammar] <{}> references undefined slot {{{}}}.",
                        r_str, slot
                    ));
                }
                for m in cap[2].split('.').filter(|s| !s.is_empty()) {
                    if !VALID_MODIFIERS.contains(&m) {
                        errors.push(format!(
                            "[grammar] <{}> uses unknown modifier '.{}' on {{{}}}.",
                            r_str, m, slot
                        ));
                    }
                }
            }
        }

        if total_w <= 0.0 {
            errors.push(format!(
                "[grammar] Rule <{}> has zero total weight across all branches.",
                r_str
            ));
        }
    }

    let terminating = find_terminating_rules(engine, &rule_re);
    let mut non_terminating: Vec<String> = engine
        .base_grammar
        .keys()
        .map(|k| k.to_string())
        .filter(|k| !terminating.contains(k.as_str()))
        .collect();
    non_terminating.sort();

    if !non_terminating.is_empty() {
        let non_term_set: HashSet<String> = non_terminating.iter().cloned().collect();
        let mut visiting: HashSet<String> = HashSet::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut reported: HashSet<String> = HashSet::new();

        fn dfs(
            node: &str,
            trail: &mut Vec<String>,
            adj: &HashMap<String, HashSet<String>>,
            non_term: &HashSet<String>,
            visiting: &mut HashSet<String>,
            visited: &mut HashSet<String>,
            reported: &mut HashSet<String>,
            errors: &mut Vec<String>,
        ) {
            visiting.insert(node.to_string());
            if let Some(neighbors) = adj.get(node) {
                let mut sorted_n: Vec<&String> = neighbors.iter().collect();
                sorted_n.sort();
                for nb in sorted_n {
                    if visiting.contains(nb.as_str()) {
                        if let Some(pos) = trail.iter().position(|x| x == nb) {
                            let cycle_nodes = &trail[pos..];
                            if cycle_nodes.iter().any(|n| non_term.contains(n.as_str())) {
                                let mut full = cycle_nodes.to_vec();
                                full.push(nb.clone());
                                let cycle_str = full.join(" -> ");
                                if reported.insert(cycle_str.clone()) {
                                    errors.push(format!(
                                        "[grammar] Unbounded recursive cycle (no terminating base case): {}",
                                        cycle_str
                                    ));
                                }
                            }
                        }
                    } else if !visited.contains(nb.as_str()) && adj.contains_key(nb.as_str()) {
                        trail.push(nb.clone());
                        dfs(nb, trail, adj, non_term, visiting, visited, reported, errors);
                        trail.pop();
                    }
                }
            }
            visiting.remove(node);
            visited.insert(node.to_string());
        }

        for r in &non_terminating {
            if !visited.contains(r.as_str()) {
                let mut trail = vec![r.clone()];
                dfs(
                    r,
                    &mut trail,
                    &adjacency,
                    &non_term_set,
                    &mut visiting,
                    &mut visited,
                    &mut reported,
                    &mut errors,
                );
            }
        }
    }

    let mut all_vocab_tags: HashSet<String> = HashSet::new();
    let mut sorted_slots: Vec<&Text> = engine.base_vocab.keys().collect();
    sorted_slots.sort();

    for slot_name in sorted_slots {
        let s_str: &str = slot_name;
        let entries = &engine.base_vocab[slot_name];
        if entries.is_empty() {
            errors.push(format!("[vocab] Slot {{{}}} must be non-empty.", s_str));
            continue;
        }
        let mut seen_vals: HashSet<String> = HashSet::new();
        let mut total_w = 0.0;

        for (idx, entry) in entries.iter().enumerate() {
            let trimmed = entry.value.trim();
            total_w += entry.weight.max(0.0);
            if trimmed.is_empty() {
                errors.push(format!("[vocab] {{{}}}[{}] has empty string value.", s_str, idx));
            }
            if !seen_vals.insert(trimmed.to_lowercase()) {
                warnings.push(format!(
                    "[vocab] Duplicate value in {{{}}}: \"{}\"",
                    s_str, trimmed
                ));
            }
            if entry.weight <= 0.0 {
                warnings.push(format!(
                    "[vocab] {{{}}}[\"{}\"] has non-positive weight ({}).",
                    s_str, trimmed, entry.weight
                ));
            }
            for t in &entry.tags {
                all_vocab_tags.insert(t.to_string());
            }
        }
        if total_w <= 0.0 {
            errors.push(format!("[vocab] Slot {{{}}} has zero total weight.", s_str));
        }
    }

    let mut sorted_themes: Vec<&Text> = engine.themes.keys().collect();
    sorted_themes.sort();

    for t_name in sorted_themes {
        let t_str: &str = t_name;
        let cfg = &engine.themes[t_name];
        let mut boosted: HashSet<String> = HashSet::new();

        for (tag, &mult) in &cfg.tag_multipliers {
            let tag_str: &str = tag;
            boosted.insert(tag_str.to_string());
            if !all_vocab_tags.contains(tag_str) {
                warnings.push(format!(
                    "[themes] Theme '{}' boosts tag '{}', which does not appear in vocab.json.",
                    t_str, tag_str
                ));
            }
            if mult < 0.0 {
                errors.push(format!(
                    "[themes] Theme '{}' has negative multiplier ({}) for tag '{}'.",
                    t_str, mult, tag_str
                ));
            }
        }

        for ex in &cfg.exclude_tags {
            let ex_str: &str = ex;
            if !all_vocab_tags.contains(ex_str) {
                warnings.push(format!(
                    "[themes] Theme '{}' excludes tag '{}', which does not appear in vocab.json.",
                    t_str, ex_str
                ));
            }
            if boosted.contains(ex_str) {
                errors.push(format!(
                    "[themes] Theme '{}' both boosts and excludes tag '{}'.",
                    t_str, ex_str
                ));
            }
        }

        for (rule_key, branches) in &cfg.rule_overrides {
            let rk_str: &str = rule_key;
            if !engine.base_grammar.contains_key(rk_str) {
                warnings.push(format!(
                    "[themes] Theme '{}' overrides <{}>, which is not in base grammar.json.",
                    t_str, rk_str
                ));
            }
            for b in branches {
                for cap in rule_re.captures_iter(&b.pattern) {
                    let target = cap[1].to_string();
                    referenced_rules.insert(target.clone());
                    if !engine.base_grammar.contains_key(target.as_str())
                        && !cfg.rule_overrides.contains_key(target.as_str())
                    {
                        errors.push(format!(
                            "[themes] '{}' override <{}> references undefined <{}>.",
                            t_str, rk_str, target
                        ));
                    }
                }
                for cap in slot_re.captures_iter(&b.pattern) {
                    let slot = cap[1].to_string();
                    referenced_slots.insert(slot.clone());
                    if !engine.base_vocab.contains_key(slot.as_str()) {
                        errors.push(format!(
                            "[themes] '{}' override <{}> references undefined {{{}}}.",
                            t_str, rk_str, slot
                        ));
                    }
                }
            }
        }
    }

    let mut unused_rules: Vec<&str> = engine
        .base_grammar
        .keys()
        .map(|r| &**r)
        .filter(|r| !referenced_rules.contains(*r))
        .collect();
    unused_rules.sort_unstable();
    for r in unused_rules {
        warnings.push(format!("[grammar] Unused rule <{}> is never referenced.", r));
    }

    let mut unused_slots: Vec<&str> = engine
        .base_vocab
        .keys()
        .map(|s| &**s)
        .filter(|s| !referenced_slots.contains(*s))
        .collect();
    unused_slots.sort_unstable();
    for s in unused_slots {
        warnings.push(format!(
            "[vocab] Unused slot {{{}}} is never referenced in grammar or themes.",
            s
        ));
    }

    let total_vocab: usize = engine.base_vocab.values().map(Vec::len).sum();
    println!(
        "Audited {} grammar rules, {} vocab entries ({} slots), and {} themes.\n",
        engine.base_grammar.len(),
        total_vocab,
        engine.base_vocab.len(),
        engine.themes.len()
    );

    let (c_red, c_yellow, c_green, c_reset) = if use_ansi {
        ("\x1b[91m", "\x1b[93m", "\x1b[92m", "\x1b[0m")
    } else {
        ("", "", "", "")
    };

    if !errors.is_empty() {
        println!("{}ERRORS ({}):{}", c_red, errors.len(), c_reset);
        for e in &errors {
            println!("  [ERROR] {}", e);
        }
        println!();
    }

    if !warnings.is_empty() {
        println!("{}WARNINGS ({}):{}", c_yellow, warnings.len(), c_reset);
        for w in &warnings {
            println!("  [WARN]  {}", w);
        }
        println!();
    }

    if errors.is_empty() && warnings.is_empty() {
        println!("{}All checks passed with 0 errors and 0 warnings.{}", c_green, c_reset);
    }

    let ok = errors.is_empty() && (!strict || warnings.is_empty());
    Ok(ok)
}

pub fn run_coverage_audit(
    engine: &PromptEngine,
    min_tag_count: usize,
    min_theme_boosts: usize,
    min_slot_size: usize,
    min_theme_hits: usize,
) -> Result<()> {
    let rule_re = Regex::new(r"<([A-Z0-9_]+)>").unwrap();
    let slot_re = Regex::new(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}").unwrap();

    let mut tag_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut tag_slots: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut untagged: Vec<String> = Vec::new();
    let mut small_slots: Vec<(&str, usize)> = Vec::new();
    let mut total_entries = 0usize;

    for (slot, entries) in &engine.base_vocab {
        let s_str: &str = slot;
        total_entries += entries.len();
        if entries.len() < min_slot_size {
            small_slots.push((s_str, entries.len()));
        }
        for entry in entries {
            if entry.tags.is_empty() {
                untagged.push(format!("{{{}}} -> \"{}\"", s_str, entry.value));
            }
            for t in &entry.tags {
                let t_str: &str = t;
                *tag_counts.entry(t_str.to_string()).or_insert(0) += 1;
                tag_slots
                    .entry(t_str.to_string())
                    .or_default()
                    .insert(s_str.to_string());
            }
        }
    }

    let mut boost_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut exclude_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut all_tags: BTreeSet<String> = tag_counts.keys().cloned().collect();

    for cfg in engine.themes.values() {
        for t in cfg.tag_multipliers.keys() {
            let t_str: &str = t;
            *boost_counts.entry(t_str.to_string()).or_insert(0) += 1;
            all_tags.insert(t_str.to_string());
        }
        for t in &cfg.exclude_tags {
            let t_str: &str = t;
            *exclude_counts.entry(t_str.to_string()).or_insert(0) += 1;
            all_tags.insert(t_str.to_string());
        }
    }

    println!("{}", "=".repeat(72));
    println!("VOCABULARY, TAG USAGE & THEME COVERAGE AUDIT");
    println!(
        "Slots: {} | Vocab Entries: {} | Unique Tags: {} | Themes: {}",
        engine.base_vocab.len(),
        total_entries,
        all_tags.len(),
        engine.themes.len()
    );
    println!("{}", "=".repeat(72));

    let underrep: Vec<(&String, usize)> = all_tags
        .iter()
        .map(|t| (t, *tag_counts.get(t).unwrap_or(&0)))
        .filter(|(_, c)| *c < min_tag_count)
        .collect();
    println!(
        "\n1. UNDERREPRESENTED TAGS IN VOCAB (< {} entries): {} found",
        min_tag_count,
        underrep.len()
    );
    for (t, c) in underrep {
        println!(
            "   - {:<22} vocab={:>3}, slots={:>2}, boosted_by={:>2}, excluded_by={:>2}",
            t,
            c,
            tag_slots.get(t).map_or(0, BTreeSet::len),
            boost_counts.get(t).unwrap_or(&0),
            exclude_counts.get(t).unwrap_or(&0)
        );
    }

    let underused_themes: Vec<(&String, usize)> = all_tags
        .iter()
        .map(|t| (t, *boost_counts.get(t).unwrap_or(&0)))
        .filter(|(_, b)| *b < min_theme_boosts)
        .collect();
    println!(
        "\n2. UNDERUSED TAGS IN THEMES (< {} theme boosts): {} found",
        min_theme_boosts,
        underused_themes.len()
    );
    for (t, b) in underused_themes {
        println!(
            "   - {:<22} boosted_by={:>2}, excluded_by={:>2}, vocab_supply={:>3}",
            t,
            b,
            exclude_counts.get(t).unwrap_or(&0),
            tag_counts.get(t).unwrap_or(&0)
        );
    }

    small_slots.sort_by_key(|(_, c)| *c);
    println!(
        "\n3. THIN VOCABULARY SLOTS (< {} entries): {} found",
        min_slot_size,
        small_slots.len()
    );
    for (s, c) in small_slots {
        println!("   - {{{}}}: {} entries", s, c);
    }

    let mut starved: Vec<(&str, usize, usize)> = Vec::new();
    for (t_name, cfg) in &engine.themes {
        let boosted: HashSet<&str> = cfg.tag_multipliers.keys().map(|k| &**k).collect();
        let excluded: HashSet<&str> = cfg.exclude_tags.iter().map(|k| &**k).collect();
        let mut hits = 0usize;
        let mut surviving = 0usize;

        for entries in engine.base_vocab.values() {
            for e in entries {
                if !e.tags.iter().any(|t| excluded.contains(&**t)) {
                    surviving += 1;
                    if e.tags.iter().any(|t| boosted.contains(&**t)) {
                        hits += 1;
                    }
                }
            }
        }
        if hits < min_theme_hits {
            starved.push((&**t_name, hits, surviving));
        }
    }
    starved.sort_by_key(|(_, h, _)| *h);
    println!(
        "\n4. LOW-DENSITY THEMES (< {} matching vocab entries): {} found",
        min_theme_hits,
        starved.len()
    );
    for (name, hits, surviving) in starved.iter().take(20) {
        println!(
            "   - {:<32} {:>3} boosted matches ({} surviving)",
            name, hits, surviving
        );
    }

    let mut rule_refs: HashMap<String, usize> = HashMap::new();
    let mut slot_refs: HashMap<String, usize> = HashMap::new();
    for branches in engine.base_grammar.values() {
        for b in branches {
            for cap in rule_re.captures_iter(&b.pattern) {
                *rule_refs.entry(cap[1].to_string()).or_insert(0) += 1;
            }
            for cap in slot_re.captures_iter(&b.pattern) {
                *slot_refs.entry(cap[1].to_string()).or_insert(0) += 1;
            }
        }
    }
    for cfg in engine.themes.values() {
        for branches in cfg.rule_overrides.values() {
            for b in branches {
                for cap in rule_re.captures_iter(&b.pattern) {
                    *rule_refs.entry(cap[1].to_string()).or_insert(0) += 1;
                }
                for cap in slot_re.captures_iter(&b.pattern) {
                    *slot_refs.entry(cap[1].to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    let underused_rules: Vec<&str> = engine
        .base_grammar
        .keys()
        .map(|r| &**r)
        .filter(|r| !REQUIRED_STARTS.contains(r) && *rule_refs.get(*r).unwrap_or(&0) <= 1)
        .collect();
    println!(
        "\n5. UNDERUSED GRAMMAR RULES (referenced <= 1 time): {} found",
        underused_rules.len()
    );
    for r in underused_rules {
        println!("   - <{}>", r);
    }

    println!("\n6. UNTAGGED VOCAB ENTRIES: {} found", untagged.len());
    for u in untagged.iter().take(15) {
        println!("   - {}", u);
    }

    // 7. Per-slot tag diversity (slots dominated by <= 2 tags)
    let mut low_diversity_slots: Vec<(&str, usize, usize)> = Vec::new();
    for (slot, entries) in &engine.base_vocab {
        let distinct_tags: HashSet<&str> = entries
            .iter()
            .flat_map(|e| e.tags.iter().map(|t| &**t))
            .collect();
        if entries.len() >= min_slot_size && distinct_tags.len() <= 2 {
            low_diversity_slots.push((&**slot, distinct_tags.len(), entries.len()));
        }
    }
    low_diversity_slots.sort_by_key(|(_, d, _)| *d);
    println!(
        "\n7. LOW TAG-DIVERSITY SLOTS (<= 2 unique tags): {} found",
        low_diversity_slots.len()
    );
    for (s, d, total) in low_diversity_slots.iter().take(15) {
        println!("   - {{{}}}: {} unique tags across {} entries", s, d, total);
    }

    // 8. Overly restrictive themes (> 60% of vocabulary excluded)
    let mut over_excluded_themes: Vec<(&str, f64)> = Vec::new();
    if total_entries > 0 {
        for (t_name, cfg) in &engine.themes {
            let excluded: HashSet<&str> = cfg.exclude_tags.iter().map(|k| &**k).collect();
            let surviving = engine
                .base_vocab
                .values()
                .flat_map(|v| v.iter())
                .filter(|e| !e.tags.iter().any(|t| excluded.contains(&**t)))
                .count();
            let pct_surviving = (surviving as f64 / total_entries as f64) * 100.0;
            if pct_surviving < 40.0 {
                over_excluded_themes.push((&**t_name, pct_surviving));
            }
        }
    }
    over_excluded_themes.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    println!(
        "\n8. OVER-RESTRICTIVE THEMES (< 40% vocab surviving): {} found",
        over_excluded_themes.len()
    );
    for (name, pct) in over_excluded_themes.iter().take(15) {
        println!("   - {:<32} {:.1}% vocab surviving", name, pct);
    }

    // 9. Single-branch grammar rules (rules with only 1 pattern and zero branching)
    let mut single_branch_rules: Vec<&str> = engine
        .base_grammar
        .iter()
        .filter(|(_, branches)| branches.len() == 1)
        .map(|(k, _)| &**k)
        .collect();
    single_branch_rules.sort_unstable();
    println!(
        "\n9. SINGLE-BRANCH GRAMMAR RULES (1 pattern only): {} found",
        single_branch_rules.len()
    );
    for r in single_branch_rules.iter().take(20) {
        println!("   - <{}>", r);
    }

    println!("\n{}", "=".repeat(72));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::apply_modifiers;
    use rand::prelude::*;

    #[test]
    fn test_embedded_dataset_lint_and_scale() {
        let engine = PromptEngine::load(None, None, None, 0.55).expect("load embedded");
        assert!(engine.base_grammar.len() >= 250, "expected >= 250 rules");
        assert!(engine.base_vocab.len() >= 160, "expected >= 160 slots");
        assert!(engine.themes.len() >= 7000, "expected >= 7000 themes");
        let passed = run_lint(&engine, true, false).expect("run strict lint");
        assert!(passed, "strict lint must pass with 0 errors and 0 warnings");
    }

    #[test]
    fn test_inline_modifiers() {
        assert_eq!(apply_modifiers("ancient owl", &["article", "cap"]), "An ancient owl");
        assert_eq!(apply_modifiers("fox", &["plural"]), "foxes");
        assert_eq!(apply_modifiers("wolf", &["plural", "upper"]), "WOLVES");
        assert_eq!(apply_modifiers("berry", &["plural"]), "berries");
    }

    #[test]
    fn test_deterministic_seed_and_theme_blend() {
        let engine = PromptEngine::load(None, None, None, 0.55).expect("load embedded");
        let excludes = HashSet::new();
        let mut rng1 = StdRng::seed_from_u64(12345);
        let mut rng2 = StdRng::seed_from_u64(12345);

        let p1 = engine
            .generate(
                "long",
                Some("cyberpunk:0.7+feudal_japan:0.3"),
                None,
                &excludes,
                false,
                false,
                4,
                12345,
                &mut rng1,
            )
            .expect("gen 1");
        let p2 = engine
            .generate(
                "long",
                Some("cyberpunk:0.7+feudal_japan:0.3"),
                None,
                &excludes,
                false,
                false,
                4,
                12345,
                &mut rng2,
            )
            .expect("gen 2");

        assert_eq!(p1.prompt, p2.prompt);
        assert!(p1.word_count >= 35);
    }
}
