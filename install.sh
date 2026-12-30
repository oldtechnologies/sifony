#!/usr/bin/env bash
# sifony installer — one-command cross-host setup for Old Technologies
# curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash
set -uo pipefail

CHANNEL="${SIFONY_CHANNEL:-stable}"
if [[ "$CHANNEL" == "beta" ]]; then
  REPO_RAW="${REPO_RAW:-https://raw.githubusercontent.com/oldtechnologies/sifony/beta}"
else
  CHANNEL="stable"
  REPO_RAW="${REPO_RAW:-https://raw.githubusercontent.com/oldtechnologies/sifony/master}"
fi
case "$REPO_RAW" in
  https://*) ;;
  *) echo "[sifony] ERROR: REPO_RAW must use https:// scheme" >&2; exit 1 ;;
esac
INSTALL_DIR="$HOME/.sifony"
LOG="$INSTALL_DIR/install.log"
VERSION="${SIFONY_VERSION:-0.2.2}" # x-release-please-version

# Resolve directory where this script lives (empty when piped via curl | bash so we never trust $PWD)
if [[ -n "${BASH_SOURCE[0]:-}" ]]; then
  SCRIPT_DIR="$(cd "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
else
  SCRIPT_DIR=""
fi

# Runtime flags
NON_INTERACTIVE=0
SIFONY_ONLY_HOSTS="${SIFONY_ONLY_HOSTS:-}"

# ── helpers ───────────────────────────────────────────────────────

os_detect() {
  case "$(uname -s)" in
    Darwin*) echo "macos" ;;
    Linux*)  echo "linux" ;;
    CYGWIN*|MINGW*|MSYS*) echo "windows" ;;
    *) echo "unknown" ;;
  esac
}

have_cmd() { command -v "$1" >/dev/null 2>&1; }

log()   { echo "[sifony] $*"; }
err()   { echo "[sifony] ERROR: $*" >&2; }
warn()  { echo "[sifony] WARNING: $*" >&2; }

# Portable timeout wrapper (uses timeout or gtimeout when available; runs directly otherwise)
run_with_timeout() {
  local secs="$1"
  shift
  if have_cmd timeout; then
    timeout "$secs" "$@"
  elif have_cmd gtimeout; then
    gtimeout "$secs" "$@"
  else
    "$@"
  fi
}

print_usage() {
  cat <<EOF
sifony installer v$VERSION

Usage:
  ./install.sh [options]

Options:
  --skip <hosts>       Comma-separated hosts to skip (e.g. openclaw,codex)
  --only <hosts>       Comma-separated hosts to install exclusively
  --stable             Install from the stable channel (master branch, default)
  --beta               Install from the beta channel (beta branch, for testers/devs)
  -y, --yes            Non-interactive mode (auto-select ALL detected hosts)
  -v, --version        Print version and exit
  -h, --help           Show this help message and exit

Environment Variables:
  SIFONY_CHANNEL         Release channel: stable (default) or beta
  SIFONY_SKIP_HOSTS      Comma-separated hosts to skip
  SIFONY_INCLUDE_HOSTS   Comma-separated hosts to force-include
  SIFONY_ONLY_HOSTS      Comma-separated hosts to install exclusively
  SIFONY_VERSION         Version tag (default: $VERSION)
EOF
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --skip)
        if [[ $# -lt 2 ]]; then
          err "--skip requires a comma-separated host list"
          exit 1
        fi
        SIFONY_SKIP_HOSTS="$2"
        shift 2
        ;;
      --skip=*)
        SIFONY_SKIP_HOSTS="${1#*=}"
        shift
        ;;
      --only)
        if [[ $# -lt 2 ]]; then
          err "--only requires a comma-separated host list"
          exit 1
        fi
        SIFONY_ONLY_HOSTS="$2"
        shift 2
        ;;
      --only=*)
        SIFONY_ONLY_HOSTS="${1#*=}"
        shift
        ;;
      --beta)
        CHANNEL="beta"
        REPO_RAW="https://raw.githubusercontent.com/oldtechnologies/sifony/beta"
        shift
        ;;
      --stable)
        CHANNEL="stable"
        REPO_RAW="https://raw.githubusercontent.com/oldtechnologies/sifony/master"
        shift
        ;;
      -y|--yes|--non-interactive)
        NON_INTERACTIVE=1
        shift
        ;;
      -v|--version)
        echo "sifony $VERSION"
        exit 0
        ;;
      -h|--help)
        print_usage
        exit 0
        ;;
      *)
        err "Unknown option: $1"
        print_usage >&2
        exit 1
        ;;
    esac
  done
}

# ── host list parsing ─────────────────────────────────────────────

