#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-fast}"
BIN="./target/release-fast/promptgen"

if [[ "$MODE" == "--build" ]] || [[ "$MODE" == "--install" ]] || [[ ! -x "$BIN" ]]; then
  echo "=== Building release binary ($BIN) ==="
  cargo build --profile release-fast --features arc-str
fi

echo "=== Stress-checking 1,000 Rust prompts across all 5 tiers ==="
python3 - << 'PY'
import re, subprocess

tiers = ["simple", "short", "medium", "long", "max"]
unexpanded = re.compile(r"<[A-Z0-9_][^>]*>|\{[A-Z0-9_][^}]*\}")
total_leaks = 0

for t in tiers:
    # 20 random:2 blends + 180 fast cached blend prompts per tier = 1,000 total prompts in < 0.5s
    out1 = subprocess.check_output(
        ["./target/release-fast/promptgen", "generate", "--theme", "random:2", "--length", t, "--count", "20", "--color", "off"],
        text=True,
    )
    out2 = subprocess.check_output(
        ["./target/release-fast/promptgen", "generate", "--theme", "cyberpunk:0.7+feudal_japan:0.3", "--length", t, "--count", "180", "--color", "off"],
        text=True,
    )
    prompt_lines = "\n".join(
        line.split(":", 1)[1] for line in (out1 + "\n" + out2).splitlines()
        if line.lstrip().startswith("Prompt   :")
    )
    leaks = unexpanded.findall(prompt_lines)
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
    python3 scripts/build_manpage.py README.md dist/man/promptgen.1 && mkdir -p dist/completions && ./target/release-fast/promptgen completions bash > dist/completions/promptgen.bash && ./target/release-fast/promptgen completions zsh > dist/completions/_promptgen && ./target/release-fast/promptgen completions fish > dist/completions/promptgen.fish && python3 scripts/build_termux_deb.py --binary target/release-fast/promptgen
    pkg install -y ./dist/*termux*.deb
  else
    make rust-install-arc
  fi
fi
