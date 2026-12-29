# AGENTS.md

Operational guidance for anyone — human or agent — working in this repository.

## Specification Driven Development

**The `spec/` directory is the source of truth.** 
- Before doing anything read all files inside the `spec/` directory using your file-reading tools.
- Treat all files inside `spec/` as strict requirements. Where any file disagrees with the spec, the spec wins: fix the file, or change the spec on purpose and bring the other files into line in the same commit. 
- Do not improvise structure, style, or citation practice.

## More

**This file is not normative.** It describes how to work; the specifications
decide what must be true. Where this file and a specification disagree, the
specification governs and this file has a defect (`W0.2`). The specifications are:

- [`spec/index.md`](spec/index.md) — the repository: crate map, identifier
  namespaces, the conformance ladder, publishing.
- [`spec/databases/`](spec/databases/index.md) — storing openEHR in SQL.
- [`openehr/spec/`](openehr/spec/index.md) — the Reference Model library.

Detailed topic guides live in [`agents/`](agents/index.md). The same
orientation, condensed, ships as a Claude Code Skill at
[`openehr-rust-maintainer-skill/SKILL.md`](openehr-rust-maintainer-skill/SKILL.md),
for a session or tool that has not loaded this file.
[`openehr-skill/SKILL.md`](openehr-skill/SKILL.md) is a different skill, for
openEHR concepts rather than this repository's own conventions.

## What this repository is

Twenty-two crates implementing openEHR in Rust: one Reference Model library, one
engine-agnostic persistence library, six SQL engine crates, an HTTP service, an
asset generator, four focused crates (`openehr-aql`, `openehr-json`,
`openehr-archetype`, `openehr-server`; `spec/focused-crates/index.md`), and
eight fuzz harnesses. The first eight are published to crates.io at 0.20.1;
the other fourteen are `publish = false`.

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
| `openehr-axa` | HTTP service on Axum and Axa; verifies PASETO `v4.public` | outside the ladder (`W0.32`) |
| `openehr-assets` | regenerates `assets/`, and fails the build on a stale one | not published |
| `openehr-fuzz`, `openehr-<engine>-fuzz` × 6 | fuzz harnesses | not published |

`openehr-axa` states **evidence** rather than a level: every rung on the ladder
is defined by DDL, a `Store`, or a database server, and a service crate is none
of those (`W0.32`).

Each crate is **its own Cargo workspace**. There is no root workspace. Run cargo
from inside a crate directory.

## The rules that matter most here

These are the ones this repository has broken, not a generic list.

1. **Never claim more than is verified** (`W0.3`). "The same code path works
   elsewhere" is not evidence. Every finding in
   [`spec/audit.md`](spec/audit.md) is a version of this.
2. **A gap that is not written down reads as a pass** (`W0.4`). If you find
   something wrong and cannot fix it now, add it to the audit register. Do not
   leave it for the next reader to rediscover.
3. **A guard is only as wide as its input list.** The cross-dialect comparison
   that exists to catch copied dialects compared five of six, and the sixth was a
   copy. When you add a guard, add a check that the guard covers everything.
4. **Do not copy a crate to make a new one.** That is how `openehr-mariadb`
   became `openehr-mysql` under another name. Start from the trait and implement
   the four things a dialect owns.
5. **Specification first** (`W0.19`). Discovering a requirement while
   implementing is normal; write it down before the commit lands.

## Build, test, verify

```sh
# One crate
cd openehr && cargo test
# `RUSTFLAGS="-D warnings"` is what CI sets, and the difference is not
# theoretical: a lint that fires only under it passed locally and failed in CI.
cd openehr && RUSTFLAGS="-D warnings" cargo clippy --all-targets

# Every buildable crate. The list is fourteen workspaces, derived from the tree.
bin/check-crates   # exits nonzero, naming the crates, if any fails

# The committed assets are what the code renders
(cd openehr-assets && cargo run -- check)

# The documentation's counts, versions, conformance levels, and shared blocks
python3 scripts/check-docs.py          # --fix rewrites copies from their owner

# Benchmarks. `--test` is the one-iteration form CI runs; bare `cargo bench`
# takes measurements and asserts nothing (`W0.34`, `W0.35`).
(cd openehr && cargo bench -- --test)
(cd openehr-store && cargo bench -- --test)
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

The MSRV is **N−2** — two Rust releases behind stable, currently 1.99 (raised
from N−3 on 2026-08-29) — and the `msrv` job re-derives that number rather than
trusting a constant, so it goes red within six weeks of every Rust release. Fix
the number; do not pin the toolchain. See
[`spec/rust-msrv-n-minus-2/index.md`](spec/rust-msrv-n-minus-2/index.md).

Lints are `deny`, not `warn`: `missing_docs`, `missing_errors_doc`,
`missing_panics_doc`; `unsafe_code` is `forbid`. Clippy runs at `pedantic`. The
tree is currently at **zero warnings** — keep it there.

`unsafe_code` is forbidden **twice over, in all twenty-two crates**:
`[lints.rust]` in every manifest, and `#![forbid(unsafe_code)]` at every crate
root and every fuzz target (34 files). Both were completed on 2026-08-26, and
neither is redundant:

- The **manifest** covers files nobody has written yet. A fuzz target added
  tomorrow is forbidden `unsafe` whether or not its author types the attribute —
  an attribute-only guard is a guard only as wide as its file list, which is the
  shape that has already bitten this repository twice.
- The **attribute** survives a manifest edit and is visible in the file it
  protects, which a `Cargo.toml` line is not.

Until that date the eight fuzz crates had **no `[lints]` table at all**, so
`unsafe_code` was forbidden in none of the 21 fuzz targets while this file said
the tree forbids it. No `unsafe` was present — the claim was true of the code
and false of the configuration.

### Verifying a dialect against a real engine

This is what separates conformance level **Dialect** from **Schema**, and it has
found a real defect in four of the five crates it has been run against — every
one but `openehr-oracle`, whose DDL held up on first real contact.

```sh
sh openehr-store/scripts/verify-schema.sh postgresql   # PostgreSQL 18
sh openehr-store/scripts/verify-schema.sh mysql        # MySQL 8.4
sh openehr-store/scripts/verify-schema.sh mariadb      # MariaDB 11.4
sh openehr-store/scripts/verify-schema.sh mssql        # SQL Server 2022
sh openehr-store/scripts/verify-schema.sh oracle       # Oracle Database Free
```

Requires `podman`, which is also what CI uses. It
provisions the engine, runs
the generated DDL, runs it **again** to prove idempotence, seeds a row, and then
checks the append-only tables refuse `UPDATE` and `DELETE` **with that row
present**. The row matters: a `FOR EACH ROW` trigger on an empty table never
fires, so a check on zero rows reports a refusal it never performed.

**Both remaining engines reached Schema 2026-09-06.** `openehr-oracle`:
`gvenzl/oracle-free` needs no registry login, unlike the official Oracle
images this section used to say blocked every branch, and its DDL parsed
clean on the first real run. `openehr-mssql`: getting a live run at all took
five rounds of fixing the verification script itself, and once the DDL
finally reached a real server it found a genuine defect —
`append_only_sql`'s `CREATE TRIGGER` shared a batch with every statement
before it, which SQL Server refuses outright (`Msg 111`, `db:D-12`). SQL
Server 2022 still segfaults under qemu on arm64, so
`sh ... verify-schema.sh mssql` on Apple Silicon will still not tell you
anything useful about it — CI's own x86_64 runners are what verify it now.

### CI

`.github/workflows/ci.yml` runs on pushes to `main`, pull requests, a weekly schedule and manual dispatch.