trim_ws() {
  local s="$1"
  s="${s#"${s%%[![:space:]]*}"}"
  s="${s%"${s##*[![:space:]]}"}"
  echo "$s"
}

parse_csv_to_buffer() {
  local raw="$1"
  _CSV_PARSED=()
  local item
  if [[ -n "$raw" ]]; then
    local -a parts=()
    IFS=',' read -ra parts <<< "$raw"
    for item in "${parts[@]+"${parts[@]}"}"; do
      item="$(trim_ws "$item")"
      [[ -n "$item" ]] && _CSV_PARSED+=("$item")
    done
  fi
}

init_host_filters() {
  SIFONY_SKIP_HOSTS="${SIFONY_SKIP_HOSTS:-}"
  parse_csv_to_buffer "$SIFONY_SKIP_HOSTS"
  SKIP_ARRAY=("${_CSV_PARSED[@]+"${_CSV_PARSED[@]}"}")

  SIFONY_INCLUDE_HOSTS="${SIFONY_INCLUDE_HOSTS:-}"
  parse_csv_to_buffer "$SIFONY_INCLUDE_HOSTS"
  INCLUDE_ARRAY=("${_CSV_PARSED[@]+"${_CSV_PARSED[@]}"}")

  parse_csv_to_buffer "$SIFONY_ONLY_HOSTS"
  ONLY_ARRAY=("${_CSV_PARSED[@]+"${_CSV_PARSED[@]}"}")
}

array_contains() {
  local needle="$1"
  shift
  local item
  for item in "$@"; do
    if [[ "$item" == "$needle" ]]; then
      return 0
    fi
  done
  return 1
}

is_skipped() {
  local host="$1"
  [[ ${#SKIP_ARRAY[@]} -eq 0 ]] && return 1
  array_contains "$host" "${SKIP_ARRAY[@]}"
}

is_included() {
  local host="$1"
  [[ ${#INCLUDE_ARRAY[@]} -eq 0 ]] && return 1
  array_contains "$host" "${INCLUDE_ARRAY[@]}"
}

is_only_allowed() {
  local host="$1"
  [[ ${#ONLY_ARRAY[@]} -eq 0 ]] && return 0
  array_contains "$host" "${ONLY_ARRAY[@]}"
}

# Section heading — clear visual separation between install steps
heading() {
  echo ""
  echo "══════════════════════════════════════════════════════════════════════════════"
  echo "  $1"
  echo "══════════════════════════════════════════════════════════════════════════════"
}

# Simple progress — newlines instead of \r so they never merge with next log line
progress_start() { echo "[sifony] ● $1…"; }
progress_done()  { echo "[sifony] ✓ $1 — done"; }
progress_fail()  { echo "[sifony] ✗ $1 — FAILED"; }

# ── dependency check ──────────────────────────────────────────────

# python3 is required (zero external Python dependencies needed).
ensure_python_deps() {
  heading "Checking Python dependencies"

  if ! have_cmd python3; then
    err "python3 is required but not installed."
    case "$OS" in
      macos) echo "  Install: brew install python" ;;
      linux) echo "  Install: sudo apt install python3" ;;
      windows) echo "  Install: https://python.org or winget/choco" ;;
    esac
    return 1
  fi

  log "python3 found: $(python3 --version 2>&1)"
  progress_done "zero-dependency Python runtime ready"
  return 0
}

# ── environment check ──────────────────────────────────────────────
ensure_tools() {
  local missing=0
  if ! have_cmd curl && ! have_cmd wget; then
    err "neither curl nor wget found — required for downloads"
    missing=1
  fi
  if ! have_cmd unzip; then
    warn "unzip not found — VSCode extension extraction will be skipped if selected"
  fi
  if ! have_cmd python3; then
    err "python3 not found — required for sifony_core"
    missing=1
  fi
  return $missing
}

# ── file provisioning ─────────────────────────────────────────────

# Copy a source file: prefer local SCRIPT_DIR copy, fall back to GitHub download.
# Returns 0 on success, 1 on failure.
provide_file() {
  local src_name="$1"
  local dest="$2"
  mkdir -p "$(dirname "$dest")"

  # Try local copy first (only when invoked from a real file path, never curl | bash)
  if [[ -n "$SCRIPT_DIR" && -f "$SCRIPT_DIR/$src_name" ]]; then
    if [[ "$SCRIPT_DIR/$src_name" -ef "$dest" ]]; then
      return 0
    fi
    cp "$SCRIPT_DIR/$src_name" "$dest" 2>>"$LOG" && return 0
  fi

  # Fall back to GitHub download (atomic temp file in destination dir)
  local dest_dir tmp_dest
  dest_dir="$(dirname "$dest")"
  tmp_dest="$(mktemp "${dest_dir}/.sifony_dl.XXXXXX" 2>>"$LOG")" || tmp_dest=""
  if [[ -n "$tmp_dest" ]]; then
    if have_cmd curl; then
      if curl --connect-timeout 5 --max-time 30 -fsSL "$REPO_RAW/$src_name" -o "$tmp_dest" 2>>"$LOG"; then
        mv -f "$tmp_dest" "$dest" && return 0
      fi
    elif have_cmd wget; then
      if wget --timeout=5 -q "$REPO_RAW/$src_name" -O "$tmp_dest" 2>>"$LOG"; then
        mv -f "$tmp_dest" "$dest" && return 0
      fi
    fi
    rm -f -- "$tmp_dest"
  fi

  err "could not fetch $src_name — no curl/wget, network unreachable, or file missing on GitHub"
  return 1
}

# ── host detection ──────────────────────────────────────────────

DETECTED=()

detect_hosts() {
  DETECTED=()

  # Hermes: command in PATH, config file exists, or explicitly included
  if have_cmd hermes || [[ -f "$HOME/.hermes/config.yaml" ]] || is_included "hermes"; then
    if ! is_skipped "hermes" && is_only_allowed "hermes"; then DETECTED+=("hermes"); fi
  fi

  # VSCode / forks: command in PATH, app directory exists, or explicitly included
  if have_cmd code || have_cmd cursor || have_cmd windsurf || have_cmd antigravity || [[ -d "$HOME/.antigravity-ide" ]] || is_included "vscode"; then
    if ! is_skipped "vscode" && is_only_allowed "vscode"; then DETECTED+=("vscode"); fi
  fi

  # OpenClaw: auto-detect if openclaw command exists or explicitly included
  if have_cmd openclaw || is_included "openclaw"; then
    if ! is_skipped "openclaw" && is_only_allowed "openclaw"; then DETECTED+=("openclaw"); fi
  fi

  # Codex: auto-detect if codex command exists or explicitly included
  if have_cmd codex || is_included "codex"; then
    if ! is_skipped "codex" && is_only_allowed "codex"; then DETECTED+=("codex"); fi
  fi

  # Claude: auto-detect if claude or claude-code command exists or explicitly included
  if have_cmd claude || have_cmd claude-code || is_included "claude"; then
    if ! is_skipped "claude" && is_only_allowed "claude"; then DETECTED+=("claude"); fi
  fi

  # Antigravity: auto-detect if antigravity command or ~/.gemini/antigravity exists
  if have_cmd antigravity || [[ -d "$HOME/.gemini/antigravity" ]] || is_included "antigravity"; then
    if ! is_skipped "antigravity" && is_only_allowed "antigravity"; then DETECTED+=("antigravity"); fi
  fi
}

host_label() {
  case "$1" in
    hermes)      echo "Hermes Agent" ;;
    vscode)      echo "VSCode / Forks (Antigravity, Cursor, etc.)" ;;
    openclaw)    echo "OpenClaw" ;;
    codex)       echo "Codex CLI" ;;
    claude)      echo "Claude Code" ;;
    antigravity) echo "Antigravity Agent (PostToolUse)" ;;
    *)           echo "$1" ;;
  esac
}

