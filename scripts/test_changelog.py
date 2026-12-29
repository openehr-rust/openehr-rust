"""Verify the changelog guard before a contributor commits (W-42)."""

from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch


docs = runpy.run_path(str(Path(__file__).with_name("check-docs.py")))
check = docs["check_changelog_is_current"]
check_released = docs["check_released_findings_say_so"]


class ChangelogCheck(unittest.TestCase):
    def test_working_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*args):
                subprocess.run(["git", *args], cwd=root, check=True)

            def verify(expected):
                with patch.dict(check.__globals__, ROOT=root), redirect_stdout(StringIO()) as out:
                    self.assertEqual(check(), expected, out.getvalue())

            git("init", "-q")
            src = root / "openehr/src"
            src.mkdir(parents=True)
            lib = src / "lib.rs"
            lib.write_text("// released\n")
            (root / ".gitignore").write_text("ignored.rs\n")
            (root / "agents").mkdir()
            (root / "agents/publishing.md").write_text("Crates are live at **0.1.0** on crates.io")
            log = root / "CHANGELOG.md"
            log.write_text("## 0.1.0\n")
            git("add", ".")
            git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "commit", "-q", "--no-gpg-sign", "-m", "Record that 0.1.0 is published")
            (src / "ignored.rs").touch()
            verify(0)
            lib.write_text("// edited\n")
            verify(1)
            git("add", "openehr/src/lib.rs")
            verify(1)
            lib.write_text("// released\n")
            verify(0)
            (src / "nested").mkdir()
            (src / "nested/new.rs").touch()
            verify(1)
            log.write_text("## Unreleased\n")
            verify(0)

    def test_git_failure_is_an_error(self):
        failed = subprocess.CompletedProcess(
            ["git", "log"], 128, stdout="", stderr="fatal: cannot read config"
        )
        for fn in (check, check_released):
            with patch("subprocess.run", return_value=failed), redirect_stdout(StringIO()) as out:
                self.assertEqual(fn(), 1, out.getvalue())
                self.assertIn("::error::", out.getvalue())


if __name__ == "__main__":
    unittest.main()
