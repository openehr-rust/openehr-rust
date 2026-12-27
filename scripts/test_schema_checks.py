"""Negative controls for the actual five schema client branches (db:T11.2)."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
# The double only simulates client responses. The verifier must independently
# decide whether a second DDL application and every row mutation passed.
CLIENT = r"""#!/bin/sh
case "$1" in
    cp) cp "$2" "$TEST_DIR/oracle"; exit ;;
    exec) ;;
    *) exit 0 ;;
esac
case "$*" in
    *sqlplus*) sql=$(cat "$TEST_DIR/oracle") ;;
    *' rm -f '*) exit 0 ;;
    *) sql="$* $(cat)" ;;
esac
case "$sql" in
    *'SELECT state_desc'*) echo ONLINE ;;
    *'SELECT 1 FROM dual'*) echo 1 ;;
    *APPLY_DDL*)
        if [ -f "$TEST_DIR/seen" ]; then
            case "$FAULT" in
                lost) echo 'client: connection lost' >&2; exit 2 ;;
                sql) echo 'ERROR: bad DDL' ;;
                oracle) echo 'SP2-0001: bad input' ;;
            esac
        fi
        touch "$TEST_DIR/seen" ;;
    *'SELECT count('*)
        if [ "$FAULT" = changed ] && [ -f "$TEST_DIR/deleted" ]; then echo 1; else echo 2; fi ;;
    *'SELECT '*data_json*) echo '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}' ;;
    *'DELETE FROM '*openehr_contribution*)
        touch "$TEST_DIR/deleted"
        case "$FAULT" in
            missing) exit 0 ;;
            fk) echo 'foreign key violation' >&2; exit 1 ;;
        esac
        echo 'append-only' >&2; exit 1 ;;
    *UPDATE*|*'DELETE FROM '*) echo 'append-only' >&2; exit 1 ;;
esac
"""


class SchemaScript(unittest.TestCase):
    def check(self, engine, fault, expected):
        with tempfile.TemporaryDirectory() as tmp:
            for name, text in (("cargo", "#!/bin/sh\necho APPLY_DDL\n"), ("client", CLIENT)):
                path = Path(tmp, name)
                path.write_text(text)
                path.chmod(0o700)
            result = subprocess.run(
                ["sh", str(ROOT / "openehr-store/scripts/verify-schema.sh"), engine],
                env=dict(os.environ, PATH=tmp + os.pathsep + os.environ["PATH"],
                         CONTAINER=str(Path(tmp, "client")), TEST_DIR=tmp, FAULT=fault),
                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                timeout=30, text=True, check=False,
            )
            self.assertEqual(result.returncode, int(bool(fault)), result.stdout)
            self.assertIn(expected, result.stdout)
            if not fault:
                self.assertTrue(Path(tmp, "deleted").is_file())

    def test_all_clients(self):
        for crate in ROOT.glob("openehr-*/examples/ddl.rs"):
            engine = crate.parents[1].name.removeprefix("openehr-")
            if engine == "sqlite":
                continue
            for fault, expected in [("", "rows intact"), ("lost", "second DDL client failed"),
                                    ("sql", "second DDL application reported errors")]:
                with self.subTest(engine=engine, fault=fault):
                    self.check(engine, fault, expected)

    def test_negative_controls(self):
        self.check("oracle", "oracle", "second DDL application reported errors")
        for fault in ("missing", "fk"):
            self.check("postgresql", fault, "missing append-only refusal")
        self.check("postgresql", "changed", "seeded rows missing or changed")


if __name__ == "__main__":
    unittest.main()
