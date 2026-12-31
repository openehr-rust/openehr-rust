#!/usr/bin/env python3
"""Compare the ignored corpus suites with the reviewed per-file results (W0.45)."""

import argparse
import difflib
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "scripts/corpus-verdicts.tsv"
ADL = "093c77ea003742b9540e3dd377d615e2b26f2996"
SDK = "8644695f395d10b52ab75a651e10f380f6573822"
COMPOSITIONS = "test-data/src/main/resources/composition/canonical_json"


def checkout(tmp, repo, revision):
    path = tmp / repo.split("/")[1]
    path.mkdir()
    subprocess.run(["git", "init", "--quiet"], cwd=path, check=True)
    subprocess.run(["git", "fetch", "--quiet", "--no-tags", "--depth=1",
                    f"https://github.com/{repo}.git", revision], cwd=path, check=True)
    subprocess.run(["git", "-c", "core.autocrlf=false", "checkout", "--quiet",
                    "--detach", revision], cwd=path, check=True)
    return path


def tracked(root, suffix):
    """Use Git's tree, independently of what the Rust directory walks saw."""
    paths = subprocess.check_output(["git", "ls-tree", "-rz", "--name-only", "HEAD"],
                                    cwd=root).decode().split("\0")
    matches = {p for p in paths if p.endswith(suffix)}
    if not matches:
        raise ValueError(f"{root}: no tracked {suffix} files")
    return matches


def report(path, expected, path_column, status_column, allowed):
    results = {}
    with path.open(encoding="utf-8") as rows:
        for number, row in enumerate(rows, 1):
            fields = row.rstrip("\n").split("\t")
            if len(fields) <= status_column:
                raise ValueError(f"{path.name}:{number}: incomplete result")
            name = Path(fields[path_column]).as_posix()
            if name in results:
                raise ValueError(f"{path.name}:{number}: duplicate result for {name}")
            status = fields[status_column]
            if status.startswith("refused: "):
                status = "refused"
            if status not in allowed:
                raise ValueError(f"{path.name}:{number}: unknown verdict for {name}")
            if status == "built":
                if len(fields) != 4 or fields[3] not in {"flat", "specialised"}:
                    raise ValueError(f"{path.name}:{number}: missing archetype form for {name}")
                status = fields[3]
            results[name] = status
    missing = expected - results.keys()
    extra = results.keys() - expected
    if missing or extra:
        raise ValueError(f"{path.name}: missing {sorted(missing)}, unexpected {sorted(extra)}")
    return results


def verdicts(tmp, adl, adls, compositions):
    definitions = report(tmp / "definitions.tsv", adls | adl, 1, 3,
                         {"parsed", "no-definition-section", "refused"})
    builds = report(tmp / "build.tsv", adls, 0, 1, {"built", "refused"})
    # An ADL 1.4 file is converted where an ADL 2 file is built.
    builds |= report(tmp / "convert.tsv", adl, 0, 1, {"converted", "refused"})
    specialised = {name for name, form in builds.items() if form == "specialised"}
    merges = report(tmp / "flat.tsv", specialised, 0, 2, {"merged", "refused"})
    json = report(tmp / "json.tsv", compositions, 0, 1, {"valid", "invalid", "parse-error"})
    lines = ["path\tdefinition\tbuild\tmerge\tcomposition\n"]
    for name in sorted(definitions):
        build = builds.get(name, "-")
        if build in {"flat", "specialised"}:
            build = "built"
        lines.append(f"{name}\t{definitions[name]}\t{build}\t{merges.get(name, '-')}\t-\n")
    for name in sorted(json):
        lines.append(f"{name}\t-\t-\t-\t{json[name]}\n")
    return lines


def compare(expected, actual):
    if expected != actual:
        diff = difflib.unified_diff(expected, actual, "baseline", "current", n=0)
        raise SystemExit("".join(diff) + "Corpus verdicts changed. Review each change under W0.45.")


def run(tmp):
    adl = checkout(tmp, "openEHR/adl-archetypes", ADL)
    compositions = checkout(tmp, "ehrbase/openEHR_SDK", SDK) / COMPOSITIONS
    env = dict(os.environ, OPENEHR_ADL_CORPUS=str(adl),
               OPENEHR_JSON_CORPUS=str(compositions),
               OPENEHR_ADL_CORPUS_REPORT=str(tmp / "definitions.tsv"),
               OPENEHR_ADL_CORPUS_BUILD_REPORT=str(tmp / "build.tsv"),
               OPENEHR_ADL_CORPUS_CONVERT_REPORT=str(tmp / "convert.tsv"),
               OPENEHR_ADL_CORPUS_FLAT_REPORT=str(tmp / "flat.tsv"),
               OPENEHR_JSON_CORPUS_REPORT=str(tmp / "json.tsv"))
    subprocess.run(["cargo", "test", "--locked", "--test", "main", "--",
                    "adl_corpus::", "json_corpus::", "--ignored", "--test-threads=1"],
                   cwd=ROOT / "openehr", env=env, check=True)
    return verdicts(tmp, tracked(adl, ".adl"), tracked(adl, ".adls"),
                    tracked(compositions, ".json"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true",
                        help="replace the baseline after reviewing and documenting changes")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="openehr-corpora-") as directory:
        tmp = Path(directory).resolve()
        if tmp == ROOT or ROOT in tmp.parents:
            raise SystemExit("Set TMPDIR outside the repository for external fixtures.")
        actual = run(tmp)
    if args.write:
        BASELINE.write_text("".join(actual), encoding="utf-8")
    else:
        expected = BASELINE.read_text(encoding="utf-8").splitlines(keepends=True)
        compare(expected, actual)
    print(f"Checked {len(actual) - 1} external files.")


if __name__ == "__main__":
    main()
