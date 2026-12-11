#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-fast}"

echo "=== [1/3] Linting grammar, vocab & themes (< 0.2s) ==="
python3 lint_config.py --strict

echo "=== [2/3] Stress-checking 250 prompts across all 5 tiers (< 1s) ==="
python3 - << 'PY'
import re, subprocess

tiers = ["simple", "short", "medium", "long", "max"]
unexpanded = re.compile(r"<[A-Z0-9_][^>]*>|\{[A-Z0-9_][^}]*\}")
total_leaks = 0

for t in tiers:
    out = subprocess.check_output(
        ["python3", "prompt_builder.py", "--theme", "random:2", "--length", t, "--count", "50", "--color", "off"],
        text=True,
    )
    leaks = unexpanded.findall(out)
    total_leaks += len(leaks)
    if leaks:
        print(f"  LEAK in {t}: {leaks[:5]}")

assert total_leaks == 0, f"Found {total_leaks} unexpanded token leaks!"
print("  250 prompts verified across simple/short/medium/long/max — 0 unexpanded tokens.")
PY

BIN="target/release/promptgen"
if [[ "$MODE" == "--build" ]] || [[ "$MODE" == "--install" ]] || [[ ! -x "$BIN" ]]; then
  echo "=== [3/3] Compiling release binary (target/release/promptgen) ==="
  cargo build --release --features arc-str
else
  echo "=== [3/3] Using existing compiled binary ($BIN) ==="
fi

if [[ -x "$BIN" ]]; then
  "$BIN" generate --theme random:2 --length simple --count 25 --stats
fi

if [[ "$MODE" == "--install" ]]; then
  echo "=== Installing updated Termux package / binary ==="
  if command -v pkg >/dev/null 2>&1; then
    make termux-pkg
    pkg install -y ./dist/*termux*.deb
  else
    make rust-install-arc
  fi
fi
