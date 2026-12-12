# PromptGen

> This code was **100% vibeslopped** by Gemini.

**A fast, creative image prompt builder and interactive terminal playground.**

PromptGen generates detailed, natural-language prompts for AI image models (Midjourney, Flux, Stable Diffusion, DALL-E) by combining recursive sentence grammars, **24,431+ descriptive phrases** across **355+ categories**, and **10,072+ curated themes**.

* **Interactive Playground (`promptgen tui`):** Live terminal workspace to roll prompts, lock favorite phrases, browse alternatives, and blend two themes with a ratio slider.
* **Multi-Core CLI (`promptgen generate`):** Generate single prompts to your clipboard or export tens of thousands of unique prompts in seconds.
* **Zero-Config Standalone Binary:** All grammars, vocabulary pools, and 10,072+ themes are compressed directly inside the `promptgen` executable.
* **WebAssembly Browser Playground:** Run PromptGen directly in your browser with Featured Presets, Surprise Mashups, Storyboard sequences, Theme Inspector, URL hash sharing, and `.txt`/`.jsonl` batch export.

---

## Quick Start

### 1. Install a Pre-Built Package

Download the package for your platform from [**GitHub Releases**](../../releases):

| Platform | Install Command |
| :--- | :--- |
| **Android (Termux)** | `pkg install ./promptgen_*_termux_aarch64.deb` |
| **Debian / Ubuntu** | `sudo apt install ./promptgen_*_amd64.deb` |
| **Fedora / RHEL** | `sudo dnf install ./promptgen-*-1.x86_64.rpm` |
| **macOS / Windows** | Extract the `.tar.gz` or `.zip` archive and place `promptgen` on your `PATH`. |

### 2. Build From Source

```bash
# Install the standalone Rust binary globally
make rust-install-arc

# Or build a Termux .deb package (includes man page & shell completions)
make termux-pkg
```

### 3. Run With Python (No Compilation Needed)

```bash
python3 prompt_builder.py --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip
python3 tui_playground.py
```

---

## Usage Examples

```bash
# Generate a weighted 70/30 theme blend and copy to clipboard
promptgen generate --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip

# Launch the interactive terminal playground
promptgen tui --theme cyberpunk --secondary-theme feudal_japan --ratio 0.75 --length max

# Mash up two random themes at maximum detail
promptgen generate --theme random:2 --length max --color on

# Search, inspect, or find similar/contrasting themes
promptgen generate --list-themes | grep -i "witch"
promptgen inspect cyberpunk
promptgen similar cyberpunk --contrast

# Generate a 4-frame connected storyboard sequence or today's Daily Prompt
promptgen generate --theme alchemical_observatory_impasto_oil_tableau --sequence 4 --color on
promptgen generate --daily --length long --color on

# Save a weighted theme blend into themes.json as a reusable custom theme
promptgen generate --theme "cyberpunk:0.65+feudal_japan:0.35" --save-theme neon_shogunate

# Constrain prompt length to a specific word-count window
promptgen generate --theme random --length long --min-words 60 --max-words 95

# Export 5,000 unique prompts to JSONL with summary statistics
promptgen generate --theme random:2 --length long --count 5000 --output prompts.jsonl --stats
```

---

## Themes & Visual Modes

PromptGen includes **10,072+ themes** that can be used solo or blended together with custom weights (e.g. `--theme "pastoral:0.6+steampunk:0.4"`).

### Book Covers & Iconic Illustrators
Includes **22 physical book formats** (1940s pulp magazines, creased 1970s paperbacks, gold-stamped Victorian hardcovers, manga volumes) and **34 genres**, paired with **46 illustrators**:

* **Pulp Sci-Fi & Fantasy:** `pulp_sff_paperback_cover`, `sword_and_sorcery_80s_paperback`, `hard_scifi_starship_edition`
* **Cozy & Whimsical Books:** `cozy_village_mystery_cover`, `vintage_childrens_storybook_cover`, `solarpunk_utopia_novel_cover` *(Quentin Blake, Beatrix Potter, Maurice Sendak, Tove Jansson, Arthur Rackham)*
* **Horror & Dark Fantasy:** `gothic_horror_novel_jacket`, `cosmic_horror_weird_tales_cover`, `witch_almanac_grimoire_cover` *(Zdzisław Beksiński, H.R. Giger, Junji Ito, Edward Gorey, Gustave Doré)*
* **Anime, Manga & Pinup Glamour:** `classic_anime_artbook_plate`, `retro_pinup_magazine_cover` *(Hayao Miyazaki, Makoto Shinkai, Yoshitaka Amano, Alphonse Mucha, Gil Elvgren, Frank Frazetta)*

