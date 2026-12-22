<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/logo.png" />
    <img src="assets/logo.png" alt="Sifony logo" width="128" />
  </picture>
</p>

# Sifony — Carry Your AI Brain Across Every Agent

**One tiny local memory shared by all your AI tools — zero Docker, zero LLM tokens, zero lock-in.** Whenever Hermes, Claude Code, Codex, OpenClaw, or your IDE (VSCode, Antigravity, Cursor, Windsurf) edits a file or runs a command, Sifony saves a compact note locally (`.jsonl` and/or Obsidian Markdown) so every agent remembers what the others did, and you can carry it anywhere in one compressed file.

---

## Quick Start (End Users)

Install with one command:

```bash
curl -fsSL https://raw.githubusercontent.com/oldtecky/sifony/master/install.sh | bash
```

What this sets up automatically:

1. Detects your installed AI tools and IDEs
2. Installs `sifony` CLI to `~/.local/bin/sifony` and core files to `~/.sifony/`
3. Enables the Hermes plugin (if Hermes is installed)
4. Installs the VSCode/Antigravity/Cursor/Windsurf extension to capture file saves

### Common Everyday Commands

```bash
# Check what Sifony detected and installed
sifony status

# See the last 20 things your AI agents did
sifony recall --last 20

# See today's work summary (0 LLM tokens)
sifony digest

# Save notes to your Obsidian vault as well as .jsonl
sifony config --sink both --vault ~/Documents/MyVault

# Check for problems and auto-fix missing/broken files
sifony doctor --fix

# Update Sifony to the latest version
sifony update
```

---

## For Testers (`beta` Channel)

Want to test upcoming features before they reach `stable`?

```bash
# Fresh install from beta
curl -fsSL https://raw.githubusercontent.com/oldtecky/sifony/beta/install.sh | bash -s -- --beta

# Or switch an existing install between channels
sifony update --channel beta
sifony update --channel stable

# Check your current version & channel status
sifony update --status
```

### Release Versioning
- **Stable (`master` branch):** `X.Y.Z` (e.g., `0.1.0`, `0.1.1`, `0.2.0`) — end users receive both feature updates and bugfixes.
- **Beta (`beta` branch):** `X.Y.Z-beta.N` (e.g., `0.2.0-beta.1`) — testers receive pre-release builds before they graduate to `stable`.

---

## Why Sifony?

- **0 LLM tokens:** Pure Python / Node.js — never calls an AI API or bloats your prompts.
- **Tiny & fast (`O(1)` memory):** Appends one compact `.jsonl` line (`~100 bytes`) per meaningful action and skips noisy read-only calls (`ls`, `cat`, `read_file`) by default.
- **Safe under concurrent agents:** Uses thread + file locks (`fcntl` on macOS/Linux, `msvcrt` on Windows) and always fails open so your agents never stall.
- **Automatic secret redaction:** Masks `Bearer` tokens, API keys (`sk-...`, `ghp_...`, `AIza...`), and `PASSWORD=`/`TOKEN=` values before saving.
- **Obsidian & VPS ready:** Choose `jsonl` (default), `obsidian`, or `both`. Sync `.jsonl` to your VPS incrementally with `rsync -az ~/.sifony/logs/ user@your-vps:~/sifony-logs/`.

---

## Supported Hosts

| Host | Install Target | Auto-Detected | Capture Hook |
|------|---------------|---------------|--------------|
| Hermes Agent | `~/.hermes/plugins/sifony/` | ✅ Yes | `transform_tool_result` |
| VSCode / Antigravity / Cursor / Windsurf | `~/.sifony/adapters/vscode/` + IDE extensions dir | ✅ Yes | `onDidSaveTextDocument` (debounced) |
| OpenClaw | `~/.sifony/adapters/openclaw/` | ✅ Yes (if `openclaw` in PATH) | `on_tool_result` |
| Codex CLI | `~/.sifony/adapters/codex/` | ✅ Yes (if `codex` in PATH) | `after_tool_call` |
| Claude Code | `~/.sifony/adapters/claude-code/` | ✅ Yes (if `claude` or `claude-code` in PATH) | `post_tool_use` / `PostToolUse` stdin hook |
| Antigravity Agent | `~/.sifony/adapters/antigravity/` + `~/.gemini/antigravity/hooks.json` | ✅ Yes | `PostToolUse` stdin hook |

