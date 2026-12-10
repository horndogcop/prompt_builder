pub mod engine;
pub mod model;

#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn list_wasm_themes() -> Result<String, JsValue> {
    use engine::PromptEngine;

    let eng = PromptEngine::load(None, None, None, 0.55)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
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

    let eng = PromptEngine::load(None, None, None, 0.55)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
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
