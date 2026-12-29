# CLAUDE.md

Guidance for Claude Code working in this repository.

Read [`AGENTS.md`](AGENTS.md) for the full operational guide and
[`agents/`](agents/index.md) for topic guides. This file is the short version
plus the things that specifically trip up automated work here.
[`openehr-rust-maintainer-skill/SKILL.md`](openehr-rust-maintainer-skill/SKILL.md)
is the same guidance, condensed into a Claude Code Skill, for a session that
has not loaded this file. [`openehr-skill/SKILL.md`](openehr-skill/SKILL.md)
is a different skill: openEHR concepts, not this repository's conventions.

**Not normative.** The specifications decide what must be true (`W0.2`):
[`spec/index.md`](spec/index.md), [`spec/databases/`](spec/databases/index.md),
[`openehr/spec/`](openehr/spec/index.md).

## Layout

Twenty-two crates, **each its own Cargo workspace**. There is no root workspace —
run cargo from inside a crate directory. Eight are published at 0.21.0; the other
fourteen are `publish = false`.

**0.21.0 (2026-12-29)**: archetype validation follows `use_node` references,
flattening preserves `exclusive_redefinitions` and nested references in excluded
targets (`lib:K15.43`), and `am::parse_annotations` reads ADL 2 `annotations`
(`lib:K15.47`). **0.20.1 (2026-12-27)** keeps rejected JSON values out of diagnostics
and requires persistent SQLite paths in the service.
**0.20.0 (2026-12-25)**: slot rules, text patterns and the parents of
a specialised archetype are evaluated (`lib:K15.44`–`lib:K15.46`), so much that was
unchecked now passes or is a violation. **0.19.0 (2026-12-24)**: checking a record against an archetype
gives different answers (`lib:A-177`–`lib:A-182`), and `am::flatten` merges a
specialised archetype with its parent. **0.18.0 (2026-12-24)**: an unstated `existence` is `None`
(`lib:A-173`), and the MSRV is 1.99. **0.17.0 (2026-12-24)**: times are compared by what they mean, in AQL too (`lib:A-166`,
`db:D-57`), and `aql::IdentifiedPath` gained a field. **0.16.0 (2026-12-16)**: paths reach the whole record (`lib:A-136`–`lib:A-147`),
`CONTRIBUTION.versions` holds references (`lib:A-103`), and every crate requires `serde_json` 1.0.149
(`spec/audit.md` **W-32**). **0.15.0 (2026-12-10)**: reading a document no longer drops attributes
(`lib:A-101`) and `validate()` is stricter (`lib:A-102`, `lib:A-105`). **0.14.0 (2026-12-08)**:
`openehr_store::Store` gained a required method (`db:H5.25`). **0.13.1 (2026-12-07)**, a patch for two crashes in
`am::parse_definition` (`lib:A-98`, `lib:A-99`). **0.13.0 (2026-12-05)** refuses commits 0.12.0 accepted and
changes the signature of `openehr_store::check_commit_rules`. 0.12.0
(2026-12-03; of 0.11.0 only `openehr` reached the registry) refuses some inputs
0.10.0 accepted. 0.10.0 is the other one to know about: three breaking changes to the Archetype Model surface (`lib:A-63`,
`lib:A-69`, `lib:A-71` -- the last makes `occurrences` an `Option` on every
`C_OBJECT` constructor), the bounded AQL executor in `openehr-store`, and an
MSRV raise from 1.96 to 1.97 (the N-2 formula; `RV6` makes that a minor bump).
0.9.0 (2026-09-02) made `CObject::occurrences()` return
`Option<&MultiplicityInterval>` and fixed a side-effecting call inside
`debug_assert!` that silently broke ADL header parsing in release builds
(`lib:A-57`) -- `cargo test` never caught it, since it builds in the `dev`
profile. Earlier history, including 0.8.0's MSRV move and the `Real` /
`PartialOrd` changes, is in [`CHANGELOG.md`](CHANGELOG.md). Read
[`agents/publishing.md`](agents/publishing.md) before touching a version
number; it is the only file that tracks this, and four others state the version
without tracking it (`spec/audit.md` **W-10**).

