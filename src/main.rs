mod audit;
mod engine;
mod model;
mod tui;

use anyhow::{bail, Result};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{generate as gen_completions, Shell};
use engine::PromptEngine;
use model::GeneratedPrompt;
use rand::prelude::*;
use rayon::prelude::*;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tui::{run_tui, TuiLaunchConfig};

fn cli_styles() -> clap::builder::styling::Styles {
    use clap::builder::styling::{AnsiColor, Effects, Styles};
    Styles::styled()
        .header(AnsiColor::BrightCyan.on_default() | Effects::BOLD)
        .usage(AnsiColor::BrightCyan.on_default() | Effects::BOLD)
        .literal(AnsiColor::BrightGreen.on_default() | Effects::BOLD)
        .placeholder(AnsiColor::Cyan.on_default())
        .valid(AnsiColor::BrightGreen.on_default())
        .invalid(AnsiColor::BrightYellow.on_default() | Effects::BOLD)
        .error(AnsiColor::BrightRed.on_default() | Effects::BOLD)
}

#[derive(Parser)]
#[command(
    styles = cli_styles(),
    name = "promptgen",
    version,
    about = "Compiled Rust grammar-based image prompt builder, responsive TUI, linter, auditor, and config merger."
)]
struct Cli {
    #[arg(long, global = true)]
    grammar: Option<PathBuf>,

    #[arg(long, global = true)]
    vocab: Option<PathBuf>,

    #[arg(long, global = true)]
    themes: Option<PathBuf>,

    /// Ignore local JSON files in the current directory and force the built-in compressed bundle
    #[arg(long, global = true)]
    embedded: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate one or more prompts from the CLI
    Generate {
        #[arg(long, default_value = "medium")]
        length: String,
        #[arg(long)]
        theme: Option<String>,
        #[arg(long)]
        list_themes: bool,
        #[arg(long)]
        group_only: bool,
        #[arg(long)]
        exclude: Option<String>,
        #[arg(long)]
        exclude_artists: bool,
        #[arg(long, default_value_t = 0.55)]
        tag_balance: f64,
        #[arg(long, default_value_t = 2)]
        max_depth: usize,
        #[arg(long)]
        min_words: Option<usize>,
        #[arg(long)]
        max_words: Option<usize>,
        #[arg(long, default_value_t = 1)]
        count: usize,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        template: Option<String>,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        stats: bool,
        #[arg(long, default_value = "auto")]
        color: String,
        #[arg(long)]
        clip: bool,
        #[arg(long)]
        quiet: bool,
        /// Save the resolved --theme blend into themes.json under this custom name
        #[arg(long)]
        save_theme: Option<String>,
        /// Generate N connected storyboard frames sharing the same character, setting, and lighting
        #[arg(long)]
        sequence: Option<usize>,
        /// Generate today's deterministic Prompt of the Day (YYYYMMDD UTC seed)
        #[arg(long)]
        daily: bool,
    },
    /// Launch the responsive landscape/portrait interactive TUI playground
    Tui {
        #[arg(long, default_value = "random")]
        theme: String,
        #[arg(long, default_value = "none")]
        secondary_theme: String,
        #[arg(long, default_value_t = 0.70)]
        ratio: f64,
        #[arg(long, default_value = "long")]
        length: String,
        #[arg(long)]
        group_only: bool,
        #[arg(long)]
        exclude: Option<String>,
        #[arg(long)]
        exclude_artists: bool,
        #[arg(long, default_value_t = 0.55)]
        tag_balance: f64,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        template: Option<String>,
        #[arg(long, default_value = "favorites")]
        favorites: String,
        #[arg(long, default_value = "auto")]
        color: String,
        #[arg(long)]
        clip: bool,
    },
    /// Lint grammar, vocabulary, and themes for syntax errors and recursive base cases
    Lint {
        #[arg(long)]
        strict: bool,
        #[arg(long, default_value = "auto")]
        color: String,
    },
    /// Audit vocabulary tag density, slot depth, and theme coverage
    Audit {
        #[arg(long, default_value_t = 12)]
        min_tag_count: usize,
        #[arg(long, default_value_t = 2)]
        min_theme_boosts: usize,
        #[arg(long, default_value_t = 8)]
        min_slot_size: usize,
        #[arg(long, default_value_t = 25)]
        min_theme_hits: usize,
    },
    /// Safely deep-merge a patch JSON file into target grammar, vocab, or themes JSON
    Merge {
        target: PathBuf,
        patch: PathBuf,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        backup: bool,
    },
    /// Generate shell completion script (bash, zsh, fish, powershell, elvish)
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
}

