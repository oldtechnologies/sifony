"""sifony_cli — CLI for Sifony (Manages context for your agents - free, local, zero tokens).

Provides ``version``, ``status``, ``doctor``, ``config``, ``recall``,
``digest``, and ``record`` subcommands with zero external API calls.
"""

from __future__ import annotations

import argparse
import datetime as _dt
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any, Optional, Sequence

import sifony_core

# Default directory where sifony adapters and logs are installed.
DEFAULT_INSTALL_DIR_NAME: str = ".sifony"

# Base GitHub raw URL template per release channel.
REPO_RAW_BASE: str = "https://raw.githubusercontent.com/oldtechnologies/sifony"


def channel_raw_base(channel: str = "stable") -> str:
    """Return the GitHub raw base URL for ``stable`` (master) or ``beta``."""
    branch = "beta" if str(channel).strip().lower() == "beta" else "master"
    return f"{REPO_RAW_BASE}/{branch}"


# Remote installer URL used when sifony_cli runs outside a local git checkout.
DEFAULT_INSTALL_URL: str = f"{REPO_RAW_BASE}/master/install.sh"

# Remote core file URL used by `sifony update` to inspect the latest version.
DEFAULT_CORE_URL: str = f"{REPO_RAW_BASE}/master/sifony_core.py"


@dataclass(frozen=True)
class HostSpec:
    """Declarative descriptor for an AI host's detection and adapter paths.

    Adding support for a new AI harness only requires appending a ``HostSpec``
    entry to ``HOST_REGISTRY``.

    @param name: Canonical host identifier (e.g. ``hermes``, ``claude``).
    @param commands: CLI binary names to probe on ``PATH``.
    @param home_markers: Relative paths under ``HOME`` indicating host presence.
    @param adapter_markers: Relative paths under ``HOME`` proving adapter install.
    """

    name: str
    commands: tuple[str, ...] = ()
    home_markers: tuple[str, ...] = ()
    adapter_markers: tuple[str, ...] = ()


# Extensible registry of built-in AI hosts and IDE forks.
HOST_REGISTRY: tuple[HostSpec, ...] = (
    HostSpec(
        name="hermes",
        commands=("hermes",),
        home_markers=(".hermes/config.yaml",),
        adapter_markers=(".hermes/plugins/sifony/__init__.py",),
    ),
    HostSpec(
        name="vscode",
        commands=("code", "cursor", "windsurf", "antigravity"),
        home_markers=(".antigravity-ide",),
        adapter_markers=(
            f"{DEFAULT_INSTALL_DIR_NAME}/adapters/vscode/extension.js",
            f".antigravity-ide/extensions/oldtechnologies.sifony-{sifony_core.VERSION}-universal/package.json",
        ),
    ),
    HostSpec(
        name="openclaw",
        commands=("openclaw",),
        adapter_markers=(f"{DEFAULT_INSTALL_DIR_NAME}/adapters/openclaw/adapter.py",),
    ),
    HostSpec(
        name="codex",
        commands=("codex",),
        adapter_markers=(f"{DEFAULT_INSTALL_DIR_NAME}/adapters/codex/adapter.py",),
    ),
    HostSpec(
        name="claude",
        commands=("claude", "claude-code"),
        adapter_markers=(f"{DEFAULT_INSTALL_DIR_NAME}/adapters/claude-code/adapter.py",),
    ),
    HostSpec(
        name="antigravity",
        commands=("antigravity",),
        home_markers=(".gemini/antigravity",),
        adapter_markers=(f"{DEFAULT_INSTALL_DIR_NAME}/adapters/antigravity/adapter.py",),
    ),
)


def _home_dir() -> Path:
    """Resolve the current user's home directory, respecting ``HOME`` / ``USERPROFILE``.

    @return: Path object pointing to the active home directory.
    """
    return sifony_core.home_dir()


def _is_host_detected(spec: HostSpec, base_home: Path) -> bool:
    """Return True if any command or home marker for ``spec`` is present."""
    if any(shutil.which(cmd) for cmd in spec.commands):
        return True
    return any((base_home / rel).exists() for rel in spec.home_markers)


def _is_adapter_installed(spec: HostSpec, base_home: Path) -> bool:
    """Return True if any adapter artifact for ``spec`` is installed."""
    return any((base_home / rel).is_file() for rel in spec.adapter_markers)


def collect_status(
    home: Optional[Path] = None,
    registry: Sequence[HostSpec] = HOST_REGISTRY,
) -> dict[str, Any]:
    """Collect installation status for sifony core, config, hosts, and adapters.

    @param home: Optional home directory override (defaults to user home).
    @param registry: Sequence of ``HostSpec`` entries to inspect.
    @return: Dictionary summarizing version, install paths, config, and host arrays.
    """
    base_home = home or _home_dir()
    install_dir = base_home / DEFAULT_INSTALL_DIR_NAME

    detected_hosts: list[str] = [
        spec.name for spec in registry if _is_host_detected(spec, base_home)
    ]
    installed_adapters: list[str] = [
        spec.name for spec in registry if _is_adapter_installed(spec, base_home)
    ]

    # Also discover any custom adapters placed in ~/.sifony/adapters/<name>/
    adapters_root = install_dir / "adapters"
    if adapters_root.is_dir():
        known_dirs = {"claude-code": "claude"}
        for child in sorted(adapters_root.iterdir(), key=lambda p: p.name):
            if not child.is_dir():
                continue
            mapped = known_dirs.get(child.name, child.name)
            if mapped not in installed_adapters and any(child.iterdir()):
                installed_adapters.append(mapped)

    cfg = sifony_core.load_config(home=base_home)
    return {
        "version": sifony_core.VERSION,
        "install_dir": str(install_dir),
        "core_installed": (install_dir / "sifony_core.py").is_file(),
        "config": asdict(cfg),
        "detected_hosts": detected_hosts,
        "installed_adapters": installed_adapters,
    }


def _restore_project_file(rel_name: str, dest: Path, *, channel: Optional[str] = None) -> bool:
    """Restore a project file from local checkout or GitHub raw for the active channel."""
    local_src = Path(__file__).resolve().parent / rel_name
    dest.parent.mkdir(parents=True, exist_ok=True)
    try:
        if local_src.is_file():
            if local_src.resolve() != dest.resolve():
                shutil.copy2(local_src, dest)
            return True
        active_channel = channel or sifony_core.load_config().channel
        url = f"{channel_raw_base(active_channel)}/{rel_name}"
        if not url.startswith("https://"):
            return False
        max_bytes = 2 * 1024 * 1024  # 2 MiB cap for remote helper scripts
        with urllib.request.urlopen(url, timeout=15) as resp:
            data = resp.read(max_bytes + 1)
        if len(data) > max_bytes:
            return False
        dest.write_bytes(data)
        return True
    except Exception:
        return False


def _is_valid_json_file(path: Path) -> bool:
    """Return True if ``path`` exists and contains valid JSON."""
    if not path.is_file():
        return False
    try:
        json.loads(path.read_text(encoding="utf-8"))
        return True
    except Exception:
        return False


