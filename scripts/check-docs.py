#!/usr/bin/env python3
"""Check that the documentation's countable claims match the tree.

Run from the repository root:

    python3 scripts/check-docs.py

Exit status 0 when every claim agrees with what is on disk, 1 otherwise. CI
runs this same script rather than a re-implementation in YAML, for the reason
`.github/workflows/ci.yml` gives about `verify-schema.sh`: two ways of doing one
check drift, and the one that drifts is the one nobody runs.

# What this exists to prevent

`spec/audit.md` **W-10** and **W-11**: the published version was stated in five
files and updated in one, and `db:W16.1` said the repository held fourteen
crates while five other documents said seventeen. Both were counts — the
cheapest possible claim to check, and the easiest to leave behind.

The residual recorded against **W-11** was exactly this script's absence: the
CI jobs derive the *crate list* from the tree, so a crate cannot hide from a
guard, but the *documents* were still hand-counted and the next stale count
would have gone stale silently.

# How it works, and what it deliberately does not do

Every check is a **fixed-form phrase with the number punched out**. The script
finds `<number> crates, **each its own Cargo workspace**` wherever it occurs and
asserts the number is the one on disk. It does not try to understand prose, and
it does not scan for bare numerals: "six dialect crates", "the eight published
crates", and "the fourteen buildable crates" are all correct and all different, and a
checker that could not tell them apart would be noise.

The cost is that a *new* phrasing is invisible to this script until someone adds
it below. That is stated rather than hidden: this catches a number that went
stale in a sentence somebody already wrote, which is the failure that has
actually happened here, twice.
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent

WORDS = {
    1: "one", 2: "two", 3: "three", 4: "four", 5: "five", 6: "six",
    7: "seven", 8: "eight", 9: "nine", 10: "ten", 11: "eleven",
    12: "twelve", 13: "thirteen", 14: "fourteen", 15: "fifteen",
    16: "sixteen", 17: "seventeen", 18: "eighteen", 19: "nineteen",
    20: "twenty", 21: "twenty-one", 22: "twenty-two", 23: "twenty-three",
    24: "twenty-four", 25: "twenty-five",
    26: "twenty-six", 27: "twenty-seven", 28: "twenty-eight", 29: "twenty-nine",
    30: "thirty", 31: "thirty-one", 32: "thirty-two", 33: "thirty-three",
    34: "thirty-four", 35: "thirty-five", 36: "thirty-six", 37: "thirty-seven",
    38: "thirty-eight", 39: "thirty-nine", 40: "forty", 41: "forty-one", 42: "forty-two",
    43: "forty-three", 44: "forty-four", 45: "forty-five", 46: "forty-six",
    47: "forty-seven", 48: "forty-eight", 49: "forty-nine", 50: "fifty",
}
# A number word or a numeral, so a document may spell it either way. Longest
# first, so that `twenty-one` is not matched as `one` -- and every pattern is
# applied case-insensitively, because a count at the start of a sentence is
# capitalised and that is not a different claim.
NUMBER = r"(?:\d+|" + "|".join(sorted(WORDS.values(), key=len, reverse=True)) + r")"

# Registers of history. A finding that quotes the count a file *used* to carry
# is doing its job, and rewriting it would destroy the finding (`W0.6`).
# The three audit registers and the changelog. `spec/rust-msrv-n-minus-2/index.md` is
# deliberately NOT here: its historical passage quotes a *version*, not a count,
# so its counts are live claims and are checked like anyone else's.
HISTORICAL = {
    "spec/audit.md",
    "spec/databases/audit.md",
    "openehr/spec/audit.md",
    "CHANGELOG.md",
    # The site's verbatim copies of two of them (`W-31`).
    "openehr-rust.github.io/content/spec/audit.md",
    "openehr-rust.github.io/content/changelog.md",
}

# Directory names `documents()` never descends into: build output and
# dependency trees, none of it this repository's own documentation.
# `target`/`.git` are every Rust crate's; `node_modules`/`build`/
# `.svelte-kit` are `openehr-rust.github.io`'s (`W-21`).
PRUNED = {"target", ".git", "node_modules", "build", ".svelte-kit"}


def dialect_crates() -> set[str]:
    return {
        path.parent.name for path in ROOT.glob("openehr-*/Cargo.toml")
        if (path.parent / "examples/ddl.rs").is_file()
    }


def archetype_requirements() -> tuple[int, int]:
    """How many `K15` requirements there are, and how many are marked `spec`.

    Read from the library conformance matrix, where one row may cover a range.
    Four documents restated these and gave three different answers.
    """
    total = unbuilt = 0
    matrix = (ROOT / "openehr/spec/conformance-matrix.md").read_text()
    for first, last, status in re.findall(
        r"^\| K15\.(\d+)(?:–K15\.(\d+))? \| (\S+) \|", matrix, re.MULTILINE
    ):
        count = int(last or first) - int(first) + 1
        total += count
        unbuilt += count if status == "spec" else 0
    return total, unbuilt


def library_open_findings() -> int:
    """Open findings in the library register, counted as CI's audit-summary
    check counts them: a row is closed when its status says **fixed** or
    **classified**. `RFC.md` said "Six are open" while nine were, because the
    sentence was prose nobody counted.
    """
    open_ = 0
    for line in (ROOT / "openehr/spec/audit.md").read_text().splitlines():
        if not re.match(r"^\| A-\d+ \| (High|Medium|Low) \|", line):
            continue
        status = line.strip().strip("|").split("|")[-1]
        if "**fixed**" not in status and "**classified**" not in status:
            open_ += 1
    return open_


def facts() -> dict[str, int]:
    """Everything countable, counted from the tree rather than from prose."""
    manifests = sorted(ROOT.glob("*/Cargo.toml"))
    crates = [m.parent.name for m in manifests]
    published = [
        m.parent.name
        for m in manifests
        if tomllib.loads(m.read_text()).get("package", {}).get("publish") is not False
    ]
    fuzz_crates = [c for c in crates if c.endswith("-fuzz")]
    am_total, am_unbuilt = archetype_requirements()
    return {
        "am_total": am_total,
        "am_unbuilt": am_unbuilt,
        "lib_open": library_open_findings(),
        "crates": len(crates),
        "published": len(published),
        "buildable": len(buildable_crates()),
        "unpublished": len(crates) - len(published),
        "dialects": len(dialect_crates()),
        "fuzz_crates": len(fuzz_crates),
        "fuzz_targets": sum(len(list((ROOT / c / "fuzz_targets").glob("*.rs"))) for c in fuzz_crates),
        "tutorials": len(list((ROOT / "openehr/examples").glob("[0-9]*.rs"))),
        "ci_jobs": len(ci_jobs()),
        "bench_crates": len([c for c in crates if (ROOT / c / "benches").is_dir()]),
        **schema_shape(),
        # `lib:A-126`: openehr-axa's README said 54 tests here when the file
        # held 98; the number had not moved since the crate was renamed.
        "axa_http_tests": len(re.findall(
            r"^\s*#\[(?:tokio::)?test\b",
            (ROOT / "openehr-axa/tests/http.rs").read_text(),
            re.M,
        )),
    }


def ci_jobs() -> set[str]:
    """The top-level keys under `jobs:` in the workflow."""
    workflow = (ROOT / ".github/workflows/ci.yml").read_text()
    # Two-space indent, no deeper.
    body = workflow.split("\njobs:\n", 1)[1]
    return set(re.findall(r"^  ([a-z][a-z0-9_-]*):$", body, re.MULTILINE))


def schema_shape() -> dict[str, int]:
    """The tables and indexes `install()` creates: the members of
    `openehr_store::TABLES` and every `Index` literal outside the tests.
    Four documents said five tables after the schema-version table made six;
    nothing derived the number (`lib:A-125`)."""
    source = (ROOT / "openehr-store/src/schema.rs").read_text().split("#[cfg(test)]")[0]
    body = re.search(r"pub const TABLES: &\[Table\] = &\[(.*?)\];", source, re.S)
    if body is None:
        sys.exit("::error::openehr-store/src/schema.rs has no TABLES array to count")
    members = re.findall(r"^\s*([A-Z][A-Z_]+),", body.group(1), re.M)
    return {
        "schema_tables": len(members),
        "schema_indexes": len(re.findall(r"(?<!struct )\bIndex \{", source)),
    }


# (fact, regex with exactly one capturing group around the number, description)
#
# Each pattern must match the number and enough surrounding words that it cannot
# match a different, correct count elsewhere.
PATTERNS: list[tuple[str, str, str]] = [
    ("buildable", rf"Every buildable crate\. The list is ({NUMBER})", "the buildable count"),
    ("bench_crates", rf"CI runs (?:all )?({NUMBER}) suites", "the benchmark suite count"),
    ("crates", rf"({NUMBER}) crates, \*\*each its own Cargo workspace\*\*", "the crate count"),
    ("crates", rf"({NUMBER}) crates, each its own Cargo workspace", "the crate count"),
    ("crates", rf"The repository holds \*\*({NUMBER})\*\* crates", "the crate count"),
    ("crates", rf"({NUMBER}) crates implementing openEHR in Rust", "the crate count"),
    ("crates", rf"declared identically by all ({NUMBER}) crates", "the crate count"),
    ("crates", rf"all ({NUMBER}) MUST declare the \*\*same\*\* value", "the crate count"),
    ("crates", rf"\*\*all ({NUMBER})\*\* crates declare the same seven licences", "the crate count"),
    ("unpublished", rf"the other ({NUMBER}) are `publish = false`", "the unpublished count"),
    ("unpublished", rf"The other ({NUMBER}) MUST declare `publish = false`", "the unpublished count"),
    ("unpublished", rf"the other ({NUMBER}) — `openehr-axa`", "the unpublished count"),
    ("fuzz_crates", rf"({NUMBER}) fuzz harnesses", "the fuzz-crate count"),
    ("fuzz_crates", rf"({NUMBER}) fuzz crates are `publish = false`", "the fuzz-crate count"),
    ("fuzz_crates", rf"({NUMBER}) fuzz crates are not built by the `msrv` job", "the fuzz-crate count"),
    ("fuzz_targets", rf"({NUMBER}) targets in total", "the fuzz-target count"),
    ("fuzz_targets", rf"({NUMBER}) targets across", "the fuzz-target count"),
    # AGENTS.md said 21 for 23, and AI_STATEMENT.md twelve CI jobs for fifteen:
    # neither phrasing was matched (2026-12-24).
    ("fuzz_targets", rf"[Ee]ight (?:fuzz|harness) crates, ({NUMBER}) targets", "the fuzz-target count"),
    ("ci_jobs", rf"Continuous integration runs ({NUMBER}) jobs", "the CI job count"),
    ("fuzz_targets", rf"({NUMBER}) targets in all, committed seed corpora", "the fuzz-target count"),
    # "numbered" too: INSTALL.md said "five numbered tutorials" beside a list
    # of six, and only "the N runnable tutorials" was checked (2026-12-15).
    ("tutorials", rf"({NUMBER}) (?:runnable|numbered) tutorials", "the tutorial count"),
    ("am_unbuilt", rf"({NUMBER}) of the \d+ archetype requirements", "the unbuilt archetype requirement count"),
    ("am_total", rf"of the ({NUMBER}) archetype requirements", "the archetype requirement count"),
    ("lib_open", rf"({NUMBER}) are open in the library register", "the library register's open-finding count"),
    ("schema_tables", rf"({NUMBER}) tables and {NUMBER} indexes", "the installed table count"),
    ("schema_indexes", rf"{NUMBER} tables and ({NUMBER}) indexes", "the installed index count"),
    # "N-table schema" too: `agents/index.md` and both assets READMEs said
    # "five-table schema" after `lib:A-125` fixed "five tables", and only the
    # "N tables and N indexes" phrasing was checked (`lib:A-159`).
    ("schema_tables", rf"({NUMBER})-table schema", "the installed table count"),
    ("axa_http_tests", rf"`tests/http.rs` holds ({NUMBER}) tests", "the openehr-axa HTTP test count"),
]


def rust_sources(directory: pathlib.Path) -> list[pathlib.Path]:
    """Skip Cargo output before descending into it, as for Markdown (W-21)."""
    paths = []
    for base, directories, files in os.walk(directory):
        directories[:] = [d for d in directories if d != "target"]
        paths.extend(pathlib.Path(base, name) for name in files if name.endswith(".rs"))
    return sorted(paths)


def documents(include_historical: bool = False) -> list[tuple[str, str]]:
    """Every Markdown file that is part of this repository, read once.

    Every one of `PRUNED` is pruned **during** the walk — `os.walk`, not
    `Path.rglob`, because that is the difference between the two. `rglob`
    still descends into every directory looking for `*.md` matches before a
    caller ever sees a result to filter; excluding `target` from the
    *results* (this function's own prior shape) costs exactly the same
    `os.scandir` call on every entry of every build directory as not
    excluding it at all. `W-21` found this at 917,548 files across this
    repository's eighteen `target/` trees, each grown by a routine `cargo
    test`/`cargo clippy --all-targets` sweep: over nine minutes for a check
    that a fresh clone runs in under a second. `os.walk` yields a
    directory's subdirectory names as a mutable list *before* recursing into
    them, so removing a name in `PRUNED` from that list in place is a real
    prune — the walk never opens the directory at all, and the cost returns
    to being proportional to the documentation tree, not to however much has
    been built or vendored on top of it. `node_modules`/`build`/
    `.svelte-kit` are `openehr-rust.github.io`'s own gitignored build
    output — found alongside `W-21`, by the same symptom on a much smaller
    scale (3,221 vendored `README.md`/`LICENSE.md` files, not this
    finding's own reason for existing, but the identical mechanism).
    """
    out = []
    paths = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in PRUNED]
        paths.extend(
            pathlib.Path(dirpath, name) for name in filenames if name.endswith(".md")
        )
    for path in sorted(paths):
        rel = path.relative_to(ROOT)
        posix = rel.as_posix()
        if not include_historical and posix in HISTORICAL:
            continue
        out.append((posix, path.read_text(errors="replace")))
    return out


def versions() -> tuple[str, str]:
    """`(live, local)` — what is on crates.io, and what the manifests say.

    Both are owned by `agents/publishing.md`. A published version is immutable
    and is **not** derivable from the tree: `Cargo.toml` says what is here, not
    what is on crates.io.

    The two are equal most of the time and deliberately differ between a version
    bump and a release. This function reads both because the first draft of this
    check assumed they were always equal, and reported eight errors the moment
    0.4.0 was staged — a checker that cannot express "prepared but not yet
    published" forces you to either lie in the manifests or switch it off, and
    both are worse than the state it was complaining about.
    """
    # Whitespace-normalised before matching: the fixed-form sentence is a claim,
    # and a line wrap is not a different claim. The first version of this regex
    # matched a literal space and broke the moment the sentence was rewrapped.
    text = (ROOT / "agents/publishing.md").read_text()
    flat = re.sub(r"\s+", " ", text)
    m = re.search(r"are live at \*\*([0-9.]+)\*\* on crates\.io", flat)
    if not m:
        sys.exit(
            "::error file=agents/publishing.md::the fixed-form 'are live at "
            "**X.Y.Z** on crates.io' sentence is gone; it is what every other "
            "document's version is checked against. Restore it, or update this "
            "script and that sentence together."
        )
    live = m.group(1)
    staged = re.search(r"Local is ([0-9.]+) and NOT yet published", flat)
    return live, (staged.group(1) if staged else live)


def check_versions() -> int:
    """Every restatement of the published version matches the one file that owns it."""
    want, local = versions()
    bad = 0
    for rel, text in documents():
        if rel == "agents/publishing.md":
            continue
        for pattern in (
            r"live on crates\.io at \*\*([0-9.]+)\*\*",
            # Broad enough to catch "published to\ncrates.io at 0.3.0", which
            # the narrower "on crates.io at" missed because the line wrapped
            # between "to" and "crates.io".
            r"crates\.io at \*{0,2}([0-9.]+)",
            r"[Aa]ll eight are on crates\.io at \*\*([0-9.]+)\*\*",
            r"[Ee]ight are published at ([0-9.]+)",
        ):
            for m in re.finditer(pattern, text):
                if m.group(1) != want:
                    line = text[: m.start()].count("\n") + 1
                    print(
                        f"::error file={rel},line={line}::the published version is "
                        f"{want} (agents/publishing.md), this says {m.group(1)}"
                    )
                    bad = 1
    # And the tree itself: every publishable manifest carries the SAME version,
    # and it is the one the release table calls local. A mismatch between two
    # siblings is the one `agents/publishing.md` warns about -- a dependency
    # pinned to a version that is not the one beside it resolves to a published
    # crate rather than the local path, so the workspace silently tests
    # something other than what it ships.
    for manifest in sorted(ROOT.glob("*/Cargo.toml")):
        raw = tomllib.loads(manifest.read_text())
        pkg = raw.get("package", {})
        if pkg.get("publish") is False:
            continue
        rel = manifest.relative_to(ROOT)
        if pkg.get("version") != local:
            print(
                f"::error file={rel}::version is {pkg.get('version')}, "
                f"agents/publishing.md says local is {local}"
            )
            bad = 1
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in (raw.get(section) or {}).items():
                if not name.startswith("openehr") or not isinstance(spec, dict):
                    continue
                if "version" in spec and spec["version"] != local:
                    print(
                        f"::error file={rel}::depends on {name} "
                        f"{spec['version']}, but local is {local}"
                    )
                    bad = 1
    if not bad:
        state = (
            f"live {want} everywhere"
            if want == local
            else f"live {want}, local {local} staged for release"
        )
        print(f"versions agree: {state}, manifests and inter-crate pins included")
    return bad


def check_dependency_snippets() -> int:
    """A `Cargo.toml` snippet in a doc names the version a reader would actually get.

    `check_versions` above catches prose restatements ("live on crates.io at
    **X.Y.Z**") but not a fenced code block reading `openehr = "0.7"` --
    0.8.0 shipped 2026-08-29 and every published crate's README kept telling a
    reader to pin the release before it. Nothing failed: the string `"0.7"`
    is not one of `check_versions`' prose patterns, so eight READMEs plus
    README.md and INSTALL.md restated a dependency version nobody was
    checking. Caught by inspection, not by this script -- this check exists
    so the next one is caught by the script instead.
    """
    _, local = versions()
    # Cargo-idiomatic snippets pin the caret-shorthand `major.minor`, not the
    # full `major.minor.patch` -- "0.8" means `^0.8.0` and a patch release
    # (0.8.1) is not a reason to touch every README, so compare against the
    # same truncation the snippets actually use.
    local_minor = ".".join(local.split(".")[:2])
    published = {
        p.parent.name
        for p in ROOT.glob("*/Cargo.toml")
        if tomllib.loads(p.read_text()).get("package", {}).get("publish") is not False
    }
    bad = 0
    for rel, text in documents():
        for m in re.finditer(r'^(openehr[a-z-]*) = "([0-9.]+)"', text, re.MULTILINE):
            name, pinned = m.groups()
            if name not in published or pinned in (local, local_minor):
                continue
            line = text[: m.start()].count("\n") + 1
            print(
                f"::error file={rel},line={line}::dependency snippet pins "
                f"{name} to {pinned}, but local (agents/publishing.md) is {local}"
            )
            bad = 1
    return bad


def check_ci_jobs() -> int:
    """The documented job list is the job list.

    `spec/audit.md` **W-02** is the finding that this repository once described
    a CI workflow that did not exist. The inverse -- a job that exists and is
    described nowhere -- is quieter and just as misleading to whoever is
    deciding whether a claim is covered.
    """
    jobs = ci_jobs()
    bad = 0
    for doc in ("AGENTS.md", "spec/audit.md"):
        text = (ROOT / doc).read_text()
        # Only the table headed `| Job | Covers |`. Both files carry other
        # tables whose first column is a backticked name -- crates, in AGENTS.md
        # -- and a scan that could not tell them apart would report every crate
        # as a job that does not exist.
        tables = re.findall(
            r"^\| Job \| Covers \|\n(?:\|[^\n]*\n)+", text, re.MULTILINE
        )
        if not tables:
            print(f"::error file={doc}::no `| Job | Covers |` table found")
            bad = 1
            continue
        documented = set(
            re.findall(r"^\| `([a-z][a-z0-9_-]*)` \|", "".join(tables), re.MULTILINE)
        )
        missing = sorted(jobs - documented)
        extra = sorted(documented - jobs)
        if missing:
            print(f"::error file={doc}::CI jobs with no row: {', '.join(missing)}")
            bad = 1
        if extra:
            print(f"::error file={doc}::rows for jobs that do not exist: {', '.join(extra)}")
            bad = 1
    if not bad:
        print(f"all {len(jobs)} CI jobs have a row in AGENTS.md and spec/audit.md")
    return bad


def check_dependabot_coverage() -> int:
    """Every Cargo workspace has a cargo entry in `.github/dependabot.yml` (`W0.15`)."""
    text = (ROOT / ".github/dependabot.yml").read_text(encoding="utf-8")
    listed = set(re.findall(r"package-ecosystem:\s*cargo\s*\n\s*directory:\s*/([a-z0-9-]+)", text))
    crates = {p.parent.name for p in ROOT.glob("*/Cargo.toml")}
    bad = 0
    for problem, names in (("missing from dependabot.yml", crates - listed), ("not a crate", listed - crates)):
        for name in sorted(names):
            print(f"::error file=.github/dependabot.yml::{name} is {problem}")
            bad = 1
    if not bad:
        print(f"all {len(crates)} Cargo workspaces are registered in .github/dependabot.yml")
    return bad


def buildable_crates() -> set[str]:
    return {p.parent.name for p in ROOT.glob("*/Cargo.toml") if not p.parent.name.endswith("-fuzz")}


def check_review_guards(counts: dict[str, int]) -> int:
    """Keep the December audit regressions visible even when totals still match."""
    errors = []
    workflow = (ROOT / ".github/workflows/ci.yml").read_text()
    if "fromJSON(needs.claims.outputs.buildable)" not in workflow.split("\n  mutants:\n")[-1]:
        errors.append("mutation matrix must consume the derived buildable workspaces")
    # tasks.json uses whole-line comments. The picker drives bin/check-crates.
    tasks = (ROOT / ".vscode/tasks.json").read_text()
    inputs = json.loads(re.sub(r"(?m)^[ \t]*//.*$", "", tasks))["inputs"]
    choices = [item["options"] for item in inputs if item["id"] == "crate"]
    crates = buildable_crates()
    if len(choices) != 1 or sorted(choices[0]) != sorted(crates):
        errors.append(f".vscode/tasks.json crate choices must list each of {sorted(crates)} once")
    for name in crates:
        for src in (ROOT / name / "src").rglob("*.rs"):
            for match in re.finditer(r"(?m)^\s*#\[cfg\(test\)\]((?:\s*#\[[^\n]+\])*)\s*(?:pub(?:\(crate\))?\s+)?mod\s+\w+\s*\{", src.read_text()):
                if "cfg_attr(coverage_nightly, coverage(off))" not in match[1]:
                    errors.append(f"{src.relative_to(ROOT)} inline test module lacks coverage(off)")
    if "branches: [main]" in workflow and "on every push" in (ROOT / "AGENTS.md").read_text():
        errors.append("AGENTS.md implies CI runs on pushes outside main")
    if counts["unpublished"] and "Every crate here is published" in (ROOT / "spec/index.md").read_text():
        errors.append("W0.20 claims unpublished workspaces are published")
    if counts["bench_crates"] != 2 and "CI runs both suites" in (ROOT / "BENCHMARKS.md").read_text():
        errors.append("BENCHMARKS.md claims there are two suites")
    for error in errors:
        print(f"::error::{error}")
    return int(bool(errors))


def check_coverage_matrix() -> int:
    """CI measures the coverage of every crate but the fuzz harnesses (`W0.41`).

    The list was written by hand and named nine of fourteen, so five crates
    below 100% were measured by nothing and reported by nothing.
    """
    workflow = (ROOT / ".github/workflows/ci.yml").read_text()
    job = workflow.split("\n  coverage:\n", 1)[1]
    listed = set(re.search(r"^ +crate: \[([^\]]+)\]", job, re.MULTILINE).group(1).split(", "))
    crates = buildable_crates()
    bad = 0
    for problem, names in (("not measured", crates - listed), ("not a crate", listed - crates)):
        for name in sorted(names):
            print(f"::error file=.github/workflows/ci.yml::coverage matrix: {name} is {problem}")
            bad = 1
    if not bad:
        print(f"all {len(crates)} buildable crates are in the coverage matrix")
    return bad


# --------------------------------------------------------------------------
# Shared blocks: one owner, many copies, checked byte for byte
# --------------------------------------------------------------------------
#
# `W0.1` says a normative statement must exist in exactly one place, "because
# where two files state one rule, one of them is a copy, and a copy is a future
# divergence". The conformance ladder was stated in **four**: `C0.8`, which owns
# it; `spec/index.md` `W0.8`, which says the ladder is defined in `C0.8` and
# then reproduces it; `openehr-store/spec/conformance.md`; and
# `agents/conformance.md`.
#
# Deleting three copies would be the literal reading of `W0.1` and would make
# every one of those documents worse -- a reader deciding whether a crate's
# claim is honest should not have to open another file to see what the levels
# mean. So the copies stay and are made *mechanical*: one block is the owner,
# the rest are marked as copies, and this refuses to pass when they diverge.
#
#     <!-- shared: NAME (owner) -->      ... <!-- /shared: NAME -->
#     <!-- shared: NAME (copy) -->       ... <!-- /shared: NAME -->
#
# `--fix` rewrites the copies from the owner.

BLOCK = re.compile(
    r"^(?P<indent>[ \t]*)<!-- shared: (?P<name>[a-z0-9-]+) \((?P<role>owner|copy)\) -->\n"
    r"(?P<body>.*?)"
    r"^[ \t]*<!-- /shared: (?P=name) -->$",
    re.MULTILINE | re.DOTALL,
)


def dedent(body: str) -> str:
    lines = [ln for ln in body.splitlines() if ln.strip()]
    if not lines:
        return body
    pad = min(len(ln) - len(ln.lstrip()) for ln in lines)
    return "\n".join(ln[pad:] if ln.strip() else "" for ln in body.splitlines())


def check_shared_blocks(fix: bool = False) -> int:
    owners: dict[str, tuple[str, str]] = {}
    copies: list[tuple[str, str, re.Match[str]]] = []
    for rel, text in documents(include_historical=True):
        for m in BLOCK.finditer(text):
            name, role = m.group("name"), m.group("role")
            if role == "owner":
                if name in owners:
                    print(f"::error file={rel}::block {name!r} has two owners "
                          f"({owners[name][0]} is the other); exactly one may own it")
                    return 1
                owners[name] = (rel, dedent(m.group("body")).rstrip())
            else:
                copies.append((rel, name, m))

    bad = 0
    for name, (owner_file, _) in sorted(owners.items()):
        if not any(c[1] == name for c in copies):
            print(f"::warning::block {name!r} is owned by {owner_file} and copied nowhere")

    edits: dict[str, str] = {}
    for rel, name, m in copies:
        if name not in owners:
            print(f"::error file={rel}::block {name!r} is marked a copy, but nothing owns it")
            bad = 1
            continue
        owner_file, want = owners[name]
        got = dedent(m.group("body")).rstrip()
        if got == want:
            continue
        if fix:
            indent = m.group("indent")
            body = "\n".join(indent + ln if ln.strip() else "" for ln in want.splitlines())
            text = edits.get(rel) or dict(documents(include_historical=True))[rel]
            edits[rel] = text.replace(m.group(0), m.group(0).replace(m.group("body"), body + "\n"), 1)
            print(f"fixed {rel}: block {name!r} rewritten from {owner_file}")
        else:
            print(f"::error file={rel}::block {name!r} differs from its owner "
                  f"{owner_file}; run `python3 scripts/check-docs.py --fix`")
            bad = 1

    for rel, text in edits.items():
        (ROOT / rel).write_text(text)

    if not bad and not edits:
        print(f"{len(copies)} shared blocks match their {len(owners)} owners")
    return bad


# --------------------------------------------------------------------------
# README fragments: each one compiled somewhere, and the same text
# --------------------------------------------------------------------------

README_FRAGMENT = re.compile(r"^```rust\n(?P<body>.*?)^```", re.M | re.S)

# Each README carrying Rust, and the crate whose tests compile it. The
# repository root README's fragments use four crates, and `openehr-sqlite`'s
# tests are the ones that can see all of them (`tests/root_readme.rs`).
README_OWNERS = (
    ("README.md", "openehr-sqlite"),
    ("INSTALL.md", "openehr-sqlite"),
    ("openehr/README.md", "openehr"),
    ("openehr-store/README.md", "openehr-store"),
    ("openehr-sqlite/README.md", "openehr-sqlite"),
    ("openehr-postgresql/README.md", "openehr-postgresql"),
    ("openehr-mysql/README.md", "openehr-mysql"),
    ("openehr-mariadb/README.md", "openehr-mariadb"),
    ("openehr-mssql/README.md", "openehr-mssql"),
    ("openehr-oracle/README.md", "openehr-oracle"),
    ("openehr-aql/README.md", "openehr-aql"),
    ("openehr-json/README.md", "openehr-json"),
    ("openehr-archetype/README.md", "openehr-archetype"),
    ("openehr-server/README.md", "openehr-server"),
)


def squeeze(text: str) -> str:
    """The text with every whitespace character removed, so rustfmt's
    re-indentation and line breaking do not count as a difference."""
    return re.sub(r"\s+", "", text)


def check_readme_fragments() -> int:
    """`lib:A-124`: every Rust fragment in a README appears, whitespace aside,
    in its owning crate's tests, where it is compiled and run.

    `openehr/tests/readme.rs` said "a change to either that is not made to
    both fails here" while nothing compared the two, and the other seven
    crates' fragments were compiled nowhere."""
    bad = 0
    checked = 0
    for readme_path, crate in README_OWNERS:
        readme = (ROOT / readme_path).read_text()
        tests = "".join(
            p.read_text() for p in sorted((ROOT / crate / "tests").glob("*.rs"))
        ) if (ROOT / crate / "tests").is_dir() else ""
        haystack = squeeze(tests)
        for m in README_FRAGMENT.finditer(readme):
            checked += 1
            if squeeze(m.group("body")) not in haystack:
                line = readme[: m.start()].count("\n") + 1
                print(
                    f"::error file={readme_path},line={line}::this Rust fragment "
                    f"appears in none of {crate}/tests/*.rs, so nothing compiles it "
                    f"(lib:A-124); copy it there, whitespace aside, with its context"
                )
                bad = 1
    if not bad:
        print(f"{checked} README Rust fragments are compiled by their crate's tests")
    return bad


# --------------------------------------------------------------------------
# Conformance levels: one owner, every restatement checked
# --------------------------------------------------------------------------

LEVELS_OWNER = "spec/databases/conformance-matrix.md"


def owned_levels() -> dict[str, str]:
    text = (ROOT / LEVELS_OWNER).read_text()
    section = text.split("## Conformance levels", 1)
    if len(section) < 2:
        sys.exit(f"::error file={LEVELS_OWNER}::no `## Conformance levels` section")
    rows = re.findall(
        r"^\| `(openehr-[a-z]+)` \| \*\*(Dialect|Schema|Store|Verified)\*\* \|",
        section[1].split("\n## ", 1)[0], re.MULTILINE,
    )
    if not rows:
        sys.exit(f"::error file={LEVELS_OWNER}::the levels table has no readable rows")
    levels = dict(rows)
    expected = dialect_crates()
    if len(rows) != len(levels) or levels.keys() != expected:
        sys.exit(f"::error file={LEVELS_OWNER}::expected one level for each of "
                 f"{sorted(expected)}, found {[crate for crate, _ in rows]}")
    return levels


def check_levels() -> int:
    """No document may give a crate a level the matrix does not.

    `C0.9` puts the level in the first screenful of every README and every
    crate's rustdoc, and `spec/index.md`, `README.md`, `CLAUDE.md`, `AGENTS.md`
    and two more restate it in tables of their own. That is nine or ten
    statements of one fact, and `W0.9` -- a crate MUST NOT claim a level it has
    not earned -- is enforced against all of them or against none.
    """
    want = owned_levels()
    bad = 0
    sources: list[tuple[str, str]] = list(documents(include_historical=False))
    # Crate rustdoc carries the claim too, and is what a docs.rs reader sees.
    for lib in sorted(ROOT.glob("openehr-*/src/lib.rs")):
        sources.append((lib.relative_to(ROOT).as_posix(), lib.read_text()))

    for rel, text in sources:
        if rel == LEVELS_OWNER:
            continue
        # A crate row may have role, engine, or version columns before its level.
        for m in re.finditer(
            r"^\| \[?`(openehr-[a-z]+)`[^|\n]*\|(?:[^|\n]*\|)*?"
            r"[ \t]*\*\*(Dialect|Schema|Store|Verified)\*\*",
            text,
            re.MULTILINE,
        ):
            crate, said = m.group(1), m.group(2)
            if crate in want and said != want[crate]:
                line = text[: m.start()].count("\n") + 1
                print(f"::error file={rel},line={line}::{crate} is at "
                      f"{want[crate]} ({LEVELS_OWNER}), this says {said}")
                bad = 1
        # `# Conformance level: **X**` in a crate's own README or rustdoc.
        if "/" in rel:
            crate = rel.split("/", 1)[0]
            if crate in want:
                for m in re.finditer(r"Conformance level: \*{0,2}(\w+)", text):
                    if m.group(1) != want[crate]:
                        line = text[: m.start()].count("\n") + 1
                        print(f"::error file={rel},line={line}::{crate} is at "
                              f"{want[crate]} ({LEVELS_OWNER}), this says {m.group(1)}")
                        bad = 1
    if not bad:
        print("every conformance level restated in the tree matches "
              + LEVELS_OWNER.rsplit("/", 1)[-1])
    return bad


# --------------------------------------------------------------------------
# The repository audit register counts itself
# --------------------------------------------------------------------------


def check_audit_summary() -> int:
    """`spec/audit.md`'s headline paragraph agrees with its own headings.

    The library register already had this check, in CI, because its summary said
    "Seventeen findings" while the table beneath listed thirty-five (`lib:A-26`).
    The repository register had the same shape of claim and no check at all --
    its findings are `## W-NN — title — **Severity, status**` headings rather
    than table rows, which is a difference in formatting and not in how quietly
    a hand count goes wrong.
    """
    path = ROOT / "spec/audit.md"
    text = path.read_text()
    heads = re.findall(
        r"^## (W-\d+) — .*? — \*\*(High|Medium|Low), ([^*]+)\*\*$",
        text, re.MULTILINE,
    )
    if not heads:
        print("::error file=spec/audit.md::no `## W-NN — … — **Severity, status**` headings found")
        return 1
    by_sev: dict[str, list[str]] = {"High": [], "Medium": [], "Low": []}
    fixed = 0
    for ident, severity, status in heads:
        by_sev[severity].append(ident)
        # "partially fixed" deliberately does not count. `W-03` is fixed going
        # forward and never will be for the published `openehr` 0.1.0, whose
        # `repository` field is immutable and wrong; folding it in with the rest
        # would round an unfixable defect up to a fixed one.
        if status.strip() == "fixed":
            fixed += 1

    flat = re.sub(r"\s+", " ", text)
    words = {v: k for k, v in WORDS.items()}
    # `[\w-]+`, not `\w+`: a count word can be hyphenated ("twenty-one"),
    # first needed the day this file's own count crossed twenty. `\w+`
    # doesn't include `-`, so it silently matched "one" out of the middle of
    # "Twenty-one" instead of failing to match at all -- found live, the day
    # this register reached its twenty-first finding (`W-21`, itself found
    # by a different regex making the same `\w+`-versus-hyphen mistake).
    claimed = re.search(
        r"([\w-]+) findings: ([\w-]+) High \(([^)]*)\), ([\w-]+) Medium \(([^)]*)\), "
        r"([\w-]+) Low \(([^)]*)\)\.\s*\*\*([\w-]+) are\s*fixed\*\*",
        flat,
    )
    if not claimed:
        print(
            "::error file=spec/audit.md::the fixed-form summary sentence was not "
            "found — did its wording change? Update the sentence and this check "
            "together, rather than deleting one of them."
        )
        return 1
    total_w, high_w, high_ids, med_w, med_ids, low_w, low_ids, fixed_w = claimed.groups()

    def num(word: str) -> int | None:
        return int(word) if word.isdigit() else words.get(word.lower())

    bad = 0
    for label, said, actual in (
        ("total", num(total_w), len(heads)),
        ("High", num(high_w), len(by_sev["High"])),
        ("Medium", num(med_w), len(by_sev["Medium"])),
        ("Low", num(low_w), len(by_sev["Low"])),
        ("fixed", num(fixed_w), fixed),
    ):
        if said != actual:
            print(f"::error file=spec/audit.md::{label}: the paragraph says {said}, "
                  f"the headings say {actual}")
            bad = 1
    # The parenthesised lists must name exactly the findings at that severity.
    for severity, listed in (("High", high_ids), ("Medium", med_ids), ("Low", low_ids)):
        named = set(re.findall(r"W-\d+", listed))
        have = set(by_sev[severity])
        if named != have:
            print(f"::error file=spec/audit.md::{severity}: paragraph names "
                  f"{sorted(named)}, headings say {sorted(have)}")
            bad = 1
    if not bad:
        print(f"spec/audit.md: {len(heads)} findings, {fixed} fixed — the paragraph agrees")
    return bad


# --------------------------------------------------------------------------
# The persistence audit register counts itself
# --------------------------------------------------------------------------


def check_database_audit_summary() -> int:
    """`spec/databases/audit.md`'s counts agree with its own headings (`W-25`).

    The other two registers were checked and this one was not. A heading whose
    severity or status cannot be read fails too, so that a finding cannot drop
    out of the count by being written differently.
    """
    name = "spec/databases/audit.md"
    text = (ROOT / name).read_text()
    every = re.findall(r"^### (D-\d+)\b", text, re.MULTILINE)
    heads = re.findall(
        r"^### (D-\d+) — .*? — \*\*(High|Medium|Low), ([^*]+)\*\*",
        text, re.MULTILINE,
    )
    unread = sorted(set(every) - {ident for ident, _, _ in heads})
    if not heads or unread:
        print(f"::error file={name}::headings without a readable severity and status: {unread}")
        return 1
    claimed = re.search(
        r"\*\*(\d+) findings: (\d+) High, (\d+) Medium, (\d+) Low\. (\d+) fixed, "
        r"(\d+) closed by decision, (\d+) open\.\*\*",
        re.sub(r"\s+", " ", text),
    )
    if not claimed:
        print(f"::error file={name}::the fixed-form summary sentence was not found")
        return 1
    actual = [len(heads)]
    actual += [sum(sev == s for _, sev, _ in heads) for s in ("High", "Medium", "Low")]
    actual += [
        sum(status.startswith(s) for _, _, status in heads)
        for s in ("fixed", "closed", "open")
    ]
    said = [int(n) for n in claimed.groups()]
    if said != actual or sum(actual[4:]) != actual[0]:
        print(f"::error file={name}::summary says {said}, the headings say {actual}")
        return 1
    print(f"{name}: {actual[0]} findings, {actual[6]} open — summary agrees")
    return 0


# --------------------------------------------------------------------------
# Agent-facing files stay small enough to be read whole
# --------------------------------------------------------------------------

AGENT_FILE_LIMIT = 40 * 1024


def check_agent_file_sizes() -> int:
    """`CLAUDE.md`, `AGENTS.md`, and `agents/*.md` stay under 40 kB each.

    These are the files an agent loads before it knows what the task is, so
    their cost is paid on every session whether or not they turn out to be
    relevant. A guide that grows past skimming length stops being read, and an
    unread guide is worse than a missing one -- it looks like coverage.

    40 kB is roughly ten thousand tokens: large enough for a topic guide with
    its reasoning intact, small enough that four of them still leave room to
    work. When one approaches the limit, the answer is to move a topic into its
    own guide under `agents/`, not to delete the reasoning -- `W0.2` makes these
    descriptive, and the description that survives trimming is usually the
    *what*, while the *why* is the half that was worth keeping.
    """
    bad = 0
    # `AGENTS.md` is a file and keeps its uppercase name; `agents/` is a
    # directory and does not (`AG1`, `AG2`). The directory is asserted to exist
    # rather than globbed hopefully: this line read `ROOT / "AGENTS"` after the
    # rename, which still resolves on a case-insensitive filesystem and finds
    # **nothing** on the Linux runner -- so the check would have quietly fallen
    # to two files and reported success. `AG4`.
    guides = ROOT / "agents"
    if not guides.is_dir():
        print(f"::error::{guides.relative_to(ROOT)}/ does not exist; this check "
              f"would silently cover only the two root files")
        return 1
    files = [ROOT / "CLAUDE.md", ROOT / "AGENTS.md", *sorted(guides.glob("*.md"))]
    if len(files) < 3:
        print(f"::error::only {len(files)} agent-facing files found; expected the "
              f"two root files plus the guides in {guides.relative_to(ROOT)}/")
        return 1
    largest = 0
    for f in files:
        size = len(f.read_bytes())
        largest = max(largest, size)
        if size > AGENT_FILE_LIMIT:
            print(
                f"::error file={f.relative_to(ROOT)}::{size} bytes, over the "
                f"{AGENT_FILE_LIMIT}-byte budget for agent-facing files; "
                f"split a topic into its own agents/ guide"
            )
            bad = 1
    if not bad:
        print(
            f"{len(files)} agent-facing files, largest {largest} bytes "
            f"({largest * 100 // AGENT_FILE_LIMIT}% of the 40 kB budget)"
        )
    return bad


# --------------------------------------------------------------------------
# A requirement cannot be both satisfied and described as unverified
# --------------------------------------------------------------------------

# Phrases that assert, in a requirement's own definition, that nothing checks
# it. Deliberately short and literal: this reports a contradiction between two
# files, so a loose match would be noise rather than a finding.
UNVERIFIED = (
    "**not verified.**",
    "nothing in this repository exercises",
    "nothing exercises",
    "has not been demonstrated",
    "no test in this repository",
    "no such chain exists",
)


def check_exclusive_level_claims() -> int:
    """No document may call a crate the only one with a store, or at a level,
    once the matrix has two (`W0.40`).

    `check_levels` compares each stated level with the matrix, and a sentence
    such as "the only crate with a `Store`" states no level at all. Nine files
    went on saying it after `openehr-postgresql` reached **Verified**
    (`spec/audit.md` **W-28**).

    The patterns are literal and few. They catch the wordings that went stale,
    not every way of saying "only"; a sentence about the past ("was the only")
    is left alone.
    """
    holders = sorted(c for c, level in owned_levels().items() if level in ("Store", "Verified"))
    if len(holders) < 2:
        print("at most one crate has a store: exclusive claims are not checked")
        return 0
    # `tasks.md` quotes the stale sentences it asks someone to fix.
    sources: list[tuple[str, str]] = [
        (rel, text) for rel, text in documents(include_historical=False) if rel != "tasks.md"
    ]
    # Rustdoc and its comments reach docs.rs readers too.
    for source in sorted(ROOT.glob("openehr*/src/**/*.rs")):
        sources.append((source.relative_to(ROOT).as_posix(), source.read_text()))

    bad = 0
    for rel, text in sources:
        # Comment markers, emphasis, and line wraps are not part of the claim.
        flat = re.sub(r"^[ \t]*//[/!]? ?", "", text, flags=re.MULTILINE)
        flat = re.sub(r"\s+", " ", re.sub(r"[*`]", "", flat))
        for pattern in EXCLUSIVE:
            for m in re.finditer(pattern, flat, re.IGNORECASE):
                if flat[: m.start()].lower().endswith("was the "):
                    continue
                print(f"::error file={rel}::says {m.group(0)!r}, and {LEVELS_OWNER} "
                      f"has {len(holders)} crates with a store: {', '.join(holders)}")
                bad = 1
    if not bad:
        print(f"no document calls one of the {len(holders)} crates with a store the only one")
    return bad


# Matched against text with emphasis and backticks removed.
EXCLUSIVE = (
    r"\bonly (?:crate|one|engine|dialect)(?: here)? (?:with a store|at (?:this level|verified|store))\b",
    r"\bonly openehr-[a-z]+ (?:also )?(?:has a store|may claim verified|is (?:at )?verified)\b",
    r"\bonly verified (?:store|crate|engine)\b",
    r"\bonly one store exists\b",
    r"\bopenehr-[a-z]+ is at verified\. every other crate is at\b",
)


def check_unverified_claims() -> int:
    """A requirement marked satisfied in a matrix must not call itself unverified.

    `db:H5.4` said "**Not verified.** Nothing in this repository exercises
    concurrent writers" while `databases/conformance-matrix.md` marked it `•`
    and `openehr-sqlite/tests/concurrency.rs` had been driving it since
    2026-08-01. The gap was closed and four documents went on describing it as
    open — one of them a normative requirement.

    That is `W0.3` pointed the other way. Overclaiming is the dangerous
    direction and the one the register is mostly about; underclaiming is the
    quiet one, and it costs the same way — a reader redoes work that exists, or
    distrusts a guarantee that holds. `spec/audit.md` **W-17**.
    """
    bad = 0
    checked = 0
    for matrix, spec_dir in (
        ("spec/databases/conformance-matrix.md", "spec/databases"),
        ("openehr/spec/conformance-matrix.md", "openehr/spec"),
    ):
        satisfied = set()
        for line in (ROOT / matrix).read_text().splitlines():
            if not line.startswith("|"):
                continue
            cells = [c.strip() for c in line.split("|")]
            if len(cells) > 2 and any(c == "\u2022" for c in cells[2:-1]):
                satisfied |= set(re.findall(r"`([A-Z]+[0-9]*\.[0-9]+[a-z]?)`", cells[1]))

        for path in sorted((ROOT / spec_dir).glob("*.md")):
            if path.name in ("conformance-matrix.md", "audit.md", "index.md"):
                continue
            text = path.read_text()
            # Each requirement runs from its own bullet to the next one.
            starts = [
                (m.group(1), m.start())
                for m in re.finditer(r"^- \*\*([A-Z]+[0-9]*\.[0-9]+[a-z]?)\*\*", text, re.M)
            ]
            for i, (ident, start) in enumerate(starts):
                if ident not in satisfied:
                    continue
                checked += 1
                end = starts[i + 1][1] if i + 1 < len(starts) else len(text)
                body = text[start:end].lower()
                for phrase in UNVERIFIED:
                    if phrase in body:
                        line_no = text[:start].count("\n") + 1
                        print(
                            f"::error file={path.relative_to(ROOT)},line={line_no}::"
                            f"{ident} is marked satisfied in {matrix} and its own "
                            f"definition says {phrase!r}"
                        )
                        bad = 1
                        break
    if not bad:
        print(f"{checked} satisfied requirements, none of which calls itself unverified")
    return bad


# A denial right beside the requirement it denies: "Not implemented (`X1.2`)",
# "(`X1.2`, unimplemented)". Matched on text with emphasis and wraps removed.
DENIAL = r"(?:not implemented|unimplemented)"
CITED = r"`(?:(db|lib):)?([A-Z]+[0-9]*\.[0-9]+[a-z]?)`"


def check_denied_requirements() -> int:
    """No document may call a satisfied requirement not implemented (`W-34`).

    `check_unverified_claims` reads a requirement's own definition. The
    compliance mapping and `PHI.md` are other documents, and both said read
    auditing was "not implemented (`PR12.5`)" months after the matrix marked it
    satisfied.

    Only a denial touching the id counts. "`K15.5` | not implemented" in a table
    of several ids, or a sentence that mentions both, is left alone.
    """
    satisfied: dict[str, set[str]] = {}
    for prefix, matrix in (
        ("db", "spec/databases/conformance-matrix.md"),
        ("lib", "openehr/spec/conformance-matrix.md"),
    ):
        found: set[str] = set()
        for line in (ROOT / matrix).read_text().splitlines():
            cells = [c.strip() for c in line.split("|")]
            if line.startswith("|") and any(c == "•" for c in cells[2:-1]):
                found |= set(re.findall(r"\b([A-Z]+[0-9]*\.[0-9]+[a-z]?)\b", cells[1]))
        satisfied[prefix] = found

    sources = [
        (rel, text) for rel, text in documents(include_historical=False)
        # The task list quotes the sentences it asks someone to fix.
        if rel != "tasks.md" and not rel.endswith("conformance-matrix.md")
    ]
    for directory in sorted(ROOT.glob("openehr*/")):
        for source in rust_sources(directory):
            sources.append((source.relative_to(ROOT).as_posix(), source.read_text()))

    bad = 0
    for rel, text in sources:
        flat = re.sub(r"^[ \t]*//[/!]? ?", "", text, flags=re.MULTILINE)
        flat = re.sub(r"\s+", " ", flat.replace("*", ""))
        for pattern in (rf"{DENIAL} \({CITED}", rf"\({CITED},? (?:row: )?{DENIAL}"):
            for m in re.finditer(pattern, flat, re.IGNORECASE):
                owner = m.group(1) or ("lib" if rel.startswith("openehr/") else "db")
                if m.group(2) in satisfied[owner]:
                    print(f"::error file={rel}::says {m.group(0)!r}, and the {owner} "
                          "conformance matrix marks it satisfied (W-34)")
                    bad = 1
    if not bad:
        print("no document calls a satisfied requirement not implemented")
    return bad


# Database client crates. A Dialect- or Schema-level crate declaring one
# implies a capability it does not have (`db:W16.4`).
DRIVERS = {
    "sqlx", "postgres", "tokio-postgres", "postgres-types", "deadpool-postgres",
    "bb8-postgres", "r2d2_postgres", "mysql", "mysql_async", "mysql_common",
    "tiberius", "oracle", "sibyl", "rusqlite", "libsqlite3-sys", "sqlite",
    "diesel", "sea-orm", "odbc-api", "duckdb",
}


def check_driver_dependencies() -> int:
    """`db:W16.4`: a crate declares only the drivers it uses.

    The matrix marked it `?` -- "true by inspection ... not asserted by a
    dedicated check" -- and the PostgreSQL annex went on saying "no driver is
    depended on" for three months after the crate took one on, which no check
    would have noticed either way. A crate below Store (`Dialect`, `Schema`)
    may declare no driver in `[dependencies]`; a store crate must name each
    driver it declares somewhere in `src/`. Dev-dependencies are not read: a
    test may drive a real engine without the crate claiming to.
    """
    bad = 0
    checked = 0
    for crate, level in sorted(owned_levels().items()):
        manifest = (ROOT / crate / "Cargo.toml").read_text()
        deps = manifest.split("\n[dependencies]\n", 1)
        if len(deps) < 2:
            continue
        section = deps[1].split("\n[", 1)[0]
        declared = {
            m.group(1)
            for m in re.finditer(r"^([A-Za-z0-9_-]+)\s*=", section, re.M)
            if m.group(1) in DRIVERS
        }
        checked += 1
        if level in ("Dialect", "Schema"):
            for name in sorted(declared):
                print(f"::error file={crate}/Cargo.toml::{crate} is at {level} and declares "
                      f"the driver {name!r}; a crate with no Store depends on no driver (db:W16.4)")
                bad = 1
            continue
        src = "\n".join(p.read_text() for p in sorted((ROOT / crate / "src").rglob("*.rs")))
        for name in sorted(declared):
            if f"{name.replace('-', '_')}::" not in src:
                print(f"::error file={crate}/Cargo.toml::{crate} declares the driver "
                      f"{name!r} and nothing in src/ uses it (db:W16.4)")
                bad = 1
    if not bad:
        print(f"{checked} engine crates declare only the drivers they use")
    return bad


# The engine each crate's description must name (`db:W16.3`).
ENGINE_NAMES = {
    "openehr-sqlite": "SQLite",
    "openehr-postgresql": "PostgreSQL",
    "openehr-mysql": "MySQL",
    "openehr-mariadb": "MariaDB",
    "openehr-mssql": "SQL Server",
    "openehr-oracle": "Oracle",
}


def check_crate_descriptions() -> int:
    """`db:W16.3`: a description names its engine and does not overclaim.

    The matrix marked it `?`, true by inspection. A crate's `description` is
    what crates.io shows first, and `W-01` was a crate whose name and output
    named different engines. Each engine crate's description must name the
    engine this table gives it; a crate below Store (per the matrix) must say
    "schema" and must not say "store"; a store crate must say "store".
    """
    bad = 0
    levels = owned_levels()
    if set(ENGINE_NAMES) != set(levels):
        print(f"::error file=scripts/check-docs.py::ENGINE_NAMES covers {sorted(ENGINE_NAMES)}, "
              f"the matrix levels {sorted(levels)}")
        return 1
    for crate, level in sorted(levels.items()):
        m = re.search(r'^description\s*=\s*"([^"]*)"', (ROOT / crate / "Cargo.toml").read_text(), re.M)
        if not m:
            print(f"::error file={crate}/Cargo.toml::no description")
            bad = 1
            continue
        claim = m.group(1).split(". ", 1)[0]
        problems = []
        if ENGINE_NAMES[crate] not in claim:
            problems.append(f"does not name {ENGINE_NAMES[crate]}")
        says_store = re.search(r"\bstore\b", claim, re.I)
        if level in ("Dialect", "Schema"):
            if says_store:
                problems.append(f"says 'store' at {level}")
            if not re.search(r"\bschema\b", claim, re.I):
                problems.append("does not say 'schema'")
        elif not says_store:
            problems.append(f"does not say 'store' at {level}")
        for p in problems:
            print(f"::error file={crate}/Cargo.toml::description {p} (db:W16.3): {claim!r}")
            bad = 1
    if not bad:
        print(f"{len(levels)} engine crate descriptions name their engine and claim no more than their level")
    return bad


# What `db:S1.7` keeps out of the core: a web framework, an HTTP client or
# server, an async runtime.
SERVICE_CRATES = {
    "axum", "hyper", "tower", "tower-http", "actix-web", "warp", "rocket",
    "poem", "salvo", "reqwest", "ureq", "http", "tokio", "async-std", "smol",
}


def check_core_has_no_service_dependencies() -> int:
    """`db:S1.7`: the core declares no HTTP dependency and no async runtime;
    `db:S1.12`: no engine crate below Store implements `Store`.

    Both were `?` in the matrix, checked by hand. This reads **direct**
    `[dependencies]` only: `openehr-postgresql`'s `postgres` client brings tokio
    transitively, declared as the annex's `M14.2` (`db:D-52`, fixed), and not
    something a manifest line shows.
    """
    bad = 0
    core = ["openehr", "openehr-store", *sorted(owned_levels())]
    for crate in core:
        manifest = (ROOT / crate / "Cargo.toml").read_text()
        deps = manifest.split("\n[dependencies]\n", 1)
        section = deps[1].split("\n[", 1)[0] if len(deps) > 1 else ""
        for m in re.finditer(r"^([A-Za-z0-9_-]+)\s*=", section, re.M):
            if m.group(1) in SERVICE_CRATES:
                print(f"::error file={crate}/Cargo.toml::the core crate {crate} declares "
                      f"{m.group(1)!r}; the core has no HTTP dependency or async runtime (db:S1.7)")
                bad = 1
    for crate, level in sorted(owned_levels().items()):
        if level not in ("Dialect", "Schema"):
            continue
        for path in sorted((ROOT / crate / "src").rglob("*.rs")):
            if re.search(r"\bimpl\b[^{]*\bStore\s+for\b", path.read_text()):
                print(f"::error file={path.relative_to(ROOT)}::{crate} is at {level} and "
                      f"implements Store; below Store there is no store (db:S1.12)")
                bad = 1
    if not bad:
        print(f"{len(core)} core crates declare no service dependency; no crate below Store implements Store")
    return bad


# Topic documents in spec/databases/ that number requirements their own way
# (AD<n>, L<n>, U<n>). `db:D-53`, open: the first is normative and departs
# from `C0.4`; the other two are withdrawn.
OWN_ID_SCHEME = {
    "spec/databases/search-adjuncts.md",
    "spec/databases/locale-accent-folding.md",
    "spec/databases/unbounded-string-search-must-have-bounded-adjunct-and-checksum-adjunct.md",
}


def check_requirement_id_form() -> int:
    """`db:C0.4`: a requirement id is `<prefix><section>.<ordinal>[<suffix>]`.

    The matrix marked it `?`: "a malformed one would not be flagged as
    malformed -- it would simply not match the regex every other check uses",
    and drop out of every count silently. Every bold bullet that opens like an
    id (letters then a digit) in a numbered section or a dialect annex must
    have the full form. The topic documents with their own scheme are named in
    `OWN_ID_SCHEME`, and must still exist.
    """
    form = re.compile(r"^[A-Z]+[0-9]+\.[0-9]+[a-z]?$")
    looks = re.compile(r"^[A-Z]{1,3}[0-9]")
    paths = sorted((ROOT / "spec/databases").glob("*.md")) + sorted(ROOT.glob("openehr-*/spec/14-*.md"))
    bad = 0
    checked = 0
    for path in paths:
        rel = path.relative_to(ROOT).as_posix()
        if rel in OWN_ID_SCHEME:
            continue
        for line_no, line in enumerate(path.read_text().splitlines(), 1):
            m = re.match(r"^- \*\*`?([^*` ]+)", line)
            if not m or not looks.match(m.group(1)):
                continue
            checked += 1
            if not form.match(m.group(1)):
                print(f"::error file={rel},line={line_no}::{m.group(1)!r} is not "
                      f"<prefix><section>.<ordinal>[<suffix>] (db:C0.4)")
                bad = 1
    for rel in sorted(OWN_ID_SCHEME):
        if not (ROOT / rel).exists():
            print(f"::error file=scripts/check-docs.py::OWN_ID_SCHEME names {rel}, which is gone")
            bad = 1
    if not bad:
        print(f"{checked} requirement ids have C0.4's form; {len(OWN_ID_SCHEME)} topic documents excepted (db:D-53)")
    return bad


def check_ignored_tests_are_tracked() -> int:
    """`db:T11.14`: an `#[ignore]`d test has a conformance-matrix entry.

    The matrix called it "vacuously true -- no test in any database crate is
    currently `#[ignore]`d" while 44 were: `openehr-postgresql`'s live-server
    tests, run by `scripts/verify-store.sh` in CI. Every file in an engine
    crate or `openehr-store` holding an `#[ignore]` must be named in the
    databases matrix, and every ignore must say why (`#[ignore = "..."]`), so
    a new ignored test cannot arrive untracked.
    """
    matrix = (ROOT / "spec/databases/conformance-matrix.md").read_text()
    bad = 0
    files = 0
    tests = 0
    for crate in ["openehr-store", *sorted(owned_levels())]:
        for path in rust_sources(ROOT / crate):
            text = path.read_text()
            # Attribute lines only: comments here say "`#[ignore]`d" too.
            ignores = re.findall(r"^\s*#\[ignore\b([^\]]*)\]", text, re.M)
            if not ignores:
                continue
            rel = path.relative_to(ROOT).as_posix()
            files += 1
            tests += len(ignores)
            if rel not in matrix:
                print(f"::error file={rel}::{len(ignores)} #[ignore]d test(s) here and "
                      f"spec/databases/conformance-matrix.md does not name this file (db:T11.14)")
                bad = 1
            if any(not re.match(r'\s*=\s*"[^"]+"', reason) for reason in ignores):
                print(f"::error file={rel}::an #[ignore] without a reason (db:T11.14)")
                bad = 1
    if not bad:
        print(f"{tests} ignored tests in {files} files, each file named in the databases matrix")
    return bad


def check_requirement_ids_unique() -> int:
    """`db:C0.5`: an identifier is never reused.

    The checkable half: every requirement id the database spec defines (a
    bold bullet in `spec/databases/`) is defined once, and so is every
    dialect departure `M14.x`, which the six annexes allocate from one
    sequence. A dialect annex citing a core id in a bold bullet (`- **T11.2**
    is satisfied`) cites it; it does not define it. That an id is never
    renumbered needs history, and is not checked here.
    """
    seen: dict[str, str] = {}
    bad = 0
    # The id ends the bold run or starts a longer one: "- **M14.1 amends M3.29.**".
    pattern = re.compile(r"^- \*\*`?([A-Z]+[0-9]+\.[0-9]+[a-z]?)`?(?:\*\*| )", re.M)
    core = sorted((ROOT / "spec/databases").glob("*.md"))
    annexes = sorted(ROOT.glob("openehr-*/spec/14-*.md"))
    for path in core + annexes:
        rel = path.relative_to(ROOT).as_posix()
        if rel.endswith(("audit.md", "conformance-matrix.md", "index.md")):
            continue
        text = path.read_text()
        for m in pattern.finditer(text):
            ident = m.group(1)
            if path in annexes and not ident.startswith("M14."):
                continue
            where = f"{rel}:{text[: m.start()].count(chr(10)) + 1}"
            if ident in seen:
                print(f"::error file={rel}::{ident} is defined here and at {seen[ident]}; "
                      f"an id is never reused (db:C0.5)")
                bad = 1
            else:
                seen[ident] = where
    if not bad:
        departures = sum(1 for i in seen if i.startswith("M14."))
        print(f"{len(seen)} requirement ids defined once each, {departures} of them dialect departures")
    return bad


def check_cited_ids_exist() -> int:
    """`db:C0.5`: a cited requirement id resolves, to a requirement or to its
    withdrawal.

    `M14.9` and `M14.16` were cited as holding a conclusion and had never been
    written (`W-45`). An id is defined by a bold bullet, a heading, or a row of
    a table in a specification document -- which is how a withdrawn number is
    kept. The registers and matrices are not sources of definitions, and the
    registers, which quote wrong ids, are not checked. A line with `→` is
    showing how an id splits.
    """
    ident = r"[A-Z]+[0-9]+\.[0-9]+[a-z]?"
    paths = sorted(
        p for pattern in ("spec/**/*.md", "*/spec/**/*.md")
        for p in ROOT.glob(pattern)
        if p.name not in ("audit.md", "conformance-matrix.md")
    )
    defined: set[str] = set()
    for path in paths:
        for line in path.read_text().splitlines():
            m = re.match(rf"\s*(?:- \*\*|#+ |\*\*)`?({ident})", line)
            if m:
                defined.add(m.group(1))
            if line.startswith("|"):
                defined.update(re.findall(rf"`({ident})`", line.split("|")[1]))
    bad = 0
    checked = 0
    for path in paths:
        rel = path.relative_to(ROOT).as_posix()
        for line_no, line in enumerate(path.read_text().splitlines(), 1):
            if "→" in line:
                continue
            for cited in re.findall(rf"`(?:(?:db|lib):)?({ident})`", line):
                checked += 1
                if cited not in defined:
                    print(f"::error file={rel},line={line_no}::{cited} is cited and "
                          f"defined nowhere (db:C0.5)")
                    bad = 1
    if not bad:
        print(f"{checked} citations in the specifications resolve")
    return bad


def check_ambiguous_ids_qualified() -> int:
    """`db:C0.7`, `W0.5`: an id both spec trees allocate is cited qualified.

    `openehr/spec/` and `spec/databases/` allocate the same prefixes with
    different meanings -- `lib:S1.4` (no Archetype Model, withdrawn) and
    `db:S1.4` (declare an engine floor) are unrelated. In a document shared
    by both trees, a bare citation of an id the two both define could mean
    either; 23 such citations were found and qualified on 2026-12-14. Inside
    a spec tree, a bare id means that tree's, and is not read here.
    """
    pattern = re.compile(r"^- \*\*`?([A-Z]+[0-9]+\.[0-9]+[a-z]?)`?(?:\*\*| )", re.M)

    def defined(tree: str) -> set[str]:
        out: set[str] = set()
        for path in (ROOT / tree).glob("*.md"):
            if path.name not in ("audit.md", "conformance-matrix.md", "index.md"):
                out |= set(pattern.findall(path.read_text()))
        return out

    both = defined("openehr/spec") & defined("spec/databases")
    shared = [ROOT / name for name in ("CLAUDE.md", "AGENTS.md", "README.md", "RFC.md",
                                       "INSTALL.md", "CONTRIBUTING.md")]
    shared += sorted((ROOT / "agents").glob("*.md"))
    bad = 0
    for path in shared:
        if not path.exists():
            continue
        rel = path.relative_to(ROOT).as_posix()
        for line_no, line in enumerate(path.read_text().splitlines(), 1):
            for m in re.finditer(r"(?<![:\w.])([A-Z]+[0-9]+\.[0-9]+[a-z]?)\b", line):
                if m.group(1) in both:
                    print(f"::error file={rel},line={line_no}::{m.group(1)} is defined in both "
                          f"openehr/spec/ and spec/databases/; cite it as lib:{m.group(1)} or "
                          f"db:{m.group(1)} (db:C0.7)")
                    bad = 1
    if not bad:
        print(f"{len(both)} ids both spec trees define; every citation in the shared documents is qualified")
    return bad


def check_axa_route_table() -> int:
    """`openehr-axa`'s README route table names every route the service
    registers, and no route it does not.

    `POST /openehr/v1/query/aql` was registered and missing from the table
    until 2026-12-14, so the README never said the service runs queries. The
    routes are read from the controllers (`.prefix(...)`, then `.add(path,
    get(..).put(..))`); a table row's path may start with `…`, matched as a
    suffix, and its query string is ignored.
    """
    registered: set[tuple[str, str]] = set()
    for path in sorted((ROOT / "openehr-axa/src/controllers").glob("*.rs")):
        text = path.read_text()
        prefix = ""
        for m in re.finditer(r'\.prefix\("([^"]+)"\)|\.add\("([^"]+)",\s*([^\n]+?)\)\s*$', text, re.M):
            if m.group(1) is not None:
                prefix = m.group(1)
                continue
            route = prefix + ("" if m.group(2) == "/" else m.group(2))
            for method in re.findall(r"\b(get|post|put|delete|patch)\(", m.group(3)):
                registered.add((method.upper(), route))
    rows = re.findall(r"^\| `(GET|POST|PUT|DELETE|PATCH)` \| `([^`]+)` \|",
                      (ROOT / "openehr-axa/README.md").read_text(), re.M)
    documented = [(method, path.split("?", 1)[0]) for method, path in rows]

    def matches(row: tuple[str, str], route: tuple[str, str]) -> bool:
        method, path = row
        if method != route[0]:
            return False
        return route[1].endswith(path[1:]) if path.startswith("…") else route[1] == path

    bad = 0
    for route in sorted(registered):
        if not any(matches(row, route) for row in documented):
            print(f"::error file=openehr-axa/README.md::{route[0]} {route[1]} is registered "
                  f"and missing from the route table")
            bad = 1
    for row in documented:
        if not any(matches(row, route) for route in registered):
            print(f"::error file=openehr-axa/README.md::the route table lists {row[0]} {row[1]}, "
                  f"which no controller registers")
            bad = 1
    if not registered:
        print("::error file=scripts/check-docs.py::read no routes from openehr-axa's controllers")
        bad = 1
    if not bad:
        print(f"{len(registered)} openehr-axa routes, each in the README's route table")
    return bad


def check_closed_findings_called_open() -> int:
    """A finding the library register closed must not be called open.

    `CLAUDE.md` said "AQL here cannot parse a negative number ... open as
    `lib:A-27`" months after `A-27` was fixed, and told every agent reading
    it not to touch the code that fixed it. `check_unverified_claims` guards
    a satisfied *requirement* that calls itself unverified; this guards a
    closed *finding* cited, in the same sentence, beside the word "open" --
    the same `W-17` underclaim, one level over. A sentence, not a line: "fixed
    (`lib:A-100`). Left open: the unknown-key decision" is about something else.
    The registers themselves and the changelogs, which record history, are not
    read.
    """
    closed = set()
    for line in (ROOT / "openehr/spec/audit.md").read_text().splitlines():
        m = re.match(r"^\| (A-\d+) \| (High|Medium|Low) \|", line)
        if m:
            status = line.strip().strip("|").split("|")[-1]
            if "**fixed**" in status or "**classified**" in status:
                closed.add("lib:" + m.group(1))
    # The database register states status in each heading: "### D-02 — ... —
    # **Medium, fixed**". "partially fixed" is not closed. The workspace
    # register's bare `W-NN` is not read: those ids name a lesson as often as
    # a defect ("reads as still open (**W-17**)").
    for line in (ROOT / "spec/databases/audit.md").read_text().splitlines():
        m = re.match(r"^#{2,3} (D-\d+) .*\*\*\w+, ([^*]+)\*\*", line)
        if m and m.group(2).strip().lower().startswith(("fixed", "classified", "closed")):
            closed.add("db:" + m.group(1))
    bad = 0
    cited = 0
    for rel, text in documents():
        if rel.endswith("audit.md") or "changelog" in rel.lower():
            continue
        for line_no, line in enumerate(text.splitlines(), 1):
            for sentence in re.split(r"\.\s", line):
                ids = [i for i in re.findall(r"\b(?:lib:A|db:D)-\d+\b", sentence) if i in closed]
                cited += len(ids)
                # "open-source" is not a status.
                if ids and re.search(r"\bopen\b(?![- ]source)", sentence, re.I):
                    print(
                        f"::error file={rel},line={line_no}::{', '.join(ids)} is closed in "
                        f"its register and this sentence calls it open: {sentence.strip()!r}"
                    )
                    bad = 1
    if not bad:
        print(f"{cited} citations of closed library and database findings, none called open")
    return bad


# --------------------------------------------------------------------------
# Code changed since the last release means the changelog says so
# --------------------------------------------------------------------------


def check_changelog_is_current() -> int:
    """If library code changed since the last release, `CHANGELOG.md` says so.

    Two `pub fn` signatures in `openehr-store::conformance` changed after 0.5.0
    went out and the changelog said nothing, which nobody would have noticed
    until somebody upgraded and wondered. Found by being asked whether tasks
    were being tracked, and looking — which is not a method.

    The release commits are found by their message rather than by a tag,
    because the tags in this repository are stale and use two naming schemes
    (`v0.2.0` and `openehr-v0.3.0`) and nothing was tagged for 0.4.0 or 0.5.0.
    Tagging is worth fixing; this check does not wait for it.
    """
    import subprocess

    def git(*args: str) -> tuple[int, str, str]:
        result = subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, check=False
        )
        return result.returncode, result.stdout.strip(), result.stderr.strip()

    code, release, err = git(
        "log", "--format=%H", "-1", "--grep=^Record that .* is published"
    )
    if code != 0:
        print(f"::error::git log failed ({code}): {err}")
        return 1
    if not release:
        print(
            "::warning::no `Record that X is published` commit found, so this "
            "check cannot tell what has shipped. It is not asserting anything."
        )
        return 0

    # Compare the release to the working tree, including new files Git
    # does not yet track. A move out of src/ also removes library code.
    tracked = subprocess.check_output(
        ["git", "diff", "--name-only", "--no-renames", "-z", release, "--"],
        cwd=ROOT, text=True,
    )
    new = subprocess.check_output(
        ["git", "ls-files", "--others", "--exclude-standard", "-z", "--", "*/src/*.rs"],
        cwd=ROOT, text=True,
    )
    changed = sorted({
        f for f in (tracked + new).split("\0")
        if f.endswith(".rs") and "/src/" in f and not f.startswith("openehr-axa/")
    })
    if not changed:
        print("no library source changed since the last release")
        return 0

    top = re.search(r"^## (.+)$", (ROOT / "CHANGELOG.md").read_text(), re.M)
    heading = top.group(1).strip() if top else ""
    live, local = versions()
    # Two acceptable states, and the second was a false positive until the
    # moment 0.6.0 was staged: either the changes are unreleased, or a release
    # has been **cut and not yet published**, in which case the newest heading
    # is the staged local version. `agents/publishing.md` is what distinguishes
    # them, exactly as it does for the manifests.
    if heading.lower().startswith("unreleased"):
        print(f"{len(changed)} source files changed since the last release; CHANGELOG says Unreleased")
        return 0
    if local != live and heading.split("—")[0].strip() == local:
        print(f"{len(changed)} source files changed; CHANGELOG heads at {local}, staged for release")
        return 0
    print(
        f"::error file=CHANGELOG.md::{len(changed)} library source files have "
        f"changed since the last release ({', '.join(changed[:3])}"
        f"{'…' if len(changed) > 3 else ''}) and the newest heading is "
        f"{heading!r} — expected `Unreleased`, or {local!r} if a release is staged"
    )
    return 1