### Special Visual Modes
* **Architectural Cutaways:** Multi-story cross-sections, isometric dollhouses, and technical blueprints (`architectural_cutaway_blueprint`, `isometric_dollhouse_cutaway`, `steampunk_clockwork_tower_cutaway`, `cyberpunk_megablock_cross_section`).
* **Artifact Inspection:** Macro tabletop studies of relics, watches, and manuscripts under magnifying loupes (`museum_artifact_inspection`, `alchemist_workbench_study`, `cyberpunk_relic_forensics`, `antiquarian_manuscript_closeup`).
* **Sacred Icons & Manuscripts:** Byzantine gold-leaf panels, isolated museum plates, and medieval vellum codex spreads (`sacred_icon_gold_leaf`, `isolated_museum_object_plate`, `illuminated_manuscript_folio`).
* **Surrealism & Impossible Nonsense:** Dreamlike oil paintings, Penrose staircases, Klein-bottle teapots, contradictory physics, and chaotic maximalist scenes (`surrealist_dream_canvas`, `impossible_paradox_nonsense`, `maximalist_chaotic_bedlam`).
* **2,290+ Named Characters & Historical Eras:** Iconic figures from children's stories, 1990s cartoons/books, classic literature, comics & pop culture, global mythologies, and historical politics spanning 25 centuries (5th c. BCE – 21st c. CE) and every decade from the 1920s to 2010s.
* **Embedded Typography & Storyboards:** In-scene signage, book covers, neon marquees, and comic speech bubbles (`typography_and_signage_showcase`), plus multi-frame `--sequence` continuity.

### 8 Curated Color Palettes (320 Colors)
Colors are grouped into 8 mood-matched categories with a natural bias toward classic tones while sprinkling in rare historic pigments:
`COLOR_WARM_EARTH` · `COLOR_COOL_AQUATIC` · `COLOR_BOTANICAL_ORGANIC` · `COLOR_PASTEL_DREAM` · `COLOR_NEON_SYNTH` · `COLOR_METALLIC_GEM` · `COLOR_GOTHIC_NOIR` · `COLOR_HISTORIC_PIGMENT`

---

## Interactive Playground (`promptgen tui`)

The TUI automatically adapts between **side-by-side landscape** and **stacked portrait** terminal layouts.

| Key | Action |
| :--- | :--- |
| `Space` / `n` | Roll a brand-new sentence structure and populate all unlocked slots |
| `r` | Keep the sentence structure and reroll all unlocked words |
| `z` / `y` | Undo (`z`) or Redo (`y`) across the last 25 prompt rolls and edits |
| `Up` / `Down` (`j` / `k`) | Highlight a specific slot in the prompt |
| `Enter` | Open the searchable slot browser (type to filter, `Enter` to pick & lock) |
| `v` | Reroll *only* the highlighted slot |
| `l` / `u` | Lock or unlock the highlighted slot (`u` unlocks all) |
| `t` / `p` | Cycle primary theme forward / backward |
| `T` / `P` | Cycle secondary theme for 2-theme blending |
| `+` / `-` | Adjust primary vs. secondary theme blend ratio in 10% steps |
| `/` / `\` | Search Primary Theme (`/`) or Secondary Theme (`\`) by keyword |
| `W` | Save current Primary + Secondary blend as a new custom theme in `themes.json` |
| `m` | Cycle prompt length (`SIMPLE` → `SHORT` → `MEDIUM` → `LONG` → `MAX`) |
| `g` / `a` | Toggle group scenes only / Hide named artists |
| `s` / `c` | Save to `favorites.txt` & `favorites.jsonl` / Copy to clipboard |
| `?` / `q` | Toggle shortcut help / Quit |

---

## Command-Line Options

<details>
<summary><strong>Click to expand all CLI flags (shared by <code>promptgen generate</code> and <code>prompt_builder.py</code>)</strong></summary>

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--length` | `simple` | Detail tier: `simple` (concise description), `short`, `medium`, `long`, or `max` |
| `--theme` | Random | Theme name, `random`, `random:N`, or weighted blend (`a:0.7+b:0.3`) |
| `--list-themes` | Off | Print all available theme names and exit |
| `--group-only` | Off | Restrict to multi-person, crowd, or ensemble scenes |
| `--exclude` | None | Comma-separated tags to exclude globally (e.g. `horror,modern,3d`) |
| `--exclude-artists` | Off | Omit named painters, photographers, illustrators, and directors |
| `--min-words` / `--max-words` | None | Enforce minimum and/or maximum prompt word count |
| `--count` | `1` | Number of prompts to generate (multi-core parallel in Rust) |
| `--seed` | Random | Fixed integer seed for reproducible prompts |
| `--template` | None | Custom template string with `{SLOT_NAME}` placeholders |
| `--output` | None | Save output to `.txt`, `.jsonl`, or `.json` |
| `--stats` | Off | Print batch uniqueness, word count, and theme/tag distribution stats |
| `--color` | `auto` | Terminal color mode: `auto`, `on`, or `off` |
| `--clip` | Off | Copy generated prompt(s) to system clipboard |
| `--quiet` | Off | Suppress prompt printout in terminal |
| `--tag-balance` | `0.55` | Rarity boost for less-common tags (`0.0` = off, `1.0` = strong) |
| `--max-depth` | `2` | Maximum recursion depth for nested grammar rules |
| `--save-theme` | None | Save the resolved `--theme` blend into `themes.json` under a new name |
| `--sequence` | None | Generate `N` connected storyboard frames sharing character, setting & lighting |
| `--daily` | Off | Generate today's deterministic Prompt of the Day (`YYYYMMDD` UTC seed) |
| `--embedded` | Off | *(Rust only)* Force built-in dataset even if local `.json` files exist |