def _repair_installation(base_home: Path) -> list[str]:
    """Attempt to repair missing or corrupted critical sifony files.

    @param base_home: Active user home directory.
    @return: List of human-readable descriptions of repairs performed.
    """
    fixed: list[str] = []
    install_dir = base_home / DEFAULT_INSTALL_DIR_NAME
    logs_dir = install_dir / "logs"

    if not install_dir.is_dir():
        install_dir.mkdir(parents=True, exist_ok=True)
        fixed.append(f"created {install_dir}")
    if not logs_dir.is_dir():
        logs_dir.mkdir(parents=True, exist_ok=True)
        fixed.append(f"created {logs_dir}")

    core_dest = install_dir / "sifony_core.py"
    if not core_dest.is_file() or core_dest.stat().st_size == 0:
        if _restore_project_file("sifony_core.py", core_dest):
            fixed.append(f"restored {core_dest}")

    cli_dest = install_dir / "sifony_cli.py"
    if not cli_dest.is_file() or cli_dest.stat().st_size == 0:
        if _restore_project_file("sifony_cli.py", cli_dest):
            fixed.append(f"restored {cli_dest}")

    cfg_file = sifony_core.config_path(base_home)
    if not _is_valid_json_file(cfg_file):
        sifony_core.save_config(sifony_core.load_config(home=base_home), home=base_home)
        fixed.append(f"repaired {cfg_file}")

    cli_bin = base_home / ".local" / "bin" / "sifony"
    if not cli_bin.is_file() or not os.access(cli_bin, os.X_OK):
        cli_bin.parent.mkdir(parents=True, exist_ok=True)
        cli_bin.write_text('#!/usr/bin/env bash\nexec python3 "$HOME/.sifony/sifony_cli.py" "$@"\n', encoding="utf-8")
        cli_bin.chmod(0o755)
        fixed.append(f"restored {cli_bin}")

    if core_dest.is_file():
        for adapter_dir in (
            base_home / ".hermes" / "plugins" / "sifony",
            install_dir / "adapters" / "openclaw",
            install_dir / "adapters" / "codex",
            install_dir / "adapters" / "claude-code",
            install_dir / "adapters" / "antigravity",
        ):
            if adapter_dir.is_dir() and not (adapter_dir / "sifony_core.py").is_file():
                shutil.copy2(core_dest, adapter_dir / "sifony_core.py")
                fixed.append(f"synced sifony_core.py to {adapter_dir}")

    ext_json = base_home / ".antigravity-ide" / "extensions" / "extensions.json"
    if ext_json.is_file() and not _is_valid_json_file(ext_json):
        ext_json.write_text("[]", encoding="utf-8")
        fixed.append(f"reset corrupt {ext_json}")

    return fixed


def run_doctor(home: Optional[Path] = None, *, fix: bool = False) -> dict[str, Any]:
    """Run local environment and critical-file diagnostics, optionally repairing issues.

    @param home: Optional home directory override.
    @param fix: When True, repair missing/corrupt critical files and directories.
    @return: Dictionary containing check results, repairs performed, and ``ok`` boolean.
    """
    base_home = home or _home_dir()
    fixed: list[str] = _repair_installation(base_home) if fix else []

    status = collect_status(home=base_home)
    cfg = sifony_core.load_config(home=base_home)
    install_dir = base_home / DEFAULT_INSTALL_DIR_NAME
    installed = install_dir.is_dir()
    cfg_file = sifony_core.config_path(base_home)
    cli_bin = base_home / ".local" / "bin" / "sifony"
    ext_json = base_home / ".antigravity-ide" / "extensions" / "extensions.json"
    vault_ok = bool(cfg.obsidian_vault and Path(cfg.obsidian_vault).is_dir())

    missing_adapter_core = [
        str(d) for d in (
            base_home / ".hermes" / "plugins" / "sifony",
            install_dir / "adapters" / "openclaw",
            install_dir / "adapters" / "codex",
            install_dir / "adapters" / "claude-code",
            install_dir / "adapters" / "antigravity",
        )
        if d.is_dir() and not (d / "sifony_core.py").is_file()
    ]

    checks: dict[str, dict[str, Any]] = {
        "python3": {
            "ok": sys.version_info >= (3, 8),
            "detail": f"{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}",
        },
        "curl_or_wget": {
            "ok": bool(shutil.which("curl") or shutil.which("wget")),
            "detail": "curl" if shutil.which("curl") else ("wget" if shutil.which("wget") else "missing"),
        },
        "unzip": {
            "ok": bool(shutil.which("unzip")),
            "detail": shutil.which("unzip") or "missing (needed for VSCode extension)",
            "optional": True,
        },
        "core_files": {
            "ok": (install_dir / "sifony_core.py").is_file() and (install_dir / "sifony_cli.py").is_file(),
            "detail": "present" if ((install_dir / "sifony_core.py").is_file() and (install_dir / "sifony_cli.py").is_file()) else "missing core/cli in ~/.sifony",
            "optional": not installed,
        },
        "config_json": {
            "ok": _is_valid_json_file(cfg_file),
            "detail": "valid" if _is_valid_json_file(cfg_file) else "missing or corrupt config.json",
            "optional": not installed,
        },
        "cli_wrapper": {
            "ok": cli_bin.is_file() and os.access(cli_bin, os.X_OK),
            "detail": str(cli_bin) if (cli_bin.is_file() and os.access(cli_bin, os.X_OK)) else "missing or not executable",
            "optional": not installed,
        },
        "adapter_core_sync": {
            "ok": len(missing_adapter_core) == 0,
            "detail": "ok" if not missing_adapter_core else f"missing sifony_core.py in {', '.join(missing_adapter_core)}",
            "optional": not installed,
        },
        "antigravity_extensions_json": {
            "ok": (not ext_json.is_file()) or _is_valid_json_file(ext_json),
            "detail": "ok" if ((not ext_json.is_file()) or _is_valid_json_file(ext_json)) else "corrupt JSON",
            "optional": not ext_json.is_file(),
        },
        "obsidian_vault": {
            "ok": vault_ok if cfg.sink in {"obsidian", "both"} else True,
            "detail": cfg.obsidian_vault if cfg.obsidian_vault else "not configured (jsonl mode)",
            "optional": cfg.sink == "jsonl",
        },
    }

    required_ok = all(
        item["ok"] for item in checks.values() if not item.get("optional", False)
    )
    return {
        "ok": required_ok,
        "fixed": fixed,
        "checks": checks,
        "status": status,
    }


def _parse_bool(raw: str) -> bool:
    """Parse common boolean flag strings."""
    val = raw.strip().lower()
    if val in {"1", "true", "yes", "on"}:
        return True
    if val in {"0", "false", "no", "off"}:
        return False
    raise argparse.ArgumentTypeError(f"Expected boolean value, got '{raw}'")


