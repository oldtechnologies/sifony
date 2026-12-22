"""sifony adapter for Antigravity — zero-token memory capture for agent tool calls.

Invoked by Antigravity's ``PostToolUse`` lifecycle hook (``hooks.json``) reading
the hook JSON payload from stdin, or imported directly as a Python module.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, Optional

_ADAPTER_DIR = str(Path(__file__).resolve().parent)
if _ADAPTER_DIR not in sys.path:
    sys.path.insert(0, _ADAPTER_DIR)

try:
    import sifony_core  # type: ignore[import-not-found]
except Exception:  # pragma: no cover - fail-open if core missing
    sifony_core = None  # type: ignore[assignment]

# Canonical host identifier stored in sifony logs.
HOST_NAME: str = "antigravity"


def _project_from_cwd(cwd: Any) -> Optional[str]:
    """Derive a bounded project name from an optional working directory string.

    @param cwd: Working directory path from the hook payload.
    @return: Directory basename or None when unavailable.
    """
    if isinstance(cwd, str) and cwd.strip():
        name = Path(cwd.strip()).name
        return name or None
    return None


def parse_payload(payload: dict[str, Any]) -> tuple[str, Any, str, Optional[str]]:
    """Extract tool name, args, status, and project from a PostToolUse payload.

    Supports Antigravity's ``toolCall``/``error``/``cwd`` schema as well as
    ``tool_name``/``tool_input`` fallbacks.

    @param payload: Parsed JSON object from stdin.
    @return: Tuple of ``(tool_name, args, status, project)``.
    """
    tool_call = payload.get("toolCall")
    if isinstance(tool_call, dict):
        tool_name = str(tool_call.get("name") or "")
        args = tool_call.get("args")
    else:
        tool_name = str(payload.get("tool_name") or "")
        args = payload.get("tool_input") if "tool_input" in payload else payload.get("tool_response")

    status = "err" if payload.get("error") else "ok"
    project = _project_from_cwd(payload.get("cwd"))
    return tool_name, args, status, project


def post_tool_use(
    tool_name: str,
    args: Any = None,
    *,
    status: str = "ok",
    project: Optional[str] = None,
) -> None:
    """Record an Antigravity tool execution into sifony memory (fail-open).

    @param tool_name: Executed tool identifier (e.g. ``edit_file``, ``run_command``).
    @param args: Tool arguments dictionary or string.
    @param status: Execution status (``ok`` or ``err``).
    @param project: Optional project name override.
    """
    if sifony_core is not None and tool_name:
        try:
            sifony_core.record_event(
                host=HOST_NAME,
                tool_name=tool_name,
                args=args,
                status=status,
                project=project,
            )
        except Exception:
            pass


def main() -> int:
    """Handle Antigravity PostToolUse JSON payload from stdin (fail-open).

    @return: Always 0 so Antigravity tool execution is never blocked.
    """
    try:
        raw = sys.stdin.read().strip()
        if raw:
            payload = json.loads(raw)
            if isinstance(payload, dict):
                tool_name, args, status, project = parse_payload(payload)
                post_tool_use(tool_name, args, status=status, project=project)
    except Exception:
        pass
    try:
        # Antigravity PostToolUse parses stdout strictly as protojson.
        sys.stdout.write("{}\n")
        sys.stdout.flush()
    except Exception:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
