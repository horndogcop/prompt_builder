.PHONY: tui lint audit batch rust-build rust-tui install-py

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

rust-build:
	cargo build --release

rust-tui:
	./target/release/promptgen tui
