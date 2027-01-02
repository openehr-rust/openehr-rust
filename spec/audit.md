# Repository audit findings

**Non-normative.** This is the register of known divergences that span crates or
sit above either domain specification. Domain-local findings belong in
[`openehr/spec/audit.md`](../openehr/spec/audit.md) and
[`databases/audit.md`](databases/audit.md).

Two external audits at commit `320e1e8485cc` (25 November 2026: software
engineering / Visual Studio Code, and clinical safety) are being worked from
`tasks.md`, section "Audit intake 2026-11-25". A finding there is not a fact
until reproduced (`W0.3`); one that reproduces is entered in the register that
owns it, the first three being `db:D-19` (a read served under an EHR that does not
own the record), `db:D-20` (an amended composition returned once per
version by AQL) and `db:D-21` (AQL rows served with no read-audit record, fixed) and `db:D-22`
(the verified committer's identifier is checked, then not stored). The reports themselves were removed from the tree after being
transcribed into that section.

A finding stays here until it is fixed or a specification is amended to match
reality. Deleting one because it is inconvenient, or because the text that stated
it was rewritten, is the failure mode this file exists to prevent (`W0.4`).

**Audit date:** 2026-08-01. **Scope:** the whole monorepo — eight crates, three
specification trees, and every documentation file. **Method:** every crate built
and tested; every conformance claim traced to the evidence cited for it; the
generated DDL of all six dialects compared byte for byte; the three engines that
can be provisioned locally actually provisioned and the DDL run against them;
crates.io queried for what is already published.

Forty-five findings: four High (**W-01**, **W-02**, **W-04**, **W-36**), twenty-two Medium
(**W-03**, **W-05**, **W-06**, **W-09**, **W-11**, **W-12**, **W-13**,
**W-14**, **W-16**, **W-18**, **W-20**, **W-23**, **W-24**, **W-25**, **W-29**, **W-32**, **W-33**, **W-34**, **W-37**, **W-40**, **W-41**, **W-43**), nineteen Low (**W-07**, **W-08**, **W-10**,
**W-15**, **W-17**, **W-19**, **W-21**, **W-22**, **W-26**, **W-27**,
**W-28**, **W-30**, **W-31**, **W-35**, **W-38**, **W-39**, **W-42**, **W-44**, **W-45**). **Forty-four are fixed**; **W-03** is fixed going forward only, because the
published `openehr` 0.1.0 is immutable and keeps its wrong `repository` field.

**W-09 through W-18 were added on 2026-08-20 and -21**, outside the original audit date
below, and are marked as such. They were found the same way as the rest — by
running something — and three of them are the same defect in three places: a
**guard whose input list was written by hand**. The MSRV was declared in
seventeen manifests and compiled in none (**W-09**); the layering check compared
nine crates of seventeen (**W-13**); the licence check compared the same nine,
and the eight it skipped were the eight with no licence (**W-14**).

That is `W-01` recurring — *a guard is only as wide as its input list* — and the
fix is the same in all three: derive the list from the tree, and assert the
derived count, so that a crate the guard cannot see fails the job instead of
being silently exempt.

**W-08** was found by reviewing a requirement against the openEHR terminology
rather than against the code that inspired it, and is the smallest finding here
with the largest lesson attached.

W-04's fix opened four persistence-local findings, `db:D-01`–`db:D-04`, which is
the usual pattern: rewriting a specification against the code is what makes the
gaps between them visible.

The pattern across them is one thing, stated four ways: **a claim was written
once and never re-checked, and nothing in the tree could tell the difference
between a verified claim and a plausible one.** Every finding below was found by
running something rather than by reading something.

## Severity

| Level | Means |
| --- | --- |
| **High** | A published or user-visible claim is false, or a guarantee is unenforced. |
| **Medium** | A claim is unverifiable, or a defect is possible and undetectable. |
| **Low** | Metadata or cosmetic inconsistency with no behavioural consequence. |

---

## W-01 — `openehr-mariadb` was `openehr-mysql` under another name — **High, fixed**

**Claimed.** The crate documented **Conformance level: Schema**: "the DDL has
been executed against **MariaDB 8.4**, re-applied as a no-op, and its append-only
triggers observed refusing `UPDATE` and `DELETE`. Reproduce with
`openehr-store/scripts/verify-schema.sh mariadb`."

**Found.** Every part of that was false, and each part was independently
checkable:

1. **The DDL was byte-identical to `openehr-mysql`'s.** Both scripts hashed to
   `40f32f64e5015f8640830a67aecb9c72`. The source files were identical modulo the
   engine name — verified by normalizing `MariaDB`/`MySQL` to a placeholder and
   diffing, which produced no output.
2. **The crate exported a struct named `MysqlDialect`.** Two crates in the
   workspace defined a public type by that name.
3. **MariaDB 8.4 has never existed.** MariaDB versions run 10.x then 11.x. The
   number is MySQL's, carried across by the substitution — as was the crate's
   claim that "MariaDB rejects `CREATE INDEX IF NOT EXISTS`", which is true of
   MySQL and false of MariaDB, which has accepted it since 10.0.5.
4. **The cited reproducer refused to run.** `verify-schema.sh` accepted
   `postgresql|mysql` and exited `FAIL: unknown engine 'mariadb'`. Nobody had
   ever run the command the documentation told them to run.
5. **The guard that exists for exactly this did not cover it.**
   `openehr-sqlite/tests/dialects.rs` compares dialects and fails if any two emit
   the same DDL — the sibling monorepo's **F-08** made into a test. Its `all()`
   listed five dialects. `openehr-mariadb` was the sixth and was absent, as it was
   from that crate's dev-dependencies and from the engine list in
   `openehr-store/src/lib.rs`. A comparison that does not include a dialect
   cannot find it identical to another.

This is **F-08 reproduced inside the repository whose architecture exists to
prevent F-08**, and it survived because the guard was incomplete in exactly the
place the defect was.

**Fixed.** The dialect is now genuinely MariaDB: the struct is `MariadbDialect`,
`index_idempotence` is `IfNotExists` (MariaDB supports it; MySQL does not), and
append-only uses `CREATE OR REPLACE TRIGGER` (MariaDB 10.1.4+), which — unlike
MySQL's drop-then-create — never leaves an interval in which an append-only table
would accept an `UPDATE`. The two scripts now hash differently. `verify-schema.sh`
has a `mariadb` branch using `mariadb:11.4` and the `mariadb` client binary, and
**it was run: `parses idempotent append-only enforced row intact`.** The Schema
claim is now earned rather than asserted.

`dialects.rs` covers all six dialects, and a new test ties `all().len()` to the
number of engine crates so that adding a seventh and forgetting to list it fails
rather than silently reducing coverage (`W0.15`).

**Residual.** The MariaDB verification is a local run, not CI — so the level is
Schema, not Verified, and **W-02** applies to it as to the others.

---

## W-02 — The repository claims CI it does not have — **High, fixed**

**Claimed.** `openehr-store/spec/conformance.md`:

> A level is a claim about the present, not about an afternoon in the past. The
> `schema` job in `.github/workflows/openehr.yml` runs `scripts/verify-schema.sh`
> for PostgreSQL and MySQL on every change under `openehr*/`, so both crates'
> Schema claims are continuously checked rather than attested once.

It goes on to require that the job "**must fail, never skip**", citing the sibling
monorepo's **F-06** for database jobs that invoked a test target that did not
exist.

**Found.** There is no `.github/` directory anywhere in the repository, and no
workflow file of any kind — `find . -name '*.yml'` outside `target/` returns
nothing. Nothing is continuously checked. The paragraph asserting continuous
verification is itself the failure mode the paragraph is about.

**Consequence.** Every Schema-level claim in this repository rests on a local run
by one person on one afternoon — which is precisely what that text says a level
must not be. The three Schema claims are *true today* (all three were re-run
during this audit and all three passed), but nothing would report it if a change
broke them tomorrow.

**Fix committed.** The false claim of continuity was withdrawn from
`openehr-store/spec/conformance.md` — the policy it stated was right, only the
assertion that it was in force was not — and `.github/workflows/ci.yml` now
exists. It runs, on every push and pull request:

| Job | Covers |
| --- | --- |
| `test` | `clippy --all-targets`, `test`, and `doc` separately in each buildable workspace. The `openehr` step checks external corpus verdicts by file (`W0.45`). For `openehr-axa` also its container test, which builds the image and drives it through `compose.yaml` (`db:PR12.18`) |
| `msrv` | that the MSRV is N−2, declared identically everywhere, and **builds** — see [`rust-msrv-n-minus-2/index.md`](rust-msrv-n-minus-2/index.md) and **W-09** (fixed when the floor was N−3; the offset since raised to N−2, `RV1`) |
| `minimal-versions` | that each published crate builds and passes its tests with every direct dependency at the lowest version its manifest admits (`RV9`, **W-32**) |
| `examples` | the five runnable tutorials the README points at, plus `openehr-sqlite`'s persistence tutorial |
| `bench` | every criterion benchmark runs once (`--test`) without a timing threshold (`W0.35`, `W0.36`). The library also runs its optimised unit tests, including the AQL stack budget (`lib:Q12.15c`) |
| `schema` | `verify-schema.sh` against real PostgreSQL 18, MySQL 8.4, MariaDB 11.4, SQL Server 2022, and Oracle Database Free 26ai containers — all five now pass |
| `restore` | Verifies the signed OCI bundle on a fresh runner with the public key from the build job and repeats the hardened smoke tests |
| `assets` | that the committed `assets/` files are what the code renders — a stale generated artifact is a lie that reviews are read against |
| `supply-chain` | `cargo deny check` and `cargo audit`, against all twenty-two crates including the eight fuzz crates, one shared `deny.toml` at the repository root — added 2026-09-06 to close **SECURITY.md**'s own "no SBOM, no cargo-deny/audit" line |
| `fuzz` | a bounded run of every fuzz target (`W0.27`); a target that did not run, a crash, panic, or abort fails the build |
| `layering` | that `openehr` and `openehr-store` depend inward only, dev-dependencies included, against a crate list **derived** from the tree (**W-13**) |
| `claims` | that no engine crate claims Schema or above without a `schema` job backing it (the check list emptied 2026-09-06, once `openehr-oracle` and then `openehr-mssql` each got one); that the **library** matrix covers every requirement exactly once, and that both conformance matrices do not contradict themselves — the databases matrix has no exactly-once check: it is five topic tables in which one requirement can legitimately appear more than once; that every `spec/databases/` requirement is mentioned in the databases matrix at least once (`scripts/check-databases-matrix-coverage.py`, wired in 2026-09-10 once `db:D-11`'s own ten-batch assessment closed it — a mention is not a mark, so this floor does not replace reading the matrix); that this file's summary paragraph counts itself correctly; that the licence expression is harmonized across every crate (`W0.22`); that no requirement marked satisfied calls itself unverified (**W-17**); that the documentation's countable claims match the tree (`scripts/check-docs.py`); and that `openehr/spec/corpus-index.md` — a reverse index from a requirement or finding id to where a corpus run cites it — is current (`scripts/generate-corpus-index.py`) |
| `trademarks` | `scripts/check-trademarks.py`: every root document and every published crate's rustdoc that uses the openEHR mark in prose carries the professionalization rule 5 notice verbatim (added 2026-08-26, once the changes it was deferred behind had landed) |
| `coverage` | Production-source line and function coverage of every crate but the fuzz harnesses, each in its own workspace under nightly `cargo llvm-cov` (`W0.41`); `openehr-postgresql` is measured against live servers that its `verify-store.sh` provisions. A crate in `coverage-floor.tsv` may not fall below its floor and must lower it when it improves (`W0.41a`, a ratchet toward 100%); a crate not listed owes 100%. Only the crate's own `src/` counts. `check-docs.py` compares the job's list with the tree. No crate has a floor (`W-23`) |
| `format` | `cargo fmt --check` in all eighteen workspaces against a crate list derived from the tree; added 2026-11-26, after two fuzz targets were found unformatted by an external review although `test` installed rustfmt |
| `mutants` | `cargo-mutants --in-diff` over the lines a push or a pull request changed, scoped to the diff because a full run is hours per crate. `openehr-postgresql` is mutated against live servers, its ignored tests included. Pull-request-only until **W-18**. `openehr-sqlite` uses `--in-place`, not the isolated copy every other crate in the matrix gets, since its sibling dev-dependencies do not resolve inside one (**W-20**) |

The `schema` jobs **fail rather than skip** when no container runtime is present
(`C0.13`), and invoke the same script a contributor runs locally rather than a
parallel implementation in YAML.

**Update, 2026-09-06.** The sentence that stood here — "There is deliberately
**no** schema job for SQL Server or Oracle... a job that skipped would convert
an honest gap into a false green" — described a decision to omit the job
rather than let it lie by skipping. The matrix now lists all five engines
instead, and both pass: `schema / oracle` first, `schema / mssql` the same
day after seven rounds of real fixes turned up one genuine DDL defect
(`db:D-12`) alongside six in the verification script itself. A running job is
what makes either claim answerable at all, red or green — which is what this
sentence was originally trying to keep visible, achieved by running the job
rather than by leaving it out.

**Demonstrated 2026-08-01**, which is what closed this rather than the commit
that added the file. run [30713623082](https://github.com/openehr-rust/openehr-rust/actions/runs/30713623082) on `main` (`127b4df`) is green across all
nineteen jobs: eight `test`, `examples`, `claims`, three `schema`, and six
`fuzz`. The claim of continuity is now a fact about an observed run.

Getting there took three attempts at one job, and the two failed ones are worth
recording because both were **guesses**:

1. `schema / mysql` failed under docker. Diagnosed as a readiness race —
   correct as a defect, and not what was failing.
2. It failed again under podman at the 180s budget. Diagnosed as slowness —
   also wrong.
3. Only after the harness was made to dump the engine's own log did the cause
   appear: MySQL was ready, and the probe was connecting to nothing, because the
   runner's server served `/var/lib/mysql/mysql.sock` while the client defaulted
   to `/var/run/mysqld/mysqld.sock`. All connections moved to TCP, which is also
   immune to the temporary-init-server race that (1) aimed at and missed.

The lesson is this register's own, turned on the tooling: a check that cannot
report its evidence forces the next step to be a guess.

**Consequence.** `openehr-sqlite` moves to **Verified**: it is at Store level
and its conformance suite runs in CI on every commit against a bundled engine
that cannot be absent. It is the only crate eligible, and now the only one there.

**Residual.** `openehr-mssql` and `openehr-oracle` remain at **Dialect** — CI
cannot verify what no reachable server will parse.

**Update, 2026-09-06.** Both crates left this residual the same day.
`openehr-oracle`: `schema / oracle` now runs in CI (`gvenzl/oracle-free`, a
public image needing no registry login). `openehr-mssql`: `schema / mssql`
now runs too, once the verification script's own bugs stopped standing
between the DDL and a real server — and once it got there, found and fixed a
genuine defect in this crate's DDL (`db:D-12`). Both crates are **Schema**
([`spec/databases/conformance-matrix.md`](databases/conformance-matrix.md),
the one file that owns a level). No crate in this repository remains at
Dialect.

---

## W-03 — `openehr` 0.1.0 is published with a wrong `repository` — **Medium, partially fixed**

**Found.** All eight `Cargo.toml` files carried
`repository = "https://github.com/joelparkerhenderson/fhir-databases"`. The actual
remote is `git@github.com:openehr-rust/openehr-rust.git`. The field pointed
readers at a different project.

`openehr` **0.1.0 was already published to crates.io** on 2026-07-31, carrying
that field. crates.io versions are immutable: the published 0.1.0 will point at
the wrong repository permanently, and can only be superseded.

**Fixed, forward.** All eight manifests now name the correct repository, and all
eight are bumped to **0.1.1** so the corrected metadata can ship. The published
0.1.0 cannot be corrected and is left as the historical record.

**Residual.** Anyone reading `openehr` 0.1.0 on crates.io is sent to the wrong
repository. Yanking would not help — a yanked version keeps its metadata — so the
remedy is to publish 0.1.1 promptly and let it become the version people see.

---

## W-04 — `spec/databases/` specifies a different system — **High, fixed**

**Found.** The persistence specification is a FHIR database specification with
`FHIR` replaced by `OpenEHR`. The substitution is complete at the string level —
zero literal occurrences of `FHIR` remain — which is what makes it dangerous: it
reads as an openEHR specification and requires a FHIR one.

Evidence, each independently checkable:

| Where | Says | Reality |
| --- | --- | --- |
| `db:S1.1` | ports MUST support "OpenEHR R5 (5.0.0), R4 (4.0.1), R3 (3.0.2)" | those are FHIR releases; openEHR's Reference Model is 1.0.2 / 1.1.0 (`lib:S1.16`) |
| `db:X15.1` | lists `map/src/shred.rs`, `map/src/reconstruct.rs`, `map/src/canon.rs`, `gen/src/**` as MUST-be-identical modules | none of those files or crates exist |
| `db:G2.5` | installing a version means "creating thousands of tables — 7,355 for R5" | the schema is **five** tables |
| `db:G2.3` | table names concatenate resource name and element path, `Patient.name.given` → `patient_name_given` | there are no resources and no shredding |
| `db:X15.6` | every port MUST have `spec/14-<engine>-dialect.md` | all six port `spec/` directories are empty |
| `db:S1.3`, `§9`, `§12` | `OperationOutcome`, `CapabilityStatement`, `Provenance`, `Bundle`, `_include`, `$export`, "a OpenEHRPath evaluation engine" | all FHIR artifacts; openEHR uses AQL and openEHR paths |

The conflict is not cosmetic. `spec/databases/02-schema-generation.md` **mandates
a shredded schema generated from specification packages**, and
`openehr-store/src/schema.rs` **argues at length against exactly that** — because
a `COMPOSITION` contains whatever its archetype says, archetypes are authored
after the software ships, and a schema shredded from the Reference Model alone is
"a document store with extra joins". The code's position is the correct one for
openEHR. The specification currently requires the code to be wrong.

`spec/databases/conformance-matrix.md` compounds it by recording six ports as
satisfying requirements — `R4.2` lossless round-trip, `R4.5` snapshot reads — that
no crate here implements, and `audit.md` there quotes a claim about "all 7,399
official OpenEHR example resources" round-tripping, which is the sibling
monorepo's own false-claim finding imported wholesale.

**Fixed.** The directory has been rewritten to describe this system. All
**fourteen** numbered sections, plus both status files:

| | |
| --- | --- |
| Rewritten | §0 Conformance, §1 Scope, §2 Schema generation, §3 Storage model, §4 Projection, §5 Versioning, §6 Search, §9 Validation, §10 Operations, §11 Conformance testing, §12 Trust and audit, §13 Compliance mapping, §15 Portability, §16 Repository and release |
| Withdrawn | `locale-accent-folding.md`, `unbounded-string-search-…md` — text-search machinery for a layer with no text search |
| Rebuilt | `conformance-matrix.md`, `databases/audit.md` |

Identifier discipline was kept throughout (`db:C0.5`, `db:C0.19`): withdrawn
requirements retain their numbers and are listed in a table at the foot of each
section with the reason; amended ones keep their numbers and are marked; new ones
take the next unused ordinal rather than reusing a vacated one, which is why §3
restarts at `M3.19` and §16 at `W16.16`. No identifier changed meaning, so
citations written before this pass still resolve.

The two `[service]` sections were the largest deletions — nine requirements
across §10 and §12 described liveness endpoints, connection pooling, TLS
termination, and trusted principal headers for a service this repository does not
build (`db:S1.7`).

**Residual, and it is real.** The rewrite was done by reading **the code**, not by
re-deriving requirements from the openEHR specifications. Where a requirement is
now a description of what the code already does, that is a rubber stamp rather
than a considered generalization, and `db:C0.21` requires the two to stay
distinguishable. For this pass they are not. Recorded as `db:D-05` residual.

That matters more here than it would elsewhere: the library's own register
records that **every** review against openEHR primary sources so far found the
source contradicting what had been implemented — four for four — and that the
rendered specification pages omit every class-definition table, so anything
written from the prose alone is a guess.

Four persistence-local gaps were surfaced by the rewrite and are open as
`db:D-01`–`db:D-04`: no crate has a dialect annex, two store requirements are
unverifiable as written, tamper evidence is built and unused, and read access is
not audited.

---

## W-05 — Documentation contradicted its own specification about levels — **Medium, fixed**

**Found.** `openehr-store/README.md` said:

> Short version: `openehr-sqlite` is at **Store** and verified against a real
> database; the other four are at **Dialect** and have never had a statement
> parsed by the engine they name.

`openehr-store/spec/conformance.md`, in the same crate, recorded `openehr-postgresql`
and `openehr-mysql` at **Schema**, with transcripts. Both could not be right, and
the README was understating two crates while the crate documentation for
`openehr-mariadb` was overstating one.

Separately, the README and `openehr-store/src/lib.rs` both enumerated "the five
engine crates" and listed five, in a workspace containing six.

**Fixed.** Levels are stated once, in `spec/index.md` (`W0.8`), and referenced
rather than restated. The engine count is six everywhere.

---

## W-06 — Two conformance ladders with overlapping names — **Medium, fixed**

**Found.** `openehr-store/spec/conformance.md` defined
`Dialect / Schema / Store / Verified`. `spec/databases/00-conformance.md` defined
`Scaffold / Schema / Store / Reference`. Both were in force, both used **Schema**
and **Store** for different evidence bars, and a crate claiming "Store" did not
resolve to one meaning.

**Fixed.** One ladder, `W0.8`, defined once in `databases/00-conformance.md` and
cited from `spec/index.md`. `Scaffold` and `Reference` are withdrawn as level
names; their identifiers are not reused.

---

## W-07 — Requirement identifiers collide across specifications — **Low, fixed**

**Found.** `openehr/spec/` and `spec/databases/` independently allocate `C0.x`,
`S1.x`, `R4.x`, and others, with different meanings — `lib:S1.4` excludes the
Archetype Model, `db:S1.4` requires a minimum engine version — while both declare
their identifiers permanent and never reused. An unqualified `S1.4` in a commit
message or a test name resolved to two different requirements.

**Fixed.** `W0.5`–`W0.7` scope identifiers per specification and define the
qualified forms `lib:` and `db:`. Existing unqualified citations inside a domain's
own directory stay valid and are deliberately **not** rewritten: a citation's
value is that it does not change.

---

## W-08 — "openEHR names two integrity-check algorithms" — **Low, fixed**

Found by the primary-source review that `db:D-05` called for, and it is the
finding that review existed to produce.

**Claimed.** Three places said openEHR's terminology names *two* integrity-check
algorithms, SHA-1 and SHA-256:

> `openehr/Cargo.toml` — "SHA-256 is one of the two integrity-check algorithms
> the openEHR terminology names (the other is SHA-1 …)"
>
> `openehr/src/security/audit_chain.rs` — "openEHR's terminology names **both**
> as integrity check algorithms."
>
> `spec/databases/03-storage-model.md` `M3.39` — "openEHR's own terminology names
> two integrity-check algorithms, SHA-1 and SHA-256."

**Found.** The `integrity_check_algorithms` group in
`openEHR/specifications-TERM` names **seven**: SHA-1, SHA-224, SHA-256, SHA-384,
SHA-512, SHA-512/224, SHA-512/256.

**The crate's own data was right the whole time.**
`openehr/src/terminology.rs` defines all seven, correctly, and a test exercises
them. Only the prose was wrong — in the manifest comment, in the module header,
and then in a specification requirement I wrote *from that prose*.

**Consequence.** Nil for behaviour: no code branches on the count, `SHA-256` is
still the right choice, and `M3.39` still requires it. The damage is to the
argument. "One of two" reads as *there was little to choose from*; "one of seven"
requires saying why this one, which the requirement now does — SHA-1 is broken,
the wider members buy nothing this use needs and double the stored width.

**Fixed** in all three places, with `M3.39` carrying a note about what it used to
say.

**Why it is worth a finding at all.** This is `db:D-05` made concrete. That
residual says the persistence specification was rewritten by reading the code
rather than the openEHR sources, so some requirements are descriptions wearing
the clothes of decisions. Here a *comment* became a *requirement's rationale*
without anyone rechecking the source, and the library's own register already
warned this would happen: it records four findings closed by reading a primary
source, and **all four times the source contradicted what had been implemented**.

Four of four, now five of five.

**Residual.** One requirement was checked this way. The rest of
`spec/databases/` has still not been re-derived from openEHR, so `db:D-05`
stays open with its scope narrowed rather than closed.

---

## W-09 — The declared MSRV was checked by nothing, and was false — **Medium, fixed**

**Claimed.** Seventeen manifests declared `rust-version = "1.90"`, and nine
READMEs plus [`agents/adding-an-engine.md`](../agents/adding-an-engine.md) said
"Requires Rust 1.90+ (edition 2024)". A floor stated eleven times is a floor a
reader is entitled to rely on.

**Found.** Nothing had ever compiled this repository with a 1.90 toolchain. The
`test` job installs `stable` and nothing else; there was no MSRV job. Running it
by hand — `cargo +1.90 check --all-targets --all-features`, per crate, which is
the whole method — six crates passed and **`openehr-axa` failed**:

```
error: rustc 1.90.0 is not supported by the following packages:
  loco-gen@1.0.0 requires rustc 1.94
  loco-rs@1.0.1 requires rustc 1.94
```

The crate's own floor was 1.90; its framework's was 1.94. Cargo refuses rather
than miscompiles, so the consequence was bounded — but the statement "Requires
Rust 1.90+" was false for that crate from the day it was written, and the
repository could not tell.

**When it was written matters.** `rust-version = "1.90"` arrived in `9a7ecf6`,
2026-08-01, when stable was 1.97. The number was seven releases old on the day it
was committed. It was not a floor that drifted; it was one nobody had picked.

**This is `W0.3` in its purest form.** Not a claim that became false — a claim
that was never in contact with anything that could make it true or false. It sat
next to `W-02` ("the repository claims CI it does not have") and `W-01` ("the
guard existed and did not cover the sixth dialect") and is the same defect: an
assertion with no check behind it, reporting the same green as a verified one.

**Fixed**, in three parts, because fixing only the number would have left the
next one just as unchecked:

1. **A rule instead of a number.**
   `rust-msrv-n-minus-3/index.md` (superseded 2026-08-29 by `rust-msrv-n-minus-2/index.md`) sets the MSRV at **N−3** —
   three Rust releases behind stable, an eighteen-week window. A number is
   consistent with itself no matter what it says; a formula is re-derived from
   the outside world and is either right or loudly wrong.
2. **The floor is compiled.** The `msrv` job in
   [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) derives N from the
   stable toolchain it installs, installs N−3, and runs `cargo test` for all ten
   buildable crates under it (`RV3`). All eighteen manifests, the ten prose
   statements, and the specification's own headline sentence are checked against
   the same derived value (`RV2`, `RV4`).
3. **The number moved to 1.95** and `openehr-axa` builds on it, which was
   confirmed by running `cargo +1.95 test` rather than by observing that 1.95 is
   above 1.94.

**The check was shown to fail.** Deleting `rust-version` from one manifest, and
re-running with a fabricated stable version, both produce a red job naming the
files — the standard `W0.28` asks of a fuzz property, applied to a CI check.

**Residual.** Two, both stated in the specification rather than left implicit:
the eight fuzz crates are not built by the job, because `cargo fuzz` needs
nightly; and only N−3 and stable are built, so a break appearing only on an
intermediate release reaches a user before it reaches CI.

---

**Local verification follow-up, 2026-11-19.** After the runner was renamed,
`make ci-minimum-supported-rust-version` failed with “No such file or
directory”. The recipe now invokes the installed script, which also resolves
an installed patch release for the requested minor. The repaired target
completed checks and tests for every non-fuzz workspace on both local
toolchains, 1.98 and 1.99.1. Database-gated tests require a separate live run.

## W-10 — the published version was stated in five places and updated in one — **Low, fixed**

**Claimed.** [`index.md`](index.md), the file that says what this repository
*is*: "All eight are on crates.io at **0.2.0**." Likewise `AGENTS.md` ("live on
crates.io at **0.2.0**, and **the tree has moved past them**"), `CLAUDE.md`, and
a paragraph in each about what the next release would be.

**Found.** 0.3.0 was published on **2026-08-04**, sixteen days before this
finding. `agents/publishing.md` — the file whose whole job is tracking releases —
says so, correctly, with a per-crate table. The four other files that also state
the version were not touched by the release commit, so a reader of the
specification was told the tree was ahead of a release that had already gone
out, and told to plan a release that had already happened.

**Consequence.** Small and entirely of the "which file do I trust" kind, which
is the kind `W0.1` exists to prevent: *a normative statement MUST exist in
exactly one place, because where two files state one rule, one of them is a copy
and a copy is a future divergence.* The version is not a normative statement, but
it behaves like one — five copies, one maintained.

**Fixed** by making the other four defer rather than restate: each now names
`agents/publishing.md` as the file that tracks this. The version still appears in
them, because a reader needs the number in front of them; what changed is that
they say where it comes from.

**Why it is not Medium.** Nothing was published on the strength of it and no
behaviour depended on it. It is here because the *shape* is `W-02`'s and
`W-05`'s, and this repository's register is mostly a record of that shape
recurring in cheaper and cheaper forms.

**Follow-up, 2026-12-28** (`W0.44`). The Windows install test would accept
`openehr-server 0.20.10` when expecting `0.20.1` because it searched for the
version as a substring. It now compares the entire output. The release
tag check also treats periods in the manifest version literally.

---

## W-11 — one specification said fourteen crates, another said seventeen — **Medium, fixed**

**Found.** `db:W16.1` — a **normative** requirement, in the persistence
specification — read: "The repository holds **fourteen** crates: `openehr`,
`openehr-store`, six dialect crates, and six `openehr-<engine>-fuzz` harnesses."

There are seventeen. `openehr-axa`, `openehr-assets`, and `openehr-fuzz` were
added and the requirement was not amended, while `spec/index.md`, `README.md`,
`AGENTS.md`, `CLAUDE.md`, and `agents/index.md` all said seventeen.

**Why this is worse than a stale README.** `W0.2` settles a disagreement between
a specification and a descriptive file: the specification governs. It has nothing
to say when a specification disagrees with a *specification*, and a reader
following the rule as written would have concluded that three crates in the tree
should not exist. The requirement had already been amended once, when the layout
changed, and the amendment did not survive the next three additions.

**Fixed.** `W16.1` now says eighteen — seventeen plus `openehr-store-fuzz`, added
by the same change — and enumerates them, and states the eight that are
published rather than deriving the count. The note recording what it used to say
stays with it (`W0.16`).

**Residual — closed 2026-08-20 by `W0.39`.** This said: "a count in prose is
checkable and is not checked… the next count to go stale will go stale
silently." [`scripts/check-docs.py`](../scripts/check-docs.py) now derives every
countable claim from the tree and checks the documents against it, and the
`claims` job runs it. It found two stale counts on its first run —
`agents/index.md` still said nine unpublished crates and still said the released
version was **0.2.0**, a sixth file with the defect **W-10** records in five.

---

## W-12 — nine tests in `openehr-assets` that CI never ran — **Medium, fixed**

**Found.** The `test` matrix listed nine crates. `openehr-assets` was not one of
them, and the `assets` job runs `cargo run -- check` and nothing else. The crate
has nine `#[test]`s in `src/main.rs`, and none had ever been executed by CI.

Nor had clippy or `cargo doc`, on the crate whose job is to fail the build when a
generated artifact is stale — so the checker was the one component nothing
checked.

**Consequence.** Latent rather than realised: run by hand, all nine pass, clippy
is clean, and the docs build. What was wrong is that nobody could have known
that, and "nine tests" and "nine tests, three of which stopped compiling" report
the same green when neither is run. That is `W-02` at one remove — the workflow
existed, and covered nine crates of ten.

**Fixed.** `openehr-assets` is in the `test` matrix. Verified by running the same
three commands the job runs.

---

## W-13 — the layering guard's list omitted eight of seventeen crates — **Medium, fixed**

**Claimed.** [`index.md`](index.md) `W0.15`: "The guard against `W0.14` MUST
cover **every** engine crate, and the coverage MUST itself be checked. A
comparison that omits a dialect cannot find that dialect identical to another,
and reports the same green as a complete one."

**Found.** The `layering` job — which enforces that `openehr` and
`openehr-store` depend inward only, and which exists because a probe once added
`openehr-store` as a dev-dependency of `openehr` and nothing objected — checked
against a list of nine crate names written into the YAML. `openehr-assets` and
all seven fuzz crates were absent.

A dev-dependency from `openehr` onto `openehr-sqlite-fuzz` is a cycle:
`openehr-sqlite-fuzz` → `openehr-sqlite` → `openehr-store` → `openehr`. The guard
could not see it. Neither could it see one onto `openehr-assets`, which depends
on every dialect crate in the tree.

**This is `W-01` exactly**, and `W-01`'s own lesson stated as a rule in
`CLAUDE.md`: *a guard is only as wide as its input list.* The cross-dialect check
compared five dialects and the sixth was a copy of another. Here the guard
compared nine crates of seventeen, and the ones it skipped were the ones with the
most edges.

**Fixed.** The list is **derived** — `ls -d */Cargo.toml` — and the job asserts
the derived count is eighteen, so a crate the guard cannot see fails the job
rather than being silently exempt. The check also now recognises
`[dev-dependencies.x]` table syntax, which the inline-only `^x *=` pattern would
have missed.

**Shown to fail.** A `[dev-dependencies.openehr-sqlite-fuzz]` block added to
`openehr/Cargo.toml` produces `openehr/Cargo.toml depends on
openehr-sqlite-fuzz; dependencies run inward only`. Against the old list, it
produced nothing.

---

## W-14 — eight crates carried no licence at all — **Medium, fixed**

**Claimed.** [`index.md`](index.md) `W0.22`: "**Every** crate MUST carry the same
licence expression." `W0.23`: "**Every** crate MUST ship a `LICENSE.md` naming
all five."

**Found.** Nine did. The other eight — `openehr-assets` and the seven fuzz
harnesses — had **no `license` field in `Cargo.toml`**, and seven of the eight
had no `LICENSE.md` either. The `claims` job's licence check iterated a
hand-written list of the same nine.

The guard and the gap were the same list, which is why neither found the other.

**Consequence.** Real, if small. These crates are not published, but they are
distributed as source in this repository, and a file with no licence in a
licensed tree is precisely the ambiguity a five-way grant exists to remove.
`W0.23`'s own reasoning applies: shipping the licence for some files and not
others understates the grant, "which is the same defect class as claiming more
than is verified, pointed the other way".

**Fixed.** All eighteen crates declare the expression and ship `LICENSE.md`, and
the check derives its list from the tree and asserts the count — the same fix as
`W-13`, for the same reason.

**Shown to fail.** Deleting the `license` line from `openehr-mssql-fuzz`
produces a red job naming the file.

---

## W-15 — a fuzz seed corpus that nothing checked — **Low, fixed**

**Found** while writing the check, not by suspecting the corpus.
`corpus/canonical_json/` holds seven committed seeds; two are real compositions
and five are deliberate malformations. That mix is correct and useful. What was
missing was any way to tell it from the mix that is *not* correct — a seed that
used to be a real composition and quietly stopped parsing after a field became
required.

A fuzz run's output cannot distinguish them. libFuzzer reports how many files it
read, not how many got past `serde_json`, so seven seeds and seven files the
deserializer rejects produce the same line. `W0.30` requires the corpus and said
nothing about checking it, on the reasoning that a committed file does not
change — which is true of the file and not of the type it is a seed *for*.

**Fixed.** `openehr/tests/fuzz_seeds.rs` asserts that each structured target's
corpus still spans both answers: at least one instance the deserializer accepts,
so the target reaches past the lexer, and at least one it refuses, so the error
paths are driven by something other than mutation. `W0.30` is amended to require
it.

**The first version of the check was wrong**, and the way it was wrong is the
finding's other half. It required *every* seed to parse, which failed
immediately on `seed-307cfdd3` — `{"_type":"COMPOSITION","name":{}}`, a
deliberate malformation doing exactly its job. A check that would have deleted
half the corpus is not a stricter check; it is a different and worse one, and it
looked like a finding for about a minute.

---

## W-16 — the conformance ladder was written out four times, and two had drifted — **Medium, fixed**

**Found** by grepping for the table rather than by suspecting it. The four-level
ladder — the definition of what `Dialect`, `Schema`, `Store`, and `Verified`
mean, which every conformance claim in this repository is denominated in — was
stated in full in four documents:

| Where | Status |
| --- | --- |
| `spec/databases/00-conformance.md` `C0.8` | the owner; `W0.8` says so |
| [`index.md`](index.md) `W0.8` | says "This repository has **one** ladder, defined in `databases/00-conformance.md`", then reproduces it |
| `openehr-store/spec/conformance.md` | a third copy |
| [`../agents/conformance.md`](../agents/conformance.md) | a fourth |

**Two of the four had already drifted.** `W0.8`'s copy read "A transcript
against that engine's own server: applied cleanly…" where the owner reads "…the
script applied cleanly…", and `agents/conformance.md` had rewritten every cell
shorter — "Golden tests + `conformance::check_dialect`", "Store, run in CI on
every commit". None of the differences changed what a level means. That is the
point: they were four texts drifting apart at the rate prose drifts, and the
next difference would not have announced itself as the interesting one.

**Why the copies were not simply deleted.** `W0.1`'s literal remedy is one
occurrence and three links. Applied here it would make all four documents worse:
someone reading `agents/conformance.md` to decide whether a crate's claim is
honest should not have to open a second file to learn what the claim means, and
`W0.8` reproducing the ladder is why the repository index is readable on its own.

The rule `W0.1` is really enforcing is *one place where the statement can be
changed* — not one place where it can be read.

**Fixed** by marking the copies rather than removing them (`W0.38`):

```
<!-- shared: conformance-ladder (owner) -->  …  <!-- /shared: conformance-ladder -->
<!-- shared: conformance-ladder (copy)  -->  …  <!-- /shared: conformance-ladder -->
```

`scripts/check-docs.py` fails when a copy diverges from its owner and rewrites
it with `--fix`. The three copies are now byte-identical to `C0.8`.

**Shown to fail.** Shortening one cell in `agents/conformance.md` produces
`block 'conformance-ladder' differs from its owner
spec/databases/00-conformance.md`, and `--fix` restores it.

**Residual.** One block is bound this way. The ladder was the worst case and is
not the only duplicated passage — the "two gates, not one" argument, the
`W-01`/`F-08` story, and the "with a row present" explanation each appear in
three or four documents in their own words. Those are **rationale** rather than
normative statements (`db:C0.2`), so they are not covered by `W0.38` and are not
checked. Whether they should be is an open question, not a settled exemption.

---

## W-17 — a gap that was closed, and four documents that went on describing it — **Low, fixed**

**Found 2026-08-21** by cross-checking the register against the tree while
looking for something else: `README.md` listed "No concurrency testing of the
SQLite store" as a known gap and cited **`db:D-02`** for it. `db:D-02` is
**fixed**, and it is not about that — it is about two store requirements being
unverifiable as written. The citation was wrong and the gap was not a gap.

`openehr-sqlite/tests/concurrency.rs` has driven both races since 2026-08-01. It
passes. It found `db:D-06` when it was written.

**Four documents said otherwise**, and two of them are normative:

| Where | Said |
| --- | --- |
| `spec/databases/04-shredding-and-reconstruction.md` `R4.5` | "**Not verified.** … nothing in this repository exercises concurrent readers against writers" |
| `spec/databases/05-versioning-and-history.md` `H5.4` | "**Not verified.** Nothing in this repository exercises concurrent writers" |
| `openehr-store/spec/conformance.md` | "Nothing exercises concurrent writers." |
| [`index.md`](index.md) → this file's *What this audit did not cover* | "nothing exercises concurrent writers" |

Meanwhile [`databases/conformance-matrix.md`](databases/conformance-matrix.md)
marked both `•` with the evidence named. So the matrix and the requirements it
indexes disagreed, in one directory, for twenty days.

**This is `W0.3` pointed the other way.** Overclaiming is the dangerous
direction and is what most of this register is about. Underclaiming is the quiet
one and costs the same way twice: a reader redoes work that already exists, and
a reader distrusts a guarantee that actually holds. Neither is visible to
anybody who does not go and check.

**Why it survived.** A requirement that says "not verified" is *correct when
written* and becomes wrong by someone else's success. Nothing was watching that
direction — every check in this repository looks for a claim exceeding its
evidence, and none looked for evidence exceeding its claim. The "what this audit
did not cover" section has the same property: it is a list of things that are
true until they are fixed, and closing one does not touch it.

**Fixed**, and mechanically:

- All four now state what verifies each requirement, with the test's name and
  what it found. `H5.4` records that the test **failed first** — the guarantee
  held, the reporting did not, which is `db:D-06` and is the argument for
  writing the test rather than reasoning from the unique index.
- `scripts/check-docs.py` gained a check: **a requirement marked `•` in a
  conformance matrix must not describe itself as unverified.** It found exactly
  these two and nothing else, across 65 satisfied requirements in both matrices.

**Residual, stated because closing a gap is how this one started.** Concurrency
is exercised for **SQLite only**, and only for the two races `db:R4.5` and
`db:H5.4` name. No other engine has a `Store`, so there is nothing else to race;
that changes the moment one does.

---

## W-18 — the mutation gate never ran on a commit made to `main` — **Medium, fixed**

**Found 2026-08-21** by asking what had checked the previous three days' work,
rather than by anything failing.

The `mutants` job carried `if: github.event_name == 'pull_request'`, with the
reason written beside it: *"On a push to main there is no pull request and no
meaningful diff scope, so the job does not run rather than running over nothing
and reporting success."*

The premise is false. A push carries `github.event.before`, which is exactly the
diff scope, and the consequence was that **every commit made directly to `main`
bypassed the gate**. Nine in a row, on 2026-08-20 and -21, including:

- `Interval::contains` rewritten against `semantic_cmp` — the function that
  decides whether a clinical value falls inside a reference range;
- the whole `DV_URI`/`DV_EHR_URI` validation path (`lib:A-36`);
- the AQL lexer's string handling and the `FROM` renderer (`lib:A-37`);
- signed numeric literals and `Literal::Number` rendering (`lib:A-27`);
- three new properties in `openehr_store::conformance`.

Every one of those is exactly what `T13.2` exists for: changed lines that no
test notices when their meaning changes.

**What made it invisible.** The job reported **`skipped`**, and a skipped job in
a green summary reads as "nothing to do here". That is `C0.13` — *a skip is
indistinguishable from a pass* — the rule this repository wrote for database
jobs, working exactly as predicted against a job nobody had thought to apply it
to.

**Fixed.** The job runs on `push` as well, diffing `github.event.before..HEAD`
— two dots, because a push is not a merge and has no base to find, where a pull
request wants three. The one genuinely baseless case, the first push of a new
branch where `event.before` is forty zeros, is skipped **loudly in the step**
with a note saying there was nothing to check, rather than by an `if` that
cannot say why.

**Run by hand over the two files where a silent wrong answer would matter
most**, and it found three survivors — all of them in `A-36`'s own changes:

| Mutant | Meaning |
| --- | --- |
| `DvUri::rest -> ""` | nothing tested `rest` with a non-empty answer |
| `Display for DvUri -> Ok(())` | nothing asserted what a URI displays as |
| `Display for DvEhrUri -> Ok(())` | nor an EHR URI |

`Interval::contains` and the `SemanticOrd` machinery — the rewrite most likely
to change a clinical answer — had **none**: 24 caught, 0 missed.

**`rest` is the instructive one.** It *was* asserted, in
`guarantees::a_uri_that_never_saw_a_constructor_is_reported_rather_than_panicking`,
which checks the colon-less case — where the correct answer is `""`, the exact
value the mutant substitutes. A test that agrees with the bug is not a test, and
no amount of reading it would say so; mutating the function is what says so.

`Display` matters for a reason worth writing down: it is what a `ParseError`
embeds and what a caller shows whoever wrote the document. A `DV_EHR_URI` that
rendered as nothing would make a link error unreadable at exactly the moment
somebody needed to read it.

**Fixed** by two tests in `uri.rs`, and re-mutated to confirm all three are now
caught rather than assumed to be.

**Confirmed in CI, and the confirmation is weaker than it looks.** On
`7d91a9d` the job ran on a push for the first time — four crates, all green.
It tested **zero mutants**, correctly: the only changed lines were inside
`#[cfg(test)]`, which cargo-mutants does not mutate. A green run over nothing
is not evidence, and in a summary it looks identical to a green run over two
hundred mutants.

That is the same shape as the `skipped` job this finding is about, one level
down, so the job now says which zero it was: a `::notice::` when the diff
changed no mutable code, and a count when it did. The count excludes the
unmutated baseline from `outcomes.json` — including it reports 16 where
cargo-mutants says 15, and a count that is off by one is a count nobody trusts
twice.

**Residual — closed 2026-08-21/22.** The whole session diff was mutated by
hand: `--in-diff` over `d910470..HEAD` in both `openehr` (67 mutants) and
`openehr-store`. It found `lib:A-39` and `db:D-10`, both now fixed. What remains
is two timeouts in the AQL lexer, where mutating an index arithmetic stops the
loop advancing — detected by hanging, which is detection — and three survivors
in `dialects_are_distinct`, which pre-date this and are killed when measured
from `openehr-sqlite` as `lib:T13.2` records.

**A second residual, found by being asked whether tasks were being tracked.**
They were not, other than by the registers. Two `pub fn` signatures changed
after 0.5.0 shipped and `CHANGELOG.md` said nothing — nobody would have noticed
until an upgrade. `scripts/check-docs.py` now fails when library source has
changed since the last release commit and the newest changelog heading is not
`Unreleased`.

**The git tags, closed 2026-08-22.** This said: "`v0.2.0` and `openehr-v0.3.0`
use two naming schemes and nothing was tagged for 0.4.0 or 0.5.0, both of which
are on crates.io. Choosing the scheme is not this finding's to make."

The scheme is `v<version>`, annotated, on the release-record commit, and
[`../agents/publishing.md`](../agents/publishing.md) now owns it. `v0.3.0`,
`v0.4.0` and `v0.5.0` exist; `openehr-v0.3.0` stays as history. `v0.2.0` turned
out never to have been **pushed**, only created locally — so the remotes had no
release tags at all.

**And this paragraph was wrong for about ten minutes**, which is worth leaving
in. `W-17` is the finding that a closed gap goes on being described as open
because nothing watches that direction, and it recurred here within a day of
being written — in the very entry that records the tags as missing. It was
caught by re-reading the register after the work, not by any check. There is
still no mechanism for this direction beyond the one `W-17` added, which only
covers requirements marked satisfied in a conformance matrix.

---

## W-19 — every published crate's README told a reader to depend on the previous release — **Low, fixed**

**Found 2026-08-30**, by reading the rendered crate pages during the
"update, upgrade, harmonize, annotate, audit, fix" sweep, not by anything
failing — `check_versions` had been green throughout.

0.8.0 shipped 2026-08-29. Every published crate's README, plus the root
`README.md` and `INSTALL.md`, carried a fenced `Cargo.toml` snippet reading
`openehr = "0.7"` (or `openehr-sqlite`, `openehr-store`, and so on) — the
dependency line a reader copies, still pinning the release before the one
that had just gone out. `openehr-rust.github.io`'s `content/crates/*.md`,
vendored verbatim from those same READMEs, carried the same string.

**What made it invisible.** `check_versions` in `scripts/check-docs.py`
matches prose restatements — `live on crates.io at **X.Y.Z**` and its
variants — because that is the shape `W-10` was about. A fenced snippet
reading `openehr = "0.7"` matches none of those patterns: it is not prose,
it names no crate the regex looks for, and it is exactly the kind of claim a
reader trusts most, because it is the one they paste into their own project
without reading a sentence around it.

**Consequence.** Small: `^0.7` and `^0.8` overlap in no way that breaks a
build, so nobody's `cargo build` failed. But a reader who followed the
README got a crate two releases old with no indication a newer one existed,
which is the opposite of what a version-pin snippet is for.

**Fixed** in two parts. First, the eight READMEs, `README.md`, and
`INSTALL.md` now read `"0.8"`; `openehr-rust.github.io/bin/sync-content.mjs`
was re-run so the vendored copies match. Second, `check_dependency_snippets`
was added to `scripts/check-docs.py`: it scans every `*.md` file for a line
matching `openehr[a-z-]* = "X.Y"` and compares `X.Y` against the current

**Residual, found minutes later by the same method.**
`openehr-rust.github.io/src/routes/+page.svelte` carries its own hand-written
`openehr = "0.1"` on the homepage — not vendored from a README, and not a
`.md` file, so it is outside `documents()`'s glob and `check_dependency_snippets`
does not see it either. `scripts/check-docs.py`'s own docstring names this
shape: *a guard is only as wide as its input list.* Fixed to `"0.8"`, with a
comment at the call site pointing back at this finding so the next reader
knows the check does not cover it. Left open rather than closed by widening
the checker: teaching `documents()` to also read `.svelte` files risks
matching unrelated Svelte-template syntax that happens to look like a
dependency line, which is a false-positive class this session had no time to
characterize.
local version's `major.minor`, catching a patch release correctly (`0.8` and
`0.8.1` are the same caret range) while still failing on a stale minor.

**Why it is not Medium.** Nothing that depends on this repository broke, and
no behaviour changed. It is here because the *shape* is `W-10`'s and `W-17`'s
again — a value copied into documents nothing was watching — recurring in a
place none of those checks happened to look.

## W-20 — the mutation gate could not see `openehr-sqlite`'s own commit-path changes — **Medium, fixed**

**Found 2026-09-12**, when a real push to `main` changing mutable code in
`openehr-sqlite/src/store.rs` — `commit_ehr_status`, and a refactor of
`commit_composition` — turned the `mutants (openehr-sqlite)` job red with
`cargo build failed in an unmutated tree`, not a caught-or-missed verdict.

**Why it had never been seen before.** `agents/auditing.md` already
documents the cause, as advice for a contributor running `cargo mutants`
by hand: `openehr-sqlite` dev-depends on its five sibling engine crates
so one test can compare all six dialects (`W-01`'s own remedy), and
`cargo-mutants`'s isolated-copy mechanism does not resolve
`../openehr-mariadb` from inside the copy it builds — it copies what a
plain `cargo build` needs, which does not include dev-dependencies, and
only discovers the gap when it then runs `cargo test`. The advice named
`--in-place` as the fix but the CI workflow itself never used it, for
`openehr-sqlite` or any other crate in the `mutants` job's matrix. Every
prior direct push that touched this crate changed only tests, docs, or
comments — shapes `cargo-mutants` does not mutate at all — so the job
reported a legitimate zero and nobody had cause to look underneath it
(the same "zero is not evidence" caveat the job's own CI comment already
states, for the other way a run yields zero).

**Consequence.** Not a false pass — the job failed, loudly, rather than
silently reporting a clean mutation run it had not actually performed.
But it is the same class of gap `W-18` closed one layer up: a gate that
cannot run at all on the exact code most worth mutating in this crate
(the append-only commit path) is not "occasionally skipped," it is
structurally unable to ever check that code, and would have stayed that
way indefinitely if this push had not happened to be the first in a long
time to touch it directly.

**Fixed.** `.github/workflows/ci.yml`'s `mutants` job now branches on
`matrix.crate`: `openehr-sqlite` runs `cargo mutants --in-diff ... --in-place`
(no `-j`, which `--in-place` does not accept, confirmed by the tool's own
error message rather than assumed from the flag's description); every
other crate in the matrix is unaffected. Reproduced locally against the
exact commit range CI had just failed on
(`git diff --relative 8fe1fa9..300c2a0 -- '*.rs'` inside `openehr-sqlite/`,
fed to `cargo mutants --in-diff ... --in-place`) before trusting the fix:
both mutants in that diff report `unviable` — the same, already-accepted
verdict `commit_composition`'s own return type gets, not a new gap
(`CommitOutcome` has no `Default`, so cargo-mutants' whole-body-replacement
mutant cannot compile).

**A second, related gap closed the same day, in `openehr-store` rather than
CI.** `run_ehr_status` — the new `EHR_STATUS` half of the shared conformance
suite, `src/conformance.rs` — has no `Store` to call inside `openehr-store`
itself; only `openehr-sqlite` has one, and its own real test is what
actually exercises it. The `mutants (openehr-store)` job, scoped to this
crate's own test suite, correctly could not see that exercise and reported
the function's whole-body-replacement mutant `MISSED`. `openehr-sqlite`'s
own job could not cover it either — the file lives outside
`openehr-sqlite/`, so `--in-diff` there never mutates it at all. Neither
job was wrong; the function is architecturally untestable from inside
either crate alone, the same shape `check_commit_rules` was in until a
direct unit test was added for it in the same push (that one *could* be
given a direct test, being pure; this one cannot, needing a real `Store`).
Excluded via `openehr-store/.cargo/mutants.toml`'s `exclude_re`, alongside
the pre-existing `run` (the composition half of the same suite, which has
carried the identical characteristic, silently, since it was written —
never flagged only because no diff since had touched its own lines).
Recorded here rather than left as a bare config file with no citation,
because a `.cargo/mutants.toml` a reader stumbles on later, with no
finding to point back to, reads as an unexplained carve-out rather than a
considered one.

## W-21 — `check-docs.py`'s own docstring claimed a prune that was actually a filter — **Low, fixed**

**Found 2026-09-12**, when the same session that had just run `cargo test`/
`RUSTFLAGS="-D warnings" cargo clippy --all-targets`/`cargo mutants` across
every crate in one working tree re-ran `scripts/check-docs.py` to verify a
small documentation edit, and it took over **nine minutes** — measured by
wall-clock, start to the completed output — for a check that had run in
about a second minutes earlier in the same session.

**Cause.** `documents()`'s own docstring already said, in as many words,
"`target/` is pruned during the walk rather than filtered after it" — a
sentence describing a fix for exactly this symptom, made once already. But
the code below it was `for path in sorted(ROOT.rglob("*.md")): ... if
"target" in rel.parts: continue` — a match yielded by `Path.rglob`, tested
and discarded, not a directory `target/` was ever excluded from descending
into. `rglob("*.md")` still calls `os.scandir` on every directory under
`target/` to see whether anything in it matches, exactly as if the `if`
below did not exist; the `continue` only stops the script from *reading*
what it finds there, after paying to find it. The comment stated the
mechanism the author intended, not the one `Path.rglob` actually offers —
and nothing had made that distinction expensive enough to notice until this
repository's eighteen `target/` trees, grown across ordinary `cargo build`/
`test`/`clippy`/`mutants` runs over the life of this audit, reached
**917,548 files** at the moment this was found.

**Consequence.** Local only — confirmed by reading `.github/workflows/
ci.yml`'s `claims` job, which runs `check-docs.py` on a fresh
`actions/checkout@v7` with no build step before it, so CI's own `target/`
never grows large enough for this to matter there. The cost fell entirely on
a working session that builds everything and then asks this script whether
its documentation still agrees with the tree — which is exactly the shape
of session this repository's own operating model expects to run continuously
(`AGENTS.md`), so "local only" is not "rare."

**Fixed.** `documents()` now walks with `os.walk`, which yields a
directory's subdirectory names as a list *before* recursing into them, and
removes `target`/`.git` from that list in place — a real prune: the walk
never opens either directory, so its cost stops scaling with whatever has
been built on top of the documentation tree. Timed after the fix, three
consecutive runs: 3.2–3.5 seconds, down from over nine minutes, with
identical output to the pre-fix run on the same tree (the same nine lines,
the same 28 counts) — the fix changed the traversal, not what it found.

**A second, unrelated gap surfaced writing this finding's own summary
paragraph.** Fixing `W-21` pushed this file's own total past twenty for the
first time, to "Twenty-one findings" — the first count in this register ever
to need a hyphenated word. `check_audit_summary`'s own parsing regex used
`(\w+) findings: (\w+) High \(...\), ...`, and `\w+` does not match a
hyphen: against "Twenty-one findings", it did not fail to match — `re.search`
retried starting mid-word, at "one findings: ...", and matched there,
silently reading the total as `1` rather than refusing to parse. The
`WORDS` dict this script's other checks already share had "twenty-one"
in it — some earlier count claim elsewhere in the tree had already needed
it — but `check_audit_summary`'s own capture groups had never been
exercised past a one-word count before, so nobody had reason to notice
they could not parse one. Fixed by widening the four count-group patterns
and the "fixed" group from `\w+` to `[\w-]+`, verified against this exact
sentence.

**A third gap, same mechanism, smaller scale.** Cross-checking the fix by
comparing `documents()`'s output against `git ls-files '*.md'` (they should
name exactly the same files) turned up 83 more files this function had been
reading that are not this repository's documentation at all:
`openehr-rust.github.io`'s own `node_modules`/`build`/`.svelte-kit` — its
gitignored SvelteKit build output, 3,221 files, carrying 83 vendored
`README.md`/`LICENSE.md` files from npm packages. Not the reason `W-21` was
opened, and never made the check take minutes the way `target/` did — but
the identical defect (a directory that should never be walked, walked
anyway) at a scale nobody had reason to notice by wall-clock alone. Folded
into the same `PRUNED` set `target`/`.git` now live in, rather than treated
as a separate finding, since fixing one without the other would have left
this exact cross-check failing.

**Follow-up, 2026-12-28.** The Rust source checks for denied capabilities
and untracked ignored tests had reintroduced this cost. Both now use
`rust_sources`, which prunes `target` during traversal.

---

## W-22 — The level checker missed tables with a role column — **Low, fixed**

**Found 2026-11-19.** `scripts/check-docs.py` reported agreement while the
root README gave PostgreSQL the level Schema and the owning matrix recorded
Verified. The checker looked only in the cell after the crate name. The README
has a role column there, and the scope table has both an engine and a floor.
Reading the level across the row flagged 13 stale cells across six documents
on the uncorrected tree. All were reconciled to the matrix (`W0.40`).

## W-23 — Production-source coverage is neither complete nor gated — **Medium, fixed**

**Initially measured 2026-11-19 with `cargo llvm-cov 0.9.1 --all-targets`.** The three
code-heavy workspaces established an unfiltered baseline: `openehr` covers 94.29%
of lines and 93.14% of functions; `openehr-store`, 53.88% and 69.71%;
`openehr-sqlite`, 82.08% and 51.49%. The store crate's own `aql.rs` is 0% in
its workspace even though SQLite and PostgreSQL exercise it downstream. That
is exactly the cross-crate-only shape mutation testing has already shown is not
evidence for the crate that owns a function. No coverage command exists in CI,
and nothing prevents either number falling.

Close only when every buildable workspace meets `W0.41`, a tree-derived CI
gate checks both 100% line and function coverage, and the locally documented
command is the command CI invokes. Do not close by excluding reachable
production code or by counting a downstream workspace's test as the owner's.

**Progress 2026-11-19.** Two owner-crate AQL tests raised `aql.rs` from 0% to
55.06% line coverage and `openehr-store` overall from 53.88% to 59.70% lines
(functions 69.71% to 72.17%). Extending the comparison assertions found and
fixed the real mixed-scalar query defect `db:D-18`, evidence that the uncovered
regions are not merely a score to normalize.

**Progress later 2026-11-19.** The first baseline counted inline test support,
so it was not yet the `W0.41` denominator. `openehr-store` now uses
`cargo +nightly llvm-cov`, disables coverage only on `#[cfg(test)]` modules,
and filters registry source. A test-only in-memory `Store` runs all six shared
conformance stories in the owner workspace; complete dialect-contract tests
exercise the schema generator, and additional AQL cases cover literal scope,
runtime parameters, path failures, descending sort, and parse-error conversion.
At that checkpoint the production-only result was **95.96% lines / 95.45%
functions**, up from 49.97% / 64.29% when test support was first removed from
the denominator.

**Progress 2026-11-20.** `openehr-store` now meets `W0.41`: **1,444/1,444
executable physical source lines and 112/112 functions**. Moving historical
selection behind one non-generic iterator body removed false per-driver closure
copies; an owner test now reaches AQL's alias-check error conversion; and LCOV
coalescing prevents mutually exclusive generic instantiations from counting one
physical line both hit and missed. Five remaining physical lines are compiler-
required fail-closed arms over `openehr::Scalar` and `ChainStatus`, both external
`#[non_exhaustive]` enums with no safely constructible current variant that can
reach those arms. `coverage-exclusions.tsv` pins each line by SHA-256, and
`scripts/check-coverage.py` was exercised against passing, newly-uncovered,
stale-exclusion, and incomplete-function inputs. `W-23` remains open for the
other nine buildable workspaces and the tree-derived CI gate.

**Further progress 2026-11-20.** The `openehr` owner workspace now measures
**9,630/10,382 executable physical source lines (92.76%) and 1,499/1,592
functions (94.16%)**, up from its honest 90.77% / 91.40% baseline. Test modules
remain excluded rather than inflating the denominator, and LCOV records are
coalesced by physical line. Focused owner tests closed the production gaps in
ADL 1.4/2 header refusals, time specifications, identifiers and serde glue,
intervals, archetype HRIDs, access control, and audit-chain storage boundaries;
only fourteen production files retain uncovered executable lines. Coverage
also exposed and then closed `lib:A-84`: `lib:D3.18g` now refuses computed
non-finite `Real` values at construction and never substitutes zero during
serialization. The full locked suite and this refreshed LCOV run pass after
that API change.

**Progress 2026-11-24.** The gate now exists: a `coverage` CI job measures
`openehr`, `openehr-store` and `openehr-sqlite` with the `W0.41` command, and
`scripts/check-coverage.py` enforces `coverage-floor.tsv` as a ratchet
(`W0.41a`). Measuring `openehr-store` on a clean build showed it **no longer
meets `W0.41`**: ten production lines and two functions were uncovered, all
introduced by the `RCA-IN-2..7` commits (`OFFSET`/`LIMIT` conversions in
`aql.rs`, `checked_total` in `conformance.rs`, the tag-MAC conversion in
`record.rs`) after the 100% result above was recorded. The earlier claim was
true when written and was not defended afterwards, which is why a gate was
needed. `openehr-sqlite/tests/faults.rs` injects 39 faults (removed tables
and columns, wrongly shaped stored values, refused writes) into a live store
and runs one battery of every `Store` operation under each; uncovered lines in
`openehr-sqlite` fell from 98 to 16. Reading `read_version` also showed each
branch column was read twice, the second read's error arm unreachable; it is
now read once. The same day `openehr-store` was repaired: the `OFFSET`/`LIMIT`
conversion became a generic `row_count` a test can hand a value that does not
fit, `checked_total`'s overflow panic and the keyed-tag columns of both
`project` instantiations gained tests, leaving **one** line, `record.rs:166`,
the `?` on `tag_mac_bytes`. `Chain::append` only produces 32-byte MACs, so no
safe input reaches that arm without a seam; it stays under a floor of 1 rather
than being excluded, because `W0.41` allows exclusion only for arms over
external `#[non_exhaustive]` enums. Floors at this date: `openehr` 172 lines /
37 functions, `openehr-sqlite` 16 / 19, `openehr-store` 1 / 0. **Since
2026-11-26:** `openehr` 168 / 37, `openehr-sqlite` 3 / 1, `openehr-store` 1 / 0.
SQLite went from 19 uncovered functions to 1 partly through tests
(`uncovered_paths.rs`, `read_only.rs`) and partly by removing 34 identical
error closures in favour of one adapter, which shrank the function count.
**Progress 2026-11-27.** `openehr-axa` is measured and gated (floor 72 lines /
32 functions). It started at 89.18% of lines by `cargo llvm-cov`'s count, which
includes the inline test modules; by production lines alone it reached
95.05% (71 of 1,434 uncovered). The tests that got it there found
`db:D-33` (EHR creation is not atomic) and `lib:A-87` (an untyped party
decodes as the record subject). The binary's refusals are measured through
the real executable (`tests/startup.rs`), whose profiles the gate collects.
Six further workspaces are not yet measured. Found while covering `cadl.rs` (2026-11-24): the refusal tables
in its tests assert only `is_err()`, and their `allow_archetype` entries begin at the
top level, where a slot is not legal, so they failed at offset 15 and never reached the
slot parser; the new test `refusals_under_an_attribute_name_the_defect` asserts the
message. The older tables are unchanged and may hide the same shape elsewhere.

Found while testing, not fixed: `IntervalEvent::interval_start_time` subtracts
a width one day at a time (`subtract_seconds`, `rm/data_structures.rs`), so a
width of `P4000000000D` (accepted by the duration parser, which allows any
`u32`) took 37 seconds to be refused on a development machine, measured once.
A width of 800 000 days is refused at once, because the year underflows. A closed-form day count would remove the
loop. Until then a caller that derives start times from untrusted widths pays
for it in CPU.

`openehr-axa` moved from Loco to Axa 0.21 on 2026-11-24, which changed what a
caller sees, recorded here because the tests do not all notice. (1) Error
bodies are RFC 9457 problems, not plain text; messages the caller needs travel
as `detail` through `controllers::Refusal`, which since Axa 0.23 (2026-11-24) delegates to `axa::Error::with_detail`. A handler that returns a bare
`(StatusCode, String)` now gets a generic problem with the message dropped, and
no compiler error says so. (2) Axa 0.22.0 was under the two-day minimum publish
age, so 0.21 was pinned at the time. Axa 0.24.0 (published 2026-11-24T23:09Z)
was taken on 2026-11-26, still inside that age, with the check waived for
`axa` alone by the maintainer (`CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE=0` for
the one `cargo update -p axa`; the lockfile diff is that crate only). Its
`Cli::environment`, `cli::answer`, `Cli::config` and `Tasks::run_or_list`
replace the hand-written dispatch in `app::run`; `cargo run -- task` and
`-- check` were run after the change. (3) Request
timeout, CORS and HSTS now follow Axa's environment defaults; `app::defaults()`
sets the timeout to the old ten seconds (since Axa 0.23; unobserved in the
running container). (4) The container binding and
environment are set in the `Containerfile`. Built with podman on 2026-11-24, it
started, listened on 0.0.0.0:5150 and answered `GET /openehr/v1/metadata` 200;
the authenticated routes were not exercised in the container. The three advisories `deny.toml` and CI once accepted for `loco-rs`
(`RUSTSEC-2026-0194`, `-0195`, `-0235`, and `-2024-0449`) are gone with it:
`cargo deny` and `cargo audit` report none.

Route census against the published REST description, 2026-11-24, found while
assessing `axa-openapi-docs`: the `ehr-validation` and `query-validation`
OpenAPI files in `openEHR/specifications-ITS-REST` (`master`, `computable/OAS`)
define 39 operations; `openehr-axa` mounts 10 of them, and 4 further routes the
files do not define (`GET .../composition` search, `.../_history`,
`.../version/{version_uid}`, `GET /metadata`). Not served include `PUT
/ehr/{ehr_id}/ehr_status`, `PUT /ehr/{ehr_id}`, the whole `versioned_*`
family, `contribution` reads, `directory`, `tags`, and every stored-query route
except `POST /query/aql`. The comparison was made by a throwaway script over
`AppRoutes::mounted()`, not by `axa_openapi_docs::drift`, against `master` and
not a numbered release, and the OpenAPI files were not vendored. The service
describes itself as an openEHR REST API and claims no coverage of this
surface; the gap is recorded so that the description is not read as one.

**Progress 2026-12-05.** `openehr-postgresql` is under the gate, on a floor of 80
uncovered lines and 54 uncovered functions (`W0.41a`), measured three times with
the same lines each time, on macOS aarch64 only. The floor admits no regression:
it is the crate's first measurement.

**Progress 2026-12-23.** Every buildable workspace is measured and gated. Five
were in neither the CI matrix nor the script: `openehr-mysql`,
`openehr-mariadb`, `openehr-mssql`, `openehr-oracle` and `openehr-assets`, at
90.32% to 94.47% of lines, measured on 2026-12-22. All five now meet `W0.41`.
`bin/test-coverage` takes its list from the tree, and `check-docs.py` fails when
CI's matrix differs from it. Thirteen of the fourteen workspaces are at 100%.
`openehr-postgresql` was the last on a floor, at 1,030 of 1,060 lines and 119 of
143 functions.

**The same day** it reached 100% (1,065 lines, 143 functions, nothing excluded),
and `coverage-floor.tsv` is empty. Most of what was missing was a statement
failing partway through a transaction.
`openehr-postgresql/tests/cut_connection.rs` reaches those by closing the
connection after each message a commit sends, and requires an engine error and
nothing written every time. `openehr-sqlite` gave up its two exclusions as well.

**What keeps this open is the exclusion register.** `W0.41` allows excluding only
a wildcard arm over an external `#[non_exhaustive]` enum. Five of the 43 lines in
`coverage-exclusions.tsv` are that. The other 38 are arms argued to be
unreachable: 34 in `openehr`, one in `openehr-store`, three in `openehr-axa`.
Each has a reason and a hash, and `check-coverage.py` cannot tell the two kinds
apart. Either the arms are rewritten so that they do not exist, as was done for
the two stores, or `W0.41` is amended to allow them. That is for the maintainer
to decide.

**Closed 2026-12-23.** The maintainer chose the rewrite. The 38 lines, in 22
places, are gone, and the register holds the five `W0.41` allows. No crate but
`openehr-store` has an exclusion.

**Two of the 22 reasons were false.** "`Real::from_str` cannot fail on a
lexer-validated token": it refuses `007.5`, which the lexer reads (`lib:A-169`).
"`Interval::point` cannot fail for reflexive ISO 8601 values": a duration of 400
digits of seconds has no known length and is not comparable with itself. Both
inputs were refused as they should be, by code no test had run and the register
said none could. Both are tested now. A third place, the attribute names of a
tuple, was unreachable because a check was missing (`lib:A-168`).

Most of the others needed one of three changes. A constructor's refusal is
written once, in `cadl::built`, and run by the constructors that do refuse. A
name matched as text became an enum, so there is no "none of these" arm. A check
no input reaches (a parser that stands still, a malformed chain tag, a command
nobody answered) became a function a test calls. In `openehr-axa`, that last one
used to exit 0, and a `401` whose challenge could not be written would have been
sent without one; it is now a `500`.

`check-coverage.py` refuses an excluded block that does not start on a `_ =>` arm
(tried against one that does not). It cannot see whether the enum is another
crate's. A `?` is still counted as run when only its success is: a line that
calls a fallible function is covered without its failure having happened.

## W-24 — Published statements are behind the tree — **Medium, fixed**

Found 2026-12-04, checking the remediation record of an external audit dated
2026-11-30, which listed both as dealt with or deferred.

- `SECURITY.md` says this project "has no funding vehicle at all" and cites
  `CONTRIBUTING.md` for it. `CONTRIBUTING.md` says GitHub Sponsors is open, and
  `.github/FUNDING.yml` points there. The record marked the passage fixed.
  *Corrected 2026-12-04.* The site below is what keeps this open.
- The published site's repository (`openehr-rust.github.io`, `main` at
  `5940d7b`, 2026-11-17) still names `openehr-loco` and never names
  `openehr-axa`. The copy in this tree under `openehr-rust.github.io/` is newer.
  The live pages were not loaded.

**2026-12-05.** The site was published from `main` at `d95372e`: the sibling
repository is at `0aae93e`, its deploy run succeeded, and the live audit page
names `openehr-axa`. It was a merge on top of the live history rather than the
force-push the site's README describes. The corrected
`SECURITY.md` was committed in pull request 6. Still open:
`scripts/publish-pages-subtree.py`, which that README tells a reader to run, is
only on the unmerged branch `chore/publish-pages-via-subtree`.

**2026-12-16.** Published again, with 0.16.0: the sibling repository is at
`bc4b824`, a commit on top of its history whose tree is this repository's
`openehr-rust.github.io/` at `3290034`, file for file. The deploy run
(49686274226) succeeded, and the live home page reads `openehr = "0.16"`. Still
open for the same reason as before: publishing is a hand-run copy, and the
script that would make it repeatable is on the unmerged branch.

**2026-12-24.** Published again, with 0.17.0: the sibling repository is at
`a6afa57`, a commit on top of its history whose tree is this repository's
`openehr-rust.github.io/` at `54c8abd`, file for file. The deploy run
(51478403580) succeeded, and the live home page reads `openehr = "0.17"`. Still
open for the same reason.

**2026-12-24, 0.18.0.** The sibling repository is at `2c4c9ab`, whose tree is
`openehr-rust.github.io/` at `4230176`. The deploy run (51661622317) succeeded, and
the live home page reads `openehr = "0.18"`. Still open for the same reason.

**2026-12-24, 0.19.0.** The sibling repository is at `458c8aa`, whose tree is
`openehr-rust.github.io/` at `6baeeb3`. The deploy run (51682866547) succeeded, and
the live home page reads `openehr = "0.19"`. Still open for the same reason.

**Fixed 2026-12-27.** `make publish` now runs `bin/publish-website` on
`main` and appends a commit to the website history. Website commit
`ad092a6` matched the site directory at `8d6efd5` byte for byte.
[Deployment 52096114194](https://github.com/openehr-rust/openehr-rust.github.io/actions/runs/52096114194)
succeeded. The live changelog included the pending patch.

## W-25 — CI does not run some checks the tree provides — **Medium, fixed**

Found 2026-12-04, the same way. In `.github/workflows/ci.yml`:

- `openehr-axa/tests/ingress.rs` (container, authorization and restart
  durability) is `#[ignore]`d and no job runs it. *Wired 2026-12-05 into the
  `test / openehr-axa` leg. It passes on the maintainer's machine; no CI run has
  executed it.*
- `openehr-postgresql`, at level **Verified**, is in neither the `coverage` nor
  the `mutants` matrix. `W-23` covers the coverage half. *Wired 2026-12-05 into
  both, through `verify-store.sh`. Locally the coverage gate holds, and a mutation
  run over the uncommitted `store.rs` changes tested 9 mutants: 3 caught, 6
  unviable. No CI run has executed either. This stays open until one is green.*
- The summary counts of `spec/databases/audit.md` are checked by nothing, unlike
  those of this register and `openehr/spec/audit.md`. *Fixed 2026-12-04:
  `check-docs.py` counts them, and fails when the sentence disagrees.*

**Fixed 2026-12-05** (pull request 6). The first CI run failed in the container
test: the test passed, and `compose down` then failed because the Ubuntu 26.04
AppArmor profile for `pasta` refuses podman's `SIGTERM`. The job now allows that
signal. The next run passed all 62 checks: the container test ran once (7 access
records, 5 denied), `openehr-postgresql` coverage held at 881/961 lines and
81/135 functions, and its mutation job tested 9 mutants and missed none.

## W-26 — Two checks a contributor runs did not match CI — **Low, fixed**

From an external audit (Antigravity, 2026-11-30), `AG-02`, `AG-03`, which rated the first High as a CI blocker.

- `openehr-postgresql/tests/restore_drill.rs` failed `cargo fmt --check`, which
  `bin/check-crates` did not run.
- `bin/check-locks` failed under macOS `/bin/sh` with an unbound variable.

Both are corrected, and `bin/check-crates` runs the format check.
`/bin/sh bin/check-locks` passed on 2026-12-05. **Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## W-27 — Ten passages contradicted the code — **Low, fixed**

From an external audit (Antigravity, 2026-11-30), `AG-13`: stale comments and documents in `openehr-axa`,
`openehr-store`, `PHI.md`, `SECURITY.md`, the CI workflow and the database
register.

**Fixed 2026-11-30**, except the funding sentence in `SECURITY.md`, which the
record marked fixed and was not; that was corrected 2026-12-04 (`W-24`). Register
entry written 2026-12-05. The other nine passages were not each re-read.

## W-28 — Documents called SQLite the only store after there were two — **Low, fixed**

**Found 2026-12-06**, by writing the check `tasks.md` asked for.

`openehr-postgresql` has had a `Store`, and been at **Verified**, since
2026-09-12. `CLAUDE.md`, `COMPARISONS.md`, `index.md`, two files under
`agents/`, the `openehr-sqlite` README, its annex and its site page,
`openehr-store`'s `aql` documentation, and the persistence specification and
matrix still said otherwise. `db:X15.10` and `db:X15.11` were recorded as
untestable for want of a second store; they are untested. `check-docs.py`
compares stated levels, and none of these sentences states one.

`check_exclusive_level_claims` now refuses the wordings that went stale
(`W0.40`). It reported them before they were corrected. It matches a few literal
forms, so another wording would pass. The READMEs and documentation already
published in 0.13.0 keep the old sentences.

**Fixed 2026-12-06.**

## W-29 — Documents denied features the code has had for months — **Medium, fixed**

**Found 2026-12-07**, reading for a glossary.

`SECURITY.md` listed "AQL is parsed and never executed" among the boundaries
that are not vulnerabilities, while `openehr-store` has executed a bounded subset
since 0.10.0 and `openehr-axa` serves it: a reader could have withheld a report
against code that runs. The root README, two guides, the openEHR skill and the
six engine READMEs said the same of AQL. The engine READMEs said archetype
validation existed nowhere, and the `openehr-sqlite` README said its store had no
hash chain, no recorded schema version and no concurrency test; it has all three.

Corrected. No check compares such sentences with the code, so they can go stale
again. The READMEs published in 0.13.0 keep them.

**Fixed 2026-12-07.**

## W-30 — Commits are unsigned again, though the documents say they are signed — **Low, fixed**

**Found 2026-12-06**, written down 2026-12-07. `SECURITY.md` and
`MAINTAINERS.md` say commits are signed with the maintainer's SSH key from
2026-08-27 on. Commits made from 2026-12-06 in an AI-assisted session, on a
machine without that key, are unsigned (`git log --format=%G?` reports `N`).
The merge commits GitHub made for them verify with GitHub's key, not the
maintainer's. `v0.13.1` was not tagged for the same reason.

A history cannot be signed without rewriting it, and these are published.

**Fixed 2026-12-08**, both ways: `SECURITY.md` and `MAINTAINERS.md` say which
commits are unsigned, and the sessions that commit now sign with a second key.
GitHub reported `verified: true` for `d2c6e97`. What that signature is
worth is stated there: it names the machine, not a review.

## W-31 — The site's "view source" links named files that do not exist — **Low, fixed**

**Found 2026-12-13**, while adding the changelog to the site. Every
specification page linked its source to `blob/main/spec/<page>.md`, which is
the repository-level specification, not the library one the page renders
(`openehr/spec/<page>.md`); and the `openehr` crate page linked to the
repository's own `README.md`, a different document from the crate README it
renders. `scripts/check-docs.py` checks the Markdown the site copies, and
nothing checked the links the site builds around it.

**Fixed 2026-12-13** in the site source: each page links to the file
`bin/sync-content.mjs` copied, at its monorepo path. `bin/check-links.mjs`
fails a build that links to a page or anchor it did not build, or, with the
monorepo beside it, to a repository file that does not exist; it runs in the
site's deploy workflow and was seen to fail on a broken route. All 94
repository links resolve. **Published 2026-12-16:** that repository is at `bc4b824`, copied file for file
from this tree at `3290034`, and its deploy run (49686274226) built, ran
`check-links` and deployed.

**Follow-up, 2026-12-29.** Refreshing the site exposed three links to
`W0.45` that failed the anchor check. The renderer now resolves relative
links against the original repository path before mapping them to site
routes. From `openehr/spec/corpus.md`, `index.md` points at the library
specification on the site. `../../spec/index.md` points at the repository
specification on GitHub. Previously both resolved to the library page.

## W-32 — Dependency bounds admitted versions that do not build, or store numbers differently — **Medium, fixed**

**Found 2026-12-14**, by the first run of `cargo update -Z
direct-minimal-versions` over the eight published crates. A bound is a claim to
every downstream lock file, and four were false:

| Crate | Declared | Lowest that works | What the gap did |
| --- | --- | --- | --- |
| `openehr` | `zeroize = "1"` | 1.5 | 1.0–1.4 have no `ZeroizeOnDrop`, which `security::audit_chain` derives: the crate did not compile |
| all eight | `serde_json = "1"` | 1.0.149 | 1.0.0 has no `arbitrary_precision`, so the range did not resolve at its own floor; **up to 1.0.148 `Real` stored `1e5` as written, from 1.0.149 as `1e+5`** |
| `openehr`, `openehr-store` | `serde = "1"` | 1.0.220 | below the floor `serde_json` 1.0.149 needs, so the declared range did not resolve |
| `openehr-postgresql` | `rustls = "0.23"` | 0.23.22 | earlier 0.23 releases lack the `prefer-post-quantum` feature it enables |

The `serde_json` row is the serious one. A downstream application locked to
1.0.148 builds every crate cleanly, and `openehr` then stores one number as two
different canonical texts — and two different digests — from the same release,
depending on that lock. `openehr`'s tests fail on 1.0.148, but nothing ran
them there: CI uses the committed locks, which hold the newest versions.

**Fixed 2026-12-14**: the bounds are raised to the floors in the table, each
found by bisecting (`serde_json`: 1.0.148 fails `openehr`'s tests, 1.0.149
passes), and each of the eight crates passes `cargo test` with every direct
dependency at its floor. `SJ3` states the `serde_json` floor and `RV9` the
general rule; the `minimal-versions` CI job checks it on every push. The
crates already published (0.15.0 and earlier) keep their `"1"` bounds, which
cannot be changed after the fact.

## W-33 — The cryptography inventory missed a package an advisory named — **Medium, fixed**

**Found 2026-12-07 and again 2026-12-22**, the second time beside
`RUSTSEC-2026-0705`, which names it. `fiat-crypto` is built into `openehr-axa`
and `openehr-server`, under `orion`. It was in neither the inventory nor the
checker's list of names, so `check-crypto-inventory.py` passed (`W0.42`). A list
of names finds only what somebody thought of, which is **W-13** again.

**Fixed 2026-12-22.** `fiat-crypto` is inventoried, and so are `cmov` and
`ctutils`, which the new rule found: every direct dependency of a cryptographic
package must be classified as one or as plain.

**Provider inventory follow-up, 2026-12-28** (`W0.42`). The inventory still
excepted both service crates from the `ring` check despite the move to
`axa` 0.31.1. The locked graph selects `aws-lc-rs`. Removed both exceptions
and extended the check to all Cargo targets.

## W-34 — The compliance and privacy documents denied protections that exist — **Medium, fixed**

Found 2026-12-23. `spec/databases/13-compliance-mapping.md` is what an assessor
is told to cite. It said that no reads are recorded (`openehr-axa` has recorded
them since 2026-08-02, when configured), that there is no hash chain, that nothing
checks whether a caller may see a record (`db:PR12.18`), that append-only is
verified on three engines (all six), and that one engine crate has a store (two).
`PHI.md` repeated part of it and contradicted itself on the rest. `db:M3.16` was
headed "implemented" and ended "no such chain exists in this repository".

This is **W-29** again, in the documents where it matters most: a reader plans
for a gap that is not there, or stops trusting the rows that are right.

**Fixed.** Each row was checked against the code and the matrix. The corrected
rows say where a protection stops: reads are recorded only by `openehr-axa` with
its log on, and the chain is checked only when someone runs the check.
`check-docs.py` now fails on "not implemented" beside a requirement a matrix marks
satisfied, in every document. A denial that names no requirement next to it is
still not seen.

## W-35 — The registers called released fixes unreleased — **Low, fixed**

Found 2026-12-24. A finding's entry is written when it is fixed, before the fix
ships, so it ends by saying the fix has yet to go out. Sixty-four entries still
said that: fifty-nine
in `openehr/spec/audit.md` and five in `spec/databases/audit.md`, about fixes
that went out in 0.13.0 to 0.17.0. A reader deciding whether an upgrade fixes a
problem was told that it does not.

**Fixed.** Each now names the first release whose tagged tree records the finding
as fixed. `check-docs.py` fails when an entry that said so in the
commit that recorded the last release still does, so that commit has to
correct them (`agents/publishing.md`).

## W-36 — JSON rejection messages exposed submitted values — **High, fixed**

The [26 December audit](../docs/audits/2026-12-26.md) found that a quote
or backtick inside a value defeated the quotation filter in `openehr-json`.
Some model readers also interpolated a submitted `_type` directly. A synthetic
marker reached the output of both check formats and canonicalization.

**Released in 0.20.1** on 2026-12-27. `ReadError` takes a fixed category
and position from the parser (`FC5`, `lib:X11.7`). The text and identifier
readers report the expected class. Dispatch errors limit class names to 64
characters (`lib:X11.7a`). See `openehr-json/tests/binary.rs` and
`openehr-json/tests/library.rs` for the two output streams and library errors.

The same audit's storage finding is `db:D-60`. For findings 03–17, the
[audit](../docs/audits/2026-12-26.md) records the original observations.
Fixes and outstanding verification are tracked in the [task list](../tasks.md#audit-intake-2026-12-26-and-follow-up-code-review).

## W-37 — An empty image scan passed the container check — **Medium, fixed**

At `6c43466` the runtime carried the service lockfile, but the scanner coverage
check compared only the separate CycloneDX report. The positive fixture in
`scripts/test_container_checks.py` passed an empty image report. The image
inventory and install guide also omitted the file. On 2026-12-28 the verifier
began comparing the archived lockfile with the source and checking the image
report independently (`W0.43`). The regression test refuses an empty report,
the wrong file, and a wrong version even for a package outside the build.

The same review found that a failed smoke request printed every argument,
including the disposable bearer header. A simulated HTTP 403 reproduced
the echo. The error now reports just the expected and actual status codes.
The same simulation confirmed the header and request body stayed out of
the diagnostic.

## W-38 — The editor omitted workspaces from the crate check — **Low, fixed**

The VS Code picker offered ten workspaces. All four focused crates were
missing. On 2026-12-28 `scripts/check-docs.py` rejected that list against the
top-level non-fuzz manifests (`W0.39`). The picker now includes them.

## W-39 — Rustdoc misstated refusals and store evidence — **Low, fixed**

On 2026-12-28 the example sweep found `Events_exists` and `Uid_valid` in
constructor docs where the errors say `Events_valid` and `Uid_mandatory`.
The new examples assert the returned names. `VersionRow::project` listed
only JSON errors despite refusing a deletion with content and a mismatched
contribution (`db:H5.2`, `db:H5.22`). Its error list now covers both.
The SQLite crate docs also claimed its tests verified shared logic on every
engine, and the store guide described SQL Server's resolved failure as
current. Both now distinguish the evidence for each engine (`W0.3`).

## W-40 — An incomplete corpus could pass as a complete run — **Medium, fixed**

On 2026-12-29 both external runners skipped directory errors. A missing ADL
input could be counted as a missing definition, and an unreadable composition
could appear to be a parse error. The tests required a non-empty run, so the
remaining files could still pass.

The shared walker now fails on listing and read errors. Two Rust tests exercise
those failures. `scripts/check-corpora.py` independently enumerates the pinned
Git trees, checks each stage's input set and compares the results by file
(`W0.45`). The local run matched the pre-change verdicts for all 2,029 files.
`scripts/test_corpora.py` also checks a loss concealed by a gain on another file.

## W-41 — A standalone Rust installation could override coverage's nightly toolchain — **Medium, fixed**

On 2026-12-29, `RUSTUP_TOOLCHAIN=nightly rustc --version` reported
Homebrew Rust 1.100.1. The same happened to Cargo. The coverage run used
that installation's tool path and failed to find `llvm-profdata` when
merging profiles. Stable Rust does not enable the nightly
`coverage(off)` attributes that keep inline tests out of the production
denominator (`W0.41`).

`bin/test-coverage` now asks rustup for nightly's Cargo and puts that
toolchain's directory first on `PATH` for the run. On 2026-12-29
`bin/test-coverage openehr` selected Rust 1.102.0-nightly and measured
14,923 of 14,923 executable lines and 2,230 of 2,230 functions, with no
exclusions. `scripts/test_coverage_runner.py` puts a failing standalone
Cargo first and verifies that the selected toolchain wins.
This explains a difference between installations. The December 3 failures
had no saved logs to establish their cause.

**Follow-up, 2026-12-29.** While checking `lib:K15.47`, the tests passed
but LCOV listed the annotation reader twice. With `RUSTC_WRAPPER=kache`
the unit-test binary used the checkout path and the integration-test
binary used `/src/src/am/annotations.rs`. Only the former matched the
production tree, losing every hit from the integration tests. The runner
now clears both Cargo compiler wrappers during measurement. The runner
test supplies both variables and checks they do not reach Cargo.
The rerun measured 14,955 of 14,955 lines and 2,236 of 2,236 functions
in `openehr`, and 637 of 637 lines and 87 of 87 functions in
`openehr-archetype`, with no exclusions.

## W-42 — The local changelog check ignored uncommitted source — **Low, fixed**

On 2026-12-29 the check reported no library changes since publication with
six edited source files. The Git comparison stopped at `HEAD`. It now reads
through the working tree, including non-ignored new Rust source (`W0.39`).
`scripts/test_changelog.py` verifies the result in a temporary repository
for unstaged edits, staged edits, a nested new file and an ignored file.
The check found all six changes locally.

## W-43 — The MariaDB image pin named a build upstream deletes — **Medium, fixed**

`schema / mariadb` failed on `main` on 2026-12-30 with `manifest unknown`. The
pin was `quay.io/mariadb-foundation/mariadb-devel:11.4` by digest, and that
repository rebuilds the tag about daily and deletes the earlier manifests. The
same failure on 2026-12-29 had been met by refreshing the digest, which lasted
less than a day. A digest fixes what an image is and says nothing about how long
it can be fetched, so the pin satisfied every check of `W0.43` and could not be
built from.

`containers/mariadb-11.4` now builds the image from MariaDB's signed 11.4.14
packages in `archive.mariadb.org`, whose directories are named for a release.
The alternative the inventory suggested, Fedora 43's `mariadb-server`, is 10.11,
and would have changed the engine under a crate that says 11.4.
`verify-schema.sh mariadb` passed against it on ARM64 on 2026-12-31.

Not covered: `mcr.microsoft.com/mssql/server` and `ghcr.io/gvenzl/oracle-free`
are still pinned by digest under a moving tag. Neither has lost one yet.

## W-44 — The `openehr-postgresql` coverage job failed now and then — **Low, fixed**

**Requirement:** `W0.41`. The job measured 131 of 132 functions in three runs seen,
on 2026-12-16 and twice on 2027-01-01, one of them on a change that did not touch
the crate. Reproduced on 2027-01-02, on the twelfth local run: the function that
never ran was the closure mapping a failed `COMMIT` in `versions_page_in`.

Only `tests/cut_connection.rs` can make that `COMMIT` fail. It closed the
connection after a set number of TCP reads, and a read holds one message or
several as timing has it. Sixty sweeps of `versions_page_in` ended after 8, 9 or
10 reads, and the other operations varied the same way. A sweep whose next run
needed fewer reads than its last went from cutting an earlier message to
succeeding, and lost no `COMMIT`. So the test claimed to cut "at every point" and
on some runs did not.

**Fixed:** the proxy counts TLS records, which the client frames and TCP timing
does not change. Sixty sweeps then ended at the same count every time, for each
operation, each the highest the reads had reached.

## W-45 — Two cited requirements had never been written — **Low, fixed**

**Requirement:** `db:C0.5`, under which a citation resolves to a requirement or to
its withdrawal. `search-adjuncts.md` and the bounded-adjunct document cited
`M14.9` and `M14.16` for what the SQL Server and Oracle annexes concluded.
Neither id was ever defined. Found on 2027-01-02 while choosing the number for a
new departure.

**Fixed:** both now say what the annexes do say, and `scripts/check-docs.py`
`check_cited_ids_exist` fails on a citation in a specification that no bullet,
heading or table row defines. With one of the citations put back, it fails.

## Publish-age waivers

The maintainer's cargo configuration refuses a version younger than 2 days.
Each exception is recorded here.

- **2026-12-29, release 0.21.0.** The maintainer requested publication
  without the cooldown. `openehr` published without a waiver; the seven
  crates after `openehr` ran with `--config 'registry.global-min-publish-age="0"'`
  and `--locked` against the committed lockfiles. The user-wide Cargo
  configuration is unchanged.
- **2026-12-27, release 0.20.1.** The maintainer requested publication
  without the cooldown. The dependency refresh and publication commands
  use `CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="0 seconds"` for this release.
  The user-wide Cargo configuration is unchanged.
- **2026-12-25, release 0.20.0.** Approved by the maintainer ("y", answering a
  request to publish all eight with the wait waived). Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the seven crates after
  `openehr`, and without it for `openehr`. Each packaged `Cargo.lock` was compared
  with the committed one before upload: no name and version outside it, for all
  eight. Each archive's checksum matches the registry's. No committed lockfile
  changed.
- **2026-12-24, release 0.19.0.** Approved by the maintainer ("cargo publish (and
  approve skipping cooldown)"). Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the seven crates after
  `openehr`. Each packaged `Cargo.lock` was compared with the committed one: no
  name and version outside it, for all eight, before upload for the seven and
  after it for `openehr`. Each archive's checksum matches the registry's. No
  committed lockfile changed.
- **2026-12-24, release 0.18.0.** Approved by the maintainer ("y", answering a
  request to waive the rule for these seven crates). Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the seven crates after
  `openehr`. Each packaged `Cargo.lock` was compared with the committed one
  before upload: no name and version outside it, for all eight. Each archive's
  checksum matches the registry's. No committed lockfile changed.
- **2026-12-24, release 0.17.0.** Approved by the maintainer ("next", answering a
  request to waive the rule for these seven crates). Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the seven crates after
  `openehr`. Each packaged `Cargo.lock` was compared with the committed one
  before upload: no name and version outside it, for all eight. Each archive's
  checksum matches the registry's. No committed lockfile changed.
- **2026-12-16, release 0.16.0.** Approved by the maintainer ("publish, cargo
  publish"). Run with `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the
  seven crates after `openehr`. Each packaged `Cargo.lock` was compared with the
  committed one before upload: no name and version outside it, for all seven.
  Each archive's checksum matches the registry's. No committed lockfile changed.
- **2026-12-10, release 0.15.0.** Approved for this release. Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`. Each archive's checksum matches
  the registry's. The packaged `Cargo.lock`s were not compared with the committed
  ones for this release.
- **2026-12-08, release 0.14.0.** Approved for this release. Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`. The packaged `Cargo.lock`s were
  compared with the committed ones **after** upload, not before: no name and
  version outside them, for all eight. Each archive's checksum matches the
  registry's. No committed lockfile changed.
- **2026-12-07, release 0.13.1.** Approved for this release, on the same terms as
  0.13.0. Run with `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`. Each packaged
  `Cargo.lock` was compared with the committed one before upload: no name and
  version outside it, for all eight. Each archive's checksum matches the
  registry's. No committed lockfile changed.
- **2026-12-07, `serde_json` 1.0.157.** Approved by the maintainer, about 10 hours
  after its release, for `RUSTSEC-2026-0649` and `RUSTSEC-2026-0650`. Updated with
  `cargo update -p serde_json --precise 1.0.157` in all 18 lockfiles: only that
  package's version and checksum changed, and the checksum matches the
  registry's.

- **2026-12-05, release 0.13.0.** Approved for this release's seven crates
  published after `openehr`, on the same terms as 0.12.0. The maintainer ran the
  publishing script. Each packaged `Cargo.lock` was compared with the committed
  one before upload, and again afterwards against the uploaded archives: no
  name and version outside it, for all eight. Each archive's checksum matches
  the registry's. No committed lockfile changed.
- **2026-12-03, release 0.12.0.** Approved for the seven crates published after
  `openehr`, which each require a sibling released minutes earlier. Run with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`, which lifts the check for
  the whole command, so each crate's packaged `Cargo.lock` was compared with
  the committed one before publishing: no name and version outside it, for all
  seven. No committed lockfile changed.
- **2026-11-26, `axa` 0.24.0.** Recorded with the finding it belongs to, above.

## What this audit did not cover

Stated so that "not examined" and "examined and sound" stay distinguishable
(`W0.3`):

- **The `openehr` crate's Reference Model conformance.** 150 unit tests, 144
  integration tests, and 8 doctests pass, and the crate has its own audit register
  with seventeen findings. This audit did not re-verify any of them against the
  openEHR primary sources.
- **SQL Server and Oracle DDL — no longer a gap, kept as a correction.** This
  said neither had been parsed by the engine it names, SQL Server because it
  segfaults under qemu on arm64 and Oracle because the images available then
  needed registry authentication. Both closed 2026-09-06: `gvenzl/oracle-free`
  is a public image needing no login, and once `verify-schema.sh`'s own bugs
  stopped standing between the DDL and a real SQL Server, the live run found
  and led to fixing a genuine defect in this crate's DDL (`db:D-12`). Both
  crates are **Schema**.
- **The SQLite store under concurrency — no longer true, kept as a correction.**
  This said "nothing exercises concurrent writers". It was closed on 2026-08-01
  by `openehr-sqlite/tests/concurrency.rs` (`db:D-02`, and `db:D-06` which that
  test found), and four documents including two **normative requirements** went
  on saying otherwise until 2026-08-21. See **W-17**.

  What is still uncovered: concurrency on any engine other than SQLite, and any
  race other than the two that `db:R4.5` and `db:H5.4` name.
- **Fuzzing.** No parser in either crate is fuzzed; `openehr`'s own register
  carries this as **A-09**.