host_key_for_label() {
  case "$1" in
    "ALL") echo "ALL" ;;
    "Hermes Agent") echo "hermes" ;;
    "VSCode / Forks (Antigravity, Cursor, etc.)") echo "vscode" ;;
    "OpenClaw") echo "openclaw" ;;
    "Claude Code") echo "claude" ;;
    "Codex CLI") echo "codex" ;;
    "Antigravity Agent (PostToolUse)") echo "antigravity" ;;
    "QUIT") echo "QUIT" ;;
    *) echo "" ;;
  esac
}

# ── per-host installers ─────────────────────────────────────────

install_python_adapter() {
  local display_name="$1"
  local target="$2"
  local src_adapter="$3"
  local hook_hint="$4"

  heading "Installing $display_name adapter"
  rm -rf -- "$target"
  mkdir -p "$target"

  if ! provide_file "sifony_core.py" "$target/sifony_core.py"; then
    err "failed to install sifony_core.py for $display_name — check $LOG"
    return 1
  fi
  if ! provide_file "$src_adapter" "$target/adapter.py"; then
    err "failed to install $display_name adapter.py — check $LOG"
    return 1
  fi

  log "$display_name adapter files installed at $target — $hook_hint"
}

install_hermes() {
  heading "Installing Hermes Agent plugin"
  local target="$HOME/.hermes/plugins/sifony"
  rm -rf "$target"
  mkdir -p "$target"

  local files=(
    "adapters/hermes/__init__.py:$target/__init__.py"
    "adapters/hermes/plugin.yaml:$target/plugin.yaml"
    "sifony_core.py:$target/sifony_core.py"
  )
  local entry
  local count=${#files[@]}
  local i=0
  for entry in "${files[@]}"; do
    local src="${entry%%:*}"
    local dst="${entry##*:}"
    i=$((i+1))
    progress_start "installing Hermes file $i/$count: $src"
    if provide_file "$src" "$dst"; then
      progress_done "installed $src"
    else
      err "failed to install $src — check $LOG for download errors"
      return 1
    fi
  done

  if have_cmd hermes; then
    progress_start "enabling sifony plugin in Hermes"
    run_with_timeout 10 hermes plugins disable sifony >>"$LOG" 2>&1 || true
    if run_with_timeout 10 hermes plugins enable sifony >>"$LOG" 2>&1; then
      progress_done "sifony plugin enabled in Hermes"
    else
      warn "hermes plugins enable sifony failed — check $LOG"
      warn "Plugin files are installed but not enabled — run: hermes plugins enable sifony"
    fi
  else
    warn "hermes command not found — plugin files copied to $target but not enabled"
    warn "Run manually after install: hermes plugins enable sifony"
  fi

  # Install cross-agent memory skill for Hermes
  provide_file "skills/sifony-memory/SKILL.md" "$HOME/.hermes/skills/sifony/SKILL.md" >>"$LOG" 2>&1 || true

  log "Hermes plugin installed at $target"
}

upsert_antigravity_extension() {
  local ext_json="$1"
  local ext_uuid="$2"
  local publisher_uuid="$3"
  local ext_install_dir="$4"
  local ext_dir_name="$5"
  local now_ts="$6"

  python3 - "$ext_json" "$ext_uuid" "$publisher_uuid" "$ext_install_dir" "$ext_dir_name" "$VERSION" "$now_ts" <<'PYEOF'
import json
import shlex
import sys

ext_json, ext_uuid, publisher_uuid, ext_install_dir, ext_dir_name, version, now_ts = sys.argv[1:8]

with open(ext_json, "r", encoding="utf-8") as f:
    raw = f.read().strip()
    data = json.loads(raw) if raw else []

if not isinstance(data, list):
    data = []

# Remove any existing oldtechnologies.sifony (or legacy oldtecky.sifony) entries so re-installs are idempotent.
data = [
    entry for entry in data
    if not (
        isinstance(entry, dict)
        and entry.get("identifier", {}).get("id") in {"oldtechnologies.sifony", "oldtecky.sifony"}
    )
]

data.append({
    "identifier": {"id": "oldtechnologies.sifony", "uuid": ext_uuid},
    "version": version,
    "location": {
        "$mid": 1,
        "path": ext_install_dir,
        "scheme": "file",
    },
    "relativeLocation": ext_dir_name,
    "metadata": {
        "installedTimestamp": int(now_ts),
        "pinned": False,
        "source": "gallery",
        "id": ext_uuid,
        "publisherId": publisher_uuid,
        "publisherDisplayName": "Old Technologies",
        "targetPlatform": "universal",
        "updated": False,
        "private": False,
        "isPreReleaseVersion": False,
        "hasPreReleaseVersion": False,
    },
})

with open(ext_json, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
PYEOF
}

install_vscode() {
  heading "Installing VSCode extension adapter"
  local target="$INSTALL_DIR/adapters/vscode"
  mkdir -p "$target"

  if ! provide_file "adapters/vscode/extension.js" "$target/extension.js"; then
    err "failed to install VSCode adapter — check $LOG"
    return 1
  fi

  if ! provide_file "adapters/vscode/LICENSE" "$target/LICENSE"; then
    err "failed to install VSCode LICENSE — check $LOG"
    return 1
  fi

  local icon_line=""
  if provide_file "adapters/vscode/icon.png" "$target/icon.png"; then
    icon_line='"icon": "icon.png",'
  else
    warn "VSCode icon.png not found — packaging without custom icon"
  fi

  # Write README.md for VSCode extension
  cat > "$target/README.md" <<'READMEEOF'
# Sifony - Manages context for your agents - free, local, zero tokens

Zero-token, fail-open workspace activity collector for VSCode, Antigravity IDE, Cursor, Windsurf, Hermes Agent, Claude Code, Codex CLI, and OpenClaw.

## Features

- **Zero-token capture:** Logs workspace file saves into compact O(1) append-only `.jsonl` lines (`~/.sifony/logs/YYYY-MM-DD.jsonl`) without calling any LLM API.
- **Debounced & fail-open:** Uses a 2-second per-file save debounce, ignores untitled/non-file documents, and never blocks or slows down your editor.
- **Obsidian ready:** Optionally mirrors daily activity into Markdown notes in your Obsidian vault (`sink: "obsidian"` or `"both"`).
- **Cross-agent recall:** Lets all your AI coding tools share one work log via `sifony recall` and `sifony digest`.
- **Automatic secret redaction:** Masks tokens, API keys, and credential assignments before writing logs.

## Installation

Installed automatically by the Sifony installer:

```bash
curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash
```

## Extension Commands & Usage

- **Automatic capture:** Runs on startup (`onStartupFinished`) and records workspace file saves automatically.
- **Command Palette:** `Sifony: Check Status` (`sifony.helloWorld`) checks extension status.
- **Configuration (`~/.sifony/config.json`):** Manage sinks and vault settings with the CLI:
  ```bash
  sifony config --sink both --vault ~/Documents/MyVault
  sifony recall --last 20
  sifony digest
  sifony status
  ```

## Publisher & License

Published by **Old Technologies** under the MIT License.
READMEEOF

  # Write package.json for vsce packaging (plain JS, no TypeScript needed)
  cat > "$target/package.json" <<PKGEOF
{
  "name": "sifony",
  "displayName": "Sifony",
  "description": "Manages context for your agents - free, local, zero tokens.",
  "version": "$VERSION",
  "publisher": "oldtechnologies",
  $icon_line
  "repository": "https://github.com/oldtechnologies/sifony",
  "engines": {
    "vscode": "^1.80.0"
  },
  "activationEvents": [
    "onStartupFinished"
  ],
  "main": "./extension.js",
  "contributes": {
    "commands": [
      {
        "command": "sifony.helloWorld",
        "title": "Sifony: Check Status"
      }
    ]
  }
}
PKGEOF

  # Install vsce and build the extension
  progress_start "installing vsce (VS Code extension manager)"
  if have_cmd vsce; then
    progress_done "vsce already available"
  elif have_cmd npm; then
    local npm_prefix
    npm_prefix="$(npm config get prefix 2>/dev/null || echo "")"
    if [[ -n "$npm_prefix" ]]; then
      export PATH="$npm_prefix/bin:$PATH"
    fi
    if run_with_timeout 60 npm install -g vsce --silent 2>>"$LOG" || run_with_timeout 60 npm install -g vsce --force --silent 2>>"$LOG"; then
      progress_done "vsce installed"
    else
      progress_fail "vsce install failed — see $LOG"
      warn "VSCode extension will not be auto-installed"
      err "Install manually: npm install -g vsce --force && cd $target && vsce package"
      return 1
    fi
  else
    progress_fail "npm not found — cannot install VSCode extension"
    warn "VSCode extension will not be auto-installed"
    err "Install npm first, then: cd $target && npm install -g vsce && vsce package"
    return 1
  fi

  # Package as .vsix
  progress_start "building sifony VSCode extension (.vsix)"
  if (cd "$target" && run_with_timeout 120 vsce package --out "$target/sifony.vsix" 2>>"$LOG"); then
    progress_done "sifony.vsix built"
  else
    progress_fail "vsce package failed — see $LOG"
    warn "VSCode extension build skipped"
    err "Try manually: cd $target && vsce package"
    return 1
  fi

  # Install into VSCode / Cursor / Windsurf if CLI is available (non-fatal)
  local ide_cmd
  for ide_cmd in code cursor windsurf; do
    if have_cmd "$ide_cmd"; then
      if run_with_timeout 30 "$ide_cmd" --install-extension "$target/sifony.vsix" --force >>"$LOG" 2>&1; then
        progress_done "sifony installed in $ide_cmd"
      else
        warn "$ide_cmd --install-extension failed — see $LOG"
      fi
    fi
  done

  # Install into Antigravity IDE (VS Code fork extensions dir)
  local antigravity_ext_dir="$HOME/.antigravity-ide/extensions"
  if [[ -d "$HOME/.antigravity-ide" ]]; then
    if ! have_cmd unzip; then
      warn "unzip not found — cannot extract sifony.vsix into Antigravity IDE"
      return 1
    fi

    progress_start "installing sifony into Antigravity IDE"
    local ext_dir_name="oldtechnologies.sifony-${VERSION}-universal"
    local ext_install_dir="$antigravity_ext_dir/$ext_dir_name"
    rm -rf "$ext_install_dir" "$antigravity_ext_dir"/oldtechnologies.sifony-*-universal "$antigravity_ext_dir"/oldtecky.sifony-*-universal
    mkdir -p "$ext_install_dir"

    if unzip -o "$target/sifony.vsix" -d "$ext_install_dir" >>"$LOG" 2>&1; then
      if [[ -d "$ext_install_dir/extension" ]]; then
        mv "$ext_install_dir/extension/"* "$ext_install_dir/" 2>>"$LOG"
        rmdir "$ext_install_dir/extension" 2>/dev/null || true
      fi

      local ext_uuid="11111111-1111-1111-1111-111111111111"
      local publisher_uuid="22222222-2222-2222-2222-222222222222"
      local uuids
      if uuids=$(python3 -c "import uuid; print(uuid.uuid4(), uuid.uuid4())" 2>/dev/null); then
        ext_uuid="${uuids%% *}"
        publisher_uuid="${uuids##* }"
      fi

      local ext_json="$antigravity_ext_dir/extensions.json"
      local now_ts
      now_ts="$(date +%s)000"

      if [[ -f "$ext_json" ]]; then
        if upsert_antigravity_extension "$ext_json" "$ext_uuid" "$publisher_uuid" "$ext_install_dir" "$ext_dir_name" "$now_ts" 2>>"$LOG"; then
          progress_done "sifony installed in Antigravity IDE"
        else
          progress_fail "failed to update extensions.json"
          return 1
        fi
      else
        progress_fail "extensions.json not found"
        err "Extensions not registered — Antigravity IDE may not detect sifony"
        return 0
      fi
    else
      progress_fail "unzip failed — see $LOG"
      err "Copy $target/sifony.vsix to $antigravity_ext_dir/ manually"
      return 1
    fi
  else
    log "Antigravity IDE not found at ~/.antigravity-ide — .vsix saved at $target/sifony.vsix"
  fi

  log "VSCode extension adapter installed at $target"
}

install_openclaw() {
  install_python_adapter \
    "OpenClaw" \
    "$INSTALL_DIR/adapters/openclaw" \
    "adapters/openclaw/adapter.py" \
    "wire adapter.on_tool_start / on_tool_result into OpenClaw hooks"
}

install_codex() {
  install_python_adapter \
    "Codex CLI" \
    "$INSTALL_DIR/adapters/codex" \
    "adapters/codex/adapter.py" \
    "wire adapter.before_tool_call / after_tool_call into Codex"
}

install_claude() {
  install_python_adapter \
    "Claude Code" \
    "$INSTALL_DIR/adapters/claude-code" \
    "adapters/claude-code/adapter.py" \
    "wire adapter.pre_tool_use / post_tool_use into Claude Code"
}

install_antigravity() {
  install_python_adapter \
    "Antigravity Agent" \
    "$INSTALL_DIR/adapters/antigravity" \
    "adapters/antigravity/adapter.py" \
    "PostToolUse hook in ~/.gemini/config/hooks.json" || return 1

  local agy_config_dir="$HOME/.gemini/config"
  if [[ -d "$HOME/.gemini/antigravity" || -d "$agy_config_dir" ]]; then
    mkdir -p "$agy_config_dir"
    local hooks_json="$agy_config_dir/hooks.json"
    local legacy_hooks_json="$HOME/.gemini/antigravity/hooks.json"
    python3 - "$hooks_json" "$legacy_hooks_json" "$INSTALL_DIR/adapters/antigravity/adapter.py" <<'PYEOF'
import json
import shlex
import sys
from pathlib import Path

hooks_path = Path(sys.argv[1])
legacy_path = Path(sys.argv[2])
adapter_path = sys.argv[3]

data = {}
if hooks_path.is_file():
    try:
        parsed = json.loads(hooks_path.read_text(encoding="utf-8"))
        if isinstance(parsed, dict):
            data = parsed
    except Exception:
        data = {}

data["sifony"] = {
    "PostToolUse": [
        {
            "matcher": "*",
            "hooks": [
                {
                    "type": "command",
                    "command": f"python3 {shlex.quote(adapter_path)}",
                    "timeout": 5,
                }
            ],
        }
    ]
}

hooks_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")

# Clean up stale hook entry from legacy ~/.gemini/antigravity/hooks.json.
if legacy_path.is_file():
    try:
        legacy_data = json.loads(legacy_path.read_text(encoding="utf-8"))
        if isinstance(legacy_data, dict) and "sifony" in legacy_data:
            del legacy_data["sifony"]
            if legacy_data:
                legacy_path.write_text(json.dumps(legacy_data, indent=2) + "\n", encoding="utf-8")
            else:
                legacy_path.unlink()
    except Exception:
        pass
PYEOF
    log "registered PostToolUse hook in $hooks_json"
  fi
}

# ── terminal logo ─────────────────────────────────────────────────

print_logo() {
  echo ''
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣠⣤⣄⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣾⣿⣿⣿⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣴⣿⡏⠭⣻⣿⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣴⣿⡿⢋⡴⠿⣿⣿⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣴⣿⡿⢋⣴⡿⢃⣭⣾⣿⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣀⣠⣤⣤⣤⣤⣤⣤⣤⣤⣤⣤⣤⣤⣤⣤⡤⢊⣴⡥⢊⣴⣥⣤⣤⡄⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣠⣶⣿⣿⣿⣿⣿⣿⡿⢛⣛⣛⣛⣛⣛⣛⣛⣛⣋⣴⡿⢋⣴⡟⣛⢻⣿⡟⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣠⣾⣿⣿⠩⢙⣛⣛⣛⣋⣴⣿⣿⡿⢛⣛⣛⣛⣛⣛⣛⣋⣴⠿⠟⣡⣶⣿⠋⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣼⣿⢛⠻⠿⠿⠿⠟⣛⢻⣿⣿⡿⢋⣴⣿⠟⠛⠛⠛⠛⢩⢻⣿⣬⣼⡿⠟⠁⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣾⣿⣿⣶⣾⣿⣿⣿⣿⣶⣿⣿⡏⣴⣿⠟⣡⣾⣿⣿⣿⣿⠶⠿⠟⠛⠉⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⣼⡿⠛⢉⣁⣤⣤⣤⣤⣤⣤⣤⣤⠄⣧⣴⠀⣧⣤⣤⣤⣤⣤⡄⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠘⠁⣠⣾⣿⡟⠭⢻⣿⡿⢐⣺⣿⠟⣡⣿⡿⢀⣿⣿⡏⠍⣿⡿⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣼⣿⡿⢋⣴⣿⡿⢋⣴⣿⠟⣡⣾⡿⢋⣴⣿⡿⢡⣾⣿⡿⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⢀⣾⣿⠩⢰⣿⣿⢋⣴⣿⠟⣡⣾⢛⡋⣴⣿⣏⠤⣸⣿⡿⠋⢀⡄⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠼⠿⠿⠿⠿⠿⢿⢀⠿⢿⢸⠿⠿⠷⠾⠿⠿⠿⠿⠛⢉⣠⣶⡟⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⠀⠀⠀⣀⣤⣤⣴⣶⣶⣶⣶⣶⠞⣸⣶⡾⣸⣶⣶⣶⣶⣶⣶⣶⣶⣿⣿⣿⡿⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⠀⠀⣠⣴⡿⠻⣿⣏⢂⣩⣭⣭⣭⣥⣾⡿⣫⣾⣿⣿⣏⣒⣭⣭⣭⣭⣕⣊⣿⡟⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⠀⢠⣾⣿⠟⣡⣵⡿⢛⣛⣛⣛⣛⣛⣛⣫⣾⣿⣿⡿⢛⣛⣛⣛⡋⠌⣿⣿⡿⠋⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠀⣰⣿⣏⣒⣼⡿⢋⣴⡿⢛⣛⣛⣛⣛⣛⣛⣛⣛⣋⣴⣿⣿⣿⣿⣿⣿⡿⠋⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠰⠿⠿⠿⡿⢋⠴⡿⢋⠴⠿⠿⠿⠿⠿⠿⠿⠿⠿⠿⠿⠿⠿⠟⠛⠋⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⣶⣶⠶⢊⣴⡷⢊⣴⣷⠖⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⣿⣷⣭⡼⢋⣴⣿⡟⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⣿⣟⠭⢰⣿⡿⠋⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⣿⣿⣿⡿⠋⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀'
  echo '⠀⠀⠻⠿⠋'
  echo ''
  echo "SIFONY $VERSION"
  echo ''
}

# ── interactive arrow-key menu ────────────────────────────────────

show_menu() {
  # Build menu from detected hosts only (plus ALL and QUIT)
  local items=("ALL")
  for h in "${DETECTED[@]+"${DETECTED[@]}"}"; do
    items+=("$(host_label "$h")")
  done
  items+=("QUIT")

  # Non-interactive mode (--yes, or no interactive TTY available):
  # print logo once and default to ALL without clearing screen.
  if [[ "$NON_INTERACTIVE" -eq 1 ]] || { [[ ! -t 0 ]] && { [[ ! -t 1 ]] || ! (exec 3</dev/tty) 2>/dev/null; }; }; then
    print_logo
    MENU_CHOICE="ALL"
    log "non-interactive — defaulting to ALL"
    return
  fi

  # Support both direct execution (stdin is TTY) and `curl ... | bash` (read from /dev/tty)
  if [[ -t 0 ]]; then
    exec 3<&0
  else
    exec 3</dev/tty
  fi

  local saved_stty=""
  saved_stty="$(stty -g <&3 2>/dev/null || true)"
  stty -echo -icanon min 1 time 0 <&3 2>/dev/null || true

  cleanup_menu_tty() {
    echo -ne "\033[?25h"
    if [[ -n "$saved_stty" ]]; then
      stty "$saved_stty" <&3 2>/dev/null || true
    fi
    exec 3<&- 2>/dev/null || true
  }

  local total=${#items[@]}
  local selected=0

  # Hide cursor and ensure it is restored + exit cleanly on interrupt/termination
  echo -ne "\033[?25l"
  trap 'cleanup_menu_tty; echo ""; log "aborted."; exit 130' INT TERM

  draw() {
    clear 2>/dev/null || printf '\033[2J\033[H'
    print_logo
    echo ""
    echo "   Where do you want to install?"
    echo ""
    local i=0
    for item in "${items[@]}"; do
      if [[ $i -eq $selected ]]; then
        echo "   ▶ $item"
      else
        echo "     $item"
      fi
      i=$((i+1))
    done
    echo ""
    echo "   ↑↓ (or j/k) to move, Enter to select, q to quit"
  }

  move_selection() {
    local delta="$1"
    selected=$(( (selected + delta + total) % total ))
    draw
  }

  draw

  local idle=0
  while true; do
    IFS= read -rn1 -u 3 -t 30 key || {
      idle=$((idle + 1))
      if [[ $idle -ge 3 ]]; then
        cleanup_menu_tty
        trap - INT TERM
        err "no input for 90 seconds — defaulting to ALL"
        MENU_CHOICE="ALL"
        return
      fi
      continue
    }
    idle=0

    if [[ "$key" == $'\x1b' ]]; then
      if IFS= read -rn1 -u 3 -t 1 key2 && [[ "$key2" == "[" || "$key2" == "O" ]]; then
        IFS= read -rn1 -u 3 -t 1 key3 || key3=""
        case "${key2}${key3}" in
          '[A'|'OA') move_selection -1 ;;
          '[B'|'OB') move_selection 1 ;;
        esac
      fi
    elif [[ "$key" == "k" || "$key" == "K" ]]; then
      move_selection -1
    elif [[ "$key" == "j" || "$key" == "J" ]]; then
      move_selection 1
    elif [[ "$key" == "q" || "$key" == "Q" ]]; then
      selected=$((total - 1))
      break
    elif [[ "$key" == '' || "$key" == $'\r' || "$key" == $'\n' ]]; then
      break
    fi
  done

  cleanup_menu_tty
  trap - INT TERM
  MENU_CHOICE="${items[$selected]}"
}

install_host() {
  case "$1" in
    hermes)      install_hermes ;;
    vscode)      install_vscode ;;
    openclaw)    install_openclaw ;;
    codex)       install_codex ;;
    claude)      install_claude ;;
    antigravity) install_antigravity ;;
    *)           return 1 ;;
  esac
}

