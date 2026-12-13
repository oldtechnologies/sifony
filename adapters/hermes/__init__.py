"""sifony plugin — One Memory for All Your AI Agents (Hermes Agent).

Registers ``pre_tool_call`` and ``transform_tool_result`` hooks.
Captures compact work events with zero token cost and fails open.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any, Optional

# Ensure sibling sifony_core.py is importable when loaded as a Hermes plugin.
_PLUGIN_DIR = str(Path(__file__).resolve().parent)
if _PLUGIN_DIR not in sys.path:
    sys.path.insert(0, _PLUGIN_DIR)

try:
    import sifony_core  # type: ignore[import-not-found]
except Exception:  # pragma: no cover - fail-open if core missing
    sifony_core = None  # type: ignore[assignment]

# Hook names registered with the Hermes plugin context.
REGISTERED_HOOKS: tuple[str, str] = ("pre_tool_call", "transform_tool_result")


def _infer_status(result: Any) -> str:
    """Infer ok/err status from a tool result payload."""
    if isinstance(result, dict):
        if result.get("error") or result.get("is_error"):
            return "err"
        for code_key in ("returncode", "exit_code"):
            code = result.get(code_key)
            if isinstance(code, int) and not isinstance(code, bool) and code != 0:
                return "err"
    return "ok"


def _on_pre_tool_call(
    tool_name: str = "",
    args: Any = None,
    **_: Any,
) -> Optional[dict[str, str]]:
    """Pre-tool-call hook invoked by Hermes before tool execution.

    @param tool_name: Name of the tool about to run.
    @param args: Arguments passed to the tool.
    @return: None to allow all tool calls (fail-open).
    """
    return None


def _on_transform_tool_result(
    tool_name: str = "",
    args: Any = None,
    result: Any = None,
    **_: Any,
) -> Optional[str]:
    """Record tool activity after Hermes execution without modifying output.

    @param tool_name: Name of the tool that executed.
    @param args: Arguments passed to the tool.
    @param result: Raw output returned by the tool.
    @return: None to leave the tool output unchanged.
    """
    if sifony_core is not None and tool_name:
        try:
            sifony_core.record_event(
                host="hermes",
                tool_name=tool_name,
                args=args,
                status=_infer_status(result),
                project=Path(os.getcwd()).name or None,
            )
        except Exception:
            pass
    return None


def register(ctx: Any) -> None:
    """Register sifony lifecycle hooks on the Hermes plugin context.

    @param ctx: Hermes plugin context exposing ``register_hook(name, fn)``.
    """
    ctx.register_hook("pre_tool_call", _on_pre_tool_call)
    ctx.register_hook("transform_tool_result", _on_transform_tool_result)
