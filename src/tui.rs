use crate::engine::{apply_modifiers, weighted_choice, PromptEngine};
use crate::model::Text;
use anyhow::Result;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use rand::prelude::*;
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};
use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct SlotInstance {
    pub index: usize,
    pub slot_key: String,
    pub modifiers: Vec<String>,
    pub raw_value: String,
    pub rendered_value: String,
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct PickerEntry {
    pub value: Text,
    pub weight: f64,
    pub tags: Vec<Text>,
}

#[derive(Clone, Debug)]
struct TuiSnapshot {
    template: String,
    slots: Vec<SlotInstance>,
    prompt_text: String,
    active_theme_label: String,
}

pub struct TuiLaunchConfig {
    pub theme: String,
    pub secondary_theme: String,
    pub ratio: f64,
    pub length: String,
    pub group_only: bool,
    pub exclude: HashSet<String>,
    pub exclude_artists: bool,
    pub seed: Option<u64>,
    pub template: Option<String>,
    pub favorites: String,
    pub color: String,
    pub clip: bool,
}

pub struct TuiApp<'a> {
    engine: &'a PromptEngine,
    rng: StdRng,
    seed: u64,
    use_color: bool,
    auto_clip: bool,
    theme_names: Vec<String>,
    primary_idx: usize,
    secondary_idx: usize,
    primary_ratio: f64,
    lengths: [&'static str; 5],
    length_idx: usize,
    group_only: bool,
    exclude_artists: bool,
    extra_excludes: HashSet<String>,
    favorites_base: String,

    template: String,
    slots: Vec<SlotInstance>,
    slot_list_state: ListState,
    prompt_text: String,
    active_theme_label: String,
    status_msg: String,
    saved_count: usize,
    show_help: bool,

    // Slot Value Browser Modal
    picker_active: bool,
    picker_candidates: Vec<PickerEntry>,
    picker_filtered: Vec<PickerEntry>,
    picker_list_state: ListState,
    picker_query: String,

    // Theme Search & Save Blend Modals
    search_active: bool,
    search_secondary_active: bool,
    save_blend_active: bool,
    search_query: String,

    // Undo / Redo History Ring
    undo_stack: Vec<TuiSnapshot>,
    redo_stack: Vec<TuiSnapshot>,
}

impl<'a> TuiApp<'a> {
    pub fn new(engine: &'a PromptEngine, cfg: TuiLaunchConfig) -> Self {
        let seed = cfg.seed.unwrap_or_else(|| rand::thread_rng().gen());
        let rng = StdRng::seed_from_u64(seed);

        let mut theme_names = vec![
            "none".to_string(),
            "random".to_string(),
            "random:2".to_string(),
        ];
        let mut keys: Vec<String> = engine.themes.keys().map(|k| k.to_string()).collect();
        keys.sort();
        theme_names.extend(keys);

        let primary_idx = theme_names
            .iter()
            .position(|t| t == &cfg.theme)
            .unwrap_or(1);
        let secondary_idx = theme_names
            .iter()
            .position(|t| t == &cfg.secondary_theme)
            .unwrap_or(0);

        let lengths = ["simple", "short", "medium", "long", "max"];
        let length_idx = lengths
            .iter()
            .position(|l| l.eq_ignore_ascii_case(&cfg.length))
            .unwrap_or(2);

        let use_color = match cfg.color.as_str() {
            "off" => false,
            "on" => true,
            _ => std::env::var("NO_COLOR").is_err(),
        };

        let mut app = Self {
            engine,
            rng,
            seed,
            use_color,
            auto_clip: cfg.clip,
            theme_names,
            primary_idx,
            secondary_idx,
            primary_ratio: cfg.ratio.clamp(0.05, 0.95),
            lengths,
            length_idx,
            group_only: cfg.group_only,
            exclude_artists: cfg.exclude_artists,
            extra_excludes: cfg.exclude,
            favorites_base: cfg.favorites,
            template: String::new(),
            slots: Vec::new(),
            slot_list_state: ListState::default(),
            prompt_text: String::new(),
            active_theme_label: "random".to_string(),
            status_msg: "Ready. [Enter] Browse Slot | [v] Reroll Slot | [?] Help".to_string(),
            saved_count: 0,
            show_help: false,
            picker_active: false,
            picker_candidates: Vec::new(),
            picker_filtered: Vec::new(),
            picker_list_state: ListState::default(),
            picker_query: String::new(),
            search_active: false,
            search_secondary_active: false,
            save_blend_active: false,
            search_query: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };

        if let Some(tpl) = cfg.template {
            app.template = tpl;
            app.reroll_unlocked();
        } else {
            app.roll_all();
        }
        app
    }

    fn build_theme_spec(&self) -> Option<String> {
        let t1 = &self.theme_names[self.primary_idx];
        let t2 = &self.theme_names[self.secondary_idx];
        if t1 == "none" && t2 == "none" {
            return None;
        }
        if t1 == "none" {
            return Some(t2.clone());
        }
        if t2 == "none" || t1 == t2 {
            return Some(t1.clone());
        }
        let r1 = (self.primary_ratio * 100.0).round() / 100.0;
        let r2 = ((1.0 - r1) * 100.0).round() / 100.0;
        Some(format!("{}:{:.2}+{}:{:.2}", t1, r1, t2, r2))
    }

    fn render_from_slots(&self) -> String {
        let spans = self.engine.parse_slot_spans(&self.template);
        let mut out = String::with_capacity(self.template.len() + 64);
        let mut last = 0;
        for (idx, (start, end, _, _)) in spans.into_iter().enumerate() {
            out.push_str(&self.template[last..start]);
            if let Some(s) = self.slots.get(idx) {
                out.push_str(&s.rendered_value);
            }
            last = end;
        }
        out.push_str(&self.template[last..]);
        self.engine.clean_prose(&out)
    }

    fn current_snapshot(&self) -> TuiSnapshot {
        TuiSnapshot {
            template: self.template.clone(),
            slots: self.slots.clone(),
            prompt_text: self.prompt_text.clone(),
            active_theme_label: self.active_theme_label.clone(),
        }
    }

    fn apply_snapshot(&mut self, snap: TuiSnapshot) {
        self.template = snap.template;
        self.slots = snap.slots;
        self.prompt_text = snap.prompt_text;
        self.active_theme_label = snap.active_theme_label;
        if self.slots.is_empty() {
            self.slot_list_state.select(None);
        } else {
            let sel = self.slot_list_state.selected().unwrap_or(0).min(self.slots.len() - 1);
            self.slot_list_state.select(Some(sel));
        }
    }

    fn push_undo(&mut self) {
        if self.prompt_text.is_empty() {
            return;
        }
        let snap = self.current_snapshot();
        if self.undo_stack.len() >= 25 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    fn undo_step(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.current_snapshot();
            self.redo_stack.push(cur);
            self.apply_snapshot(prev);
            self.status_msg = format!("Undid change ({} left in undo history).", self.undo_stack.len());
        } else {
            self.status_msg = "Nothing to undo.".to_string();
        }
    }

    fn redo_step(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.current_snapshot();
            self.undo_stack.push(cur);
            self.apply_snapshot(next);
            self.status_msg = format!("Redid change ({} left in redo history).", self.redo_stack.len());
        } else {
            self.status_msg = "Nothing to redo.".to_string();
        }
    }

    fn roll_all(&mut self) {
        self.push_undo();
        let spec = self.build_theme_spec();
        let weighted = match self.engine.resolve_themes(spec.as_deref(), &mut self.rng) {
            Ok(w) => w,
            Err(e) => {
                self.status_msg = format!("Theme error: {}", e);
                return;
            }
        };
        let applied = self.engine.apply_themes(
            &weighted,
            &self.extra_excludes,
            self.exclude_artists,
            self.group_only,
        );
        let len = self.lengths[self.length_idx];
        match self.engine.build_template(len, &applied.0, 4, &mut self.rng) {
            Ok(tpl) => {
                self.template = tpl;
                self.reroll_unlocked_with(weighted);
            }
            Err(e) => self.status_msg = format!("Grammar error: {}", e),
        }
    }

    fn reroll_unlocked(&mut self) {
        self.push_undo();
        let spec = self.build_theme_spec();
        if let Ok(w) = self.engine.resolve_themes(spec.as_deref(), &mut self.rng) {
            self.reroll_unlocked_with(w);
        }
    }

    fn reroll_unlocked_with(&mut self, weighted: Vec<(String, f64)>) {
        self.active_theme_label = if weighted.is_empty() {
            "none".to_string()
        } else {
            weighted
                .iter()
                .map(|(n, r)| format!("{} ({:.0}%)", n, r * 100.0))
                .collect::<Vec<_>>()
                .join(" + ")
        };

        let applied = self.engine.apply_themes(
            &weighted,
            &self.extra_excludes,
            self.exclude_artists,
            self.group_only,
        );
        let vocab = &applied.1;
        let prefer_long = self.lengths[self.length_idx] == "max";
        let spans = self.engine.parse_slot_spans(&self.template);

        let mut used: HashSet<String> = self
            .slots
            .iter()
            .filter(|s| s.locked && s.index < spans.len())
            .map(|s| s.raw_value.to_lowercase())
            .collect();

        let mut new_slots = Vec::with_capacity(spans.len());
        for (idx, (_, _, slot_key, mods)) in spans.into_iter().enumerate() {
            if let Some(prev) = self.slots.get(idx) {
                if prev.locked && prev.slot_key == slot_key {
                    new_slots.push(prev.clone());
                    continue;
                }
            }
            let (raw, rendered) =
                self.pick_value(&slot_key, &mods, &vocab, &mut used, prefer_long);
            new_slots.push(SlotInstance {
                index: idx,
                slot_key,
                modifiers: mods,
                raw_value: raw,
                rendered_value: rendered,
                locked: false,
            });
        }

        let prev_sel = self.slot_list_state.selected().unwrap_or(0);
        self.slots = new_slots;
        if self.slots.is_empty() {
            self.slot_list_state.select(None);
        } else {
            self.slot_list_state
                .select(Some(prev_sel.min(self.slots.len() - 1)));
        }

        self.prompt_text = self.render_from_slots();
        if self.auto_clip {
            self.copy_clipboard(true);
        }
    }

    fn pick_value(
        &mut self,
        slot_key: &str,
        mods: &[String],
        vocab: &crate::model::VocabMap,
        used: &mut HashSet<String>,
        prefer_long: bool,
    ) -> (String, String) {
        let Some(cands) = vocab.get(slot_key) else {
            return (slot_key.to_string(), slot_key.to_string());
        };
        if cands.is_empty() {
            return (slot_key.to_string(), slot_key.to_string());
        }
        let unused: Vec<_> = cands
            .iter()
            .filter(|c| !used.contains(&c.value.to_lowercase()))
            .collect();
        let pool: Vec<_> = if unused.is_empty() {
            cands.iter().collect()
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
            &mut self.rng,
        );
        used.insert(chosen.value.to_lowercase());
        let mod_refs: Vec<&str> = mods.iter().map(String::as_str).collect();
        let rendered = apply_modifiers(&chosen.value, &mod_refs);
        (chosen.value.to_string(), rendered)
    }

    fn reroll_single_slot(&mut self) {
        self.push_undo();
        let Some(sel) = self.slot_list_state.selected() else {
            return;
        };
        if sel >= self.slots.len() {
            return;
        }
        if self.slots[sel].locked {
            self.status_msg = format!(
                "Slot #{} {{{}}} is locked! Press [l] to unlock.",
                sel + 1,
                self.slots[sel].slot_key
            );
            return;
        }
        let spec = self.build_theme_spec();
        let Ok(weighted) = self.engine.resolve_themes(spec.as_deref(), &mut self.rng) else {
            return;
        };
        let applied = self.engine.apply_themes(
            &weighted,
            &self.extra_excludes,
            self.exclude_artists,
            self.group_only,
        );
        let vocab = &applied.1;
        let prefer_long = self.lengths[self.length_idx] == "max";

        let mut used: HashSet<String> = self
            .slots
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != sel)
            .map(|(_, s)| s.raw_value.to_lowercase())
            .collect();
        used.insert(self.slots[sel].raw_value.to_lowercase());

        let key = self.slots[sel].slot_key.clone();
        let mods = self.slots[sel].modifiers.clone();
        let (raw, rendered) = self.pick_value(&key, &mods, &vocab, &mut used, prefer_long);
        self.slots[sel].raw_value = raw;
        self.slots[sel].rendered_value = rendered.clone();
        self.prompt_text = self.render_from_slots();
        if self.auto_clip {
            self.copy_clipboard(true);
        }
        self.status_msg = format!("Rerolled {{{}}} -> \"{}\"", key, rendered);
    }

    fn open_slot_picker(&mut self) {
        let Some(sel) = self.slot_list_state.selected() else {
            return;
        };
        if sel >= self.slots.len() {
            return;
        }
        let slot_key = self.slots[sel].slot_key.clone();
        let current_raw = self.slots[sel].raw_value.clone();

        let spec = self.build_theme_spec();
        let Ok(weighted) = self.engine.resolve_themes(spec.as_deref(), &mut self.rng) else {
            return;
        };
        let applied = self.engine.apply_themes(
            &weighted,
            &self.extra_excludes,
            self.exclude_artists,
            self.group_only,
        );
        let vocab = &applied.1;

        let Some(entries) = vocab.get(slot_key.as_str()) else {
            return;
        };
        let mut items: Vec<PickerEntry> = entries
            .iter()
            .map(|e| PickerEntry {
                value: e.value.clone(),
                weight: e.weight,
                tags: e.tags.clone(),
            })
            .collect();
        items.sort_by(|a, b| {
            b.weight
                .partial_cmp(&a.weight)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.value.to_lowercase().cmp(&b.value.to_lowercase()))
        });

        let cur_idx = items
            .iter()
            .position(|x| x.value.eq_ignore_ascii_case(&current_raw))
            .unwrap_or(0);

        self.picker_candidates = items.clone();
        self.picker_filtered = items;
        self.picker_query.clear();
        self.picker_list_state.select(Some(cur_idx));
        self.picker_active = true;
        self.status_msg = format!(
            "Browsing {{{}}}: type to filter, [Enter] pick & lock, [Esc] cancel.",
            slot_key
        );
    }

    fn update_picker_filter(&mut self) {
        let q = self.picker_query.trim().to_lowercase();
        if q.is_empty() {
            self.picker_filtered = self.picker_candidates.clone();
        } else {
            self.picker_filtered = self
                .picker_candidates
                .iter()
                .filter(|c| {
                    c.value.to_lowercase().contains(&q)
                        || c.tags.iter().any(|t| t.to_lowercase().contains(&q))
                })
                .cloned()
                .collect();
        }
        if self.picker_filtered.is_empty() {
            self.picker_list_state.select(None);
        } else {
            self.picker_list_state.select(Some(0));
        }
    }

    fn commit_picker(&mut self) {
        if let (Some(slot_sel), Some(pick_sel)) = (
            self.slot_list_state.selected(),
            self.picker_list_state.selected(),
        ) {
            if let (Some(slot), Some(entry)) = (
                self.slots.get_mut(slot_sel),
                self.picker_filtered.get(pick_sel),
            ) {
                let mod_refs: Vec<&str> = slot.modifiers.iter().map(String::as_str).collect();
                let rendered = apply_modifiers(&entry.value, &mod_refs);
                slot.raw_value = entry.value.to_string();
                slot.rendered_value = rendered.clone();
                slot.locked = true;
                let s_key = slot.slot_key.clone();
                self.prompt_text = self.render_from_slots();
                if self.auto_clip {
                    self.copy_clipboard(true);
                }
                self.status_msg = format!("Selected & LOCKED {{{}}} -> \"{}\"", s_key, rendered);
            }
        }
        self.picker_active = false;
    }

    fn save_current_blend(&mut self, raw_name: &str) {
        let clean_name: String = raw_name
            .trim()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect::<String>()
            .trim_matches('_')
            .to_string();

        if clean_name.is_empty() || matches!(clean_name.as_str(), "none" | "random") {
            self.status_msg = "Save cancelled (invalid theme name).".to_string();
            return;
        }

        let p_name = &self.theme_names[self.primary_idx];
        let s_name = &self.theme_names[self.secondary_idx];
        let mut active_pairs: Vec<(String, f64)> = Vec::new();
        if s_name != "none" && !s_name.starts_with("random") && p_name != "none" && !p_name.starts_with("random") {
            active_pairs.push((p_name.clone(), self.primary_ratio));
            active_pairs.push((s_name.clone(), 1.0 - self.primary_ratio));
        } else if p_name != "none" && !p_name.starts_with("random") {
            active_pairs.push((p_name.clone(), 1.0));
        }

        if active_pairs.is_empty() {
            self.status_msg = "Select at least one concrete primary theme before saving.".to_string();
            return;
        }

        let mut mults: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
        let mut ex_set: std::collections::BTreeSet<String> = self.extra_excludes.iter().cloned().collect();

        for (t_name, w) in &active_pairs {
            if let Some(cfg) = self.engine.themes.get(t_name.as_str()) {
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

        let themes_path = std::path::PathBuf::from("themes.json");
        let mut on_disk: serde_json::Map<String, serde_json::Value> = if themes_path.exists() {
            match std::fs::read_to_string(&themes_path).and_then(|s| {
                serde_json::from_str(&s)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
            }) {
                Ok(m) => m,
                Err(e) => {
                    self.status_msg = format!("Failed reading themes.json: {}", e);
                    return;
                }
            }
        } else {
            serde_json::Map::new()
        };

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

        match serde_json::to_string_pretty(&on_disk)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
            .and_then(|txt| std::fs::write(&themes_path, txt + "\n"))
        {
            Ok(_) => {
                if !self.theme_names.iter().any(|t| t == &clean_name) {
                    self.theme_names.push(clean_name.clone());
                    self.theme_names[3..].sort();
                }
                self.status_msg = format!("Saved blend '{}' to themes.json ({} tags).", clean_name, rounded_mults.len());
            }
            Err(e) => {
                self.status_msg = format!("Error saving themes.json: {}", e);
            }
        }
    }

    fn save_favorite(&mut self) {
        let txt_path = format!("{}.txt", self.favorites_base);
        let jsonl_path = format!("{}.jsonl", self.favorites_base);
        let record = serde_json::json!({
            "seed": self.seed,
            "length": self.lengths[self.length_idx],
            "theme": self.active_theme_label,
            "word_count": self.prompt_text.split_whitespace().count(),
            "group_only": self.group_only,
            "exclude_artists": self.exclude_artists,
            "template": self.template,
            "prompt": self.prompt_text,
        });

        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&txt_path) {
            let _ = writeln!(f, "{}", self.prompt_text);
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&jsonl_path) {
            let _ = writeln!(f, "{}", record);
        }
        self.saved_count += 1;
        if self.auto_clip {
            self.copy_clipboard(true);
            self.status_msg = format!(
                "Saved #{} to {} & copied to clipboard!",
                self.saved_count, txt_path
            );
        } else {
            self.status_msg = format!(
                "Saved #{} to {} & {}!",
                self.saved_count, txt_path, jsonl_path
            );
        }
    }

    fn copy_clipboard(&mut self, silent: bool) {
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
                    let _ = stdin.write_all(self.prompt_text.as_bytes());
                }
                if let Ok(st) = child.wait() {
                    if st.success() {
                        if !silent {
                            let wc = self.prompt_text.split_whitespace().count();
                            self.status_msg = format!("Copied ({} words) via {}!", wc, bin);
                        }
                        return;
                    }
                }
            }
        }
        if !silent {
            self.status_msg =
                "No clipboard utility found (pbcopy/wl-copy/xclip/xsel). Press [s] to save."
                    .to_string();
        }
    }

    fn c(&self, color: Color) -> Color {
        if self.use_color {
            color
        } else {
            Color::Reset
        }
    }

    fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        if area.width < 34 || area.height < 12 {
            let p = Paragraph::new("Terminal too small! Resize to >= 34x12.");
            f.render_widget(p, area);
            return;
        }

        let is_landscape = area.width >= 104 && (area.width as f32) > (area.height as f32) * 1.45;
        let layout_label = if is_landscape { "LANDSCAPE" } else { "PORTRAIT" };

        let root = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(8),
                Constraint::Length(2),
            ])
            .split(area);

        // Header
        let header_style = if self.use_color {
            Style::default()
                .bg(Color::Cyan)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        };
        let header = Paragraph::new(format!(
            " PROMPTGEN TUI [{} {}x{}]  |  Saved: {}",
            layout_label, area.width, area.height, self.saved_count
        ))
        .style(header_style);
        f.render_widget(header, root[0]);

        if self.show_help {
            self.draw_help(f, root[1]);
        } else if is_landscape {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
                .split(root[1]);
            let left = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(8), Constraint::Min(6)])
                .split(cols[0]);
            self.draw_controls(f, left[0]);
            self.draw_slots(f, left[1]);
            self.draw_prompt(f, cols[1]);
        } else {
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(6),
                    Constraint::Percentage(52),
                    Constraint::Min(5),
                ])
                .split(root[1]);
            self.draw_controls(f, rows[0]);
            self.draw_prompt(f, rows[1]);
            self.draw_slots(f, rows[2]);
        }

        if self.picker_active {
            self.draw_picker_modal(f, area, is_landscape);
        } else if self.search_active {
            self.draw_search_modal(f, area);
        }

        // Footer
        let hint_text = if self.picker_active {
            "[Up/Down] Move  [Type] Filter  [Enter] Pick & Lock  [Esc] Cancel"
        } else if self.search_active {
            "[Type] Theme Keyword  [Enter] Select  [Esc] Cancel"
        } else if area.width >= 96 {
            "[Space] Roll  [r] Reroll Vocab  [Enter] Browse Slot  [v] Reroll Slot  [l] Lock  [t/T] Theme  [/] Search  [s] Save  [?] Help  [q] Quit"
        } else {
            "[Spc]Roll [r]Vocab [Ent]Pick [v]Slot [l]Lock [t/T]Theme [/]Find [s]Save [?]Help [q]Quit"
        };

        let footer = Paragraph::new(vec![
            Line::from(Span::styled(
                hint_text,
                Style::default().fg(self.c(Color::Yellow)),
            )),
            Line::from(Span::styled(
                format!(" > {}", self.status_msg),
                Style::default()
                    .fg(self.c(Color::Green))
                    .add_modifier(Modifier::BOLD),
            )),
        ]);
        f.render_widget(footer, root[2]);
    }

    fn draw_controls(&self, f: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.c(Color::Cyan)))
            .title(Span::styled(
                " CONFIGURATION ",
                Style::default()
                    .fg(self.c(Color::Cyan))
                    .add_modifier(Modifier::BOLD),
            ));

        let t1 = &self.theme_names[self.primary_idx];
        let t2 = &self.theme_names[self.secondary_idx];
        let ratio = format!(
            "{:.0}/{:.0}",
            self.primary_ratio * 100.0,
            (1.0 - self.primary_ratio) * 100.0
        );
        let len = self.lengths[self.length_idx].to_uppercase();
        let grp = if self.group_only { "ON" } else { "OFF" };
        let art = if self.exclude_artists { "NO-ARTISTS" } else { "ALL" };

        let lines = vec![
            Line::from(vec![
                Span::raw("Primary [t]  : "),
                Span::styled(
                    t1,
                    Style::default()
                        .fg(self.c(Color::Magenta))
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(format!("Secondary [T]: {} ({}) [+/-]", t2, ratio)),
            Line::from(format!("Length [m]   : {}  |  Group [g]: {}", len, grp)),
            Line::from(format!("Artists [a]  : {}", art)),
            Line::from(Span::styled(
                format!("Active Blend : {}", self.active_theme_label),
                Style::default().fg(self.c(Color::Yellow)),
            )),
        ];
        f.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn draw_slots(&mut self, f: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.c(Color::Cyan)))
            .title(Span::styled(
                format!(" SLOTS ({}) [Ent]Browse [v]Reroll [l]Lock ", self.slots.len()),
                Style::default()
                    .fg(self.c(Color::Cyan))
                    .add_modifier(Modifier::BOLD),
            ));

        let items: Vec<ListItem> = self
            .slots
            .iter()
            .map(|s| {
                let lock = if s.locked { "[L]" } else { "   " };
                let st = if s.locked {
                    Style::default()
                        .fg(self.c(Color::Green))
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(Span::styled(
                    format!("{} {}: {}", lock, s.slot_key, s.rendered_value),
                    st,
                ))
            })
            .collect();

        let hl_style = if self.use_color {
            Style::default()
                .bg(Color::Cyan)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        };

        let list = List::new(items).block(block).highlight_style(hl_style);
        f.render_stateful_widget(list, area, &mut self.slot_list_state);
    }

    fn draw_prompt(&self, f: &mut Frame, area: Rect) {
        let wc = self.prompt_text.split_whitespace().count();
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.c(Color::Green)))
            .title(Span::styled(
                format!(" LIVE PROMPT ({} words) ", wc),
                Style::default()
                    .fg(self.c(Color::Green))
                    .add_modifier(Modifier::BOLD),
            ));

        let sel_phrase = self
            .slot_list_state
            .selected()
            .and_then(|i| self.slots.get(i))
            .map(|s| s.rendered_value.as_str())
            .unwrap_or("");

        let prompt_line = if !sel_phrase.is_empty() {
            if let Some(pos) = self.prompt_text.find(sel_phrase) {
                let before = &self.prompt_text[..pos];
                let mid = &self.prompt_text[pos..pos + sel_phrase.len()];
                let after = &self.prompt_text[pos + sel_phrase.len()..];
                let hl = if self.use_color {
                    Style::default()
                        .bg(Color::Cyan)
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                };
                Line::from(vec![
                    Span::styled(before, Style::default().add_modifier(Modifier::BOLD)),
                    Span::styled(mid, hl),
                    Span::styled(after, Style::default().add_modifier(Modifier::BOLD)),
                ])
            } else {
                Line::from(Span::styled(
                    &self.prompt_text,
                    Style::default().add_modifier(Modifier::BOLD),
                ))
            }
        } else {
            Line::from(Span::styled(
                &self.prompt_text,
                Style::default().add_modifier(Modifier::BOLD),
            ))
        };

        let content = vec![
            prompt_line,
            Line::from(""),
            Line::from(Span::styled(
                "TEMPLATE:",
                Style::default()
                    .fg(self.c(Color::Yellow))
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                &self.template,
                Style::default().fg(self.c(Color::Yellow)),
            )),
        ];

        f.render_widget(
            Paragraph::new(content)
                .block(block)
                .wrap(Wrap { trim: false }),
            area,
        );
    }

    fn draw_picker_modal(&mut self, f: &mut Frame, area: Rect, is_landscape: bool) {
        let w = if is_landscape {
            area.width.saturating_sub(8).min(84)
        } else {
            area.width.saturating_sub(4).max(30)
        };
        let h = area.height.saturating_sub(4).min(24).max(10);
        let popup = Rect::new(
            area.x + (area.width.saturating_sub(w)) / 2,
            area.y + (area.height.saturating_sub(h)) / 2,
            w,
            h,
        );
        f.render_widget(Clear, popup);

        let slot_name = self
            .slot_list_state
            .selected()
            .and_then(|i| self.slots.get(i))
            .map(|s| s.slot_key.as_str())
            .unwrap_or("SLOT");

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.c(Color::Magenta)))
            .title(Span::styled(
                format!(
                    " PICK {{{}}} ({}/{}) ",
                    slot_name,
                    self.picker_filtered.len(),
                    self.picker_candidates.len()
                ),
                Style::default()
                    .fg(self.c(Color::Magenta))
                    .add_modifier(Modifier::BOLD),
            ));

        let inner = block.inner(popup);
        f.render_widget(block, popup);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(3)])
            .split(inner);

        f.render_widget(
            Paragraph::new(Span::styled(
                format!("Filter: {}_", self.picker_query),
                Style::default()
                    .fg(self.c(Color::Yellow))
                    .add_modifier(Modifier::BOLD),
            )),
            chunks[0],
        );

        let items: Vec<ListItem> = self
            .picker_filtered
            .iter()
            .map(|e| {
                let tags = if e.tags.is_empty() || w < 48 {
                    String::new()
                } else {
                    format!(" ({})", e.tags.iter().take(4).map(AsRef::as_ref).collect::<Vec<_>>().join(", "))
                };
                ListItem::new(format!("[{:4.2}] {}{}", e.weight, e.value, tags))
            })
            .collect();

        let hl_style = if self.use_color {
            Style::default()
                .bg(Color::Cyan)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        };

        f.render_stateful_widget(
            List::new(items).highlight_style(hl_style),
            chunks[1],
            &mut self.picker_list_state,
        );
    }

    fn draw_search_modal(&self, f: &mut Frame, area: Rect) {
        let w = area.width.saturating_sub(6).min(56);
        let popup = Rect::new(
            area.x + (area.width.saturating_sub(w)) / 2,
            area.y + (area.height.saturating_sub(3)) / 2,
            w,
            3,
        );
        f.render_widget(Clear, popup);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.c(Color::Magenta)))
            .title(" SEARCH PRIMARY THEME ");
        f.render_widget(
            Paragraph::new(format!("Keyword: {}_", self.search_query)).block(block),
            popup,
        );
    }

    fn draw_help(&self, f: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" KEYBOARD SHORTCUTS (Press any key to close) ");
        let lines = vec![
            Line::from("Space / n       : Roll new template & vocabulary (keeps locked slots)"),
            Line::from("r               : Keep current template, reroll all unlocked slots"),
            Line::from("Up / Down / j/k : Navigate vocabulary slots"),
            Line::from("Enter           : Open Slot Value Browser (filter & pick exact value)"),
            Line::from("v               : Randomly reroll ONLY the highlighted slot"),
            Line::from("l / u           : Lock/unlock highlighted slot  |  Unlock all slots"),
            Line::from("t / p           : Next / previous Primary Theme"),
            Line::from("T / P           : Next / previous Secondary Theme (2-theme blend)"),
            Line::from("+ / -           : Adjust Primary vs. Secondary blend ratio (+/- 10%)"),
            Line::from("/               : Search Primary Theme by keyword"),
            Line::from("m / g / a       : Cycle length  |  Toggle --group-only  |  Toggle --exclude-artists"),
            Line::from("s / c           : Save to favorites.txt/.jsonl  |  Copy to clipboard"),
            Line::from("q / Esc         : Quit TUI"),
        ];
        f.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn handle_key(&mut self, code: KeyCode) -> bool {
        if self.show_help {
            self.show_help = false;
            return false;
        }
        if self.picker_active {
            match code {
                KeyCode::Esc => self.picker_active = false,
                KeyCode::Enter => self.commit_picker(),
                KeyCode::Up => {
                    if !self.picker_filtered.is_empty() {
                        let cur = self.picker_list_state.selected().unwrap_or(0);
                        let next = if cur == 0 {
                            self.picker_filtered.len() - 1
                        } else {
                            cur - 1
                        };
                        self.picker_list_state.select(Some(next));
                    }
                }
                KeyCode::Down => {
                    if !self.picker_filtered.is_empty() {
                        let cur = self.picker_list_state.selected().unwrap_or(0);
                        self.picker_list_state
                            .select(Some((cur + 1) % self.picker_filtered.len()));
                    }
                }
                KeyCode::Backspace => {
                    self.picker_query.pop();
                    self.update_picker_filter();
                }
                KeyCode::Char(c) => {
                    self.picker_query.push(c);
                    self.update_picker_filter();
                }
                _ => {}
            }
            return false;
        }
        if self.search_active {
            match code {
                KeyCode::Esc => self.search_active = false,
                KeyCode::Enter => {
                    let q = self.search_query.trim().to_lowercase();
                    if let Some(pos) = self
                        .theme_names
                        .iter()
                        .position(|n| n.to_lowercase().contains(&q))
                    {
                        self.primary_idx = pos;
                        self.roll_all();
                        self.status_msg = format!("Selected theme '{}'.", self.theme_names[pos]);
                    } else {
                        self.status_msg = format!("No theme matching '{}'.", q);
                    }
                    self.search_active = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                }
                KeyCode::Char(c) => {
                    self.search_query.push(c);
                }
                _ => {}
            }
            return false;
        }
        if self.search_secondary_active {
            match code {
                KeyCode::Esc => self.search_secondary_active = false,
                KeyCode::Enter => {
                    let q = self.search_query.trim().to_lowercase();
                    if q.is_empty() || q == "none" {
                        self.secondary_idx = 0;
                        self.roll_all();
                        self.status_msg = "Cleared secondary theme.".to_string();
                    } else if let Some(pos) = self
                        .theme_names
                        .iter()
                        .position(|n| n.to_lowercase().contains(&q))
                    {
                        self.secondary_idx = pos;
                        self.roll_all();
                        self.status_msg = format!("Selected secondary theme '{}'.", self.theme_names[pos]);
                    } else {
                        self.status_msg = format!("No secondary theme matching '{}'.", q);
                    }
                    self.search_secondary_active = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                }
                KeyCode::Char(c) => {
                    self.search_query.push(c);
                }
                _ => {}
            }
            return false;
        }
        if self.save_blend_active {
            match code {
                KeyCode::Esc => {
                    self.save_blend_active = false;
                    self.status_msg = "Save blend cancelled.".to_string();
                }
                KeyCode::Enter => {
                    let chosen = self.search_query.clone();
                    self.save_current_blend(&chosen);
                    self.save_blend_active = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                }
                KeyCode::Char(c) => {
                    self.search_query.push(c);
                }
                _ => {}
            }
            return false;
        }

        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return true,
            KeyCode::Char('?') | KeyCode::Char('h') | KeyCode::Char('H') => self.show_help = true,
            KeyCode::Char(' ') | KeyCode::Char('n') | KeyCode::Char('N') => self.roll_all(),
            KeyCode::Char('z') | KeyCode::Char('Z') => self.undo_step(),
            KeyCode::Char('y') | KeyCode::Char('Y') => self.redo_step(),
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.reroll_unlocked();
                self.status_msg = "Rerolled unlocked slots.".to_string();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if !self.slots.is_empty() {
                    let cur = self.slot_list_state.selected().unwrap_or(0);
                    let next = if cur == 0 { self.slots.len() - 1 } else { cur - 1 };
                    self.slot_list_state.select(Some(next));
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if !self.slots.is_empty() {
                    let cur = self.slot_list_state.selected().unwrap_or(0);
                    self.slot_list_state
                        .select(Some((cur + 1) % self.slots.len()));
                }
            }
            KeyCode::Enter => self.open_slot_picker(),
            KeyCode::Char('v') | KeyCode::Char('V') => self.reroll_single_slot(),
            KeyCode::Char('l') | KeyCode::Char('L') => {
                if let Some(sel) = self.slot_list_state.selected() {
                    if let Some(s) = self.slots.get_mut(sel) {
                        s.locked = !s.locked;
                        self.status_msg = format!(
                            "{} {{{}}}",
                            if s.locked { "LOCKED" } else { "UNLOCKED" },
                            s.slot_key
                        );
                    }
                }
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                for s in &mut self.slots {
                    s.locked = false;
                }
                self.status_msg = "Unlocked all slots.".to_string();
            }
            KeyCode::Char('t') => {
                self.primary_idx = (self.primary_idx + 1) % self.theme_names.len();
                self.roll_all();
            }
            KeyCode::Char('p') => {
                self.primary_idx = if self.primary_idx == 0 {
                    self.theme_names.len() - 1
                } else {
                    self.primary_idx - 1
                };
                self.roll_all();
            }
            KeyCode::Char('T') => {
                self.secondary_idx = (self.secondary_idx + 1) % self.theme_names.len();
                self.roll_all();
            }
            KeyCode::Char('P') => {
                self.secondary_idx = if self.secondary_idx == 0 {
                    self.theme_names.len() - 1
                } else {
                    self.secondary_idx - 1
                };
                self.roll_all();
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.primary_ratio = (self.primary_ratio + 0.10).min(0.95);
                self.reroll_unlocked();
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                self.primary_ratio = (self.primary_ratio - 0.10).max(0.05);
                self.reroll_unlocked();
            }
            KeyCode::Char('/') => {
                self.search_active = true;
                self.search_query.clear();
            }
            KeyCode::Char('\\') => {
                self.search_secondary_active = true;
                self.search_query.clear();
            }
            KeyCode::Char('W') => {
                let p = &self.theme_names[self.primary_idx];
                let s = &self.theme_names[self.secondary_idx];
                self.search_query = if s != "none" {
                    format!("{}_{}_blend", p, s)
                } else {
                    format!("{}_custom", p)
                };
                self.save_blend_active = true;
            }
            KeyCode::Char('m') | KeyCode::Char('M') => {
                self.length_idx = (self.length_idx + 1) % self.lengths.len();
                self.roll_all();
            }
            KeyCode::Char('g') | KeyCode::Char('G') => {
                self.group_only = !self.group_only;
                self.roll_all();
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                self.exclude_artists = !self.exclude_artists;
                self.roll_all();
            }
            KeyCode::Char('s') | KeyCode::Char('S') => self.save_favorite(),
            KeyCode::Char('c') | KeyCode::Char('C') => self.copy_clipboard(false),
            _ => {}
        }
        false
    }
}

pub fn run_tui(engine: &PromptEngine, cfg: TuiLaunchConfig) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = TuiApp::new(engine, cfg);
    let res = loop {
        terminal.draw(|f| app.draw(f))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press && app.handle_key(key.code) {
                break Ok(());
            }
        }
    };

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    res
}
