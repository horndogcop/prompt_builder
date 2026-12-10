import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import sys
from typing import Any, Dict, List, Set

RULE_PATTERN = re.compile(r"<([A-Z0-9_]+)>")
SLOT_PATTERN = re.compile(r"\{([A-Z0-9_]+)((?:\.[a-z]+)*)\}")

def load_json(path: Path) -> Dict[str, Any]:
  with open(path, "r", encoding="utf-8") as f:
    return json.load(f)

def audit(
    vocab_path: Path,
    themes_path: Path,
    grammar_path: Path,
    min_tag_count: int = 12,
    min_theme_boosts: int = 3,
    min_slot_size: int = 8,
    min_theme_hits: int = 25,
) -> None:
  vocab = load_json(vocab_path)
  themes = load_json(themes_path) if themes_path.exists() else {}
  grammar = load_json(grammar_path) if grammar_path.exists() else {}

  tag_counts: Counter = Counter()
  tag_slots: Dict[str, Set[str]] = defaultdict(set)
  untagged_entries: List[str] = []
  small_slots: List[tuple[str, int]] = []

  total_entries = 0
  for slot, entries in vocab.items():
    total_entries += len(entries)
    if len(entries) < min_slot_size:
      small_slots.append((slot, len(entries)))

    for entry in entries:
      tags = entry.get("tags", [])
      if not tags:
        untagged_entries.append(f"{{{slot}}} -> \"{entry.get('value', '')}\"")
      for tag in tags:
        tag_counts[tag] += 1
        tag_slots[tag].add(slot)

  theme_boost_counts: Counter = Counter()
  theme_exclude_counts: Counter = Counter()
  theme_boost_weight_sum: Counter = Counter()

  for cfg in themes.values():
    for tag, mult in cfg.get("tag_multipliers", {}).items():
      theme_boost_counts[tag] += 1
      theme_boost_weight_sum[tag] += float(mult)
    theme_exclude_counts.update(cfg.get("exclude_tags", []))

  all_known_tags = (
      set(tag_counts.keys())
      | set(theme_boost_counts.keys())
      | set(theme_exclude_counts.keys())
  )

  print("=" * 72)
  print("VOCABULARY, TAG USAGE & THEME COVERAGE AUDIT")
  print(
      f"Slots: {len(vocab)} | Vocab Entries: {total_entries} | "
      f"Unique Tags: {len(all_known_tags)} | Themes: {len(themes)}"
  )
  print("=" * 72)

  # 1. Underrepresented Tags in Vocab
  underrep = sorted(
      [(tag, tag_counts[tag]) for tag in all_known_tags if tag_counts[tag] < min_tag_count],
      key=lambda x: (x[1], x[0]),
  )
  print(f"\n1. UNDERREPRESENTED TAGS IN VOCAB (< {min_tag_count} entries): {len(underrep)} found")
  if underrep:
    print(f"   {'TAG':<22} {'VOCAB':>6} {'SLOTS':>6} {'BOOSTED_BY':>11} {'EXCLUDED_BY':>12}")
    for tag, count in underrep:
      print(
          f"   {tag:<22} {count:>6} {len(tag_slots[tag]):>6} "
          f"{theme_boost_counts[tag]:>11} {theme_exclude_counts[tag]:>12}"
      )
  else:
    print("   None! Every tag meets the minimum vocabulary threshold.")

  # 2. Underused Tags Across Themes (low boost/exclude utilization)
  underused_in_themes = sorted(
      [
          (
              tag,
              theme_boost_counts[tag],
              theme_exclude_counts[tag],
              tag_counts[tag],
          )
          for tag in all_known_tags
          if theme_boost_counts[tag] < min_theme_boosts
      ],
      key=lambda x: (x[1], x[2], -x[3], x[0]),
  )
  print(
      f"\n2. UNDERUSED TAGS IN THEMES (< {min_theme_boosts} theme boosts): "
      f"{len(underused_in_themes)} found"
  )
  if underused_in_themes:
    print(f"   {'TAG':<22} {'BOOSTED_BY':>11} {'EXCLUDED_BY':>12} {'VOCAB_SUPPLY':>13}")
    for tag, boosts, excludes, supply in underused_in_themes:
      print(f"   {tag:<22} {boosts:>11} {excludes:>12} {supply:>13}")
  else:
    print("   None! All tags are actively boosted across themes.")

  # 3. High-Supply / Low-Demand Tags (plenty of vocab, rarely boosted)
  high_supply_low_demand = sorted(
      [
          (tag, tag_counts[tag], theme_boost_counts[tag])
          for tag in tag_counts
          if tag_counts[tag] >= 15 and theme_boost_counts[tag] <= 2
      ],
      key=lambda x: (-x[1], x[2], x[0]),
  )
  print(
      "\n3. HIGH-SUPPLY / LOW-DEMAND TAGS (>= 15 vocab entries, <= 2 theme boosts): "
      f"{len(high_supply_low_demand)} found"
  )
  for tag, supply, boosts in high_supply_low_demand:
    print(f"   - {tag:<22} {supply:>3} vocab entries, boosted by only {boosts} theme(s)")

  # 4. Narrowly Distributed Tags (present in <= 2 slots)
  narrow_tags = sorted(
      [(tag, len(slots), tag_counts[tag]) for tag, slots in tag_slots.items() if len(slots) <= 2],
      key=lambda x: (x[1], x[2], x[0]),
  )
  print(f"\n4. NARROWLY DISTRIBUTED TAGS (present in <= 2 slots): {len(narrow_tags)} found")
  for tag, slot_cnt, entry_cnt in narrow_tags[:20]:
    slots_list = ", ".join(sorted(tag_slots[tag]))
    print(f"   - {tag:<22} ({entry_cnt:>2} entries across {slot_cnt} slot(s): {slots_list})")

  # 5. Thin Vocabulary Slots
  small_slots.sort(key=lambda x: x[1])
  print(f"\n5. THIN VOCABULARY SLOTS (< {min_slot_size} entries): {len(small_slots)} found")
  for slot, count in small_slots:
    print(f"   - {{{slot}}}: {count} entries")

  # 6. Starved Themes
  starved_themes: List[tuple[str, int, int]] = []
  for theme_name, cfg in themes.items():
    boosted = set(cfg.get("tag_multipliers", {}).keys())
    excluded = set(cfg.get("exclude_tags", []))
    matched_entries = 0
    surviving_entries = 0

    for entries in vocab.values():
      for entry in entries:
        etags = set(entry.get("tags", []))
        if not (etags & excluded):
          surviving_entries += 1
          if etags & boosted:
            matched_entries += 1

    if matched_entries < min_theme_hits:
      starved_themes.append((theme_name, matched_entries, surviving_entries))

  starved_themes.sort(key=lambda x: x[1])
  print(f"\n6. LOW-DENSITY THEMES (< {min_theme_hits} matching vocab entries): {len(starved_themes)} found")
  for name, hits, surviving in starved_themes[:20]:
    print(f"   - {name:<32} {hits:>3} boosted matches ({surviving} surviving entries)")

  # 7. Underused Grammar Rules & Vocab Slots (referenced <= 1 time across grammar + themes)
  if grammar:
    rule_refs: Counter = Counter()
    slot_refs: Counter = Counter()

    all_patterns: List[str] = []
    for branches in grammar.values():
      for b in branches:
        all_patterns.append(b.get("pattern", ""))
    for cfg in themes.values():
      for branches in cfg.get("rule_overrides", {}).values():
        for b in branches:
          all_patterns.append(b.get("pattern", ""))

    for pat in all_patterns:
      rule_refs.update(m.group(1) for m in RULE_PATTERN.finditer(pat))
      slot_refs.update(m.group(1) for m in SLOT_PATTERN.finditer(pat))

    start_rules = {"PROMPT_SHORT", "PROMPT_MEDIUM", "PROMPT_LONG", "PROMPT_MAX"}
    underused_rules = sorted(
        [(r, rule_refs[r]) for r in grammar if r not in start_rules and rule_refs[r] <= 1],
        key=lambda x: (x[1], x[0]),
    )
    underused_slots = sorted(
        [(s, slot_refs[s], len(vocab[s])) for s in vocab if slot_refs[s] <= 1],
        key=lambda x: (x[1], x[0]),
    )

    print(f"\n7. UNDERUSED GRAMMAR RULES (referenced <= 1 time): {len(underused_rules)} found")
    for r, cnt in underused_rules:
      print(f"   - <{r}>: referenced {cnt} time(s)")

    print(f"\n8. UNDERUSED VOCAB SLOTS IN GRAMMAR (referenced <= 1 time): {len(underused_slots)} found")
    for s, cnt, size in underused_slots:
      print(f"   - {{{s}}}: referenced {cnt} time(s) ({size} entries available)")

  # 9. Untagged Entries
  print(f"\n9. UNTAGGED VOCAB ENTRIES: {len(untagged_entries)} found")
  for item in untagged_entries[:15]:
    print(f"   - {item}")

  print("\n" + "=" * 72)

