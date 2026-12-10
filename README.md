# PromptGen: Creative Image Prompt Builder & Interactive Playground

**PromptGen** helps you create rich, detailed, natural-sounding image prompts for AI art tools (like Midjourney, Flux, Stable Diffusion, and DALL-E) without writer's block or repetitive "tag soup."

Instead of just mashing random keywords together, PromptGen uses real sentence structures, thousands of descriptive phrases, and over **7,300 curated themes** to build cohesive scenes—from cozy cottage bakeries and rainy cyberpunk alleys to vintage pulp sci-fi book covers, architectural cutaways, and brain-bending surrealist paradoxes.

You can use PromptGen in two ways:
* **The Interactive Playground (TUI):** A live terminal workspace where you can roll prompts, lock your favorite words, browse alternatives, and mix two themes together with a slider.
* **The Command-Line Generator:** A fast generator for creating single prompts, copying straight to your clipboard, or exporting tens of thousands of unique prompts in seconds.

---

## 1. Quick Start

PromptGen comes as both a **fast standalone app (`promptgen`)** with all 7,300+ themes built right inside it, and a **zero-dependency Python version** that runs anywhere Python 3 is installed.

### Option A: Install a Pre-Built Package (Linux, Termux, macOS, Windows)

Download the matching package for your device from the **GitHub Releases** page:

* **Android (Termux):**
  ```bash
  pkg install ./promptgen_*_termux_aarch64.deb
  ```
  *(Installs `promptgen`, the `man promptgen` manual page, and `bash`/`zsh`/`fish` tab-completions straight into Termux's `$PREFIX`.)*
* **Debian / Ubuntu (`amd64` or `arm64`):**
  ```bash
  sudo apt install ./promptgen_*_amd64.deb
  ```
* **Fedora / RHEL / openSUSE (`x86_64` or `aarch64`):**
  ```bash
  sudo dnf install ./promptgen-*-1.x86_64.rpm
  ```
* **macOS & Windows:** Extract `promptgen-aarch64-apple-darwin.tar.gz` (Apple Silicon), `promptgen-x86_64-apple-darwin.tar.gz` (Intel Mac), or `promptgen-x86_64-pc-windows-msvc.zip` and place `promptgen` in a folder on your `PATH`.

### Option B: Build & Install From Source

1. **Install it once** from the project folder:
   ```bash
   make rust-install-arc
   ```
   *(On Termux, you can also build a local `.deb` package anytime with `make termux-pkg`.)*
2. **Generate your first prompt** from anywhere on your computer:
   ```bash
   promptgen generate --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip
   ```
3. **Open the Interactive Playground:**
   ```bash
   promptgen tui
   ```
4. **Optional — Enable Shell Tab-Completions (`bash`, `zsh`, or `fish`):**
   ```bash
   promptgen completions bash > ~/.local/share/bash-completion/completions/promptgen
   promptgen completions zsh > ~/.zfunc/_promptgen
   promptgen completions fish > ~/.config/fish/completions/promptgen.fish
   ```

### Option C: Using the Python Version (No Compilation Needed)

If you already have Python 3 installed, you can run the scripts immediately with zero extra packages:

```bash
# Generate a prompt right away
python3 prompt_builder.py --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip

# Launch the interactive terminal playground
python3 tui_playground.py
```

---

## 2. What Can You Create?

PromptGen combines **20,750+ descriptive phrases** across **190+ categories** with **305+ sentence structures** and **7,335+ themes**. Here is a tour of what is inside:

### Mix & Blend Any Themes
You aren't limited to one style at a time. You can pick a single theme, roll random themes, or blend multiple worlds together using custom percentages:
* **Single theme:** `--theme gothic_abbey_midnight_vigil_nocturne`
* **Random surprise:** `--theme random` or `--theme random:2` (mashes two random themes together)
* **Custom weighted blend:** `--theme "pastoral:0.6+steampunk:0.4"` or `--theme "noir_detective+random:0.25"`

### Book Covers & Iconic Illustrators
Want your prompt framed like a real vintage book or illustrated by a recognizable master? PromptGen includes **22 physical book formats** (creased 1970s paperbacks, 1940s pulp magazines, gold-stamped Victorian hardcovers, manga volumes) and **34 genres**, paired with **46 iconic illustrators** across four specialties:
* **Pulp Sci-Fi & Fantasy:** Golden Age space operas, 1980s sword-and-sorcery epics, planetary romances, and retro rocketpunk (`pulp_sff_paperback_cover`, `sword_and_sorcery_80s_paperback`, `hard_scifi_starship_edition`).
* **Cozy & Whimsical Books:** English village teashop mysteries, woodland animal fables, and solarpunk utopias (`cozy_village_mystery_cover`, `vintage_childrens_storybook_cover`, `solarpunk_utopia_novel_cover`), featuring styles inspired by Quentin Blake, Beatrix Potter, Maurice Sendak, Tove Jansson, and Arthur Rackham.
* **Horror & Dark Fantasy Jackets:** Cosmic Lovecraftian deep-sea horror, Victorian ghost stories, and occult grimoires (`gothic_horror_novel_jacket`, `cosmic_horror_weird_tales_cover`, `witch_almanac_grimoire_cover`), featuring styles inspired by Zdzisław Beksiński, H.R. Giger, Junji Ito, Edward Gorey, and Gustave Doré.
* **Anime, Manga & Retro Pinup Glamour:** Classic artbook plates and mid-century magazine covers (`classic_anime_artbook_plate`, `retro_pinup_magazine_cover`), featuring styles inspired by Hayao Miyazaki, Makoto Shinkai, Yoshitaka Amano, Alphonse Mucha, Gil Elvgren, and Frank Frazetta.

### Special Visual Modes
* **Architectural Cutaways:** Slice open buildings from roof to basement—revealing multi-story cross-sections, isometric dollhouses, and technical blueprints (`architectural_cutaway_blueprint`, `isometric_dollhouse_cutaway`, `steampunk_clockwork_tower_cutaway`, `cyberpunk_megablock_cross_section`).
* **Artifact Inspection:** Intimate macro tabletop studies of relics, watches, and manuscripts laid out under magnifying loupes and task lamps (`museum_artifact_inspection`, `alchemist_workbench_study`, `cyberpunk_relic_forensics`, `antiquarian_manuscript_closeup`).
* **Sacred Icons & Illuminated Manuscripts:** Byzantine gold-leaf panels, stained-glass medallions, isolated studio plates, and medieval vellum spreads with quirky marginalia (`sacred_icon_gold_leaf`, `isolated_museum_object_plate`, `illuminated_manuscript_folio`).
* **Surrealism & Impossible Nonsense:** Dreamlike oil paintings, Penrose endless staircases, Klein-bottle teapots, contradictory physics (*"pitch-black blinding sunlight"*, *"bone-dry underwater rain"*), and chaotic scenes full of jugglers, tiny wizards, and clockwork geese (`surrealist_dream_canvas`, `impossible_paradox_nonsense`, `maximalist_chaotic_bedlam`).

### 8 Curated Color Palettes (320 Colors)
Every prompt can draw from 320 colors grouped into 8 mood-matched families—with a natural bias toward classic, readable colors while still sprinkling in rare historic pigments:
* **Warm & Earthy:** *crimson, amber, terracotta, ochre, sienna, rust, saffron, sepia*
* **Cool & Aquatic:** *cobalt blue, indigo, turquoise, teal, cerulean, sapphire, prussian blue, verdigris*
* **Botanical & Organic:** *emerald, forest green, sage, olive, moss, jade, celadon, malachite*
* **Pastel & Dreamy:** *blush pink, lavender, lilac, peach, buttercream, sakura pink, ivory, pearl*
* **Neon & Synth:** *electric cyan, hot magenta, neon pink, laser violet, ultraviolet, cherenkov blue*
* **Metallic & Gemstone:** *burnished gold, antique brass, sterling silver, rose gold, amethyst, obsidian, lapis lazuli*
* **Gothic & Noir:** *charcoal, jet black, ash grey, blood red, oxblood, bone white, ink black*
* **Historic Pigments:** *tyrian purple, cadmium yellow, venetian red, naples yellow, cinnabar, azurite, sumi ink*

---

## 3. Using the Interactive Playground (`tui`)

Launch the playground with `promptgen tui` (or `python3 tui_playground.py`). It automatically adapts its layout to fit both wide computer monitors and tall/narrow phone or split-pane terminals.

### Launching with Your Own Starting Settings

```bash
promptgen tui --theme cyberpunk --secondary-theme feudal_japan --ratio 0.75 --length max --clip
```

### Keyboard Controls Inside the Playground

| Key | What It Does |
| :--- | :--- |
| `Space` or `n` | **New Roll:** Generates a brand-new sentence structure and fills every unlocked slot. |
| `r` | **Reroll Words:** Keeps your exact sentence structure and swaps out all unlocked words. |
| `Up` / `Down` or `j` / `k` | **Select Slot:** Highlights a specific phrase in your prompt so you can inspect or change it. |
| `Enter` | **Browse Alternatives:** Opens a searchable list of every phrase that fits the selected slot—type to filter, press `Enter` to pick one and lock it. |
| `v` | **Reroll One Slot:** Randomly swaps *only* the currently highlighted phrase. |
| `l` / `u` | **Lock / Unlock:** Locks (`[L]`) or unlocks the highlighted phrase so it stays put when you reroll (`u` unlocks everything). |
| `t` / `p` | **Change Primary Theme:** Cycles forward or backward through all 7,300+ themes. |
| `T` / `P` | **Change Secondary Theme:** Picks a second theme to blend with your primary theme. |
| `+` / `-` | **Adjust Blend Ratio:** Shifts the balance between your primary and secondary themes in 10% steps. |
| `/` | **Search Themes:** Type a keyword (like `pirate`, `bakery`, `neon`, or `cutaway`) to jump straight to matching themes. |
| `m` | **Change Length:** Cycles between `SHORT`, `MEDIUM`, `LONG`, and `MAX`. |
| `g` | **Group Scenes Only:** Toggles multi-character and crowd scenes on or off. |
| `a` | **Hide Artist Names:** Toggles artist and director style references on or off. |
| `s` | **Save Favorite:** Appends your prompt (plus its seed and theme details) to `favorites.txt` and `favorites.jsonl`. |
| `c` | **Copy:** Copies the current prompt to your system clipboard. |
| `?` or `h` | **Help:** Shows or hides the in-app shortcut cheat sheet. |
| `q` or `Esc` | **Quit:** Exits the playground. |

---

## 4. Command-Line Generator Guide

Both `promptgen generate` and `python3 prompt_builder.py` share the exact same options.

### Everyday Examples

```bash
# Copy a detailed prompt straight to your clipboard
promptgen generate --theme solarpunk_canopy_golden_hour_reverie --length long --clip

# List all 7,335+ available themes (pipe to grep to search)
promptgen generate --list-themes | grep -i "witch"

# Keep prompts within a specific word-count range
promptgen generate --theme random --length long --min-words 60 --max-words 95

# Ban specific vibes or topics globally
promptgen generate --theme random:2 --exclude "horror,scifi,neon" --exclude-artists

# Recreate an exact prompt later using its seed number
promptgen generate --seed 123456789 --theme cyberpunk --length long

# Export 5,000 unique prompts to a file and view summary stats
promptgen generate --theme random:2 --length long --count 5000 --output my_prompts.jsonl --stats
```

### All Available Options

| Option | Default | What It Does |
| :--- | :--- | :--- |
| `--length {short,medium,long,max}` | `medium` | Chooses how detailed the prompt is—from punchy single sentences (`short`) to multi-sentence panoramic scenes (`max`). |
| `--theme SPEC` | Random | Pick a theme name, `random`, `random:2` (2 random themes), or weighted blends like `a:0.7+b:0.3`. |
| `--list-themes` | Off | Prints every available theme name and exits. |
| `--group-only` | Off | Focuses on scenes with multiple people, crowds, or lively gatherings. |
| `--exclude TAGS` | None | Comma-separated tags to avoid (for example: `--exclude horror,modern,3d`). |
| `--exclude-artists` | Off | Removes references to named painters, photographers, illustrators, and film directors. |
| `--min-words INT` | None | Guarantees generated prompts have at least this many words. |
| `--max-words INT` | None | Guarantees generated prompts have no more than this many words. |
| `--count INT` | `1` | How many prompts to generate at once (runs across all CPU cores in `promptgen`). |
| `--seed INT` | Random | Locks the random number generator so you can reproduce the exact same prompt anytime. |
| `--template STR` | None | Supply your own sentence with `{SLOT_NAME}` placeholders and let PromptGen fill in the blanks. |
| `--output PATH` | None | Saves results to `.txt` (plain text), `.jsonl` (one JSON record per line), or `.json`. |
| `--stats` | Off | Shows a breakdown of uniqueness, word counts, and top themes/tags used in a batch. |
| `--color {auto,on,off}` | `auto` | Enables or disables colored terminal output. |
| `--clip` | Off | Copies the generated prompt(s) directly to your clipboard (`pbcopy`, `wl-copy`, `xclip`, or `xsel`). |
| `--quiet` | Off | Hides prompt printout in the terminal (useful when exporting huge batches to `--output`). |
| `--tag-balance FLOAT` | `0.55` | Balances rare vs. common descriptive tags (`0.0` = no balancing, `1.0` = strong boost for rare tags). |
| `--max-depth INT` | `4` | Controls how deeply nested scenes can branch before wrapping up. |
| `--embedded` *(Rust only)* | Off | Forces `promptgen` to use its built-in compressed dataset even if local `.json` files exist in the folder. |

---

## 5. Customizing & Expanding Your Own Words, Rules, and Themes

All creative data lives in three human-readable JSON files in the project folder:
* **`vocab.json`:** Lists of words and phrases organized by category (like `SUBJECT`, `LIGHTING`, `COLOR_WARM_EARTH`).
* **`grammar.json`:** Sentence templates that combine `<RULES>` and `{VOCAB_SLOTS}`.
* **`themes.json`:** Theme recipes that boost or exclude specific tags.

*(Note: When you run `promptgen` inside a folder containing `vocab.json`, `grammar.json`, and `themes.json`, it automatically picks up your local edits! If you want to bake your edits permanently into the standalone `promptgen` binary so they work everywhere, just run `make rust-install-arc` again.)*

### Inline Word Helpers (Modifiers)
When writing your own custom `--template` or editing `grammar.json`, you can format any `{SLOT}` automatically using dot-modifiers:

| Modifier | What It Does | Example (`{SUBJECT}` = `"ancient owl"`) |
| :--- | :--- | :--- |
| `.article` | Adds `"a"` or `"an"` automatically | `"an ancient owl"` |
| `.plural` | Pluralizes the noun | `"ancient owls"` |
| `.cap` | Capitalizes the first letter | `"Ancient owl"` |
| `.upper` | Converts to ALL CAPS | `"ANCIENT OWL"` |
| `.lower` | Converts to all lowercase | `"ancient owl"` |

You can chain them together too—for example, `{SUBJECT.article.cap}` becomes `"An ancient owl"`.

### Checking & Merging Custom Files
PromptGen includes built-in tools to check your JSON edits for typos or safely merge new theme packs without overwriting your existing work:

```bash
# Check your JSON files for typos, missing slots, or broken rules
promptgen lint --strict          # or: python3 lint_config.py --strict

# See statistics on tag density, slot sizes, and theme coverage
promptgen audit                  # or: python3 audit_coverage.py

# Safely merge a new pack of words or themes (with --dry-run preview or --backup)
promptgen merge vocab.json my_new_words.json --dry-run
promptgen merge themes.json my_new_themes.json --backup
```

---

## 6. Handy `Makefile` Shortcuts

If you have `make` installed, you can run any common task with a short command:

| Command | What It Does |
| :--- | :--- |
| `make` | Lists all available shortcuts. |
| `make rust-install-arc` | Builds and installs the fast standalone `promptgen` app globally. |
| `make termux-pkg` | Builds a Termux `.deb` package (`dist/promptgen_*_termux_*.deb`) with man page & completions. |
| `make manpage` | Generates the Unix manual page (`dist/man/promptgen.1`) from `README.md`. |
| `make rust-tui` | Launches the Rust interactive playground. |
| `make rust-batch` | Generates 1,000 prompts across all CPU cores with stats. |
| `make rust-test` | Runs automated tests to verify the dataset and modifiers. |
| `make tui` | Launches the Python interactive playground. |
| `make batch` | Generates 10 sample prompts using Python. |
| `make lint` | Runs the strict configuration checker. |
| `make audit` | Runs the 9-point vocabulary and theme coverage report. |
