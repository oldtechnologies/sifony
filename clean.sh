#!/usr/bin/env bash
# sift clean — remove sift installation artifacts everywhere
# curl -fsSL https://raw.githubusercontent.com/oldtecky/sift/master/clean.sh | bash
set -uo pipefail

VERSION="${SIFT_VERSION:-0.1.0}"
INSTALL_DIR="$HOME/.sift"
HERMES_PLUGIN_DIR="$HOME/.hermes/plugins/sift"
LOG="$INSTALL_DIR/install.log"

log() { echo "[sift-clean] $*"; }
err() { echo "[sift-clean] ERROR: $*" >&2; }
warn() { echo "[sift-clean] WARNING: $*" >&2; }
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
sift clean v$VERSION — remove all sift installation artifacts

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
echo "  sift clean — removing all artifacts"
echo "=========================================="

# ── remove Antigravity IDE sift extension & registration ─────────

antigravity_ext_root="$HOME/.antigravity-ide/extensions"
removed_antigravity=0
if [[ -d "$antigravity_ext_root" ]]; then
  for antigravity_ext_dir in "$antigravity_ext_root"/oldtecky.sift-*-universal; do
    if [[ -d "$antigravity_ext_dir" ]]; then
      rm -rf "$antigravity_ext_dir"
      log "removed $antigravity_ext_dir"
      removed_antigravity=1
    fi
  done
fi
if [[ "$removed_antigravity" -eq 0 ]]; then
  log "$antigravity_ext_root/oldtecky.sift-*-universal not found — skipping"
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
            if not (isinstance(entry, dict) and entry.get("identifier", {}).get("id") == "oldtecky.sift")
        ]
        if len(filtered) != len(data):
            with open(path, "w", encoding="utf-8") as f:
                json.dump(filtered, f, indent=2)
except Exception as exc:
    sys.stderr.write(f"[sift-clean] WARNING: failed to clean {path}: {exc}\n")
PYEOF
  log "cleaned oldtecky.sift entry from $antigravity_ext_json"
fi

# ── remove ~/.sift and ~/.local/bin/sift ────────────────────────

if [[ -f "$HOME/.local/bin/sift" ]]; then
  rm -f "$HOME/.local/bin/sift"
  log "removed $HOME/.local/bin/sift"
fi

if [[ -d "$INSTALL_DIR" ]]; then
  rm -rf "$INSTALL_DIR"
  log "removed $INSTALL_DIR"
else
  log "$INSTALL_DIR not found — skipping"
fi

# ── remove ~/.hermes/plugins/sift & skills/sift ─────────────────

if [[ -d "$HERMES_PLUGIN_DIR" ]]; then
  rm -rf "$HERMES_PLUGIN_DIR"
  log "removed $HERMES_PLUGIN_DIR"
else
  log "$HERMES_PLUGIN_DIR not found — skipping"
fi

if [[ -d "$HOME/.hermes/skills/sift" ]]; then
  rm -rf "$HOME/.hermes/skills/sift"
  log "removed $HOME/.hermes/skills/sift"
fi

# ── disable sift in Hermes (if enabled) ─────────────────────────

if have_cmd hermes; then
  if run_with_timeout 10 hermes plugins list 2>/dev/null | grep -q "sift"; then
    run_with_timeout 10 hermes plugins disable sift 2>/dev/null && log "disabled sift plugin in Hermes" || \
      warn "failed to disable sift plugin — run: hermes plugins disable sift"
  else
    log "sift not in Hermes plugin list — skipping disable"
  fi
else
  log "hermes command not found — skipping plugin disable"
fi

# ── remove OPENROUTER_API_KEY from shell configs (old installs) ─

for rc in "$HOME/.bashrc" "$HOME/.zshrc"; do
  if [[ -f "$rc" ]] && grep -qE "^[[:space:]]*(export[[:space:]]+)?OPENROUTER_API_KEY=" "$rc" 2>/dev/null; then
    cp "$rc" "$rc.bak.$(date +%s)"
    grep -vE "^[[:space:]]*(export[[:space:]]+)?OPENROUTER_API_KEY=" "$rc" > "$rc.tmp" && mv "$rc.tmp" "$rc"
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
echo "  sift clean complete"
echo "=========================================="
echo ""
echo "All sift artifacts have been removed."
echo ""
echo "To re-install:"
echo "  curl -fsSL https://raw.githubusercontent.com/oldtecky/sift/master/install.sh | bash"
echo ""