def main() -> None:
  parser = argparse.ArgumentParser(
      description="Audit tag density, underused tags, slot depth, and theme coverage."
  )
  parser.add_argument("--vocab", type=Path, default=Path("vocab.json"))
  parser.add_argument("--themes", type=Path, default=Path("themes.json"))
  parser.add_argument("--grammar", type=Path, default=Path("grammar.json"))
  parser.add_argument(
      "--min-tag-count",
      type=int,
      default=12,
      help="Flag tags with fewer than N total vocab entries (default: 12).",
  )
  parser.add_argument(
      "--min-theme-boosts",
      type=int,
      default=4,
      help="Flag tags boosted by fewer than N themes (default: 4).",
  )
  parser.add_argument(
      "--min-slot-size",
      type=int,
      default=8,
      help="Flag vocab slots with fewer than N entries (default: 8).",
  )
  parser.add_argument(
      "--min-theme-hits",
      type=int,
      default=25,
      help="Flag themes whose boosted tags match fewer than N vocab entries (default: 25).",
  )
  args = parser.parse_args()

  try:
    audit(
        vocab_path=args.vocab,
        themes_path=args.themes,
        grammar_path=args.grammar,
        min_tag_count=args.min_tag_count,
        min_theme_boosts=args.min_theme_boosts,
        min_slot_size=args.min_slot_size,
        min_theme_hits=args.min_theme_hits,
    )
  except (FileNotFoundError, json.JSONDecodeError) as exc:
    print(f"Error: {exc}", file=sys.stderr)
    sys.exit(1)

if __name__ == "__main__":
  main()