fn resolve_config_path(flag: Option<PathBuf>, default_name: &str, force_embedded: bool) -> Option<PathBuf> {
    if force_embedded {
        return flag;
    }
    if flag.is_some() {
        return flag;
    }
    let local = PathBuf::from(default_name);
    if local.exists() {
        Some(local)
    } else {
        None
    }
}

fn resolve_ansi(color_flag: &str) -> bool {
    let no_color = std::env::var("NO_COLOR").is_ok();
    match color_flag {
        "on" => true,
        "off" => false,
        _ => !no_color && io::stdout().is_terminal(),
    }
}

fn utc_yyyymmdd() -> u64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Civil-from-days algorithm (Howard Hinnant)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y } as u64;
    year * 10_000 + m * 100 + d
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let g_path = resolve_config_path(cli.grammar, "grammar.json", cli.embedded);
    let v_path = resolve_config_path(cli.vocab, "vocab.json", cli.embedded);
    let t_path = resolve_config_path(cli.themes, "themes.json", cli.embedded);

    let cmd = cli.command.unwrap_or(Commands::Generate {
        length: "simple".to_string(),
        theme: None,
        list_themes: false,
        group_only: false,
        exclude: None,
        exclude_artists: false,
        tag_balance: 0.55,
        max_depth: 2,
        min_words: None,
        max_words: None,
        count: 1,
        seed: None,
        template: None,
        output: None,
        stats: false,
        color: "auto".to_string(),
        clip: false,
        quiet: false,
        save_theme: None,
        sequence: None,
        daily: false,
    });

    match cmd {
        Commands::Merge {
            target,
            patch,
            dry_run,
            backup,
        } => {
            run_merge(&target, &patch, dry_run, backup)?;
        }
        Commands::Completions { shell } => {
            let mut cmd = Cli::command();
            gen_completions(shell, &mut cmd, "promptgen", &mut io::stdout());
        }
        Commands::Lint { strict, color } => {
            let engine = PromptEngine::load(g_path.as_deref(), v_path.as_deref(), t_path.as_deref(), 0.55)?;
            let passed = audit::run_lint(&engine, strict, resolve_ansi(&color))?;
            if !passed {
                std::process::exit(1);
            }
        }
        Commands::Audit {
            min_tag_count,
            min_theme_boosts,
            min_slot_size,
            min_theme_hits,
        } => {
            let engine = PromptEngine::load(g_path.as_deref(), v_path.as_deref(), t_path.as_deref(), 0.55)?;
            audit::run_coverage_audit(&engine, min_tag_count, min_theme_boosts, min_slot_size, min_theme_hits)?;
        }
        Commands::Tui {
            theme,
            secondary_theme,
            ratio,
            length,
            group_only,
            exclude,
            exclude_artists,
            tag_balance,
            seed,
            template,
            favorites,
            color,
            clip,
        } => {
            let engine = PromptEngine::load(
                g_path.as_deref(),
                v_path.as_deref(),
                t_path.as_deref(),
                tag_balance,
            )?;
            run_tui(
                &engine,
                TuiLaunchConfig {
                    theme,
                    secondary_theme,
                    ratio,
                    length,
                    group_only,
                    exclude: parse_excludes(exclude.as_deref()),
                    exclude_artists,
                    seed,
                    template,
                    favorites,
                    color,
                    clip,
                },
            )?;
        }
        Commands::Generate {
            length,
            theme,
            list_themes,
            group_only,
            exclude,
            exclude_artists,
            tag_balance,
            max_depth,
            min_words,
            max_words,
            count,
            seed,
            template,
            output,
            stats,
            color,
            clip,
            quiet,
            save_theme,
            sequence,
            daily,
        } => {
            let engine = PromptEngine::load(
                g_path.as_deref(),
                v_path.as_deref(),
                t_path.as_deref(),
                tag_balance,
            )?;

            let use_ansi = resolve_ansi(&color);
            let (c_cyan, c_green, c_yellow, c_magenta, c_dim, c_bold, c_reset) = if use_ansi {
                ("\x1b[96m", "\x1b[92m", "\x1b[93m", "\x1b[95m", "\x1b[2m", "\x1b[1m", "\x1b[0m")
            } else {
                ("", "", "", "", "", "", "")
            };

            if list_themes {
                let mut names: Vec<&str> = engine.themes.keys().map(AsRef::as_ref).collect();
                names.sort();
                println!("{}{}Available themes ({}):{}", c_cyan, c_bold, names.len(), c_reset);
                for n in names {
                    println!("  {}-{} {}{}{}", c_dim, c_reset, c_green, n, c_reset);
                }
                return Ok(());
            }

            let actual_seed = if daily {
                seed.unwrap_or_else(utc_yyyymmdd)
            } else {
                seed.unwrap_or_else(|| rand::thread_rng().gen())
            };
            let effective_theme: Option<String> = if daily && theme.is_none() {
                Some("random:2".to_string())
            } else {
                theme.clone()
            };
            let theme = effective_theme;
            let extra_excludes = parse_excludes(exclude.as_deref());

            if let Some(ref custom_name) = save_theme {
                let mut probe_rng = StdRng::seed_from_u64(actual_seed);
                let resolved_pairs = engine.resolve_themes(theme.as_deref(), &mut probe_rng)?;
                let target_themes_path = t_path.clone().unwrap_or_else(|| PathBuf::from("themes.json"));
                let mut on_disk: serde_json::Map<String, serde_json::Value> = if target_themes_path.exists() {
                    serde_json::from_str(&fs::read_to_string(&target_themes_path)?)?
                } else {
                    serde_json::Map::new()
                };
                let clean_name: String = custom_name
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                    .collect::<String>()
                    .trim_matches('_')
                    .to_string();
                if !clean_name.is_empty() {
                    let mut mults: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
                    let mut ex_set: std::collections::BTreeSet<String> = extra_excludes.iter().cloned().collect();
                    for (t_name, w) in &resolved_pairs {
                        if let Some(cfg) = engine.themes.get(t_name.as_str()) {
                            for (tag, val) in &cfg.tag_multipliers {
                                *mults.entry(tag.to_string()).or_insert(0.0) += val * w;
                            }
                            for ex in &cfg.exclude_tags {
                                ex_set.insert(ex.to_string());
                            }
                        }
                    }
                    for k in mults.keys() {
                        ex_set.remove(k);
                    }
                    let rounded_mults: serde_json::Map<String, serde_json::Value> = mults
                        .into_iter()
                        .map(|(k, v)| (k, serde_json::json!((v * 1000.0).round() / 1000.0)))
                        .collect();
                    let ex_vec: Vec<String> = ex_set.into_iter().collect();
                    on_disk.insert(
                        clean_name.clone(),
                        serde_json::json!({
                            "tag_multipliers": rounded_mults,
                            "exclude_tags": ex_vec,
                        }),
                    );
                    fs::write(&target_themes_path, serde_json::to_string_pretty(&on_disk)? + "\n")?;
                    eprintln!("Saved custom theme '{}' to {}", clean_name, target_themes_path.display());
                }
            }


            // Pre-warm the theme cache once on the main thread when using a deterministic non-random theme
            if let Some(ref t_spec) = theme {
                if !t_spec.to_ascii_lowercase().contains("random") {
                    let mut warm_rng = StdRng::seed_from_u64(actual_seed);
                    if let Ok(weighted) = engine.resolve_themes(Some(t_spec.as_str()), &mut warm_rng) {
                        let _ = engine.apply_themes(&weighted, &extra_excludes, exclude_artists, group_only);
                    }
                }
            }

            if let Some(seq_len) = sequence {
                let frames = seq_len.max(1);
                let mut seq_rng = StdRng::seed_from_u64(actual_seed);
                let weighted = engine.resolve_themes(theme.as_deref(), &mut seq_rng)?;
                let applied = engine.apply_themes(&weighted, &extra_excludes, exclude_artists, group_only);

                let anchor_slots = [
                    "CAST_AND_ARCHETYPE",
                    "FRANCHISE_ENSEMBLE_CAST",
                    "SUBJECT",
                    "COSTUME_AND_ARMOR_CRAFT",
                    "SETTING",
                    "ARCHITECTURAL_INTERIOR",
                    "REGIONAL_ARCHITECTURE",
                    "MICRO_SETTING",
                    "BIOME_AND_GEOGRAPHIC_MARVEL",
                    "VEHICLE_AND_CRAFT_TYPE",
                    "CURATED_ARTIFACT_ITEM",
                    "LIGHTING_SIGNATURE",
                    "ATMOSPHERIC_AND_OPTICAL_EFFECT",
                    "TIME_OF_DAY",
                ];
                let mut pinned: std::collections::HashMap<String, String> = std::collections::HashMap::new();
                for slot_name in anchor_slots {
                    if let Some(entries) = applied.1.get(slot_name) {
                        if !entries.is_empty() {
                            let idx = seq_rng.gen_range(0..entries.len());
                            pinned.insert(slot_name.to_string(), entries[idx].value.to_string());
                        }
                    }
                }

                let shot_progression = [
                    "wide-angle 18mm environmental establishing shot",
                    "medium-long tracking shot advancing into the scene",
                    "intimate over-the-shoulder close-up framing",
                    "dramatic low-angle climax composition",
                    "quiet reflective twilight resolution shot",
                ];

                let theme_label: String = weighted
                    .iter()
                    .map(|(n, w)| format!("{} ({:.0}%)", n, w * 100.0))
                    .collect::<Vec<_>>()
                    .join(" + ");
                let resolved_spec: String = weighted
                    .iter()
                    .map(|(n, w)| format!("{}:{}", n, w))
                    .collect::<Vec<_>>()
                    .join("+");
                println!(
                    "{}{}Storyboard Sequence ({} frames · seed {} · {}){}",
                    c_cyan, c_bold, frames, actual_seed, theme_label, c_reset
                );

                for frame_idx in 0..frames {
                    let frame_seed = actual_seed.wrapping_add((frame_idx as u64) * 7919);
                    let mut frame_rng = StdRng::seed_from_u64(frame_seed);
                    let base = engine.generate(
                        "long",
                        Some(&resolved_spec),
                        None,
                        &extra_excludes,
                        exclude_artists,
                        group_only,
                        max_depth,
                        frame_seed,
                        &mut frame_rng,
                    )?;
                    let spans = engine.parse_slot_spans(&base.template);
                    let mut rendered = String::with_capacity(base.template.len() + 64);
                    let mut last = 0;
                    for (start, end, slot_key, mods) in spans {
                        rendered.push_str(&base.template[last..start]);
                        let val_str = if slot_key == "CAMERA_ANGLE_AND_FRAMING" {
                            shot_progression[frame_idx % shot_progression.len()].to_string()
                        } else if let Some(pval) = pinned.get(slot_key.as_str()) {
                            pval.clone()
                        } else if let Some(entries) = applied.1.get(slot_key.as_str()) {
                            if entries.is_empty() {
                                slot_key.clone()
                            } else {
                                entries[frame_rng.gen_range(0..entries.len())].value.to_string()
                            }
                        } else {
                            slot_key.clone()
                        };
                        let mod_refs: Vec<&str> = mods.iter().map(String::as_str).collect();
                        rendered.push_str(&crate::engine::apply_modifiers(&val_str, &mod_refs));
                        last = end;
                    }
                    rendered.push_str(&base.template[last..]);
                    let clean = engine.clean_prose(&rendered);
                    println!(
                        "  {}[Frame {}/{}]{} {}",
                        c_yellow,
                        frame_idx + 1,
                        frames,
                        c_reset,
                        clean
                    );
                }
                return Ok(());
            }

            // Generate each prompt slot in parallel across all CPU cores with deterministic per-index seeds
            let parallel_items: Vec<Result<Option<GeneratedPrompt>>> = (0..count)
                .into_par_iter()
                .map(|idx| {
                    let mut local_rng = StdRng::seed_from_u64(actual_seed.wrapping_add(idx as u64));
                    for attempt in 0..25u64 {
                        if attempt > 0 {
                            let retry_seed = actual_seed
                                .wrapping_add((idx as u64).wrapping_mul(1_000_003))
                                .wrapping_add(attempt);
                            local_rng = StdRng::seed_from_u64(retry_seed);
                        }
                        let item = engine.generate(
                            &length,
                            theme.as_deref(),
                            template.as_deref(),
                            &extra_excludes,
                            exclude_artists,
                            group_only,
                            max_depth,
                            actual_seed,
                            &mut local_rng,
                        )?;

                        if let Some(min_w) = min_words {
                            if item.word_count < min_w {
                                continue;
                            }
                        }
                        if let Some(max_w) = max_words {
                            if item.word_count > max_w {
                                continue;
                            }
                        }
                        return Ok(Some(item));
                    }
                    Ok(None)
                })
                .collect();

            let mut results: Vec<GeneratedPrompt> = Vec::with_capacity(count);
            for res in parallel_items {
                if let Some(item) = res? {
                    results.push(item);
                }
            }

            if results.len() < count {
                eprintln!(
                    "Warning: Only matched {}/{} prompts within word window [{}..{}].",
                    results.len(),
                    count,
                    min_words.unwrap_or(0),
                    max_words.map(|m| m.to_string()).unwrap_or_else(|| "inf".to_string()),
                );
            }

            let suppress = quiet || (output.is_some() && count > 10);
            let slot_hl_re = Regex::new(r"(\{[A-Z0-9_]+(?:\.[a-z]+)*\})").unwrap();

            if !suppress {
                for (i, r) in results.iter().enumerate() {
                    if count > 1 {
                        println!("{}{}=== Prompt {} ==={}", c_cyan, c_bold, i + 1, c_reset);
                    }
                    let colored_tpl = if use_ansi {
                        slot_hl_re
                            .replace_all(&r.template, format!("{}$1{}{}", c_yellow, c_reset, c_dim))
                            .to_string()
                    } else {
                        r.template.clone()
                    };
                    println!("{}Seed     :{} {}", c_cyan, c_reset, r.seed);
                    println!("{}Theme    :{} {}{}{}", c_cyan, c_reset, c_magenta, r.theme, c_reset);
                    println!("{}Words    :{} {}", c_cyan, c_reset, r.word_count);
                    println!("{}Template :{} {}{}{}", c_cyan, c_reset, c_dim, colored_tpl, c_reset);
                    println!("{}Prompt   :{} {}{}{}\n", c_green, c_bold, c_green, r.prompt, c_reset);
                }
            }

            if let Some(out_path) = &output {
                export_results(&results, out_path)?;
                println!("Exported {} prompts to {}", results.len(), out_path.display());
            }

            if clip && !results.is_empty() {
                let joined = results
                    .iter()
                    .map(|r| r.prompt.as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                copy_clip(&joined);
            }

            if stats {
                print_batch_stats(&results, use_ansi);
            }
        }
    }

    Ok(())
}

