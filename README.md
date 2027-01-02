<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo-light.png" alt="Sifony" width="120">
  </picture>
</p>

<h1 align="center">Sifony</h1>
<p align="center"><strong>Manages context for your agents - free, local, zero tokens.</strong></p>

<p align="center">
  <a href="https://github.com/oldtechnologies/sifony/releases"><img src="https://img.shields.io/github/v/release/oldtechnologies/sifony?style=flat-square" alt="Release"></a>
  <a href="https://pypi.org/project/sifony/"><img src="https://img.shields.io/pypi/v/sifony?style=flat-square" alt="PyPI"></a>
  <a href="https://crates.io/crates/sifony-cli"><img src="https://img.shields.io/crates/v/sifony-cli?style=flat-square" alt="Crates.io"></a>
  <a href="https://marketplace.visualstudio.com/items?itemName=oldtechnologies.sifony"><img src="https://img.shields.io/badge/VS%20Code-marketplace-007ACC?style=flat-square" alt="VS Code Marketplace"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License"></a>
</p>

<p align="center">
  Sync context across all your AI agents from <code>~/.sifony/</code> - plain local files, no cloud, no Docker, no API keys, no extra tokens.
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/demo-cli-dark.gif">
    <img src="assets/demo-cli-light.gif" alt="Sifony CLI install and cross-agent recall demo" width="880">
  </picture>
  <br><br>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/demo-desktop-dark.gif">
    <img src="assets/demo-desktop-light.gif" alt="Sifony desktop app demo" width="880">
  </picture>
</p>

---

## Why Sifony?

| | Sifony | Self-hosted DB / Docker tools | Cloud memory APIs |
|---|---|---|---|
| Manages | **Memory, profile, skills, MCP, rules & prompts** | Varies (mostly memory) | Varies (mostly memory) |
| Agents | **Antigravity, Claude Code, Codex, Hermes, OpenClaw, OpenCode, Grok, VS Code** | Manual setup per tool | SDK / API per app |
| Price | **Free (MIT)** | Free (infra cost) | Paid tiers / quotas |
| Storage | **Plain JSONL (`~/.sifony/`)** | Postgres / Qdrant / Neo4j | Remote servers |
| Setup | **1 command, 0 containers** | Docker + DB migrations | Accounts + API keys |
| Extra LLM tokens | **0** | Often LLM-per-write | LLM-per-write / summarize |
| Secret safety | **Redacted + `.sifonyignore`** | Varies | Sent off-device |
| Offline | **100%** | Local only | No |

## Benchmarks

Measured locally on macOS (`arm64`) with the Rust release binary:

| Metric | Result |
|---|---|
| CLI binary size | **1.6 MB** |
| CLI memory (peak RSS) | **4.8 MB** |
| `sifony record` latency (median / p95) | **6.8 ms / 7.8 ms** |
| `sifony recall --last 10` latency (median) | **5.3 ms** |
| Python fallback `record` (median) | **86.6 ms** |
| 1,000 events on disk (raw JSONL) | **137 KB** |
| 1,000 events compacted (`.gz`) | **6 KB** |
| Background daemons / LLM calls | **0 / 0** |

### Desktop App (Tauri v2)

Measured locally on macOS (`arm64`) with the stripped release binary (`crates/sifony-desktop`):

| Metric | Result |
|---|---|
| Desktop binary size (with signed updater) | **5.8 MB** |
| Desktop binary size (without updater) | **4.6 MB** |
| Physical memory footprint (`vmmap`, idle / peak) | **29.2 MB / 29.5 MB** |
| Frontend JS framework | **None (vanilla ES modules)** |
| Login / cloud / Docker required | **None** |
| In-place updates | **Signed (`tauri-plugin-updater`)** |

*Trade-off: keyword search over local JSONL instead of vector/semantic search - keeping Sifony fast, auditable, and zero-dependency.*

## Quick Install

### Option 1: All-in-one setup (easiest for beginners)
Installs Sifony and connects your detected AI agents automatically:

```bash
curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash
```

### Option 2: Package manager (installs the `sifony` command only)

```bash
# Homebrew (macOS arm64 / Linux x86_64)
brew install oldtechnologies/tap/sifony

# uv (Python)
uv tool install sifony

# pip (Python)
pip install sifony

# Cargo (Rust)
cargo install sifony-cli
```

*(Homebrew, pip, uv, and Cargo only install the `sifony` command - they never change your agent configs automatically. Run `install.sh` once if you want automatic hook setup.)*