run_choice() {
  local choice="$MENU_CHOICE"
  local failed=0

  case "$choice" in
    QUIT)
      log "aborted."
      exit 0
      ;;

    ALL)
      for h in "${DETECTED[@]}"; do
        install_host "$h" || failed=1
      done
      ;;

    *)
      local hk
      hk="$(host_key_for_label "$choice")"
      if [[ -z "$hk" ]]; then
        log "unknown choice: $choice"
        failed=1
      else
        install_host "$hk" || failed=1
      fi
      ;;
  esac

  return $failed
}

show_summary() {
  local had_failures="$1"

  echo ""
  if [[ "$had_failures" -eq 1 ]]; then
    echo "══════════════════════════════════════════════════════════════════════════════"
    echo "  sifony $VERSION install — SOME STEPS FAILED"
    echo "══════════════════════════════════════════════════════════════════════════════"
    echo ""
    echo "Some installations did not complete successfully."
    echo "Log file: $LOG"
    echo ""
    echo "To retry:"
    echo "  curl -fsSL $REPO_RAW/install.sh | bash"
    echo ""
    echo "Or skip hosts you don't need:"
    echo "  SIFONY_SKIP_HOSTS=\"openclaw,codex\" ./install.sh"
    echo ""
  else
    echo "=========================================="
    echo "  sifony $VERSION install complete"
    echo "=========================================="
    echo ""
    echo "Installed at:"
    echo "  Core:         $INSTALL_DIR/sifony_core.py"
    echo "  CLI:          $HOME/.local/bin/sifony"
    echo "  Adapters:     $INSTALL_DIR/adapters/"
    echo "  Hermes plugin: $HOME/.hermes/plugins/sifony/  (if Hermes was selected)"
    if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
      echo ""
      echo "Add ~/.local/bin to your PATH to run 'sifony' directly:"
      echo "  export PATH=\"\$HOME/.local/bin:\$PATH\""
    fi
    echo ""
    echo "To re-run the installer later:"
    echo "  curl -fsSL $REPO_RAW/install.sh | bash"
    echo ""
  fi
}

