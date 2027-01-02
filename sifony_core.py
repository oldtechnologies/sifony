"""sifony_core — Manages context for your agents - free, local, zero tokens.

Provides zero-token, fail-open cross-host activity capture into compact
append-only ``.jsonl`` logs and optional Obsidian Markdown notes, plus bounded
tail-read memory recall across Hermes, Claude Code, Codex, OpenClaw, and
VSCode/Antigravity.
"""

from __future__ import annotations

import datetime as _dt
import fnmatch as _fnmatch
import gzip as _gzip
import hashlib as _hashlib
import json
import logging
import os
import re
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Optional, Protocol, runtime_checkable

try:
    import fcntl as _fcntl
except ImportError:  # Windows
    _fcntl = None  # type: ignore[assignment]

try:
    import msvcrt as _msvcrt
except ImportError:  # POSIX
    _msvcrt = None  # type: ignore[assignment]

# Package version shared across core, CLI, and installer.
VERSION: str = "0.2.6"  # x-release-please-version

# Default directory name under user home for sifony state and logs.
DEFAULT_INSTALL_DIR_NAME: str = ".sifony"

# Default maximum target/command string length stored per event.
DEFAULT_MAX_TARGET_LEN: int = 160

# Valid sink modes for storing captured work events.
VALID_SINKS: frozenset[str] = frozenset({"jsonl", "obsidian", "both"})

# Valid release channels for installs and updates.
VALID_CHANNELS: frozenset[str] = frozenset({"stable", "beta"})

# Default filename/path glob patterns skipped to prevent logging sensitive paths.
DEFAULT_IGNORE_PATTERNS: tuple[str, ...] = (
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "id_rsa*",
    "id_ed25519*",
    "*secret*",
)

# Shared logger for all sifony modules and adapters.
logger: logging.Logger = logging.getLogger("sifony")

# Re-entrant lock protecting concurrent in-process file writes.
_write_lock: threading.RLock = threading.RLock()

# Read-only shell commands filtered out when ignore_reads is enabled.
_SAFE_TERMINAL_HEADS: frozenset[str] = frozenset({
    "ls", "pwd", "cd", "cat", "head", "tail", "grep", "rg", "ag",
    "file", "wc", "uniq", "echo", "printf", "which",
    "whereis", "type", "stat", "du", "df",
})

# Two-token read-only git subcommands filtered out when ignore_reads is enabled.
_SAFE_TERMINAL_PREFIXES: frozenset[str] = frozenset({
    "git status", "git diff", "git log", "git show", "git branch",
})

# Read-only tool names across supported AI harnesses.
_READ_ONLY_TOOLS: frozenset[str] = frozenset({
    "read", "read_file", "view_file", "view_file_outline", "view_code_item",
    "list_dir", "find_by_name", "grep_search", "search_files", "ripgrep", "glob",
    "ls", "cat", "search_web", "web_search", "read_resource", "list_resources", "get_file",
})

# Terminal/shell tool names whose command argument should be checked for read-only noise.
_TERMINAL_TOOLS: frozenset[str] = frozenset({
    "terminal", "bash", "shell", "run_command", "exec", "execute_command",
})

# Shell operators indicating chained, piped, redirected, or substituted commands.
_SHELL_CONTROL_RE: re.Pattern[str] = re.compile(r"(&&|\|\||[;|><`\n]|\$\()")

# Valid ISO date format for daily log files and digest lookups.
_DATE_STR_RE: re.Pattern[str] = re.compile(r"^\d{4}-\d{2}-\d{2}$")

# Default vault name used when no explicit vault is provided.
DEFAULT_VAULT: str = "default"

# Valid vault name pattern (alphanumeric, hyphen, underscore, max 32 chars).
_VAULT_NAME_RE: re.Pattern[str] = re.compile(r"^[a-z0-9][a-z0-9_-]{0,31}$")

