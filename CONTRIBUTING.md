# Contributing to Sifony

Thanks for contributing! Read `AGENTS.md` if you use an AI coding agent.

## Workflow (PR-Only)
1. Fork or branch from **`beta`** (e.g. `feat/my-change`, `fix/my-bug`).
2. Keep changes small and focused; add tests for bug fixes and new behavior.
3. Run checks locally:
   ```bash
   cargo clippy --all-targets -- -D warnings
   cargo test
   python3 -m unittest discover -s tests -q
   bash -n install.sh clean.sh
   node -c adapters/vscode/extension.js
   ```
4. Open a Pull Request targeting **`beta`**. Push any review fixes to the **same branch / same PR**.
5. Once CI and review pass, maintainers merge into `beta` for soak testing, then promote `beta` → `master` via merge commit.

## Commit Messages
Use Conventional Commits: `<type>(<scope>): <imperative summary>`
Allowed types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `chore`.

## Rules
- Never commit secrets, real tokens, `.sifony/logs/`, or local `.vsix` files.
- Keep `sifony_core.py` and `sifony_cli.py` stdlib-only and fail-open.
