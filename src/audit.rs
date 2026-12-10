use crate::engine::PromptEngine;
use crate::model::Text;
use anyhow::Result;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const VALID_MODIFIERS: [&str; 5] = ["plural", "article", "cap", "upper", "lower"];
const REQUIRED_STARTS: [&str; 4] = ["PROMPT_SHORT", "PROMPT_MEDIUM", "PROMPT_LONG", "PROMPT_MAX"];

pub fn find_terminating_rules(engine: &PromptEngine, rule_re: &Regex) -> HashSet<Text> {
    let mut terminating: HashSet<Text> = HashSet::new();
    let mut changed = true;

    while changed {
        changed = false;
        for (rule_name, branches) in &engine.base_grammar {
            if terminating.contains(rule_name) {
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
                    terminating.insert(rule_name.clone());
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

    let mut referenced_rules: HashSet<Text> =
        REQUIRED_STARTS.iter().map(|s| s.to_string()).collect();
    let mut referenced_slots: HashSet<Text> = HashSet::new();
    let mut adjacency: HashMap<String, HashSet<Text>> = HashMap::new();

    let mut sorted_rules: Vec<&Text> = engine.base_grammar.keys().collect();
    sorted_rules.sort();

    for rule_name in sorted_rules {
        let branches = &engine.base_grammar[rule_name];
        if branches.is_empty() {
            errors.push(format!("[grammar] Rule <{}> must be non-empty.", rule_name));
            continue;
        }
        let mut total_w = 0.0;
        let mut seen_pats: HashSet<Text> = HashSet::new();

        for (idx, b) in branches.iter().enumerate() {
            total_w += b.weight.max(0.0);
            if b.weight <= 0.0 {
                warnings.push(format!(
                    "[grammar] <{}>[{}] has non-positive weight ({}).",
                    rule_name, idx, b.weight
                ));
            }
            if !seen_pats.insert(b.pattern.clone()) {
                warnings.push(format!(
                    "[grammar] Duplicate pattern in <{}>: \"{}\"",
                    rule_name, b.pattern
                ));
            }

            for cap in rule_re.captures_iter(&b.pattern) {
                let target = cap[1].to_string();
                referenced_rules.insert(target.clone());
                adjacency
                    .entry(rule_name.clone())
                    .or_default()
                    .insert(target.clone());
                if !engine.base_grammar.contains_key(target.as_str()) {
                    errors.push(format!(
                        "[grammar] <{}> references undefined rule <{}>.",
                        rule_name, target
                    ));
                }
            }

            for cap in slot_re.captures_iter(&b.pattern) {
                let slot = cap[1].to_string();
                referenced_slots.insert(slot.clone());
                if !engine.base_vocab.contains_key(slot.as_str()) {
                    errors.push(format!(
                        "[grammar] <{}> references undefined slot {{{}}}.",
                        rule_name, slot
                    ));
                }
                for m in cap[2].split('.').filter(|s| !s.is_empty()) {
                    if !VALID_MODIFIERS.contains(&m) {
                        errors.push(format!(
                            "[grammar] <{}> uses unknown modifier '.{}' on {{{}}}.",
                            rule_name, m, slot
                        ));
                    }
                }
            }
        }

        if total_w <= 0.0 {
            errors.push(format!(
                "[grammar] Rule <{}> has zero total weight across all branches.",
                rule_name
            ));
        }
    }

    let terminating = find_terminating_rules(engine, &rule_re);
    let mut non_terminating: Vec<String> = engine
        .base_grammar
        .keys()
        .filter(|k| !terminating.contains(*k))
        .cloned()
        .collect();
    non_terminating.sort();

    if !non_terminating.is_empty() {
        let non_term_set: HashSet<Text> = non_terminating.iter().cloned().collect();
        let mut visiting: HashSet<String> = HashSet::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut reported: HashSet<String> = HashSet::new();

        fn dfs(
            node: &str,
            trail: &mut Vec<String>,
            adj: &HashMap<String, HashSet<Text>>,
            non_term: &HashSet<Text>,
            visiting: &mut HashSet<Text>,
            visited: &mut HashSet<Text>,
            reported: &mut HashSet<Text>,
            errors: &mut Vec<String>,
        ) {
            visiting.insert(node.to_string());
            if let Some(neighbors) = adj.get(node) {
                let mut sorted_n: Vec<&Text> = neighbors.iter().collect();
                sorted_n.sort();
                for nb in sorted_n {
                    if visiting.contains(nb) {
                        if let Some(pos) = trail.iter().position(|x| x == nb) {
                            let cycle_nodes = &trail[pos..];
                            if cycle_nodes.iter().any(|n| non_term.contains(n)) {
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
                    } else if !visited.contains(nb) && adj.contains_key(nb) {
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
            if !visited.contains(r) {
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

    let mut all_vocab_tags: HashSet<Text> = HashSet::new();
    let mut sorted_slots: Vec<&Text> = engine.base_vocab.keys().collect();
    sorted_slots.sort();

    for slot_name in sorted_slots {
        let entries = &engine.base_vocab[slot_name];
        if entries.is_empty() {
            errors.push(format!("[vocab] Slot {{{}}} must be non-empty.", slot_name));
            continue;
        }
        let mut seen_vals: HashSet<Text> = HashSet::new();
        let mut total_w = 0.0;

        for (idx, entry) in entries.iter().enumerate() {
            let trimmed = entry.value.trim();
            total_w += entry.weight.max(0.0);
            if trimmed.is_empty() {
                errors.push(format!("[vocab] {{{}}}[{}] has empty string value.", slot_name, idx));
            }
            if !seen_vals.insert(trimmed.to_lowercase()) {
                warnings.push(format!(
                    "[vocab] Duplicate value in {{{}}}: \"{}\"",
                    slot_name, trimmed
                ));
            }
            if entry.weight <= 0.0 {
                warnings.push(format!(
                    "[vocab] {{{}}}[\"{}\"] has non-positive weight ({}).",
                    slot_name, trimmed, entry.weight
                ));
            }
            for t in &entry.tags {
                all_vocab_tags.insert(t.clone());
            }
        }
        if total_w <= 0.0 {
            errors.push(format!("[vocab] Slot {{{}}} has zero total weight.", slot_name));
        }
    }

    let mut sorted_themes: Vec<&Text> = engine.themes.keys().collect();
    sorted_themes.sort();

    for t_name in sorted_themes {
        let cfg = &engine.themes[t_name];
        let mut boosted: HashSet<Text> = HashSet::new();

        for (tag, &mult) in &cfg.tag_multipliers {
            boosted.insert(tag.clone());
            if !all_vocab_tags.contains(tag) {
                warnings.push(format!(
                    "[themes] Theme '{}' boosts tag '{}', which does not appear in vocab.json.",
                    t_name, tag
                ));
            }
            if mult < 0.0 {
                errors.push(format!(
                    "[themes] Theme '{}' has negative multiplier ({}) for tag '{}'.",
                    t_name, mult, tag
                ));
            }
        }

        for ex in &cfg.exclude_tags {
            if !all_vocab_tags.contains(ex) {
                warnings.push(format!(
                    "[themes] Theme '{}' excludes tag '{}', which does not appear in vocab.json.",
                    t_name, ex
                ));
            }
            if boosted.contains(ex) {
                errors.push(format!(
                    "[themes] Theme '{}' both boosts and excludes tag '{}'.",
                    t_name, ex
                ));
            }
        }

        for (rule_key, branches) in &cfg.rule_overrides {
            if !engine.base_grammar.contains_key(rule_key) {
                warnings.push(format!(
                    "[themes] Theme '{}' overrides <{}>, which is not in base grammar.json.",
                    t_name, rule_key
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
                            t_name, rule_key, target
                        ));
                    }
                }
                for cap in slot_re.captures_iter(&b.pattern) {
                    let slot = cap[1].to_string();
                    referenced_slots.insert(slot.clone());
                    if !engine.base_vocab.contains_key(slot.as_str()) {
                        errors.push(format!(
                            "[themes] '{}' override <{}> references undefined {{{}}}.",
                            t_name, rule_key, slot
                        ));
                    }
                }
            }
        }
    }

    let mut unused_rules: Vec<&Text> = engine
        .base_grammar
        .keys()
        .filter(|r| !referenced_rules.contains(r.as_str()))
        .collect();
    unused_rules.sort();
    for r in unused_rules {
        warnings.push(format!("[grammar] Unused rule <{}> is never referenced.", r));
    }

    let mut unused_slots: Vec<&Text> = engine
        .base_vocab
        .keys()
        .filter(|s| !referenced_slots.contains(s.as_str()))
        .collect();
    unused_slots.sort();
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

    let mut tag_counts: BTreeMap<Text, usize> = BTreeMap::new();
    let mut tag_slots: BTreeMap<Text, BTreeSet<Text>> = BTreeMap::new();
    let mut untagged: Vec<String> = Vec::new();
    let mut small_slots: Vec<(Text, usize)> = Vec::new();
    let mut total_entries = 0usize;

    for (slot, entries) in &engine.base_vocab {
        total_entries += entries.len();
        if entries.len() < min_slot_size {
            small_slots.push((slot.clone(), entries.len()));
        }
        for entry in entries {
            if entry.tags.is_empty() {
                untagged.push(format!("{{{}}} -> \"{}\"", slot, entry.value));
            }
            for t in &entry.tags {
                *tag_counts.entry(t.clone()).or_insert(0) += 1;
                tag_slots.entry(t.clone()).or_default().insert(slot.clone());
            }
        }
    }

    let mut boost_counts: BTreeMap<Text, usize> = BTreeMap::new();
    let mut exclude_counts: BTreeMap<Text, usize> = BTreeMap::new();
    let mut all_tags: BTreeSet<Text> = tag_counts.keys().cloned().collect();

    for cfg in engine.themes.values() {
        for t in cfg.tag_multipliers.keys() {
            *boost_counts.entry(t.clone()).or_insert(0) += 1;
            all_tags.insert(t.clone());
        }
        for t in &cfg.exclude_tags {
            *exclude_counts.entry(t.clone()).or_insert(0) += 1;
            all_tags.insert(t.clone());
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

    let mut starved: Vec<(Text, usize, usize)> = Vec::new();
    for (t_name, cfg) in &engine.themes {
        let boosted: HashSet<&Text> = cfg.tag_multipliers.keys().collect();
        let excluded: HashSet<&Text> = cfg.exclude_tags.iter().collect();
        let mut hits = 0usize;
        let mut surviving = 0usize;

        for entries in engine.base_vocab.values() {
            for e in entries {
                if !e.tags.iter().any(|t| excluded.contains(t)) {
                    surviving += 1;
                    if e.tags.iter().any(|t| boosted.contains(t)) {
                        hits += 1;
                    }
                }
            }
        }
        if hits < min_theme_hits {
            starved.push((t_name.clone(), hits, surviving));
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

    let underused_rules: Vec<&Text> = engine
        .base_grammar
        .keys()
        .filter(|r| !REQUIRED_STARTS.contains(&r.as_ref()) && *rule_refs.get(r.as_str()).unwrap_or(&0) <= 1)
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
    println!("\n{}", "=".repeat(72));
    Ok(())
}
