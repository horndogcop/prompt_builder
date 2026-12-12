use std::env;
use std::fs;
use std::path::Path;

#[path = "src/model.rs"]
mod model;

use model::{GrammarMap, ThemeMap, VocabMap};

fn main() {
    println!("cargo:rerun-if-env-changed=PROMPTGEN_CODENAME");
    let codename = std::env::var("PROMPTGEN_CODENAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            std::fs::read_to_string("Cargo.toml")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|l| l.trim_start().starts_with("codename"))
                        .and_then(|l| l.split('=').nth(1))
                        .map(|v| v.trim().trim_matches('"').to_string())
                })
                .unwrap_or_else(|| "Alchemist's Omnibus".to_string())
        });
    println!("cargo:rustc-env=PROMPTGEN_CODENAME={}", codename);

    println!("cargo:rerun-if-changed=grammar.json");
    println!("cargo:rerun-if-changed=vocab.json");
    println!("cargo:rerun-if-changed=themes.json");
    println!("cargo:rerun-if-changed=src/model.rs");

    let grammar_raw = fs::read_to_string("grammar.json").expect("Failed to read grammar.json");
    let vocab_raw = fs::read_to_string("vocab.json").expect("Failed to read vocab.json");
    let themes_raw = fs::read_to_string("themes.json").expect("Failed to read themes.json");

    let grammar: GrammarMap =
        serde_json::from_str(&grammar_raw).expect("Invalid JSON in grammar.json");
    let vocab: VocabMap =
        serde_json::from_str(&vocab_raw).expect("Invalid JSON in vocab.json");
    let themes: ThemeMap =
        serde_json::from_str(&themes_raw).expect("Invalid JSON in themes.json");

    let packed_bytes =
        bincode::serialize(&(grammar, vocab, themes)).expect("Failed to bincode-serialize data");
    let compressed =
        zstd::encode_all(&packed_bytes[..], 19).expect("Failed to zstd-compress packed data");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR not set");
    let dest = Path::new(&out_dir).join("embedded_data.bin.zst");
    fs::write(&dest, &compressed).expect("Failed to write embedded_data.bin.zst");
}
