<p align="center">
  <img src="assets/logo.png" alt="Sift logo" width="128" />
</p>

# Sift — One Memory for All Your AI Agents

Sift is a **zero-token, fail-open cross-agent work collector**. It captures what your AI agents and IDEs actually do (file edits, saves, commands, commits) into tiny append-only `.jsonl` logs and optional Obsidian Markdown notes — so every agent can recall recent work across tools, and you can sync one clean daily log to your VPS or notes.

---

## One-Command Install

```bash
curl -fsSL https://raw.githubusercontent.com/oldtecky/sift/master/install.sh | bash
```

What this does:

1. Detects installed AI hosts (Hermes Agent, VSCode / Antigravity / Cursor / Windsurf, OpenClaw, Codex CLI, Claude Code)
2. Installs `sift_core.py` to `~/.sift/sift_core.py` and creates default `~/.sift/config.json`
3. Installs host adapters and enables the Hermes plugin if Hermes is present
4. Builds and installs the VSCode extension (`.vsix`) to capture workspace file saves

---

## Why Sift?

- **0 LLM tokens:** Pure Python / Node.js capture and tail-read recall — zero API calls, zero prompt bloat.
- **O(1) memory & tiny disk footprint:** Appends one compact `.jsonl` line per meaningful action (`~100 bytes`), filtering noisy read-only calls (`ls`, `cat`, `read_file`) by default.
- **Cross-agent memory callbacks:** Any agent can run `sift recall --project <name> --last 20` to see what another agent or IDE just changed.
- **Concurrency-safe & fail-open:** Uses thread + advisory file locks (`fcntl` / `msvcrt`) across macOS, Linux, and Windows, and never blocks or slows down your agent loop.
- **Obsidian & VPS ready:** Choose `jsonl` (default), `obsidian`, or `both` in `~/.sift/config.json`.

---

## Supported Hosts

| Host | Install Target | Auto-Detected | Capture Hook |
|------|---------------|---------------|--------------|
| Hermes Agent | `~/.hermes/plugins/sift/` | ✅ Yes | `transform_tool_result` |
| VSCode / Antigravity / Cursor / Windsurf | `~/.sift/adapters/vscode/` + IDE extensions dir | ✅ Yes | `onDidSaveTextDocument` (debounced) |
| OpenClaw | `~/.sift/adapters/openclaw/` | ✅ Yes (if `openclaw` in PATH) | `on_tool_result` |
| Codex CLI | `~/.sift/adapters/codex/` | ✅ Yes (if `codex` in PATH) | `after_tool_call` |
| Claude Code | `~/.sift/adapters/claude-code/` | ✅ Yes (if `claude` or `claude-code` in PATH) | `post_tool_use` / `PostToolUse` stdin hook |

### Claude Code Hook Setup

Add to `~/.claude/settings.json` to automatically capture Claude Code tool activity:

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "python3 ~/.sift/adapters/claude-code/adapter.py"
          }
        ]
      }
    ]
  }
}
```

---

## CLI Commands

`install.sh` installs the `sift` CLI automatically to `~/.local/bin/sift` (for local development, you can also run `uv pip install -e .`):

| Command | Description |
|---------|-------------|
| `sift version` | Print the installed sift version |
| `sift status [--json]` | Show detected hosts, active sink config, and installed adapters |
| `sift doctor [--fix] [--json]` | Verify dependencies & critical files, and auto-repair issues with `--fix` |
| `sift config [--sink jsonl\|obsidian\|both] [--vault PATH] [--ignore-reads true\|false] [--channel stable\|beta]` | View or update storage and channel settings |
| `sift recall [--last N] [--project P] [--host H] [--days D] [--json]` | Tail-read recent cross-agent memory events |
| `sift digest [--date YYYY-MM-DD] [--json]` | Zero-token daily summary of recorded work |
| `sift record --host H --tool T [--args A] [--status ok\|err]` | Record an event from shell hooks or scripts |
| `sift install [--hermes] [--vscode] [--openclaw] [--codex] [--claude] [--hosts a,b] [--beta\|--stable] [--all]` | Install or update sift adapters via CLI |
| `sift update [--check] [--status] [--force] [--channel stable\|beta] [--beta\|--stable] [--json]` | Check GitHub, inspect update status, or switch/update channels |
| `sift uninstall [-y\|--yes]` (alias: `sift clean`) | Remove all sift files, adapters, and CLI wrapper |

### Compact `.jsonl` Event Schema

Each line in `~/.sift/logs/YYYY-MM-DD.jsonl` uses short keys to minimize size:

```json
{"t":1797128258,"h":"hermes","p":"sift","a":"edit_file","x":"sift_core.py","s":"ok"}
```

- `t`: Unix epoch seconds
- `h`: Host (`hermes`, `claude-code`, `codex`, `openclaw`, `vscode`)
- `p`: Project name
- `a`: Tool / action name
- `x`: Concise target (file path or command, capped at `max_target_len`)
- `s`: Status (`ok` or `err`)

### Sync to Your VPS

Because `.jsonl` is append-only, `rsync` transfers only new lines:

```bash
rsync -az ~/.sift/logs/ user@your-vps:~/sift-logs/
```

---

## `install.sh` Options & Environment Variables

| Flag | Env Variable | Purpose | Example |
|------|-------------|---------|---------|
| `--skip <hosts>` | `SIFT_SKIP_HOSTS` | Comma-separated hosts to skip | `./install.sh --skip openclaw,codex` |
| `--only <hosts>` | `SIFT_ONLY_HOSTS` | Install only the listed hosts | `./install.sh --only hermes` |
| `--beta` / `--stable` | `SIFT_CHANNEL` | Select beta (`beta`) or stable (`master`) channel | `curl -fsSL https://raw.githubusercontent.com/oldtecky/sift/beta/install.sh \| bash -s -- --beta` |

### Release Channels & Versioning

- **Stable (`master` branch):** Uses `X.Y.Z` (e.g., `0.1.0`, `0.1.1`, `0.2.0`). Checks full `X.Y.Z` so end users receive both feature updates and patch/hotfix releases.
- **Beta (`beta` branch):** Uses `X.Y.Z-beta.N` (e.g., `0.2.0-beta.1`, `0.2.0-beta.2`). Testers and developers get every pre-release build (`0.1.0 < 0.2.0-beta.1 < 0.2.0-beta.2 < 0.2.0`) before it graduates to `master`.
| `-y, --yes` | — | Non-interactive mode (installs all detected) | `./install.sh --yes` |
| `—` | `SIFT_INCLUDE_HOSTS` | Force-include hosts even if not in PATH | `SIFT_INCLUDE_HOSTS="codex" ./install.sh` |
| `—` | `SIFT_VERSION` | Version tag for extension naming | `SIFT_VERSION="0.1.0" ./clean.sh` |
| `-v, --version` | — | Print installer version and exit | `./install.sh --version` |
| `-h, --help` | — | Print installer help and exit | `./install.sh --help` |

---

## Uninstall / Clean

```bash
curl -fsSL https://raw.githubusercontent.com/oldtecky/sift/master/clean.sh | bash
```

Removes `~/.sift/`, `~/.hermes/plugins/sift/`, Antigravity IDE extension + `extensions.json` registration, and disables the Hermes plugin.

---

## Development

```bash
uv run python -m unittest discover -s tests -v
```

---

## License

MIT License — Copyright (c) Old Technologies
