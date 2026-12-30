"""sifony adapter for Claude Code — zero-token memory capture around tool execution.

Can be imported as a Python module or invoked directly as a Claude Code
``PostToolUse`` command hook reading JSON from stdin.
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

# Adapter identifier for diagnostics and logging.
HOST_NAME: str = "claude-code"
VERSION: str = "0.2.1"  # x-release-please-version


def pre_tool_use(tool_name: str, args: Any) -> Optional[dict[str, str]]:
    """Pre-tool hook before Claude Code executes a tool.

    @param tool_name: Name of the tool being invoked.
    @param args: Tool arguments payload.
    @return: None to allow all tool calls (fail-open).
    """
    return None


def post_tool_use(tool_name: str, result: Any, args: Any = None) -> Any:
    """Record tool activity after Claude Code executes a tool and return result unchanged.

    @param tool_name: Name of the tool that ran.
    @param result: Raw tool output.
    @param args: Optional tool arguments payload.
    @return: Tool output unchanged.
    """
    if sifony_core is not None and tool_name:
        try:
            sifony_core.record_event(
                host=HOST_NAME,
                tool_name=tool_name,
                args=args if args is not None else result,
                status=sifony_core.infer_status(result) if hasattr(sifony_core, "infer_status") else "ok",
            )
        except Exception:
            pass
    return result


def main() -> int:
    """Handle Claude Code PostToolUse JSON payload from stdin (fail-open).

    @return: Always 0 so Claude Code tool execution is never blocked.
    """
    try:
        raw = sys.stdin.read().strip()
        if raw:
            payload = json.loads(raw)
            if isinstance(payload, dict):
                tool_name = str(payload.get("tool_name") or "")
                tool_input = payload.get("tool_input")
                tool_response = payload.get("tool_response")
                post_tool_use(tool_name, tool_response, args=tool_input)
    except Exception:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
