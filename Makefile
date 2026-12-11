.PHONY: help tui lint audit batch install-py rust-build rust-build-arc rust-install rust-install-arc rust-tui rust-lint rust-audit rust-batch clean

BIN := ./target/release/promptgen

help:
	@echo "Available targets:"
	@echo "  Python:"
	@echo "    make install-py        Install Python CLI entrypoints (editable)"
	@echo "    make tui               Launch Python curses TUI"
	@echo "    make lint              Run strict Python config linter"
	@echo "    make audit             Run Python coverage audit"
	@echo "    make batch             Generate 10 sample prompts with Python CLI"
	@echo "  Rust:"
	@echo "    make rust-build        Compile optimized release binary ($(BIN))"
	@echo "    make rust-build-arc    Compile release binary with Arc<str> pointer cloning"
	@echo "    make rust-install      Install 'promptgen' globally via cargo"
	@echo "    make rust-install-arc  Install 'promptgen' globally with Arc<str> enabled"
	@echo "    make rust-tui          Build & launch Rust ratatui TUI"
	@echo "    make rust-lint         Build & run strict Rust config linter"
	@echo "    make rust-audit        Build & run Rust coverage audit"
	@echo "    make rust-batch        Build & generate 1,000 prompts with stats"
	@echo "  Cleanup:"
	@echo "    make clean             Remove Rust target/ and Python build artifacts"

# --- Python Targets ---
install-py:
	pip install --no-build-isolation -e .

tui:
	python3 tui_playground.py

lint:
	python3 lint_config.py --strict

audit:
	python3 audit_coverage.py

batch:
	python3 prompt_builder.py --theme random:2 --length long --color on --count 10 --stats

# --- Rust Targets ---
rust-build:
	cargo build --release

rust-build-arc:
	cargo build --release --features arc-str

rust-test:
	cargo test --release --features arc-str

manpage:
	python3 scripts/build_manpage.py README.md dist/man/promptgen.1

ci:
	./scripts/ci_build.sh all

ci-native:
	./scripts/ci_build.sh validate && ./scripts/ci_build.sh native && ./scripts/ci_build.sh packages

termux-pkg: rust-build-arc manpage
	mkdir -p dist/completions
	./target/release/promptgen completions bash > dist/completions/promptgen.bash
	./target/release/promptgen completions zsh > dist/completions/_promptgen
	./target/release/promptgen completions fish > dist/completions/promptgen.fish
	python3 scripts/build_termux_deb.py --binary target/release/promptgen

rust-install:
	cargo install --path .

rust-install-arc:
	cargo install --path . --features arc-str

rust-tui: rust-build
	$(BIN) tui

rust-lint: rust-build
	$(BIN) lint --strict

rust-audit: rust-build
	$(BIN) audit

rust-batch: rust-build
	$(BIN) generate --theme random:2 --length long --color on --count 1000 --stats

# --- Cleanup ---
clean:
	cargo clean
	rm -rf build dist *.egg-info __pycache__ .pytest_cache

quick-test:
	./scripts/local_test.sh
