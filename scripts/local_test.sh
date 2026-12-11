#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-fast}"
BIN="./target/release/promptgen"

# Build only if the binary doesn't exist yet or you explicitly pass --build / --install
if [[ "$MODE" == "--build" ]] || [[ "$MODE" == "--install" ]] || [[ ! -x "$BIN" ]]; then
  echo "=== Building release binary ($BIN) ==="
  cargo build --release --features arc-str
fi

echo "=== Stress-checking 1,000 Rust prompts across all 5 tiers (< 0.3s) ==="
python3 - << 'PY'
import re, subprocess

tiers = ["simple", "short", "medium", "long", "max"]
unexpanded = re.compile(r"<[A-Z0-9_][^>]*>|\{[A-Z0-9_][^}]*\}")
total_leaks = 0

for t in tiers:
    out = subprocess.check_output(
        ["./target/release/promptgen", "generate", "--theme", "random:2", "--length", t, "--count", "200", "--color", "off"],
        text=True,
    )
    leaks = unexpanded.findall(out)
    total_leaks += len(leaks)
    if leaks:
        print(f"  LEAK in {t}: {leaks[:5]}")

assert total_leaks == 0, f"Found {total_leaks} unexpanded token leaks!"
print("  1,000 Rust prompts verified across simple/short/medium/long/max — 0 unexpanded tokens.")
PY

"$BIN" generate --theme random:2 --length simple --count 25 --stats

if [[ "$MODE" == "--install" ]]; then
  echo "=== Installing updated Termux package / binary ==="
  if command -v pkg >/dev/null 2>&1; then
    make termux-pkg
    pkg install -y ./dist/*termux*.deb
  else
    make rust-install-arc
  fi
fi