def build_parser() -> argparse.ArgumentParser:
    """Construct the CLI argument parser for ``sifony``.

    @return: Configured ``argparse.ArgumentParser`` instance.
    """
    parser = argparse.ArgumentParser(
        prog="sifony",
        description="Sifony - Manages context for your agents - free, local, zero tokens",
    )
    subparsers = parser.add_subparsers(dest="command")

    subparsers.add_parser("version", help="Print the sifony version.")

    status_parser = subparsers.add_parser("status", help="Show detected hosts, config, and installed adapters.")
    status_parser.add_argument("--json", action="store_true", help="Output status as JSON.")

    doctor_parser = subparsers.add_parser("doctor", help="Verify and optionally repair local dependencies and critical files.")
    doctor_parser.add_argument("--fix", action="store_true", help="Automatically repair missing or corrupt sifony files.")
    doctor_parser.add_argument("--json", action="store_true", help="Output diagnostics as JSON.")

    cfg_parser = subparsers.add_parser("config", help="View or update sifony sink and memory settings.")
    cfg_parser.add_argument("--sink", choices=sorted(sifony_core.VALID_SINKS), help="Storage sink: jsonl, obsidian, or both.")
    cfg_parser.add_argument("--vault", help="Path to Obsidian vault directory.")
    cfg_parser.add_argument("--folder", help="Subfolder inside Obsidian vault (default: Sifony).")
    cfg_parser.add_argument("--ignore-reads", type=_parse_bool, help="Skip read-only tools/commands (true/false).")
    cfg_parser.add_argument("--channel", choices=sorted(sifony_core.VALID_CHANNELS), help="Release channel: stable or beta.")
    cfg_parser.add_argument("--json", action="store_true", help="Output config as JSON.")

    recall_parser = subparsers.add_parser("recall", help="Recall recent cross-agent memory events.")
    recall_parser.add_argument("--last", type=int, default=20, help="Number of recent events to return (default: 20).")
    recall_parser.add_argument("--project", help="Filter by project name substring.")
    recall_parser.add_argument("--host", help="Filter by host (hermes, claude-code, codex, openclaw, vscode).")
    recall_parser.add_argument("--vault", help="Filter by scoped vault name.")
    recall_parser.add_argument("--pinned", action="store_true", help="Show durable pinned memories instead of raw events.")
    recall_parser.add_argument("--days", type=int, default=7, help="Number of daily log files to scan (default: 7).")
    recall_parser.add_argument("--json", action="store_true", help="Output recalled events as JSON.")

    pin_parser = subparsers.add_parser("pin", help="Save, list, or remove durable high-signal memories.")
    pin_parser.add_argument("text", nargs="?", default="", help="Concise decision or fact to pin.")
    pin_parser.add_argument("--list", action="store_true", dest="list_pins", help="List pinned memories.")
    pin_parser.add_argument("--rm", dest="rm_id", default="", help="Remove a pinned memory by short ID.")
    pin_parser.add_argument("--project", default=None, help="Project scope.")
    pin_parser.add_argument("--vault", default=None, help="Scoped vault name.")
    pin_parser.add_argument("--tags", default="", help="Comma-separated tags.")
    pin_parser.add_argument("--last", type=int, default=50, help="Max pinned memories to list.")
    pin_parser.add_argument("--json", action="store_true", help="Output as JSON.")

    profile_parser = subparsers.add_parser("profile", help="Manage profile.jsonl facts or render the compact profile.md card.")
    profile_parser.add_argument("key", nargs="?", default="", help="Profile key to set (omit to list or render).")
    profile_parser.add_argument("value", nargs="?", default="", help="Profile value to set.")
    profile_parser.add_argument("--project", default=None, help="Optional project scope.")
    profile_parser.add_argument("--md", action="store_true", help="Render the compact Markdown context card.")
    profile_parser.add_argument("--json", action="store_true", help="Output as JSON.")

    compact_parser = subparsers.add_parser("compact", help="Archive daily logs older than --keep-days into monthly .jsonl.gz files.")
    compact_parser.add_argument("--keep-days", type=int, default=30, help="Keep recent daily logs uncompressed (default: 30).")
    compact_parser.add_argument("--dry-run", action="store_true", help="Preview what would be archived without modifying files.")
    compact_parser.add_argument("--json", action="store_true", help="Output summary as JSON.")

    search_parser = subparsers.add_parser("search", help="Search cross-agent memory events by keyword.")
    search_parser.add_argument("query", help="Case-insensitive substring to search across events.")
    search_parser.add_argument("--last", type=int, default=20, help="Maximum matches to return (default: 20).")
    search_parser.add_argument("--project", help="Filter by project name substring.")
    search_parser.add_argument("--host", help="Filter by host.")
    search_parser.add_argument("--vault", help="Filter by scoped vault name.")
    search_parser.add_argument("--days", type=int, default=30, help="Number of daily log files to scan (default: 30).")
    search_parser.add_argument("--json", action="store_true", help="Output matches as JSON.")

    digest_parser = subparsers.add_parser("digest", help="Show a zero-token daily summary of recorded work.")
    digest_parser.add_argument("--date", help="Date in YYYY-MM-DD format (default: today).")
    digest_parser.add_argument("--json", action="store_true", help="Output digest as JSON.")

    metrics_parser = subparsers.add_parser("metrics", aliases=["stats"], help="Show local usage and error metrics.")
    metrics_parser.add_argument("--last", type=int, default=None, dest="last_days", help="Trailing days to include (default: 7).")
    metrics_parser.add_argument("--since", default=None, help="Start date YYYY-MM-DD (inclusive).")
    metrics_parser.add_argument("--until", default=None, help="End date YYYY-MM-DD (inclusive).")
    metrics_parser.add_argument("--table", action="store_true", help="Render human-readable table (default).")
    metrics_parser.add_argument("--json", action="store_true", help="Output summary as JSON.")

    rec_parser = subparsers.add_parser("record", help="Record a tool event into sifony memory (for hooks/scripts).")
    rec_parser.add_argument("--host", required=True, help="Host name (e.g. claude-code, codex, hermes).")
    rec_parser.add_argument("--tool", required=True, help="Tool or action name.")
    rec_parser.add_argument("--args", default="", help="Target file, command, or JSON arguments.")
    rec_parser.add_argument("--project", default=None, help="Project name override.")
    rec_parser.add_argument("--vault", default=None, help="Scoped vault name (default: default).")
    rec_parser.add_argument("--status", default="ok", choices=["ok", "err"], help="Execution status.")
    rec_parser.add_argument("--json", action="store_true", help="Output recorded event as JSON.")

    exp_parser = subparsers.add_parser("export", help="Export memory events to portable JSON, JSONL, gzip, or Markdown.")
    exp_parser.add_argument("--format", choices=["json", "jsonl", "gz", "md", "markdown"], default="json", dest="fmt", help="Export format.")
    exp_parser.add_argument("--out", help="Output file path (default: stdout).")
    exp_parser.add_argument("--since", help="Export events on or after YYYY-MM-DD.")
    exp_parser.add_argument("--project", help="Filter by project name substring.")
    exp_parser.add_argument("--host", help="Filter by host.")
    exp_parser.add_argument("--vault", help="Filter by scoped vault name.")
    exp_parser.add_argument("--days", type=int, default=3650, help="Number of daily log files to scan.")

    imp_parser = subparsers.add_parser("import", help="Import memory events from JSON, JSONL, or .gz bundle (deduped).")
    imp_parser.add_argument("path", help="Path to JSON, JSONL, or .gz export file.")
    imp_parser.add_argument("--vault", default=None, help="Override vault for imported events.")
    imp_parser.add_argument("--no-dedup", action="store_true", help="Disable fingerprint deduplication on import.")
    imp_parser.add_argument("--json", action="store_true", help="Output import summary as JSON.")

    del_parser = subparsers.add_parser("delete", help="Delete matching memory events from daily logs.")
    del_parser.add_argument("--before", help="Delete events strictly before YYYY-MM-DD.")
    del_parser.add_argument("--project", help="Match project name substring.")
    del_parser.add_argument("--host", help="Match host name.")
    del_parser.add_argument("--vault", help="Match scoped vault name.")
    del_parser.add_argument("--contains", help="Match target text substring.")
    del_parser.add_argument("--dry-run", action="store_true", help="Report count without deleting.")
    del_parser.add_argument("-y", "--yes", action="store_true", help="Skip confirmation prompt.")
    del_parser.add_argument("--json", action="store_true", help="Output delete summary as JSON.")

    vault_parser = subparsers.add_parser("vault", help="Manage scoped vault per-host read/write grants.")
    vault_sub = vault_parser.add_subparsers(dest="vault_cmd")
    vault_list = vault_sub.add_parser("list", help="List configured vault policies.")
    vault_list.add_argument("--json", action="store_true", help="Output JSON.")
    vault_allow = vault_sub.add_parser("allow", help="Grant a host read/write access to a vault.")
    vault_allow.add_argument("vault_name", help="Vault name (e.g. work, personal, finance).")
    vault_allow.add_argument("--host", required=True, help="Host name or '*' for all.")
    vault_allow.add_argument("--mode", choices=["read", "write", "both"], default="both", help="Permission mode.")
    vault_deny = vault_sub.add_parser("deny", help="Revoke a host's access from a vault.")
    vault_deny.add_argument("vault_name", help="Vault name.")
    vault_deny.add_argument("--host", required=True, help="Host name to revoke.")
    vault_deny.add_argument("--mode", choices=["read", "write", "both"], default="both", help="Permission mode.")
    vault_reset = vault_sub.add_parser("reset", help="Remove a vault policy entry.")
    vault_reset.add_argument("vault_name", help="Vault name.")

    mcp_parser = subparsers.add_parser("mcp", help="Run a zero-dependency stdio MCP server for local/IDE agents.")
    mcp_parser.add_argument("--host", default="mcp", dest="caller_host", help="Caller host name for vault enforcement.")

    inst_parser = subparsers.add_parser("install", help="Install or update sifony adapters for one or more hosts.")
    inst_parser.add_argument("--all", action="store_true", dest="install_all", help="Install all detected hosts non-interactively.")
    inst_parser.add_argument("--hosts", default="", help="Comma-separated host list (e.g. hermes,claude).")
    inst_ch = inst_parser.add_mutually_exclusive_group()
    inst_ch.add_argument("--beta", action="store_const", const="beta", dest="channel", help="Use beta channel.")
    inst_ch.add_argument("--stable", action="store_const", const="stable", dest="channel", help="Use stable channel.")
    for spec in HOST_REGISTRY:
        inst_parser.add_argument(
            f"--{spec.name}",
            action="store_true",
            dest=f"host_{spec.name}",
            help=f"Install {spec.name} adapter.",
        )

    uninst_parser = subparsers.add_parser(
        "uninstall",
        aliases=["clean"],
        help="Remove sifony artifacts, adapters, and CLI wrapper from this machine.",
    )
    uninst_parser.add_argument("-y", "--yes", action="store_true", help="Skip confirmation prompt.")

    upd_parser = subparsers.add_parser(
        "update",
        help="Check for updates and update sifony core, CLI, and all host integrations.",
    )
    upd_parser.add_argument("--check", action="store_true", help="Only check if an update is available.")
    upd_parser.add_argument("--status", action="store_true", dest="show_status", help="Show current version, channel, and remote status.")
    upd_parser.add_argument("--force", action="store_true", help="Reinstall even if already on the latest version.")
    upd_parser.add_argument("--channel", choices=sorted(sifony_core.VALID_CHANNELS), dest="channel", help="Target release channel (stable or beta).")
    upd_parser.add_argument("--json", action="store_true", help="Output update status as JSON.")

    return parser


