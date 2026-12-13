"""sift_cli — CLI for Sift (One Memory for All Your AI Agents).

Provides ``version``, ``status``, ``doctor``, ``config``, ``recall``,
``digest``, and ``record`` subcommands with zero external API calls.
"""

from __future__ import annotations

import argparse
import datetime as _dt
import json
import os
import shutil
import sys
from dataclasses import asdict
from pathlib import Path
from typing import Any, Optional, Sequence

import sift_core

# Default directory where sift adapters and logs are installed.
DEFAULT_INSTALL_DIR_NAME: str = ".sift"

# Expected host adapter paths relative to ~/.sift/.
HOST_ADAPTER_PATHS: dict[str, str] = {
    "openclaw": "adapters/openclaw/adapter.py",
    "codex": "adapters/codex/adapter.py",
    "claude": "adapters/claude-code/adapter.py",
    "vscode": "adapters/vscode/extension.js",
}


def _home_dir() -> Path:
    """Resolve the current user's home directory, respecting ``HOME`` / ``USERPROFILE``.

    @return: Path object pointing to the active home directory.
    """
    return sift_core.home_dir()


def collect_status(home: Optional[Path] = None) -> dict[str, Any]:
    """Collect installation status for sift core, hosts, adapters, and config.

    @param home: Optional home directory override (defaults to user home).
    @return: Dictionary summarizing version, install paths, config, and detected hosts.
    """
    base_home = home or _home_dir()
    install_dir = base_home / DEFAULT_INSTALL_DIR_NAME
    hermes_dir = base_home / ".hermes" / "plugins" / "sift"
    antigravity_ext = (
        base_home / ".antigravity-ide" / "extensions" / f"oldtecky.sift-{sift_core.VERSION}-universal"
    )

    hosts_detected = {
        "hermes": bool(shutil.which("hermes") or (base_home / ".hermes" / "config.yaml").is_file()),
        "vscode": bool(
            shutil.which("code")
            or shutil.which("cursor")
            or shutil.which("antigravity")
            or (base_home / ".antigravity-ide").is_dir()
        ),
        "openclaw": bool(shutil.which("openclaw")),
        "codex": bool(shutil.which("codex")),
        "claude": bool(shutil.which("claude") or shutil.which("claude-code")),
    }

    adapters_installed: dict[str, bool] = {
        name: (install_dir / rel_path).is_file()
        for name, rel_path in HOST_ADAPTER_PATHS.items()
    }
    adapters_installed["hermes"] = (hermes_dir / "__init__.py").is_file()
    adapters_installed["antigravity_extension"] = (antigravity_ext / "package.json").is_file()

    cfg = sift_core.load_config(home=base_home)
    return {
        "version": sift_core.VERSION,
        "install_dir": str(install_dir),
        "core_installed": (install_dir / "sift_core.py").is_file(),
        "config": asdict(cfg),
        "hosts_detected": hosts_detected,
        "adapters_installed": adapters_installed,
    }