fn parse_excludes(raw: Option<&str>) -> HashSet<String> {
    raw.unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn export_results(results: &[GeneratedPrompt], path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    let mut file = File::create(path)?;
    match ext.as_str() {
        "txt" => {
            for r in results {
                writeln!(file, "{}", r.prompt)?;
            }
        }
        "jsonl" => {
            for r in results {
                writeln!(file, "{}", serde_json::to_string(r)?)?;
            }
        }
        "json" => {
            writeln!(file, "{}", serde_json::to_string_pretty(results)?)?;
        }
        _ => bail!("Unsupported export extension '.{}'. Use .txt, .jsonl, or .json.", ext),
    }
    Ok(())
}

fn copy_clip(text: &str) {
    let tools: [(&str, &[&str]); 4] = [
        ("pbcopy", &[]),
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for (bin, args) in tools {
        if let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if let Ok(status) = child.wait() {
                if status.success() {
                    println!("Copied prompt(s) to clipboard via {}.", bin);
                    return;
                }
            }
        }
    }
    eprintln!("Warning: --clip requested, but no clipboard utility (pbcopy/wl-copy/xclip/xsel) was found.");
}

fn print_batch_stats(results: &[GeneratedPrompt], use_ansi: bool) {
    let total = results.len();
    if total == 0 {
        return;
    }

    let (c_cyan, c_green, c_yellow, c_magenta, c_bold, c_dim, c_reset) = if use_ansi {
        ("\x1b[96m", "\x1b[92m", "\x1b[93m", "\x1b[95m", "\x1b[1m", "\x1b[2m", "\x1b[0m")
    } else {
        ("", "", "", "", "", "", "")
    };

    let mut wcs: Vec<usize> = results.iter().map(|r| r.word_count).collect();
    wcs.sort_unstable();
    let min_w = wcs[0];
    let max_w = wcs[wcs.len() - 1];
    let avg_w = wcs.iter().sum::<usize>() as f64 / (total as f64);
    let median_w = if wcs.len() % 2 == 1 {
        wcs[wcs.len() / 2] as f64
    } else {
        (wcs[wcs.len() / 2 - 1] + wcs[wcs.len() / 2]) as f64 / 2.0
    };
    let over_60 = wcs.iter().filter(|&&w| w > 60).count();

    let unique_prompts: HashSet<&str> = results.iter().map(|r| r.prompt.as_str()).collect();
    let unique_templates: HashSet<&str> = results.iter().map(|r| r.template.as_str()).collect();

    let mut theme_counts: HashMap<&str, usize> = HashMap::new();
    let mut tag_counts: HashMap<&str, usize> = HashMap::new();
    let mut slot_counts: HashMap<&str, usize> = HashMap::new();

    for r in results {
        if r.themes_raw.is_empty() {
            *theme_counts.entry("none").or_insert(0) += 1;
        } else {
            for t in &r.themes_raw {
                *theme_counts.entry(t.as_str()).or_insert(0) += 1;
            }
        }
        for t in &r.tags_used {
            *tag_counts.entry(t.as_str()).or_insert(0) += 1;
        }
        for s in &r.slots_used {
            *slot_counts.entry(s.as_str()).or_insert(0) += 1;
        }
    }

    println!("{}{}{}", c_dim, "=".repeat(56), c_reset);
    println!("{}{}BATCH STATISTICS ({} prompts){}", c_cyan, c_bold, total, c_reset);
    println!("{}{}{}", c_dim, "=".repeat(56), c_reset);
    println!(
        "{}Uniqueness  :{} {}{}/{}{} unique prompts ({}{:.1}%{})",
        c_cyan, c_reset, c_bold, unique_prompts.len(), total, c_reset, c_green,
        (unique_prompts.len() as f64 / total as f64) * 100.0, c_reset
    );
    println!(
        "{}Templates   :{} {}{}/{}{} unique structures ({}{:.1}%{})",
        c_cyan, c_reset, c_bold, unique_templates.len(), total, c_reset, c_green,
        (unique_templates.len() as f64 / total as f64) * 100.0, c_reset
    );
    println!(
        "{}Word Count  :{} min={}, avg={}{:.1}{}, median={:.1}, max={}",
        c_cyan, c_reset, min_w, c_bold, avg_w, c_reset, median_w, max_w
    );
    println!(
        "{}Over 60w    :{} {}/{} prompts ({:.1}%) exceeded 60 words",
        c_cyan, c_reset, over_60, total, (over_60 as f64 / total as f64) * 100.0
    );

    println!("\n{}{}Top Themes Activated:{}", c_magenta, c_bold, c_reset);
    for (name, cnt) in top_n(&theme_counts, 10) {
        println!(
            "  - {}{:<26}{} {:>4} ({:.1}%)",
            c_magenta, name, c_reset, cnt, (cnt as f64 / total as f64) * 100.0
        );
    }

    println!("\n{}{}Top 15 Vocabulary Tags Triggered:{}", c_yellow, c_bold, c_reset);
    for (tag, cnt) in top_n(&tag_counts, 15) {
        println!(
            "  - {}{:<26}{} {:>4} ({:.1}%)",
            c_yellow, tag, c_reset, cnt, (cnt as f64 / total as f64) * 100.0
        );
    }

    println!("\n{}{}Top 10 Grammar Slots Filled:{}", c_cyan, c_bold, c_reset);
    for (slot, cnt) in top_n(&slot_counts, 10) {
        println!("  - {}{:<26}{} {:>4}", c_cyan, slot, c_reset, cnt);
    }
    println!("{}{}{}", c_dim, "=".repeat(56), c_reset);
}

fn top_n<'a>(map: &HashMap<&'a str, usize>, n: usize) -> Vec<(&'a str, usize)> {
    let mut items: Vec<(&'a str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    items.truncate(n);
    items
}

fn run_merge(target_path: &Path, patch_path: &Path, dry_run: bool, backup: bool) -> Result<()> {
    let target_str = fs::read_to_string(target_path)?;
    let patch_str = fs::read_to_string(patch_path)?;

    let mut target_val: Value = serde_json::from_str(&target_str)?;
    let patch_val: Value = serde_json::from_str(&patch_str)?;

    let Some(target_obj) = target_val.as_object_mut() else {
        bail!("Target '{}' must be a top-level JSON object.", target_path.display());
    };
    let Some(patch_obj) = patch_val.as_object() else {
        bail!("Patch '{}' must be a top-level JSON object.", patch_path.display());
    };

    let mut added_items = 0usize;
    let mut updated_keys = 0usize;

    for (key, p_val) in patch_obj {
        match (target_obj.get_mut(key), p_val) {
            (Some(Value::Array(t_arr)), Value::Array(p_arr)) => {
                let mut seen_keys: HashSet<String> = t_arr
                    .iter()
                    .filter_map(|item| {
                        item.get("value")
                            .or_else(|| item.get("pattern"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_lowercase())
                    })
                    .collect();

                for p_item in p_arr {
                    let dedup_id = p_item
                        .get("value")
                        .or_else(|| p_item.get("pattern"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_lowercase());

                    if let Some(id) = dedup_id {
                        if seen_keys.insert(id) {
                            t_arr.push(p_item.clone());
                            added_items += 1;
                        }
                    } else if !t_arr.contains(p_item) {
                        t_arr.push(p_item.clone());
                        added_items += 1;
                    }
                }
            }
            (Some(Value::Object(t_sub)), Value::Object(p_sub)) => {
                for (sub_k, sub_v) in p_sub {
                    if let (Some(Value::Array(ta)), Value::Array(pa)) =
                        (t_sub.get_mut(sub_k), sub_v)
                    {
                        for item in pa {
                            if !ta.contains(item) {
                                ta.push(item.clone());
                                added_items += 1;
                            }
                        }
                    } else if let (Some(Value::Object(to)), Value::Object(po)) =
                        (t_sub.get_mut(sub_k), sub_v)
                    {
                        for (ik, iv) in po {
                            to.insert(ik.clone(), iv.clone());
                            updated_keys += 1;
                        }
                    } else {
                        t_sub.insert(sub_k.clone(), sub_v.clone());
                        updated_keys += 1;
                    }
                }
            }
            _ => {
                target_obj.insert(key.clone(), p_val.clone());
                updated_keys += 1;
            }
        }
    }

    if dry_run {
        println!(
            "[DRY-RUN] Would merge '{}' into '{}': +{} list items, {} keys added/updated.",
            patch_path.display(),
            target_path.display(),
            added_items,
            updated_keys
        );
        return Ok(());
    }

    if backup {
        let mut bak = target_path.as_os_str().to_os_string();
        bak.push(".bak");
        fs::copy(target_path, &bak)?;
    }

    let formatted = serde_json::to_string_pretty(&target_val)? + "\n";
    fs::write(target_path, formatted)?;
    println!(
        "Merged '{}' into '{}': +{} list items, {} keys added/updated.",
        patch_path.display(),
        target_path.display(),
        added_items,
        updated_keys
    );
    Ok(())
}