def run_install(
    hosts: Sequence[str],
    *,
    install_all: bool = False,
    channel: Optional[str] = None,
) -> int:
    """Invoke ``install.sh`` locally or from GitHub for the requested hosts.

    @param hosts: List of host names to install exclusively (force-included).
    @param install_all: When True, install all detected hosts non-interactively.
    @param channel: Optional release channel override (``stable`` or ``beta``).
    @return: Process exit code from ``install.sh``.
    """
    bash_bin = shutil.which("bash") or "bash"
    local_installer = Path(__file__).resolve().parent / "install.sh"
    active_channel = channel or sifony_core.load_config().channel
    env = dict(os.environ)
    env["SIFONY_CHANNEL"] = active_channel
    cmd_args = ["--yes", f"--{active_channel}"]

    cleaned = [h.strip().lower() for h in hosts if h.strip()]
    for host_name in cleaned:
        if not re.fullmatch(r"[a-z0-9_-]+", host_name):
            print(f"[sifony] ERROR: invalid host name '{host_name}'", file=sys.stderr)
            return 1
    if cleaned and not install_all:
        csv = ",".join(dict.fromkeys(cleaned))
        cmd_args.extend(["--only", csv])
        existing_inc = env.get("SIFONY_INCLUDE_HOSTS", "").strip()
        env["SIFONY_INCLUDE_HOSTS"] = f"{existing_inc},{csv}" if existing_inc else csv

    tmp_path: Optional[Path] = None
    try:
        if local_installer.is_file():
            script_path = local_installer
        else:
            install_url = f"{channel_raw_base(active_channel)}/install.sh"
            with tempfile.NamedTemporaryFile("wb", suffix=".sh", delete=False) as tmp:
                with urllib.request.urlopen(install_url, timeout=15) as resp:
                    tmp.write(resp.read())
                tmp_path = Path(tmp.name)
            script_path = tmp_path

        res = subprocess.run([bash_bin, str(script_path), *cmd_args], env=env, check=False)
        rc = int(res.returncode)
        sifony_core._emit_metric("install_ok" if rc == 0 else "install_err", error="" if rc == 0 else "install_failed")
        return rc
    except Exception as exc:
        sifony_core._emit_metric("install_err", error="install_failed")
        print(f"[sifony] ERROR: install failed: {exc}", file=sys.stderr)
        return 1
    finally:
        if tmp_path is not None and tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass


