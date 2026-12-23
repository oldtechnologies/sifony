<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo.png" alt="Sifony" width="120">
  </picture>
</p>

<h1 align="center">Sifony</h1>
<p align="center"><strong>One memory for all your AI agents — free, local, and private.</strong></p>

<p align="center">
  <a href="https://github.com/oldtechnologies/sifony/releases"><img src="https://img.shields.io/github/v/release/oldtechnologies/sifony?style=flat-square" alt="Release"></a>
  <a href="https://pypi.org/project/sifony/"><img src="https://img.shields.io/pypi/v/sifony?style=flat-square" alt="PyPI"></a>
  <a href="https://crates.io/crates/sifony-cli"><img src="https://img.shields.io/crates/v/sifony-cli?style=flat-square" alt="Crates.io"></a>
  <a href="https://marketplace.visualstudio.com/items?itemName=oldtechnologies.sifony"><img src="https://img.shields.io/visual-studio-marketplace/v/oldtechnologies.sifony?style=flat-square&label=VS%20Code" alt="VS Code Marketplace"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/oldtechnologies/sifony/stargazers"><img src="https://img.shields.io/github/stars/oldtechnologies/sifony?style=flat-square" alt="Stars"></a>
</p>

<p align="center">
  Stop repeating yourself when you switch between Claude Code, Antigravity, Codex, Hermes, OpenClaw, and VS Code.<br>
  Sifony saves what your agents do in plain local files on your computer — no cloud, no Docker, no API keys, no extra tokens.
</p>

<p align="center">
  <img src="assets/demo.gif" alt="Sifony install and cross-agent recall demo" width="880">
</p>

---

## Why Sifony?

| | Sifony | Self-hosted DB / Docker tools | Cloud memory APIs |
|---|---|---|---|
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
| Rust binary size | **1.4 MB** |
| `sifony record` latency (median / p95) | **6.8 ms / 7.8 ms** |
| `sifony recall --last 10` latency (median) | **5.3 ms** |
| Python fallback `record` (median) | **86.6 ms** |
| 1,000 events on disk (raw JSONL) | **137 KB** |
| 1,000 events compacted (`.gz`) | **6 KB** |
| Background daemons / LLM calls | **0 / 0** |

*Trade-off: keyword search over local JSONL instead of vector/semantic search — keeping Sifony fast, auditable, and zero-dependency.*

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

*(Homebrew, pip, uv, and Cargo only install the `sifony` command — they never change your agent configs automatically. Run `install.sh` once if you want automatic hook setup.)*

## How It Works (3 Steps)

1. **You work with any AI agent.** Sifony quietly notes what files changed, what ran, and what failed.
2. **Passwords and secrets are scrubbed.** API keys, tokens, and files listed in `.sifonyignore` (like `.env` and `*.pem`) are never saved.
3. **Your next agent remembers.** Switch tools and ask what happened — it reads your local `~/.sifony/` memory with zero extra setup.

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
sifony help                            # Full command list
```

## Connect via MCP (6 Clean Tools)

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

Listed on [Glama](https://glama.ai/mcp/servers/oldtechnologies/sifony) — browse tools, check its quality score, or test it with MCP Inspector.

[![oldtechnologies/sifony MCP server](https://glama.ai/mcp/servers/oldtechnologies/sifony/badges/score.svg)](https://glama.ai/mcp/servers/oldtechnologies/sifony)

It exposes 6 short tools (old `sifony_*` names still work as aliases):

| Tool | What it does |
|---|---|
| `recall` | Show recent work events |
| `search` | Search past events by keyword |
| `record` | Save a note, milestone, or event |
| `digest` | Return a daily summary |
| `pin` | Save an important decision or fact |
| `profile` | Return your short `<1 KB` profile card |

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
- Homebrew: `brew upgrade sifony`
- uv: `uv tool upgrade sifony`
- pip: `pip install -U sifony`
- Cargo: `cargo install sifony-cli`

**How do I uninstall?**
Run `curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/clean.sh | bash` (or `./clean.sh` from a cloned repo; or `brew uninstall sifony`, `uv tool uninstall sifony`, `pip uninstall sifony`, `cargo uninstall sifony-cli`).

## Contributing

Bug reports, ideas, and PRs are welcome! Start a thread in [Discussions](https://github.com/oldtechnologies/sifony/discussions), pick a [`good first issue`](https://github.com/oldtechnologies/sifony/labels/good%20first%20issue), or see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT — [Old Technologies](https://github.com/oldtechnologies/sifony)

<!-- mcp-name: io.github.oldtechnologies/sifony -->