</details>

---

## Customization, Shell Completions & Local CI

All creative data lives in three JSON files (`vocab.json`, `grammar.json`, `themes.json`). When you run `promptgen` in a directory containing those files, it loads your local edits automatically; run `make rust-install-arc` to bake edits permanently into the standalone binary.

### Inline Slot Modifiers
In custom `--template` strings or `grammar.json`, format any `{SLOT}` with dot-chained modifiers:
* `{SUBJECT.article}` → *"an ancient owl"*
* `{SUBJECT.plural}` → *"ancient owls"*
* `{SUBJECT.article.cap}` → *"An ancient owl"*
* `{SUBJECT.upper}` / `{SUBJECT.lower}` → *"ANCIENT OWL"* / *"ancient owl"*

### Shell Tab-Completions

```bash
promptgen completions bash > ~/.local/share/bash-completion/completions/promptgen
promptgen completions zsh > ~/.zfunc/_promptgen
promptgen completions fish > ~/.config/fish/completions/promptgen.fish
```

### Local Multi-Platform CI & Packaging (`scripts/ci_build.sh`)

Run the full validation, cross-compilation, WebAssembly, and `.deb`/`.rpm`/Termux packaging pipeline locally:

```bash
# Run every stage supported by the toolchains on your machine
./scripts/ci_build.sh all

# Or run individual stages
./scripts/ci_build.sh validate   # Strict JSON lint + 9-point coverage audit
./scripts/ci_build.sh native     # Rust tests + release binary + completions + man page
./scripts/ci_build.sh linux      # Linux x86_64 + aarch64 (via cross)
./scripts/ci_build.sh android    # Android NDK targets (aarch64, armv7, x86_64)
./scripts/ci_build.sh wasm       # wasm32-unknown-unknown + wasm32-wasip1 + wasm-pack
./scripts/ci_build.sh packages   # Standard .deb, .rpm, and Termux .deb packages
```

### `Makefile` Shortcuts

| Target | Description |
| :--- | :--- |
| `make rust-install-arc` | Build and install the standalone `promptgen` binary globally |
| `make termux-pkg` | Build a Termux `.deb` package with man page & completions |
| `make manpage` | Generate the Unix manual page (`dist/man/promptgen.1`) |
| `make ci` / `make ci-native` | Run full or native-only local CI & packaging pipeline |
| `make rust-tui` / `make tui` | Launch the Rust or Python interactive playground |
| `make rust-test` | Run Rust unit and dataset validation tests |
| `make lint` / `make audit` | Validate JSON configs and run the 9-point coverage audit |

---

## License

This project is released into the public domain under the [Unlicense](LICENSE).