def run_uninstall(*, yes: bool = False, home: Optional[Path] = None, _metric_prefix: str = "uninstall") -> int:
    """Remove all sifony artifacts, adapters, and CLI wrapper offline.

    @param yes: When True, skip interactive confirmation prompt.
    @param home: Optional home directory override.
    @return: Process exit code (0 on success or user abort).
    """
    if not yes and sys.stdin.isatty():
        reply = input("Remove all sifony files, adapters, and CLI? [y/N] ").strip().lower()
        if reply not in {"y", "yes"}:
            print("[sifony] Uninstall aborted.")
            return 0

    base_home = home or _home_dir()
    removed: list[str] = []

    try:
        # Remove Antigravity IDE extension directories & extensions.json entry
        ext_root = base_home / ".antigravity-ide" / "extensions"
        if ext_root.is_dir():
            for pattern in ("oldtechnologies.sifony-*-universal", "oldtecky.sifony-*-universal"):
                for match in glob.glob(str(ext_root / pattern)):
                    p = Path(match)
                    if p.is_dir():
                        shutil.rmtree(p, ignore_errors=True)
                        removed.append(str(p))
            ext_json = ext_root / "extensions.json"
            if ext_json.is_file():
                try:
                    data = json.loads(ext_json.read_text(encoding="utf-8"))
                    if isinstance(data, list):
                        filtered = [
                            e for e in data
                            if not (isinstance(e, dict) and e.get("identifier", {}).get("id") in {"oldtechnologies.sifony", "oldtecky.sifony"})
                        ]
                        if len(filtered) != len(data):
                            ext_json.write_text(json.dumps(filtered, indent=2), encoding="utf-8")
                except Exception:
                    pass

        # Remove sifony PostToolUse hook from Antigravity hooks.json (global + legacy path)
        for hooks_json in (
            base_home / ".gemini" / "config" / "hooks.json",
            base_home / ".gemini" / "antigravity" / "hooks.json",
        ):
            if hooks_json.is_file():
                try:
                    hooks_data = json.loads(hooks_json.read_text(encoding="utf-8"))
                    if isinstance(hooks_data, dict) and "sifony" in hooks_data:
                        del hooks_data["sifony"]
                        hooks_json.write_text(json.dumps(hooks_data, indent=2) + "\n", encoding="utf-8")
                        removed.append(f"{hooks_json} (sifony hook)")
                except Exception:
                    pass

        for target in (
            base_home / ".local" / "bin" / "sifony",
            base_home / DEFAULT_INSTALL_DIR_NAME,
            base_home / ".hermes" / "plugins" / "sifony",
            base_home / ".hermes" / "skills" / "sifony",
        ):
            if target.is_dir():
                shutil.rmtree(target, ignore_errors=True)
                removed.append(str(target))
            elif target.is_file() or target.is_symlink():
                target.unlink(missing_ok=True)
                removed.append(str(target))

        if shutil.which("hermes"):
            try:
                subprocess.run(["hermes", "plugins", "disable", "sifony"], capture_output=True, timeout=10, check=False)
            except Exception:
                pass
    except Exception:
        sifony_core._emit_metric(f"{_metric_prefix}_err", error="io_error", home=base_home)
        raise

    if removed:
        for item in removed:
            print(f"[sifony] removed {item}")
    else:
        print("[sifony] nothing to remove.")
    if str(base_home / DEFAULT_INSTALL_DIR_NAME) not in removed:
        sifony_core._emit_metric(f"{_metric_prefix}_ok", home=base_home)
    return 0


def _parse_version_tuple(version: str) -> tuple[int, int, int, int, int]:
    """Parse ``X.Y.Z`` or ``X.Y.Z-beta.N`` so pre-releases sort before final releases."""
    clean = version.strip().lstrip("v")
    main_part, _, pre_part = clean.partition("-")
    nums = [int("".join(c for c in p if c.isdigit()) or 0) for p in main_part.split(".")[:3]]
    while len(nums) < 3:
        nums.append(0)
    if not pre_part:
        return (nums[0], nums[1], nums[2], 1, 0)
    pre_digits = "".join(c for c in pre_part if c.isdigit())
    return (nums[0], nums[1], nums[2], 0, int(pre_digits) if pre_digits else 0)


