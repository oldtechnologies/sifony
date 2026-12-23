# Contributing to Sifony

Thanks for helping make Sifony better!

## How Branches Work
- Open all pull requests against **`beta`** (not `master`).
- Use clear branch names: `feat/...`, `fix/...`, `docs/...`, `chore/...`.
- Use short commit messages like `fix(cli): handle empty config`.

## Run Checks Before Opening a PR

```bash
make check
```

That runs version checks, Rust tests, Python tests, Clippy, Bash syntax checks, and the VS Code extension syntax check. CI also checks `cargo fmt --all -- --check`, YAML/JSON/TOML config validity, and `cargo-audit`.

If you change Rust code, also run:

```bash
cargo fmt --all
```

## Quick Rules
- Keep Python code standard-library only (no required pip packages).
- Keep hooks fast and fail-open (always exit `0`).
- Never log or commit secrets, tokens, or personal files.
- Include a test with every bug fix.
- Follow our [Code of Conduct](CODE_OF_CONDUCT.md).

## Releases
Maintainers promote `beta` -> `master` via PR. GitHub Actions automatically cuts the version, builds binaries, and updates releases.
