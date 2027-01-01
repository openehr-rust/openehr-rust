"""Exercise bin/test-coverage's failure handling with a stand-in LCOV producer."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
CARGO = """#!/bin/sh
[ -z "$RUSTC_WRAPPER$RUSTC_WORKSPACE_WRAPPER" ] || exit 4
echo "measuring ${PWD##*/}"
echo "diagnostic ${PWD##*/}" >&2
case "${PWD##*/}" in
    openehr) exit 9 ;;
    openehr-aql) hits=0 ;;
    *) hits=1 ;;
esac
while [ "$1" != --output-path ]; do
    [ "$#" -gt 0 ] || exit 2
    shift
done
printf 'SF:%s/src/lib.rs\nDA:1,%s\nFNF:1\nFNH:1\nend_of_record\n' "$PWD" "$hits" > "$2"
"""


class CoverageRunner(unittest.TestCase):
    def test_measurement_and_gate_failures_survive_a_later_success(self):
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            # A standalone cargo precedes the rustup proxies on some hosts.
            # Only the toolchain rustup points to should be used (W-41).
            nightly = tmp / "nightly"
            nightly.mkdir()
            rustup = tmp / "rustup"
            rustup.write_text('#!/bin/sh\n[ "$*" = "which --toolchain nightly cargo" ] || exit 2\n'
                              'echo "$TMPDIR/nightly/cargo"\n')
            rustup.chmod(0o700)
            standalone = tmp / "cargo"
            standalone.write_text("#!/bin/sh\nexit 3\n")
            standalone.chmod(0o700)
            cargo = nightly / "cargo"
            cargo.write_text(CARGO)
            cargo.chmod(0o700)
            env = dict(os.environ, TMPDIR=directory,
                       RUSTC_WRAPPER="cache", RUSTC_WORKSPACE_WRAPPER="other-cache",
                       PATH=directory + os.pathsep + os.environ["PATH"])
            result = subprocess.run(
                ["bin/test-coverage", "openehr", "openehr-aql", "openehr-json"],
                cwd=ROOT, text=True, capture_output=True, env=env,
            )
            self.assertEqual(result.returncode, 1, result)
            self.assertIn("coverage failed: openehr openehr-aql", result.stderr)
            self.assertIn("openehr-json: 100.00%", result.stdout)
            logs = sorted(tmp.glob("openehr-coverage.*"))
            self.assertEqual(len(logs), 2)
            names = set()
            for log in logs:
                self.assertEqual(log.stat().st_mode & 0o077, 0)
                text = log.read_text()
                name = text.splitlines()[0].split()[-1]
                names.add(name)
                self.assertIn(f"FAIL {name} (log: {log})", result.stderr)
                self.assertIn(f"diagnostic {name}\n", text)
                self.assertIn(text, result.stdout)
                if name == "openehr-aql":
                    self.assertIn("uncovered production lines", text)
                else:
                    self.assertEqual(name, "openehr")
                    self.assertNotIn("Traceback", text)
            self.assertEqual(names, {"openehr", "openehr-aql"})


class CoverageMessage(unittest.TestCase):
    def test_an_unreached_function_is_named(self):
        """A count alone cannot be looked up once the run is gone."""
        with tempfile.TemporaryDirectory() as directory:
            source = ROOT / "openehr-json" / "src" / "lib.rs"
            lcov = Path(directory) / "x.lcov"
            lcov.write_text(f"SF:{source}\nFN:1,ran\nFN:1,ran_copy\nFN:2,raced\n"
                            "FNDA:3,ran\nFNDA:0,ran_copy\nFNDA:0,raced\n"
                            "DA:1,1\nFNF:2\nFNH:1\nend_of_record\n")
            result = subprocess.run(
                [sys.executable, "scripts/check-coverage.py",
                 "--workspace", "openehr-json", "--lcov", str(lcov)],
                cwd=ROOT, text=True, capture_output=True,
            )
            self.assertEqual(result.returncode, 1, result)
            self.assertIn("1/2 functions", result.stderr)
            self.assertIn("lib.rs:2: function never ran", result.stderr)
            self.assertNotIn("lib.rs:1:", result.stderr)


if __name__ == "__main__":
    unittest.main()
