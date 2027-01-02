"""sifony adapter for Codex CLI — zero-token memory capture around tool execution."""

from __future__ import annotations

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
HOST_NAME: str = "codex"
VERSION: str = "0.2.5"  # x-release-please-version


def before_tool_call(tool_name: str, args: Any) -> Optional[dict[str, str]]:
    """Pre-tool hook before Codex CLI executes a tool.

    @param tool_name: Name of the tool being invoked.
    @param args: Tool arguments payload.
    @return: None to allow all tool calls (fail-open).
    """
    return None


def after_tool_call(tool_name: str, result: Any, args: Any = None) -> Any:
    """Record tool activity after Codex CLI executes a tool and return result unchanged.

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