| Crate | Role | Level |
| --- | --- | --- |
| `openehr` | RM types, validation, paths, AQL, security | library |
| `openehr-store` | schema, projection, commit rules, conformance suite | library |
| `openehr-sqlite` | SQLite dialect **and a store** | **Verified** |
| `openehr-postgresql` | PostgreSQL 18 dialect and store | **Verified** |
| `openehr-mysql` | MySQL 8.4 dialect | **Schema** |
| `openehr-mariadb` | MariaDB 11.4 dialect | **Schema** |
| `openehr-mssql` | SQL Server dialect | **Schema** |
| `openehr-oracle` | Oracle dialect | **Schema** |
| `openehr-axa` | HTTP service: Axum, Axa, PASETO verification | not published |
| `openehr-assets` | regenerates `assets/`; fails on a stale one | not published |
| `openehr-aql` | AQL inventory, formatting, parameter binding; CLI | not published |
| `openehr-json` | canonical JSON read by `_type`, validated, loss reported; CLI | not published |
| `openehr-archetype` | whole ADL files, a verdict for every file; CLI | not published |
| `openehr-server` | runs `openehr-axa`; preflight `check` of its configuration | not published |
| `openehr-fuzz` | fuzz harness for the RM parsers | not published |
| `openehr-<engine>-fuzz` × 6 | dialect fuzz harnesses | not published |

`openehr-axa` is outside the conformance ladder: every rung there is defined by
DDL, a `Store`, or a database server (`W0.32`). It states evidence instead.

## Commands

```sh
cd <crate> && cargo test
# `RUSTFLAGS="-D warnings"` is what CI sets. Without it a lint that fires only
# under `-D warnings` passes locally and fails in CI -- which is how
# `openehr-axa` went red on `clippy::unused_async_trait_impl` after a local
# run reported clean.
cd <crate> && RUSTFLAGS="-D warnings" cargo clippy --all-targets

# everything
bin/check-crates   # exits nonzero, naming the crates, if any fails

# regenerate the committed assets, or fail if what is committed is stale
(cd openehr-assets && cargo run -- write)   # or: -- check

# the documentation's counts, versions, levels, and shared blocks
python3 scripts/check-docs.py               # or: --fix

# llms.txt / llms.json, regenerated from one curated list so the two cannot drift
python3 scripts/generate-llms-files.py      # or: --write

# benchmarks (criterion). `--test` is the one-iteration form CI runs.
(cd openehr && cargo bench)
(cd openehr-store && cargo bench -- --test)

# verify a dialect against a real engine (needs podman)
sh openehr-store/scripts/verify-schema.sh postgresql|mysql|mariadb
```

Faster local runs with cargo-nextest (optional; CI keeps `cargo test`). Every
crate has a `.config/nextest.toml`; from a crate directory:

```sh
cargo nextest run --no-fail-fast   # one process per test; retries are off
cargo test --doc                   # nextest skips doctests, so run both
```

The `#[ignore]`d live-server tests of `openehr-postgresql` stay ignored, as under
`cargo test`; `cargo nextest run --run-ignored all` runs them (they need a
server) in a one-thread `live-db` group so binaries do not share it at once.

Lints are `deny` (`missing_docs`, `missing_errors_doc`, `missing_panics_doc`),
`unsafe_code` is `forbid`, clippy runs at `pedantic`. **The tree is at zero
warnings — keep it there.**

## The five rules

1. **Never claim more than is verified** (`W0.3`). "The same code path works
   elsewhere" is not evidence. Every finding in
   [`spec/audit.md`](spec/audit.md) is a version of this.
2. **A gap not written down reads as a pass** (`W0.4`). Found something wrong and
   can't fix it now? Add it to the audit register.
3. **A guard is only as wide as its input list.** The cross-dialect check
   compared five of six dialects, and the sixth was a copy of another.
4. **Never create a crate by copying a sibling.** That is exactly how
   `openehr-mariadb` became `openehr-mysql` under another name.
5. **Specification first** (`W0.19`). Write the requirement down before the
   commit lands.

## Things that will trip you up

- **`spec/databases/` was rewritten on 2026-08-01** from an imported FHIR
  specification. Withdrawn requirements keep their numbers in a table at the foot
  of each section — a citation to `M3.4` resolves to "withdrawn: shredding", not
  to nothing. New requirements start after the highest previously used ordinal,
  so §3 begins at `M3.19`. Do not renumber.