### Cross-Agent Memory Skill (`~/.sifony/SKILL.md`)

`install.sh` installs a ready-to-use memory skill (`skills/sifony-memory/SKILL.md`) to `~/.sifony/SKILL.md` (and `~/.hermes/skills/sifony/SKILL.md` for Hermes). Reference or copy it into your `CLAUDE.md`, `.cursor/rules/`, or IDE rules so agents automatically run `sifony recall` at task start and `sifony record` after design spikes.

### Claude Code Hook Setup

Add this to `~/.claude/settings.json` to capture Claude Code tool activity automatically:

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "python3 ~/.sifony/adapters/claude-code/adapter.py"
          }
        ]
      }
    ]
  }
}
```

---

## All CLI Commands

| Command | What It Does |
|---------|--------------|
| `sifony version` | Show installed Sifony version |
| `sifony status [--json]` | Show detected hosts, active sink/channel, and installed adapters |
| `sifony doctor [--fix] [--json]` | Check dependencies & critical files, and auto-repair issues with `--fix` |
| `sifony config [--sink jsonl\|obsidian\|both] [--vault PATH] [--folder NAME] [--ignore-reads true\|false] [--channel stable\|beta] [--json]` | View or update storage and channel settings |
| `sifony recall [--last N] [--project P] [--host H] [--vault V] [--pinned] [--days D] [--json]` | Show recent cross-agent memory events or durable pinned memories |
| `sifony search QUERY [--last N] [--project P] [--host H] [--vault V] [--days D] [--json]` | Search recorded memory events by keyword |
| `sifony pin [TEXT] [--list] [--rm ID] [--project P] [--vault V] [--tags a,b] [--json]` | Save, list, or remove durable high-signal decisions/facts |
| `sifony profile [KEY VALUE\|--md] [--project P] [--json]` | Manage compact `profile.jsonl` and render `<1 KB` `profile.md` |
| `sifony ignore [--init]` | Show or initialize `.sifonyignore` secret/PII deny-list |
| `sifony hook <host>` | Fast `PostToolUse` stdin hook (Rust binary) |
| `sifony vault [list\|allow\|deny\|reset] ...` | Manage scoped per-host read/write vault grants |
| `sifony export [--format json\|jsonl\|gz\|md] [--since YYYY-MM-DD] [--out PATH]` | Export portable memory bundles (gzipped `.jsonl.gz` or Markdown) |
| `sifony import PATH [--vault V] [--no-dedup] [--json]` | Import JSON, JSONL, or `.gz` bundles with dedup & secret redaction |
| `sifony delete [--before YYYY-MM-DD] [--project P] [--host H] [--vault V] [--contains TEXT] [--dry-run] [-y]` | Delete matching events from daily logs |
| `sifony mcp [--host H]` | Run a zero-dependency stdio MCP server for local/IDE agents |
| `sifony digest [--date YYYY-MM-DD] [--json]` | Show today's zero-token Completed / Pending / Errors summary |
| `sifony record --host H --tool T [--args A] [--project P] [--status ok\|err] [--json]` | Record an event from custom shell hooks or scripts |
| `sifony install [--hermes] [--vscode] [--openclaw] [--codex] [--claude] [--antigravity] [--hosts a,b] [--beta\|--stable] [--all]` | Install or reinstall adapters for specific hosts |
| `sifony update [--check] [--status] [--force] [--channel stable\|beta] [--json]` | Check for updates, switch channels, or update everything |
| `sifony uninstall [-y\|--yes]` (alias: `sifony clean`) | Remove all Sifony files, adapters, and CLI wrapper |

---

## `install.sh` Options & Environment Variables

| Flag | Env Variable | Purpose | Example |
|------|-------------|---------|---------|
| `--skip <hosts>` | `SIFONY_SKIP_HOSTS` | Skip listed hosts | `./install.sh --skip openclaw,codex` |
| `--only <hosts>` | `SIFONY_ONLY_HOSTS` | Install only listed hosts | `./install.sh --only hermes` |
| `--beta` / `--stable` | `SIFONY_CHANNEL` | Choose `beta` or `stable` (default) | `./install.sh --beta` |
| `-y, --yes` | — | Non-interactive mode (auto-installs all detected) | `./install.sh --yes` |
| `—` | `SIFONY_INCLUDE_HOSTS` | Force-include hosts not on `PATH` | `SIFONY_INCLUDE_HOSTS="codex" ./install.sh` |
| `—` | `SIFONY_VERSION` | Override extension version tag | `SIFONY_VERSION="0.1.0" ./install.sh` |
| `-v, --version` | — | Print installer version and exit | `./install.sh --version` |
| `-h, --help` | — | Print installer help and exit | `./install.sh --help` |

---

## Uninstall

Using the CLI:

```bash
sifony uninstall
```

Or via `curl`:

```bash
curl -fsSL https://raw.githubusercontent.com/oldtecky/sifony/master/clean.sh | bash
```

Removes `~/.sifony/`, `~/.local/bin/sifony`, `~/.hermes/plugins/sifony/`, `~/.hermes/skills/sifony/`, Antigravity IDE extension + `extensions.json` entry, and disables the Hermes plugin.

---

## For Developers

### Local Setup & Tests

```bash
# Rust core & CLI (recommended, 1.3 MB binary, ~7 ms cold-start)
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release

