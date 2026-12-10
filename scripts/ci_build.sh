#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-all}"
VER=$(grep -m1 '^version' Cargo.toml | cut -d '"' -f2)

echo "=== PromptGen Local CI Builder (v${VER}) | Mode: ${MODE} ==="

run_validate() {
  echo "--- [1/6] Validating JSON configs & Python suite ---"
  python3 lint_config.py --strict
  python3 audit_coverage.py
  python3 prompt_builder.py --theme random:2 --length long --count 25 --stats
}

run_native() {
  echo "--- [2/6] Running Rust tests & native release build ---"
  cargo test --release --features arc-str
  cargo build --release --features arc-str
  ./target/release/promptgen --embedded generate --theme random:2 --length long --count 10 --stats

  mkdir -p dist/completions dist/man
  ./target/release/promptgen completions bash > dist/completions/promptgen.bash
  ./target/release/promptgen completions zsh > dist/completions/_promptgen
  ./target/release/promptgen completions fish > dist/completions/promptgen.fish
  python3 scripts/build_manpage.py README.md dist/man/promptgen.1
}

run_linux_cross() {
  echo "--- [3/6] Building Linux targets (x86_64 & aarch64) ---"
  cargo build --release --target x86_64-unknown-linux-gnu --features arc-str
  if command -v cross >/dev/null 2>&1; then
    cross build --release --target aarch64-unknown-linux-gnu --features arc-str
  else
    echo "Skipping aarch64-unknown-linux-gnu ('cross' not installed)."
  fi
}

run_android() {
  echo "--- [4/6] Building Android targets (aarch64, armv7, x86_64) ---"
  if [ -z "${ANDROID_HOME:-}" ] && [ -z "${ANDROID_NDK_HOME:-}" ]; then
    echo "Skipping Android targets (ANDROID_HOME / ANDROID_NDK_HOME not set)."
    return 0
  fi
  for target in aarch64-linux-android armv7-linux-androideabi x86_64-linux-android; do
    cargo build --release --target "${target}" --features arc-str
  done
}

run_wasm() {
  echo "--- [5/6] Building WebAssembly targets (wasm32-unknown-unknown & wasm32-wasip1) ---"
  rustup target add wasm32-unknown-unknown wasm32-wasip1 >/dev/null 2>&1 || true
  cargo build --release --lib --target wasm32-unknown-unknown --no-default-features --features "wasm arc-str"
  cargo build --release --lib --target wasm32-wasip1 --no-default-features --features "wasm arc-str"
  if command -v wasm-pack >/dev/null 2>&1; then
    wasm-pack build --release --target web -- --no-default-features --features "wasm arc-str"
  else
    echo "Skipping browser pkg bundle ('wasm-pack' not installed)."
  fi
}

run_packages() {
  echo "--- [6/6] Packaging .deb, .rpm, and Termux .deb ---"
  mkdir -p dist

  if command -v cargo-deb >/dev/null 2>&1 && [ -f target/release/promptgen ]; then
    cargo deb --no-build --deb-version "${VER}" -o "dist/promptgen_${VER}_local.deb"
  else
    echo "Skipping standard .deb ('cargo-deb' not installed)."
  fi

  if command -v cargo-generate-rpm >/dev/null 2>&1 && [ -f target/release/promptgen ]; then
    cargo generate-rpm -o "dist/promptgen-${VER}-1.local.rpm"
  else
    echo "Skipping .rpm ('cargo-generate-rpm' not installed)."
  fi

  if [ -f target/release/promptgen ]; then
    python3 scripts/build_termux_deb.py --binary target/release/promptgen --version "${VER}"
  fi

  for target in aarch64-linux-android armv7-linux-androideabi x86_64-linux-android; do
    bin="target/${target}/release/promptgen"
    if [ -f "${bin}" ]; then
      python3 scripts/build_termux_deb.py --binary "${bin}" --arch "${target}" --version "${VER}"
    fi
  done
}

case "${MODE}" in
  validate)   run_validate ;;
  native)     run_native ;;
  linux)      run_linux_cross ;;
  android)    run_android ;;
  wasm)       run_wasm ;;
  packages)   run_packages ;;
  all)
    run_validate
    run_native
    run_linux_cross
    run_android
    run_wasm
    run_packages
    echo "=== All available build steps completed! Check dist/ for artifacts. ==="
    ;;
  *)
    echo "Usage: $0 {all|validate|native|linux|android|wasm|packages}"
    exit 1
    ;;
esac
