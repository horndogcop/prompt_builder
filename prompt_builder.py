import argparse
from collections import Counter
import copy
import json
import math
import os
from pathlib import Path
import random
import re
import shutil
import subprocess
import statistics
import sys
from typing import Any, Dict, List, Optional, Set, Tuple

ARTIST_SLOT_SUFFIXES = ("_ARTIST", "_DIRECTOR_STYLE")


class PromptBuilder:

  def __init__(
      self,
      grammar_path: str = "grammar.json",
      vocab_path: str = "vocab.json",
      themes_path: str = "themes.json",
      seed: Optional[int] = None,
      tag_balance: float = 0.55,
  ):
    self.base_grammar = self._load_json(grammar_path)
    self.base_vocab = self._load_json(vocab_path)
    self.themes = (
        self._load_json(themes_path) if Path(themes_path).exists() else {}
    )

    self.seed = (
        seed
        if seed is not None
        else random.SystemRandom().randint(0, 2**32 - 1)
    )
    self.rng = random.Random(self.seed)

    self.tag_balance = max(0.0, min(1.0, tag_balance))
    self._rule_pattern = re.compile(r"<([A-Z0-9_]+)>")
    self._slot_pattern = re.compile(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}")

    self._tag_doc_freq: Counter = Counter()
    for slot_entries in self.base_vocab.values():
      for entry in slot_entries:
        for t in entry.get("tags", []):
          self._tag_doc_freq[t.strip().lower()] += 1
    self._median_tag_freq = (
        statistics.median(self._tag_doc_freq.values())
        if self._tag_doc_freq
        else 1.0
    )

  @staticmethod
  def _load_json(path: str) -> Dict[str, Any]:
    with open(path, "r", encoding="utf-8") as f:
      return json.load(f)

  def resolve_themes(self, theme_spec: Optional[str]) -> List[Tuple[str, float]]:
    """Resolves a theme specification string into normalized (theme_name, ratio) pairs."""
    if not theme_spec:
      return []

    available_themes = list(self.themes.keys())
    if not available_themes:
      raise ValueError("No themes defined in themes.json.")

    raw_entries: List[Tuple[str, float]] = []
    parts = [p.strip() for p in theme_spec.split("+") if p.strip()]

    for part in parts:
      tokens = part.split(":")
      name_token = tokens[0].strip()

      if name_token.lower() == "random":
        count = 1
        weight = 1.0

        if len(tokens) == 2:
          val = tokens[1].strip()
          if val.isdigit() and int(val) >= 2:
            count = int(val)
          else:
            weight = self._parse_weight(val, part)
        elif len(tokens) == 3:
          if not tokens[1].strip().isdigit():
            raise ValueError(
                f"Invalid random count in '{part}'. Use 'random:N:weight'."
            )
          count = max(1, int(tokens[1].strip()))
          weight = self._parse_weight(tokens[2].strip(), part)
        elif len(tokens) > 3:
          raise ValueError(f"Invalid theme specification: '{part}'.")

        already_picked = {n for n, _ in raw_entries}
        pool = [
            t for t in available_themes if t not in already_picked
        ] or available_themes
        pick_count = min(count, len(pool))
        for picked in self.rng.sample(pool, k=pick_count):
          raw_entries.append((picked, weight))
      else:
        if len(tokens) > 2:
          raise ValueError(
              f"Invalid theme weight syntax in '{part}'. Use"
              " 'theme_name:weight'."
          )
        weight = (
            self._parse_weight(tokens[1].strip(), part)
            if len(tokens) == 2
            else 1.0
        )

        if name_token not in self.themes:
          available_str = ", ".join(sorted(available_themes))
          raise ValueError(
              f"Unknown theme '{name_token}'. Available"
              f" themes:\n  {available_str}"
          )

        raw_entries.append((name_token, weight))

    combined: Dict[str, float] = {}
    for name, weight in raw_entries:
      combined[name] = combined.get(name, 0.0) + weight

    total_weight = sum(combined.values())
    if total_weight <= 0:
      raise ValueError("Total theme blend weight must be greater than zero.")

    return [(name, weight / total_weight) for name, weight in combined.items()]

  @staticmethod
  def _parse_weight(raw: str, context: str) -> float:
    try:
      val = float(raw)
    except ValueError:
      raise ValueError(f"Invalid numeric weight '{raw}' in '{context}'.")
    if val <= 0:
      raise ValueError(
          f"Theme weight must be positive in '{context}', got {val}."
      )
    return val

  def _pattern_has_artist_slot(self, pattern: str) -> bool:
    """Returns True if a grammar pattern references any artist/director slot."""
    for match in self._slot_pattern.finditer(pattern):
      slot_name = match.group(1)
      if slot_name.endswith(ARTIST_SLOT_SUFFIXES):
        return True
    return False

  def _idf_factor(self, tag: str) -> float:
    if self.tag_balance <= 0 or tag not in self._tag_doc_freq:
      return 1.0
    freq = max(1, self._tag_doc_freq[tag])
    ratio = self._median_tag_freq / freq
    return math.pow(ratio, self.tag_balance)

  def _apply_themes(
      self,
      weighted_themes: List[Tuple[str, float]],
      extra_exclude_tags: Optional[Set[str]] = None,
      exclude_artists: bool = False,
      group_only: bool = False,
  ) -> Tuple[Dict[str, Any], Dict[str, Any]]:
    """Returns theme-adjusted copies of grammar and vocabulary with tag boosts and exclusions."""
    grammar = copy.deepcopy(self.base_grammar)
    vocab = copy.deepcopy(self.base_vocab)

    cli_excludes = {
        t.strip().lower() for t in (extra_exclude_tags or set()) if t.strip()
    }

    # 1. Blend rule_overrides proportionally to each theme's ratio
    if weighted_themes:
      merged_overrides: Dict[str, List[Dict[str, Any]]] = {}
      for name, ratio in weighted_themes:
        theme = self.themes[name]
        for rule_key, patterns in theme.get("rule_overrides", {}).items():
          merged_overrides.setdefault(rule_key, [])
          rule_total = (
              sum(max(0.0, float(p.get("weight", 1.0))) for p in patterns)
              or 1.0
          )

          for item in patterns:
            scaled_weight = (
                max(0.0, float(item.get("weight", 1.0))) / rule_total
            ) * ratio
            existing = next(
                (
                    x
                    for x in merged_overrides[rule_key]
                    if x["pattern"] == item["pattern"]
                ),
                None,
            )
            if existing:
              existing["weight"] += scaled_weight
            else:
              cloned = copy.deepcopy(item)
              cloned["weight"] = scaled_weight
              merged_overrides[rule_key].append(cloned)

      for rule_key, patterns in merged_overrides.items():
        grammar[rule_key] = patterns

    # 2. Strip artist-referencing grammar templates if requested (with safe fallback)
    if exclude_artists:
      for rule_key, branches in grammar.items():
        non_artist = [
            b
            for b in branches
            if not self._pattern_has_artist_slot(b.get("pattern", ""))
        ]
        if non_artist:
          grammar[rule_key] = non_artist

    if group_only:
      group_tokens = (
          "<GROUP_GATHERING>",
          "<ENSEMBLE_INTERACTION>",
          "<SOCIAL_DYNAMIC>",
          "<MULTI_GROUP_PANORAMA>",
          "<DUAL_SUBJECT_INTERACTION>",
          "{CROWD_OR_GROUP",
      )
      for tier in ("PROMPT_SHORT", "PROMPT_MEDIUM", "PROMPT_LONG", "PROMPT_MAX"):
        if tier in grammar:
          ensemble_branches = [
              b
              for b in grammar[tier]
              if any(tok in b.get("pattern", "") for tok in group_tokens)
          ]
          if ensemble_branches:
            grammar[tier] = ensemble_branches

    if not weighted_themes and not cli_excludes:
      return grammar, vocab

    # 3. Compute tag multipliers and collect exclude_tags
    tag_deltas: Dict[str, float] = {}
    explicitly_boosted_tags: Set[str] = set()
    theme_excludes: Set[str] = set()

    for name, ratio in weighted_themes:
      theme = self.themes[name]
      for tag, mult in theme.get("tag_multipliers", {}).items():
        norm_tag = tag.strip().lower()
        tag_deltas[norm_tag] = (
            tag_deltas.get(norm_tag, 0.0) + (float(mult) - 1.0) * ratio
        )
        if float(mult) > 1.0:
          explicitly_boosted_tags.add(norm_tag)

      for ex_tag in theme.get("exclude_tags", []):
        theme_excludes.add(ex_tag.strip().lower())

    effective_excludes = (theme_excludes - explicitly_boosted_tags) | cli_excludes

    blended_multipliers = {
        tag: max(0.05, 1.0 + delta) for tag, delta in tag_deltas.items()
    }

    # 4. Filter excluded tags and apply tag multipliers per slot (with safe fallback)
    for slot_name, slot_entries in vocab.items():
      filtered_entries: List[Dict[str, Any]] = []
      for entry in slot_entries:
        entry_tags = {t.strip().lower() for t in entry.get("tags", [])}
        if effective_excludes and (entry_tags & effective_excludes):
          continue

        if entry_tags and self.tag_balance > 0:
          avg_idf = sum(self._idf_factor(t) for t in entry_tags) / len(entry_tags)
          entry["weight"] *= avg_idf

        matched_mults = [
            blended_multipliers[t]
            for t in entry_tags
            if t in blended_multipliers
        ]
        if matched_mults:
          boost = max(matched_mults) * (1.0 + 0.15 * (len(matched_mults) - 1))
          entry["weight"] *= boost

        filtered_entries.append(entry)

      if filtered_entries:
        vocab[slot_name] = filtered_entries

    return grammar, vocab

  def _weighted_choice_entry(
      self, items: List[Dict[str, Any]]
  ) -> Dict[str, Any]:
    weights = [max(0.0, float(item.get("weight", 1.0))) for item in items]
    if sum(weights) <= 0:
      return self.rng.choice(items)
    return self.rng.choices(items, weights=weights, k=1)[0]

  def _resolve_start_symbol(self, length: str, grammar: Dict[str, Any]) -> str:
    length_map = {
        "simple": "PROMPT_SIMPLE",
        "short": "PROMPT_SHORT",
        "medium": "PROMPT_MEDIUM",
        "long": "PROMPT_LONG",
        "max": "PROMPT_MAX",
    }
    symbol = length_map.get(length.lower(), "PROMPT_MEDIUM")
    if symbol not in grammar:
      raise KeyError(f"Start rule <{symbol}> not found in grammar.json")
    return f"<{symbol}>"

  def build_template(
      self,
      length: str = "medium",
      weighted_themes: Optional[List[Tuple[str, float]]] = None,
      extra_exclude_tags: Optional[Set[str]] = None,
      exclude_artists: bool = False,
      group_only: bool = False,
      max_iterations: int = 80,
      max_recursion_depth: int = 4,
  ) -> str:
    """Phase 1: Iteratively expands <GRAMMAR_RULES> into a slot template with bounded recursion."""
    grammar, _ = self._apply_themes(
        weighted_themes or [],
        extra_exclude_tags=extra_exclude_tags,
        exclude_artists=exclude_artists,
        group_only=group_only,
    )
    template = self._resolve_start_symbol(length, grammar)
    used_patterns: Set[str] = set()
    rule_counts: Dict[str, int] = {}

    for _ in range(max_iterations):
      matches = list(self._rule_pattern.finditer(template))
      if not matches:
        break

      for match in reversed(matches):
        rule_name = match.group(1)
        if rule_name not in grammar:
          raise KeyError(f"Undefined grammar rule: <{rule_name}>")

        rule_counts[rule_name] = rule_counts.get(rule_name, 0) + 1
        candidates = grammar[rule_name]

        if rule_counts[rule_name] >= max_recursion_depth:
          base_cases = [
              c for c in candidates if f"<{rule_name}>" not in c["pattern"]
          ]
          pool = base_cases if base_cases else candidates
        else:
          unused = [c for c in candidates if c["pattern"] not in used_patterns]
          pool = unused if unused else candidates

        chosen_entry = self._weighted_choice_entry(pool)
        chosen = chosen_entry["pattern"]
        used_patterns.add(chosen)

        template = (
            template[: match.start()] + chosen + template[match.end() :]
        )
    else:
      raise RuntimeError("Max grammar expansion iterations exceeded.")

    return template

  def fill_template_with_meta(
      self,
      template: str,
      weighted_themes: Optional[List[Tuple[str, float]]] = None,
      extra_exclude_tags: Optional[Set[str]] = None,
      exclude_artists: bool = False,
      prefer_long_words: bool = False,
  ) -> Tuple[str, List[str], List[str]]:
    """Phase 2: Populates {VOCAB_SLOTS} and returns (prompt, slots_used, tags_used)."""
    _, vocab = self._apply_themes(
        weighted_themes or [],
        extra_exclude_tags=extra_exclude_tags,
        exclude_artists=exclude_artists,
    )
    used_values: Set[str] = set()
    slots_used: List[str] = []
    tags_used: List[str] = []

    def replace_slot(match: re.Match) -> str:
      slot_key = match.group(1)
      raw_mods = match.group(2)
      modifiers = [m for m in raw_mods.split(".") if m]

      if slot_key not in vocab:
        raise KeyError(f"Undefined vocabulary slot: {{{slot_key}}}")

      candidates = vocab[slot_key]
      unused = [c for c in candidates if c["value"].lower() not in used_values]
      pool = unused if unused else candidates

      if prefer_long_words:
        weighted_pool = []
        for item in pool:
          word_count = len(item["value"].split())
          boosted = dict(item)
          boosted["weight"] = boosted.get("weight", 1.0) * (
              1.0 + 0.5 * word_count
          )
          weighted_pool.append(boosted)
        pool = weighted_pool

      chosen_entry = self._weighted_choice_entry(pool)
      chosen_value = chosen_entry["value"]
      used_values.add(chosen_value.lower())
      slots_used.append(slot_key)
      tags_used.extend(chosen_entry.get("tags", []))

      return self._apply_modifiers(chosen_value, modifiers)

    filled = self._slot_pattern.sub(replace_slot, template)
    return self._clean_prose(filled), slots_used, tags_used

  @staticmethod
  def _apply_modifiers(word: str, modifiers: List[str]) -> str:
    """Applies chained inline modifiers like .plural, .article, .cap, .upper."""
    result = word
    for mod in modifiers:
      if mod == "plural":
        result = PromptBuilder._pluralize(result)
      elif mod == "article":
        article = "an" if re.match(r"^[aeiouAEIOU]", result) else "a"
        result = f"{article} {result}"
      elif mod == "cap":
        result = result[0].upper() + result[1:] if result else result
      elif mod == "upper":
        result = result.upper()
      elif mod == "lower":
        result = result.lower()
    return result

  @staticmethod
  def _pluralize(phrase: str) -> str:
    """Lightweight English pluralization for common noun phrases."""
    words = phrase.split()
    if not words:
      return phrase
    last = words[-1]
    lower = last.lower()

    irregulars = {
        "mouse": "mice",
        "fox": "foxes",
        "man": "men",
        "woman": "women",
        "child": "children",
        "foot": "feet",
        "tooth": "teeth",
        "person": "people",
        "leaf": "leaves",
        "wolf": "wolves",
        "staff": "staves",
    }
    if lower in irregulars:
      plural = irregulars[lower]
    elif lower.endswith(("s", "x", "z", "ch", "sh")):
      plural = last + "es"
    elif lower.endswith("y") and len(last) > 1 and lower[-2] not in "aeiou":
      plural = last[:-1] + "ies"
    else:
      plural = last + "s"

    words[-1] = plural
    return " ".join(words)

  @staticmethod
  def _clean_prose(text: str) -> str:
    """Normalizes whitespace, punctuation spacing, and sentence capitalization."""
    text = re.sub(r"\s+", " ", text).strip()
    text = re.sub(r"\s+([,.!?;:])", r"\1", text)
    sentences = re.split(r"([.!?]\s+)", text)
    return "".join(
        s[0].upper() + s[1:] if s and s[0].isalpha() else s for s in sentences
    )

  def generate(
      self,
      length: str = "medium",
      theme: Optional[str] = None,
      template: Optional[str] = None,
      extra_exclude_tags: Optional[Set[str]] = None,
      exclude_artists: bool = False,
      group_only: bool = False,
      max_recursion_depth: int = 4,
  ) -> Dict[str, Any]:
    """Generates a prompt from scratch or rerolls vocabulary on an existing template."""
    weighted_themes = self.resolve_themes(theme)
    active_template = (
        template
        if template
        else self.build_template(
            length=length,
            weighted_themes=weighted_themes,
            extra_exclude_tags=extra_exclude_tags,
            exclude_artists=exclude_artists,
            group_only=group_only,
            max_recursion_depth=max_recursion_depth,
        )
    )
    prefer_long = length.lower() == "max"
    prompt, slots_used, tags_used = self.fill_template_with_meta(
        active_template,
        weighted_themes=weighted_themes,
        extra_exclude_tags=extra_exclude_tags,
        exclude_artists=exclude_artists,
        prefer_long_words=prefer_long,
    )

    theme_label = (
        " + ".join(f"{name} ({ratio:.0%})" for name, ratio in weighted_themes)
        if weighted_themes
        else "none"
    )

    return {
        "seed": self.seed,
        "length": length,
        "theme": theme_label,
        "themes_raw": [name for name, _ in weighted_themes],
        "word_count": len(prompt.split()),
        "slots_used": slots_used,
        "tags_used": sorted(set(tags_used)),
        "template": active_template,
        "prompt": prompt,
    }


