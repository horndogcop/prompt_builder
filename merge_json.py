import argparse
import json
import sys
from pathlib import Path
from typing import Any, Dict, List


def load_json(path: Path) -> Dict[str, Any]:
  with open(path, "r", encoding="utf-8") as f:
    data = json.load(f)
  if not isinstance(data, dict):
    raise ValueError(f"Expected top-level JSON object in {path}")
  return data


def save_json(path: Path, data: Dict[str, Any]) -> None:
  with open(path, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2, ensure_ascii=False)
    f.write("\n")


def merge_vocab(
    base: Dict[str, List[Dict[str, Any]]],
    patch: Dict[str, List[Dict[str, Any]]],
    overwrite: bool = False,
) -> Dict[str, int]:
  """Merges vocabulary lists by slot, deduplicating case-insensitively on 'value'."""
  stats = {"added": 0, "updated": 0, "skipped": 0}

  for slot, entries in patch.items():
    if slot not in base:
      base[slot] = []

    index_by_val = {
        item["value"].strip().lower(): idx
        for idx, item in enumerate(base[slot])
        if "value" in item
    }

    for entry in entries:
      norm_val = entry["value"].strip().lower()
      if norm_val in index_by_val:
        if overwrite:
          base[slot][index_by_val[norm_val]] = entry
          stats["updated"] += 1
        else:
          # Merge any new tags into the existing entry without overwriting weights
          existing = base[slot][index_by_val[norm_val]]
          existing_tags = set(existing.get("tags", []))
          new_tags = set(entry.get("tags", []))
          if new_tags - existing_tags:
            existing["tags"] = sorted(existing_tags | new_tags)
            stats["updated"] += 1
          else:
            stats["skipped"] += 1
      else:
        base[slot].append(entry)
        index_by_val[norm_val] = len(base[slot]) - 1
        stats["added"] += 1

  return stats


def merge_themes(
    base: Dict[str, Dict[str, Any]],
    patch: Dict[str, Dict[str, Any]],
    overwrite: bool = False,
) -> Dict[str, int]:
  """Merges theme definitions by theme key."""
  stats = {"added": 0, "updated": 0, "skipped": 0}

  for theme_key, config in patch.items():
    if theme_key not in base:
      base[theme_key] = config
      stats["added"] += 1
    elif overwrite:
      base[theme_key] = config
      stats["updated"] += 1
    else:
      stats["skipped"] += 1

  return stats


def main():
  parser = argparse.ArgumentParser(
      description="Merge and deduplicate vocab.json or themes.json expansion files."
  )
  parser.add_argument(
      "base", type=Path, help="Target base JSON file (e.g., vocab.json)"
  )
  parser.add_argument(
      "patches",
      type=Path,
      nargs="+",
      help="One or more expansion JSON files to merge in",
  )
  parser.add_argument(
      "--type",
      choices=["auto", "vocab", "themes"],
      default="auto",
      help="Schema type (auto-detected from filename/structure by default)",
  )
  parser.add_argument(
      "--overwrite",
      action="store_true",
      help="Overwrite existing entries/themes instead of preserving base values",
  )
  parser.add_argument(
      "--dry-run",
      action="store_true",
      help="Preview merge counts without modifying the base file",
  )

  args = parser.parse_args()

  try:
    base_data = load_json(args.base)

    # Auto-detect whether this is a vocab file (lists of dicts) or themes file (dict of dicts)
    schema_type = args.type
    if schema_type == "auto":
      first_val = next(iter(base_data.values()), None)
      if isinstance(first_val, list):
        schema_type = "vocab"
      elif isinstance(first_val, dict):
        schema_type = "themes"
      else:
        schema_type = "themes" if "theme" in args.base.name.lower() else "vocab"

    total_stats = {"added": 0, "updated": 0, "skipped": 0}

    for patch_path in args.patches:
      patch_data = load_json(patch_path)
      if schema_type == "vocab":
        stats = merge_vocab(base_data, patch_data, overwrite=args.overwrite)
      else:
        stats = merge_themes(base_data, patch_data, overwrite=args.overwrite)

      for k in total_stats:
        total_stats[k] += stats[k]

    if not args.dry_run:
      save_json(args.base, base_data)

    mode_label = "[DRY RUN] " if args.dry_run else ""
    print(f"{mode_label}Merged into {args.base} ({schema_type} mode):")
    print(f"  Added   : {total_stats['added']}")
    print(f"  Updated : {total_stats['updated']}")
    print(f"  Skipped : {total_stats['skipped']}")

    if schema_type == "vocab":
      total_items = sum(len(v) for v in base_data.values())
      print(f"  Total entries across {len(base_data)} slots: {total_items}")
    else:
      print(f"  Total themes: {len(base_data)}")

  except (FileNotFoundError, json.JSONDecodeError, ValueError) as exc:
    print(f"Error: {exc}", file=sys.stderr)
    sys.exit(1)


if __name__ == "__main__":
  main()