- **Two spec trees allocate the same identifiers.** `lib:S1.4` (no Archetype
  Model — **withdrawn 2026-08-26**, reversed by `lib:S1.21` and §15, and still
  resolving because ids are permanent) and `db:S1.4` (declare an engine floor) are different requirements.
  Qualify citations with `lib:` or `db:` (`W0.5`).
- **A published version is immutable, and one here is permanently wrong.**
  `openehr` 0.1.0 went out with a `repository` pointing at an unrelated project.
  0.1.1 and 0.2.0 fixed it; 0.1.0 still says it. Read
  [`agents/publishing.md`](agents/publishing.md) before any publish.
- **Read the last CI run before believing any claim about CI.** `gh run list`.
  This file said "CI is green" while the `fuzz / openehr` job had been red on
  `main` for seventeen days, and the bug it had found was a `WHERE` clause
  silently matching nobody (`lib:A-37`). A red job on the default branch is as
  visible as a signal gets, and it was still missed.
- **`openehr-sqlite` and `openehr-postgresql` are at Verified.** The other
  engine crates are at Schema and must not be promoted without evidence. Do not write text
  implying more continuity than a job actually provides; a specification here
  once claimed a workflow file that never existed.
- **`ColTy` is deliberately not `#[non_exhaustive]`.** Adding a variant *should*
  break all six dialects at compile time. Do not add a `_` arm to silence it —
  that is how one engine silently acquires another's types.
- **`Cargo.lock` is committed** in every crate, unusually for libraries. Leave it.
- **Fuzz properties live in `openehr_store::conformance`,** not in the fuzz
  crates. A target is a thin call. Do not inline an assertion into six crates.
- **Each engine crate has a dialect annex** at `spec/14-<engine>-dialect.md`.
  A departure from a core requirement goes there as a numbered `M14.x`, not in a
  code comment — `db:C0.16` calls an undeclared departure a defect.
- **Rustdoc examples are compiled and run.** Do not add `no_run` or `ignore` to
  make one pass; that turns a checked claim into an unchecked one.
- **Times are two columns.** `…_text` is authoritative and exact; `…_utc` is
  derived and nullable. Never collapse them, and never make the derived column
  non-nullable — `2024-05` is a date known to the month, not `2024-05-01`.
- **Canonical JSON must be stored in a byte-preserving type** (`db:M3.43`). Not
  `jsonb`, not MySQL's `JSON`. Both reorder keys, and MySQL rewrote a magnitude
  of `1.10` as `1.1` — a clinical precision loss, independent of any digest.
  `db:D-08` measured it. `conformance::check_dialect` refuses those two
  spellings, and `verify-schema.sh` round-trips the bytes through a real server.
- **A constructor validates and `Deserialize` does not.** `OriginalVersion::new`
  and `Ehr::new` check invariants; the derived `Deserialize` writes fields
  straight in. Anything arriving as JSON must be run through `validate()`, and
  the store does (`lib:A-23`). Adding a rule to a constructor alone leaves the
  path an HTTP service takes unchecked.

  **So no accessor may rely on a constructor's guarantee.** `DvUri::scheme()`
  read `.expect("constructor guarantees a scheme")`, with rustdoc saying
  "# Panics — Never". `{"value":"nocolon"}` deserialized cleanly and panicked
  (`lib:A-36`, `lib:D3.30a`). If a type derives `Deserialize`, every method on it
  must be total for *any* field values, and `validate()` is what reports the bad
  ones. Check the `_ => {}` arm in `Validate for DataValue` when you add a
  variant: that arm is how a whole class of values reached no check at all.

  **A new accessor must be read by `validate()`.** `openehr/tests/validation_reach.rs`
  fails when a public RM accessor returning a checkable type (a structure, a
  coded text, an interval, a multimedia value, …) is called nowhere in
  `validation.rs`. Six findings in one day (`lib:A-127`–`lib:A-132`) were such
  a field: a folder, a party's parts, an instruction's workflow details, an
  attestation. Check the field in `validate()`; allowlist it in that test only
  with the reason it needs no check. Its second test fails when a field holding
  such a value has no accessor of its own name at all (`lib:A-135`). A reference
  type, by contrast, is checked
  by its *reader* (`lib:I2.21a`), not by `validate()`.