def fetch_remote_version(url: str = DEFAULT_CORE_URL) -> str:
    """Fetch and parse ``VERSION`` from the remote ``sifony_core.py``.

    @param url: Raw URL to ``sifony_core.py``.
    @return: Version string (e.g. ``0.1.0``).
    @throws RuntimeError: If the remote version cannot be fetched or parsed.
    """
    with urllib.request.urlopen(url, timeout=15) as resp:
        text = resp.read().decode("utf-8", errors="replace")
    match = re.search(r'^VERSION(?:\s*:\s*str)?\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        raise RuntimeError("Could not parse VERSION from remote sifony_core.py")
    return match.group(1).strip()


def run_update(
    *,
    check_only: bool = False,
    show_status: bool = False,
    force: bool = False,
    channel: Optional[str] = None,
    emit_json: bool = False,
) -> int:
    """Check GitHub for a newer sifony version and run the remote installer if needed.

    @param check_only: When True, report availability without modifying anything.
    @param force: When True, run the remote installer even if versions match.
    @param channel: Optional release channel override (``stable`` or ``beta``).
    @param emit_json: When True, print machine-readable JSON output.
    @return: Process exit code (0 on success, 1 on network/installer error).
    """
    cfg = sifony_core.load_config()
    active_channel = channel or cfg.channel
    switching_channel = bool(channel and channel != cfg.channel)
    local_ver = sifony_core.VERSION
    core_url = f"{channel_raw_base(active_channel)}/sifony_core.py"
    install_url = f"{channel_raw_base(active_channel)}/install.sh"

    try:
        remote_ver = fetch_remote_version(core_url)
    except Exception as exc:
        if emit_json:
            print(json.dumps({"ok": False, "error": str(exc), "current": local_ver, "channel": active_channel}, indent=2))
        else:
            print(f"[sifony] ERROR: update check failed ({active_channel}): {exc}", file=sys.stderr)
        return 1

    update_available = _parse_version_tuple(remote_ver) > _parse_version_tuple(local_ver)
    if show_status:
        if emit_json:
            print(json.dumps({
                "ok": True,
                "channel": active_channel,
                "configured_channel": cfg.channel,
                "current": local_ver,
                "latest": remote_ver,
                "update_available": update_available,
                "source": channel_raw_base(active_channel),
            }, indent=2))
        else:
            print(f"Current version: {local_ver}")
            print(f"Active channel:  {cfg.channel}")
            print(f"Target channel:  {active_channel} ({channel_raw_base(active_channel)})")
            print(f"Latest version:  {remote_ver}")
            print(f"Update status:   {'update available' if update_available else 'up to date'}")
        return 0

    if check_only or (not update_available and not force and not switching_channel):
        if emit_json:
            print(json.dumps({
                "ok": True,
                "channel": active_channel,
                "current": local_ver,
                "latest": remote_ver,
                "update_available": update_available,
                "updated": False,
            }, indent=2))
        elif update_available:
            print(f"Update available on {active_channel}: {local_ver} -> {remote_ver} (run: sifony update --channel {active_channel})")
        else:
            print(f"sifony {local_ver} ({active_channel}) is up to date.")
        return 0

    bash_bin = shutil.which("bash") or "bash"
    tmp_path: Optional[Path] = None
    try:
        with tempfile.NamedTemporaryFile("wb", suffix=".sh", delete=False) as tmp:
            with urllib.request.urlopen(install_url, timeout=15) as resp:
                tmp.write(resp.read())
            tmp_path = Path(tmp.name)
        env = dict(os.environ)
        env["SIFONY_CHANNEL"] = active_channel
        res = subprocess.run([bash_bin, str(tmp_path), "--yes", f"--{active_channel}"], env=env, check=False)
        rc = int(res.returncode)
        if rc == 0 and channel:
            sifony_core.save_config(sifony_core.SifonyConfig(
                sink=cfg.sink,
                log_dir=cfg.log_dir,
                obsidian_vault=cfg.obsidian_vault,
                obsidian_folder=cfg.obsidian_folder,
                ignore_reads=cfg.ignore_reads,
                max_target_len=cfg.max_target_len,
                channel=active_channel,
            ))
        if emit_json:
            print(json.dumps({
                "ok": rc == 0,
                "channel": active_channel,
                "current": local_ver,
                "latest": remote_ver,
                "update_available": update_available,
                "updated": rc == 0,
            }, indent=2))
        return rc
    except Exception as exc:
        if emit_json:
            print(json.dumps({"ok": False, "error": str(exc), "current": local_ver, "channel": active_channel}, indent=2))
        else:
            print(f"[sifony] ERROR: update failed: {exc}", file=sys.stderr)
        return 1
    finally:
        if tmp_path is not None and tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass


_MCP_TOOLS: tuple[dict[str, Any], ...] = (
    {
        "name": "recall",
        "title": "Recall Recent Memory",
        "description": "Retrieve recent cross-agent work events from local Sifony JSONL logs (~/.sifony/) with zero LLM tokens. Use at the start of a session or when switching agents to see recent file edits, commands, and errors. Returns a JSON array of matching events ordered newest first.",
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20, "description": "Maximum number of recent events to return."},
                "project": {"type": "string", "description": "Optional project name filter (case-insensitive)."},
                "host": {"type": "string", "description": "Optional source agent host filter (e.g. claude-code, codex, antigravity, vscode)."},
                "vault": {"type": "string", "description": "Optional vault namespace filter to isolate memories."},
                "days": {"type": "integer", "minimum": 1, "maximum": 365, "default": 7, "description": "Number of past days of logs to scan."},
            },
        },
    },
    {
        "name": "search",
        "title": "Search Memory",
        "description": "Search local cross-agent Sifony memory events by case-insensitive keyword with zero LLM tokens. Use when you need prior context about a specific file, feature, bug, or decision. Returns a JSON array of matching events ordered newest first.",
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "query": {"type": "string", "minLength": 1, "description": "Keyword or phrase to match across recorded event fields."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20, "description": "Maximum number of matching events to return."},
                "project": {"type": "string", "description": "Optional project name filter (case-insensitive)."},
                "host": {"type": "string", "description": "Optional source agent host filter."},
                "vault": {"type": "string", "description": "Optional vault namespace filter."},
                "days": {"type": "integer", "minimum": 1, "maximum": 365, "default": 30, "description": "Number of past days of logs to search."},
            },
            "required": ["query"],
        },
    },
    {
        "name": "record",
        "title": "Record Event",
        "description": "Append a milestone, decision, or action to local Sifony memory (~/.sifony/) with automatic secret redaction and .sifonyignore enforcement. Use to save context so other agents can recall it later. Returns a JSON object indicating whether the event was recorded.",
        "annotations": {
            "readOnlyHint": False,
            "destructiveHint": False,
            "idempotentHint": False,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "host": {"type": "string", "description": "Agent host name recording the event (defaults to the MCP caller host)."},
                "tool": {"type": "string", "minLength": 1, "description": "Event category or tool name (e.g. decision, milestone, edit, shell)."},
                "args": {"type": "string", "description": "Short summary or details of the action (secrets are redacted before write)."},
                "project": {"type": "string", "description": "Optional project name to tag the event with."},
                "vault": {"type": "string", "description": "Optional vault namespace to write the event into."},
                "status": {"type": "string", "enum": ["ok", "err"], "default": "ok", "description": "Outcome status of the action: 'ok' for success or 'err' for failure."},
            },
            "required": ["tool"],
        },
    },
    {
        "name": "digest",
        "title": "Daily Digest",
        "description": "Generate a zero-token daily summary grouped into completed actions, pending items, and errors from local Sifony logs. Use for standups, handoffs, or end-of-day reviews. Returns a structured JSON digest object.",
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "date": {"type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Target date in YYYY-MM-DD format (defaults to today)."},
            },
        },
    },
    {
        "name": "pin",
        "title": "Pin Decision",
        "description": "Save a durable, high-signal decision, convention, or fact to ~/.sifony/pinned.jsonl so it persists across log compaction and appears in the profile card. Use for architectural decisions or rules future agents must follow. Returns the saved pin JSON object.",
        "annotations": {
            "readOnlyHint": False,
            "destructiveHint": False,
            "idempotentHint": False,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "text": {"type": "string", "minLength": 1, "description": "Concise decision or fact to pin (secrets are redacted before write)."},
                "project": {"type": "string", "description": "Optional project scope for the pinned memory."},
                "vault": {"type": "string", "description": "Optional vault namespace for the pinned memory."},
            },
            "required": ["text"],
        },
    },
    {
        "name": "profile",
        "title": "Get Profile Card",
        "description": "Return the compact (<1 KB) Markdown context card combining profile.jsonl facts and top pinned decisions. Use at the start of a session to load durable preferences and project conventions with minimal tokens. Returns Markdown text.",
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "project": {"type": "string", "description": "Optional project filter to scope profile entries and pinned decisions."},
            },
        },
    },
    {
        "name": "metrics",
        "title": "Get Local Metrics Summary",
        "description": "Return aggregated local usage metrics, success/failure rates, host breakdown, and top error types from ~/.sifony/metrics/.",
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "additionalProperties": False,
            "properties": {
                "last_days": {"type": "integer", "description": "Trailing days to include (default 7)."},
                "last": {"type": "integer", "description": "Alias for last_days."},
                "since": {"type": "string", "description": "Start date YYYY-MM-DD (inclusive)."},
                "until": {"type": "string", "description": "End date YYYY-MM-DD (inclusive)."},
            },
        },
    },
)


