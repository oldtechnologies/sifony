#!/usr/bin/env python3
"""Sandbox integration tests for install.sh and clean.sh."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Optional

SIFONY_PROJECT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SIFONY_PROJECT))
import sifony_core  # noqa: E402
INSTALL_SH = SIFONY_PROJECT / "install.sh"
CLEAN_SH = SIFONY_PROJECT / "clean.sh"

# Minimal system PATH containing standard POSIX utilities (bash, curl, python3, etc.)
# without host-specific IDE/npm binaries that could trigger slow network installs.
ISOLATED_BASE_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"


def _create_fake_cmd(bindir: Path, name: str, body: str = "#!/usr/bin/env bash\nexit 0\n") -> None:
    """Create an executable stub command inside a sandbox bin directory."""
    cmd_path = bindir / name
    cmd_path.write_text(body, encoding="utf-8")
    cmd_path.chmod(0o755)


def _run_script(
    script: Path,
    sandbox_home: Path,
    extra_env: Optional[dict[str, str]] = None,
    args: Optional[list[str]] = None,
    timeout: int = 20,
) -> subprocess.CompletedProcess[str]:
    """Execute install.sh or clean.sh in an isolated HOME and PATH."""
    env = os.environ.copy()
    env["HOME"] = str(sandbox_home)
    env["REPO_RAW"] = "https://raw.githubusercontent.com/nonexistent/repo/master"
    env["PATH"] = f"{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"
    if extra_env:
        env.update(extra_env)

    return subprocess.run(
        ["bash", str(script), *(args or [])],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        env=env,
        timeout=timeout,
        cwd=str(SIFONY_PROJECT),
    )


class TestInstallAndCleanSandbox(unittest.TestCase):
    """End-to-end sandbox tests for install.sh and clean.sh."""

    def setUp(self) -> None:
        self.sandbox_home = Path(tempfile.mkdtemp(prefix="sifony-sandbox-"))

    def tearDown(self) -> None:
        shutil.rmtree(self.sandbox_home, ignore_errors=True)

    def test_cli_version_and_help(self) -> None:
        res_ver = _run_script(INSTALL_SH, self.sandbox_home, args=["--version"])
        self.assertEqual(res_ver.returncode, 0)
        self.assertIn("sifony ", res_ver.stdout)

        res_help = _run_script(INSTALL_SH, self.sandbox_home, args=["--help"])
        self.assertEqual(res_help.returncode, 0)
        self.assertIn("--skip", res_help.stdout)
        self.assertIn("--only", res_help.stdout)

    def test_hermes_files_installed_via_config_detection(self) -> None:
        hermes_cfg = self.sandbox_home / ".hermes" / "config.yaml"
        hermes_cfg.parent.mkdir(parents=True)
        hermes_cfg.write_text("model: default\n", encoding="utf-8")

        res = _run_script(INSTALL_SH, self.sandbox_home, args=["--yes"])
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertIn("SIFONY ", res.stdout)

        target = self.sandbox_home / ".hermes" / "plugins" / "sifony"
        self.assertTrue((target / "__init__.py").is_file())
        self.assertTrue((target / "plugin.yaml").is_file())
        self.assertTrue((target / "sifony_core.py").is_file())
        self.assertTrue((self.sandbox_home / ".sifony" / "sifony_core.py").is_file())
        self.assertTrue((self.sandbox_home / ".sifony" / "sifony_cli.py").is_file())
        self.assertTrue((self.sandbox_home / ".sifony" / "SKILL.md").is_file())
        self.assertTrue((self.sandbox_home / ".hermes" / "skills" / "sifony" / "SKILL.md").is_file())
        cli_bin = self.sandbox_home / ".local" / "bin" / "sifony"
        self.assertTrue(cli_bin.is_file())
        cli_res = _run_script(cli_bin, self.sandbox_home, args=["version"])
        self.assertEqual(cli_res.returncode, 0, msg=cli_res.stdout + cli_res.stderr)
        self.assertIn(f"sifony {sifony_core.VERSION}", cli_res.stdout)

    def test_openclaw_not_detected_without_path(self) -> None:
        res = _run_script(INSTALL_SH, self.sandbox_home, args=["--yes"])
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "openclaw").exists())

    def test_openclaw_detected_when_in_path(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
            args=["--yes"],
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)

        oc_target = self.sandbox_home / ".sifony" / "adapters" / "openclaw"
        self.assertTrue((oc_target / "adapter.py").is_file())
        self.assertTrue((oc_target / "sifony_core.py").is_file())

    def test_skip_flag_and_env_exclude_hosts(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")
        _create_fake_cmd(bindir, "codex")

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
            args=["--skip", "openclaw", "--yes"],
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "openclaw").exists())
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "codex" / "adapter.py").is_file())

    def test_only_flag_filters_hosts(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")
        _create_fake_cmd(bindir, "claude")

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
            args=["--only", "claude", "--yes"],
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "openclaw").exists())
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "claude-code" / "adapter.py").is_file())

    def test_clean_sh_removes_artifacts_and_extensions_json_entry(self) -> None:
        sifony_dir = self.sandbox_home / ".sifony"
        hermes_dir = self.sandbox_home / ".hermes" / "plugins" / "sifony"
        hermes_skill_dir = self.sandbox_home / ".hermes" / "skills" / "sifony"
        ext_root = self.sandbox_home / ".antigravity-ide" / "extensions"
        ext_dir = ext_root / "oldtechnologies.sifony-0.1.0-universal"
        for d in (sifony_dir, hermes_dir, hermes_skill_dir, ext_dir):
            d.mkdir(parents=True)
            (d / "dummy.txt").write_text("x", encoding="utf-8")

        ext_json = ext_root / "extensions.json"
        ext_json.write_text(
            json.dumps([
                {"identifier": {"id": "oldtechnologies.sifony"}},
                {"identifier": {"id": "other.ext"}},
            ]),
            encoding="utf-8",
        )

        cli_bin = self.sandbox_home / ".local" / "bin" / "sifony"
        cli_bin.parent.mkdir(parents=True, exist_ok=True)
        cli_bin.write_text("#!/usr/bin/env bash\n", encoding="utf-8")

        res = _run_script(CLEAN_SH, self.sandbox_home)
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertFalse(cli_bin.exists())
        self.assertFalse(sifony_dir.exists())
        self.assertFalse(hermes_dir.exists())
        self.assertFalse(hermes_skill_dir.exists())
        self.assertFalse(ext_dir.exists())

        remaining = json.loads(ext_json.read_text(encoding="utf-8"))
        self.assertEqual(remaining, [{"identifier": {"id": "other.ext"}}])

    def test_script_structure_and_menu_invariants(self) -> None:
        content = INSTALL_SH.read_text(encoding="utf-8")
        required_snippets = [
            'SCRIPT_DIR="$(cd "$(dirname',
            "provide_file()",
            'cp "$SCRIPT_DIR/$src_name"',
            "--connect-timeout 5",
            'log "aborted."',
            "ALL)",
            'items=("ALL")',
            'for h in "${DETECTED[@]}"',
            'items+=("$(host_label "$h")")',
            'items+=("QUIT")',
            '"Hermes Agent") echo "hermes" ;;',
            "progress_start()",
            "progress_done()",
            "heading()",
            "run_with_timeout()",
            "adapters/vscode/icon.png",
            "exec 3</dev/tty",
        ]
        for snippet in required_snippets:
            self.assertIn(snippet, content, f"Missing expected snippet in install.sh: {snippet}")
        self.assertNotIn("setup_api_key", content)
        self.assertNotIn("openrouter", content)

    def test_cli_invalid_and_missing_args(self) -> None:
        res_unknown = _run_script(INSTALL_SH, self.sandbox_home, args=["--unknown-flag"])
        self.assertEqual(res_unknown.returncode, 1)
        self.assertIn("Unknown option", res_unknown.stderr)

        res_skip_missing = _run_script(INSTALL_SH, self.sandbox_home, args=["--skip"])
        self.assertEqual(res_skip_missing.returncode, 1)
        self.assertIn("--skip requires", res_skip_missing.stderr)

        res_only_missing = _run_script(INSTALL_SH, self.sandbox_home, args=["--only"])
        self.assertEqual(res_only_missing.returncode, 1)
        self.assertIn("--only requires", res_only_missing.stderr)

    def test_csv_filters_with_whitespace_and_equals_syntax(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")
        _create_fake_cmd(bindir, "codex")
        _create_fake_cmd(bindir, "claude")

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
            args=["--skip=openclaw, codex ", "--yes"],
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "openclaw").exists())
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "codex").exists())
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "claude-code" / "adapter.py").is_file())

    def test_include_and_only_env_vars_and_claude_code_alias(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "claude-code")

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={
                "PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}",
                "SIFONY_INCLUDE_HOSTS": "codex",
                "SIFONY_ONLY_HOSTS": "claude, codex",
            },
            args=["--yes"],
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "claude-code" / "adapter.py").is_file())
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "codex" / "adapter.py").is_file())

    def test_hermes_cli_enable_and_idempotent_rerun(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        hermes_log = self.sandbox_home / "hermes_calls.log"
        _create_fake_cmd(
            bindir,
            "hermes",
            f"#!/usr/bin/env bash\necho \"$*\" >> {str(hermes_log)!r}\nexit 0\n",
        )

        env = {"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"}
        res1 = _run_script(INSTALL_SH, self.sandbox_home, extra_env=env, args=["--yes"])
        self.assertEqual(res1.returncode, 0, msg=res1.stdout + res1.stderr)
        res2 = _run_script(INSTALL_SH, self.sandbox_home, extra_env=env, args=["--yes"])
        self.assertEqual(res2.returncode, 0, msg=res2.stdout + res2.stderr)

        calls = hermes_log.read_text(encoding="utf-8").splitlines()
        self.assertEqual(calls.count("plugins enable sifony"), 2)

    def test_vscode_antigravity_empty_extensions_json_and_idempotency(self) -> None:
        import zipfile

        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "code", "#!/usr/bin/env bash\nexit 0\n")
        _create_fake_cmd(
            bindir,
            "vsce",
            (
                "#!/usr/bin/env bash\n"
                "out=''\n"
                "while [[ $# -gt 0 ]]; do\n"
                "  if [[ \"$1\" == '--out' ]]; then out=\"$2\"; shift 2; else shift; fi\n"
                "done\n"
                "python3 -c 'import sys, zipfile; z=zipfile.ZipFile(sys.argv[1], \"w\"); z.writestr(\"extension/package.json\", \"{}\"); z.close()' \"$out\"\n"
            ),
        )

        ext_root = self.sandbox_home / ".antigravity-ide" / "extensions"
        ext_root.mkdir(parents=True)
        ext_json = ext_root / "extensions.json"
        ext_json.write_text("", encoding="utf-8")

        env = {"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"}
        res1 = _run_script(INSTALL_SH, self.sandbox_home, extra_env=env, args=["--yes"])
        self.assertEqual(res1.returncode, 0, msg=res1.stdout + res1.stderr)
        res2 = _run_script(INSTALL_SH, self.sandbox_home, extra_env=env, args=["--yes"])
        self.assertEqual(res2.returncode, 0, msg=res2.stdout + res2.stderr)

        data = json.loads(ext_json.read_text(encoding="utf-8"))
        sifony_entries = [e for e in data if e.get("identifier", {}).get("id") == "oldtechnologies.sifony"]
        self.assertEqual(len(sifony_entries), 1)

    def test_antigravity_hooks_json_merge_and_clean(self) -> None:
        agy_dir = self.sandbox_home / ".gemini" / "antigravity"
        agy_dir.mkdir(parents=True)
        legacy_hooks = agy_dir / "hooks.json"
        legacy_hooks.write_text(json.dumps({"sifony": {"PostToolUse": []}}), encoding="utf-8")

        agy_cfg_dir = self.sandbox_home / ".gemini" / "config"
        agy_cfg_dir.mkdir(parents=True)
        hooks_json = agy_cfg_dir / "hooks.json"
        hooks_json.write_text(json.dumps({"user-hook": {"PreToolUse": []}}), encoding="utf-8")

        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "curl", "#!/usr/bin/env bash\nexit 0\n")
        env = {"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"}
        res = _run_script(INSTALL_SH, self.sandbox_home, extra_env=env, args=["--only", "antigravity", "--yes"])
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)

        merged = json.loads(hooks_json.read_text(encoding="utf-8"))
        self.assertIn("user-hook", merged)
        self.assertIn("sifony", merged)
        self.assertFalse(legacy_hooks.exists())
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "antigravity" / "adapter.py").is_file())

        clean_res = _run_script(CLEAN_SH, self.sandbox_home, extra_env=env)
        self.assertEqual(clean_res.returncode, 0, msg=clean_res.stdout + clean_res.stderr)
        cleaned = json.loads(hooks_json.read_text(encoding="utf-8"))
        self.assertIn("user-hook", cleaned)
        self.assertNotIn("sifony", cleaned)

    def test_missing_curl_and_wget_aborts_cleanly(self) -> None:
        # Empty PATH with only bash builtin/python3, no curl or wget
        bindir = self.sandbox_home / "empty_bin"
        bindir.mkdir()
        # Symlink only bash, python3, uname, dirname, mkdir, rm, cat, etc. without curl/wget
        for tool in ("bash", "uname", "dirname", "mkdir", "rm", "cp", "cat", "date"):
            found = shutil.which(tool, path=ISOLATED_BASE_PATH)
            if found:
                (bindir / tool).symlink_to(found)
        (bindir / "python3").symlink_to(os.sys.executable)

        res = _run_script(
            INSTALL_SH,
            self.sandbox_home,
            extra_env={"PATH": str(bindir)},
            args=["--yes"],
        )
        self.assertEqual(res.returncode, 1)
        self.assertIn("neither curl nor wget found", res.stderr)

    def _run_in_pty(self, keystrokes: list[bytes], extra_env: Optional[dict[str, str]] = None, args: Optional[list[str]] = None) -> tuple[int, str]:
        import pty
        import select
        import time

        master_fd, slave_fd = pty.openpty()
        env = os.environ.copy()
        env["HOME"] = str(self.sandbox_home)
        env["REPO_RAW"] = "https://raw.githubusercontent.com/nonexistent/repo/master"
        env["PATH"] = f"{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"
        env["TERM"] = "xterm-256color"
        if extra_env:
            env.update(extra_env)

        proc = subprocess.Popen(
            ["bash", str(INSTALL_SH), *(args or [])],
            stdin=slave_fd,
            stdout=slave_fd,
            stderr=slave_fd,
            env=env,
            cwd=str(SIFONY_PROJECT),
            start_new_session=True,
            close_fds=True,
        )
        os.close(slave_fd)

        output = bytearray()
        deadline = time.monotonic() + 10.0

        def drain(wait_s: float = 0.15) -> None:
            end = time.monotonic() + wait_s
            while time.monotonic() < end:
                r, _, _ = select.select([master_fd], [], [], 0.05)
                if not r:
                    continue
                try:
                    chunk = os.read(master_fd, 4096)
                    if not chunk:
                        break
                    output.extend(chunk)
                except OSError:
                    break

        try:
            # Wait for menu prompt before sending keystrokes
            while time.monotonic() < deadline:
                drain(0.1)
                if b"Where do you want to install?" in output or proc.poll() is not None:
                    break

            for seq in keystrokes:
                os.write(master_fd, seq)
                drain(0.15)

            while proc.poll() is None and time.monotonic() < deadline:
                drain(0.1)
            drain(0.1)
            if proc.poll() is None:
                proc.kill()
        finally:
            os.close(master_fd)

        return proc.wait(timeout=5), output.decode("utf-8", errors="replace")

    def test_interactive_menu_arrow_keys_and_jk_selection(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")
        _create_fake_cmd(bindir, "codex")

        # Menu order: ALL (0), OpenClaw (1), Codex CLI (2), QUIT (3)
        # Down arrow -> OpenClaw, Down arrow -> Codex CLI, Up arrow -> OpenClaw, Enter
        rc, out = self._run_in_pty(
            [b"\x1b[B", b"\x1b[B", b"\x1b[A", b"\r"],
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
        )
        self.assertEqual(rc, 0, msg=out)
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "openclaw" / "adapter.py").is_file())
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "codex").exists())

    def test_interactive_menu_quit_with_q(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")

        rc, out = self._run_in_pty(
            [b"q"],
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
        )
        self.assertEqual(rc, 0, msg=out)
        self.assertIn("aborted.", out)
        self.assertFalse((self.sandbox_home / ".sifony" / "adapters" / "openclaw").exists())

    def test_interactive_menu_sigint_restores_cursor_and_exits_130(self) -> None:
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")

        rc, out = self._run_in_pty(
            [b"\x03"],
            extra_env={"PATH": f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"},
        )
        self.assertEqual(rc, 130, msg=out)
        self.assertIn("\x1b[?25h", out)
        self.assertIn("aborted.", out)

    def test_piped_stdin_no_ctty_falls_back_to_non_interactive(self) -> None:
        # Simulate no controlling terminal (start_new_session=True) with stdin=DEVNULL
        bindir = self.sandbox_home / "bin"
        bindir.mkdir()
        _create_fake_cmd(bindir, "openclaw")

        env = os.environ.copy()
        env["HOME"] = str(self.sandbox_home)
        env["REPO_RAW"] = "https://raw.githubusercontent.com/nonexistent/repo/master"
        env["PATH"] = f"{bindir}:{os.path.dirname(os.sys.executable)}:{ISOLATED_BASE_PATH}"

        res = subprocess.run(
            ["bash", str(INSTALL_SH)],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            env=env,
            timeout=20,
            cwd=str(SIFONY_PROJECT),
            start_new_session=True,
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertIn("non-interactive", res.stdout)
        self.assertTrue((self.sandbox_home / ".sifony" / "adapters" / "openclaw" / "adapter.py").is_file())


if __name__ == "__main__":
    unittest.main()
