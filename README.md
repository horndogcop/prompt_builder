# Grammar-Based Image Prompt Builder & Responsive TUI

A dual **Rust** (single compiled binary with compile-time compressed binary configs and `rayon` multi-threading) and **zero-dependency Python** engine for generating richly structured, era-accurate natural-language image prompts from recursive context-free grammars, tagged vocabulary pools, and weighted theme blends.

## Dataset & Architecture Scale

| Component | Scale & Details |
| :--- | :--- |
| `grammar.json` | **293 grammar rules** across 4 length tiers (`short`, `medium`, `long`, `max`), 4-layer nested depth planes (`NESTED_*` -> `SUBSCENE_*` -> `DEPTH_*_PLANE` -> `NESTED_PANORAMA_STORY`), and bounded recursion (`--max-depth`). |
| `vocab.json` | **20,624+ weighted entries** organized across **176 domain-specific slots**, including **8 thematic color categories** (`COLOR_WARM_EARTH`, `COLOR_COOL_AQUATIC`, `COLOR_BOTANICAL_ORGANIC`, `COLOR_PASTEL_DREAM`, `COLOR_NEON_SYNTH`, `COLOR_METALLIC_GEM`, `COLOR_GOTHIC_NOIR`, `COLOR_HISTORIC_PIGMENT`). |
| `themes.json` | **7,312 curated themes** across historical eras, aesthetics, mediums, lighting conditions, and biomes with `tag_multipliers`, `exclude_tags`, and `rule_overrides`. |
| `Cargo.toml`, `build.rs`, `src/*.rs` | Compiled Rust binary (`promptgen`) combining `generate`, `tui`, `lint`, `audit`, and `merge`. At compile time, `build.rs` serializes the dataset into `bincode` + `zstd` for standalone <1 ms in-memory startup, backed by `Arc<str>` pointer cloning and `rayon` parallel generation. |
| `prompt_builder.py`, `tui_playground.py` | Zero-dependency Python CLI generator and responsive landscape/portrait `curses` TUI. |
| `lint_config.py`, `audit_coverage.py`, `merge_json.py` | Static validator (with inductive recursive base-case checks), 9-point coverage auditor, and safe JSON patch merger. |

---

## 1. Quick Start: Rust Binary (`promptgen`)

### Build & Global Install

```bash
# Build standard release binary at ./target/release/promptgen
make rust-build

# Build with Arc<str> reference-counted strings (eliminates string heap allocations during theme blending)
make rust-build-arc

# Run the Rust unit & dataset lint test suite
make rust-test

# Install globally on your PATH (runs from any folder using the baked-in compressed dataset)
make rust-install-arc
```

### Config Resolution & `--embedded` Mode

`promptgen` resolves data sources in this order:
1. **Explicit CLI overrides** (`--grammar <PATH>`, `--vocab <PATH>`, `--themes <PATH>`) always take highest priority.
2. **Local JSON files** (`./grammar.json`, `./vocab.json`, `./themes.json`) are detected automatically when present in your current directory.
3. **Built-in compressed bundle** (`bincode` + `zstd`) decompresses directly in memory (<1 ms, zero disk extraction) whenever you run outside a project folder or pass `--embedded`.

### Rust Subcommands (`generate`, `tui`, `lint`, `audit`, `merge`)

```bash
# 1. Generate a weighted 70/30 theme blend with ANSI colors and clipboard copy
promptgen generate --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip

# 2. Force the built-in compressed bundle with custom recursion depth
promptgen --embedded generate --theme random:2 --length max --max-depth 4

# 3. Parallel multi-core batch generation (50,000 prompts) with word-count bounds and stats
promptgen --embedded generate --theme random:2 --length long --min-words 65 --max-words 110 --count 50000 --output batch_50k.jsonl --stats

# 4. Launch the responsive landscape/portrait ratatui TUI
promptgen tui --theme cyberpunk --secondary-theme feudal_japan --ratio 0.75 --length max --clip

# 5. Validate configs & run 9-point coverage audit
promptgen lint --strict
promptgen audit

# 6. Safely deep-merge a JSON patch with dry-run or .bak backup
promptgen merge vocab.json new_vocab_patch.json --dry-run
promptgen merge themes.json new_themes_patch.json --backup
```

