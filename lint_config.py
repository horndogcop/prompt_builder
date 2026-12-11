import argparse
import json
from pathlib import Path
import re
import sys
from typing import Any, Dict, List, Set, Tuple

RULE_PATTERN = re.compile(r"<([A-Z0-9_]+)>")
SLOT_PATTERN = re.compile(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}")
VALID_MODIFIERS = {"plural", "article", "cap", "upper", "lower"}
REQUIRED_START_RULES = {
    "PROMPT_SIMPLE", "PROMPT_SHORT",
    "PROMPT_MEDIUM",
    "PROMPT_LONG",
    "PROMPT_MAX",
}

def load_json(path: Path) -> Dict[str, Any]:
  with open(path, "r", encoding="utf-8") as f:
    data = json.load(f)
  if not isinstance(data, dict):
    raise ValueError(f"{path} must contain a top-level JSON object.")
  return data

def find_terminating_rules(grammar: Dict[str, Any]) -> Set[str]:
  """Inductively finds all grammar rules that have at least one finite base-case path."""
  terminating: Set[str] = set()
  changed = True

  while changed:
    changed = False
    for rule_name, branches in grammar.items():
      if rule_name in terminating or not isinstance(branches, list):
        continue

      for branch in branches:
        if not isinstance(branch, dict) or "pattern" not in branch:
          continue
        if float(branch.get("weight", 1.0)) <= 0:
          continue

        sub_rules = {
            m.group(1) for m in RULE_PATTERN.finditer(branch["pattern"])
        }
        # A branch terminates if it has no sub-rules or all its sub-rules terminate
        if all(sr in terminating for sr in sub_rules):
          terminating.add(rule_name)
          changed = True
          break

  return terminating