def export_results(results: List[Dict[str, Any]], output_path: Path) -> None:
  """Exports generated prompts to .txt, .jsonl, or .json based on file extension."""
  ext = output_path.suffix.lower()
  output_path.parent.mkdir(parents=True, exist_ok=True)

  if ext == ".txt":
    with open(output_path, "w", encoding="utf-8") as f:
      for item in results:
        f.write(item["prompt"] + "\n")
  elif ext == ".jsonl":
    with open(output_path, "w", encoding="utf-8") as f:
      for item in results:
        record = {
            "seed": item["seed"],
            "length": item["length"],
            "theme": item["theme"],
            "word_count": item["word_count"],
            "tags_used": item["tags_used"],
            "template": item["template"],
            "prompt": item["prompt"],
        }
        f.write(json.dumps(record, ensure_ascii=False) + "\n")
  elif ext == ".json":
    with open(output_path, "w", encoding="utf-8") as f:
      records = [
          {
              "seed": item["seed"],
              "length": item["length"],
              "theme": item["theme"],
              "word_count": item["word_count"],
              "tags_used": item["tags_used"],
              "template": item["template"],
              "prompt": item["prompt"],
          }
          for item in results
      ]
      json.dump(records, f, indent=2, ensure_ascii=False)
      f.write("\n")
  else:
    raise ValueError(
        f"Unsupported export extension '{ext}'. Use .txt, .jsonl, or .json."
    )


