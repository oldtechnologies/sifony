---
name: sift-memory
description: Load cross-agent context at task start and record non-file-edit milestones/spikes into Sift's zero-token local memory.
---

# Sift Cross-Agent Memory

Sift (`~/.local/bin/sift`) shares recent work across Hermes, Claude Code, Codex, OpenClaw, and VSCode/Antigravity/Cursor with zero LLM tokens.

## At Task Start (Recall Context)
When starting work in a project, check what other agents or IDEs recently changed:
```bash
sift recall --last 15 --project <project-name>
```

## After a Spike, Decision, or Milestone (Record Context)
File edits and commands are captured automatically by hooks, but pure design decisions or spikes are not. Record a 1-line summary:
```bash
sift record --host <agent-name> --tool spike --args "<concise 1-line summary>" --project <project-name>
```
