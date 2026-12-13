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
import subprocess
import sys
import tempfile
import urllib.request
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any, Optional, Sequence

import sift_core

# Default directory where sift adapters and logs are installed.
DEFAULT_INSTALL_DIR_NAME: str = ".sift"

# Remote installer URL used when sift_cli runs outside a local git checkout.
DEFAULT_INSTALL_URL: str = "https://raw.githubusercontent.com/oldtecky/sift/master/install.sh"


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
        adapter_markers=(".hermes/plugins/sift/__init__.py",),
    ),
    HostSpec(
        name="vscode",
        commands=("code", "cursor", "windsurf", "antigravity"),
        home_markers=(".antigravity-ide",),
        adapter_markers=(
            f"{DEFAULT_INSTALL_DIR_NAME}/adapters/vscode/extension.js",
            f".antigravity-ide/extensions/oldtecky.sift-{sift_core.VERSION}-universal/package.json",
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
)


def _home_dir() -> Path:
    """Resolve the current user's home directory, respecting ``HOME`` / ``USERPROFILE``.

    @return: Path object pointing to the active home directory.
    """
    return sift_core.home_dir()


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
    """Collect installation status for sift core, config, hosts, and adapters.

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

    # Also discover any custom adapters placed in ~/.sift/adapters/<name>/
    adapters_root = install_dir / "adapters"
    if adapters_root.is_dir():
        known_dirs = {"claude-code": "claude"}
        for child in sorted(adapters_root.iterdir(), key=lambda p: p.name):
            if not child.is_dir():
                continue
            mapped = known_dirs.get(child.name, child.name)
            if mapped not in installed_adapters and any(child.iterdir()):
                installed_adapters.append(mapped)

    cfg = sift_core.load_config(home=base_home)
    return {
        "version": sift_core.VERSION,
        "install_dir": str(install_dir),
        "core_installed": (install_dir / "sift_core.py").is_file(),
        "config": asdict(cfg),
        "detected_hosts": detected_hosts,
        "installed_adapters": installed_adapters,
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

    inst_parser = subparsers.add_parser("install", help="Install or update sift adapters for one or more hosts.")
    inst_parser.add_argument("--all", action="store_true", dest="install_all", help="Install all detected hosts non-interactively.")
    inst_parser.add_argument("--hosts", default="", help="Comma-separated host list (e.g. hermes,claude).")
    for spec in HOST_REGISTRY:
        inst_parser.add_argument(
            f"--{spec.name}",
            action="store_true",
            dest=f"host_{spec.name}",
            help=f"Install {spec.name} adapter.",
        )

    return parser


def run_install(hosts: Sequence[str], *, install_all: bool = False) -> int:
    """Invoke ``install.sh`` locally or from GitHub for the requested hosts.

    @param hosts: List of host names to install exclusively (force-included).
    @param install_all: When True, install all detected hosts non-interactively.
    @return: Process exit code from ``install.sh``.
    """
    bash_bin = shutil.which("bash") or "bash"
    local_installer = Path(__file__).resolve().parent / "install.sh"
    env = dict(os.environ)
    cmd_args = ["--yes"]

    cleaned = [h.strip().lower() for h in hosts if h.strip()]
    if cleaned and not install_all:
        csv = ",".join(dict.fromkeys(cleaned))
        cmd_args.extend(["--only", csv])
        existing_inc = env.get("SIFT_INCLUDE_HOSTS", "").strip()
        env["SIFT_INCLUDE_HOSTS"] = f"{existing_inc},{csv}" if existing_inc else csv

    tmp_path: Optional[Path] = None
    try:
        if local_installer.is_file():
            script_path = local_installer
        else:
            with tempfile.NamedTemporaryFile("wb", suffix=".sh", delete=False) as tmp:
                with urllib.request.urlopen(DEFAULT_INSTALL_URL, timeout=15) as resp:
                    tmp.write(resp.read())
                tmp_path = Path(tmp.name)
            script_path = tmp_path

        res = subprocess.run([bash_bin, str(script_path), *cmd_args], env=env, check=False)
        return int(res.returncode)
    except Exception as exc:
        print(f"[sift] ERROR: install failed: {exc}", file=sys.stderr)
        return 1
    finally:
        if tmp_path is not None and tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass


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
            print(f"Detected hosts: [{', '.join(status['detected_hosts'])}]")
            print(f"Installed adapters: [{', '.join(status['installed_adapters'])}]")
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

    if args.command == "install":
        selected: list[str] = [
            spec.name for spec in HOST_REGISTRY if getattr(args, f"host_{spec.name}", False)
        ]
        if args.hosts:
            selected.extend(h.strip() for h in args.hosts.split(",") if h.strip())
        return run_install(selected, install_all=bool(args.install_all))

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
