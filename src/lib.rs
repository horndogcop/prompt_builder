pub mod engine;
pub mod model;

#[cfg(feature = "wasm")]
use std::sync::OnceLock;
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg(feature = "wasm")]
static WASM_ENGINE: OnceLock<engine::PromptEngine> = OnceLock::new();

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn init_wasm_dataset(decompressed_bincode: &[u8]) -> Result<(), JsValue> {
    if WASM_ENGINE.get().is_some() {
        return Ok(());
    }
    let eng = engine::PromptEngine::from_bincode_bytes(decompressed_bincode, 0.55)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let _ = WASM_ENGINE.set(eng);
    Ok(())
}

#[cfg(feature = "wasm")]
fn get_wasm_engine() -> Result<&'static engine::PromptEngine, JsValue> {
    WASM_ENGINE
        .get()
        .ok_or_else(|| JsValue::from_str("Wasm dataset not initialized; call init_wasm_dataset() first"))
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn list_wasm_themes() -> Result<String, JsValue> {
    let eng = get_wasm_engine()?;
    let mut names: Vec<&str> = eng.themes.keys().map(|k| &**k).collect();
    names.sort_unstable();
    serde_json::to_string(&names).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn generate_wasm_prompt(
    theme: &str,
    length: &str,
    seed: u64,
    group_only: bool,
    exclude_artists: bool,
    exclude_tags_csv: &str,
) -> Result<String, JsValue> {
    use engine::PromptEngine;
    use rand::prelude::*;
    use std::collections::HashSet;

    let eng = get_wasm_engine()?;
    let mut rng = StdRng::seed_from_u64(seed);
    let theme_opt = if theme.trim().is_empty() || theme == "random" {
        None
    } else {
        Some(theme)
    };
    let excludes: HashSet<String> = exclude_tags_csv
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let out = eng
        .generate(
            length,
            theme_opt,
            None,
            &excludes,
            exclude_artists,
            group_only,
            4,
            seed,
            &mut rng,
        )
        .map_err(|e| JsValue::from_str(&e.to_string()))?;

    serde_json::to_string(&out).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn inspect_wasm_theme(theme: &str) -> Result<String, JsValue> {
    let eng = get_wasm_engine()?;
    let query = theme.trim().to_ascii_lowercase();
    let key = if eng.themes.contains_key(query.as_str()) {
        query
    } else {
        let mut keys: Vec<&str> = eng.themes.keys().map(AsRef::as_ref).collect();
        keys.sort_unstable();
        keys.into_iter()
            .find(|k| k.to_ascii_lowercase().contains(&query))
            .map(|s| s.to_string())
            .ok_or_else(|| JsValue::from_str(&format!("No theme matching '{}'", theme)))?
    };

    let cfg = &eng.themes[key.as_str()];
    let mut mults: Vec<(&str, f64)> = cfg
        .tag_multipliers
        .iter()
        .map(|(k, v)| (k.as_ref(), *v))
        .collect();
    mults.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut excludes: Vec<&str> = cfg.exclude_tags.iter().map(AsRef::as_ref).collect();
    excludes.sort_unstable();

    let payload = serde_json::json!({
        "theme": key,
        "tag_multipliers": mults,
        "exclude_tags": excludes,
        "rule_overrides_count": cfg.rule_overrides.len(),
    });
    serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn similar_wasm_themes(theme: &str, top: usize, contrast: bool) -> Result<String, JsValue> {
    let eng = get_wasm_engine()?;
    let query = theme.trim().to_ascii_lowercase();
    let ref_key = if eng.themes.contains_key(query.as_str()) {
        query
    } else {
        let mut keys: Vec<&str> = eng.themes.keys().map(AsRef::as_ref).collect();
        keys.sort_unstable();
        keys.into_iter()
            .find(|k| k.to_ascii_lowercase().contains(&query))
            .map(|s| s.to_string())
            .ok_or_else(|| JsValue::from_str(&format!("No theme matching '{}'", theme)))?
    };

    let ref_cfg = &eng.themes[ref_key.as_str()];
    let ref_norm: f64 = ref_cfg
        .tag_multipliers
        .values()
        .map(|v| v * v)
        .sum::<f64>()
        .sqrt();

    let mut scored: Vec<(&str, f64)> = Vec::with_capacity(eng.themes.len());
    for (k, cfg) in &eng.themes {
        if k.as_ref() == ref_key {
            continue;
        }
        let other_norm: f64 = cfg
            .tag_multipliers
            .values()
            .map(|v| v * v)
            .sum::<f64>()
            .sqrt();
        let sim = if ref_norm == 0.0 || other_norm == 0.0 {
            0.0
        } else {
            let mut dot = 0.0;
            for (tag, w1) in &ref_cfg.tag_multipliers {
                if let Some(w2) = cfg.tag_multipliers.get(tag) {
                    dot += w1 * w2;
                }
            }
            dot / (ref_norm * other_norm)
        };
        scored.push((k.as_ref(), sim));
    }

    if contrast {
        scored.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(b.0))
        });
    } else {
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(b.0))
        });
    }

    let results: Vec<serde_json::Value> = scored
        .into_iter()
        .take(top.max(1))
        .map(|(k, sim)| serde_json::json!({ "theme": k, "similarity": (sim * 1000.0).round() / 1000.0 }))
        .collect();

    let payload = serde_json::json!({
        "reference": ref_key,
        "contrast": contrast,
        "matches": results,
    });
    serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn generate_wasm_sequence(
    theme: &str,
    frames: usize,
    seed: u64,
    group_only: bool,
    exclude_artists: bool,
    exclude_tags_csv: &str,
) -> Result<String, JsValue> {
    use engine::{apply_modifiers, PromptEngine};
    use rand::prelude::*;
    use std::collections::{HashMap, HashSet};

    let eng = get_wasm_engine()?;
    let total_frames = frames.clamp(1, 12);
    let mut seq_rng = StdRng::seed_from_u64(seed);
    let theme_opt = if theme.trim().is_empty() || theme == "random" {
        None
    } else {
        Some(theme)
    };
    let excludes: HashSet<String> = exclude_tags_csv
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let weighted = eng
        .resolve_themes(theme_opt, &mut seq_rng)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let applied = eng.apply_themes(&weighted, &excludes, exclude_artists, group_only);

    let anchor_slots = [
        "CAST_AND_ARCHETYPE",
        "SUBJECT",
        "SETTING",
        "ARCHITECTURAL_INTERIOR",
        "REGIONAL_ARCHITECTURE",
        "LIGHTING_SIGNATURE",
        "TIME_OF_DAY",
    ];
    let mut pinned: HashMap<String, String> = HashMap::new();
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

    let resolved_spec: String = weighted
        .iter()
        .map(|(n, w)| format!("{}:{}", n, w))
        .collect::<Vec<_>>()
        .join("+");
    let mut out_frames: Vec<serde_json::Value> = Vec::with_capacity(total_frames);
    for frame_idx in 0..total_frames {
        let frame_seed = seed.wrapping_add((frame_idx as u64) * 7919);
        let mut frame_rng = StdRng::seed_from_u64(frame_seed);
        let base = eng
            .generate(
                "long",
                Some(&resolved_spec),
                None,
                &excludes,
                exclude_artists,
                group_only,
                4,
                frame_seed,
                &mut frame_rng,
            )
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let raw_tpl = base.template;
        let spans = eng.parse_slot_spans(&raw_tpl);
        let mut rendered = String::with_capacity(raw_tpl.len() + 64);
        let mut last = 0;
        for (start, end, slot_key, mods) in spans {
            rendered.push_str(&raw_tpl[last..start]);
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
            rendered.push_str(&apply_modifiers(&val_str, &mod_refs));
            last = end;
        }
        rendered.push_str(&raw_tpl[last..]);
        let clean = eng.clean_prose(&rendered);
        let wc = clean.split_whitespace().count();
        out_frames.push(serde_json::json!({
            "frame": frame_idx + 1,
            "word_count": wc,
            "prompt": clean,
        }));
    }

    let payload = serde_json::json!({
        "seed": seed,
        "themes": weighted,
        "frames": out_frames,
    });
    serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}