# macOS atomic install (avoids SIGKILL exit 137 on ad-hoc signed Mach-O binaries)
rm -f ~/.local/bin/sifony && cp target/release/sifony ~/.local/bin/sifony && chmod +x ~/.local/bin/sifony && codesign -fs - ~/.local/bin/sifony

# Python core & sandbox tests
uv pip install -e .
uv run python -m unittest discover -s tests -v
bash -n install.sh clean.sh
node -c adapters/vscode/extension.js
```

### Compact `.jsonl` Event Schema

Each line in `~/.sifony/logs/YYYY-MM-DD.jsonl` uses short keys:

```json
{"t":1797128258,"h":"hermes","p":"sifony","a":"edit_file","x":"sifony_core.py","s":"ok"}
```

- `t`: Unix epoch seconds
- `h`: Host (`hermes`, `claude-code`, `codex`, `openclaw`, `vscode`)
- `p`: Project name
- `a`: Tool / action name
- `x`: Redacted, length-capped target (file path or command)
- `s`: Status (`ok` or `err`)

### Adding a New Host

1. Add `adapters/<host>/adapter.py` calling `sifony_core.record_event(...)`
2. Add a `HostSpec` entry to `HOST_REGISTRY` in `sifony_cli.py`
3. Add detection & install functions in `install.sh`
4. Add unit/sandbox tests in `tests/`

### Code & Commit Hygiene

- **Code hygiene:**
  - Keep `sifony_core.py` and `sifony_cli.py` dependency-free (Python 3.8+ stdlib only) and fail-open.
  - Document classes, functions (`@param`, `@return`, `@throws`), and module/class variables cleanly.
  - Before committing, run:
    ```bash
    uv run python -m unittest discover -s tests -v
    bash -n install.sh clean.sh
    node -c adapters/vscode/extension.js
    ```
- **Commit hygiene:**
  - Use Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `hardening:`, `chore:`).
  - Keep commits small, focused, and never commit secrets, `.sifony/logs/`, or local `.vsix` artifacts.

### Contributing & Release Flow (PR-Only)

Both `beta` and `master` are protected branches — direct pushes, force-pushes, and deletions are blocked.

1. **Feature / Bugfix PR (`feature/*` or `fix/*` → `beta`):**
   - Branch from `beta` (or fork the repo), push commits to your branch, and open a PR targeting **`beta`**.
   - Revision fixes go on the **same branch / same PR**.
   - Required checks must pass: **`Rust (clippy, test, release)`** and **`Python, Shell & JS checks`**.
   - CodeRabbit reviews automatically; maintainer/admin approves and merges into `beta`.
2. **Beta Soak Testing:** Testers verify with `sifony update --channel beta`.
3. **Production Release (`beta` → `master`):**
   - Bump version consistently in `Cargo.toml`, `pyproject.toml`, `sifony_core.py`, `install.sh`, `clean.sh`, and `adapters/hermes/plugin.yaml`.
   - Open a PR from `beta` → `master` and merge using **Create a merge commit** (do **not** squash or delete `beta`).
   - Tag and push to trigger `.github/workflows/release.yml` (builds release binaries + SHA-256 checksums):
     ```bash
     git checkout master && git pull origin master
     git tag -a vX.Y.Z -m "vX.Y.Z"
     git push origin vX.Y.Z
     ```

---

## License

MIT License — Copyright (c) 2026 Old Technologies ([LICENSE](LICENSE))
