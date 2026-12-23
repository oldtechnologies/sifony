## Summary
-

## Type
- [ ] `feat` — new feature
- [ ] `fix` — bug fix (regression test included)
- [ ] `perf` / `refactor` / `docs` / `ci` / `chore`

## Checklist
- [ ] PR targets **`beta`** (not `master`, unless promoting a release)
- [ ] `cargo clippy --all-targets -- -D warnings && cargo test` passed
- [ ] `python3 -m unittest discover -s tests -q` passed
- [ ] `bash -n install.sh clean.sh && node -c adapters/vscode/extension.js` passed
- [ ] YAML/JSON/TOML configs valid (if workflows, templates, or manifests touched)
- [ ] No secrets, tokens, logs, or unrelated files included
