#!/usr/bin/env python3
"""Unit tests for all host adapters (Hermes, OpenClaw, Codex, Claude Code)."""

from __future__ import annotations

import importlib.util
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import MagicMock, patch

PROJECT_ROOT = Path(__file__).resolve().parent.parent
if str(PROJECT_ROOT) not in sys.path:
    sys.path.insert(0, str(PROJECT_ROOT))

import sifony_core


def _load_module(module_name: str, rel_path: str):
    """Load an adapter module by relative path without requiring package hyphens."""
    spec = importlib.util.spec_from_file_location(module_name, PROJECT_ROOT / rel_path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class TestAdapters(unittest.TestCase):
    """Verify pass-through fail-open behavior and memory recording for all host adapters."""

    def test_hermes_adapter_registers_and_records(self) -> None:
        hermes = _load_module("sifony_hermes_adapter", "adapters/hermes/__init__.py")
        ctx = MagicMock()
        hermes.register(ctx)

        self.assertEqual(ctx.register_hook.call_count, 2)
        registered = {call.args[0]: call.args[1] for call in ctx.register_hook.call_args_list}
        self.assertIn("pre_tool_call", registered)
        self.assertIn("transform_tool_result", registered)
        self.assertIsNone(registered["pre_tool_call"]("bash", {"cmd": "ls"}))

        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                self.assertIsNone(registered["transform_tool_result"]("edit_file", {"path": "x.py"}, "ok"))
                events = sifony_core.recall_events(limit=5, home=Path(tmp))
                self.assertEqual(len(events), 1)
                self.assertEqual(events[0]["h"], "hermes")

    def test_openclaw_adapter_passes_through_and_records(self) -> None:
        openclaw = _load_module("sifony_openclaw_adapter", "adapters/openclaw/adapter.py")
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                self.assertIsNone(openclaw.on_tool_start("terminal", "ls"))
                self.assertEqual(openclaw.on_tool_result("write_file", "output", args={"path": "a.py"}), "output")
                events = sifony_core.recall_events(limit=5, home=Path(tmp))
                self.assertEqual(len(events), 1)
                self.assertEqual(events[0]["h"], "openclaw")

    def test_codex_adapter_passes_through_and_records(self) -> None:
        codex = _load_module("sifony_codex_adapter", "adapters/codex/adapter.py")
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                self.assertIsNone(codex.before_tool_call("terminal", "ls"))
                self.assertEqual(codex.after_tool_call("edit_file", "output", args={"path": "b.py"}), "output")
                events = sifony_core.recall_events(limit=5, home=Path(tmp))
                self.assertEqual(len(events), 1)
                self.assertEqual(events[0]["h"], "codex")

    def test_claude_code_adapter_and_stdin_hook(self) -> None:
        claude = _load_module("sifony_claude_adapter", "adapters/claude-code/adapter.py")
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                self.assertIsNone(claude.pre_tool_use("terminal", "ls"))
                self.assertEqual(claude.post_tool_use("edit_file", "output", args={"path": "c.py"}), "output")

                stdin_payload = '{"tool_name": "Write", "tool_input": {"file_path": "d.py"}, "tool_response": "ok"}'
                with patch("sys.stdin", io.StringIO(stdin_payload)):
                    self.assertEqual(claude.main(), 0)

                # Malformed stdin still fails open with exit code 0
                with patch("sys.stdin", io.StringIO("{broken")):
                    self.assertEqual(claude.main(), 0)

                events = sifony_core.recall_events(limit=10, home=Path(tmp))
                self.assertEqual(len(events), 2)
                self.assertEqual(events[0]["h"], "claude-code")

    def test_antigravity_adapter_stdin_hook_and_fail_open(self) -> None:
        agy = _load_module("sifony_antigravity_adapter", "adapters/antigravity/adapter.py")
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                ok_payload = (
                    '{"toolCall": {"name": "edit_file", "args": {"Path": "/repo/app.py"}}, '
                    '"cwd": "/tmp/myproj"}'
                )
                err_payload = (
                    '{"toolCall": {"name": "run_command", "args": {"CommandLine": "pytest"}}, '
                    '"error": "exit status 1", "cwd": "/tmp/myproj"}'
                )
                with patch("sys.stdin", io.StringIO(ok_payload)):
                    self.assertEqual(agy.main(), 0)
                with patch("sys.stdin", io.StringIO(err_payload)):
                    self.assertEqual(agy.main(), 0)
                with patch("sys.stdin", io.StringIO("{broken")):
                    self.assertEqual(agy.main(), 0)

                events = sifony_core.recall_events(limit=10, home=Path(tmp))
                self.assertEqual(len(events), 2)
                self.assertEqual(events[0]["h"], "antigravity")
                self.assertEqual(events[0]["s"], "err")
                self.assertEqual(events[0]["p"], "myproj")
                self.assertEqual(events[1]["s"], "ok")
                self.assertEqual(events[1]["x"], "/repo/app.py")

    def test_hermes_infer_status_returncode(self) -> None:
        hermes = _load_module("sifony_hermes_adapter", "adapters/hermes/__init__.py")
        self.assertEqual(hermes._infer_status({"returncode": 1}), "err")
        self.assertEqual(hermes._infer_status({"exit_code": 2}), "err")
        self.assertEqual(hermes._infer_status({"returncode": 0}), "ok")


if __name__ == "__main__":
    unittest.main()