def check_released_findings_say_so() -> int:
    """No register calls a finding "not released" once a release has carried it.

    A fix is written up before it ships, so its entry ends "not released", and
    nothing brought anyone back to it. Sixty-four entries said so on
    2026-12-24, of fixes up to three weeks and four releases old (`W-35`).

    A finding that already said it in the commit that recorded the last release
    has shipped, or its entry was not corrected in that commit. Either is wrong.
    """
    import subprocess

    registers = ("openehr/spec/audit.md", "spec/audit.md", "spec/databases/audit.md")

    def git(*args: str) -> tuple[int, str, str]:
        result = subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, check=False
        )
        return result.returncode, result.stdout, result.stderr.strip()

    def unreleased(text: str) -> dict[str, int]:
        """The findings whose row or section says "not released", by line."""
        found: dict[str, int] = {}
        section = ""
        for number, line in enumerate(text.splitlines(), 1):
            if head := re.match(r"#+ ([ADW]-\d+)\b", line):
                section = head.group(1)
            if re.search(r"\bnot released\b", line, re.IGNORECASE):
                row = re.match(r"\| ([ADW]-\d+) \|", line)
                found.setdefault(row.group(1) if row else section, number)
        return found

    code, release_out, err = git(
        "log", "--format=%H", "-1", "--grep=^Record that .* is published"
    )
    if code != 0:
        print(f"::error::git log failed ({code}): {err}")
        return 1
    release = release_out.strip()
    if not release:
        print("::warning::no release commit found; no register's release status is checked")
        return 0
    bad = 0
    for register in registers:
        show_code, show_out, show_err = git("show", f"{release}:{register}")
        if show_code != 0:
            print(f"::error::git show {release}:{register} failed ({show_code}): {show_err}")
            return 1
        then = unreleased(show_out)
        for finding, line in unreleased((ROOT / register).read_text()).items():
            if finding in then:
                print(
                    f"::error file={register},line={line}::{finding} says it is not "
                    "released, and said so when the last release was recorded; name "
                    "the release that carried it"
                )
                bad = 1
    if not bad:
        print("no register calls a released fix unreleased")
    return bad