def handle_mcp_request(req: dict[str, Any], *, caller_host: str = "mcp") -> Optional[dict[str, Any]]:
    """Handle one JSON-RPC 2.0 MCP request dict. Returns None for notifications."""
    req_id = req.get("id")
    method = req.get("method")
    params = req.get("params") if isinstance(req.get("params"), dict) else {}

    if method == "notifications/initialized" or req_id is None and method and method.startswith("notifications/"):
        return None
    if method == "initialize":
        return {
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "sifony", "version": sifony_core.VERSION},
            },
        }
    if method == "ping":
        return {"jsonrpc": "2.0", "id": req_id, "result": {}}
    if method == "tools/list":
        return {"jsonrpc": "2.0", "id": req_id, "result": {"tools": list(_MCP_TOOLS)}}
    if method == "tools/call":
        tool_name = str(params.get("name") or "")
        arguments = params.get("arguments") if isinstance(params.get("arguments"), dict) else {}
        try:
            if tool_name in ("recall", "sifony_recall"):
                data: Any = sifony_core.recall_events(
                    limit=max(1, min(500, int(arguments.get("limit", 20)))),
                    project=arguments.get("project"),
                    host=arguments.get("host"),
                    vault=arguments.get("vault"),
                    caller_host=caller_host,
                    days=max(1, min(365, int(arguments.get("days", 7)))),
                )
            elif tool_name in ("search", "sifony_search"):
                data = sifony_core.search_events(
                    query=str(arguments.get("query") or ""),
                    limit=max(1, min(500, int(arguments.get("limit", 20)))),
                    project=arguments.get("project"),
                    host=arguments.get("host"),
                    vault=arguments.get("vault"),
                    caller_host=caller_host,
                    days=max(1, min(365, int(arguments.get("days", 30)))),
                )
            elif tool_name in ("record", "sifony_record"):
                req_vault = sifony_core.normalize_vault(arguments.get("vault"))
                if not sifony_core.can_access_vault(caller_host, req_vault, "write"):
                    return {
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": {"code": -32000, "message": "Permission denied for vault"},
                    }
                ev = sifony_core.record_event(
                    host=caller_host,
                    tool_name=str(arguments.get("tool") or ""),
                    args=arguments.get("args", ""),
                    project=arguments.get("project"),
                    vault=req_vault,
                    status=str(arguments.get("status") or "ok"),
                )
                data = {"recorded": ev is not None, "event": ev}
            elif tool_name in ("digest", "sifony_digest"):
                data = sifony_core.build_digest(
                    date_str=arguments.get("date"),
                    caller_host=caller_host,
                )
            elif tool_name in ("pin", "sifony_pin"):
                req_vault = sifony_core.normalize_vault(arguments.get("vault"))
                if not sifony_core.can_access_vault(caller_host, req_vault, "write"):
                    return {
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": {"code": -32000, "message": "Permission denied for vault"},
                    }
                data = sifony_core.pin_memory(
                    str(arguments.get("text") or ""),
                    project=arguments.get("project"),
                    vault=req_vault,
                )
            elif tool_name in ("profile", "sifony_profile"):
                data = sifony_core.render_profile_md(
                    project=arguments.get("project"),
                    caller_host=caller_host,
                )
            elif tool_name in ("metrics", "sifony_metrics"):
                raw_days = arguments.get("last_days")
                if raw_days is None:
                    raw_days = arguments.get("last")
                data = sifony_core.metrics_summary(
                    last_days=int(raw_days) if raw_days is not None else None,
                    since=arguments.get("since"),
                    until=arguments.get("until"),
                )
            else:
                return {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": -32601, "message": f"Unknown tool: {tool_name}"},
                }
            text = data if isinstance(data, str) else json.dumps(data, indent=2)
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {"content": [{"type": "text", "text": text}]},
            }
        except Exception as exc:
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {"isError": True, "content": [{"type": "text", "text": str(exc)}]},
            }

    return {
        "jsonrpc": "2.0",
        "id": req_id,
        "error": {"code": -32601, "message": f"Method not found: {method}"},
    }


def run_mcp_server(*, caller_host: str = "mcp") -> int:
    """Run the stdio JSON-RPC 2.0 MCP server loop until EOF."""
    for raw_line in sys.stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            resp = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "Parse error"}}
            sys.stdout.write(json.dumps(resp) + "\n")
            sys.stdout.flush()
            continue
        if not isinstance(req, dict):
            continue
        reply = handle_mcp_request(req, caller_host=caller_host)
        if reply is not None:
            sys.stdout.write(json.dumps(reply) + "\n")
            sys.stdout.flush()
    return 0


def _print_events(events: list[dict[str, Any]], emit_json: bool) -> None:
    """Print recalled/searched events in human-readable or JSON format."""
    if emit_json:
        print(json.dumps({"count": len(events), "events": events}, indent=2))
    elif not events:
        print("No recorded events found.")
    else:
        for ev in events:
            ts = _dt.datetime.fromtimestamp(int(ev.get("t", 0))).strftime("%Y-%m-%d %H:%M:%S")
            v_tag = f":{ev['v']}" if ev.get("v") else ""
            suffix = " [err]" if ev.get("s") == "err" else ""
            print(f"{ts} [{ev.get('h')}/{ev.get('p')}{v_tag}] {ev.get('a')}: {ev.get('x')}{suffix}")


