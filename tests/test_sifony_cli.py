#!/usr/bin/env python3
"""Unit tests for sifony_cli.py."""

from __future__ import annotations

import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, patch

PROJECT_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if PROJECT_ROOT not in sys.path:
    sys.path.insert(0, PROJECT_ROOT)

import sifony_cli
import sifony_core


class TestSifonyCli(unittest.TestCase):
    """Unit tests for sifony_cli commands and helpers."""

    def test_version_command(self) -> None:
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = sifony_cli.main(["version"])
        self.assertEqual(rc, 0)
        self.assertIn(sifony_core.VERSION, buf.getvalue())

    def test_status_json_with_isolated_home(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / ".sifony").mkdir()
            (home / ".sifony" / "sifony_core.py").write_text("# core", encoding="utf-8")
            (home / ".hermes" / "config.yaml").parent.mkdir(parents=True)
            (home / ".hermes" / "config.yaml").write_text("{}", encoding="utf-8")
            (home / ".hermes" / "plugins" / "sifony").mkdir(parents=True)
            (home / ".hermes" / "plugins" / "sifony" / "__init__.py").write_text("# hermes", encoding="utf-8")
            # Custom adapter should be auto-discovered dynamically
            custom_dir = home / ".sifony" / "adapters" / "custom-agent"
            custom_dir.mkdir(parents=True)
            (custom_dir / "adapter.py").write_text("# custom", encoding="utf-8")

            with patch.dict(os.environ, {"HOME": str(home)}), patch("shutil.which", return_value=None):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["status", "--json"])
            self.assertEqual(rc, 0)
            payload = json.loads(buf.getvalue())
            self.assertTrue(payload["core_installed"])
            self.assertEqual(payload["detected_hosts"], ["hermes"])
            self.assertEqual(payload["installed_adapters"], ["hermes", "custom-agent"])
            self.assertEqual(payload["config"]["sink"], "jsonl")

    def test_doctor_passes_when_required_tools_present(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}), patch("shutil.which", return_value="/usr/bin/curl"):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["doctor", "--json"])
            self.assertEqual(rc, 0)
            payload = json.loads(buf.getvalue())
            self.assertTrue(payload["ok"])

    def test_doctor_fails_when_curl_and_wget_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}), patch("shutil.which", return_value=None):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["doctor"])
            self.assertEqual(rc, 1)
            self.assertIn("[FAIL] curl_or_wget", buf.getvalue())

    def test_config_record_recall_and_digest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            vault = home / "ObsidianVault"
            vault.mkdir()
            with patch.dict(os.environ, {"HOME": str(home)}):
                cfg_buf = io.StringIO()
                with redirect_stdout(cfg_buf):
                    rc_cfg = sifony_cli.main([
                        "config", "--sink", "both", "--vault", str(vault), "--ignore-reads", "true", "--json",
                    ])
                self.assertEqual(rc_cfg, 0)
                cfg_data = json.loads(cfg_buf.getvalue())
                self.assertEqual(cfg_data["sink"], "both")

                rec_buf = io.StringIO()
                with redirect_stdout(rec_buf):
                    rc_rec = sifony_cli.main([
                        "record", "--host", "hermes", "--tool", "edit_file", "--args", "README.md", "--project", "sifony", "--json",
                    ])
                self.assertEqual(rc_rec, 0)
                self.assertTrue(json.loads(rec_buf.getvalue())["recorded"])

                recall_buf = io.StringIO()
                with redirect_stdout(recall_buf):
                    rc_recall = sifony_cli.main(["recall", "--last", "5", "--project", "sifony", "--json"])
                self.assertEqual(rc_recall, 0)
                recalled = json.loads(recall_buf.getvalue())
                self.assertEqual(recalled["count"], 1)
                self.assertEqual(recalled["events"][0]["x"], "README.md")

                digest_buf = io.StringIO()
                with redirect_stdout(digest_buf):
                    rc_digest = sifony_cli.main(["digest", "--json"])
                self.assertEqual(rc_digest, 0)
                digest_data = json.loads(digest_buf.getvalue())
                self.assertEqual(digest_data["total_events"], 1)
                self.assertEqual(digest_data["by_host"], {"hermes": 1})

    def test_install_command_passes_hosts_to_installer(self) -> None:
        with patch("subprocess.run") as mock_run:
            mock_run.return_value.returncode = 0
            rc = sifony_cli.main(["install", "--hermes", "--claude"])
        self.assertEqual(rc, 0)
        called_cmd = mock_run.call_args.args[0]
        called_env = mock_run.call_args.kwargs["env"]
        self.assertIn("--yes", called_cmd)
        self.assertIn("--only", called_cmd)
        self.assertEqual(called_cmd[called_cmd.index("--only") + 1], "hermes,claude")
        self.assertIn("hermes,claude", called_env["SIFONY_INCLUDE_HOSTS"])

    def test_install_rejects_invalid_host_name(self) -> None:
        rc = sifony_cli.main(["install", "--hosts", "hermes;rm -rf /"])
        self.assertEqual(rc, 1)

    def test_uninstall_and_clean_alias_remove_artifacts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            sifony_dir = home / ".sifony"
            hermes_dir = home / ".hermes" / "plugins" / "sifony"
            cli_bin = home / ".local" / "bin" / "sifony"
            ext_dir = home / ".antigravity-ide" / "extensions" / "oldtechnologies.sifony-0.1.0-universal"
            for d in (sifony_dir, hermes_dir, ext_dir):
                d.mkdir(parents=True)
                (d / "dummy").write_text("x", encoding="utf-8")
            cli_bin.parent.mkdir(parents=True, exist_ok=True)
            cli_bin.write_text("#!/usr/bin/env bash\n", encoding="utf-8")

            with patch.dict(os.environ, {"HOME": str(home)}), patch("shutil.which", return_value=None):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["clean", "--yes"])
            self.assertEqual(rc, 0)
            self.assertFalse(sifony_dir.exists())
            self.assertFalse(hermes_dir.exists())
            self.assertFalse(cli_bin.exists())
            self.assertFalse(ext_dir.exists())

    def test_update_check_and_run(self) -> None:
        with patch("sifony_cli.fetch_remote_version", return_value=sifony_core.VERSION):
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = sifony_cli.main(["update", "--check", "--json"])
            self.assertEqual(rc, 0)
            data = json.loads(buf.getvalue())
            self.assertFalse(data["update_available"])

        fake_resp = MagicMock()
        fake_resp.__enter__.return_value.read.return_value = b"#!/usr/bin/env bash\necho ok\n"
        with patch("sifony_cli.fetch_remote_version", return_value="9.9.9"), \
             patch("urllib.request.urlopen", return_value=fake_resp), \
             patch("subprocess.run") as mock_run:
            mock_run.return_value.returncode = 0
            rc = sifony_cli.main(["update"])
        self.assertEqual(rc, 0)
        self.assertIn("--yes", mock_run.call_args.args[0])

    def test_update_handles_network_error(self) -> None:
        with patch("sifony_cli.fetch_remote_version", side_effect=OSError("offline")):
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = sifony_cli.main(["update", "--json"])
        self.assertEqual(rc, 1)
        self.assertFalse(json.loads(buf.getvalue())["ok"])

    def test_update_switches_to_beta_channel_and_persists(self) -> None:
        fake_resp = MagicMock()
        fake_resp.__enter__.return_value.read.return_value = b"#!/usr/bin/env bash\necho ok\n"
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}), \
                 patch("sifony_cli.fetch_remote_version", return_value=sifony_core.VERSION) as mock_ver, \
                 patch("urllib.request.urlopen", return_value=fake_resp), \
                 patch("subprocess.run") as mock_run:
                mock_run.return_value.returncode = 0
                rc = sifony_cli.main(["update", "--channel", "beta"])
            self.assertEqual(rc, 0)
            self.assertIn("/beta/sifony_core.py", mock_ver.call_args.args[0])
            self.assertIn("--beta", mock_run.call_args.args[0])
            self.assertEqual(sifony_core.load_config(home=Path(tmp)).channel, "beta")

    def test_config_preserves_extra_fields(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            sifony_core.save_config(
                sifony_core.SifonyConfig(schema_v=2, auto_update=True, telemetry=True),
                home=home,
            )
            with patch.dict(os.environ, {"HOME": tmp}):
                rc = sifony_cli.main(["config", "--sink", "both"])
            self.assertEqual(rc, 0)
            loaded = sifony_core.load_config(home=home)
            self.assertEqual(loaded.sink, "both")
            self.assertEqual(loaded.schema_v, 2)
            self.assertTrue(loaded.auto_update)
            self.assertTrue(loaded.telemetry)

    def test_update_status_and_channel_flag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, {"HOME": tmp}), \
                 patch("sifony_cli.fetch_remote_version", return_value="0.3.0"):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = sifony_cli.main(["update", "--status", "--channel", "stable", "--json"])
                self.assertEqual(rc, 0)
                data = json.loads(buf.getvalue())
                self.assertEqual(data["channel"], "stable")
                self.assertEqual(data["latest"], "0.3.0")
                self.assertTrue(data["update_available"])

    def test_semver_beta_sorts_before_final(self) -> None:
        self.assertLess(sifony_cli._parse_version_tuple("0.1.0"), sifony_cli._parse_version_tuple("0.2.0-beta.1"))
        self.assertLess(sifony_cli._parse_version_tuple("0.2.0-beta.1"), sifony_cli._parse_version_tuple("0.2.0-beta.2"))
        self.assertLess(sifony_cli._parse_version_tuple("0.2.0-beta.2"), sifony_cli._parse_version_tuple("0.2.0"))
        self.assertLess(sifony_cli._parse_version_tuple("0.1.0"), sifony_cli._parse_version_tuple("0.1.1"))

    def test_doctor_detects_and_fixes_broken_installation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / ".sifony").mkdir()
            (home / ".sifony" / "config.json").write_text("{corrupt", encoding="utf-8")
            (home / ".hermes" / "plugins" / "sifony").mkdir(parents=True)

            with patch.dict(os.environ, {"HOME": str(home)}), patch("shutil.which", return_value="/usr/bin/curl"):
                buf_bad = io.StringIO()
                with redirect_stdout(buf_bad):
                    rc_bad = sifony_cli.main(["doctor", "--json"])
                self.assertEqual(rc_bad, 1)
                self.assertFalse(json.loads(buf_bad.getvalue())["ok"])

                buf_fix = io.StringIO()
                with redirect_stdout(buf_fix):
                    rc_fix = sifony_cli.main(["doctor", "--fix", "--json"])
                self.assertEqual(rc_fix, 0)
                fixed_data = json.loads(buf_fix.getvalue())
                self.assertTrue(fixed_data["ok"])
                self.assertGreaterEqual(len(fixed_data["fixed"]), 4)
                self.assertTrue((home / ".sifony" / "sifony_core.py").is_file())
                self.assertTrue((home / ".local" / "bin" / "sifony").is_file())
                self.assertTrue((home / ".hermes" / "plugins" / "sifony" / "sifony_core.py").is_file())


if __name__ == "__main__":
    unittest.main()
