#!/usr/bin/env python3
"""Unit tests for metrics storage, aggregation, instrumentation, CLI, and MCP."""

from __future__ import annotations

import io
import json
import os
import sys
import tempfile
import unittest
import uuid
from contextlib import redirect_stderr, redirect_stdout
from datetime import date, datetime, timedelta
from datetime import time as dt_time
from pathlib import Path
from unittest.mock import MagicMock, patch

PROJECT_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if PROJECT_ROOT not in sys.path:
    sys.path.insert(0, PROJECT_ROOT)

import sifony_cli
import sifony_core


def _today_ts() -> int:
    return int(datetime.combine(date.today(), dt_time(12, 0, 0)).timestamp())


def _date_str(day: date) -> str:
    return day.strftime("%Y-%m-%d")


def _seed_aggregation_home(home: Path) -> dict[str, str]:
    """Seed a deterministic metrics fixture across today and a 10-day-old date."""
    today = date.today()
    old = today - timedelta(days=10)
    today_str = _date_str(today)
    old_str = _date_str(old)
    today_ts = int(datetime.combine(today, dt_time(12, 0, 0)).timestamp())
    old_ts = int(datetime.combine(old, dt_time(12, 0, 0)).timestamp())

    def rec(name: str, count: int = 1, host: str = "", error: str = "", ts: int = today_ts) -> None:
        ok = sifony_core.record_metric(name, count=count, host=host, error=error, home=home, ts=ts)
        if not ok:
            raise AssertionError(f"record_metric failed for {name}")

    rec("record_ok", host="claude-code")
    rec("record_err", host="claude-code", error="permission_denied")
    rec("record_skip", host="claude-code")
    rec("hook_call", host="claude-code")
    rec("hook_call", host="hook-host")
    rec("recall_hit", host="codex")
    rec("recall_miss", host="codex")
    rec("search_hit", host="codex")
    rec("search_miss", host="codex")
    rec("pin_ok", host="hermes")
    rec("pin_err", host="hermes", error="invalid_input")
    rec("export_err", host="hermes", error="permission_denied")
    rec("digest_ok")
    rec("digest_completed", count=2)
    rec("digest_pending", count=1)
    rec("digest_error_items", count=1)
    # Old metrics outside the last 7 days.
    rec("record_ok", count=5, host="old-host", ts=old_ts)
    rec("record_err", count=1, host="old-host", error="old_error", ts=old_ts)
    return {"today": today_str, "old": old_str, "today_ts": str(today_ts), "old_ts": str(old_ts)}


