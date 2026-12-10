pub mod engine;
pub mod model;

#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn generate_wasm_prompt(theme: &str, length: &str, seed: u64) -> Result<String, JsValue> {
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
    let out = eng
        .generate(length, theme_opt, None, &HashSet::new(), false, false, 4, seed, &mut rng)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(out.prompt)
}
