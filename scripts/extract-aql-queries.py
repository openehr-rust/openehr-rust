#!/usr/bin/env python3
"""Extract AQL queries from a checkout, one file per query, for
`openehr-aql check`. The record of what was run is
[`openehr/spec/aql_corpus.md`](../openehr/spec/aql_corpus.md).

    python3 -I scripts/extract-aql-queries.py adoc   <checkout> <out-dir>
    python3 -I scripts/extract-aql-queries.py source <checkout> <out-dir>
    python3 -I scripts/extract-aql-queries.py json   <checkout> <out-dir>
    (cd <out-dir> && openehr-aql check --json *.aql)

Prints the number of queries written. `<out-dir>` must be empty or absent,
and must be outside this tree: a corpus is read where it is, never vendored
(`CLAUDE.md`). Run it with `-I`, because `<checkout>` is untrusted input.

The three modes match three kinds of source, and each is deliberately
crude. A query is anything that starts with, or contains, `SELECT` and
`FROM`. An extraction artifact is therefore part of the result, and
`aql_corpus.md` classifies every refusal, artifacts included, rather than
this script guessing which ones to drop.

- `adoc`: every `----`-delimited block in an AsciiDoc file that holds
  `SELECT` and `FROM` (the AQL specification's examples). Named
  `<dir>__<file>__L<line>.aql` after its first line.
- `source`: every Java or Kotlin string literal (text blocks included),
  every quoted string in a JSON, YAML, Markdown or text file, and every CSV
  line that starts with `SELECT` and holds `FROM` (EHRbase and its SDK).
  Java's `\\"` and `\\n` are unescaped; other escapes are not, so a test of
  escapes reads as written in Java, not as the string the test builds.
  Numbered `00001.aql` and so on, each with a `.src` file naming where
  it came from. Order follows the file system, so the numbers are not stable
  across machines; the set of queries is.
- `json`: every distinct string value of a `q` or `aql` key, anywhere
  in a JSON document, that holds `select` (EHRbase's integration tests).
  Numbered `q0000.aql` and so on in order of the file each first
  appeared in, with `index.tsv` naming that file.
"""

import json
import os
import re
import sys
from pathlib import Path


def adoc(root: Path, out: Path) -> int:
    n = 0
    for f in sorted(root.rglob("*.adoc")):
        lines = f.read_text(errors="replace").split("\n")
        i = 0
        while i < len(lines):
            if re.fullmatch(r"-{4,}", lines[i].strip()):
                delim = lines[i].strip()
                j = i + 1
                while j < len(lines) and lines[j].strip() != delim:
                    j += 1
                body = "\n".join(lines[i + 1 : j])
                if re.search(r"\bSELECT\b", body, re.I) and re.search(r"\bFROM\b", body, re.I):
                    n += 1
                    (out / f"{f.parent.name}__{f.stem}__L{i + 2}.aql").write_text(body + "\n")
                i = j + 1
            else:
                i += 1
    return n


SOURCE_SUFFIXES = (".java", ".kt", ".sql", ".aql", ".txt", ".json", ".yml", ".yaml", ".csv", ".robot", ".md")


def source(root: Path, out: Path) -> int:
    n = 0
    for f in root.rglob("*"):
        if f.suffix not in SOURCE_SUFFIXES or not f.is_file():
            continue
        try:
            t = f.read_text(errors="replace")
        except OSError:
            continue
        if f.suffix in (".java", ".kt"):
            candidates = re.findall(r'"""\n(.*?)"""', t, re.S)
            candidates += re.findall(r'"((?:[^"\\\n]|\\.)*)"', t)
        elif f.suffix == ".csv":
            candidates = t.split("\n")
        else:
            candidates = re.findall(r'"((?:[^"\\]|\\.)*)"', t)
        for c in candidates:
            if re.match(r"\s*SELECT\b", c, re.I) and re.search(r"\bFROM\b", c, re.I):
                c = c.replace('\\"', '"').replace("\\n", "\n")
                n += 1
                (out / f"{n:05d}.aql").write_text(c)
                (out / f"{n:05d}.src").write_text(str(f.relative_to(root)))
    return n


def json_values(root: Path, out: Path) -> int:
    seen: dict[str, str] = {}

    def walk(v, where: str) -> None:
        if isinstance(v, dict):
            for k, x in v.items():
                if k in ("q", "aql") and isinstance(x, str) and "select" in x.lower():
                    seen.setdefault(x, where)
                else:
                    walk(x, where)
        elif isinstance(v, list):
            for x in v:
                walk(x, where)

    for dirpath, _, names in os.walk(root):
        for name in names:
            if name.endswith(".json"):
                p = os.path.join(dirpath, name)
                try:
                    with open(p, encoding="utf-8") as fh:
                        walk(json.load(fh), os.path.relpath(p, root))
                except (OSError, ValueError):
                    pass
    with open(out / "index.tsv", "w", encoding="utf-8") as ix:
        for i, (q, where) in enumerate(sorted(seen.items(), key=lambda t: t[1])):
            name = f"q{i:04d}.aql"
            (out / name).write_text(q)
            ix.write(f"{name}\t{where}\n")
    return len(seen)


MODES = {"adoc": adoc, "source": source, "json": json_values}


def main() -> int:
    if len(sys.argv) != 4 or sys.argv[1] not in MODES:
        print(__doc__.split("\n\n")[1], file=sys.stderr)
        return 2
    root, out = Path(sys.argv[2]), Path(sys.argv[3])
    if out.exists() and any(out.iterdir()):
        print(f"{out} is not empty", file=sys.stderr)
        return 2
    out.mkdir(parents=True, exist_ok=True)
    print(MODES[sys.argv[1]](root, out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
