# External corpus runs — `am::cadl::parse_definition`

**Non-normative run history.** This is the archetype half of
`tasks.md`'s "run an external corpus" item; [`json_corpus.md`](json_corpus.md)
is the other half, canonical JSON compositions against
`serde_json → Composition → Validate`; [`corpus-index.md`](corpus-index.md)
answers the reverse question, from a requirement or finding id to where it
is cited here. This file records what happened when
archetypes nobody in this repository wrote were run through the
`definition` reader: how many parsed, how many were refused and under which
stated reason, and which refusals turned out to be this crate's defects
rather than the corpus's. It exists because a conformance claim graded only
by its own tests is the weakest kind (`tasks.md` P1, from the FerroEHR
thread's post #15), and because every finding in
[`audit.md`](audit.md) was found by running something. The runner is
[`openehr/tests/adl_corpus.rs`](../tests/adl_corpus.rs), `#[ignore]`d,
because the corpus is not in this tree (§Licence).

Read the counts the way the runner prints them. **Parsed** means the
`definition` section produced a `CComplexObject`; it does not mean the
archetype is valid, and it says nothing about the header, terminology, or
rules sections, which the runner does not read. **Refused** means
`parse_definition` returned a `CadlError` with a stated reason; the
categories below are those reasons with per-file tokens stripped. A refusal
is a pass for `K15.6` (refuse by name) only when the name is *right* — the
run's first finding (`A-70`) was a refusal under the wrong name.

## How to run it

```sh
# The corpus is read where it is. Never copy it into this tree (§Licence).
git clone --depth 1 https://github.com/openEHR/adl-archetypes /some/where
git -C /some/where rev-parse HEAD                 # record this with the run
cd openehr
OPENEHR_ADL_CORPUS=/some/where \
OPENEHR_ADL_CORPUS_REPORT=/some/where/report.tsv \
OPENEHR_ADL_CORPUS_BUILD_REPORT=/some/where/built.tsv \
  cargo test --test main adl_corpus:: -- --ignored --nocapture
```

The TSV has one row per file: extension, path, `utf8`/`not-utf8`, verdict,
and for a refusal the category, byte offset, and raw reason. The second report,
since run 12, has one row per `.adls` file. Run 18 adds the form (`flat` or
`specialised`) to each successful build. Set `OPENEHR_ADL_CORPUS_FLAT_REPORT`
to record the merge verdict for every specialised archetype that builds.

## Licence

`openEHR/adl-archetypes` carries no licence file as of the commit below.
Its archetypes are therefore read from a checkout the runner is pointed
at, never vendored, never committed as fixtures, and never quoted here
beyond a file name and the single line that reproduces a finding. The CI check
uses a temporary checkout outside this tree and retains only paths and
verdicts ([`W0.45`](../../spec/index.md#external-regression-tests)).

## Run 1 — 2026-09-03

- Corpus: `openEHR/adl-archetypes` at `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: the tree at the commit that adds this file (`A-70` included).
- Files: 1,379 `.adls` (ADL 2), 593 `.adl` (ADL 1.4).

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 206 | 1,172 | 1 | 2 |
| `.adl` | 593 | 26 | 567 | 0 | 2 |

Before `A-70` the same run parsed 178 `.adls` files and reported 4 with no
`definition` section. The one that remains is
`ADL2-reference/validity/basics/openEHR-TEST_PKG-ENTRY.FAIL_definition_missing.v1.0.0.adls`,
which is meant to have none. The other three were Latin-1 files
(a `©` in the description) that `read_to_string` had failed on — a runner
defect, fixed by decoding lossily and counting the encoding separately.
ADL 2 is UTF-8 by specification, so that column is a corpus fact worth
keeping, not a parser verdict.

The `.adl` column is expected to be low: ADL 1.4's cADL differs from ADL 2's
in ways this parser refuses by name (`at`-coded nodes are accepted, `matches
{*}` and id-less objects are not), and the reader here is an ADL 2 reader
that also happens to read the ADL 1.4 subset it shares (`K15.5`).

### Refusals by stated reason, `.adls`

| Files | Stated reason (tokens stripped) | What it is |
| ---: | --- | --- |
| 909 | occurrences omitted; this parser does not implement AOM's `effective_occurrences()` inference for a non-root node | The parser's own stated limitation, now with a number on it: **two thirds of every refusal**. See §Decisions. |
| 116 | expected `[`, found `matches` | An object with no node id — `ELEMENT matches {…}`. `cadl2.g4` `c_complex_object: rm_type_id '[' ( ROOT_ID_CODE \| ID_CODE ) ']' …` requires the id, so the refusal is correct; 89 of the files are `Development/CIMI`, 18 `Development/Intermountain` (ADL 1.5-era), and 3 are the reference suite's own `VCOID` invalid twins. |
| 43 | `CIMI` is not a valid id-, at-, or ac-code | `use_archetype ITEM_GROUP [CIMI-CORE-CLUSTER.…]` — the ADL 1.5 form with no id code (`ADL2-reference/upgrade/upgrade_from_15`). Correctly refused; the name could say "expected an id code before the archetype reference". |
| 35 | `SIBLING_ORDER` (`after`/`before`) is not implemented by this parser | Stated limitation, refused by name. |
| 29 | expected an attribute name, found `*` | `matches {*}` at attribute level — ADL 1.4, not in `cadl2.g4`. Correctly refused. |
| 15 | generic RM type parameters are not implemented by this parser | Stated limitation, refused by name. |
| 14 | `d` is not a valid `ISO8601_DATE` | **Candidate finding**, see §Candidates: `matches {yyyy-mm-dd}` is `DATE_CONSTRAINT_PATTERN`, valid ADL 2 (`cadl2_primitives.g4` `c_date`), refused under the wrong name. All 24 across both extensions are `Reference/ISO_13606`. |
| 13 | expected an RM type name, found `*` | `PARTICIPATION [at0001] … matches {*}` — ADL 1.4 (`Development/CIMI/reference`). Correctly refused. |
| 9 | a closed `ARCHETYPE_SLOT` is not implemented by this parser | Stated limitation (`A-62`), refused by name. |
| 9 | an unwrapped interval's primitive kind (`C_INTEGER` vs `C_REAL`) cannot be told apart without a wrapping `rm_type_id` | Stated limitation (`A-67`), refused by name. |
| 4 | `…` is not a valid at- or ac-code | Not yet examined. |
| 4 | expected `[`, found `}` | Not yet examined. |
| 2 | a single-valued attribute's child occurrences upper bound exceeds 1 | An AOM2 validity rule applied; whether the files are invalid twins or a parser misreading is **not yet examined**. |
| 1 each | five further categories (`unexpected content after the definition's root object`, `expected an RM type name, found end of input`/`(`/`}`, `expected matches, found occurrences`, a cardinality bound refusal) | Not yet examined; several are in `ADL2-reference/validity`, the reference suite's own invalid files, where a refusal is the right answer. |

### Refusals by stated reason, `.adl`

| Files | Stated reason | What it is |
| ---: | --- | --- |
| 288 | occurrences omitted (as above) | As above. |
| 212 | expected `[`, found `matches` (and 3 variants) | ADL 1.4 objects without node ids, `CODED_TEXT matches {*}`. Correctly refused for an ADL 2 reader. |
| 25 | expected an attribute name, found `*` | ADL 1.4 `matches {*}`. |
| 14 | expected an RM type name, found `*` | ADL 1.4 `matches {*}`. |
| 13 | generic RM type parameters | Stated limitation. |
| 10 | `d` is not a valid `ISO8601_DATE` | The same ISO 13606 date-pattern files, ADL 1.4 copies. |
| 3 | unwrapped interval primitive kind | Stated limitation. |
| 2 | `…` is not a valid at- or ac-code | Not yet examined. |

### Findings this run produced

- **`A-70`** (fixed the same day): a differential-form attribute
  (`/data/events cardinality matches {2..8; ordered}`,
  `openEHR-EHR-OBSERVATION.redefine_cardinality.v1.0.0.adls`) mis-parsed
  into three attributes and was refused as `VOKU (got "")`. The category
  disappeared entirely after the fix — the number that says the diagnosis
  was complete — and parsed `.adls` went from 178 to 206.

### Candidates — recorded, not yet findings

Each needs a test written and the grammar re-read before it gets an `A-`
number (`W0.19`, specification first; `W0.3`, nothing claimed unverified).

1. **`DATE_CONSTRAINT_PATTERN` refused under the wrong name.** `date
   matches {yyyy-mm-dd}` is `c_date: ( DATE_CONSTRAINT_PATTERN | date_value
   | … )` in `cadl2_primitives.g4`, and the same for time and date-time
   patterns. `am::cadl` has no arm for a pattern, reads `yyyy-mm-dd` as an
   ISO 8601 literal, and refuses the `d`. Twenty-four files, all ISO 13606.
   The fix is a `CPrimitive` pattern form for `C_DATE`/`C_TIME`/
   `C_DATE_TIME` (`A-63` modelled the value forms only) — a real construct,
   so the model changes first, then the parser.
2. **`primitive_kind` matches the type name case-insensitively.** Read
   while examining the same files: an RM class spelled `DATE` (ISO 13606
   has one) would be taken for the `Date` primitive. Not yet reproduced by a
   test; the corpus files above are refused earlier, on the pattern, so the
   run does not show it.
3. **Refusal names that are correct but unhelpful.** `CIMI is not a valid
   id-, at-, or ac-code` for an id-less `use_archetype`, and `expected an
   RM type name, found *` for ADL 1.4's `matches {*}`. Both are right to
   refuse; both could say what the writer actually did. `K15.6` asks for a
   name, and these are names; whether they are good enough is a judgement
   for the next run to make with the ADL 1.4 reader in view.

### Decisions the run asks for

- **`effective_occurrences`.** 1,197 of 1,739 refusals across both
  extensions are the parser declining to infer omitted `occurrences` on a
  non-root node. AOM2 states the rule (`C_OBJECT.effective_occurrences`:
  lower bound `0`; upper bound the owning attribute's cardinality upper
  bound if it is a container, else the RM's own multiplicity for the
  attribute, i.e. `1`). The parser already knows which of the two cases it
  is in — a `cardinality` clause is syntactic. Implementing the rule is a
  `K15.x` requirement in [`15-archetypes.md`](15-archetypes.md) first; what
  it changes is that `CObject::occurrences()` would return an *inferred*
  interval a reader cannot tell from a stated one unless the type records
  which it was. That distinction is the whole decision, and it is the
  matrix's to make, not this file's.

## Run 2 — 2026-09-03, after `A-71`

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 1's tree plus `A-71` (`K15.32`): an omitted `occurrences` is
  carried unstated and inferred from its owning attribute, not refused.

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | **774** (run 1: 206) | 604 | 1 | 2 |
| `.adl` | 593 | 29 (run 1: 26) | 564 | 0 | 2 |

The `.adls` count went from 15% to 56% on one change, which is what run
1's "two thirds of every refusal" predicted. The `.adl` count barely
moved: ADL 1.4 files are refused earlier, on syntax an ADL 2 reader
correctly does not accept (`matches {*}`, id-less objects, `0|[local::…]`
ordinals).

### Refusals by stated reason, `.adls`

| Files | Stated reason (tokens stripped) | What it is |
| ---: | --- | --- |
| 179 | an unwrapped interval's primitive kind (`C_INTEGER` vs `C_REAL`) cannot be told apart without a wrapping `rm_type_id` | **Candidate finding**, §Candidates 4: the grammar *does* tell them apart. 80 are `Reference/CKM_2013_12_09`, 40 `Reference/Nehta_2014_04_25` — the clinical corpus. |
| 130 | expected `[`, found `matches` | Id-less objects (`ELEMENT matches {…}`), as in run 1; correctly refused. |
| 66 | generic RM type parameters are not implemented by this parser | Stated limitation, refused by name. Up from 15 because 51 files that used to fail earlier on `occurrences` now reach it. |
| 61 | `CIMI` is not a valid id-, at-, or ac-code | ADL 1.5-form `use_archetype` (60 `Development/CIMI`); correctly refused, name could be better (run 1, candidate 3). |
| 54 | `SIBLING_ORDER` is not implemented by this parser | Stated limitation. |
| 22 | expected `[`, found `}` | `duration_attr1 matches {PT0S}` — an **unwrapped duration literal** taken for an RM type name. §Candidates 5. |
| 14 | `d` is not a valid `ISO8601_DATE` | `DATE_CONSTRAINT_PATTERN`, run 1's candidate 1. |
| 14 | expected `[`, found `-` | `value matches {yyyy-??-??T??:??:??}` — `DATE_TIME_CONSTRAINT_PATTERN`, the same candidate 1, unwrapped this time. |
| 13 | a closed `ARCHETYPE_SLOT` is not implemented by this parser | Stated limitation (`A-62`). |
| 11 | a single-valued attribute's child occurrences upper bound exceeds 1 | **`A-71`'s residual made visible**: `items matches {` with no `cardinality` clause is built single-valued, so a child stating `0..*` is refused. 4 are CKM 2013, 2 the reference suite's own `VACSO` invalid twins (where the refusal is right). |
| 9 | expected an attribute name, found `*` | ADL 1.4 `matches {*}`; correctly refused. |
| 8 | expected `[`, found `/` | Not yet examined. |
| 6 | `…` is not a valid at- or ac-code | Not yet examined. |
| 3 each and fewer | `unexpected content after the definition's root object` (3), `expected an RM type name, found (` (3), `expected }, found \|` (2), one each of four more | Not yet examined; several are the reference suite's own invalid files. |

### Refusals by stated reason, `.adl`

| Files | Stated reason | What it is |
| ---: | --- | --- |
| 442 | expected `[`, found `matches` | ADL 1.4 id-less objects. Correctly refused. |
| 35 | generic RM type parameters | Stated limitation. |
| 28 | expected an attribute name, found `*` | ADL 1.4 `matches {*}`. |
| 25 | expected `}`, found `\|` | ADL 1.4 `C_DV_ORDINAL` (`0\|[local::at0003]`). Correctly refused by an ADL 2 reader; `K15.8` is where this belongs. |
| 13 | expected an RM type name, found `*` | ADL 1.4 `matches {*}`. |
| 10 | `d` is not a valid `ISO8601_DATE` | Date patterns, candidate 1. |
| 5 | unwrapped interval primitive kind | Candidate 4. |
| 3 | expected `[`, found `occurrences` | Not yet examined. |
| 2 | `…` is not a valid at- or ac-code | Not yet examined. |

### Findings this run produced

- **`A-71`** (fixed, breaking): the model itself could not carry an
  unstated `occurrences`; `K15.32` written first, then
  `Option<MultiplicityInterval>` on every `C_OBJECT` type,
  `effective_occurrences`, and the parser carrying rather than refusing.
  The test fixture that had asserted a named refusal of the real
  `openEHR-EHR-CLUSTER.device.v1.0.0` definition since `A-62` now asserts
  the parse.

### Candidates — added by this run

4. **An unwrapped interval's kind is decided by the grammar, not
   unknowable.** `A-67` refused `integer_attr3 matches {|0..100|; 10}` on
   the ground that `C_INTEGER` and `C_REAL` "cannot be told apart without
   a wrapping `rm_type_id`". `odin_values.g4` says otherwise:
   `integer_interval_value` is built from `INTEGER` tokens (`DIGIT+`) and
   `real_interval_value` from `REAL` tokens (`DIGIT+ '.' DIGIT+`,
   `base_lexer.g4`), so `|0..100|` *is* a `C_INTEGER` and `|0.0..100.0|`
   *is* a `C_REAL` — the same lexical distinction this parser already
   applies to an unwrapped single value (`Token::Integer` vs
   `Token::Real`). 184 files across both extensions, the largest refusal
   left, and 120 of them the clinical corpus. The fix is to read the first
   bound's token kind and dispatch; the refusal should survive only for a
   bound mixing the two (`|0..100.0|`), which the grammar also refuses.
5. **Unwrapped temporal literals.** `duration_attr1 matches {PT0S}` and
   the date-time pattern above reach `c_objects` as a `Word`, are taken
   for an RM type name, and are refused as "expected `[`". `c_inline_primitive_object` admits every primitive kind, and `ISO8601_DURATION`,
   `ISO8601_DATE`, `ISO8601_DATE_TIME`, and the `*_CONSTRAINT_PATTERN`
   tokens each have a lexical shape (`base_lexer.g4`) this parser's
   `read_iso8601` already recognises inside a typed primitive. 36 files,
   with candidate 1's patterns in the same place.

### Decisions the run asks for

- **Reference Model multiplicity.** `A-71`'s residual and the 11-file row
  above are the same fact: without a table of which RM attributes are
  containers, `items matches {` with no `cardinality` clause is
  single-valued here and `0..*` in AOM2. The table is small (the RM's
  `List`/`Set`-typed attributes) and this crate already has the RM in
  `rm::`; deriving it there, once, is the `lib:A-33` shape — one rule, one
  home — rather than a second table in `am::cadl`. A requirement first.

## Run 3 — 2026-09-03, after `A-72`, `A-73`, `A-74`

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 2's tree plus `A-72` (an unwrapped interval's kind decided by
  its first bound's token), `A-73` (`allow_archetype … closed` parsed), and
  `A-74` (the relop interval spelling `|>=0.0|`), the last found by the
  intermediate run between the first two and this one.

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | **916** (run 2: 774; run 1: 206) | 462 | 1 | 2 |
| `.adl` | 593 | 32 (run 2: 29) | 561 | 0 | 2 |

By directory, the clinical corpora now lead: `Reference/CKM_2013_12_09`
237 of 322 parsed, `Reference/Nehta_2014_04_25` 132 of 164. The reference
suite (`ADL2-reference`) is 219, a third of it the `validity` directory,
where a refusal is the expected answer for the invalid twins.

### Refusals by stated reason, `.adls`

| Files | Stated reason (tokens stripped) | What it is |
| ---: | --- | --- |
| 130 | expected `[`, found `matches` | Id-less objects; correctly refused (runs 1–2). |
| 72 | generic RM type parameters are not implemented by this parser | Stated limitation, refused by name. Now the largest *limitation* left; the count rises each run as more files reach it. |
| 61 | `CIMI` is not a valid id-, at-, or ac-code | ADL 1.5-form `use_archetype`; correctly refused (run 1, candidate 3). |
| 54 | `SIBLING_ORDER` is not implemented by this parser | Stated limitation. |
| 32 | expected `[`, found `}` | Unwrapped temporal literals (`{PT0S}`) taken for RM type names — candidate 5, up from 22 as more files reach it. |
| 28 | a single-valued attribute's child occurrences upper bound exceeds 1 | **`A-71`'s residual**, 19 of them CKM/NEHTA: `items matches {` with no `cardinality` clause under a `CLUSTER`, built single-valued. The Reference Model multiplicity decision (`plan.md`) is now the largest lever on the clinical corpus. |
| 21 | expected `[`, found `-` | `DATE_TIME_CONSTRAINT_PATTERN` unwrapped — candidate 1/5. |
| 14 | `d` is not a valid `ISO8601_DATE` | `DATE_CONSTRAINT_PATTERN` — candidate 1. |
| 13 | expected `[`, found `/` | Not yet examined. |
| 9 | expected an attribute name, found `*` | ADL 1.4 `matches {*}`; correctly refused. |
| 6 | `…` is not a valid at- or ac-code | Not yet examined. |
| 3 | an unwrapped temporal interval … is not implemented by this parser | `A-72`'s own named refusal; the three files are the reference suite's temporal-interval features. |
| 3 each and fewer | `unexpected content after the definition's root object` (3), `expected an RM type name, found (` (3), `expected a primitive value, found -` (2), `expected }, found \|` (2), one each of four more | Not yet examined. |

The `.adl` column is unchanged in shape: 471 id-less objects and `matches
{*}`, the rest stated limitations.

### Findings this run produced

- **`A-72`** (fixed): `A-67`'s "cannot be told apart" was wrong;
  `odin_values.g4` decides by token. 184 files.
- **`A-73`** (fixed): the closed slot stayed refused after `A-71` removed
  the reason. 13 files.
- **`A-74`** (fixed): the relop spelling failed on its `=`, not by name.
  106 files, surfaced only once `A-72` let intervals reach the reader — a
  refusal can hide another, which is why runs are recorded one at a time.

### Candidates — status

1. `DATE_CONSTRAINT_PATTERN` (and the date-time form): **open**, 35 files.
2. `primitive_kind` case-insensitivity: **open**, still not reproduced.
3. Refusal names that are correct but unhelpful: **open**.
4. Unwrapped interval kind: **closed, `A-72`**.
5. Unwrapped temporal literals: **open**, 32 files; shares candidate 1's
   fix (a `CPrimitive` pattern form and unwrapped temporal dispatch by
   lexical shape).
6. **New — the `+/-` interval spelling** is refused by name and no corpus
   file uses it; recorded so its absence from the numbers is not read as
   support.

### Decisions the run asks for

- **Reference Model multiplicity** (run 2, restated): 28 files now, 19 of
  them clinical, and the count will keep rising as other refusals fall.
  The decision is in `plan.md`; a requirement first.

## Run 4 — 2026-09-04, after `A-75`

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 3's tree plus `A-75`: temporal `*_CONSTRAINT_PATTERN`s read
  for all four kinds, wrapped or unwrapped, and the four temporal kinds
  reachable unwrapped (`c_inline_primitive_object`'s own full grammar,
  not the five-kind subset this parser used to admit).

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | **959** (run 3: 916) | 419 | 1 | 2 |
| `.adl` | 593 | 32 (run 3: 32) | 561 | 0 | 2 |

The `d is not a valid ISO8601_DATE` category (14 files, all
`Reference/ISO_13606`) and its duration sibling (1 file) both dropped —
but not to zero, which is what led straight to `A-76`: one file still
failed the same way, for a different reason `A-75` does not touch.

### Refusals by stated reason, `.adls`, that changed

| Files | Stated reason | Change |
| ---: | --- | --- |
| 5 (was 3) | an unwrapped temporal interval … is not implemented | Up: `A-75`'s unwrapped dispatch reaches more files that then meet the one remaining named refusal `A-72` already gives temporal interval bounds. |
| 2 (new) | expected a primitive value, found `-` | Both `Reference/CKM_2013_12_09` and `Reference/Nehta_2014_04_25` copies of `openEHR-EHR-CLUSTER.symptom.v1`: `[{-3}, {[at49]}]`, a *negative* unwrapped integer tuple item. Not yet examined — likely `expect_signed_integer`'s own reach inside a tuple row versus the plain `c_objects` dispatch path this parser takes first. |

## Run 5 — 2026-09-04, after `A-76`

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 4's tree plus `A-76`: `primitive_kind` matches exactly, not
  case-insensitively.

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | **967** (run 4: 959) | 411 | 1 | 2 |
| `.adl` | 593 | 33 (run 4: 32) | 560 | 0 | 2 |

The `ISO8601_DATE`/`ISO8601_DURATION` categories are gone entirely. One
category rose in their place: `children require more occurrences than the
cardinality permits` went from 1 to 8 files (7 in `.adls`, 7 in `.adl`,
all `Reference/ISO_13606`) — not a regression, but the files parsing
*further* than before and meeting a real `VACMCU` check the earlier
misparse never let them reach. Not yet examined for whether the archetype
or this parser's cardinality inference is at fault.

### Findings runs 4 and 5 produced

- **`A-75`** (fixed): temporal patterns and unwrapped temporal literals,
  corpus run 1's candidates 1 and 5, closed together.
- **`A-76`** (fixed): `primitive_kind`'s case-insensitive match, corpus run
  1's candidate 2 — recorded as "not yet reproduced by a test" there, and
  reproduced for real chasing `A-75`'s own residual refusal.

### Candidates — status after run 5

1. `DATE_CONSTRAINT_PATTERN`: **closed, `A-75`**.
2. `primitive_kind` case-insensitivity: **closed, `A-76`**.
3. Refusal names that are correct but unhelpful: **open**.
4. Unwrapped interval kind: **closed, `A-72`**.
5. Unwrapped temporal literals: **closed, `A-75`**.
6. The `+/-` interval spelling: **open**, refused by name, still unused
   in the corpus.
7. **New — a negative unwrapped integer in a `C_ATTRIBUTE_TUPLE` row**
   (`{-3}`), 2 files, `expected a primitive value, found`-``. Not yet
   examined.
8. **New — a `VACMCU` cardinality violation** surfaced by `A-76`, 8 files,
   all ISO 13606. Not yet examined; may be the corpus's own defect, not
   this parser's.

### Decisions the run asks for

- **Reference Model multiplicity** (runs 2–3, restated): still open,
  `plan.md`.

## Run 6 — 2026-09-04, after `A-77`

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 5's tree plus `A-77`: a negative unwrapped number
  (`{-3}`) is dispatched, wrapped or unwrapped.

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | **969** (run 5: 967) | 409 | 1 | 2 |
| `.adl` | 593 | 33 (run 5: 33) | 560 | 0 | 2 |

The `expected a primitive value, found` `-`` category is gone — both files
that produced it (candidate 7) now parse.

### Candidates — status after run 6

1. `DATE_CONSTRAINT_PATTERN`: **closed, `A-75`**.
2. `primitive_kind` case-insensitivity: **closed, `A-76`**.
3. Refusal names that are correct but unhelpful: **open**.
4. Unwrapped interval kind: **closed, `A-72`**.
5. Unwrapped temporal literals: **closed, `A-75`**.
6. The `+/-` interval spelling: **open**, still unused in the corpus.
7. A negative unwrapped integer in a tuple row: **closed, `A-77`**.
8. A `VACMCU` cardinality violation surfaced by `A-76`, 8 files, all ISO
   13606: **examined and closed, no code change** — the archetype's own
   inconsistency, not this parser's. Seven of the eight are
   `Reference/ISO_13606/Spanish_MOH` `COMPOSITION`s that share one
   boilerplate `SECTION`: `members cardinality matches {0..1; unordered;
   unique} matches { allow_archetype ENTRY[…] occurrences matches {1} …
   allow_archetype ENTRY[…] occurrences matches {1} … }` — two mandatory
   children under an attribute whose cardinality permits at most one,
   contradictory on its own terms and correctly refused
   (`CAttribute::container`'s own `VACMCU` check, `A-71`'s residual
   documentation). Present verbatim in every file examined, so it reads as
   a systematic artefact of whatever produced these from EN13606, not a
   one-off. The eighth, `ADL2-reference/validity/structure/
   openEHR-EHR-OBSERVATION.WACMCL_container_items_out_of_bounds.v1.0.0.adls`,
   is the reference suite's own deliberately invalid fixture — its name
   says so, and refusing it is the correct answer, the same as every other
   `validity` directory file this corpus contains.

### Decisions the run asks for

- **Reference Model multiplicity** (runs 2–3, restated): still open,
  `plan.md`.

## Run 7 — 2026-09-13, candidate 3 closed (`A-82`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 6's tree, unrelated `am::am`/AM work in between (`C_DATE`/
  `C_TIME`/`C_DATE_TIME`/`C_DURATION`, `ArchetypeHrid`, ADL header grammar),
  none of which touches `am::cadl::parse_definition` — run first to confirm
  that, before doing anything else: the totals below are byte-for-byte run
  6's, which is the expected result of a run whose purpose is a message
  change, not a parsing change.

### Totals

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 969 (run 6: 969) | 409 | 1 | 2 |
| `.adl` | 593 | 33 (run 6: 33) | 560 | 0 | 2 |

Candidate 3 named two refusals as "correct but unhelpful" back in run 1 and
neither had moved since — both fixed here, message only, nothing
reparsed: `A-82`.

- `` `CIMI` is not a valid id-, at-, or ac-code `` (61 files, ADL 1.5-form
  `use_archetype` with no id code) now reads "expected an id code before
  the archetype reference, found none — ADL 1.5's `use_archetype` omits
  it; this parser implements ADL 2's `use_archetype rm_type_id '['
  ID_CODE ',' archetype_ref ']'`" — checked by cloning the lexer to look
  ahead for the comma ADL 2's grammar requires before deciding which
  message applies, so a genuinely malformed id code (one a comma *does*
  follow) still gets the original, correct message.
- `expected an attribute name, found `\*`` (38 files: 9 `.adls`, 29 `.adl`
  — candidate 3's own run-1 text called this "expected an RM type name,
  found `\*`", stale by the time of this run, checked directly rather than
  trusted) now reads "ADL 1.4's `matches {*}` wildcard ("any value of this
  RM type, no further constraint") is not implemented by this parser --
  ADL 2's own grammar has no such alternative" — confirmed against both
  real grammars (`openEHR/openEHR-antlr4`'s `Cadl14Parser.g4`,
  `cComplexObjectDef: cAttribute+ | '*'`, against `Cadl2Parser.g4`,
  `cComplexObjectDef: ( defaultValue | cAttributes defaultValue? )`, no
  `'*'` alternative at all) before writing the message, not assumed from
  the task's own prior wording.

### Candidates — status after run 7

1. `DATE_CONSTRAINT_PATTERN`: **closed, `A-75`**.
2. `primitive_kind` case-insensitivity: **closed, `A-76`**.
3. Refusal names that are correct but unhelpful: **closed, `A-82`**.
4. Unwrapped interval kind: **closed, `A-72`**.
5. Unwrapped temporal literals: **closed, `A-75`**.
6. The `+/-` interval spelling: **open**, still unused in the corpus.
7. A negative unwrapped integer in a tuple row: **closed, `A-77`**.
8. A `VACMCU` cardinality violation: **closed, no code change** (run 6).

Every numbered candidate this file has tracked since run 1 is now either
closed or, for (6), stated as having no next action a corpus run can
supply (`tasks.md`'s "close the corpus's open candidates" item).

### Decisions the run asks for

- **Reference Model multiplicity** (runs 2–3, restated): still open,
  `plan.md`.

## Run 8 — 2026-12-14, regression check after three months of `am` work

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996` (still the
  repository's head; its last commit is 2025-06-27).
- Crate: `main` at the merge of pull request #170. Between run 7 and this
  run, `am::cadl::parse_definition` gained the fixes for two crashes
  (`A-98`, `A-99`), and `validate()` became stricter (`A-102`, `A-105`).

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 969 (run 7: 969) | 409 | 1 | 2 |
| `.adl` | 593 | 33 (run 7: 33) | 560 | 0 | 2 |

Totals and refusal categories match run 7. This manual check originally
inferred that every previously parsing file still parsed. Equal totals alone
cannot establish that. Run 18 starts the per-file comparison. No new candidates.

## Run 9 — 2026-12-17, the duration pattern with a range (`A-148`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: `main` after pull request #193, plus `A-148`.

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 981 (run 8: 969) | 397 | 1 | 2 |
| `.adl` | 593 | 33 (run 8: 33) | 560 | 0 | 2 |

The 15 `.adls` refusals "expected `}`, found `/`" (runs 1–3 listed them, as
"expected `[`, found `/`", under "not yet examined") were examined. All 15 are
ADL 2's `c_duration` pattern narrowed by a range or value, valid in
`cadl2_primitives.g4`. One example is
`Reference/Nehta_2014_04_25/entry/observation/openEHR-EHR-OBSERVATION.gestation.v1.adls`:
`value matches {PWD/|PT0S..P50W|}`. Nine of them bound the range with a relop,
`|>=PT0S|`, which no temporal interval read either. Both are fixed (`A-148`):
12 files now parse; 3 reach `SIBLING_ORDER` (55 → 58), which is refused by
name. The other two refusals "expected `}`, found `|`" are ADL 1.5's
`0|[local::at0.10]` ordinal spelling, which ADL 2 has no production for;
correctly refused. No file that parsed in run 8 is refused.

## Run 10 — 2026-12-17, unwrapped temporal intervals (`A-149`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 9's tree plus `A-149`.

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 988 (run 9: 981) | 390 | 1 | 2 |
| `.adl` | 593 | 33 (run 9: 33) | 560 | 0 | 2 |

The named refusal "an unwrapped temporal interval … is not implemented" (7 files)
is gone: all 7 now parse, among them
`Reference/CKM_2013_12_09/cluster/openEHR-EHR-CLUSTER.waveform.v1.0.0.adls`.
No other file changed verdict.

## Run 11 — 2026-12-17, generic RM types (`A-150`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: run 10's tree plus `A-150`.

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 1,052 (run 10: 988) | 326 | 1 | 2 |
| `.adl` | 593 | 33 (run 10: 33) | 560 | 0 | 2 |

The refusal "generic RM type parameters … are not implemented" (73 `.adls`,
35 `.adl`) is gone. 64 files now parse; 20 of them are CKM or NEHTA. 5 reach
the ADL 1.5 `use_archetype` refusal (61 → 66) and 3 an id-less object
(`expected [, found matches`). The other 36 were never generic: they are ADL
1.4's embedded ODIN block, `C_DV_QUANTITY < property = <[openehr::125]> … >`,
for example in `Reference/CKM_2013_12_09/…/openEHR-EHR-ELEMENT.lab-serum_sodium.v1.adls`.
They are now refused under that name (34 `.adl`, 2 `.adls`). No file that parsed
in run 10 is refused.

## Run 12 — 2026-12-24, whole archetypes (`K15.35`, `K15.36`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.17.0 plus `K15.35`, `K15.36` and `A-170`–`A-172`.

`parse_definition` is unchanged: 1,052 `.adls` and 33 `.adl` files parse, as in
run 11. What is new is a second test,
`every_adl2_corpus_file_is_built_or_refused_by_stage`. For each `.adls` file it
reads the header, `language`, `definition` and `terminology`, and calls
`Archetype::new`. The other sections are not read, so "built" does not mean the
file is wholly valid.

| Extension | Files | Built | Refused | Built with a code left undefined |
| --- | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 926 | 453 | 736 |

An undefined code is not a fault: AOM2 makes it optional on most nodes, and a
specialised archetype leaves its parent's to the parent. The names are what
`Archetype::undefined_codes` returns.

| Stage that refused | Files | The most common reason |
| --- | ---: | --- |
| `definition` | 316 | those of run 11 |
| `terminology` | 62 | no such section (25); a term with empty text (24) |
| header | 60 | a `template` or `template_overlay` file, not an `archetype` (45) |
| `language` | 8 | a translation without a mandatory attribute (6) |
| the whole archetype | 4 | see below |
| `template` | 3 | overlays in the same file are not read |

Four files pass every section and break a rule across them. Two are openEHR's
own examples of a specialisation-depth fault, refused as `VATCD`. Two name an
`ac`-code their terminology does not define (`VACDF`).

On its first run the test built 684 files, and the refusals were this crate's
faults more often than the files': `A-171` accounted for 129 of them and
`A-172` for 99 (106 `.adls` files begin with the mark; 7 were refused for another reason first). `A-170` was fixed before that run.

openEHR's repository also has files written to break one rule each. Most could
not be used as they are, because an unrelated fault is refused first. In a
scratch copy with those removed, `VACDF`, `VATDA`, `VATDF`, `VARCN`, `VOLT`,
`VTLC`, `VTVSMD`, `VTVSUQ` and `VARDT` were each refused under that name. Two
still build, and both are declared limits: a `VATID` node under a container
whose cardinality is not written (`K15.36`), and `VOTM` (`K15.35`).

## Run 13 — 2026-12-24, descriptions (`K15.37`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.17.0 plus `K15.35`–`K15.37` and `A-170`–`A-172`.
- Tool: `openehr-archetype check --build`.

The same 926 `.adls` files build an `Archetype` as in run 12: a refused
description is reported and does not stop a build. Of those 926, 117 have a
description that was refused.

| Files | Why |
| ---: | --- |
| 68 | no `original_author` |
| 48 | `copyright` inside a language's item, where ADL 1.4 has it |
| 1 | listed under `zh-cn` and written in `zh` |

The last is openEHR's own, `VRDLA_inconsistent_lang_codes`, written to break
that rule.

## Run 14 — 2026-12-24, containers with no `cardinality` (`K15.39`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.18.0 plus `K15.39`.
- Tools: `openehr-archetype check --build` and both tests of
  `openehr/tests/adl_corpus.rs`.

| `.adls` files, of 1,379 | Run 13 | Run 14 |
| --- | ---: | ---: |
| `definition` parses | 1,052 | 1,079 |
| an `Archetype` is built | 926 | 951 |
| built with a code left undefined | 736 | 758 |

The parser had taken a list with no written `cardinality` for a single value, and
refused a child allowed more than once (`VACSO`). No file that built before is
refused now. One is still refused as `VACSO`, rightly: openEHR's own
`VACSO_attribute_wrong_cardinality`, written to break that rule. The `.adl` files
are unchanged at 33.

## Run 15 — 2026-12-24, ordering markers (`K15.40`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.18.0 plus `K15.39` and `K15.40`.
- Tools: as in run 14.

| `.adls` files, of 1,379 | Run 14 | Run 15 |
| --- | ---: | ---: |
| `definition` parses | 1,079 | 1,136 |
| an `Archetype` is built | 951 | 1,008 |
| built with a code left undefined | 758 | 812 |

All 58 files refused for a marker get past it. 57 build, and one is refused
further on for a code it writes as `local`. No file that built before is refused.

Two of the 57 are openEHR's own examples of a fault, `VSSM_added_nodes_ordered`
and `address-VSSM_invalid_order_node_id`. Each names a node its parent lacks,
which cannot be seen without the parent (`K15.40`).

## Run 16 — 2026-12-24, merging with the parent (`K15.43`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.18.0 plus `K15.39`–`K15.43`.
- Tool: `every_specialised_corpus_archetype_is_merged_or_refused_by_reason`, which
  takes the nearest copy of the parent in the tree and merges from the top down.

| Specialised archetypes that build | 267 |
| --- | ---: |
| merged | 207 |
| refused under an AOM2 rule | 34 |
| refused as not supported | 9 |
| the parent is not in the corpus, or does not build | 12 |
| the parent is itself not merged | 5 |

The corpus marks some files with the verdict it expects. Of the 65 marked `PASS`,
64 merge. The other, `CLUSTER.use_node-occ_override`, replaces a node by several
where the count can no longer be stated. Of the 20 marked with a fault, 13 are
refused under that rule. Three about slots (`VARXID`, `VARXR`, `VARXS`) are not
supported, two marked `VCORMT` are refused under other rules (`VPOV`, `VSONCT`),
and two marked `VDIFP` merge ([ambiguities](ambiguities.md)).

Of the 19 refused under a rule with no mark, 11 are `VSONIN`: a code of the
parent used where the parent has no such node, as `id10` is in
`CLUSTER.exam-ears`. Five more widen the parent's choices: an added `DV_TEXT`
where it allows only `DV_CODED_TEXT` (`CLUSTER.inspection-skin`), or a unit it does
not list (`OBSERVATION.body_weight-birth`).

## Run 17 — 2026-12-24, slot assertions and regular expressions (`K15.45`, `K15.46`)

- Corpus: unchanged, `093c77ea003742b9540e3dd377d615e2b26f2996`.
- Crate: 0.19.0 plus `K15.44`–`K15.46`.
- Tool: the same as run 16, through `am::flatten_with_repository`.

| Specialised archetypes that build | 267 |
| --- | ---: |
| merged | 209 |
| refused under an AOM2 rule | 35 |
| refused as not supported | 6 |
| a parent is not in the corpus, or does not build | 14 |
| a parent is itself not merged | 3 |

Everything that merged in run 16 still does. The three slot fixtures run 16 could
not decide now are: `VARXS` is refused under that rule. `VARXID` merges
([ambiguities](ambiguities.md)), and so does `VARXR`, whose fault is a filler that
does not exist, which merging does not look up. The last two rows differ from run 16
only in which archetype of a lineage is named as missing.

All 1,205 regular expressions in the `definition` sections of the ADL 2 files use only
forms ADL 2 §4.5 lists, counted by a script outside this repository. The number of
files that build an `Archetype` is unchanged.

## Run 18 — 2026-12-29, per-file regression check

Ran locally on the working tree based on `6c43466`, against
`openEHR/adl-archetypes` at `093c77ea003742b9540e3dd377d615e2b26f2996`.
The [baseline](../../scripts/corpus-verdicts.tsv) records the original
runners' verdicts. After the input handling fix (`W-40`), a fresh checkout
matched every path and verdict.

| Extension | Files | Parsed | Refused | No `definition` | Not UTF-8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `.adls` | 1,379 | 1,136 | 242 | 1 | 2 |
| `.adl` | 593 | 33 | 560 | 0 | 2 |

Of the ADL 2 files, 1,008 built and 371 were refused. Of 267 specialised
archetypes that built, 209 merged and 58 were refused. The comparison
covers outcomes, leaving refusal reasons and undefined codes for review.

Run `python3 scripts/check-corpora.py` from the repository root to repeat
both suites. Investigate every change, including acceptance of a negative
example. Record the reason here or in the JSON report before using
`--write` and reviewing the resulting diff.

## Run 19 — 2026-12-29, annotations (`K15.47`)

Ran `openehr-archetype check --build --tsv REPORT CORPUS` on the working
tree based on `45c4bda`, against `openEHR/adl-archetypes` at
`093c77ea003742b9540e3dd377d615e2b26f2996`. Each of the 1,379 `.adls`
paths kept its build verdict from run 18. Of the 16 files with a column-zero
`annotations` keyword, 15 built.

| Files | Result |
| ---: | --- |
| 6 | Read `documentation` |
| 9 | Reported `items` as an unknown group alongside the built archetype |
| 1 | Refused at `definition` before the builder could report on `annotations` |

The focused crate reports on metadata separately under `K15.47`.
The build column in the regression check continues to measure construction
of the archetype from four sections.

## Run 20 — 2026-12-29, optional alternatives (`K15.43`)

Compared the merge report before and after the change on `d216096` using
`OPENEHR_ADL_CORPUS_FLAT_REPORT` and the same
`openEHR/adl-archetypes` revision, `093c77ea003742b9540e3dd377d615e2b26f2996`.
Of 267 specialised archetypes, 212 merged and 55 were refused. All 65
marked `PASS` merged. The five files previously refused for a shared
count were the only ones whose verdict or reason changed.

| File | Result and review |
| --- | --- |
| `CLUSTER.use_node-occ_override` | Merged. The two replacements share one optional place. The fixture is marked `PASS`. |
| `CLUSTER.lab_analyte-cholesterol` | Merged. The redefinitions of `id2` share its upper bound across a skipped level. |
| `OBSERVATION.pathology_test-lipids` | Merged. The alternatives below the nested container retain the limit of `id79`. |
| `CLUSTER.move-joint` and `CLUSTER.move-spine` | Still refused. Each redirects a `use_node` to a different target. The merger cannot establish narrowing (`A-187`). |

Only the first three paths change in the regression baseline. None was
marked as an expected failure. Four fixtures marked with faults still
merge as in runs 16 and 17 (`VARXID`, `VARXR`, `VDIFP`, and `VDIFP1`).
A merge says nothing about whether a record using a proxy can be fully
checked.

Of the 55 refusals, 35 cite an AOM2 rule, 14 lack a parent that builds,
and three have a parent that fails to merge. The remaining three use
unsupported features. Two redirect a reference and one changes a slot's
assertions.

## Run 21 — 2026-12-29, local references (`K15.32`, `K15.41`, `A-188`)

Replayed the specialised archetypes from run 20 before and after adding
the shared target lookup, using `496fd8e` as the starting point. The
`OPENEHR_ADL_CORPUS_FLAT_REPORT` files were byte-identical for all 267
paths, including the reasons for the 55 refusals. The two `CLUSTER.move`
specialisations still redirect references to different objects. The
merger still refuses those edits. This corpus measures merging only.
The record checks in `archetype_matching` exercise resolved references.

## Run 22 — 2026-12-29, redefined reference targets

Compared the full merge reports from `1f9a116` and the working tree on
the same inputs as run 21. All 267 rows were identical, including the
reasons and paths of refusals. The two `CLUSTER.move` fixtures explicitly
redirect a proxy to a different sibling, outside ADL 2 §9.5.6. Neither
is a reference following the redefinition of its existing target.
The local tests for `K15.43` cover unique replacements and exclusion of a
referenced object with a separate local count (`A-189`).

## Run 23 — 2026-12-31, OPT 1.4 templates and their records (`K15.53`, `A-193`, `A-194`)

The first run on templates. The corpus is `ehrbase/openEHR_SDK` (Apache-2.0) at
`53675f93`, read in place: 75 `.opt` files, 71 of them distinct. The runner is
[`openehr/tests/opt14_corpus.rs`](../tests/opt14_corpus.rs):

```sh
OPENEHR_OPT14_CORPUS=/some/where/openEHR_SDK \
  cargo test --test main opt14_corpus:: -- --ignored --nocapture
```

| Templates | Before | After |
| --- | --- | --- |
| Read | 0 | 71 |
| Refused | 75: 60 for `C_CODE_PHRASE`, 13 for `&#13;`, 1 for `C_DV_SCALE`, 1 for `CDATA` | 4 |

Of the four, `section_cardinality.opt` asks for eight sections where one is
allowed, so no record satisfies it. The other three files (two templates) have an
`ARCHETYPE_SLOT` with an empty `node_id`, which AOM2 does not allow.

Each of the SDK's compositions that this crate can read and whose template is there
was then checked against it, 31 in all:

| Verdict | Records | Reading |
| --- | --- | --- |
| Conforms | 12 | |
| Unchecked | 2 | `DV_INTERVAL<DV_DATE_TIME>` (`A-150`), and a time pattern |
| Violates | 15 | An embedded archetype whose root has no `archetype_details`, and so is not known for one |
| Violates | 1 | `minimal_action2_1.json`: `is_integral`, which the model computes and no path reaches |
| Violates | 1 | `ips_invalid.json`, which is meant to |

The run found `A-194`: before it was fixed, `ips_canonical.json` had 26 violations,
and `compo_corona.json` and `name-test.json` were refused too.

## Run 24 — 2026-12-31, roots without `archetype_details` (`A-195`)

Run 23 again, after `A-195` was fixed. The templates read are the same.

| Verdict | Run 23 | Run 24 |
| --- | --- | --- |
| Conforms | 12 | 17 |
| Unchecked | 2 | 7 |
| Violates | 17 | 7 |

What is unchecked is `DV_INTERVAL<DV_DATE_TIME>` (`A-150`), a time pattern, or a
choice the record does not settle. The seven violations were each read against the
template:

- Five are the record's own: codes the template does not have
  (`datetime_tests.json`, `duration_tests.json`), names it does not allow and
  elements it requires (`compo_feeder_audit_details.json`,
  `virology_finding_with_specimen.json`), and an
  `action_archetype_id` that holds the escapes of the pattern it should match
  (`minimal_instruction.json`).
- `ips_invalid.json` is meant to be invalid.
- `minimal_action2_1.json` was this crate's: `is_integral` was reached by no path.
  It conforms since `A-196` was fixed the same day, which makes 18, 7 and 6.

## Run 25 — 2026-12-31, ADL 1.4 conversion (`A-198`)

`am::convert_adl14` over the 593 `.adl` files of the library (`093c77ea`). The
[baseline](../../scripts/corpus-verdicts.tsv) holds the verdict of each.

| | Before | After |
| --- | --- | --- |
| Converted | 0 | 563 |
| Refused | 593 | 30 |

What is still refused:

| Files | Reason |
| --- | --- |
| 10 | A slot with no code, which AOM2 requires |
| 8 | A container whose children cannot fit its `cardinality` |
| 6 | No `concept` section, which the ADL 1.4 grammar requires |
| 3 | The same code defined twice |
| 3 | An empty term text, `<...>` for a value, and a misspelled `term_binding` that is not empty |

**Checked against ADL 2 editions.** The library also has ADL 2 files of many of the
same archetypes, made without this crate. 360 pairs were compared by the classes,
counts and value constraints under each path, leaving out what only repeats the
Reference Model:

| Pairs | Difference |
| --- | --- |
| 235 | None |
| 59 | Only the count of an object for which neither file states one |
| 37 | Only counts in `CEN-EN13606` archetypes. This crate does not know that model, and the ADL 2 file does not say that the attribute is a container |
| 18 | Another revision: elements added, or slots filled |
| 10 | The same value written another way, such as `P0W` and `PT0S` |
| 1 | Codes renumbered |

**What an unstated count means.** ADL 1.4 says `1..1`. The OPT 1.4 templates of run
23 can test that, since a template may narrow a count and never widen it. They use
such objects 46 times:

| Uses | Count in the template | |
| --- | --- | --- |
| 35 | `1..1` | |
| 8 | `0..1` | The root of an embedded archetype, which has the count of its slot |
| 3 | `0..1` | `at0020` of `ACTION.medication.v1`, from a later revision: its text differs |

So the default is as the text says.

## Run 26 — 2026-12-31, `matches {*}` in ADL 2 (`K15.54`, `A-199`)

`am::parse_definition` over the definitions of the same library (`093c77ea`).

| Files | Parsed before | Parsed after |
| --- | --- | --- |
| `.adls` | 1,136 | 1,142 |
| `.adl` | 33 | 70 |

No definition that parsed before is refused. The 6 `.adls` files are still not built,
for other reasons. An `.adl` file is ADL 1.4, whose definition means something else
to this reader: `am::convert_adl14` is the one for it (`K15.52`).

`am::parse_adl2` reads 1,006 of the 1,379 `.adls` files whole, up from 875. It now
keeps an archetype whose `description` or `annotations` it refuses, and reports the
refusal (`K15.49`). 131 files are read that way. The first reason is most often a
`copyright` in a description item, an item with no `purpose`, or no
`original_author`.

Earlier runs call the refusal of `matches {*}` correct. It was not: ADL 2 recommends
that parsers accept it.

## Run 27 — 2026-12-31, patterns and type parameters (`K15.55`, `K15.56`)

The records and templates of Run 23, before and after validation applied temporal
patterns and checked the parameters of generic types.

| Records | Before | After |
| --- | --- | --- |
| conform | 18 | 20 |
| unchecked | 7 | 5 |
| violate | 6 | 6 |

`interval_partial_date.json` and `nested.json` now conform. No record has a violation
it did not have. Four of the five left hold the root of an archetype other than the
one the template names, and nothing there says whether it specialises that one.

The patterns were also counted in every library archetype and template that is read,
1,641 files. All of them are patterns ADL 2 allows, so none is reported unchecked.

## Run 28 — 2027-01-01, openEHR's ITS-JSON schemas (`A-202`, `A-203`)

`specifications-ITS-JSON` at `14387ce`, `openehr_rm_1.1.0_all.json`, with the
Python `jsonschema` package's draft 7 validator. Run by hand; nothing in CI
repeats it.

Writing: the composition of `tests/canonical_json.rs` that covers every
modelled class, the `openehr-json` fixtures that are meant to be clean, and the
`EHR`, `EHR_STATUS`, `COMPOSITION`, `ORIGINAL_VERSION` and `REVISION_HISTORY`
responses of the service's HTTP tests all validate, but for `EHR.contributions`
(`A-203`).

Reading: for each class the schema defines, the fullest document it permits was
generated and deserialized. Where a subclass was chosen for a parent's place,
attributes were dropped (`A-202`). With parents chosen, what was not reproduced
was `DV_QUANTITY.property`, which the schema has and RM 1.1.0 does not declare,
and `TERMINOLOGY_CODE.uri`, which the schema writes as an object and this crate
reads as a string, in a class no record holds.

What the crate writes for each class it read back from those documents, 74 of
them, validates against the schema. With a wrong `_type` put in each place the
schema makes polymorphic, every place with an abstract declared type refused it;
references wrote it back (`A-204`).

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used
with the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