### Option 3: Desktop app (macOS / Linux / Windows)
Download the latest installer (`.dmg`, `.AppImage`, `.msi`/`.exe`) from [GitHub Releases](https://github.com/oldtechnologies/sifony/releases/latest). After the first install, updates download, verify signatures, and relaunch automatically inside the app.

To build from source instead:
```bash
cargo build --release --manifest-path crates/sifony-desktop/Cargo.toml
```

## How It Works (3 Steps)

1. **You work with any AI agent.** Sifony captures work events, failures, and decisions locally into `~/.sifony/logs/`.
2. **Passwords and secrets are scrubbed.** API keys, tokens, and `.sifonyignore` paths (`.env`, `*.pem`) are never saved. Telemetry is strictly opt-in (`telemetry: false`, `SIFONY_NO_TELEMETRY=1`).
3. **Every agent shares one context.** Switch tools to recall memory, and manage skills, MCP configs, rules, prompts, and portable backups from `~/.sifony/`.

## Everyday Commands

```bash
sifony status                          # Check your setup
sifony doctor                          # Verify files and logs
sifony recall --last 10                # See the last 10 events
sifony search "auth"                   # Search past work by keyword
sifony digest                          # Today's summary
sifony pin "Use UTC everywhere"        # Save an important decision
sifony pin --list                      # Show saved decisions
sifony profile team "Old Tech"         # Save a fact to your profile
sifony profile --md                    # Print your short context card
sifony compact --keep-days 30          # Archive old logs into .gz + summary
sifony export --format json            # Export your memory
sifony agents                          # Detect installed AI agents and sync state
sifony list                            # List all skills & plugins across agents
sifony migrate                         # Pull existing skills & MCP configs into Sifony
sifony sync                            # Push Sifony skills & MCP configs to agents
sifony backup --out sifony.tar.gz      # Create portable secret-redacted backup
sifony restore sifony.tar.gz           # Restore backup on another device
sifony metrics                         # View local usage & health metrics
sifony help                            # Full command list
```

## Unified Agent Hub

Manage context across all your AI agents from one local store (`~/.sifony/`):

```bash
# 1. Detect installed agents (antigravity, vscode, claude-code, codex, hermes, openclaw)
sifony agents
sifony list                      # 3-state view: managed, local, unsupported

# 2. Import existing skills, rules, prompts & MCP configs into ~/.sifony/ (secrets -> ${VAR})
sifony migrate --dry-run
sifony migrate

# 3. Push enabled items out to agents (with pre-sync snapshot + undo)
sifony sync --mode copy          # or --mode link
sifony sync --rollback           # undo last sync cleanly

# 4. Back up & restore across devices (0600 archive, secrets redacted, logs opt-in)
sifony backup --out sifony.tar.gz
sifony restore sifony.tar.gz --on-conflict skip
```

*Safe by default: `migrate` never modifies source agent files, conflict backups go under `~/.sifony/snapshots/conflicts/`, and `restore` validates all archive paths against traversal and symlink escapes.*

## Connect via MCP (7 Clean Tools)

Run `sifony mcp` as a local stdio MCP server:

```json
{
  "mcpServers": {
    "sifony": {
      "command": "sifony",
      "args": ["mcp"]
    }
  }
}
```

Listed on [Glama](https://glama.ai/mcp/servers/oldtechnologies/sifony) - browse tools, check its quality score, or test it with MCP Inspector.

[![oldtechnologies/sifony MCP server](https://glama.ai/mcp/servers/oldtechnologies/sifony/badges/score.svg)](https://glama.ai/mcp/servers/oldtechnologies/sifony)

It exposes 7 short tools (old `sifony_*` names still work as aliases):

| Tool | What it does |
|---|---|
| `recall` | Show recent work events |
| `search` | Search past events by keyword |
| `record` | Save a note, milestone, or event |
| `digest` | Return a daily summary |
| `pin` | Save an important decision or fact |
| `profile` | Return your short `<1 KB` profile card |
| `metrics` | Return local usage, success rates & top error types |

## Supported Agents

`antigravity` · `claude-code` · `codex` · `hermes` · `openclaw` · `vscode`

Agent skill prompt included at [`skills/sifony-memory`](skills/sifony-memory).

## Privacy & Safety

- Everything stays inside `~/.sifony/` (optional Obsidian daily Markdown export).
- Secrets and tokens are redacted before anything is written to disk.
- Sensitive paths (`.env`, `*.pem`, `*.key`, etc.) are blocked by `.sifonyignore`.
- Read-only actions (like viewing files) are skipped to keep logs small and clean.
- Hooks always fail open (`exit 0`) so Sifony never blocks your AI tool.

See [SECURITY.md](SECURITY.md) for reporting security issues.

## FAQ

**Does Sifony need an API key or internet?**
No. Core capture, recall, search, pin, digest, compact, and MCP work 100% offline.

**Will it slow down my AI agent?**
No. The Rust binary runs in milliseconds and skips noisy read-only calls.

**How do I update?**
- Homebrew: `brew upgrade oldtechnologies/tap/sifony`
- uv: `uv tool upgrade sifony`
- pip: `pip install -U sifony`
- Cargo: `cargo install sifony-cli`

**How do I uninstall?**
Run `curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/clean.sh | bash` (or `./clean.sh` from a cloned repo; or `brew uninstall sifony`, `uv tool uninstall sifony`, `pip uninstall sifony`, `cargo uninstall sifony-cli`).

## Contributing

Bug reports, ideas, and PRs are welcome! Start a thread in [Discussions](https://github.com/oldtechnologies/sifony/discussions), pick a [`good first issue`](https://github.com/oldtechnologies/sifony/labels/good%20first%20issue), or see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT - [Old Technologies](https://github.com/oldtechnologies/sifony)

<!-- mcp-name: io.github.oldtechnologies/sifony -->