def print_stats(results: List[Dict[str, Any]], use_ansi: bool = False) -> None:
  total = len(results)
  if total == 0:
    return

  word_counts = [r["word_count"] for r in results]
  unique_prompts = len({r["prompt"] for r in results})
  unique_templates = len({r["template"] for r in results})
  over_60 = sum(1 for w in word_counts if w > 60)

  theme_counter: Counter = Counter()
  tag_counter: Counter = Counter()
  slot_counter: Counter = Counter()

  for r in results:
    theme_counter.update(r["themes_raw"] or ["none"])
    tag_counter.update(r["tags_used"])
    slot_counter.update(r["slots_used"])

  c_cyan = "\033[96m" if use_ansi else ""
  c_green = "\033[92m" if use_ansi else ""
  c_yellow = "\033[93m" if use_ansi else ""
  c_magenta = "\033[95m" if use_ansi else ""
  c_bold = "\033[1m" if use_ansi else ""
  c_dim = "\033[2m" if use_ansi else ""
  c_reset = "\033[0m" if use_ansi else ""

  print(f"{c_dim}{'=' * 56}{c_reset}")
  print(f"{c_cyan}{c_bold}BATCH STATISTICS ({total} prompts){c_reset}")
  print(f"{c_dim}{'=' * 56}{c_reset}")
  print(
      f"{c_cyan}Uniqueness  :{c_reset} {c_bold}{unique_prompts}/{total}{c_reset} unique prompts"
      f" ({c_green}{unique_prompts / total:.1%}{c_reset})"
  )
  print(
      f"{c_cyan}Templates   :{c_reset} {c_bold}{unique_templates}/{total}{c_reset} unique structures"
      f" ({c_green}{unique_templates / total:.1%}{c_reset})"
  )
  print(
      f"{c_cyan}Word Count  :{c_reset} min={min(word_counts)}, "
      f"avg={c_bold}{statistics.mean(word_counts):.1f}{c_reset}, "
      f"median={statistics.median(word_counts):.1f}, "
      f"max={max(word_counts)}"
  )
  print(
      f"{c_cyan}Over 60w    :{c_reset} {over_60}/{total} prompts ({over_60 / total:.1%}) exceeded"
      " 60 words"
  )

  print(f"\n{c_magenta}{c_bold}Top Themes Activated:{c_reset}")
  for name, cnt in theme_counter.most_common(10):
    print(f"  - {c_magenta}{name:<26}{c_reset} {cnt:>4} ({cnt / total:.1%})")

  print(f"\n{c_yellow}{c_bold}Top 15 Vocabulary Tags Triggered:{c_reset}")
  for tag, cnt in tag_counter.most_common(15):
    print(f"  - {c_yellow}{tag:<26}{c_reset} {cnt:>4} ({cnt / total:.1%})")

  print(f"\n{c_cyan}{c_bold}Top 10 Grammar Slots Filled:{c_reset}")
  for slot, cnt in slot_counter.most_common(10):
    print(f"  - {c_cyan}{slot:<26}{c_reset} {cnt:>4}")
  print(f"{c_dim}{'=' * 56}{c_reset}")


