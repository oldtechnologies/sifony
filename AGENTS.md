# Sifony — AI Agent Instructions & Coding Standards

Follow these rules in every PR and commit for `oldtechnologies/sifony`.

## Core Principles
- **Zero-token, zero-Docker, fail-open default:** Never require LLM calls, databases, or background daemons for core capture/recall. Hooks must always exit `0` and never block host tools.
- **Minimal, clean changes:** Prefer reusing existing helpers (`sifony_core` in Rust / `sifony_core.py` in Python) over adding dependencies or abstractions.
- **Single source of truth:** Keep file schema compatible across Rust and Python (`config.json`, `vaults.json`, `pinned.jsonl`, `profile.jsonl`, `logs/YYYY-MM-DD.jsonl`, `.sifonyignore`).
- **Security never cut:** Never log unredacted secrets, never bypass `.sifonyignore`, validate all dates/paths against traversal, and never pass secrets to fork PR workflows.

## Code Standards
- **Rust (`crates/sifony-core`, `crates/sifony-cli`):**
  - Keep `sifony-core` reusable (Tauri-ready); no CLI/stdio parsing inside `sifony-core`.
  - Pre-compile regexes with `OnceLock`; reuse loaded config/policy instead of re-reading inside loops.
  - Must pass `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release`.
- **Python (`sifony_core.py`, `sifony_cli.py`, `adapters/`):**
  - Stdlib only (Python 3.8+ compatible). No external runtime dependencies.
  - Must pass `python3 -m unittest discover -s tests -q`.
- **Shell, IDE & Configs (`install.sh`, `clean.sh`, `adapters/vscode/extension.js`, `.github/`, `*.json`, `*.toml`):**
  - Keep `install.sh` compatible with **both** macOS Bash 3.2 and Linux Bash 5.x (e.g. never `${#ARR[@]:-0}`).
  - Must pass `bash -n install.sh clean.sh`, `node -c adapters/vscode/extension.js`, and valid YAML/JSON/TOML syntax checks when touching workflows, templates, or manifests (`glama.json`, `server.json`, `Cargo.toml`, `pyproject.toml`).

## Commit Message Standard (Conventional Commits)
Format: `<type>(<scope>): <imperative summary>` (<= 72 chars on subject).
- `feat:` new user-facing feature
- `fix:` bug fix (include regression test)
- `perf:` measurable performance or footprint improvement
- `refactor:` code cleanup without behavior change
- `docs:` documentation only
- `test:` tests only
- `ci:` GitHub Actions / automation
- `chore:` versioning, hygiene, maintenance

## Branch & PR Rules
- Always branch from `beta` (`feat/*`, `fix/*`, `docs/*`, `chore/*`) and open PRs targeting **`beta`**.
- Never push directly to `beta` or `master`; keep revision commits on the same PR branch.
- Bump versions consistently in `Cargo.toml`, `pyproject.toml`, `sifony_core.py`, `install.sh`, `clean.sh`, and `adapters/hermes/plugin.yaml`.