- **Nothing may index a column an engine cannot search.** A schema test refuses
  an index over `LongText` or `Json`; searching one needs the adjuncts of
  [`spec/databases/search-adjuncts.md`](spec/databases/search-adjuncts.md), and
  none is emitted anywhere (`db:P6.18`).
- **`openehr` and `openehr-store` depend inward only.** A CI job reads the
  manifests, dev-dependencies included — a probe once added `openehr-store` as a
  dev-dependency of `openehr`, a cycle, and everything still built and passed.
- **The Gregorian leap rule lives in exactly one place.** `iso8601::days_in_month`
  is `pub(crate)` for that reason. It was copied into `rm::data_structures` once
  already, and the copy — identical but for its fallback arm — was never run by
  any test (`lib:A-33`). A calendar rule fixed in one of two copies is a rule
  that disagrees with itself, which is `W-01` one level down.
- **A path that resolves to nothing is not an error.** `Node::children` answers
  an attribute a class does not have with an empty vector, deliberately, so a
  wrong attribute is `NoMatch`. The consequence is that **deleting a match arm
  from the navigation table is silent** — the path stops resolving and an AQL
  query returns no rows, which reads as "no such record". Fifty such arms had no
  test (`lib:A-28`). Add an attribute to `path.rs`, add a row to
  `every_navigable_attribute_of_a_*_node_reaches_its_value`.

  **An attribute with no arm at all fails the build.** `tests/navigation_reach.rs`
  lists every public accessor of a class a path can stand on and fails when one
  is answered by no arm of `Node::children` and not listed there with a reason
  (`lib:Q12.7k`). Twelve findings (`lib:A-136`–`lib:A-147`) were such an
  attribute — `c/context/start_time/value`, `…/defining_code/code_string`,
  `c/uid/value` all matched nothing. It matches by name and reads only the code
  before `#[cfg(test)]`, so a name answered for one class hides it on another
  (a participation's `time` was found by hand, `lib:A-145`).
- **A negative AQL number is signed by the parser, never the scanner.**
  `WHERE o/value/magnitude > -2.5` parses (`Q12.9b`; `lib:A-27` is fixed): the
  sign is resolved at operand position. Do not move it into the number scanner —
  `-` also separates the parts of an archetype id, and a scanner that read
  `-EHR` as a sign would break `[openEHR-EHR-…]`.
- **The documentation's counts and versions are checked** (`W0.39`).
  `python3 scripts/check-docs.py` derives the crate count, the published
  version, the fuzz-target count, the tutorial count, the CI job list, and every
  crate's conformance level from the tree, and fails when a document disagrees.
  Run it after anything that changes those. `--fix` rewrites the marked shared
  blocks from their owner.

  It also fails, since 2026-12-14, on: a finding its register closed cited
  beside the word "open" (`W-17`); an id both spec trees define cited bare in a
  shared document (`db:C0.7` — write `lib:` or `db:`); a requirement id
  without `db:C0.4`'s form, or defined twice (`db:C0.5`); an engine crate below
  Store that declares a driver, implements `Store`, or says "store" in its
  description, or a core crate with an HTTP or async-runtime dependency
  (`db:W16.3`, `db:W16.4`, `db:S1.7`, `db:S1.12`); an `#[ignore]`d database test the
  matrix does not name (`db:T11.14`); and an `openehr-axa` route missing from
  its README table. Each error names the requirement; read it before
  silencing the check.
- **A duplicated passage is either marked or forbidden** (`W0.38`). The
  conformance ladder appears in four documents; one is the owner and three carry
  `<!-- shared: conformance-ladder (copy) -->`, checked byte for byte. Do not
  add a fifth unmarked copy — two of the original four had already drifted
  (`W-16`).
- **A conformance level has one owner:**
  [`spec/databases/conformance-matrix.md`](spec/databases/conformance-matrix.md)
  (`W0.40`). Promote a crate there first; every README, rustdoc header, and
  index table is checked against it.
- **Benchmarks are run, never gated on** (`W0.35`, `W0.36`). `cargo bench` in
  `openehr` and `openehr-store`; CI runs them with `--test`, one iteration, and
  asserts nothing about wall-clock. Do not add a timing threshold — on a shared
  runner it fails for unrelated reasons and gets silenced.
- **The MSRV is a formula, not a number** (`RV1`): N−2, currently 1.99 (raised
  from N−3 on 2026-08-29). The `msrv` job re-derives it from the stable
  toolchain, so it goes red within six weeks of every Rust release. That is
  deliberate; fix the number, do not pin the toolchain
  ([`spec/rust-msrv-n-minus-2/index.md`](spec/rust-msrv-n-minus-2/index.md)).
- **No `DV_ORDERED` implements `PartialOrd`, and neither does `DataValue`**
  (`lib:D3.18b`). `a < b` and `a.partial_cmp(&b)` do not compile on `DvQuantity`,
  `DvDateTime`, `DvCount`, … — call `DvOrdered::semantic_cmp`, which needs the
  trait in scope. `INTERVAL<T>` is bounded on `openehr::base::SemanticOrd`
  (`lib:D3.18c`), which has **no blanket impl**: a new type reaching
  `Interval<T>` needs an explicit one, deliberately.

  The reason is that these types derive `PartialEq` over every field — including
  the `OrderedAttrs` all of them carry — while comparing only the magnitude, so
  `5 mg precision 1` is `!=` to `5 mg precision 2` and orders `Equal`. Do not
  "fix" that by making `==` semantic: a canonicaliser that rewrote `1.10` as
  `1.1` would then pass its own round-trip test, which is `db:D-08` again
  (`lib:A-35`).
- **The mutation job re-checks only what a push changed** (`event.before..HEAD`;
  a pull request uses its merge base). A survivor in code an earlier push
  already carried is never seen again by CI — run 33775455452 found 14 in
  such code, and mutating the whole function locally found 14 more. Before
  pushing a change to `openehr::am`, run `cargo mutants --in-diff` over the
  exact range and, for a function you touched, `--re '<fn name>'` over the
  whole of it (`agents/auditing.md`). A mutant that hangs is a **timeout**,
  not a miss, and a parser loop must end on any mutation of its body.
- **An unstated `occurrences` is `None`, not a default** (`lib:A-71`,
  `K15.32`). Every `C_OBJECT` constructor takes `Option<MultiplicityInterval>`;
  `None` is AOM2's `Void`, inferred by `CObject::effective_occurrences(owner)`
  — never fill it in at parse time (a round trip must not invent what the
  author omitted) and never read `occurrences()` where the effective value is
  meant. Only a proxy answers `None` from `effective_occurrences`.
- **The archetype corpus is read where it is, never vendored.**
  `openEHR/adl-archetypes` has no licence file. `openehr/tests/adl_corpus.rs`
  is `#[ignore]`d and takes `OPENEHR_ADL_CORPUS`; results go in
  `openehr/spec/corpus.md` with the corpus commit and the date. Two findings
  (`lib:A-70`, `lib:A-71`) came from it in one day; the next candidates are
  listed there. Quote a file name and the one line that reproduces a finding,
  nothing more.
- **Every RM invariant is accounted for.** `openehr-assets` fails the build if
  one is neither cited by the crate nor dispositioned with a reason, and also if
  a disposition outlives the rule it explains (`lib:A-24`). Cite an invariant as
  `("CLASS", "Invariant_name")` **literals** at the call site, or the scanner
  cannot see it (`lib:A-25`).

## Before saying something works

Run it. Every finding in this repository's audit register was found by running
something; none by reading. In particular:

```sh
# two dialects hashing the same means one is a copy of the other
for e in postgresql sqlite mysql mariadb mssql oracle; do
  printf '%-12s ' "$e"
  cargo run -q --manifest-path "openehr-$e/Cargo.toml" --example ddl | md5
done
```

## Style

Match the surrounding code, which is unusually heavily commented and deliberately
so: comments explain *why* a decision was made, often citing a requirement id or
naming the defect the decision prevents. When you change such code, update the
reasoning rather than deleting it. A requirement whose reason is unrecorded is one
that will be removed by someone who does not know what it was protecting.