class TestMetricsStorage(unittest.TestCase):
    """Storage paths, JSONL record fields, validation, and rolling window."""

    def test_paths_and_record_metric_fields_and_count_aggregation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            expected_dir = home / ".sifony" / "metrics"
            self.assertEqual(sifony_core.default_metrics_dir(home), expected_dir)
            ts = _today_ts()
            expected_name = datetime.fromtimestamp(ts).strftime("%Y-%m-%d") + ".jsonl"
            self.assertEqual(sifony_core.metrics_path(home=home, ts=ts), expected_dir / expected_name)

            self.assertTrue(sifony_core.record_metric(
                "probe_ok", count=2, host="probe-host", error="probe_err", home=home, ts=ts,
            ))
            metric_file = expected_dir / expected_name
            self.assertTrue(metric_file.is_file())
            lines = [ln for ln in metric_file.read_text(encoding="utf-8").splitlines() if ln.strip()]
            self.assertEqual(len(lines), 1)
            rec = json.loads(lines[0])
            self.assertEqual(rec["t"], ts)
            self.assertEqual(rec["m"], "probe_ok")
            self.assertEqual(rec["c"], 2)
            self.assertEqual(rec["h"], "probe-host")
            self.assertEqual(rec["e"], "probe_err")

            self.assertTrue(sifony_core.record_metric("probe_ok", count=3, home=home, ts=ts))
            self.assertEqual(len(metric_file.read_text(encoding="utf-8").splitlines()), 2)
            summary = sifony_core.metrics_summary(home=home)
            self.assertEqual(summary["counters"]["probe_ok"], 5)
            self.assertEqual(summary["total_metrics"], 5)

    def test_record_metric_rejects_invalid_and_unwritable_path(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            self.assertFalse(sifony_core.record_metric("", home=home))
            self.assertFalse(sifony_core.record_metric("   ", home=home))
            self.assertFalse(sifony_core.record_metric("valid_name", count=0, home=home))
            self.assertFalse(sifony_core.record_metric("valid_name", count=-1, home=home))

            # Metrics directory path blocked by a regular file -> fail-open False.
            (home / ".sifony").mkdir(parents=True, exist_ok=True)
            (home / ".sifony" / "metrics").write_text("blocking file", encoding="utf-8")
            self.assertFalse(sifony_core.record_metric("blocked_ok", home=home))

    def test_get_recent_metrics_newest_first_window(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            unique = uuid.uuid4().hex
            host = f"window-host-{unique}"
            names = [f"window_probe_{i}_{unique}" for i in range(3)]
            base_ts = _today_ts()
            with patch.dict(os.environ, {"HOME": str(home)}):
                for idx, name in enumerate(names):
                    self.assertTrue(sifony_core.record_metric(
                        name, count=1, host=host, home=home, ts=base_ts + idx,
                    ))
                recent = sifony_core.get_recent_metrics(limit=1000)
            matching = [r["m"] for r in recent if r.get("h") == host]
            self.assertEqual(matching, list(reversed(names)))
            self.assertEqual(recent[0]["m"], names[-1])
            limited = sifony_core.get_recent_metrics(limit=2)
            self.assertLessEqual(len(limited), 2)
            self.assertLessEqual(len(recent), 1000)


class TestMetricsInstrumentation(unittest.TestCase):
    """Core operations emit metrics and never fail when metrics recording fails."""

    def test_record_event_metrics_success_skip_and_denied(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            ev = sifony_core.record_event(
                "claude-code", "edit_file", {"path": "a.py"}, project="demo", home=home,
            )
            self.assertIsNotNone(ev)
            self.assertEqual(ev["x"], "a.py")

            # Read-only skip
            self.assertIsNone(
                sifony_core.record_event("hermes", "read_file", {"path": "b.py"}, home=home)
            )
            # Ignored .env skip
            self.assertIsNone(
                sifony_core.record_event("vscode", "save_file", {"path": ".env"}, project="demo", home=home)
            )
            # Vault denied -> record_err permission_denied
            sifony_core.save_vault_policy(
                {"personal": {"read": ["claude"], "write": ["claude"]}},
                home=home,
            )
            self.assertIsNone(sifony_core.record_event(
                "codex", "note", {"path": "secret.txt"}, vault="personal", home=home,
            ))
            # Status err event is still successfully recorded
            err_event = sifony_core.record_event(
                "codex", "bash", {"command": "pytest"}, status="err", project="demo", home=home,
            )
            self.assertIsNotNone(err_event)
            self.assertEqual(err_event["s"], "err")

            summary = sifony_core.metrics_summary(last_days=1, home=home)
            counters = summary["counters"]
            self.assertEqual(counters.get("hook_call"), 5)
            self.assertEqual(counters.get("record_ok"), 2)
            self.assertEqual(counters.get("record_skip"), 2)
            self.assertEqual(counters.get("record_err"), 1)
            self.assertEqual(summary["errors_by_type"].get("permission_denied"), 1)
            self.assertEqual(summary["host_usage"].get("claude-code"), 2)
            self.assertEqual(summary["host_usage"].get("codex"), 4)

    def test_record_event_write_failure_tracks_record_err(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / ".sifony").mkdir(parents=True, exist_ok=True)
            (home / ".sifony" / "logs").write_text("blocking file", encoding="utf-8")
            ev = sifony_core.record_event(
                "claude-code", "edit_file", {"path": "fail.py"}, project="demo", home=home,
            )
            self.assertIsNotNone(ev)
            counters = sifony_core.metrics_summary(last_days=1, home=home)["counters"]
            self.assertEqual(counters.get("hook_call"), 1)
            self.assertEqual(counters.get("record_err"), 1)
            self.assertEqual(counters.get("record_ok", 0), 0)

    def test_recall_and_search_hit_miss_metrics_are_separate(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            self.assertIsNotNone(sifony_core.record_event(
                "codex", "edit_file", {"path": "needle.py"}, project="demo", home=home,
            ))

            found = sifony_core.search_events("needle.py", home=home)
            self.assertEqual(len(found), 1)
            summary = sifony_core.metrics_summary(last_days=1, home=home)["counters"]
            self.assertEqual(summary.get("search_hit"), 1)
            self.assertEqual(summary.get("recall_hit", 0), 0)
            self.assertEqual(summary.get("recall_miss", 0), 0)

            self.assertEqual(sifony_core.search_events("absent_token_xyz", home=home), [])
            summary = sifony_core.metrics_summary(last_days=1, home=home)["counters"]
            self.assertEqual(summary.get("search_hit"), 1)
            self.assertEqual(summary.get("search_miss"), 1)
            self.assertEqual(summary.get("recall_hit", 0), 0)
            self.assertEqual(summary.get("recall_miss", 0), 0)

            self.assertEqual(len(sifony_core.recall_events(limit=5, home=home)), 1)
            summary = sifony_core.metrics_summary(last_days=1, home=home)["counters"]
            self.assertEqual(summary.get("recall_hit"), 1)
            self.assertEqual(summary.get("recall_miss", 0), 0)
            self.assertEqual(summary.get("search_hit"), 1)

        with tempfile.TemporaryDirectory() as empty_tmp:
            empty_home = Path(empty_tmp)
            self.assertEqual(sifony_core.recall_events(limit=5, home=empty_home), [])
            counters = sifony_core.metrics_summary(last_days=1, home=empty_home)["counters"]
            self.assertEqual(counters.get("recall_miss"), 1)
            self.assertEqual(counters.get("recall_hit", 0), 0)

    def test_pin_unpin_and_profile_metrics(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            pin = sifony_core.pin_memory("use rust", project="demo", home=home)
            self.assertIn("id", pin)
            with self.assertRaises(ValueError):
                sifony_core.pin_memory("   ", home=home)
            self.assertTrue(sifony_core.unpin_memory(pin["id"], home=home))
            self.assertFalse(sifony_core.unpin_memory(pin["id"], home=home))

            profile = sifony_core.set_profile("lang", "Python", project="demo", home=home)
            self.assertEqual(profile["k"], "lang")
            with self.assertRaises(ValueError):
                sifony_core.set_profile("", "value", home=home)

            summary = sifony_core.metrics_summary(last_days=1, home=home)
            counters = summary["counters"]
            self.assertEqual(counters.get("pin_ok"), 1)
            self.assertEqual(counters.get("pin_err"), 1)
            self.assertEqual(counters.get("unpin_ok"), 1)
            self.assertEqual(counters.get("unpin_err"), 1)
            self.assertEqual(counters.get("profile_ok"), 1)
            self.assertEqual(counters.get("profile_err"), 1)
            self.assertGreaterEqual(summary["errors_by_type"].get("invalid_input", 0), 1)

    def test_export_and_import_metrics(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            self.assertIsNotNone(sifony_core.record_event(
                "codex", "edit_file", {"path": "a.py"}, project="demo", home=home,
            ))
            exported = sifony_core.export_events(fmt="json", home=home)
            self.assertIsInstance(exported, str)
            self.assertEqual(len(json.loads(exported)), 1)
            with self.assertRaises(ValueError):
                sifony_core.export_events(fmt="bogus", home=home)

            src = home / "import_src.jsonl"
            src.write_text(
                json.dumps({
                    "t": _today_ts(), "h": "claude-code", "p": "demo",
                    "a": "note", "x": "imported.py", "s": "ok",
                }) + "\n",
                encoding="utf-8",
            )
            result = sifony_core.import_events(src, home=home)
            self.assertEqual(result["imported"], 1)
            with self.assertRaises(OSError):
                sifony_core.import_events(home / "missing.jsonl", home=home)

            counters = sifony_core.metrics_summary(last_days=1, home=home)["counters"]
            self.assertEqual(counters.get("export_ok"), 1)
            self.assertEqual(counters.get("export_err"), 1)
            self.assertEqual(counters.get("import_ok"), 1)
            self.assertEqual(counters.get("import_err"), 1)

    def test_build_digest_metrics_and_item_counts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            log_dir = home / ".sifony" / "logs"
            log_dir.mkdir(parents=True)
            day = "2026-12-13"
            (log_dir / f"{day}.jsonl").write_text(
                '{"t":1,"h":"antigravity","p":"sifony","a":"edit_file","x":"app.py","s":"ok"}\n'
                '{"t":2,"h":"antigravity","p":"sifony","a":"edit_file","x":"app.py","s":"ok"}\n'
                '{"t":3,"h":"antigravity","p":"sifony","a":"todo","x":"add release tag","s":"ok"}\n'
                '{"t":4,"h":"hermes","p":"sifony","a":"terminal","x":"pytest","s":"err"}\n',
                encoding="utf-8",
            )
            digest = sifony_core.build_digest(day, home=home)
            self.assertEqual(digest["completed"][0]["count"], 2)
            self.assertEqual(digest["pending"][0]["count"], 1)
            self.assertEqual(digest["error_items"][0]["count"], 1)

            summary = sifony_core.metrics_summary(last_days=1, home=home)
            counters = summary["counters"]
            self.assertEqual(counters.get("digest_ok"), 1)
            self.assertEqual(counters.get("digest_completed"), 2)
            self.assertEqual(counters.get("digest_pending"), 1)
            self.assertEqual(counters.get("digest_error_items"), 1)
            self.assertEqual(
                summary["digest"],
                {"completed": 2, "pending": 1, "errors": 1, "total": 4},
            )
            self.assertEqual(summary["operations"]["digest"]["ok"], 1)

    def test_fail_open_when_record_metric_raises(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            self.assertIsNotNone(sifony_core.record_event(
                "codex", "edit_file", {"path": "seed.py"}, project="demo", home=home,
            ))
            src = home / "import_ok.jsonl"
            src.write_text(
                json.dumps({
                    "t": _today_ts(), "h": "claude-code", "p": "demo",
                    "a": "note", "x": "imported_failopen.py", "s": "ok",
                }) + "\n",
                encoding="utf-8",
            )
            with patch.object(sifony_core, "record_metric", side_effect=RuntimeError("metrics down")):
                ev = sifony_core.record_event(
                    "claude-code", "write_file", {"path": "after.py"}, project="demo", home=home,
                )
                self.assertIsNotNone(ev)
                recalled = sifony_core.recall_events(limit=10, home=home)
                self.assertTrue(any(e.get("x") == "after.py" for e in recalled))
                searched = sifony_core.search_events("after.py", home=home)
                self.assertTrue(any(e.get("x") == "after.py" for e in searched))
                pin = sifony_core.pin_memory("fail open pin", project="demo", home=home)
                self.assertIn("id", pin)
                self.assertTrue(sifony_core.unpin_memory(pin["id"], home=home))
                profile = sifony_core.set_profile("lang", "Python", project="demo", home=home)
                self.assertEqual(profile["k"], "lang")
                exported = sifony_core.export_events(fmt="json", home=home)
                self.assertIsInstance(exported, str)
                imported = sifony_core.import_events(src, home=home)
                self.assertEqual(imported["imported"], 1)
                digest = sifony_core.build_digest(_date_str(date.today()), home=home)
                self.assertIn("completed", digest)


class TestMetricsAggregationAndFormat(unittest.TestCase):
    """Aggregation math, host/error breakdowns, time filters, and formatting."""

    def test_summary_aggregation_rates_hosts_errors_and_digest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            dates = _seed_aggregation_home(home)
            summary = sifony_core.metrics_summary(last_days=7, home=home)

            self.assertIsInstance(summary["generated_at"], int)
            self.assertEqual(summary["last_days"], 7)
            self.assertEqual(summary["since"], _date_str(date.today() - timedelta(days=6)))
            self.assertEqual(summary["until"], dates["today"])
            self.assertEqual(summary["range"]["last_days"], 7)
            self.assertEqual(summary["range"]["since"], summary["since"])
            self.assertEqual(summary["range"]["until"], summary["until"])
            self.assertIn("files", summary)
            self.assertEqual(summary["total_metrics"], 17)

            counters = summary["counters"]
            self.assertEqual(counters["record_ok"], 1)
            self.assertEqual(counters["record_err"], 1)
            self.assertEqual(counters["record_skip"], 1)
            self.assertEqual(counters["hook_call"], 2)
            self.assertEqual(counters["recall_hit"], 1)
            self.assertEqual(counters["recall_miss"], 1)
            self.assertEqual(counters["search_hit"], 1)
            self.assertEqual(counters["search_miss"], 1)
            self.assertEqual(counters["pin_ok"], 1)
            self.assertEqual(counters["pin_err"], 1)
            self.assertEqual(counters["export_err"], 1)
            self.assertEqual(counters["digest_ok"], 1)
            self.assertEqual(counters["digest_completed"], 2)
            self.assertEqual(counters["digest_pending"], 1)
            self.assertEqual(counters["digest_error_items"], 1)

            ops = summary["operations"]
            self.assertEqual(ops["record"]["ok"], 1)
            self.assertEqual(ops["record"]["err"], 1)
            self.assertEqual(ops["record"]["skip"], 1)
            self.assertEqual(ops["record"]["total"], 3)
            self.assertEqual(ops["record"]["success_rate"], 50.0)
            self.assertEqual(ops["record"]["failure_rate"], 50.0)

            self.assertEqual(ops["recall"]["hit"], 1)
            self.assertEqual(ops["recall"]["miss"], 1)
            self.assertEqual(ops["recall"]["total"], 2)
            self.assertEqual(ops["recall"]["hit_rate"], 50.0)
            self.assertEqual(ops["recall"]["miss_rate"], 50.0)
            self.assertEqual(ops["recall"]["success_rate"], 50.0)
            self.assertEqual(ops["recall"]["failure_rate"], 50.0)

            self.assertEqual(ops["search"]["hit"], 1)
            self.assertEqual(ops["search"]["miss"], 1)
            self.assertEqual(ops["search"]["total"], 2)
            self.assertEqual(ops["search"]["hit_rate"], 50.0)
            self.assertEqual(ops["search"]["miss_rate"], 50.0)

            self.assertEqual(ops["pin"]["ok"], 1)
            self.assertEqual(ops["pin"]["err"], 1)
            self.assertEqual(ops["pin"]["total"], 2)
            self.assertEqual(ops["pin"]["success_rate"], 50.0)
            self.assertEqual(ops["pin"]["failure_rate"], 50.0)

            self.assertEqual(ops["export"]["ok"], 0)
            self.assertEqual(ops["export"]["err"], 1)
            self.assertEqual(ops["export"]["total"], 1)
            self.assertEqual(ops["export"]["success_rate"], 0.0)
            self.assertEqual(ops["export"]["failure_rate"], 100.0)

            self.assertEqual(ops["digest"]["ok"], 1)
            self.assertEqual(ops["digest"]["err"], 0)
            self.assertEqual(ops["digest"]["total"], 1)
            self.assertEqual(ops["digest"]["success_rate"], 100.0)
            self.assertEqual(ops["digest"]["failure_rate"], 0.0)

            for empty_op in ("unpin", "profile", "import", "install", "uninstall", "clean"):
                self.assertEqual(ops[empty_op]["total"], 0)
                self.assertEqual(ops[empty_op]["success_rate"], 0.0)
                self.assertEqual(ops[empty_op]["failure_rate"], 0.0)
            self.assertEqual(ops["hook"]["calls"], 2)
            self.assertEqual(ops["hook"]["total"], 2)

            self.assertEqual(summary["overall_success_rate"], 50.0)
            self.assertEqual(summary["success_rate"], 50.0)
            self.assertEqual(summary["failure_rate"], 50.0)

            self.assertEqual(summary["host_usage"], {
                "claude-code": 4,
                "codex": 4,
                "hermes": 3,
                "hook-host": 1,
            })
            by_host = summary["by_host"]
            self.assertEqual(by_host["claude-code"]["total_metrics"], 4)
            self.assertEqual(by_host["claude-code"]["ok"], 1)
            self.assertEqual(by_host["claude-code"]["err"], 1)
            self.assertEqual(by_host["claude-code"]["success_rate"], 50.0)
            self.assertEqual(by_host["claude-code"]["failure_rate"], 50.0)
            self.assertEqual(by_host["hook-host"]["calls"], 1)
            self.assertEqual(by_host["hook-host"]["total_metrics"], 1)
            self.assertEqual(by_host["hook-host"]["ok"], 0)
            self.assertEqual(by_host["hook-host"]["err"], 0)
            self.assertEqual(by_host["hook-host"]["success_rate"], 0.0)
            self.assertEqual(by_host["codex"]["total_metrics"], 4)
            self.assertEqual(by_host["codex"]["ok"], 2)
            self.assertEqual(by_host["codex"]["err"], 2)
            self.assertEqual(by_host["codex"]["success_rate"], 50.0)
            self.assertEqual(by_host["hermes"]["total_metrics"], 3)
            self.assertEqual(by_host["hermes"]["ok"], 1)
            self.assertEqual(by_host["hermes"]["err"], 2)
            self.assertEqual(by_host["hermes"]["success_rate"], 33.33)
            self.assertEqual(by_host["hermes"]["failure_rate"], 66.67)

            self.assertEqual(summary["errors_by_type"], {
                "invalid_input": 1,
                "permission_denied": 2,
            })
            self.assertEqual(summary["top_errors"], [
                {"error": "permission_denied", "count": 2},
                {"error": "invalid_input", "count": 1},
            ])
            self.assertEqual(summary["digest"], {
                "completed": 2,
                "pending": 1,
                "errors": 1,
                "total": 4,
            })

            rendered = sifony_core.format_metrics(summary)
            self.assertIn("Sifony Metrics", rendered)
            self.assertIn("Operations", rendered)
            self.assertIn("Per-host usage", rendered)
            self.assertIn("Top errors", rendered)
            self.assertIn("Digest items", rendered)
            self.assertIn("claude-code", rendered)
            self.assertIn("permission_denied", rendered)
            self.assertIn("record", rendered)

    def test_overall_rates_with_one_ok_and_one_err(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            ts = _today_ts()
            sifony_core.record_metric("record_ok", host="claude-code", home=home, ts=ts)
            sifony_core.record_metric("record_err", host="claude-code", error="io_error", home=home, ts=ts)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["overall_success_rate"], 50.0)
            self.assertEqual(summary["success_rate"], 50.0)
            self.assertEqual(summary["failure_rate"], 50.0)
            self.assertEqual(summary["operations"]["record"]["success_rate"], 50.0)
            self.assertEqual(summary["by_host"]["claude-code"]["success_rate"], 50.0)

    def test_time_filters_and_invalid_dates(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            dates = _seed_aggregation_home(home)
            today_str = dates["today"]
            old_str = dates["old"]

            last7 = sifony_core.metrics_summary(last_days=7, home=home)
            self.assertNotIn("old-host", last7["host_usage"])
            self.assertEqual(last7["counters"]["record_ok"], 1)
            self.assertEqual(last7["files"], 1)

            old_only = sifony_core.metrics_summary(since=old_str, until=old_str, home=home)
            self.assertEqual(old_only["since"], old_str)
            self.assertEqual(old_only["until"], old_str)
            self.assertIsNone(old_only["last_days"])
            self.assertEqual(old_only["counters"]["record_ok"], 5)
            self.assertEqual(old_only["counters"]["record_err"], 1)
            self.assertEqual(old_only["host_usage"], {"old-host": 6})
            self.assertEqual(old_only["files"], 1)

            full = sifony_core.metrics_summary(since=old_str, until=today_str, home=home)
            self.assertEqual(full["counters"]["record_ok"], 6)
            self.assertEqual(full["host_usage"]["old-host"], 6)
            self.assertEqual(full["host_usage"]["claude-code"], 4)
            self.assertEqual(full["files"], 2)

            today_only = sifony_core.metrics_summary(since=today_str, until=today_str, home=home)
            self.assertEqual(today_only["counters"]["record_ok"], 1)
            self.assertNotIn("old-host", today_only["host_usage"])
            self.assertEqual(today_only["files"], 1)

            with self.assertRaises(ValueError):
                sifony_core.metrics_summary(since="2026-13-40", home=home)
            with self.assertRaises(ValueError):
                sifony_core.metrics_summary(until="not-a-date", home=home)
            with self.assertRaises(ValueError):
                sifony_core.metrics_summary(last_days=0, home=home)
            with self.assertRaises(ValueError):
                sifony_core.metrics_summary(last_days=-3, home=home)


class TestMetricsCliAndMcp(unittest.TestCase):
    """CLI metrics/stats, install/uninstall/clean outcomes, and MCP metrics tool."""

    def test_cli_metrics_and_stats_json_and_table(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}):
                rec_out = io.StringIO()
                with redirect_stdout(rec_out):
                    rc = sifony_cli.main([
                        "record", "--host", "claude-code", "--tool", "edit_file",
                        "--args", "a.py", "--project", "demo", "--json",
                    ])
                self.assertEqual(rc, 0)
                self.assertTrue(json.loads(rec_out.getvalue())["recorded"])

                metrics_out = io.StringIO()
                with redirect_stdout(metrics_out):
                    rc = sifony_cli.main(["metrics", "--json"])
                self.assertEqual(rc, 0)
                payload = json.loads(metrics_out.getvalue())
                self.assertGreaterEqual(payload["counters"]["record_ok"], 1)
                self.assertGreaterEqual(payload["counters"]["hook_call"], 1)
                self.assertIn("claude-code", payload["by_host"])
                self.assertIn("operations", payload)

                last_out = io.StringIO()
                with redirect_stdout(last_out):
                    rc = sifony_cli.main(["metrics", "--json", "--last", "7"])
                self.assertEqual(rc, 0)
                last_payload = json.loads(last_out.getvalue())
                self.assertEqual(last_payload["last_days"], 7)
                self.assertIsNotNone(last_payload["since"])
                self.assertIsNotNone(last_payload["until"])

                stats_out = io.StringIO()
                with redirect_stdout(stats_out):
                    rc = sifony_cli.main(["stats", "--json"])
                self.assertEqual(rc, 0)
                self.assertEqual(
                    json.loads(stats_out.getvalue())["total_metrics"],
                    payload["total_metrics"],
                )

                for argv in (["metrics"], ["stats", "--table"]):
                    table_out = io.StringIO()
                    with redirect_stdout(table_out):
                        rc = sifony_cli.main(argv)
                    self.assertEqual(rc, 0)
                    text = table_out.getvalue()
                    self.assertIn("Operations", text)
                    self.assertIn("Per-host usage", text)
                    self.assertIn("Digest items", text)
                    self.assertIn("claude-code", text)

    def test_cli_metrics_invalid_date_and_range(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}):
                for argv in (
                    ["metrics", "--since", "not-a-date"],
                    ["stats", "--until", "2026-99-99"],
                    ["metrics", "--last", "0"],
                ):
                    out = io.StringIO()
                    err = io.StringIO()
                    with redirect_stdout(out), redirect_stderr(err):
                        rc = sifony_cli.main(argv)
                    self.assertEqual(rc, 1, f"expected failure for {argv}")
                    self.assertIn("[sifony] ERROR", err.getvalue())

    def test_install_outcome_metrics(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}), \
                 patch("subprocess.run") as mock_run:
                mock_run.return_value = MagicMock(returncode=0)
                rc = sifony_cli.run_install(["hermes"])
            self.assertEqual(rc, 0)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["counters"].get("install_ok"), 1)

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}), \
                 patch("subprocess.run") as mock_run:
                mock_run.return_value = MagicMock(returncode=3)
                rc = sifony_cli.run_install(["hermes"])
            self.assertEqual(rc, 3)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["counters"].get("install_err"), 1)

    def test_uninstall_and_clean_outcome_metrics(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}), \
                 patch("shutil.which", return_value=None):
                rc = sifony_cli.run_uninstall(yes=True, home=home)
            self.assertEqual(rc, 0)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["counters"].get("uninstall_ok"), 1)

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}), \
                 patch("shutil.which", return_value=None):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["clean", "--yes"])
            self.assertEqual(rc, 0)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["counters"].get("clean_ok"), 1)

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            ext_dir = home / ".antigravity-ide" / "extensions" / "oldtechnologies.sifony-0.1.0-universal"
            ext_dir.mkdir(parents=True)
            with patch.dict(os.environ, {"HOME": str(home)}), \
                 patch("shutil.which", return_value=None), \
                 patch("sifony_cli.shutil.rmtree", side_effect=OSError("boom")):
                with self.assertRaises(OSError):
                    sifony_cli.run_uninstall(yes=True, home=home)
            summary = sifony_core.metrics_summary(last_days=1, home=home)
            self.assertEqual(summary["counters"].get("uninstall_err"), 1)

    def test_mcp_metrics_tool_and_alias(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with patch.dict(os.environ, {"HOME": str(home)}):
                self.assertTrue(sifony_core.record_metric("record_ok", host="claude-code"))
                names = [tool.get("name") for tool in sifony_cli._MCP_TOOLS]
                self.assertIn("metrics", names)

                list_resp = sifony_cli.handle_mcp_request({
                    "jsonrpc": "2.0", "id": 1, "method": "tools/list",
                })
                self.assertIsNotNone(list_resp)
                listed = [t.get("name") for t in list_resp["result"]["tools"]]
                self.assertIn("metrics", listed)

                call_resp = sifony_cli.handle_mcp_request({
                    "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": {"name": "metrics", "arguments": {"last_days": 7}},
                })
                self.assertIsNotNone(call_resp)
                result = call_resp["result"]
                self.assertFalse(result.get("isError", False))
                payload = json.loads(result["content"][0]["text"])
                self.assertEqual(payload["last_days"], 7)
                self.assertGreaterEqual(payload["counters"].get("record_ok", 0), 1)
                self.assertIn("operations", payload)

                alias_resp = sifony_cli.handle_mcp_request({
                    "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": {"name": "sifony_metrics", "arguments": {"last": 7}},
                })
                self.assertIsNotNone(alias_resp)
                alias_result = alias_resp["result"]
                self.assertFalse(alias_result.get("isError", False))
                alias_payload = json.loads(alias_result["content"][0]["text"])
                self.assertEqual(alias_payload["last_days"], 7)

                bad_resp = sifony_cli.handle_mcp_request({
                    "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                    "params": {"name": "metrics", "arguments": {"since": "not-a-date"}},
                })
                self.assertIsNotNone(bad_resp)
                self.assertTrue(bad_resp["result"].get("isError"))


if __name__ == "__main__":
    unittest.main()