# Patterns for redacting common credentials before persisting command/arg targets.
_SECRET_PATTERNS: tuple[tuple[re.Pattern[str], str], ...] = (
    (re.compile(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:.*?-----END [A-Z0-9 ]*PRIVATE KEY-----|.*$)"), "[REDACTED_PRIVATE_KEY]"),
    (re.compile(r"(?i)(bearer\s+)[A-Za-z0-9._\-+/=]{4,}"), r"\1[REDACTED]"),
    (re.compile(r"(?i)(authorization\s*:\s*basic\s+)[A-Za-z0-9+/=]{8,}"), r"\1[REDACTED]"),
    (re.compile(r"([a-zA-Z][a-zA-Z0-9+.\-]*://[^:/\s@]+:)([^@\s/]+)(@)"), r"\1[REDACTED]\3"),
    (re.compile(r"(?i)([?&](?:api[_-]?key|token|access_token|secret|password|key)=)([^&\s#]+)"), r"\1[REDACTED]"),
    (
        re.compile(
            r"\b("
            r"sk-[A-Za-z0-9_\-]{12,}"
            r"|gh[pousr]_[A-Za-z0-9]{20,}"
            r"|github_pat_[A-Za-z0-9_]{20,}"
            r"|AIza[0-9A-Za-z\-_]{20,}"
            r"|xox[abprs]-[A-Za-z0-9\-]{10,}"
            r"|AKIA[0-9A-Z]{16}"
            r")\b"
        ),
        "[REDACTED]",
    ),
    (
        re.compile(r'(?i)("(?:[a-z0-9_]*(?:api[_-]?key|secret|token|password|passwd|auth|pat))"\s*:\s*")([^"$][^"]*)(")'),
        r"\1[REDACTED]\3",
    ),
    (
        re.compile(
            r"(?i)\b([A-Z0-9_]*(?:API_KEY|SECRET|TOKEN|PASSWORD|PASSWD|PAT)\s*=\s*)([^\s\"']+|\"[^\"]*\"|'[^']*')"
        ),
        r"\1[REDACTED]",
    ),
)


@dataclass(frozen=True)
class SifonyConfig:
    """Immutable runtime configuration for sifony memory capture and sinks.

    @param sink: Output sink mode (``jsonl``, ``obsidian``, or ``both``).
    @param log_dir: Directory where daily ``YYYY-MM-DD.jsonl`` files are stored.
    @param obsidian_vault: Optional path to an Obsidian vault root.
    @param obsidian_folder: Subfolder inside the Obsidian vault for daily notes.
    @param ignore_reads: When True, skip read-only tools/commands to save space.
    @param max_target_len: Maximum character length for stored target/command text.
    @param channel: Release channel (``stable`` or ``beta``).
    """

    sink: str = "jsonl"
    log_dir: str = ""
    obsidian_vault: str = ""
    obsidian_folder: str = "Sifony"
    ignore_reads: bool = True
    max_target_len: int = DEFAULT_MAX_TARGET_LEN
    channel: str = "stable"
    schema_v: int = 1
    auto_update: bool = False
    telemetry: bool = False


@runtime_checkable
class MemoryAdapter(Protocol):
    """Protocol defining the minimal cross-host memory adapter contract.

    Implementations wrap host-specific hook signatures and must fail open
    (returning None / unchanged result) on unexpected errors.
    """

    def pre_tool(self, tool_name: str, args: Any) -> Optional[dict[str, str]]:
        """Optional pre-tool hook before execution.

        @param tool_name: Name of the tool being invoked.
        @param args: Tool arguments payload.
        @return: Optional decision dict, or None to allow execution.
        """
        ...

    def post_tool(self, tool_name: str, result: Any) -> Any:
        """Record tool activity after execution and return result unchanged.

        @param tool_name: Name of the tool that ran.
        @param result: Raw tool output.
        @return: Original tool output unchanged.
        """
        ...


# Backwards-compatible alias for earlier imports.
GuardrailAdapter = MemoryAdapter


def home_dir(home: Optional[Path] = None) -> Path:
    """Resolve the active home directory, respecting ``HOME`` / ``USERPROFILE``.

    @param home: Optional explicit Path override.
    @return: Resolved Path to the user's home directory.
    """
    if home is not None:
        return Path(home)
    env_home = os.environ.get("HOME") or os.environ.get("USERPROFILE")
    return Path(env_home) if env_home else Path.home()


def default_install_dir(home: Optional[Path] = None) -> Path:
    """Return the ``~/.sifony`` directory path.

    @param home: Optional explicit home directory override.
    @return: Path to the sifony installation/data directory.
    """
    return home_dir(home) / DEFAULT_INSTALL_DIR_NAME


def default_log_dir(home: Optional[Path] = None) -> Path:
    """Return the default ``~/.sifony/logs`` directory path.

    @param home: Optional explicit home directory override.
    @return: Path to the daily JSONL log directory.
    """
    return default_install_dir(home) / "logs"


def ignore_path(home: Optional[Path] = None) -> Path:
    """Return path to ``~/.sifony/.sifonyignore``."""
    return default_install_dir(home) / ".sifonyignore"


def load_ignore_patterns(home: Optional[Path] = None) -> list[str]:
    """Load default plus user-defined glob ignore patterns from ``.sifonyignore``."""
    patterns = list(DEFAULT_IGNORE_PATTERNS)
    file = ignore_path(home)
    if file.is_file():
        try:
            for raw in file.read_text(encoding="utf-8", errors="replace").splitlines():
                line = raw.strip()
                if line and not line.startswith("#") and line.lower() not in {p.lower() for p in patterns}:
                    patterns.append(line)
        except OSError:
            pass
    return patterns


def is_ignored_target(target: str, home: Optional[Path] = None) -> bool:
    """Return True if target path or any whitespace/delimiter token matches ``.sifonyignore``."""
    cleaned = (target or "").strip()
    if not cleaned:
        return False
    patterns = load_ignore_patterns(home)
    base = Path(cleaned).name.lower()
    full = cleaned.lower()
    ws_tokens = [tok.lower() for tok in cleaned.split() if tok]
    delim_tokens = [tok.lower() for tok in re.split(r'[\s=<>|&;:,()\[\]{}"\']+', cleaned) if tok]
    tokens = list(dict.fromkeys(ws_tokens + delim_tokens))
    tok_bases = [Path(tok).name for tok in tokens]
    for pat in patterns:
        p = pat.lower()
        if _fnmatch.fnmatchcase(base, p) or _fnmatch.fnmatchcase(full, p):
            return True
        for tok, tb in zip(tokens, tok_bases):
            if _fnmatch.fnmatchcase(tb, p) or _fnmatch.fnmatchcase(tok, p):
                return True
    return False


def config_path(home: Optional[Path] = None) -> Path:
    """Return the path to ``~/.sifony/config.json``.

    @param home: Optional explicit home directory override.
    @return: Path to the JSON configuration file.
    """
    return default_install_dir(home) / "config.json"


def load_config(home: Optional[Path] = None) -> SifonyConfig:
    """Load ``~/.sifony/config.json`` with safe defaults on missing or invalid files.

    @param home: Optional explicit home directory override.
    @return: Validated ``SifonyConfig`` instance.
    """
    fallback_log_dir = str(default_log_dir(home))
    cfg_file = config_path(home)
    if not cfg_file.is_file():
        return SifonyConfig(log_dir=fallback_log_dir)

    try:
        raw = json.loads(cfg_file.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return SifonyConfig(log_dir=fallback_log_dir)
    except Exception as exc:
        logger.debug("Failed to read config %s: %s", cfg_file, exc)
        return SifonyConfig(log_dir=fallback_log_dir)

    sink = str(raw.get("sink", "jsonl")).strip().lower()
    if sink not in VALID_SINKS:
        sink = "jsonl"

    log_dir = str(raw.get("log_dir") or fallback_log_dir).strip()
    obsidian_vault = str(raw.get("obsidian_vault") or "").strip()
    obsidian_folder = str(raw.get("obsidian_folder") or "Sifony").strip() or "Sifony"
    ignore_reads = bool(raw.get("ignore_reads", True))

    raw_max_len = raw.get("max_target_len", DEFAULT_MAX_TARGET_LEN)
    max_target_len = raw_max_len if isinstance(raw_max_len, int) and raw_max_len >= 20 else DEFAULT_MAX_TARGET_LEN

    channel = str(raw.get("channel", "stable")).strip().lower()
    if channel not in VALID_CHANNELS:
        channel = "stable"

    return SifonyConfig(
        sink=sink,
        log_dir=log_dir,
        obsidian_vault=obsidian_vault,
        obsidian_folder=obsidian_folder,
        ignore_reads=ignore_reads,
        max_target_len=max_target_len,
        channel=channel,
        schema_v=int(raw.get("schema_v", 1)) if isinstance(raw.get("schema_v"), int) else 1,
        auto_update=raw.get("auto_update") if isinstance(raw.get("auto_update"), bool) else False,
        telemetry=raw.get("telemetry") if isinstance(raw.get("telemetry"), bool) else False,
    )


def _validate_obsidian_folder(folder: str) -> str:
    """Validate Obsidian subfolder name to prevent path traversal outside the vault."""
    cleaned = (folder or "Sifony").strip() or "Sifony"
    p = Path(cleaned)
    if p.is_absolute() or ".." in p.parts:
        raise ValueError(f"Invalid obsidian_folder '{folder}'; must be a relative subfolder inside the vault")
    return cleaned


def validate_date_str(date_str: str) -> str:
    """Validate a ``YYYY-MM-DD`` calendar date string to prevent path traversal.

    @param date_str: Candidate date string.
    @return: Validated date string.
    @throws ValueError: If format or calendar date is invalid.
    """
    cleaned = str(date_str).strip()
    if not _DATE_STR_RE.match(cleaned):
        raise ValueError(f"Invalid date '{date_str}'; expected YYYY-MM-DD")
    _dt.date.fromisoformat(cleaned)
    return cleaned


def normalize_vault(vault: Optional[str]) -> str:
    """Normalize and validate a vault identifier.

    @param vault: Raw vault name (defaults to ``default``).
    @return: Lowercase validated vault name.
    @throws ValueError: If vault name contains invalid characters.
    """
    if vault is None or not str(vault).strip():
        return DEFAULT_VAULT
    cleaned = str(vault).strip().lower()
    if not _VAULT_NAME_RE.match(cleaned):
        raise ValueError(f"Invalid vault name '{vault}'; use [a-z0-9][a-z0-9_-]{{0,31}}")
    return cleaned


def redact_secrets(text: str) -> str:
    """Mask known API keys, tokens, and credential assignments in free text.

    @param text: Input string.
    @return: Redacted string.
    """
    result = text
    for pattern, repl in _SECRET_PATTERNS:
        result = pattern.sub(repl, result)
    return result


def infer_status(result: Any) -> str:
    """Infer ``ok`` or ``err`` status from a host tool result payload.

    @param result: Raw tool output returned by a host harness.
    @return: ``err`` when error flags or non-zero exit codes are present, else ``ok``.
    """
    if isinstance(result, dict):
        if result.get("error") or result.get("is_error"):
            return "err"
        for code_key in ("returncode", "exit_code"):
            code = result.get(code_key)
            if isinstance(code, int) and not isinstance(code, bool) and code != 0:
                return "err"
    return "ok"


def save_config(config: SifonyConfig, home: Optional[Path] = None) -> Path:
    """Atomically persist ``SifonyConfig`` to ``~/.sifony/config.json``.

    @param config: Configuration object to write.
    @param home: Optional explicit home directory override.
    @return: Path to the written configuration file.
    @throws ValueError: If ``config.sink``, ``config.channel``, or ``config.obsidian_folder`` is invalid.
    """
    if config.sink not in VALID_SINKS:
        raise ValueError(f"Invalid sink '{config.sink}'; expected one of {sorted(VALID_SINKS)}")
    if config.channel not in VALID_CHANNELS:
        raise ValueError(f"Invalid channel '{config.channel}'; expected one of {sorted(VALID_CHANNELS)}")
    obsidian_folder = _validate_obsidian_folder(config.obsidian_folder)

    cfg_file = config_path(home)
    cfg_file.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "schema_v": int(config.schema_v),
        "sink": config.sink,
        "log_dir": config.log_dir or str(default_log_dir(home)),
        "obsidian_vault": config.obsidian_vault,
        "obsidian_folder": obsidian_folder,
        "ignore_reads": bool(config.ignore_reads),
        "max_target_len": int(config.max_target_len),
        "channel": config.channel,
        "auto_update": bool(config.auto_update),
        "telemetry": bool(config.telemetry),
    }

    tmp_file = cfg_file.with_name(f".config.{os.getpid()}.{threading.get_ident()}.tmp")
    with _write_lock:
        tmp_file.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        os.replace(tmp_file, cfg_file)
    return cfg_file


def is_safe_terminal(cmd: str) -> bool:
    """Determine whether a single shell command is a known read-only operation.

    Commands containing chaining, piping, redirection, or command substitution
    are always treated as non-read-only so side effects are never dropped.

    @param cmd: Raw shell command string.
    @return: True if the command is a simple allowlisted read-only call.
    """
    if not isinstance(cmd, str):
        return False
    stripped = cmd.strip()
    if not stripped or _SHELL_CONTROL_RE.search(stripped):
        return False
    parts = stripped.split()
    head = Path(parts[0]).name
    first_two = f"{head} {parts[1]}" if len(parts) > 1 else head
    return head in _SAFE_TERMINAL_HEADS or first_two in _SAFE_TERMINAL_PREFIXES


def _extract_command_text(args: Any) -> str:
    """Extract a command string from common terminal tool argument shapes."""
    if isinstance(args, str):
        return args.strip()
    if isinstance(args, dict):
        for key in ("command", "cmd", "CommandLine", "script"):
            val = args.get(key)
            if isinstance(val, str) and val.strip():
                return val.strip()
    return ""


def _extract_target(tool_name: str, args: Any, max_len: int) -> str:
    """Extract a concise, bounded target string from tool arguments."""
    text = ""
    if isinstance(args, str):
        text = args
    elif isinstance(args, dict):
        for key in ("path", "file_path", "Path", "TargetFile", "command", "cmd", "CommandLine", "url", "query"):
            val = args.get(key)
            if isinstance(val, str) and val.strip():
                text = val
                break
        if not text:
            try:
                text = json.dumps(args, separators=(",", ":"), sort_keys=True, default=str)
            except Exception:
                text = repr(args)
    elif args is not None:
        text = str(args)

    collapsed = redact_secrets(" ".join(text.split()))
    if len(collapsed) > max_len:
        return collapsed[: max_len - 1] + "…"
    return collapsed


def is_read_only_event(tool_name: str, args: Any = None) -> bool:
    """Return True if the tool invocation is purely read-only noise.

    @param tool_name: Tool identifier (e.g. ``read_file``, ``bash``).
    @param args: Tool arguments payload.
    @return: True when the event is read-only and safe to omit under ``ignore_reads``.
    """
    normalized = (tool_name or "").strip().lower()
    if normalized in _READ_ONLY_TOOLS:
        return True
    if normalized in _TERMINAL_TOOLS:
        cmd = _extract_command_text(args)
        if cmd:
            return is_safe_terminal(cmd)
    return False


def build_event(
    host: str,
    tool_name: str,
    args: Any = None,
    *,
    status: str = "ok",
    project: Optional[str] = None,
    vault: Optional[str] = None,
    timestamp: Optional[int] = None,
    max_target_len: int = DEFAULT_MAX_TARGET_LEN,
) -> dict[str, Any]:
    """Build a compact, size-optimized work-memory event dictionary.

    Keys are intentionally short to minimize disk footprint per event:
    ``t`` (unix seconds), ``h`` (host), ``p`` (project), ``a`` (action/tool),
    ``x`` (target), ``s`` (status), and optional ``v`` (vault when non-default).

    @param host: AI host name (e.g. ``hermes``, ``claude-code``, ``vscode``).
    @param tool_name: Invoked tool or action name.
    @param args: Tool arguments or target path/command.
    @param status: Execution status (``ok`` or ``err``).
    @param project: Optional project name (defaults to current directory name).
    @param vault: Optional scoped vault name (omitted when ``default``).
    @param timestamp: Optional Unix epoch seconds override.
    @param max_target_len: Maximum character length for target text.
    @return: Compact event dictionary ready for JSONL serialization.
    """
    proj = (project or Path.cwd().name or "default").strip()[:64]
    norm_host = (host or "unknown").strip().lower()[:32]
    norm_action = (tool_name or "unknown").strip()[:48]
    norm_status = "err" if str(status).strip().lower() in {"err", "error", "fail", "failed"} else "ok"
    target = _extract_target(norm_action, args, max_target_len)
    norm_vault = normalize_vault(vault)

    event: dict[str, Any] = {
        "t": int(timestamp if timestamp is not None else time.time()),
        "h": norm_host,
        "p": proj,
        "a": norm_action,
        "x": target,
        "s": norm_status,
    }
    if norm_vault != DEFAULT_VAULT:
        event["v"] = norm_vault
    return event


def vault_policy_path(home: Optional[Path] = None) -> Path:
    """Return the path to ``~/.sifony/vaults.json``."""
    return default_install_dir(home) / "vaults.json"


_VAULT_POLICY_CORRUPT: dict[str, dict[str, list[str]]] = {"__corrupt__": {}}


def load_vault_policy(home: Optional[Path] = None) -> dict[str, dict[str, list[str]]]:
    """Load scoped vault per-host permission grants (fail-closed if file exists but is corrupt).

    Schema: ``{"<vault>": {"read": ["*"], "write": ["hermes"]}}``.
    Returns empty dict when no policy file exists (open local default).
    """
    policy_file = vault_policy_path(home)
    if not policy_file.is_file():
        return {}
    try:
        raw = json.loads(policy_file.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return dict(_VAULT_POLICY_CORRUPT)
        return {str(k).strip().lower(): v for k, v in raw.items() if isinstance(v, dict)}
    except Exception as exc:
        logger.debug("Failed to read vault policy %s: %s", policy_file, exc)
        return dict(_VAULT_POLICY_CORRUPT)


def save_vault_policy(policy: dict[str, dict[str, list[str]]], home: Optional[Path] = None) -> Path:
    """Atomically persist ``~/.sifony/vaults.json``."""
    if "__corrupt__" in policy:
        raise ValueError("refusing to persist corrupt vault policy sentinel")
    clean_policy = {k: v for k, v in policy.items() if k != "__corrupt__"}
    policy_file = vault_policy_path(home)
    policy_file.parent.mkdir(parents=True, exist_ok=True)
    tmp_file = policy_file.with_name(f".vaults.{os.getpid()}.{threading.get_ident()}.tmp")
    with _write_lock:
        tmp_file.write_text(json.dumps(clean_policy, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        os.replace(tmp_file, policy_file)
    return policy_file


def can_access_vault(
    host: Optional[str],
    vault: str,
    mode: str,
    *,
    home: Optional[Path] = None,
) -> bool:
    """Check whether ``host`` is allowed to ``read`` or ``write`` ``vault``.

    When ``vaults.json`` has no entry for ``vault``, access is allowed (zero-friction
    default). Explicit entries are default-deny unless ``host`` or ``*`` is listed.
    """
    policy = load_vault_policy(home)
    if "__corrupt__" in policy:
        return False
    rule = policy.get(str(vault or "").strip().lower())
    if not isinstance(rule, dict):
        return True
    allowed = rule.get(mode)
    if not isinstance(allowed, list):
        return False
    norm_allowed = {str(h).strip().lower() for h in allowed}
    if "*" in norm_allowed:
        return True
    if not host:
        return False
    return host.strip().lower() in norm_allowed


def _lock_file(fh: Any) -> None:
    """Acquire an exclusive advisory lock on an open file handle (POSIX/Windows)."""
    if _fcntl is not None:
        _fcntl.flock(fh.fileno(), _fcntl.LOCK_EX)
    elif _msvcrt is not None:
        try:
            fh.seek(0)
            _msvcrt.locking(fh.fileno(), _msvcrt.LK_LOCK, 1)
        except OSError:
            pass


def _unlock_file(fh: Any) -> None:
    """Release an advisory lock on an open file handle."""
    if _fcntl is not None:
        _fcntl.flock(fh.fileno(), _fcntl.LOCK_UN)
    elif _msvcrt is not None:
        try:
            fh.seek(0)
            _msvcrt.locking(fh.fileno(), _msvcrt.LK_UNLCK, 1)
        except OSError:
            pass


def _append_lines_locked(path: Path, lines: list[str], header: Optional[str] = None) -> bool:
    """Append lines atomically under thread + file locks. Fail-open on error."""
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with _write_lock:
            with open(path, "a+", encoding="utf-8") as fh:
                _lock_file(fh)
                try:
                    fh.seek(0, os.SEEK_END)
                    if header and fh.tell() == 0:
                        fh.write(header)
                    for line in lines:
                        fh.write(line + "\n")
                    fh.flush()
                finally:
                    _unlock_file(fh)
        return True
    except Exception as exc:
        logger.debug("sifony append failed for %s: %s", path, exc)
        return False


def _date_for_ts(ts: int) -> str:
    """Return local YYYY-MM-DD date string for a Unix timestamp."""
    return _dt.datetime.fromtimestamp(ts).strftime("%Y-%m-%d")


def _time_for_ts(ts: int) -> str:
    """Return local HH:MM:SS time string for a Unix timestamp."""
    return _dt.datetime.fromtimestamp(ts).strftime("%H:%M:%S")


def append_jsonl(event: dict[str, Any], log_dir: Path) -> bool:
    """Append a compact event line to ``<log_dir>/YYYY-MM-DD.jsonl`` in O(1) time.

    @param event: Normalized compact event dictionary.
    @param log_dir: Target directory for daily JSONL files.
    @return: True if written successfully, False on failure (fail-open).
    """
    date_str = _date_for_ts(int(event.get("t", time.time())))
    target_file = Path(log_dir) / f"{date_str}.jsonl"
    line = json.dumps(event, separators=(",", ":"), ensure_ascii=False)
    return _append_lines_locked(target_file, [line])


def append_obsidian(event: dict[str, Any], vault_path: Path, folder: str = "Sifony") -> bool:
    """Append a concise Markdown bullet to ``<vault>/<folder>/YYYY-MM-DD.md``.

    @param event: Normalized compact event dictionary.
    @param vault_path: Path to the Obsidian vault root.
    @param folder: Subfolder inside the vault (default ``Sifony``).
    @return: True if written successfully, False on failure (fail-open).
    """
    if not str(vault_path).strip():
        return False
    try:
        folder = _validate_obsidian_folder(folder or "Sifony")
    except ValueError:
        return False
    ts = int(event.get("t", time.time()))
    date_str = _date_for_ts(ts)
    time_str = _time_for_ts(ts)
    target_file = Path(vault_path) / (folder or "Sifony") / f"{date_str}.md"
    header = f"# Sifony Work Memory — {date_str}\n\n"
    status_suffix = " [err]" if event.get("s") == "err" else ""
    target = event.get("x") or ""
    detail = f": `{target}`" if target else ""
    bullet = f"- {time_str} [{event.get('h')}/{event.get('p')}] **{event.get('a')}**{detail}{status_suffix}"
    return _append_lines_locked(target_file, [bullet], header=header)


def _emit_metric(
    name: str,
    count: int = 1,
    host: str = "",
    error: str = "",
    home: Optional[Path] = None,
) -> None:
    """Fail-open wrapper so metrics errors never break core memory operations."""
    try:
        record_metric(name, count=count, host=host, error=error, home=home)
    except Exception:
        pass


def default_metrics_dir(home: Optional[Path] = None) -> Path:
    """Return path to ``~/.sifony/metrics``."""
    return default_install_dir(home) / "metrics"


def metrics_path(
    home: Optional[Path] = None,
    ts: Optional[int] = None,
) -> Path:
    """Return daily JSONL metric file path for ``ts``."""
    stamp = int(time.time()) if ts is None else int(ts)
    return default_metrics_dir(home) / f"{_date_for_ts(stamp)}.jsonl"


def _sanitize_metric_token(raw: str, max_len: int) -> str:
    return "".join(
        ch for ch in str(raw).strip() if ch.isascii() and (ch.isalnum() or ch in "_-.")
    )[:max_len]


def record_metric(
    name: str,
    *,
    count: int = 1,
    host: str = "",
    error: str = "",
    home: Optional[Path] = None,
    ts: Optional[int] = None,
) -> bool:
    """Append one local metric event to ``~/.sifony/metrics/YYYY-MM-DD.jsonl``."""
    clean_name = _sanitize_metric_token(name, 64)
    if not clean_name or int(count) <= 0:
        return False
    stamp = int(time.time()) if ts is None else int(ts)
    entry: dict[str, Any] = {
        "t": stamp,
        "m": clean_name,
        "c": int(count),
    }
    clean_host = _sanitize_metric_token(host, 64) if host else ""
    if clean_host:
        entry["h"] = clean_host
    clean_err = _sanitize_metric_token(error, 64) if error else ""
    if clean_err:
        entry["e"] = clean_err
    try:
        path = metrics_path(home=home, ts=stamp)
        return _append_lines_locked(path, [json.dumps(entry, separators=(",", ":"))])
    except Exception:
        return False


def get_recent_metrics(
    limit: int = 100,
    home: Optional[Path] = None,
) -> list[dict[str, Any]]:
    """Return up to ``limit`` recent metric records ordered newest-first."""
    lim = int(limit)
    if lim <= 0:
        return []
    m_dir = default_metrics_dir(home)
    if not m_dir.is_dir():
        return []
    files = sorted((p for p in m_dir.glob("*.jsonl") if p.is_file()), key=lambda p: p.name, reverse=True)
    out: list[dict[str, Any]] = []
    for f_path in files:
        day_rows: list[tuple[int, dict[str, Any]]] = []
        try:
            with open(f_path, "r", encoding="utf-8", errors="replace") as fh:
                for idx, raw in enumerate(fh):
                    line = raw.strip()
                    if not line:
                        continue
                    try:
                        rec = json.loads(line)
                    except ValueError:
                        continue
                    if isinstance(rec, dict):
                        day_rows.append((idx, rec))
        except OSError:
            continue
        day_rows.sort(key=lambda pair: (int(pair[1].get("t", 0)), pair[0]), reverse=True)
        for _, rec in day_rows:
            out.append(rec)
            if len(out) >= lim:
                return out
    return out


def _round_pct(num: int, denom: int) -> float:
    return round((num / denom) * 100.0, 2) if denom > 0 else 0.0


def metrics_summary(
    *,
    last_days: Optional[int] = None,
    since: Optional[str] = None,
    until: Optional[str] = None,
    home: Optional[Path] = None,
) -> dict[str, Any]:
    """Aggregate local metrics over ``last_days`` or inclusive ``[since, until]``."""
    today = _dt.date.today()
    if since is None and until is None:
        days = 7 if last_days is None else int(last_days)
        if days <= 0:
            raise ValueError(f"last_days must be positive, got {days}")
        until_d = today
        since_d = today - _dt.timedelta(days=days - 1)
        eff_last: Optional[int] = days
    else:
        until_d = _dt.date.fromisoformat(validate_date_str(until)) if until is not None else today
        if since is not None:
            since_d = _dt.date.fromisoformat(validate_date_str(since))
        else:
            days = 7 if last_days is None else int(last_days)
            if days <= 0:
                raise ValueError(f"last_days must be positive, got {days}")
            since_d = until_d - _dt.timedelta(days=days - 1)
        if since_d > until_d:
            raise ValueError("since date must not be after until date")
        eff_last = None

    since_s = since_d.isoformat()
    until_s = until_d.isoformat()
    counters: dict[str, int] = {}
    host_usage: dict[str, int] = {}
    by_host: dict[str, dict[str, Any]] = {}
    errors_by_type: dict[str, int] = {}
    total_metrics = 0
    files_count = 0

    m_dir = default_metrics_dir(home)
    if m_dir.is_dir():
        for f_path in sorted(m_dir.glob("*.jsonl")):
            if not f_path.is_file():
                continue
            try:
                f_date = _dt.date.fromisoformat(f_path.stem)
            except ValueError:
                continue
            if f_date < since_d or f_date > until_d:
                continue
            files_count += 1
            try:
                with open(f_path, "r", encoding="utf-8", errors="replace") as fh:
                    for raw in fh:
                        line = raw.strip()
                        if not line:
                            continue
                        try:
                            rec = json.loads(line)
                        except ValueError:
                            continue
                        if not isinstance(rec, dict):
                            continue
                        name = str(rec.get("m") or "")
                        cnt = int(rec.get("c") or 0)
                        if not name or cnt <= 0:
                            continue
                        total_metrics += cnt
                        counters[name] = counters.get(name, 0) + cnt
                        h = str(rec.get("h") or "")
                        if h:
                            host_usage[h] = host_usage.get(h, 0) + cnt
                            hs = by_host.setdefault(h, {
                                "total_metrics": 0, "ok": 0, "err": 0, "skip": 0, "calls": 0,
                                "success_rate": 0.0, "failure_rate": 0.0,
                            })
                            hs["total_metrics"] += cnt
                            if name.endswith("_ok") or name.endswith("_hit"):
                                hs["ok"] += cnt
                            elif name.endswith("_err") or name.endswith("_miss"):
                                hs["err"] += cnt
                            elif name.endswith("_skip"):
                                hs["skip"] += cnt
                            elif name == "hook_call":
                                hs["calls"] += cnt
                        err_tok = str(rec.get("e") or "")
                        if err_tok:
                            errors_by_type[err_tok] = errors_by_type.get(err_tok, 0) + cnt
            except OSError:
                continue

    operations: dict[str, dict[str, Any]] = {}
    overall_ok = 0
    overall_err = 0
    for op in ("record", "recall", "search", "pin", "unpin", "profile", "export", "import", "digest", "install", "uninstall", "clean"):
        ok_v = counters.get(f"{op}_ok", 0)
        err_v = counters.get(f"{op}_err", 0)
        skip_v = counters.get(f"{op}_skip", 0)
        hit_v = counters.get(f"{op}_hit", 0)
        miss_v = counters.get(f"{op}_miss", 0)
        if op in ("recall", "search"):
            denom = hit_v + miss_v
            hr = _round_pct(hit_v, denom)
            mr = _round_pct(miss_v, denom)
            operations[op] = {
                "ok": 0, "err": 0, "skip": 0, "hit": hit_v, "miss": miss_v, "calls": 0,
                "total": denom, "hit_rate": hr, "miss_rate": mr,
                "success_rate": hr, "failure_rate": mr,
            }
            overall_ok += hit_v
            overall_err += miss_v
        else:
            denom = ok_v + err_v
            operations[op] = {
                "ok": ok_v, "err": err_v, "skip": skip_v, "hit": 0, "miss": 0, "calls": 0,
                "total": ok_v + err_v + skip_v,
                "success_rate": _round_pct(ok_v, denom),
                "failure_rate": _round_pct(err_v, denom),
                "hit_rate": 0.0, "miss_rate": 0.0,
            }
            overall_ok += ok_v
            overall_err += err_v
    hook_calls = counters.get("hook_call", 0)
    operations["hook"] = {
        "ok": 0, "err": 0, "skip": 0, "hit": 0, "miss": 0,
        "calls": hook_calls, "total": hook_calls,
        "success_rate": 0.0, "failure_rate": 0.0, "hit_rate": 0.0, "miss_rate": 0.0,
    }
    for hs in by_host.values():
        d = hs["ok"] + hs["err"]
        hs["success_rate"] = _round_pct(hs["ok"], d)
        hs["failure_rate"] = _round_pct(hs["err"], d)

    top_errors = [
        {"error": k, "count": v}
        for k, v in sorted(errors_by_type.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    ]
    d_comp = counters.get("digest_completed", 0)
    d_pend = counters.get("digest_pending", 0)
    d_err = counters.get("digest_error_items", 0)
    o_denom = overall_ok + overall_err
    o_sr = _round_pct(overall_ok, o_denom)
    o_fr = _round_pct(overall_err, o_denom)

    return {
        "generated_at": int(time.time()),
        "last_days": eff_last,
        "since": since_s,
        "until": until_s,
        "range": {"last_days": eff_last, "since": since_s, "until": until_s},
        "files": files_count,
        "total_metrics": total_metrics,
        "counters": dict(sorted(counters.items())),
        "operations": operations,
        "overall_success_rate": o_sr,
        "success_rate": o_sr,
        "failure_rate": o_fr,
        "host_usage": dict(sorted(host_usage.items())),
        "by_host": dict(sorted(by_host.items())),
        "errors_by_type": dict(sorted(errors_by_type.items())),
        "top_errors": top_errors,
        "digest": {
            "completed": d_comp, "pending": d_pend, "errors": d_err,
            "total": d_comp + d_pend + d_err,
        },
    }


def format_metrics(summary: dict[str, Any]) -> str:
    """Format a metrics summary dictionary as readable text tables."""
    lines = [
        f"Sifony Metrics ({summary['since']} .. {summary['until']}, {summary['files']} files, {summary['total_metrics']} total)",
        f"Overall: success={summary['overall_success_rate']:.2f}%  failure={summary['failure_rate']:.2f}%",
        "",
        "Operations:",
    ]
    for op, st in sorted(summary["operations"].items()):
        if st["total"] == 0:
            continue
        if op == "hook":
            lines.append(f"  {op:<10} calls={st['calls']}")
        elif op in ("recall", "search"):
            lines.append(f"  {op:<10} hit={st['hit']} miss={st['miss']} hit_rate={st['hit_rate']:.2f}%")
        else:
            lines.append(f"  {op:<10} ok={st['ok']} err={st['err']} skip={st['skip']} success={st['success_rate']:.2f}%")
    lines.extend(["", "Per-host usage:"])
    if not summary["by_host"]:
        lines.append("  (none)")
    else:
        for host, hs in sorted(summary["by_host"].items()):
            lines.append(f"  {host:<16} total={hs['total_metrics']} ok={hs['ok']} err={hs['err']} success={hs['success_rate']:.2f}%")
    lines.extend(["", "Top errors:"])
    if not summary["top_errors"]:
        lines.append("  (none)")
    else:
        for err in summary["top_errors"]:
            lines.append(f"  {err['error']:<20} {err['count']}")
    dig = summary["digest"]
    lines.extend([
        "",
        f"Digest items: completed={dig['completed']} pending={dig['pending']} errors={dig['errors']} total={dig['total']}",
    ])
    return "\n".join(lines)


def record_event(
    host: str,
    tool_name: str,
    args: Any = None,
    *,
    status: str = "ok",
    project: Optional[str] = None,
    vault: Optional[str] = None,
    home: Optional[Path] = None,
    config: Optional[SifonyConfig] = None,
) -> Optional[dict[str, Any]]:
    """Record a cross-agent work event to configured sinks with zero token cost.

    Filters read-only noise when ``config.ignore_reads`` is enabled, enforces
    scoped vault write grants when ``vaults.json`` configures the vault, and
    always fails open so agent tool execution is never interrupted.

    @param host: Host identifier (e.g. ``hermes``, ``claude-code``, ``codex``).
    @param tool_name: Tool or action name.
    @param args: Tool arguments payload.
    @param status: Execution status (``ok`` or ``err``).
    @param project: Optional project name override.
    @param vault: Optional scoped vault name (defaults to ``default``).
    @param home: Optional home directory override.
    @param config: Optional pre-loaded ``SifonyConfig`` instance.
    @return: The recorded event dict, or None if filtered/skipped/denied.
    """
    try:
        cfg = config or load_config(home=home)
        _emit_metric("hook_call", host=host, home=home)
        if cfg.ignore_reads and is_read_only_event(tool_name, args):
            _emit_metric("record_skip", host=host, home=home)
            return None

        norm_vault = normalize_vault(vault)
        if not can_access_vault(host, norm_vault, "write", home=home):
            _emit_metric("record_err", host=host, error="permission_denied", home=home)
            return None

        raw_check = _extract_target(tool_name, args, 4096) if args is not None else ""
        if raw_check and is_ignored_target(raw_check, home=home):
            _emit_metric("record_skip", host=host, home=home)
            return None
        event = build_event(
            host=host,
            tool_name=tool_name,
            args=args,
            status=status,
            project=project,
            vault=norm_vault,
            max_target_len=cfg.max_target_len,
        )
        if is_ignored_target(event.get("x", ""), home=home):
            _emit_metric("record_skip", host=host, home=home)
            return None

        wrote = False
        if cfg.sink in {"jsonl", "both"}:
            log_path = Path(cfg.log_dir) if cfg.log_dir else default_log_dir(home)
            if append_jsonl(event, log_path):
                wrote = True

        if cfg.sink in {"obsidian", "both"} and cfg.obsidian_vault:
            if append_obsidian(event, Path(cfg.obsidian_vault), cfg.obsidian_folder):
                wrote = True

        if wrote:
            _emit_metric("record_ok", host=host, home=home)
        else:
            _emit_metric("record_err", host=host, error="io_error", home=home)

        return event
    except Exception as exc:
        logger.debug("record_event failed (fail-open): %s", exc)
        return None


def _iter_lines_reverse(path: Path, chunk_size: int = 8192):
    """Yield non-empty lines from a file in reverse order using bounded memory."""
    with open(path, "rb") as fh:
        fh.seek(0, os.SEEK_END)
        position = fh.tell()
        buffer = b""
        while position > 0:
            read_size = min(chunk_size, position)
            position -= read_size
            fh.seek(position)
            chunk = fh.read(read_size)
            buffer = chunk + buffer
            lines = buffer.split(b"\n")
            buffer = lines[0]
            for raw_line in reversed(lines[1:]):
                text = raw_line.decode("utf-8", errors="replace").strip()
                if text:
                    yield text
        if buffer:
            text = buffer.decode("utf-8", errors="replace").strip()
            if text:
                yield text


def resolve_log_dir(home: Optional[Path] = None, log_dir: Optional[Path] = None) -> Path:
    """Resolve the active log directory from explicit override, config, or default."""
    if log_dir is not None:
        return Path(log_dir)
    return Path(load_config(home).log_dir or default_log_dir(home))


def recall_events(
    limit: int = 20,
    *,
    project: Optional[str] = None,
    host: Optional[str] = None,
    query: Optional[str] = None,
    vault: Optional[str] = None,
    caller_host: Optional[str] = None,
    days: int = 7,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> list[dict[str, Any]]:
    """Recall the most recent cross-agent memory events using O(k) tail reads.

    Reads daily ``YYYY-MM-DD.jsonl`` files from newest to oldest without loading
    entire log files into memory. Enforces vault read grants when ``caller_host``
    is provided and ``vaults.json`` restricts a vault.

    @param limit: Maximum number of events to return (clamped to >= 1).
    @param project: Optional case-insensitive project name filter.
    @param host: Optional case-insensitive host name filter.
    @param query: Optional case-insensitive substring match across action, target, project, host.
    @param vault: Optional scoped vault filter.
    @param caller_host: Optional requesting host used for vault read-grant enforcement.
    @param days: Maximum number of recent daily log files to scan.
    @param home: Optional home directory override.
    @param log_dir: Optional explicit log directory override.
    @return: List of matching event dicts ordered newest-first.
    """
    target_limit = max(1, int(limit))
    target_days = max(1, int(days))
    is_search = bool(query and str(query).strip())
    m_host = caller_host or host or ""
    resolved_log_dir = resolve_log_dir(home, log_dir)

    if not resolved_log_dir.is_dir():
        _emit_metric("search_miss" if is_search else "recall_miss", host=m_host, home=home)
        return []

    log_files = sorted(
        (p for p in resolved_log_dir.glob("*.jsonl") if p.is_file()),
        key=lambda p: p.name,
        reverse=True,
    )[:target_days]

    proj_filter = project.strip().lower() if project else None
    host_filter = host.strip().lower() if host else None
    query_filter = query.strip().lower() if query else None
    vault_filter = normalize_vault(vault) if vault else None
    policy = load_vault_policy(home) if caller_host else {}
    results: list[dict[str, Any]] = []

    for file_path in log_files:
        try:
            for line in _iter_lines_reverse(file_path):
                try:
                    item = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(item, dict):
                    continue
                ev_vault = str(item.get("v") or DEFAULT_VAULT).strip().lower()
                if vault_filter and ev_vault != vault_filter:
                    continue
                if caller_host and ev_vault in policy:
                    if not can_access_vault(caller_host, ev_vault, "read", home=home):
                        continue
                if host_filter and str(item.get("h", "")).lower() != host_filter:
                    continue
                if proj_filter and proj_filter not in str(item.get("p", "")).lower():
                    continue
                if query_filter:
                    haystack = " ".join(
                        str(item.get(k, "")) for k in ("h", "p", "a", "x", "v")
                    ).lower()
                    if query_filter not in haystack:
                        continue
                results.append(item)
                if len(results) >= target_limit:
                    _emit_metric("search_hit" if is_search else "recall_hit", host=m_host, home=home)
                    return results
        except OSError as exc:
            logger.debug("recall_events skipped %s: %s", file_path, exc)

    if is_search:
        _emit_metric("search_hit" if results else "search_miss", host=m_host, home=home)
    else:
        _emit_metric("recall_hit" if results else "recall_miss", host=m_host, home=home)
    return results


def search_events(
    query: str,
    *,
    limit: int = 20,
    project: Optional[str] = None,
    host: Optional[str] = None,
    vault: Optional[str] = None,
    caller_host: Optional[str] = None,
    days: int = 30,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> list[dict[str, Any]]:
    """Search recorded events by case-insensitive substring across memory fields."""
    return recall_events(
        limit=limit,
        project=project,
        host=host,
        query=query,
        vault=vault,
        caller_host=caller_host,
        days=days,
        home=home,
        log_dir=log_dir,
    )


def event_fingerprint(event: dict[str, Any]) -> str:
    """Return a deterministic 12-char SHA-256 fingerprint for idempotent dedup."""
    canonical = "|".join(
        str(event.get(k, "")) for k in ("t", "h", "p", "a", "x", "s", "v")
    )
    return _hashlib.sha256(canonical.encode("utf-8")).hexdigest()[:12]


def pinned_path(home: Optional[Path] = None) -> Path:
    """Return path to ``~/.sifony/pinned.jsonl`` for durable high-signal notes."""
    return default_install_dir(home) / "pinned.jsonl"


def pin_memory(
    text: str,
    *,
    project: Optional[str] = None,
    vault: Optional[str] = None,
    tags: Optional[list[str]] = None,
    home: Optional[Path] = None,
) -> dict[str, Any]:
    """Save a durable, high-signal decision/fact into ``pinned.jsonl``."""
    cleaned = redact_secrets(" ".join(str(text).split()))
    if not cleaned:
        _emit_metric("pin_err", error="invalid_input", home=home)
        raise ValueError("Pinned memory text cannot be empty")
    proj = (project or Path.cwd().name or "default").strip()[:64]
    norm_vault = normalize_vault(vault)
    ts = int(time.time())
    norm_tags = [t.strip().lower()[:24] for t in (tags or []) if t.strip()][:8]
    raw_id = _hashlib.sha256(f"{ts}|{proj}|{norm_vault}|{cleaned}".encode("utf-8")).hexdigest()[:8]
    entry: dict[str, Any] = {
        "id": raw_id,
        "t": ts,
        "p": proj,
        "x": cleaned[:512],
    }
    if norm_vault != DEFAULT_VAULT:
        entry["v"] = norm_vault
    if norm_tags:
        entry["g"] = norm_tags
    _append_lines_locked(pinned_path(home), [json.dumps(entry, separators=(",", ":"), ensure_ascii=False)])
    _emit_metric("pin_ok", home=home)
    return entry


def list_pinned(
    *,
    project: Optional[str] = None,
    vault: Optional[str] = None,
    limit: int = 50,
    home: Optional[Path] = None,
    caller_host: Optional[str] = None,
) -> list[dict[str, Any]]:
    """Return pinned memories ordered newest-first."""
    p_file = pinned_path(home)
    if not p_file.is_file():
        return []
    proj_filter = project.strip().lower() if project else None
    vault_filter = normalize_vault(vault) if vault else None
    acl_cache: dict[str, bool] = {}
    items: list[dict[str, Any]] = []
    for line in _iter_lines_reverse(p_file):
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if not isinstance(ev, dict):
            continue
        ev_vault = str(ev.get("v") or DEFAULT_VAULT).lower()
        if caller_host:
            if ev_vault not in acl_cache:
                acl_cache[ev_vault] = can_access_vault(caller_host, ev_vault, "read", home=home)
            if not acl_cache[ev_vault]:
                continue
        if vault_filter and ev_vault != vault_filter:
            continue
        if proj_filter and proj_filter not in str(ev.get("p", "")).lower():
            continue
        items.append(ev)
        if len(items) >= max(1, int(limit)):
            break
    return items


def unpin_memory(pin_id: str, *, home: Optional[Path] = None) -> bool:
    """Remove a pinned memory by its short ID. Returns True if removed."""
    target_id = str(pin_id).strip().lower()
    p_file = pinned_path(home)
    if not target_id or not p_file.is_file():
        return False
    kept: list[str] = []
    removed = False
    with _write_lock:
        for raw in p_file.read_text(encoding="utf-8", errors="replace").splitlines():
            line = raw.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except ValueError:
                kept.append(line)
                continue
            if isinstance(ev, dict) and str(ev.get("id", "")).lower() == target_id:
                removed = True
            else:
                kept.append(line)
        if removed:
            tmp = p_file.with_name(f".pinned.{os.getpid()}.tmp")
            tmp.write_text(("\n".join(kept) + "\n") if kept else "", encoding="utf-8")
            os.replace(tmp, p_file)
            _emit_metric("unpin_ok", home=home)
        else:
            _emit_metric("unpin_err", error="not_found", home=home)
    return removed


def profile_path(home: Optional[Path] = None) -> Path:
    return default_install_dir(home) / "profile.jsonl"


def set_profile(
    key: str,
    value: str,
    *,
    project: Optional[str] = None,
    home: Optional[Path] = None,
) -> dict[str, Any]:
    """Append a redacted key/value preference or fact to profile.jsonl."""
    k = str(key).strip().lower()
    if not k or len(k) > 48:
        _emit_metric("profile_err", error="invalid_input", home=home)
        raise ValueError("Profile key must be 1-48 characters")
    v = redact_secrets(" ".join(str(value).split()))
    if not v:
        _emit_metric("profile_err", error="invalid_input", home=home)
        raise ValueError("Profile value cannot be empty")
    entry: dict[str, Any] = {"k": k, "v": v[:240], "t": int(time.time())}
    if isinstance(project, str) and project.strip():
        entry["p"] = project.strip()
    p_file = profile_path(home)
    with _write_lock:
        p_file.parent.mkdir(parents=True, exist_ok=True)
        with p_file.open("a", encoding="utf-8") as fh:
            fh.write(json.dumps(entry, separators=(",", ":")) + "\n")
    _emit_metric("profile_ok", home=home)
    return entry


def compact_logs(
    *,
    keep_days: int = 30,
    dry_run: bool = False,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> dict[str, Any]:
    """Archive daily YYYY-MM-DD.jsonl logs older than keep_days into monthly .jsonl.gz files."""
    resolved = resolve_log_dir(home=home, log_dir=log_dir)
    summary: dict[str, Any] = {
        "dry_run": bool(dry_run),
        "archived_files": 0,
        "archived_events": 0,
        "archive_months": [],
    }
    if not resolved.is_dir():
        return summary
    cutoff_date = (_dt.datetime.now() - _dt.timedelta(days=max(0, int(keep_days)))).strftime("%Y-%m-%d")
    by_month: dict[str, list[Path]] = {}
    for path in sorted(resolved.glob("*.jsonl")):
        stem = path.stem
        if len(stem) != 10 or not re.match(r"^\d{4}-\d{2}-\d{2}$", stem):
            continue
        if stem >= cutoff_date:
            continue
        by_month.setdefault(stem[:7], []).append(path)

    arch_root = default_install_dir(home) / "archive"
    for month in sorted(by_month):
        files = by_month[month]
        summary["archive_months"].append(month)
        summary["archived_files"] += len(files)
        month_lines: list[str] = []
        seen: set[str] = set()
        arch_path = arch_root / f"{month}.jsonl.gz"

        if not dry_run and arch_path.is_file():
            import io as _io
            max_arch = 64 * 1024 * 1024
            raw_bytes = arch_path.read_bytes()
            with _gzip.GzipFile(fileobj=_io.BytesIO(raw_bytes)) as gz:
                decomp = gz.read(max_arch + 1)
            if len(decomp) > max_arch:
                raise ValueError(f"existing archive exceeds {max_arch} bytes")
            raw_existing = decomp.decode("utf-8", errors="replace")
            for raw in raw_existing.splitlines():
                line = raw.strip()
                if not line:
                    continue
                try:
                    ev = json.loads(line)
                except ValueError:
                    continue
                if isinstance(ev, dict):
                    seen.add(event_fingerprint(ev))
                month_lines.append(line)

        for file in files:
            for raw in file.read_text(encoding="utf-8", errors="replace").splitlines():
                line = raw.strip()
                if not line:
                    continue
                try:
                    ev = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(ev, dict):
                    continue
                fp = event_fingerprint(ev)
                if fp in seen:
                    continue
                seen.add(fp)
                summary["archived_events"] += 1
                month_lines.append(line)

        if not dry_run and month_lines:
            arch_root.mkdir(parents=True, exist_ok=True)
            max_arch = 64 * 1024 * 1024
            payload = ("\n".join(month_lines) + "\n").encode("utf-8")
            if len(payload) > max_arch:
                raise ValueError(f"compacted archive exceeds {max_arch} bytes")
            tmp = arch_path.with_name(f".{month}.{os.getpid()}.tmp")
            tmp.write_bytes(_gzip.compress(payload, compresslevel=9))
            os.replace(tmp, arch_path)
            for file in files:
                file.unlink()
    return summary


def list_profile(project: Optional[str] = None, *, home: Optional[Path] = None) -> list[dict[str, Any]]:
    """Collapse append-only profile.jsonl into the latest entry per (key, project)."""
    p_file = profile_path(home)
    if not p_file.is_file():
        return []
    proj_f = project.strip().lower() if isinstance(project, str) and project.strip() else None
    latest: dict[tuple[str, str], dict[str, Any]] = {}
    for raw in p_file.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line:
            continue
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        if not isinstance(entry, dict) or "k" not in entry:
            continue
        ep = str(entry.get("p") or "")
        if proj_f and ep and ep.lower() != proj_f:
            continue
        latest[(str(entry["k"]), ep)] = entry
    return [latest[k] for k in sorted(latest)]


def render_profile_md(
    project: Optional[str] = None,
    *,
    home: Optional[Path] = None,
    caller_host: Optional[str] = None,
) -> str:
    """Render profile.jsonl and top pinned decisions into a compact Markdown context card."""
    entries = list_profile(project=project, home=home)
    pins = list_pinned(project=project, limit=10, home=home, caller_host=caller_host)
    lines = ["# Sifony Profile", ""]
    for e in entries:
        ep = e.get("p")
        scope = f" ({ep})" if ep else ""
        lines.append(f"- **{e.get('k', '')}**{scope}: {e.get('v', '')}")
    if pins:
        if entries:
            lines.append("")
        lines.append("## Pinned Decisions")
        for p in pins:
            lines.append(f"- [{p.get('p', '')}] {p.get('x', '')}")
    lines.append("")
    return "\n".join(lines)


def export_events(
    fmt: str = "json",
    *,
    project: Optional[str] = None,
    host: Optional[str] = None,
    vault: Optional[str] = None,
    since: Optional[str] = None,
    days: int = 3650,
    limit: int = 100000,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> str | bytes:
    """Export matching events to portable JSON, JSONL, gzipped JSONL, or Markdown."""
    norm_fmt = fmt.strip().lower()
    if norm_fmt not in {"json", "jsonl", "gz", "md", "markdown"}:
        _emit_metric("export_err", error="invalid_input", home=home)
        raise ValueError(f"Invalid export format '{fmt}'; expected 'json', 'jsonl', 'gz', or 'md'")
    since_date = validate_date_str(since) if since else None
    since_ts = int(_dt.datetime.fromisoformat(since_date).timestamp()) if since_date else None

    events = list(reversed(recall_events(
        limit=limit,
        project=project,
        host=host,
        vault=vault,
        days=days,
        home=home,
        log_dir=log_dir,
    )))
    if since_ts is not None:
        events = [ev for ev in events if int(ev.get("t", 0)) >= since_ts]

    if norm_fmt == "json":
        _emit_metric("export_ok", home=home)
        return json.dumps(events, indent=2, ensure_ascii=False) + "\n"
    if norm_fmt == "jsonl":
        _emit_metric("export_ok", home=home)
        return "".join(json.dumps(ev, separators=(",", ":"), ensure_ascii=False) + "\n" for ev in events)
    if norm_fmt == "gz":
        raw_jsonl = "".join(json.dumps(ev, separators=(",", ":"), ensure_ascii=False) + "\n" for ev in events)
        _emit_metric("export_ok", home=home)
        return _gzip.compress(raw_jsonl.encode("utf-8"), compresslevel=9)

    lines = ["# Sifony Memory Export", ""]
    current_date = ""
    for ev in events:
        ts = int(ev.get("t", 0))
        d_str = _date_for_ts(ts)
        t_str = _time_for_ts(ts)
        if d_str != current_date:
            current_date = d_str
            lines.append(f"## {d_str}")
        v_tag = f":{ev['v']}" if ev.get("v") else ""
        err_tag = " [err]" if ev.get("s") == "err" else ""
        target = ev.get("x") or ""
        detail = f": `{target}`" if target else ""
        lines.append(f"- {t_str} [{ev.get('h')}/{ev.get('p')}{v_tag}] **{ev.get('a')}**{detail}{err_tag}")
    _emit_metric("export_ok", home=home)
    return "\n".join(lines) + "\n"


def _load_existing_fingerprints(log_dir: Path) -> set[str]:
    """Collect fingerprints of existing events in ``log_dir`` for deduped imports."""
    seen: set[str] = set()
    if not log_dir.is_dir():
        return seen
    for f_path in log_dir.glob("*.jsonl"):
        if not f_path.is_file():
            continue
        try:
            with open(f_path, "r", encoding="utf-8", errors="replace") as fh:
                for raw in fh:
                    line = raw.strip()
                    if not line:
                        continue
                    try:
                        ev = json.loads(line)
                    except ValueError:
                        continue
                    if isinstance(ev, dict):
                        seen.add(event_fingerprint(ev))
        except OSError:
            continue
    return seen


def import_events(
    src_path: Path,
    *,
    vault: Optional[str] = None,
    dedup: bool = True,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> dict[str, int]:
    """Import events from JSON, JSONL, or ``.gz`` bundle with secret redaction & dedup.

    @return: Summary dict ``{"imported": N, "skipped": M}``.
    """
    resolved_log_dir = resolve_log_dir(home, log_dir)
    src = Path(src_path)
    MAX_IMPORT_BYTES = 64 * 1024 * 1024
    try:
        if src.stat().st_size > MAX_IMPORT_BYTES:
            _emit_metric("import_err", error="too_large", home=home)
            raise ValueError(f"import file exceeds {MAX_IMPORT_BYTES} bytes")
        raw_bytes = src.read_bytes()
    except OSError:
        _emit_metric("import_err", error="io_error", home=home)
        raise
    if src.suffix.lower() == ".gz" or raw_bytes[:2] == b"\x1f\x8b":
        import io as _io
        with _gzip.GzipFile(fileobj=_io.BytesIO(raw_bytes)) as gz:
            decompressed = gz.read(MAX_IMPORT_BYTES + 1)
        if len(decompressed) > MAX_IMPORT_BYTES:
            _emit_metric("import_err", error="too_large", home=home)
            raise ValueError(f"decompressed import exceeds {MAX_IMPORT_BYTES} bytes")
        raw_text = decompressed.decode("utf-8", errors="replace")
    else:
        raw_text = raw_bytes.decode("utf-8", errors="replace")
    stripped = raw_text.strip()
    if not stripped:
        return {"imported": 0, "skipped": 0}

    records: list[Any]
    if stripped.startswith("["):
        parsed = json.loads(stripped)
        records = parsed if isinstance(parsed, list) else []
    else:
        records = []
        for line in stripped.splitlines():
            line = line.strip()
            if not line:
                continue
            try:
                records.append(json.loads(line))
            except ValueError:
                continue

    seen = _load_existing_fingerprints(resolved_log_dir) if dedup else set()
    imported = 0
    skipped = 0
    for item in records:
        if not isinstance(item, dict):
            continue
        event = build_event(
            host=str(item.get("h") or "import"),
            tool_name=str(item.get("a") or "note"),
            args=item.get("x", ""),
            status=str(item.get("s") or "ok"),
            project=str(item.get("p") or "default"),
            vault=vault or item.get("v"),
            timestamp=int(item["t"]) if isinstance(item.get("t"), (int, float)) else None,
        )
        if event.get("x") and is_ignored_target(str(event["x"]), home=home):
            skipped += 1
            continue
        fp = event_fingerprint(event)
        if dedup and fp in seen:
            skipped += 1
            continue
        if append_jsonl(event, resolved_log_dir):
            seen.add(fp)
            imported += 1
    _emit_metric("import_ok", home=home)
    return {"imported": imported, "skipped": skipped}


def delete_events(
    *,
    before: Optional[str] = None,
    project: Optional[str] = None,
    host: Optional[str] = None,
    vault: Optional[str] = None,
    contains: Optional[str] = None,
    dry_run: bool = False,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
) -> int:
    """Delete events matching all supplied filters across daily JSONL logs.

    At least one filter is required to avoid accidental full-history wipes.
    """
    if not any((before, project, host, vault, contains)):
        raise ValueError("Provide at least one filter (before, project, host, vault, or contains)")

    before_date = validate_date_str(before) if before else None
    proj_filter = project.strip().lower() if project else None
    host_filter = host.strip().lower() if host else None
    vault_filter = normalize_vault(vault) if vault else None
    text_filter = contains.strip().lower() if contains else None

    resolved_log_dir = resolve_log_dir(home, log_dir)
    if not resolved_log_dir.is_dir():
        return 0

    removed = 0
    for file_path in sorted(resolved_log_dir.glob("*.jsonl")):
        if not file_path.is_file():
            continue
        file_date = file_path.stem
        if before_date and not _DATE_STR_RE.match(file_date):
            continue
        if before_date and file_date >= before_date and not any((proj_filter, host_filter, vault_filter, text_filter)):
            continue

        lines_out: list[str] = []
        file_removed = 0
        with open(file_path, "r", encoding="utf-8", errors="replace") as fh:
            for raw in fh:
                line = raw.strip()
                if not line:
                    continue
                try:
                    item = json.loads(line)
                except ValueError:
                    lines_out.append(line)
                    continue
                if not isinstance(item, dict):
                    lines_out.append(line)
                    continue

                match = True
                if before_date and file_date >= before_date:
                    match = False
                if match and host_filter and str(item.get("h", "")).lower() != host_filter:
                    match = False
                if match and proj_filter and proj_filter not in str(item.get("p", "")).lower():
                    match = False
                if match and vault_filter and str(item.get("v") or DEFAULT_VAULT).lower() != vault_filter:
                    match = False
                if match and text_filter and text_filter not in str(item.get("x", "")).lower():
                    match = False

                if match:
                    file_removed += 1
                else:
                    lines_out.append(line)

        removed += file_removed
        if file_removed and not dry_run:
            with _write_lock:
                if lines_out:
                    tmp = file_path.with_name(f".{file_path.name}.{os.getpid()}.tmp")
                    tmp.write_text("\n".join(lines_out) + "\n", encoding="utf-8")
                    os.replace(tmp, file_path)
                else:
                    file_path.unlink(missing_ok=True)

    return removed


# Tool/action names treated as explicit pending/todo items in daily digests.
_PENDING_ACTIONS: frozenset[str] = frozenset({"todo", "pending", "blocker"})


def _bucket_items(
    counts: dict[tuple[str, str, str], int],
    limit: int = 50,
) -> list[dict[str, Any]]:
    """Convert ``(project, action, target) -> count`` into bounded summary items."""
    items: list[dict[str, Any]] = []
    for (project, action, target), count in list(counts.items())[:limit]:
        items.append({
            "project": project,
            "action": action,
            "target": target,
            "count": count,
        })
    return items


def build_digest(
    date_str: Optional[str] = None,
    *,
    home: Optional[Path] = None,
    log_dir: Optional[Path] = None,
    caller_host: Optional[str] = None,
) -> dict[str, Any]:
    """Stream a single day's ``.jsonl`` log into a zero-token structured digest.

    Groups deduplicated events into ``completed``, ``pending``, and
    ``error_items`` buckets while preserving summary counters.

    @param date_str: Target date ``YYYY-MM-DD`` (defaults to today's local date).
    @param home: Optional home directory override.
    @param log_dir: Optional explicit log directory override.
    @return: Aggregated counts and deduplicated Completed/Pending/Errors items.
    """
    target_date = validate_date_str(date_str) if date_str else _dt.date.today().strftime("%Y-%m-%d")
    resolved_log_dir = resolve_log_dir(home, log_dir)
    log_file = resolved_log_dir / f"{target_date}.jsonl"
    acl_cache: dict[str, bool] = {}

    by_host: dict[str, int] = {}
    by_project: dict[str, int] = {}
    by_action: dict[str, int] = {}
    targets: list[str] = []
    seen_targets: set[str] = set()
    completed_counts: dict[tuple[str, str, str], int] = {}
    pending_counts: dict[tuple[str, str, str], int] = {}
    error_counts: dict[tuple[str, str, str], int] = {}
    total = 0
    errors = 0

    if log_file.is_file():
        with open(log_file, "r", encoding="utf-8", errors="replace") as fh:
            for raw in fh:
                line = raw.strip()
                if not line:
                    continue
                try:
                    ev = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(ev, dict):
                    continue
                if caller_host:
                    ev_vault = str(ev.get("v") or DEFAULT_VAULT).lower()
                    if ev_vault not in acl_cache:
                        acl_cache[ev_vault] = can_access_vault(caller_host, ev_vault, "read", home=home)
                    if not acl_cache[ev_vault]:
                        continue
                total += 1
                h = str(ev.get("h", "unknown"))
                p = str(ev.get("p", "default"))
                a = str(ev.get("a", "unknown"))
                tgt = str(ev.get("x") or "")
                by_host[h] = by_host.get(h, 0) + 1
                by_project[p] = by_project.get(p, 0) + 1
                by_action[a] = by_action.get(a, 0) + 1
                if tgt and tgt not in seen_targets and len(targets) < 50:
                    seen_targets.add(tgt)
                    targets.append(tgt)

                bucket_key = (p, a, tgt or a)
                if ev.get("s") == "err":
                    errors += 1
                    error_counts[bucket_key] = error_counts.get(bucket_key, 0) + 1
                elif a.lower() in _PENDING_ACTIONS:
                    pending_counts[bucket_key] = pending_counts.get(bucket_key, 0) + 1
                else:
                    completed_counts[bucket_key] = completed_counts.get(bucket_key, 0) + 1

    comp_items = _bucket_items(completed_counts)
    pend_items = _bucket_items(pending_counts)
    err_items = _bucket_items(error_counts)
    _emit_metric("digest_ok", home=home)
    comp_sum = sum(i["count"] for i in comp_items)
    pend_sum = sum(i["count"] for i in pend_items)
    err_sum = sum(i["count"] for i in err_items)
    if comp_sum:
        _emit_metric("digest_completed", count=comp_sum, home=home)
    if pend_sum:
        _emit_metric("digest_pending", count=pend_sum, home=home)
    if err_sum:
        _emit_metric("digest_error_items", count=err_sum, home=home)
    return {
        "date": target_date,
        "log_file": str(log_file),
        "total_events": total,
        "errors": errors,
        "by_host": by_host,
        "by_project": by_project,
        "by_action": by_action,
        "targets": targets,
        "completed": comp_items,
        "pending": pend_items,
        "error_items": err_items,
    }


def format_digest(summary: dict[str, Any]) -> str:
    """Format a digest dictionary as a zero-LLM daily work & pending summary.

    @param summary: Dictionary returned by ``build_digest``.
    @return: Multi-line human-readable summary string.
    """
    lines: list[str] = [
        f"Sifony Digest — {summary['date']} ({summary['total_events']} events, {summary['errors']} errors)"
    ]
    if summary.get("by_host"):
        lines.append("By host: " + ", ".join(f"{k}={v}" for k, v in sorted(summary["by_host"].items())))
    if summary.get("by_project"):
        lines.append("By project: " + ", ".join(f"{k}={v}" for k, v in sorted(summary["by_project"].items())))

    for heading, key, limit in (
        ("Completed / Actions:", "completed", 20),
        ("Pending:", "pending", 20),
        ("Errors:", "error_items", 20),
    ):
        items = summary.get(key) or []
        if items:
            lines.append(heading)
            for item in items[:limit]:
                suffix = f" ({item['count']}x)" if item.get("count", 1) > 1 else ""
                lines.append(f"  - [{item['project']}] {item['action']}: {item['target']}{suffix}")
    return "\n".join(lines)
