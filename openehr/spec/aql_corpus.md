# External corpus runs — `openehr-aql check`

**Not normative, and not a gate.** The AQL counterpart of
[`corpus.md`](corpus.md), which runs real ADL through `am::cadl`, and
[`json_corpus.md`](json_corpus.md), which runs real canonical JSON through
`Composition` and `validate()`. This file runs queries other people wrote
through `aql::AqlQuery`'s parser and `check()`, using the `openehr-aql`
command (`FC4`). [`corpus-index.md`](corpus-index.md) maps a requirement
or finding id back to where it is cited here.

Until 2026-12-20 these runs were recorded only as the findings they
produced. That was seven findings (`A-154`–`A-158`, `A-160`, `A-163`),
each citing its corpus, and no record of what else the same runs refused or
why. This file is that record.

**Read the counts the way `openehr-aql check --json` reports them.**
**Clean** means the query parsed and `check()` found no path rooted at an
alias `FROM` does not bind (`Q12.14`). **Refused** means either step
returned an error. A refusal is not necessarily a defect, in the corpus or
here. Most refusals below are constructs the crate refuses by decision
(`Q12.9a`), templates with placeholders, or text the extractor picked up
that is not a query. Each one is classified by its reason, with the
reason's offset and quoted text stripped.

## How to run it

```sh
# Each corpus is read where it is. Never copy one into this tree (§Licence).
git clone https://github.com/ehrbase/integration-tests /some/where/it
git -C /some/where/it rev-parse HEAD             # record this with the run
python3 -I scripts/extract-aql-queries.py json /some/where/it /some/where/it-q
(cd openehr-aql && cargo build --release)
(cd /some/where/it-q && /path/to/openehr-aql/target/release/openehr-aql check --json *.aql)
```

[`scripts/extract-aql-queries.py`](../../scripts/extract-aql-queries.py)
has one mode per kind of source. Its module doc says what each mode takes
to be a query.

| Source | Mode | Where in the checkout |
| --- | --- | --- |
| `openEHR/specifications-QUERY` | `adoc` | `docs/` |
| `ehrbase/ehrbase` | `source` | the whole checkout |
| `ehrbase/openEHR_SDK` | `source` | the whole checkout (a full clone: a sparse one holds no Java) |
| `ehrbase/integration-tests` | `json` | the whole checkout |

## Licence

Each source was read from a checkout and none is copied here, apart from the
one line quoted to reproduce a refusal.

- `openEHR/specifications-QUERY`: Creative Commons Attribution-ShareAlike
  3.0 Unported (`LICENSE`).
- `ehrbase/ehrbase`: Apache License 2.0 (`LICENSE`).
- `ehrbase/openEHR_SDK`: Apache License 2.0 (`LICENSE.md`).
- `ehrbase/integration-tests`: Apache License 2.0 (`LICENSE`).

## Run 1 — 2026-12-20, four sources, after `A-163`

Run from `main` at `24342d8`. Each set was re-extracted with the script
above and compared with the set its findings were found on: all four are
identical.

| Source | Commit | Queries | Clean | Refused |
| --- | --- | --- | --- | --- |
| `specifications-QUERY` examples | `28575a39` | 34 | 26 | 8 |
| `ehrbase` sources | `f42bb516` | 250 | 230 | 20 |
| `openEHR_SDK` sources | `53675f93` | 117 | 102 | 15 |
| `integration-tests` | `71960e84` | 869 | 721 | 148 |
| **total** | | **1,270** | **1,079** | **191** |

### Refusals by reason

Every refusal is in exactly one row.

| Reason | Spec | `ehrbase` | SDK | IT | Disposition |
| --- | --- | --- | --- | --- | --- |
| `$` with no parameter name | | | | 118 | a test template: `i/${path}`, `${where}`. With `${path}` replaced by `name/value`, 92 of the 118 parse; the other 26 hold `${where}`, or a `${path}` that stood for a whole path |
| an archetype predicate with a name | | 4 | 2 | 11 | refused by decision, `Q12.9a` (`[openEHR-EHR-FOLDER.generic.v1, 'root']`); the owner's to model |
| a parameter as the whole predicate | | 8 | | 2 | refused by decision, `Q12.9a` (`[$archetype]`); the owner's to model |
| `ORDER BY` after `LIMIT` | | | | 7 | not AQL: the clauses' order is fixed, `Q12.9j` (`A-163`) |
| `TIMEWINDOW` | | | | 4 | removed from AQL by SPECQUERY-20, `Q12.9j` (`A-163`) |
| a path rooted at a column's `AS` name | | | | 5 | not AQL: `WHERE uid = …` after `AS uid`, `Q12.14` (`A-163`) |
| a path rooted at an alias `FROM` does not bind | | 1 | 7 | | the query's own error: `FROM EHR` with no `e`, then `e/ehr_id/value` (SDK, 3); a column rooted at `c` or `p` the query never binds (SDK, 4); `SELECT invalid FROM INVALID i` (`ehrbase`, a negative test) |
| `COUNT(*)`, `COUNT(DISTINCT …)`, `TERMINOLOGY(…)` | 4 | 1 | 2 | | refused by decision, `Q12.9a` (`A-155`) |
| a URI or a terminology code outside a string | 2 | | 2 | | refused by decision, `Q12.9a` |
| the `NULL` literal | | | | 1 | refused by decision, `Q12.9a` (`A-160`); supporting it is a breaking change left to the owner |
| unexpected character | 1 | 5 | 1 | | extraction artifacts. A Java format string (`CONTAINS %s`, 3), a placeholder (`e[ehr_id=…]`), several queries joined by `|` in one string, an example block in the specification that carries ADL text after its query, and an SDK test of escapes read with Java's own escaping still in it (`A-157`) |
| unexpected trailing input | | 1 | | | an extraction artifact: three queries in one string, joined by `=>` |
| unterminated string literal | | | 1 | | the same SDK escape test as above, a sibling string |
| expected a comparison operator | 1 | | | | `NOT IN (SELECT …)`, a subquery. The specification's example uses it, but its grammar has neither `IN` nor a subquery |

### Findings from these sources

- **`A-154`** (fixed): `--` comments were not read. Source: the specification's examples.
- **`A-155`** (fixed): `TERMINOLOGY(…)` parsed as an ordinary function call. Source: the specification's examples.
- **`A-156`** (fixed): three constructs were refused under reasons that named no requirement. Source: `ehrbase`.
- **`A-157`** (fixed): string escapes were read as the character after the backslash. Source: the SDK.
- **`A-158`** (fixed): node ids did not combine inside a predicate. Source: the SDK.
- **`A-160`** (fixed): `ASCENDING` and `DESCENDING` were refused, and `NULL` was misreported. Source: the integration tests.
- **`A-163`** (fixed): a misplaced `ORDER BY`, `TIMEWINDOW`, and an `AS` name used as a root were refused with reasons that did not say why. Source: the integration tests.

No refusal in this run is a defect that is not already one of these.