| Job | Covers |
| --- | --- |
| `test` | clippy, tests, and docs for each of the fourteen buildable crates separately — one `--workspace` invocation would silently miss one, since each crate is its own workspace. `openehr-assets` was absent from this list and its nine tests had never run (`spec/audit.md` **W-12**). For `openehr`, `python3 scripts/check-corpora.py` also runs the ignored ADL and JSON tests against temporary pinned checkouts (`W0.45`). For `openehr-axa` also its container test, which builds the image and drives it through `compose.yaml` (`db:PR12.18`) |
| `msrv` | derives N−2 from the stable toolchain it just installed, checks every manifest and document declares exactly that, then **builds and tests on it**. See [`spec/rust-msrv-n-minus-2/index.md`](spec/rust-msrv-n-minus-2/index.md); this job is expected to go red within six weeks of every Rust release, and that is the point |
| `minimal-versions` | for each of the eight published crates and the four focused ones, `cargo update -Z direct-minimal-versions` on nightly, then `cargo test`: every direct dependency at the lowest version its manifest admits (`RV9`). Its first run found four false bounds, one of which changed how a number is stored (`spec/audit.md` **W-32**) |
| `examples` | the six runnable tutorials in `openehr`, plus the persistence tutorial in `openehr-sqlite` |
| `bench` | `cargo bench --benches -- --test` runs each Criterion benchmark once. No wall-clock threshold (`W0.35`). The `openehr` workspace also runs `cargo test --locked --release --lib` to exercise the 1 MiB AQL stack limit (`lib:Q12.15c`) |
| `schema` | `verify-schema.sh` against real PostgreSQL, MySQL, MariaDB, SQL Server, and Oracle containers — all five pass |
| `restore` | Checks the archive signature with a key supplied separately from the bundle, then loads and exercises the saved image on another runner |
| `assets` | `openehr-assets` regenerates the committed DDL/schema files and fails the build if a committed one is stale |
| `supply-chain` | `cargo deny check` and `cargo audit` against all twenty-two crates, fuzz crates included, using one shared `deny.toml` at the repository root — no crate is out of either check's list. One job runs `bin/check-supply-chain`, which reads the crate list from the tree |
| `fuzz` | `bin/fuzz-targets`: a short regression run of every target the harness declares — a target that did not run, a crash, panic, or abort fails the build; this is a gate, not a campaign |
| `layering` | `openehr` and `openehr-store` depend inward only, including dev-dependencies. The crate list is **derived** from the tree, not written here: it used to name nine of seventeen and could not see a cycle through the eight it skipped (**W-13**) |
| `claims` | that no engine crate claims Schema or above without a `schema` job backing it (the check list emptied 2026-09-06, once oracle and then mssql each got one), that the library matrix covers every requirement exactly once, that the conformance matrix does not contradict itself, that the audit summary counts itself correctly, that every `spec/databases/` requirement is mentioned in the matrix at least once (`db:D-11`, closed 2026-09-10), that `openehr/spec/corpus-index.md` (a reverse index from a requirement or finding id to where a corpus run cites it) is current, and that **all twenty-two** crates declare the same seven licences (**W-14**) |
| `trademarks` | `scripts/check-trademarks.py`: every root document and every published crate's rustdoc that uses the openEHR mark in prose carries the notice of professionalization rule 5 verbatim, non-affiliation sentence included |
| `coverage` | Production-source line and function coverage of every crate but the fuzz harnesses, each in its own workspace under nightly `cargo llvm-cov` (`W0.41`); `openehr-postgresql` is measured against live servers that its `verify-store.sh` provisions. A crate in `coverage-floor.tsv` may not fall below its floor and must lower it when it improves (`W0.41a`, a ratchet toward 100%); a crate not listed owes 100%. Only the crate's own `src/` counts. `check-docs.py` compares the job's list with the tree. No crate has a floor (`W-23`) |
| `format` | `cargo fmt --check` in **all twenty-two** workspaces, fuzz crates included, against a crate list derived from the tree. The `test` job installed rustfmt and never ran it, so two fuzz targets drifted until an external review found them (2026-11-25) |
| `mutants` | `cargo-mutants --in-diff` over the lines a **push or a pull request** changed, per crate touched. `openehr-postgresql` is mutated against live servers, its ignored tests included, one at a time. It was pull-request-only until 2026-08-21, so nine commits made straight to `main` bypassed it entirely while it reported `skipped` (**W-18**). A push is mutated against `event.before..HEAD` only, so a survivor in code an earlier push carried is never re-checked here; run it locally by function name before pushing — see [`agents/auditing.md`](agents/auditing.md). `openehr-sqlite` runs with `--in-place` rather than the isolated copy every other crate uses — its five sibling dev-dependencies (`W-01`'s own comparison) do not resolve inside that copy, which failed the build rather than the mutants for as long as no push happened to touch this crate's own mutable `src/` lines directly (**W-20**) |

Two rules it follows, both from the specification rather than habit: the schema
jobs **fail rather than skip** without a container runtime (`db:C0.13`), and they
invoke the same script you run locally rather than a parallel implementation in
YAML — two ways of doing one check drift, and the one that drifts is always the
one nobody runs.

It first ran green on 2026-08-01, [run 30713623082](https://github.com/openehr-rust/openehr-rust/actions/runs/30713623082), across all nineteen jobs — which
is what closed **W-02**, rather than the commit that added the file. The `msrv`
and `bench` jobs and two more fuzz targets were added on 2026-08-20 and have
**not** yet run on `main`; every step of the `msrv` job was run locally,
including against deliberately broken inputs, which is evidence and is not the
same evidence (`W0.11`).
SQLite and PostgreSQL now both run the shared store suite in CI. The
[conformance matrix](spec/databases/conformance-matrix.md) records the runs.

### Fuzzing

Eight fuzz crates, 23 targets. They need nightly and `cargo-fuzz`. CI runs
`bin/fuzz-targets <crate>`: every target of one crate, 60 seconds each, two at
once (four at once would test 40% less). To run one target, start from the crate it fuzzes, with `--fuzz-dir`:

```sh
cargo install cargo-fuzz
cd openehr-postgresql
cargo +nightly fuzz run --fuzz-dir ../openehr-postgresql-fuzz quote -- -max_total_time=60
```

| Crate | Targets | What is untrusted about the input |
| --- | --- | --- |
| `openehr-<engine>-fuzz` × 6 | `quote`, `col_sql` (and `aql_execute` for SQLite) | An archetype id reaches a `WHERE` clause from caller input, so an identifier escaping its own quoting is SQL injection (`P6.12`). |
| `openehr-fuzz` | `iso8601`, `object_id`, `aql`, `path`, `canonical_json`, `uri`, `data_value`, `adl` | These are the parsers that read documents from outside the process. |
| `openehr-store-fuzz` | `project`, `integrity` | Not parsers: a composition that passed no constructor becoming rows, and rows read back out of a database somebody may have edited. |

The **properties live in `openehr_store::conformance`** wherever more than one
crate drives them (`W0.38`, `W0.26`); a dialect fuzz target is a thin call. Six
copies of one assertion is the arrangement that produced W-01.

Seed corpora are committed and inputs the fuzzer discovers are not — and the
**corpora themselves are checked**, by `openehr/tests/fuzz_seeds.rs`, because a
seed that quietly stopped deserializing is an unseeded target wearing a corpus
and no fuzz run's output would say so (**W-15**).

CI runs every target on pushes to main and on pull requests, because a committed fuzz target nobody
executes is a claim rather than a check (`T11.9`). One of them has a result:
`uri` was written against the code as it stood and found `lib:A-36` — a panic
reachable from any JSON document — from an empty corpus.

None of these crates is published (`publish = false`).

### Benchmarks

`openehr/benches/rm.rs`, `openehr-store/benches/store.rs`,
`openehr-sqlite/benches/store.rs`, and `openehr-axa/benches/http.rs` — the
last two added 2026-09-07, once a real connection (`openehr-sqlite`) and a
real router (`openehr-axa`) existed to benchmark honestly; see
`BENCHMARKS.md` for why `openehr-store` itself only measures projection and
verification, not a commit or a read.

```sh
cd openehr && cargo bench              # measure
cd openehr && cargo bench -- --test    # one iteration each; what CI runs
```

**A number from these is not a conformance claim** (`W0.34`) and **nothing is
gated on wall-clock** (`W0.35`). No requirement in this repository is stated in
seconds. What CI asserts is the only thing it honestly can — that the benchmarks
still compile and still run (`W0.36`), which is the part that rots.

## Adding an engine crate

Read [`agents/adding-an-engine.md`](agents/adding-an-engine.md) first. The short
version:

1. A dialect owns **four** things: type spellings, identifier quoting,
   placeholder style, append-only enforcement. Nothing else.
2. Implement `Dialect` from scratch. Do not copy a sibling crate.
3. Add the dialect to the SQLite comparison in `tests/dialects.rs`
   and to that crate's dev-dependencies. The test derives the engine set
   from the DDL examples.
4. Add a branch to `verify-schema.sh` and run it. Until you have, the crate is at
   **Dialect** and its documentation must say so.
5. Write the dialect annex (`X15.6`) — `spec/14-<engine>-dialect.md`, covering
   the nine subjects it names. All six existing crates have one; do not be the
   exception.

## Documentation rules

- State the crate's conformance level in the **first screenful** of its README
  and its crate docs (`db:C0.9`). The level has **one owner**,
  [`spec/databases/conformance-matrix.md`](spec/databases/conformance-matrix.md)
  (`W0.40`); change it there first, and `scripts/check-docs.py` will name every
  restatement that has not caught up.
- Never describe a capability at a level above the crate's (`db:C0.11`).
- When you fix something that was wrong in public, say what was wrong. The
  `openehr-mariadb` README documents its own history because a corrected claim is
  only meaningful against the claim it corrects.
- Rustdoc examples are compiled and run. A `no_run` or `ignore` example is a
  claim nothing checks.
- **A count is a claim** (`W0.39`). How many crates, how many are published, how
  many fuzz targets, which version is live, which CI jobs exist — all of it is
  derived from the tree by `scripts/check-docs.py` and checked against the prose.
  Two findings here were nothing but stale counts (**W-10**, **W-11**).
- **Do not paste a passage into a second document unmarked** (`W0.38`). If it
  genuinely belongs in both, mark one `<!-- shared: NAME (owner) -->` and the
  rest `(copy)`, and they are compared byte for byte. The conformance ladder was
  copied four times unmarked, and two of the four had drifted (**W-16**).

## Publishing

All eight publishable crates are live on crates.io at **0.20.1**, published
2026-12-27 — the per-crate table is in
[`agents/publishing.md`](agents/publishing.md), which is the one file to trust
on this and the one to update first.

Each of the last three bumped the minor rather than the patch, for one reason:
cargo treats `0.x.y` as compatible within `0.x`, so a patch reaches a dependent
on `cargo update` unasked. 0.4.0 removed `PartialOrd` from every `DV_ORDERED`
(`lib:A-35`) and moved the MSRV to N−3; 0.5.0 changed what a rendered AQL query
looks like (`lib:Q12.9e`); 0.6.0 changed what a canonical `DV_QUANTITY` looks
like, because its magnitude now keeps the digits it was written with
(`lib:D3.18d`). None of the three breaks a signature and all three change bytes
somebody may be comparing.

There is no schema migration and there will not be one before 1.0
(`db:O10.14`). A deployment on a published 0.2.0 schema exports, recreates, and
reloads; 0.3.0 → 0.4.0 changed no DDL, so that step is not repeated.
Read [`agents/publishing.md`](agents/publishing.md) before publishing again.

A published version is **immutable**. `openehr` 0.1.0 is already live carrying a
`repository` field pointing at an unrelated project; that cannot be fixed, only
superseded. Treat every conformance claim in a crate's docs as permanent the
moment you publish, and do not publish a crate with an open finding against its
claims (`W0.21`).

## Where things are

```
spec/                     repository specification + audit register
  index.md                crate map, id namespaces, ladder, publishing
  audit.md                repository-wide findings (W-xx)
  databases/              persistence specification (db:)
AGENTS.md                 this file
agents/                   topic guides
scripts/check-docs.py     counts, versions, levels, shared blocks
openehr/                  the Reference Model library
  spec/                   library specification (lib:) + audit + matrix
  src/{rm,base,security}/ the model, identifiers, change-control security
  examples/               six runnable tutorials (the Reference Model)
  benches/rm.rs           criterion; not a conformance claim (W0.34)
  tests/fuzz_seeds.rs     the committed seed corpora still parse (W0.30)
openehr-store/            engine-agnostic persistence
  src/{schema,dialect,record,store,conformance}.rs
  benches/store.rs        projection and chain verification
  spec/conformance.md     marked copy of the ladder; db:C0.8 owns it
  scripts/verify-schema.sh
openehr-<engine>/         one Dialect each; sqlite and postgresql also have stores
  spec/14-<engine>-dialect.md  that dialect's annex and its M14.x departures
openehr-sqlite/examples/01_store_a_record.rs
                          the embedded persistence tutorial
openehr-fuzz/             fuzz harness for the RM parsers; publish = false
openehr-store-fuzz/       projection and integrity; publish = false
openehr-<engine>-fuzz/    fuzz harness per dialect; publish = false
.github/workflows/ci.yml  test, examples, schema, fuzz, claims
```

## Things that will surprise you

- **`openehr` is a workspace of one.** It shares no code with the persistence
  crates and deliberately does not depend on them.
- **`Cargo.lock` is committed in every crate**, unusually for libraries. It is
  what makes "the tests passed" and "the audit ran against these versions" mean
  the same thing twice.
- **`ColTy` is deliberately not `#[non_exhaustive]`.** Adding a variant *should*
  break all six dialects at compile time, so each decides its own spelling. A `_`
  arm is how one engine silently acquires another's types.
- **Two `spec/` trees allocate the same identifiers.** `lib:S1.4` and `db:S1.4`
  are different requirements. Qualify citations (`W0.5`).
- **`spec/databases/` was rewritten on 2026-08-01** from an imported FHIR
  specification. Withdrawn requirements keep their numbers in a table at the foot
  of each section, so a citation to `M3.4` resolves to "withdrawn: shredding"
  rather than to nothing, and new requirements start after the highest previously
  used ordinal (§3 begins at `M3.19`). Do not renumber (`db:C0.5`).
