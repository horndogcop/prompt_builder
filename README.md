# Grammar-Based Image Prompt Builder & Responsive TUI

A zero-dependency Python engine for generating richly structured, era-accurate natural-language image prompts from recursive context-free grammars, tagged vocabulary pools, and weighted theme blends.

## Project Structure

| File | Role |
| :--- | :--- |
| `prompt_builder.py` | Core CLI generator supporting weighted theme blending, IDF tag balancing, word-count windows, ANSI color output, and batch exports. |
| `tui_playground.py` | Responsive `curses` TUI (auto-adapting to landscape and portrait terminals) with live slot browsing, locking, and theme mixing. |
| `grammar.json` | 70 recursive and modular grammar rules across 4 length tiers (`short`, `medium`, `long`, `max`). |
| `vocab.json` | 1,150+ weighted vocabulary entries organized across 70 domain-specific slots and 72 semantic tags. |
| `themes.json` | 332 curated aesthetic, era, medium, and biome themes with `tag_multipliers`, `exclude_tags`, and `rule_overrides`. |
| `lint_config.py` | Static validator checking undefined rules/slots, invalid modifiers, tag conflicts, and inductive recursive base cases. |
| `audit_coverage.py` | Coverage analyzer flagging underrepresented tags, thin slots, starved themes, and underused grammar rules. |
| `merge_json.py` | Safe deep-merge utility for adding new vocabulary slots or theme packs without overwriting existing entries. |

---

## 1. CLI Generator (`prompt_builder.py`)

### Common Usage Examples

```bash
# Single prompt with a weighted 70/30 theme blend, ANSI colors, and clipboard copy
python3 prompt_builder.py --theme cyberpunk:0.7+feudal_japan:0.3 --length long --color on --clip

# Random dual-theme mashup at max length without artist references
python3 prompt_builder.py --theme random:2 --length max --exclude-artists

# Multi-person / ensemble scene filtered to an exact word-count window
python3 prompt_builder.py --theme pastoral_meadow_idyll --length long --group-only --min-words 65 --max-words 95

# Batch-export 500 unique prompts to JSONL and print colored distribution stats
python3 prompt_builder.py --theme random --length long --count 500 --output prompts.jsonl --stats
```

### CLI Flags Reference

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--length {short,medium,long,max}` | `medium` | Selects start rule (`<PROMPT_SHORT>`, `<PROMPT_MEDIUM>`, `<PROMPT_LONG>`, or `<PROMPT_MAX>`). `max` also boosts longer multi-word phrases. |
| `--theme SPEC` | `None` | Theme name, `random`, `random:N`, or `+`-separated weighted blends (`a:0.7+b:0.3`, `noir_detective+random:0.25`). |
| `--list-themes` | `False` | Lists all available themes in `themes.json` and exits. |
| `--group-only` | `False` | Restricts top-level generation to multi-person, crowd, or ensemble templates. |
| `--exclude TAGS` | `None` | Comma-separated tags to ban globally (e.g., `--exclude scifi,horror,neon`). |
| `--exclude-artists` | `False` | Strips grammar templates referencing artist or director slots (`*_ARTIST`, `*_DIRECTOR_STYLE`). |
| `--tag-balance FLOAT` | `0.55` | Inverse-document-frequency (IDF) rarity scaling (`0.0` = off, `1.0` = strong) to prevent ubiquitous tags from crowding out niche ones. |
| `--min-words INT` | `None` | Minimum word count filter; regenerates until met. |
| `--max-words INT` | `None` | Maximum word count filter; regenerates until met. |
| `--count INT` | `1` | Number of prompts to generate. |
| `--seed INT` | Random | Fixed integer seed for reproducible output. |
| `--template STR` | `None` | Locks a raw template string and rerolls only its `{VOCAB_SLOTS}`. |
| `--output PATH` | `None` | Exports results to `.txt`, `.jsonl`, or `.json` (auto-suppresses stdout when `count > 10`). |
| `--stats` | `False` | Prints batch summary statistics (uniqueness, word-count distribution, top themes, tags, and slots). |
| `--color {auto,on,off}` | `auto` | Controls ANSI terminal color output across prompts, slot highlights, and `--stats` (respects `NO_COLOR`). |
| `--clip` | `False` | Copies generated prompt(s) to the system clipboard (`pbcopy`, `wl-copy`, `xclip`, or `xsel`). |
| `--quiet` | `False` | Suppresses printing individual prompts to stdout. |
| `--grammar`, `--vocab`, `--themes` | `*.json` | Custom file paths for configuration JSON files. |

---

## 2. Interactive TUI Playground (`tui_playground.py`)

Automatically switches between a **side-by-side landscape layout** (wide terminals) and a **stacked portrait layout** (narrow panes or vertical monitors), including live resize handling.

### Launch Examples

```bash
# Boot directly into a 75/25 weighted blend with auto-clipboard copy
python3 tui_playground.py --theme cyberpunk --secondary-theme feudal_japan --ratio 0.75 --length max --clip