def lint_configs(
    grammar: Dict[str, Any],
    vocab: Dict[str, Any],
    themes: Dict[str, Any],
) -> Tuple[List[str], List[str]]:
  errors: List[str] = []
  warnings: List[str] = []

  missing_starts = REQUIRED_START_RULES - set(grammar.keys())
  for rule in sorted(missing_starts):
    errors.append(f"[grammar] Missing required start rule: <{rule}>")

  referenced_rules: Set[str] = set(REQUIRED_START_RULES)
  referenced_slots: Set[str] = set()
  adjacency: Dict[str, Set[str]] = {r: set() for r in grammar}

  for rule_name, branches in grammar.items():
    if not isinstance(branches, list) or not branches:
      errors.append(f"[grammar] Rule <{rule_name}> must be a non-empty list.")
      continue

    total_weight = 0.0
    seen_patterns: Set[str] = set()

    for idx, branch in enumerate(branches):
      if not isinstance(branch, dict) or "pattern" not in branch:
        errors.append(f"[grammar] <{rule_name}>[{idx}] missing 'pattern' key.")
        continue

      pattern = branch["pattern"]
      weight = float(branch.get("weight", 1.0))
      total_weight += max(0.0, weight)

      if weight <= 0:
        warnings.append(
            f"[grammar] <{rule_name}>[{idx}] has non-positive weight"
            f" ({weight})."
        )

      if pattern in seen_patterns:
        warnings.append(
            f'[grammar] Duplicate pattern in <{rule_name}>: "{pattern}"'
        )
      seen_patterns.add(pattern)

      for match in RULE_PATTERN.finditer(pattern):
        target_rule = match.group(1)
        referenced_rules.add(target_rule)
        adjacency.setdefault(rule_name, set()).add(target_rule)
        if target_rule not in grammar:
          errors.append(
              f"[grammar] <{rule_name}> references undefined rule"
              f" <{target_rule}>."
          )

      for match in SLOT_PATTERN.finditer(pattern):
        slot_name = match.group(1)
        raw_mods = match.group(2)
        referenced_slots.add(slot_name)

        if slot_name not in vocab:
          errors.append(
              f"[grammar] <{rule_name}> references undefined slot"
              f" {{{slot_name}}}."
          )

        mods = [m for m in raw_mods.split(".") if m]
        for mod in mods:
          if mod not in VALID_MODIFIERS:
            errors.append(
                f"[grammar] <{rule_name}> uses unknown modifier '.{mod}' on"
                f" {{{slot_name}}}."
            )

    if total_weight <= 0:
      errors.append(
          f"[grammar] Rule <{rule_name}> has zero total weight across all"
          " branches."
      )

  # Inductively verify base cases for recursive grammar rules
  terminating_rules = find_terminating_rules(grammar)
  non_terminating = set(grammar.keys()) - terminating_rules

  if non_terminating:
    visiting: Set[str] = set()
    visited: Set[str] = set()
    reported_cycles: Set[str] = set()

    def dfs(node: str, trail: List[str]) -> None:
      visiting.add(node)
      for neighbor in adjacency.get(node, ()):
        if neighbor in visiting:
          cycle_start = trail.index(neighbor)
          cycle_nodes = trail[cycle_start:]
          if any(n in non_terminating for n in cycle_nodes):
            cycle_str = " -> ".join(cycle_nodes + [neighbor])
            if cycle_str not in reported_cycles:
              reported_cycles.add(cycle_str)
              errors.append(
                  f"[grammar] Unbounded recursive cycle (no terminating base"
                  f" case): {cycle_str}"
              )
        elif neighbor not in visited and neighbor in grammar:
          dfs(neighbor, trail + [neighbor])
      visiting.remove(node)
      visited.add(node)

    for rule_name in sorted(non_terminating):
      if rule_name not in visited:
        dfs(rule_name, [rule_name])

  all_vocab_tags: Set[str] = set()

  for slot_name, entries in vocab.items():
    if not isinstance(entries, list) or not entries:
      errors.append(f"[vocab] Slot {{{slot_name}}} must be a non-empty list.")
      continue

    seen_values: Set[str] = set()
    total_weight = 0.0

    for idx, entry in enumerate(entries):
      if not isinstance(entry, dict) or "value" not in entry:
        errors.append(f"[vocab] {{{slot_name}}}[{idx}] missing 'value' key.")
        continue

      val = entry["value"].strip()
      norm_val = val.lower()
      weight = float(entry.get("weight", 1.0))
      total_weight += max(0.0, weight)

      if not val:
        errors.append(
            f"[vocab] {{{slot_name}}}[{idx}] has an empty string value."
        )
      if norm_val in seen_values:
        warnings.append(f'[vocab] Duplicate value in {{{slot_name}}}: "{val}"')
      seen_values.add(norm_val)

      if weight <= 0:
        warnings.append(
            f'[vocab] {{{slot_name}}}["{val}"] has non-positive weight'
            f" ({weight})."
        )

      tags = entry.get("tags", [])
      if not isinstance(tags, list):
        errors.append(
            f'[vocab] {{{slot_name}}}["{val}"] \'tags\' must be a list.'
        )
      else:
        all_vocab_tags.update(tags)

    if total_weight <= 0:
      errors.append(f"[vocab] Slot {{{slot_name}}} has zero total weight.")

  for theme_name, config in themes.items():
    if not isinstance(config, dict):
      errors.append(f"[themes] Theme '{theme_name}' must be a JSON object.")
      continue

    multipliers = config.get("tag_multipliers", {})
    boosted_in_theme: Set[str] = set()
    if not isinstance(multipliers, dict):
      errors.append(
          f"[themes] '{theme_name}.tag_multipliers' must be an object."
      )
    else:
      for tag, mult in multipliers.items():
        boosted_in_theme.add(tag)
        if tag not in all_vocab_tags:
          warnings.append(
              f"[themes] Theme '{theme_name}' boosts tag '{tag}', which does"
              " not appear in vocab.json."
          )
        if float(mult) < 0:
          errors.append(
              f"[themes] Theme '{theme_name}' has negative multiplier ({mult})"
              f" for tag '{tag}'."
          )

    exclude_tags = config.get("exclude_tags", [])
    if not isinstance(exclude_tags, list):
      errors.append(
          f"[themes] '{theme_name}.exclude_tags' must be a list of tag strings."
      )
    else:
      for ex_tag in exclude_tags:
        if ex_tag not in all_vocab_tags:
          warnings.append(
              f"[themes] Theme '{theme_name}' excludes tag '{ex_tag}', which"
              " does not appear in vocab.json."
          )
        if ex_tag in boosted_in_theme:
          errors.append(
              f"[themes] Theme '{theme_name}' both boosts and excludes tag"
              f" '{ex_tag}'."
          )

    overrides = config.get("rule_overrides", {})
    if not isinstance(overrides, dict):
      errors.append(
          f"[themes] '{theme_name}.rule_overrides' must be an object."
      )
    else:
      for rule_key, branches in overrides.items():
        if rule_key not in grammar:
          warnings.append(
              f"[themes] Theme '{theme_name}' overrides <{rule_key}>, which is"
              " not in base grammar.json."
          )
        for idx, branch in enumerate(branches):
          pattern = branch.get("pattern", "")
          for match in RULE_PATTERN.finditer(pattern):
            target_rule = match.group(1)
            referenced_rules.add(target_rule)
            if target_rule not in grammar and target_rule not in overrides:
              errors.append(
                  f"[themes] '{theme_name}' override <{rule_key}> references"
                  f" undefined <{target_rule}>."
              )
          for match in SLOT_PATTERN.finditer(pattern):
            slot_name = match.group(1)
            raw_mods = match.group(2)
            referenced_slots.add(slot_name)
            if slot_name not in vocab:
              errors.append(
                  f"[themes] '{theme_name}' override <{rule_key}> references"
                  f" undefined {{{slot_name}}}."
              )
            for mod in [m for m in raw_mods.split(".") if m]:
              if mod not in VALID_MODIFIERS:
                errors.append(
                    f"[themes] '{theme_name}' override uses unknown modifier"
                    f" '.{mod}'."
                )

  for rule_name in sorted(set(grammar.keys()) - referenced_rules):
    warnings.append(f"[grammar] Unused rule <{rule_name}> is never referenced.")

  for slot_name in sorted(set(vocab.keys()) - referenced_slots):
    warnings.append(
        f"[vocab] Unused slot {{{slot_name}}} is never referenced in grammar or"
        " themes."
    )

  return errors, warnings

