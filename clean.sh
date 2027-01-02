#!/usr/bin/env bash
# sifony clean — remove sifony installation artifacts everywhere
# curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/clean.sh | bash
set -uo pipefail

VERSION="${SIFONY_VERSION:-0.2.4}" # x-release-please-version
INSTALL_DIR="$HOME/.sifony"
HERMES_PLUGIN_DIR="$HOME/.hermes/plugins/sifony"
LOG="$INSTALL_DIR/install.log"

log() { echo "[sifony-clean] $*"; }
err() { echo "[sifony-clean] ERROR: $*" >&2; }
warn() { echo "[sifony-clean] WARNING: $*" >&2; }
have_cmd() { command -v "$1" >/dev/null 2>&1; }

# Portable timeout wrapper (uses timeout or gtimeout when available)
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
sifony clean v$VERSION — remove all sifony installation artifacts

Usage:
  ./clean.sh [options]

Options:
  -h, --help    Show this help message and exit
EOF
}

for arg in "$@"; do
  case "$arg" in
    -h|--help)
      print_usage
      exit 0
      ;;
    *)
      err "Unknown option: $arg"
      print_usage >&2
      exit 1
      ;;
  esac
done

echo ""
echo "=========================================="
echo "  sifony clean — removing all artifacts"
echo "=========================================="

# ── remove Antigravity IDE sifony extension & registration ─────────

antigravity_ext_root="$HOME/.antigravity-ide/extensions"
removed_antigravity=0
if [[ -d "$antigravity_ext_root" ]]; then
  for antigravity_ext_dir in "$antigravity_ext_root"/oldtechnologies.sifony-*-universal "$antigravity_ext_root"/oldtecky.sifony-*-universal; do
    if [[ -d "$antigravity_ext_dir" ]]; then
      rm -rf "$antigravity_ext_dir"
      log "removed $antigravity_ext_dir"
      removed_antigravity=1
    fi
  done
fi
if [[ "$removed_antigravity" -eq 0 ]]; then
  log "$antigravity_ext_root/oldtechnologies.sifony-*-universal not found — skipping"
fi

antigravity_ext_json="$antigravity_ext_root/extensions.json"
if [[ -f "$antigravity_ext_json" ]] && have_cmd python3; then
  python3 - "$antigravity_ext_json" <<'PYEOF'
import json
import sys

path = sys.argv[1]
try:
    with open(path, "r", encoding="utf-8") as f:
        data = json.load(f)
    if isinstance(data, list):
        filtered = [
            entry for entry in data
            if not (isinstance(entry, dict) and entry.get("identifier", {}).get("id") in {"oldtechnologies.sifony", "oldtecky.sifony"})
        ]
        if len(filtered) != len(data):
            with open(path, "w", encoding="utf-8") as f:
                json.dump(filtered, f, indent=2)
except Exception as exc:
    sys.stderr.write(f"[sifony-clean] WARNING: failed to clean {path}: {exc}\n")
PYEOF
  log "cleaned oldtechnologies.sifony entry from $antigravity_ext_json"
fi

# ── remove ~/.sifony and ~/.local/bin/sifony ────────────────────────

if [[ -f "$HOME/.local/bin/sifony" ]]; then
  rm -f "$HOME/.local/bin/sifony"
  log "removed $HOME/.local/bin/sifony"
fi

if [[ -d "$INSTALL_DIR" ]]; then
  rm -rf "$INSTALL_DIR"
  log "removed $INSTALL_DIR"
else
  log "$INSTALL_DIR not found — skipping"
fi

# ── remove ~/.hermes/plugins/sifony & skills/sifony ─────────────────

if [[ -d "$HERMES_PLUGIN_DIR" ]]; then
  rm -rf "$HERMES_PLUGIN_DIR"
  log "removed $HERMES_PLUGIN_DIR"
else
  log "$HERMES_PLUGIN_DIR not found — skipping"
fi

if [[ -d "$HOME/.hermes/skills/sifony" ]]; then
  rm -rf "$HOME/.hermes/skills/sifony"
  log "removed $HOME/.hermes/skills/sifony"
fi

# ── remove sifony hook from ~/.gemini/config/hooks.json (and legacy path) ──

for agy_hooks_json in "$HOME/.gemini/config/hooks.json" "$HOME/.gemini/antigravity/hooks.json"; do
  if [[ -f "$agy_hooks_json" ]] && have_cmd python3; then
    python3 - "$agy_hooks_json" <<'PYEOF'
import json
import sys
from pathlib import Path

p = Path(sys.argv[1])
try:
    data = json.loads(p.read_text(encoding="utf-8"))
except Exception:
    data = None

if isinstance(data, dict) and "sifony" in data:
    del data["sifony"]
    p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PYEOF
    log "removed sifony hook from $agy_hooks_json"
  fi
done

# ── disable sifony in Hermes (if enabled) ─────────────────────────

if have_cmd hermes; then
  if run_with_timeout 10 hermes plugins list 2>/dev/null | grep -q "sifony"; then
    run_with_timeout 10 hermes plugins disable sifony 2>/dev/null && log "disabled sifony plugin in Hermes" || \
      warn "failed to disable sifony plugin — run: hermes plugins disable sifony"
  else
    log "sifony not in Hermes plugin list — skipping disable"
  fi
else
  log "hermes command not found — skipping plugin disable"
fi

# ── remove OPENROUTER_API_KEY from shell configs (old installs) ─

for rc in "$HOME/.bashrc" "$HOME/.zshrc"; do
  if [[ -f "$rc" ]] && grep -qE "^[[:space:]]*(export[[:space:]]+)?OPENROUTER_API_KEY=" "$rc" 2>/dev/null; then
    cp -p "$rc" "$rc.bak.$(date +%s)"
    tmp_rc="$(mktemp "${rc}.XXXXXX")"
    grep_rc=0
    grep -vE "^[[:space:]]*(export[[:space:]]+)?OPENROUTER_API_KEY=" "$rc" > "$tmp_rc" || grep_rc=$?
    if [[ "$grep_rc" -le 1 ]]; then
      chmod 600 "$tmp_rc" 2>/dev/null || true
      mv -f "$tmp_rc" "$rc"
    else
      rm -f -- "$tmp_rc"
    fi
    log "removed OPENROUTER_API_KEY from $rc (backup saved as $rc.bak.*)"
  fi
done

# ── remove install log if it survived ───────────────────────────

if [[ -f "$LOG" ]]; then
  rm -f "$LOG"
  log "removed install log: $LOG"
fi

echo ""
echo "=========================================="
echo "  sifony clean complete"
echo "=========================================="
echo ""
echo "All sifony artifacts have been removed."
echo ""
echo "To re-install:"
echo "  curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash"
echo ""
