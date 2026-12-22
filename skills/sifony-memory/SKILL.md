---
name: sifony-memory
description: Load cross-agent context at task start and record non-file-edit milestones/spikes into Sifony's zero-token local memory.
---

# Sifony Cross-Agent Memory

Sifony (`~/.local/bin/sifony`) shares recent work across Hermes, Claude Code, Codex, OpenClaw, and VSCode/Antigravity/Cursor with zero LLM tokens.

## At Task Start (Load Preferences + Context)
When starting work in a project, load the user's preferences, pinned decisions, and recent cross-agent activity (0 LLM tokens):
```bash
sifony profile --md --project <project-name>
sifony recall --last 15 --project <project-name>
```
If connected via MCP (`sifony mcp`), call `sifony_profile` and `sifony_recall` instead.

## After a Spike, Decision, or Milestone (Record Context)
File edits and commands are captured automatically by hooks, but pure design decisions or preferences are not. Save them cleanly:
```bash
sifony pin "<durable decision or preference>" --project <project-name>
sifony profile <key> "<value>"
sifony record --host <agent-name> --tool spike --args "<concise 1-line summary>" --project <project-name>
```
