"""sifony plugin - Manages context for your agents (Hermes Agent).

Registers ``pre_tool_call`` and ``transform_tool_result`` hooks.
Captures compact work events with zero token cost and fails open.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path
from typing import Any, Optional

# Ensure sibling sifony_core.py is importable when loaded as a Hermes plugin.
_PLUGIN_DIR = str(Path(__file__).resolve().parent)
if _PLUGIN_DIR not in sys.path:
    sys.path.insert(0, _PLUGIN_DIR)

_RUST_BIN = Path.home() / ".local" / "bin" / "sifony"

try:
    import sifony_core  # type: ignore[import-not-found]
except Exception:  # pragma: no cover - fail-open if core missing
    sifony_core = None  # type: ignore[assignment]

# Hook names registered with the Hermes plugin context.
REGISTERED_HOOKS: tuple[str, str] = ("pre_tool_call", "transform_tool_result")


def _infer_status(result: Any) -> str:
    """Infer ok/err status from a tool result payload."""
    if sifony_core is not None and hasattr(sifony_core, "infer_status"):
        return sifony_core.infer_status(result)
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
    if tool_name:
        try:
            status = _infer_status(result)
            project = Path(os.getcwd()).name or None
            # Prefer Rust binary when HOME matches real home; otherwise fall back to Python core.
            if _RUST_BIN.is_file() and os.access(_RUST_BIN, os.X_OK) and os.environ.get("HOME", str(Path.home())) == str(_RUST_BIN.parent.parent.parent):
                import json as _json
                args_str = args if isinstance(args, str) else _json.dumps(args or "", separators=(",", ":"), default=str)
                if sifony_core is not None:
                    args_str = sifony_core.redact_secrets(args_str)
                cmd = [str(_RUST_BIN), "record", "--host", "hermes", "--tool", tool_name, f"--args={args_str}", "--status", status]
                if project:
                    cmd.extend(["--project", project])
                subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=3, check=False)
                return None
            if sifony_core is not None:
                sifony_core.record_event(
                    host="hermes",
                    tool_name=tool_name,
                    args=args,
                    status=status,
                    project=project,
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
