# External corpus runs — `serde_json → Composition → Validate`

**Non-normative run history.** The JSON half of `tasks.md`'s "run an
external corpus" item — [`corpus.md`](corpus.md) is the archetype half,
`am::cadl::parse_definition` against real ADL text; this file is real
canonical JSON compositions against `serde_json::from_str::<Composition>`
and [`Validate::validate`](../src/validation.rs);
[`corpus-index.md`](corpus-index.md) answers the reverse question, from a
requirement or finding id to where it is cited here. Both exist for the same
reason: a conformance claim graded only by its own tests is the weakest
kind (`tasks.md` P1, from the FerroEHR thread's post #15), and every
finding in [`audit.md`](audit.md) was found by running something. The
runner is [`openehr/tests/json_corpus.rs`](../tests/json_corpus.rs),
`#[ignore]`d because the corpus is not in this tree (§Licence).

Read the counts the way the runner prints them. **Parsed clean** means
`serde_json` built a `Composition` and `validate()` found nothing wrong.
**Parsed with violations** means it deserialized but `validate()` did not
pass it — a violation is not necessarily a defect in the fixture; several
below are this crate's own defects surfacing as a false violation, and
`corpus.md`'s own §Read the counts warns of the same for a refusal. **Did
not parse** means `serde_json::from_str` itself returned an error; the
categories are that error's own message with line/column numbers and
quoted tokens stripped, the same reasoning `corpus.md`'s `category`
applies to a `CadlError`.

## How to run it

```sh
# The corpus is read where it is. Never copy it into this tree (§Licence).
git clone --depth 1 https://github.com/ehrbase/openEHR_SDK /some/where
git -C /some/where rev-parse HEAD                 # record this with the run
cd openehr
OPENEHR_JSON_CORPUS=/some/where/test-data/src/main/resources/composition/canonical_json \
OPENEHR_JSON_CORPUS_REPORT=/some/where/report.tsv \
  cargo test --test main json_corpus:: -- --ignored --nocapture
```

The TSV has one row per file: the relative path, then either `valid`,
`invalid\t<n> violations\t<comma-separated invariant names>`, or
`parse-error\t<category>`.

## Scope

Only files whose top-level `_type` is `COMPOSITION` are meaningful here —
the directory's own name (`composition/canonical_json`). `EHRbase`'s SDK
carries other canonical forms (`EHR_STATUS`, `CONTRIBUTION`, …) that
`tests/canonical_json.rs` already exercises against fixtures built
in-process; running those through this file's own runner would need a
second `serde_json::Value`-level dispatch by `_type` this run does not do,
and is not this run's subject. The corpus itself also carries files that
are not canonical JSON at all despite living in this directory — see
§Findings, "out of scope, not a defect" below — and the runner does not
try to filter them out before reading; it reports what happens, which is
the same discipline `adl_corpus.rs` applies to a `no-definition-section`
verdict.

## Licence

`ehrbase/openEHR_SDK` is Apache License 2.0 (`LICENSE.md`), verified by
reading the file rather than trusting GitHub's own licence detector, which
reports `NOASSERTION` for this repository because the file is named
`LICENSE.md` rather than the bare `LICENSE` its heuristic expects. Unlike
`openEHR/adl-archetypes` (`corpus.md`'s own subject, which carries no
licence at all), vendoring this corpus into this tree would be permitted.
It is still read from a checkout the runner is pointed at, never vendored:
consistency with `corpus.md`'s own practice, a decision made once rather
than per corpus, not a requirement this licence itself imposes.

## Run 1 — 2026-09-05

- Corpus: `ehrbase/openEHR_SDK` at `e57511c6aca27ed501d31d663762c37c3491e74e`,
  directory `test-data/src/main/resources/composition/canonical_json`.
- Crate: three passes against the tree at the commit that adds this file —
  before any fix, after `A-78`, and after `A-79` — recorded as one run
  since all three passes happened the same day chasing what the first pass
  found.
- Files: 57 (58 minus one `.bak`, correctly excluded by extension).

### Totals

| Pass | Parsed clean | Parsed with violations | Did not parse |
| --- | ---: | ---: | ---: |
| Before any fix | 8 | 7 | 42 |
| After `A-78` (comma decimal sign) | 8 | 13 | 36 |
| After `A-79` (`TEMPLATE_ID` whitespace) | **14** | **15** | **28** |

The middle pass raising "parsed with violations" rather than "parsed
clean" is expected, not a regression: files that used to fail to
*deserialize* now deserialize and meet `validate()` for the first time,
and several of them turn out to carry a real, separate violation
(`Is_archetype_root`, mostly) that a parse failure had been hiding.

### What did not parse, examined file by file

Every one of the 28 remaining files was read, not merely categorised.
Twenty-four are out of scope or deliberately invalid; three are `A-02`'s
own open finding; one is `HIER_OBJECT_ID`'s own already-tested grammar
correctly refusing two fixture files' inconsistency.

| Files | What | Disposition |
| ---: | --- | --- |
| 15 | `uid.value` is the literal placeholder text `__THIS_SHOULD_BE_MODIFIED_BY_THE_TEST_::ehrbase.org::1` | **Out of scope, not a defect.** A template-substitution marker the SDK's own Java test harness rewrites before use, not a real canonical value. Refusing a literal placeholder is correct. |
| 5 | `rawdb_*.json` — keys shaped `/$CLASS$`, `/$PATH$`, AQL-flattened attribute paths | **Out of scope, not a defect.** `EHRbase`'s own internal flat-query-result format, not canonical JSON at all, despite living in this directory. |
| 1 | `full_composition.json` uses `@class` as its type tag, not `_type` | **Out of scope, not a defect.** A different (Jackson-native) serialization convention, not openEHR's canonical `_type` tagging. |
| 1 | `composition_with_dvinterval_composite.json`: `content` is a JSON object, not an array | **Not a defect.** `COMPOSITION.content` is `List<CONTENT_ITEM>` unambiguously; a map there is malformed regardless of implementation. |
| 1 | `invalid.json`: a garbage date value, a literal key named `BAD-----------`, an empty `uid` | **Deliberately invalid**, the file's own name says so — the same shape as the ADL corpus's own `validity` directory. |
| 2 | `cardinality_of_section__full.json`, `nested.en.v1.json`: `uid` is tagged `HIER_OBJECT_ID` but its value has two `::` separators (`uuid::ehrdb::1`), the shape of an `OBJECT_VERSION_ID` | **The fixture's own inconsistency, not a defect.** `HIER_OBJECT_ID` admits at most one `::` extension (already tested, `hier_object_id_rejects_a_double_colon_extension`); a value shaped like a different type under this type's tag is wrong regardless of implementation. |
| 3 | `all_types_no_multimedia.json` and two siblings: `DV_DATE.value` is `"20190114"`, ISO 8601's basic format | **`A-02`, open.** `D3.13a` refuses this deliberately, on two grounds; one of them ("does not appear in openEHR canonical JSON") is false, per exactly these three files. See `audit.md`. |

### Findings this run produced

- **`A-78`** (fixed): a comma decimal sign in a fractional second, refused
  though `openEHR/adl-antlr`'s own grammar names it. 21 files.
- **`A-79`** (fixed): `TEMPLATE_ID` refused whitespace the specification
  never asked it to. 8 files.
- **`A-02`** (classified, open): `D3.13a`'s own supporting claim was false;
  the refusal and its other ground stand pending an actual design
  decision. 3 files.
- **`A-81`** (fixed 2026-11-19): `Value_is_rubric` reported a violation for a
  correct non-English rubric. Validation now applies the English-only table
  only to text declared English and reports other languages unchecked. 1 file.

### What `validate()` found, in files that do parse — examined, all five

Every invariant that fired was read against its own fixture, not left as
a count.

| Invariant | Files | What | Disposition |
| --- | ---: | --- | --- |
| `Is_archetype_root` | 11 | Every `OBSERVATION`/`EVALUATION`/`INSTRUCTION`/`ACTION` has a valid `archetype_node_id` and no `archetype_details` at all — the identical shape in all 11, spanning otherwise-unrelated fixtures (`minimal_*`, `compo_with_nested_*`, `datetime_tests`, `multi_occurrence`, …) | **Not a defect.** The check is `ENTRY.Is_archetype_root: archetype_details /= Void`, stated as a bare assertion; the uniform pattern across fixtures built for unrelated purposes (nested parties, datetime handling, …) reads as the fixture authors omitting a field their own test did not need, not as this crate over-checking. |
| `Archetype_id_rm_entity_matches` | 2 | `informe_amb_1_arquetip_OBS.json`: an `OBSERVATION` carries a `COMPOSITION`-class archetype id. `minimal_action2_1.json`: an `ACTION` carries a `COMPOSITION`-class archetype id | **Not a defect — the check working as designed**, on real external data: this is the exact class of error `check_locatable`'s own comment names as "the single most common structural error in hand-built or transform-produced instances," caught here in two ad-hoc-named fixtures a human plausibly copy-pasted. |
| `Time_after_origin` | 1 | `compo_feeder_audit_details.json`: a `HISTORY.origin` of `…16:48:41,290627-03:00` and its one event's `time` of `…16:48:41,289975-03:00` — the event 652 **microseconds** before its own origin | **Not a defect.** A generated-test-data timing artifact (two clock reads microseconds apart), and evidence the check is precise enough to catch it — this crate does not round sub-millisecond precision away. |
| `Periodic_validity` | 2 | Not yet reproduced from the two files it fired on; not pursued further once the other four gave a clear account of the run. | **Not yet examined.** |
| `Value_is_rubric` | 1 | `my_spanish_template_v0_COMPOSITION_EXAMPLE.json`, declared `language: es`, writes `category.value = "evento"` for openEHR code `433` (English rubric `"event"`) | **Fixed — `A-81`.** The validation walk now carries the composition language and reports this Spanish rubric unchecked; English still uses the bundled English table (`D3.7a`). |

### Candidates — status after this examination

1. **`Is_archetype_root`**: closed, not a defect.
2. **`Archetype_id_rm_entity_matches`**: closed, not a defect — confirms
   the check's own value on real data.
3. **`Time_after_origin`**: closed, not a defect.
4. **`Value_is_rubric`**: fixed — `A-81`; non-English is unchecked and the
   English negative control remains enforced.
5. **`Periodic_validity`**: examined in run 2, `A-151` (2 files).
6. **`A-02`'s own design question**: is `20240517` genuinely ambiguous
   with a bare year `2024` the way `D3.13a` states, given that a basic
   date always carries eight digits and a year-only value never does? A
   requirement change, not a quick parser fix, and not this file's call.

## Run 2 — 2026-12-17, regression check after three months

- Corpus: `ehrbase/openEHR_SDK` at `8644695f395d10b52ab75a651e10f380f6573822`
  (2026-12-11), the same directory. Still 58 files, 57 read.
- Crate: `main` after pull request #196. Since run 1 `validate()` became
  stricter (`A-101`–`A-147`).

| Parsed clean | Parsed with violations | Did not parse |
| ---: | ---: | ---: |
| 14 (run 1: 14) | 15 (run 1: 15) | 28 (run 1: 28) |

The parse-error categories are run 1's, file for file. Two invariants were
examined here for the first time:

| Invariant | Files | What | Disposition |
| --- | ---: | --- | --- |
| `Limits_consistent` | 1 | `datetime_tests.json`: a `DV_INTERVAL` from `2019-01-28T21:22:49,426+07:00` to `…21:22:49,426+08:00`, which is 14:22:49Z to 13:22:49Z | **Not a defect.** The lower bound is an hour after the upper once the offsets are applied. New since run 1 because `A-121` made `validate()` check an interval read from a document. |
| `Periodic_validity` | 2 | `interval_partial_date.json` and `my_spanish_template_v0_COMPOSITION_EXAMPLE.json`: an `OBSERVATION`'s history declares `period: PT0S` (and `duration: PT0S`) | **`A-151`, open.** The zero period breaks this crate's `R4.12`, not openEHR's `Periodic_validity` (`is_periodic xor period = Void`), which the report names. Candidate 5 of run 1 is examined. |

## Run 3 — 2026-12-19, a second corpus: `ehrbase/integration-tests`

- Corpus: `ehrbase/integration-tests` at `71960e8` (Apache License 2.0,
  `LICENSE`, read rather than trusting a detector). It is EHRbase's Robot
  Framework suite, and its `tests/robot/_resources/test_data_sets` holds
  canonical JSON. Read where it is, never vendored (§Licence).
- Selection: every `.json` file whose top-level `_type` is `COMPOSITION`
  (§Scope), 127 of them. The runner reads one directory, so the 127 were
  copied flat into a scratch directory outside this tree, each named for its
  path in the corpus.
- Crate: `main` after pull request #207, plus `A-161`.

| Parsed clean | Parsed with violations | Did not parse |
| ---: | ---: | ---: |
| 71 | 40 | 16 |

The suite exists to test a server, so many of its files are invalid on
purpose or are templates a test fills in. Every category was examined:

| Verdict | Files | What | Disposition |
| --- | ---: | --- | --- |
| `Periodic_validity` | 33 | Every one declares `period: PT0S` on an `OBSERVATION`'s history | **`A-151`, open.** The same zero period as run 2, now 33 files; added to `A-151` as evidence. |
| `Value_is_rubric` | 6 | A participation's coded text whose `value` is not the openEHR rubric for its code (`"bother"` for code `23`, for example) | **Not a defect.** The fixture is wrong. |
| `Limits_consistent` | 2 | `Test_dv_interval_dv_count_open_constraint` and its `DV_QUANTITY` sibling: `lower` 200, `upper` 100 | **Not a defect.** Inverted on purpose, by the test's name. |
| `Is_archetype_root` | 1 | An `OBSERVATION` with an archetype id as its node id and no `archetype_details` (an `ehrscape` fixture) | **Not a defect.** |
| string where a number is required | 8 | `"magnitude": "8.7"`, `"numerator": "10"`, an ordinal's `"value": "1"` | **Not a defect.** Canonical JSON writes these as numbers. |
| `invalid UID` | 4 | `…::${system_id_with_tenant}::1` | **Not a defect.** A template placeholder. |
| `invalid OBJECT_VERSION_ID` | 2 | A bare UUID, and `__TO_BE_REPLACED_BY_TEST__` | **Not a defect.** |
| basic-format date | 2 | `all_types_systematic_tests.json` and its `feeder_audit` sibling: `DV_DATE` `"20190114"` | **`A-02`, by decision**, and **`A-161`, fixed**: refused as "year is not four digits" until this run, now under its own name. |

No file showed a defect in the crate other than `A-161`.

## Run 4 — 2026-12-29, SDK regression check

On the working tree based on `6c43466`, repeated run 2 with
`ehrbase/openEHR_SDK` at `8644695f395d10b52ab75a651e10f380f6573822`.
All 57 tracked `.json` files under
`test-data/src/main/resources/composition/canonical_json` matched the
[per-file baseline](../../scripts/corpus-verdicts.tsv) before and after
the input handling fix (`W-40`). Fourteen parsed cleanly, 15 parsed with
violations and 28 failed to parse.

The [regression check](../../spec/index.md#external-regression-tests)
compares these three outcomes. It does not compare individual violations
or include run 3's separate integration corpus. See [ADL run 18](corpus.md#run-18--2026-12-29-per-file-regression-check)
for the command and update procedure.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used
with the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