def main() -> int:
    if "--buildable" in sys.argv:
        print(json.dumps(sorted(buildable_crates())))
        return 0
    fix = "--fix" in sys.argv
    f = facts()
    bad = (
        check_shared_blocks(fix)
        | check_levels()
        | check_versions()
        | check_dependency_snippets()
        | check_ci_jobs()
        | check_coverage_matrix()
        | check_review_guards(f)
        | check_dependabot_coverage()
        | check_audit_summary()
        | check_database_audit_summary()
        | check_agent_file_sizes()
        | check_unverified_claims()
        | check_denied_requirements()
        | check_closed_findings_called_open()
        | check_driver_dependencies()
        | check_crate_descriptions()
        | check_core_has_no_service_dependencies()
        | check_requirement_id_form()
        | check_ignored_tests_are_tracked()
        | check_requirement_ids_unique()
        | check_cited_ids_exist()
        | check_ambiguous_ids_qualified()
        | check_axa_route_table()
        | check_exclusive_level_claims()
        | check_changelog_is_current()
        | check_released_findings_say_so()
        | check_readme_fragments()
    )
    checked = 0
    seen: dict[str, int] = {pattern: 0 for _, pattern, _ in PATTERNS}

    for rel, text in documents():
        for fact, pattern, what in PATTERNS:
            want = f[fact]
            for m in re.finditer(pattern, text, re.IGNORECASE):
                checked += 1
                seen[pattern] += 1
                said = m.group(m.lastindex)
                got = int(said) if said.isdigit() else {v: k for k, v in WORDS.items()}.get(said.lower())
                if got != want:
                    line = text[: m.start()].count("\n") + 1
                    print(
                        f"::error file={rel},line={line}::{what} is {want} "
                        f"({WORDS.get(want, want)}), this says {said}: {m.group(0)!r}"
                    )
                    bad = 1

    # A pattern nobody matches describes a sentence that has been rewritten. It
    # is not an error -- prose is allowed to change -- but a silently dead check
    # is how this file would stop being worth running, so it is reported.
    for _, pattern, what in PATTERNS:
        if seen[pattern] == 0:
            print(f"::warning::no document matches {pattern!r} ({what}); the phrase moved or went away")

    if bad:
        print("::error::documentation disagrees with the tree; the tree is right")
        return 1

    print(
        f"{checked} count claims agree with the tree: "
        + ", ".join(f"{k}={v}" for k, v in sorted(f.items()))
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
