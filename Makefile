.PHONY: check fmt test build version-check

check: version-check test
	cargo clippy --all-targets -- -D warnings
	bash -n install.sh clean.sh
	node -c adapters/vscode/extension.js

fmt:
	cargo fmt --all

test:
	cargo test
	python3 -m unittest discover -s tests -q

build:
	cargo build --release

version-check:
	@python3 -c 'import re, sys; pats = [("Cargo.toml", r"^version = \"([^\"]+)\""), ("crates/sifony-desktop/Cargo.toml", r"^version = \"([^\"]+)\""), ("crates/sifony-desktop/tauri.conf.json", r"\"version\":\s*\"([^\"]+)\""), ("pyproject.toml", r"^version = \"([^\"]+)\""), ("sifony_core.py", r"^VERSION(?::\s*str)?\s*=\s*\"([^\"]+)\""), ("install.sh", r"^VERSION=\"\$${SIFONY_VERSION:-([^}]+)}\""), ("clean.sh", r"^VERSION=\"\$${SIFONY_VERSION:-([^}]+)}\""), ("adapters/hermes/plugin.yaml", r"^version:\s*\"([^\"]+)\""), ("adapters/openclaw/adapter.py", r"^VERSION(?::\s*str)?\s*=\s*\"([^\"]+)\""), ("adapters/claude-code/adapter.py", r"^VERSION(?::\s*str)?\s*=\s*\"([^\"]+)\""), ("adapters/codex/adapter.py", r"^VERSION(?::\s*str)?\s*=\s*\"([^\"]+)\"")]; vals = {p: (re.search(pat, open(p).read(), re.M).group(1) if re.search(pat, open(p).read(), re.M) else "MISSING") for p, pat in pats}; print("versions:", vals); sys.exit(0 if len(set(vals.values())) == 1 and "MISSING" not in vals.values() else 1)'