main() {
  parse_args "$@"
  init_host_filters

  OS="$(os_detect)"
  log "OS: $OS"
  mkdir -p "$INSTALL_DIR"
  chmod 700 "$INSTALL_DIR" 2>/dev/null || true

  if [[ ${#SKIP_ARRAY[@]} -gt 0 ]]; then
    log "Skipping hosts: ${SKIP_ARRAY[*]:-}"
  fi
  if [[ ${#INCLUDE_ARRAY[@]} -gt 0 ]]; then
    log "Including hosts: ${INCLUDE_ARRAY[*]:-}"
  fi
  if [[ ${#ONLY_ARRAY[@]} -gt 0 ]]; then
    log "Only hosts: ${ONLY_ARRAY[*]:-}"
  fi

  if ! ensure_tools; then
    err "Required tools missing — aborting."
    show_summary 1
    exit 1
  fi

  if ! ensure_python_deps; then
    err "python3 dependency check failed — aborting."
    show_summary 1
    exit 1
  fi

  # Always install core and CLI modules to ~/.sifony/
  if ! provide_file "sifony_core.py" "$INSTALL_DIR/sifony_core.py"; then
    err "core file not available locally or on GitHub — check $LOG"
    show_summary 1
    exit 1
  fi
  if provide_file "sifony_cli.py" "$INSTALL_DIR/sifony_cli.py"; then
    mkdir -p "$HOME/.local/bin"
    cat > "$HOME/.local/bin/sifony" <<'CLIEOF'
#!/usr/bin/env bash
exec python3 "$HOME/.sifony/sifony_cli.py" "$@"
CLIEOF
    chmod +x "$HOME/.local/bin/sifony"
  else
    warn "sifony_cli.py could not be fetched — CLI wrapper skipped"
  fi

  # Install shared cross-agent memory skill/rule reference
  provide_file "skills/sifony-memory/SKILL.md" "$INSTALL_DIR/SKILL.md" >>"$LOG" 2>&1 || true

  # Initialize default config.json if absent (never overwrite user settings)
  if [[ ! -f "$INSTALL_DIR/config.json" ]]; then
    mkdir -p "$INSTALL_DIR/logs"
    chmod 700 "$INSTALL_DIR/logs" 2>/dev/null || true
    python3 - "$INSTALL_DIR/config.json" "$INSTALL_DIR/logs" "$CHANNEL" <<'PYCFG'
import json, pathlib, sys
cfg = {
    "schema_v": 1,
    "sink": "jsonl",
    "log_dir": sys.argv[2],
    "obsidian_vault": "",
    "obsidian_folder": "Sifony",
    "ignore_reads": True,
    "max_target_len": 160,
    "channel": sys.argv[3],
    "auto_update": False,
}
pathlib.Path(sys.argv[1]).write_text(json.dumps(cfg, indent=2) + "\n", encoding="utf-8")
PYCFG
    chmod 600 "$INSTALL_DIR/config.json" 2>/dev/null || true
  fi

  # Initialize default .sifonyignore if absent (never overwrite user rules)
  if [[ ! -f "$INSTALL_DIR/.sifonyignore" ]]; then
    cat > "$INSTALL_DIR/.sifonyignore" <<'IGNEOF'
# Sifony ignore patterns (one glob per line)
.env
.env.*
*.pem
*.key
*.p12
*.pfx
id_rsa*
id_ed25519*
*secret*
IGNEOF
  fi

  # Safely merge sifony MCP server into ~/.gemini/config/mcp_config.json when present
  local agy_mcp="$HOME/.gemini/config/mcp_config.json"
  if [[ -f "$agy_mcp" ]] && have_cmd python3; then
    python3 - "$agy_mcp" "$HOME/.local/bin/sifony" <<'PYEOF'
import json
import shutil
import sys
from pathlib import Path

mcp_path = Path(sys.argv[1])
sifony_bin = sys.argv[2]
try:
    data = json.loads(mcp_path.read_text(encoding="utf-8"))
except Exception:
    raise SystemExit(0)
if not isinstance(data, dict):
    raise SystemExit(0)
servers = data.setdefault("mcpServers", {})
if isinstance(servers, dict) and "sifony" not in servers:
    shutil.copy2(mcp_path, mcp_path.with_suffix(".json.bak"))
    servers["sifony"] = {"command": sifony_bin, "args": ["mcp"]}
    mcp_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PYEOF
  fi

  detect_hosts

  if [[ ${#DETECTED[@]} -eq 0 ]]; then
    log "No supported hosts detected. Installed core only."
    show_summary 0
    exit 0
  fi

  log "Detected hosts: $(printf '%s ' "${DETECTED[@]}")"

  show_menu
  run_choice
  local install_result=$?

  show_summary "$install_result"

  if [[ "$install_result" -ne 0 ]]; then
    exit 1
  fi
}

main "$@"
