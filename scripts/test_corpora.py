"""Exercise W0.45 without downloading any external fixtures."""

from pathlib import Path
import runpy
import tempfile
import unittest

checker = runpy.run_path(str(Path(__file__).with_name("check-corpora.py")))


class CorpusTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.write("definitions", "adl\ta.adl\tutf8\trefused: unsupported\n"
                   "adls\tb.adls\tutf8\tparsed\n")
        self.write("build", "b.adls\tbuilt\t0 undefined\tspecialised\n")
        self.write("convert", "a.adl\tconverted\n")
        self.write("flat", "b.adls\t\tmerged\n")
        self.write("json", "c.json\tvalid\nd.json\tparse-error\tcategory\n")

    def write(self, stage, rows):
        (self.root / f"{stage}.tsv").write_text(rows, encoding="utf-8")

    def results(self):
        return checker["verdicts"](self.root, {"a.adl"}, {"b.adls"}, {"c.json", "d.json"})

    def test_a_gain_cannot_hide_a_loss(self):
        baseline = self.results()
        self.write("json", "c.json\tparse-error\tcategory\nd.json\tvalid\n")
        with self.assertRaisesRegex(SystemExit, "c.json"):
            checker["compare"](baseline, self.results())

    def test_a_lost_conversion_is_seen(self):
        baseline = self.results()
        self.write("convert", "a.adl\trefused\tADL 1.4 header error\n")
        with self.assertRaisesRegex(SystemExit, "a.adl"):
            checker["compare"](baseline, self.results())

    def test_missing_results_at_every_stage(self):
        for stage in ("definitions", "build", "convert", "flat", "json"):
            with self.subTest(stage=stage):
                file = self.root / f"{stage}.tsv"
                saved = file.read_bytes()
                self.write(stage, "")
                with self.assertRaisesRegex(ValueError, f"{stage}.tsv: missing"):
                    self.results()
                file.write_bytes(saved)

    def test_duplicate_unknown_and_unexpected_results(self):
        for row, error in [("b.adls\t\tmerged\n" * 2, "duplicate"),
                           ("b.adls\t\tother\n", "unknown verdict"),
                           ("a.adl\t\tmerged\n", "unexpected"),
                           ("b.adls\t\n", "incomplete")]:
            with self.subTest(row=row):
                self.write("flat", row)
                with self.assertRaisesRegex(ValueError, error):
                    self.results()

    def test_build_must_identify_which_files_need_merging(self):
        self.write("build", "b.adls\tbuilt\t0 undefined\n")
        with self.assertRaisesRegex(ValueError, "archetype form"):
            self.results()


if __name__ == "__main__":
    unittest.main()