def save_custom_theme(
    themes_path: Path,
    new_name: str,
    resolved_themes: list[tuple[str, float]],
    all_themes: dict,
    exclude_tags: set[str],
) -> None:
    clean_name = re.sub(r"[^a-zA-Z0-9_-]+", "_", new_name.strip()).strip("_").lower()
    if not clean_name:
        raise ValueError("Invalid --save-theme name.")
    merged_mults: dict[str, float] = {}
    merged_excludes: set[str] = set(exclude_tags)
    for t_name, weight in resolved_themes:
        cfg = all_themes.get(t_name, {})
        for tag, mult in cfg.get("tag_multipliers", {}).items():
            merged_mults[tag] = round(merged_mults.get(tag, 0.0) + float(mult) * float(weight), 3)
        merged_excludes.update(cfg.get("exclude_tags", []))
    merged_excludes -= set(merged_mults.keys())
    all_themes[clean_name] = {
        "tag_multipliers": dict(sorted(merged_mults.items(), key=lambda kv: -kv[1])),
        "exclude_tags": sorted(merged_excludes),
    }
    themes_path.write_text(json.dumps(all_themes, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Saved custom theme '{clean_name}' to {themes_path} ({len(merged_mults)} tag multipliers).", file=sys.stderr)

def main():
  parser = argparse.ArgumentParser(
      description="Grammar-based natural language image prompt builder."
  )
  parser.add_argument(
      "--length",
      choices=["simple", "short", "medium", "long", "max"],
      default="simple",
      help=(
          "Target prompt length tier ('max' expands past 60 words when"
          " possible)."
      ),
  )
  parser.add_argument(
      "--theme",
      type=str,
      default=None,
      help=(
          "Theme name, 'random', 'random:N', or weighted '+'-separated blend"
          " (e.g. 'cyberpunk:0.7+feudal_japan:0.3' or"
          " 'noir_detective+random:0.25')."
      ),
  )
  parser.add_argument(
      "--exclude",
      type=str,
      default=None,
      help=(
          "Comma-separated vocabulary tags to exclude globally (e.g."
          " 'scifi,horror,neon')."
      ),
  )
  parser.add_argument(
      "--group-only",
      action="store_true",
      help="Force multi-person, crowd, or ensemble scene templates.",
  )
  parser.add_argument(
      "--exclude-artists",
      action="store_true",
      help=(
          "Strip grammar templates referencing artist or director name slots"
          " (*_ARTIST, *_DIRECTOR_STYLE)."
      ),
  )
  parser.add_argument(
      "--list-themes",
      action="store_true",
      help="List all available themes from themes.json and exit.",
  )
  parser.add_argument(
      "--seed",
      type=int,
      default=None,
      help="Random seed for reproducible output (defaults to random OS seed).",
  )
  parser.add_argument(
      "--template",
      type=str,
      default=None,
      help=(
          "Lock a previously generated template string and reroll only its"
          " vocabulary."
      ),
  )
  parser.add_argument(
      "--min-words",
      type=int,
      default=None,
      help="Minimum word count filter; regenerates until met.",
  )
  parser.add_argument(
      "--max-words",
      type=int,
      default=None,
      help="Maximum word count filter; regenerates until met.",
  )
  parser.add_argument(
      "--count",
      type=int,
      default=1,
      help="Number of prompts to generate.",
  )
  parser.add_argument(
      "--output",
      type=Path,
      default=None,
      help="Export generated prompts to a .txt, .jsonl, or .json file.",
  )
  parser.add_argument(
      "--stats",
      action="store_true",
      help=(
          "Print summary statistics (word counts, uniqueness, theme & tag"
          " distributions)."
      ),
  )
  parser.add_argument(
      "--clip",
      action="store_true",
      help="Copy generated prompt(s) to the system clipboard.",
  )
  parser.add_argument(
      "--color",
      choices=["auto", "on", "off"],
      default="auto",
      help="ANSI color output for terminal display: auto (default), on, or off.",
  )
  parser.add_argument(
      "--quiet",
      action="store_true",
      help="Suppress printing individual prompts to stdout.",
  )
  parser.add_argument(
      "--grammar",
      type=str,
      default="grammar.json",
      help="Path to grammar JSON.",
  )
  parser.add_argument(
      "--vocab",
      type=str,
      default="vocab.json",
      help="Path to vocabulary JSON.",
  )
  parser.add_argument(
      "--themes",
      type=str,
      default="themes.json",
      help="Path to themes JSON.",
  )

  parser.add_argument("--max-depth", type=int, default=4, help="Maximum recursion depth for nested grammar rules (default: 4).")
  parser.add_argument("--tag-balance", type=float, default=0.55, help="IDF rarity balancing strength for tags (0.0 = off, 1.0 = strong; default: 0.55).")
  parser.add_argument("--save-theme", default=None, help="Save the resolved --theme blend into themes.json under this custom name.")
  parser.add_argument("--sequence", type=int, default=None, help="Generate N connected storyboard frames sharing character, setting, and lighting.")
  parser.add_argument("--daily", action="store_true", help="Generate today's deterministic Prompt of the Day (YYYYMMDD UTC seed).")
  args = parser.parse_args()

  try:
    builder = PromptBuilder(
        grammar_path=args.grammar,
        vocab_path=args.vocab,
        themes_path=args.themes,
        seed=args.seed,
    )

    if getattr(args, "daily", False):
        from datetime import datetime, timezone
        if args.seed is None:
            args.seed = int(datetime.now(timezone.utc).strftime("%Y%m%d"))
        if not args.theme:
            args.theme = "random:2"

    if getattr(args, "sequence", None):
        frames = max(1, int(args.sequence))
        base_seed = args.seed if args.seed is not None else random.randrange(1, 2**32)
        seq_rng = random.Random(base_seed)
        first = builder.generate(
            length="long",
            theme_spec=args.theme,
            exclude_tags=exclude_tags,
            exclude_artists=args.exclude_artists,
            group_only=args.group_only,
            max_recursion_depth=args.max_depth,
            rng=seq_rng,
        )
        theme_label = " + ".join(f"{n} ({w*100:.0f}%)" for n, w in first["themes"])
        print(f"Storyboard Sequence ({frames} frames · seed {base_seed} · {theme_label})")
        for idx in range(frames):
            frame_rng = random.Random(base_seed + idx * 7919)
            out = builder.generate(
                length="long",
                theme_spec="+".join(f"{n}:{w}" for n, w in first["themes"]),
                exclude_tags=exclude_tags,
                exclude_artists=args.exclude_artists,
                group_only=args.group_only,
                max_recursion_depth=args.max_depth,
                rng=frame_rng,
            )
            print(f"  [Frame {idx + 1}/{frames}] {out['prompt']}")
        return

    if args.list_themes:
      print(f"Available themes ({len(builder.themes)}):")
      for name in sorted(builder.themes.keys()):
        print(f"  - {name}")
      sys.exit(0)

    extra_excludes = (
        {t.strip().lower() for t in args.exclude.split(",") if t.strip()}
        if args.exclude
        else None
    )

    results: List[Dict[str, Any]] = []
    attempts = 0
    max_attempts = max(args.count * 25, 250)
    while len(results) < args.count and attempts < max_attempts:
      attempts += 1
      candidate = builder.generate(
          length=args.length,
          theme=args.theme,
          template=args.template,
          extra_exclude_tags=extra_excludes,
          exclude_artists=args.exclude_artists,
          group_only=args.group_only,
          max_recursion_depth=args.max_depth,
      )
      if getattr(args, "save_theme", None):
          t_path = Path(args.themes) if getattr(args, "themes", None) else Path("themes.json")
          save_custom_theme(t_path, args.save_theme, candidate["themes"], builder.themes, exclude_tags)
          args.save_theme = None
      wc = candidate["word_count"]
      if args.min_words is not None and wc < args.min_words:
        continue
      if args.max_words is not None and wc > args.max_words:
        continue
      results.append(candidate)

    if len(results) < args.count:
      print(
          f"Warning: Only matched {len(results)}/{args.count} prompts within "
          f"word window [{args.min_words or 0}..{args.max_words or 'inf'}] after {attempts} attempts.",
          file=sys.stderr,
      )

    suppress_prompts = args.quiet or (
        args.output is not None and args.count > 10
    )

    use_ansi = (
        True
        if args.color == "on"
        else (False if args.color == "off" else sys.stdout.isatty())
    )
    c_cyan = "\033[96m" if use_ansi else ""
    c_green = "\033[92m" if use_ansi else ""
    c_bold = "\033[1m" if use_ansi else ""
    c_reset = "\033[0m" if use_ansi else ""

    no_color_env = bool(os.environ.get("NO_COLOR"))
    use_ansi = (
        True
        if getattr(args, "color", "auto") == "on"
        else (False if (getattr(args, "color", "auto") == "off" or no_color_env) else sys.stdout.isatty())
    )
    c_cyan = "\033[96m" if use_ansi else ""
    c_green = "\033[92m" if use_ansi else ""
    c_yellow = "\033[93m" if use_ansi else ""
    c_magenta = "\033[95m" if use_ansi else ""
    c_dim = "\033[2m" if use_ansi else ""
    c_bold = "\033[1m" if use_ansi else ""
    c_reset = "\033[0m" if use_ansi else ""

    if not suppress_prompts:
      for i, result in enumerate(results):
        if args.count > 1:
          print(f"{c_cyan}{c_bold}=== Prompt {i + 1} ==={c_reset}")
        colored_template = (
            re.sub(
                r"(\{[A-Z0-9_]+(?:\.[a-z]+)*\})",
                lambda m: f"{c_yellow}{m.group(1)}{c_reset}{c_dim}",
                result["template"],
            )
            if use_ansi
            else result["template"]
        )
        print(f"{c_cyan}Seed     :{c_reset} {result['seed']}")
        print(f"{c_cyan}Theme    :{c_reset} {c_magenta}{result['theme']}{c_reset}")
        print(f"{c_cyan}Words    :{c_reset} {result['word_count']}")
        print(f"{c_cyan}Template :{c_reset} {c_dim}{colored_template}{c_reset}")
        print(f"{c_green}{c_bold}Prompt   :{c_reset} {c_green}{result['prompt']}{c_reset}\n")

    if args.clip and results:
      joined_prompts = "\n\n".join(r["prompt"] for r in results)
      copied = False
      for cmd in (
          ["pbcopy"],
          ["wl-copy"],
          ["xclip", "-selection", "clipboard"],
          ["xsel", "--clipboard", "--input"],
      ):
        if shutil.which(cmd[0]):
          try:
            subprocess.run(cmd, input=joined_prompts.encode("utf-8"), check=True)
            print(f"Copied {len(results)} prompt(s) to clipboard via {cmd[0]}.")
            copied = True
            break
          except Exception:
            pass
      if not copied:
        print("Warning: --clip requested, but no clipboard utility (pbcopy/wl-copy/xclip/xsel) was found.", file=sys.stderr)

    if args.output:
      export_results(results, args.output)
      print(f"Exported {len(results)} prompts to {args.output}")

    if args.stats:
      print_stats(results, use_ansi=use_ansi)

  except (FileNotFoundError, KeyError, ValueError, RuntimeError) as exc:
    print(f"Error: {exc}", file=sys.stderr)
    sys.exit(1)


if __name__ == "__main__":
  main()
