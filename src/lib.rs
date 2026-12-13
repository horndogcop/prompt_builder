pub mod engine;
pub mod model;

#[cfg(feature = "wasm")]
use std::sync::{OnceLock, RwLock};
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg(feature = "wasm")]
static WASM_ENGINE: OnceLock<RwLock<engine::PromptEngine>> = OnceLock::new();

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn init_wasm_dataset(decompressed_bincode: &[u8]) -> Result<(), JsValue> {
    let eng = engine::PromptEngine::from_bincode_bytes(decompressed_bincode, 0.55)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    if let Some(lock) = WASM_ENGINE.get() {
        let mut guard = lock
            .write()
            .map_err(|_| JsValue::from_str("Wasm engine RwLock poisoned"))?;
        *guard = eng;
    } else {
        let _ = WASM_ENGINE.set(RwLock::new(eng));
    }
    Ok(())
}

#[cfg(feature = "wasm")]
fn with_wasm_engine<F, R>(f: F) -> Result<R, JsValue>
where
    F: FnOnce(&engine::PromptEngine) -> Result<R, JsValue>,
{
    let lock = WASM_ENGINE
        .get()
        .ok_or_else(|| JsValue::from_str("Wasm dataset not initialized; call init_wasm_dataset() first"))?;
    let guard = lock
        .read()
        .map_err(|_| JsValue::from_str("Wasm engine RwLock poisoned"))?;
    f(&guard)
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn list_wasm_themes() -> Result<String, JsValue> {
    with_wasm_engine(|eng| {
        let mut names: Vec<&str> = eng.themes.keys().map(|k| &**k).collect();
        names.sort_unstable();
        serde_json::to_string(&names).map_err(|e| JsValue::from_str(&e.to_string()))
    })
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
    use rand::prelude::*;
    use std::collections::HashSet;

    with_wasm_engine(|eng| {
        let mut rng = StdRng::seed_from_u64(seed);
        let excludes: HashSet<String> = exclude_tags_csv
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let theme_opt = if theme.trim().is_empty() || theme.trim().eq_ignore_ascii_case("none") {
            None
        } else {
            Some(theme.trim())
        };
        let out = eng
            .generate(
                length,
                theme_opt,
                None,
                &excludes,
                exclude_artists,
                group_only,
                2,
                seed,
                &mut rng,
            )
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        serde_json::to_string(&out).map_err(|e| JsValue::from_str(&e.to_string()))
    })
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn inspect_wasm_theme(theme: &str) -> Result<String, JsValue> {
    with_wasm_engine(|eng| {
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
        let cfg = eng
            .themes
            .get(key.as_str())
            .ok_or_else(|| JsValue::from_str("Theme lookup failed"))?;
        let mut mults: Vec<(&str, f64)> = cfg
            .tag_multipliers
            .iter()
            .map(|(k, &v)| (k.as_ref(), v))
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
    })
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn similar_wasm_themes(theme: &str, top: usize, contrast: bool) -> Result<String, JsValue> {
    with_wasm_engine(|eng| {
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
        let ref_cfg = eng.themes.get(ref_key.as_str()).unwrap();
        let mut ref_vec: std::collections::HashMap<&str, f64> = std::collections::HashMap::new();
        for (t, &m) in &ref_cfg.tag_multipliers {
            ref_vec.insert(t.as_ref(), m - 1.0);
        }
        for t in &ref_cfg.exclude_tags {
            ref_vec.insert(t.as_ref(), -2.0);
        }
        let norm_a: f64 = ref_vec.values().map(|v| v * v).sum::<f64>().sqrt();

        let mut scored: Vec<(&str, f64)> = Vec::with_capacity(eng.themes.len());
        for (k, cfg) in &eng.themes {
            if k.as_ref() == ref_key {
                continue;
            }
            let mut dot = 0.0;
            let mut sq_b = 0.0;
            for (t, &m) in &cfg.tag_multipliers {
                let vb = m - 1.0;
                sq_b += vb * vb;
                if let Some(&va) = ref_vec.get(t.as_ref()) {
                    dot += va * vb;
                }
            }
            for t in &cfg.exclude_tags {
                let vb = -2.0;
                sq_b += vb * vb;
                if let Some(&va) = ref_vec.get(t.as_ref()) {
                    dot += va * vb;
                }
            }
            let denom = norm_a * sq_b.sqrt();
            let sim = if denom > 0.0 { dot / denom } else { 0.0 };
            scored.push((k.as_ref(), sim));
        }

        if contrast {
            scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        } else {
            scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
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
    })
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
    use engine::apply_modifiers;
    use rand::prelude::*;
    use std::collections::{HashMap, HashSet};

    with_wasm_engine(|eng| {
        let total_frames = frames.clamp(1, 12);
        let mut seq_rng = StdRng::seed_from_u64(seed);
        let excludes: HashSet<String> = exclude_tags_csv
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let theme_opt = if theme.trim().is_empty() || theme.trim().eq_ignore_ascii_case("none") {
            None
        } else {
            Some(theme.trim())
        };

        let weighted = eng
            .resolve_themes(theme_opt, &mut seq_rng)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let applied = eng.apply_themes(&weighted, &excludes, exclude_artists, group_only);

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

        let mut out_frames = Vec::with_capacity(total_frames);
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
                    2,
                    frame_seed,
                    &mut frame_rng,
                )
                .map_err(|e| JsValue::from_str(&e.to_string()))?;

            let mut frame_tpl = base.template.clone();
            for (slot_key, pinned_val) in &pinned {
                let pat = format!(r"\{{{}(\.[a-z]+)*\}}", regex::escape(slot_key));
                if let Ok(re) = regex::Regex::new(&pat) {
                    frame_tpl = re
                        .replace_all(&frame_tpl, |caps: &regex::Captures| {
                            let mods: Vec<&str> = caps
                                .get(1)
                                .map(|m| m.as_str().split('.').filter(|s| !s.is_empty()).collect())
                                .unwrap_or_default();
                            apply_modifiers(pinned_val, &mods)
                        })
                        .to_string();
                }
            }

            let filled = eng
                .fill_template(&frame_tpl, &applied.1, true, &mut frame_rng)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let shot = shot_progression[frame_idx % shot_progression.len()];
            let prompt_text = format!("Frame {} ({}): {}", frame_idx + 1, shot, filled.0);
            let word_count = prompt_text.split_whitespace().count();

            out_frames.push(serde_json::json!({
                "frame": frame_idx + 1,
                "shot": shot,
                "seed": frame_seed,
                "prompt": prompt_text,
                "word_count": word_count,
            }));
        }

        let payload = serde_json::json!({
            "theme": weighted.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(" + "),
            "seed": seed,
            "frames": out_frames,
        });
        serde_json::to_string(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
    })
}