# Launch with fixed seed, ensemble mode, tag exclusions, and custom favorites file
python3 tui_playground.py --theme pastoral_meadow_idyll --group-only --exclude horror,scifi --seed 42 --favorites pastoral_picks
```

### TUI Launch Flags Reference

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--theme NAME` | `random` | Initial primary theme (`none`, `random`, `random:2`, or any theme in `themes.json`). |
| `--secondary-theme NAME` | `none` | Initial secondary theme for live 2-theme blending. |
| `--ratio FLOAT` | `0.70` | Initial primary vs. secondary theme blend ratio (`0.05` to `0.95`). |
| `--length {short,medium,long,max}` | `long` | Initial prompt length tier. |
| `--group-only` | `False` | Starts with multi-person / ensemble scene templates enabled. |
| `--exclude TAGS` | `None` | Comma-separated vocabulary tags to exclude globally. |
| `--exclude-artists` | `False` | Starts with artist-referencing templates disabled. |
| `--tag-balance FLOAT` | `0.55` | IDF rarity balancing strength (`0.0` to `1.0`). |
| `--seed INT` | Random | Fixed random seed for reproducible initial rolls. |
| `--template STR` | `None` | Starts with a locked raw template string. |
| `--favorites NAME` | `favorites` | Base filename for saved favorites (`<NAME>.txt` and `<NAME>.jsonl`). |
| `--color {auto,on,off}` | `auto` | Terminal color mode (`auto`, `on`, or `off` for monochrome). |
| `--clip` | `False` | Automatically copies every rolled or saved prompt to the system clipboard. |
| `--grammar`, `--vocab`, `--themes` | `*.json` | Custom file paths for configuration JSON files. |

### Keyboard Shortcuts

| Key | Action |
| :--- | :--- |
| `Space` / `n` | Roll a brand-new template and populate all unlocked slots. |
| `r` | Keep the current sentence structure and reroll all unlocked slots. |
| `Up` / `Down` or `j` / `k` | Navigate through filled vocabulary slots (highlights active phrase in live preview). |
| `Enter` | Open the **Inline Slot Value Browser** (type to filter values/tags, `Enter` to pick & auto-lock, `Esc` to cancel). |
| `v` | Randomly reroll **only** the currently highlighted slot. |
| `l` | Lock or unlock the highlighted slot (`[L]`). |
| `u` | Unlock all slots. |
| `t` / `p` | Cycle next / previous Primary Theme. |
| `T` / `P` | Cycle next / previous Secondary Theme (for live 2-theme blending). |
| `+` / `-` | Adjust Primary vs. Secondary theme blend ratio in 10% increments. |
| `/` | Filter and jump to a Primary Theme by keyword. |
| `m` | Cycle length tier (`SHORT` -> `MEDIUM` -> `LONG` -> `MAX`). |
| `g` | Toggle `--group-only` ensemble mode. |
| `a` | Toggle `--exclude-artists` mode. |
| `s` | Append current prompt + metadata to `<favorites>.jsonl` and `<favorites>.txt`. |
| `c` | Copy current prompt to the system clipboard. |
| `?` / `h` | Toggle the in-app keyboard shortcut overlay. |
| `q` / `Esc` | Quit the TUI. |

---

## 3. Grammar Syntax & Inline Modifiers

### Grammar Rules (`<RULE_NAME>`)
* Rules are defined in `grammar.json` as lists of weighted objects: `{"pattern": "...", "weight": 0.15}`.
* **Start Rules:** `<PROMPT_SHORT>`, `<PROMPT_MEDIUM>`, `<PROMPT_LONG>`, and `<PROMPT_MAX>`.
* **Bounded Recursion:** Rules like `<SUBJECT_GROUP>`, `<OBJECT_CLUSTER>`, and `<DETAIL_LAYER>` self-reference recursively and automatically fall back to non-recursive base cases at depth `3`.

### Vocabulary Slots & Chained Modifiers (`{SLOT_NAME.mod1.mod2}`)
Slots pull weighted items from `vocab.json` and transform them left-to-right using dot-chained modifiers:

| Modifier | Effect | Example (`{SUBJECT}` = `"ancient owl"`) |
| :--- | :--- | :--- |
| `.article` | Prepends `"a"` or `"an"` based on leading vowel sound. | `"an ancient owl"` |
| `.plural` | Applies English noun pluralization (including irregulars). | `"ancient owls"` |
| `.cap` | Capitalizes the first character of the string. | `"Ancient owl"` |
| `.upper` | Converts the entire phrase to UPPERCASE. | `"ANCIENT OWL"` |
| `.lower` | Converts the entire phrase to lowercase. | `"ancient owl"` |

**Chaining Example:** `{SUBJECT.article.cap}` -> `"An ancient owl"`, `{SECONDARY_SUBJECT.plural}` -> `"clockwork owls"`.

---

## 4. Linting, Auditing & Merging Configs

Always validate configuration edits before running large batch jobs:

```bash
# Strict lint check (verifies all rules, slots, modifiers, theme tags, and recursive base cases)
python3 lint_config.py --strict

# Full coverage audit (checks tag density, slot depth, theme matches, and unused rules)
python3 audit_coverage.py

# Safely merge new vocabulary or theme JSON files without overwriting existing keys
python3 merge_json.py vocab.json new_vocab_patch.json
python3 merge_json.py themes.json new_themes_patch.json
```