---

## 2. Shared Generator Flags (`promptgen generate` & `prompt_builder.py`)

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--length {short,medium,long,max}` | `medium` | Selects start rule (`<PROMPT_SHORT>`, `<PROMPT_MEDIUM>`, `<PROMPT_LONG>`, or `<PROMPT_MAX>`). `max` also boosts longer multi-word phrases. |
| `--theme SPEC` | `None` | Theme name, `random`, `random:N`, or `+`-separated weighted blends (`a:0.7+b:0.3`, `noir_detective+random:0.25`). |
| `--max-depth INT` | `4` | Maximum bounded recursion depth before self-referencing grammar rules snap to base cases. |
| `--list-themes` | `False` | Lists all available themes in `themes.json` and exits. |
| `--group-only` | `False` | Restricts top-level generation to multi-person, crowd, or ensemble templates. |
| `--exclude TAGS` | `None` | Comma-separated tags to ban globally (e.g., `--exclude scifi,horror,neon`). |
| `--exclude-artists` | `False` | Strips grammar templates referencing artist or director slots (`*_ARTIST`, `*_DIRECTOR_STYLE`). |
| `--tag-balance FLOAT` | `0.55` | Inverse-document-frequency (IDF) rarity scaling (`0.0` = off, `1.0` = strong) to prevent ubiquitous tags from crowding out niche ones. |
| `--min-words INT` | `None` | Minimum word count filter; regenerates until met. |
| `--max-words INT` | `None` | Maximum word count filter; regenerates until met. |
| `--count INT` | `1` | Number of prompts to generate (parallelized across all CPU cores in Rust). |
| `--seed INT` | Random | Fixed integer seed for reproducible output. |
| `--template STR` | `None` | Locks a raw template string and rerolls only its `{VOCAB_SLOTS}`. |
| `--output PATH` | `None` | Exports results to `.txt`, `.jsonl`, or `.json` (auto-suppresses stdout when `count > 10`). |
| `--stats` | `False` | Prints batch summary statistics (uniqueness, word-count distribution, top themes, tags, and slots). |
| `--color {auto,on,off}` | `auto` | Controls ANSI terminal color output across prompts, slot highlights, and `--stats` (respects `NO_COLOR`). |
| `--clip` | `False` | Copies generated prompt(s) to the system clipboard (`pbcopy`, `wl-copy`, `xclip`, or `xsel`). |
| `--quiet` | `False` | Suppresses printing individual prompts to stdout. |

---

## 3. Interactive TUI Shortcuts (`promptgen tui` & `tui_playground.py`)

Both TUIs automatically adapt between **side-by-side landscape** and **stacked portrait** terminal layouts:

| Key | Action |
| :--- | :--- |
| `Space` / `n` | Roll a brand-new template and populate all unlocked slots. |
| `r` | Keep the current sentence structure and reroll all unlocked slots. |
| `Up` / `Down` or `j` / `k` | Navigate through filled vocabulary slots (highlights active phrase in live preview). |
| `Enter` | Open the **Inline Slot Value Browser** (type to filter values/tags, `Enter` to pick & auto-lock, `Esc` to cancel). |
| `v` | Randomly reroll **only** the currently highlighted slot. |
| `l` / `u` | Lock or unlock the highlighted slot (`[L]`) / Unlock all slots. |
| `t` / `p` | Cycle next / previous Primary Theme. |
| `T` / `P` | Cycle next / previous Secondary Theme (for live 2-theme blending). |
| `+` / `-` | Adjust Primary vs. Secondary theme blend ratio in 10% increments. |
| `/` | Filter and jump to a Primary Theme by keyword. |
| `m` | Cycle length tier (`SHORT` -> `MEDIUM` -> `LONG` -> `MAX`). |
| `g` / `a` | Toggle `--group-only` ensemble mode / Toggle `--exclude-artists` mode. |
| `s` / `c` | Save prompt + metadata to `<favorites>.jsonl` & `<favorites>.txt` / Copy to clipboard. |
| `?` / `h` | Toggle the in-app keyboard shortcut overlay. |
| `q` / `Esc` | Quit the TUI. |