def main(argv: Optional[Sequence[str]] = None) -> int:
    """Entry point for the ``sifony`` CLI command.

    @param argv: Optional argument vector (defaults to ``sys.argv[1:]``).
    @return: Process exit code (0 on success, 1 on failed doctor check or usage error).
    """
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command == "version":
        print(f"sifony {sifony_core.VERSION}")
        return 0

    if args.command == "status":
        status = collect_status()
        if args.json:
            print(json.dumps(status, indent=2))
        else:
            print(f"sifony {status['version']} ({status['install_dir']})")
            print(f"Core installed: {'yes' if status['core_installed'] else 'no'}")
            print(f"Channel: {status['config']['channel']}")
            print(f"Sink: {status['config']['sink']} (log_dir={status['config']['log_dir']})")
            print(f"Detected hosts: [{', '.join(status['detected_hosts'])}]")
            print(f"Installed adapters: [{', '.join(status['installed_adapters'])}]")
        return 0

    if args.command == "doctor":
        report = run_doctor(fix=bool(args.fix))
        if args.json:
            print(json.dumps(report, indent=2))
        else:
            for item in report["fixed"]:
                print(f"[FIXED] {item}")
            for name, info in report["checks"].items():
                mark = "PASS" if info["ok"] else ("WARN" if info.get("optional") else "FAIL")
                print(f"[{mark}] {name}: {info['detail']}")
        return 0 if report["ok"] else 1

    if args.command == "config":
        current = sifony_core.load_config()
        changed = any(
            v is not None for v in (args.sink, args.vault, args.folder, args.ignore_reads, args.channel)
        )
        if changed:
            updated = sifony_core.SifonyConfig(
                sink=args.sink if args.sink is not None else current.sink,
                log_dir=current.log_dir,
                obsidian_vault=args.vault if args.vault is not None else current.obsidian_vault,
                obsidian_folder=args.folder if args.folder is not None else current.obsidian_folder,
                ignore_reads=args.ignore_reads if args.ignore_reads is not None else current.ignore_reads,
                max_target_len=current.max_target_len,
                channel=args.channel if args.channel is not None else current.channel,
            )
            sifony_core.save_config(updated)
            current = updated

        if args.json:
            print(json.dumps(asdict(current), indent=2))
        else:
            for k, v in asdict(current).items():
                print(f"{k}: {v}")
        return 0

    if args.command == "recall":
        if args.pinned:
            pins = sifony_core.list_pinned(project=args.project, vault=args.vault, limit=args.last)
            if args.json:
                print(json.dumps({"count": len(pins), "pinned": pins}, indent=2))
            elif not pins:
                print("No pinned memories found.")
            else:
                for p in pins:
                    v_tag = f":{p['v']}" if p.get("v") else ""
                    g_tag = f" #{' #'.join(p['g'])}" if p.get("g") else ""
                    print(f"[{p.get('id')}] ({p.get('p')}{v_tag}) {p.get('x')}{g_tag}")
            return 0
        events = sifony_core.recall_events(
            limit=args.last,
            project=args.project,
            host=args.host,
            vault=args.vault,
            days=args.days,
        )
        _print_events(events, bool(args.json))
        return 0

    if args.command == "pin":
        if args.rm_id:
            removed = sifony_core.unpin_memory(args.rm_id)
            if args.json:
                print(json.dumps({"removed": removed, "id": args.rm_id}, indent=2))
            else:
                print(f"[sifony] {'removed' if removed else 'not found'}: {args.rm_id}")
            return 0 if removed else 1
        if args.list_pins or not args.text.strip():
            pins = sifony_core.list_pinned(project=args.project, vault=args.vault, limit=args.last)
            if args.json:
                print(json.dumps({"count": len(pins), "pinned": pins}, indent=2))
            elif not pins:
                print("No pinned memories found.")
            else:
                for p in pins:
                    v_tag = f":{p['v']}" if p.get("v") else ""
                    g_tag = f" #{' #'.join(p['g'])}" if p.get("g") else ""
                    print(f"[{p.get('id')}] ({p.get('p')}{v_tag}) {p.get('x')}{g_tag}")
            return 0
        tags = [t.strip() for t in args.tags.split(",") if t.strip()]
        try:
            entry = sifony_core.pin_memory(args.text, project=args.project, vault=args.vault, tags=tags)
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(entry, indent=2))
        else:
            print(f"[sifony] pinned [{entry['id']}]: {entry['x']}")
        return 0

    if args.command == "profile":
        if args.md:
            print(sifony_core.render_profile_md(project=args.project), end="")
            return 0
        if args.key and args.value:
            try:
                entry = sifony_core.set_profile(args.key, args.value, project=args.project)
            except ValueError as exc:
                print(f"[sifony] ERROR: {exc}", file=sys.stderr)
                return 1
            if args.json:
                print(json.dumps(entry, indent=2))
            else:
                print(f"[sifony] profile {entry['k']} = {entry['v']}")
            return 0
        entries = sifony_core.list_profile(project=args.project)
        if args.json:
            print(json.dumps({"count": len(entries), "profile": entries}, indent=2))
        elif not entries:
            print('No profile entries yet. Run: sifony profile stack "Rust + TypeScript"')
        else:
            for e in entries:
                scope = f" ({e['p']})" if e.get("p") else ""
                print(f"{e.get('k')}{scope} = {e.get('v')}")
        return 0

    if args.command == "compact":
        summary = sifony_core.compact_logs(keep_days=args.keep_days, dry_run=bool(args.dry_run))
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            prefix = "[dry-run] " if summary["dry_run"] else ""
            print(
                f"[sifony] {prefix}archived {summary['archived_files']} file(s) "
                f"({summary['archived_events']} event(s)) across {len(summary['archive_months'])} month(s)."
            )
        return 0

    if args.command == "search":
        events = sifony_core.search_events(
            query=args.query,
            limit=args.last,
            project=args.project,
            host=args.host,
            vault=args.vault,
            days=args.days,
        )
        _print_events(events, bool(args.json))
        return 0

    if args.command == "digest":
        try:
            summary = sifony_core.build_digest(date_str=args.date)
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            print(sifony_core.format_digest(summary))
        return 0

    if args.command == "record":
        try:
            event = sifony_core.record_event(
                host=args.host,
                tool_name=args.tool,
                args=args.args,
                status=args.status,
                project=args.project,
                vault=args.vault,
            )
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps({"recorded": event is not None, "event": event}, indent=2))
        return 0

    if args.command == "export":
        try:
            payload = sifony_core.export_events(
                fmt=args.fmt,
                project=args.project,
                host=args.host,
                vault=args.vault,
                since=args.since,
                days=args.days,
            )
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.out:
            out_path = Path(args.out)
            out_path.parent.mkdir(parents=True, exist_ok=True)
            if isinstance(payload, bytes):
                out_path.write_bytes(payload)
            else:
                out_path.write_text(payload, encoding="utf-8")
            print(f"[sifony] exported to {out_path}")
        elif isinstance(payload, bytes):
            sys.stdout.buffer.write(payload)
            sys.stdout.buffer.flush()
        else:
            sys.stdout.write(payload)
        return 0

    if args.command == "import":
        try:
            summary = sifony_core.import_events(
                Path(args.path),
                vault=args.vault,
                dedup=not args.no_dedup,
            )
        except (OSError, ValueError) as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            print(f"[sifony] imported {summary['imported']} events ({summary['skipped']} duplicates skipped).")
        return 0

    if args.command == "delete":
        if not any((args.before, args.project, args.host, args.vault, args.contains)):
            print("[sifony] ERROR: provide at least one filter (--before, --project, --host, --vault, --contains)", file=sys.stderr)
            return 1
        try:
            count = sifony_core.delete_events(
                before=args.before,
                project=args.project,
                host=args.host,
                vault=args.vault,
                contains=args.contains,
                dry_run=True,
            )
            if args.dry_run:
                if args.json:
                    print(json.dumps({"matched": count, "deleted": 0, "dry_run": True}, indent=2))
                else:
                    print(f"[sifony] dry-run: {count} matching events.")
                return 0
            if not args.yes and sys.stdin.isatty():
                reply = input(f"Delete {count} matching events? [y/N] ").strip().lower()
                if reply not in {"y", "yes"}:
                    print("[sifony] Delete aborted.")
                    return 0
            deleted = sifony_core.delete_events(
                before=args.before,
                project=args.project,
                host=args.host,
                vault=args.vault,
                contains=args.contains,
                dry_run=False,
            )
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps({"matched": count, "deleted": deleted, "dry_run": False}, indent=2))
        else:
            print(f"[sifony] deleted {deleted} events.")
        return 0

    if args.command == "vault":
        policy = sifony_core.load_vault_policy()
        if args.vault_cmd in {None, "list"}:
            if getattr(args, "json", False):
                print(json.dumps(policy, indent=2))
            elif not policy:
                print("No vault policies configured (all hosts can access 'default').")
            else:
                for v_name, rules in sorted(policy.items()):
                    print(f"{v_name}: read={rules.get('read', [])} write={rules.get('write', [])}")
            return 0
        try:
            v_name = sifony_core.normalize_vault(args.vault_name)
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.vault_cmd == "reset":
            policy.pop(v_name, None)
            sifony_core.save_vault_policy(policy)
            print(f"[sifony] reset vault policy for '{v_name}'.")
            return 0
        modes = ("read", "write") if args.mode == "both" else (args.mode,)
        entry = policy.setdefault(v_name, {"read": [], "write": []})
        host_norm = args.host.strip().lower()
        for m in modes:
            current = [str(h).strip().lower() for h in entry.get(m, [])]
            if args.vault_cmd == "allow":
                if host_norm not in current:
                    current.append(host_norm)
            elif args.vault_cmd == "deny":
                current = [h for h in current if h != host_norm]
            entry[m] = current
        sifony_core.save_vault_policy(policy)
        print(f"[sifony] updated '{v_name}': read={entry['read']} write={entry['write']}")
        return 0

    if args.command == "mcp":
        return run_mcp_server(caller_host=args.caller_host)

    if args.command == "install":
        selected: list[str] = [
            spec.name for spec in HOST_REGISTRY if getattr(args, f"host_{spec.name}", False)
        ]
        if args.hosts:
            selected.extend(h.strip() for h in args.hosts.split(",") if h.strip())
        return run_install(selected, install_all=bool(args.install_all), channel=args.channel)

    if args.command in {"metrics", "stats"}:
        try:
            summary = sifony_core.metrics_summary(
                last_days=args.last_days,
                since=args.since,
                until=args.until,
            )
        except ValueError as exc:
            print(f"[sifony] ERROR: {exc}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            print(sifony_core.format_metrics(summary))
        return 0

    if args.command in {"uninstall", "clean"}:
        return run_uninstall(yes=bool(args.yes), _metric_prefix="clean" if args.command == "clean" else "uninstall")

    if args.command == "update":
        return run_update(
            check_only=bool(args.check),
            show_status=bool(args.show_status),
            force=bool(args.force),
            channel=args.channel,
            emit_json=bool(args.json),
        )

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