def main():
  parser = argparse.ArgumentParser(
      description="Lint and validate grammar.json, vocab.json, and themes.json."
  )
  parser.add_argument(
      "--grammar",
      type=Path,
      default=Path("grammar.json"),
      help="Path to grammar JSON.",
  )
  parser.add_argument(
      "--vocab",
      type=Path,
      default=Path("vocab.json"),
      help="Path to vocabulary JSON.",
  )
  parser.add_argument(
      "--themes",
      type=Path,
      default=Path("themes.json"),
      help="Path to themes JSON.",
  )
  parser.add_argument(
      "--strict",
      action="store_true",
      help="Exit with non-zero status code if warnings are found.",
  )

  args = parser.parse_args()

  try:
    grammar = load_json(args.grammar)
    vocab = load_json(args.vocab)
    themes = load_json(args.themes) if args.themes.exists() else {}
  except (FileNotFoundError, json.JSONDecodeError, ValueError) as exc:
    print(f"Fatal: {exc}", file=sys.stderr)
    sys.exit(1)

  errors, warnings = lint_configs(grammar, vocab, themes)

  total_vocab = sum(len(v) for v in vocab.values() if isinstance(v, list))
    bare_token_re = re.compile(r"(?<![<\{A-Z0-9_])([A-Z][A-Z0-9_]{3,})(?![>\}A-Z0-9_])")
    for r_name, branches in grammar.items():
        for b in branches:
            for m in bare_token_re.finditer(b.get("pattern", "")):
                tok = m.group(1)
                if tok in grammar:
                    errors.append(f"[grammar] Rule <{r_name}> has unbracketed rule name '{tok}'")
                elif tok in vocab:
                    errors.append(f"[grammar] Rule <{r_name}> has unbracketed slot name '{tok}'")
    all_v_tags = {t for entries in vocab.values() for e in entries for t in e.get('tags', [])}
  all_t_tags = {t for cfg in themes.values() for t in cfg.get('tag_multipliers', {})} | {t for cfg in themes.values() for t in cfg.get('exclude_tags', [])}
  for ut in sorted(all_v_tags - all_t_tags):
      warnings.append(f"[tags] Tag '{ut}' in vocab.json is never referenced in themes.json")
  print(
      f"Audited {len(grammar)} grammar rules, {total_vocab} vocab entries "
      f"({len(vocab)} slots), and {len(themes)} themes.\n"
  )

  if errors:
    print(f"ERRORS ({len(errors)}):")
    for err in errors:
      print(f"  [ERROR] {err}")
    print()

  if warnings:
    print(f"WARNINGS ({len(warnings)}):")
    for warn in warnings:
      print(f"  [WARN]  {warn}")
    print()

  if not errors and not warnings:
    print("All checks passed with 0 errors and 0 warnings.")

  if errors or (args.strict and warnings):
    sys.exit(1)

if __name__ == "__main__":
  main()