def run_doctor(home: Optional[Path] = None) -> dict[str, Any]:
    """Run local environment and dependency diagnostics.

    @param home: Optional home directory override.
    @return: Dictionary containing individual check results and overall ``ok`` boolean.
    """
    status = collect_status(home=home)
    cfg = sift_core.load_config(home=home)
    vault_ok = bool(cfg.obsidian_vault and Path(cfg.obsidian_vault).is_dir())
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
    """Construct the CLI argument parser for ``sift``.

    @return: Configured ``argparse.ArgumentParser`` instance.
    """
    parser = argparse.ArgumentParser(
        prog="sift",
        description="Sift — One Memory for All Your AI Agents",
    )
    subparsers = parser.add_subparsers(dest="command")

    subparsers.add_parser("version", help="Print the sift version.")

    status_parser = subparsers.add_parser("status", help="Show detected hosts, config, and installed adapters.")
    status_parser.add_argument("--json", action="store_true", help="Output status as JSON.")

    doctor_parser = subparsers.add_parser("doctor", help="Verify local dependencies and installation health.")
    doctor_parser.add_argument("--json", action="store_true", help="Output diagnostics as JSON.")

    cfg_parser = subparsers.add_parser("config", help="View or update sift sink and memory settings.")
    cfg_parser.add_argument("--sink", choices=sorted(sift_core.VALID_SINKS), help="Storage sink: jsonl, obsidian, or both.")
    cfg_parser.add_argument("--vault", help="Path to Obsidian vault directory.")
    cfg_parser.add_argument("--folder", help="Subfolder inside Obsidian vault (default: Sift).")
    cfg_parser.add_argument("--ignore-reads", type=_parse_bool, help="Skip read-only tools/commands (true/false).")
    cfg_parser.add_argument("--json", action="store_true", help="Output config as JSON.")

    recall_parser = subparsers.add_parser("recall", help="Recall recent cross-agent memory events.")
    recall_parser.add_argument("--last", type=int, default=20, help="Number of recent events to return (default: 20).")
    recall_parser.add_argument("--project", help="Filter by project name substring.")
    recall_parser.add_argument("--host", help="Filter by host (hermes, claude-code, codex, openclaw, vscode).")
    recall_parser.add_argument("--days", type=int, default=7, help="Number of daily log files to scan (default: 7).")
    recall_parser.add_argument("--json", action="store_true", help="Output recalled events as JSON.")

    digest_parser = subparsers.add_parser("digest", help="Show a zero-token daily summary of recorded work.")
    digest_parser.add_argument("--date", help="Date in YYYY-MM-DD format (default: today).")
    digest_parser.add_argument("--json", action="store_true", help="Output digest as JSON.")

    rec_parser = subparsers.add_parser("record", help="Record a tool event into sift memory (for hooks/scripts).")
    rec_parser.add_argument("--host", required=True, help="Host name (e.g. claude-code, codex, hermes).")
    rec_parser.add_argument("--tool", required=True, help="Tool or action name.")
    rec_parser.add_argument("--args", default="", help="Target file, command, or JSON arguments.")
    rec_parser.add_argument("--project", default=None, help="Project name override.")
    rec_parser.add_argument("--status", default="ok", choices=["ok", "err"], help="Execution status.")
    rec_parser.add_argument("--json", action="store_true", help="Output recorded event as JSON.")

    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    """Entry point for the ``sift`` CLI command.

    @param argv: Optional argument vector (defaults to ``sys.argv[1:]``).
    @return: Process exit code (0 on success, 1 on failed doctor check or usage error).
    """
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command == "version":
        print(f"sift {sift_core.VERSION}")
        return 0

    if args.command == "status":
        status = collect_status()
        if args.json:
            print(json.dumps(status, indent=2))
        else:
            print(f"sift {status['version']} ({status['install_dir']})")
            print(f"Core installed: {'yes' if status['core_installed'] else 'no'}")
            print(f"Sink: {status['config']['sink']} (log_dir={status['config']['log_dir']})")
            print("Detected hosts:")
            for host, found in status["hosts_detected"].items():
                print(f"  - {host}: {'yes' if found else 'no'}")
            print("Installed adapters:")
            for adapter, installed in status["adapters_installed"].items():
                print(f"  - {adapter}: {'yes' if installed else 'no'}")
        return 0

    if args.command == "doctor":
        report = run_doctor()
        if args.json:
            print(json.dumps(report, indent=2))
        else:
            for name, info in report["checks"].items():
                mark = "PASS" if info["ok"] else ("WARN" if info.get("optional") else "FAIL")
                print(f"[{mark}] {name}: {info['detail']}")
        return 0 if report["ok"] else 1

    if args.command == "config":
        current = sift_core.load_config()
        changed = any(
            v is not None for v in (args.sink, args.vault, args.folder, args.ignore_reads)
        )
        if changed:
            updated = sift_core.SiftConfig(
                sink=args.sink if args.sink is not None else current.sink,
                log_dir=current.log_dir,
                obsidian_vault=args.vault if args.vault is not None else current.obsidian_vault,
                obsidian_folder=args.folder if args.folder is not None else current.obsidian_folder,
                ignore_reads=args.ignore_reads if args.ignore_reads is not None else current.ignore_reads,
                max_target_len=current.max_target_len,
            )
            sift_core.save_config(updated)
            current = updated

        if args.json:
            print(json.dumps(asdict(current), indent=2))
        else:
            for k, v in asdict(current).items():
                print(f"{k}: {v}")
        return 0

    if args.command == "recall":
        events = sift_core.recall_events(
            limit=args.last,
            project=args.project,
            host=args.host,
            days=args.days,
        )
        if args.json:
            print(json.dumps({"count": len(events), "events": events}, indent=2))
        elif not events:
            print("No recorded events found.")
        else:
            for ev in events:
                ts = _dt.datetime.fromtimestamp(int(ev.get("t", 0))).strftime("%Y-%m-%d %H:%M:%S")
                suffix = " [err]" if ev.get("s") == "err" else ""
                print(f"{ts} [{ev.get('h')}/{ev.get('p')}] {ev.get('a')}: {ev.get('x')}{suffix}")
        return 0

    if args.command == "digest":
        summary = sift_core.build_digest(date_str=args.date)
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            print(f"Sift Digest — {summary['date']} ({summary['total_events']} events, {summary['errors']} errors)")
            if summary["by_host"]:
                print("By host: " + ", ".join(f"{k}={v}" for k, v in sorted(summary["by_host"].items())))
            if summary["by_project"]:
                print("By project: " + ", ".join(f"{k}={v}" for k, v in sorted(summary["by_project"].items())))
            if summary["targets"]:
                print("Targets:")
                for tgt in summary["targets"][:15]:
                    print(f"  - {tgt}")
        return 0

    if args.command == "record":
        event = sift_core.record_event(
            host=args.host,
            tool_name=args.tool,
            args=args.args,
            status=args.status,
            project=args.project,
        )
        if args.json:
            print(json.dumps({"recorded": event is not None, "event": event}, indent=2))
        return 0

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
