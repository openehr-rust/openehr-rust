---
name: openehr-rust-maintainer-skill
description: Maintain the openehr-rust repository - twenty-two crates, each its own Cargo workspace (openehr Reference Model, openehr-store, six SQL dialect crates, openehr-axa HTTP service, openehr-assets, four focused crates, eight fuzz harnesses). Covers the five rules, spec-first workflow, build/test/clippy/coverage/mutation/schema-verification commands, the conformance ladder, CI jobs, publishing rules and known traps. Use when changing code, specs or docs here, or before claiming something works or is publishable. For openEHR concepts or using the crates, use openehr-skill instead.
---

# openehr-rust-maintainer-skill - how to work in this repository

Condensed, portable form of `AGENTS.md` and `CLAUDE.md` (authoritative; read them and `agents/index.md` first when available). Not normative: specs decide what must be true (`spec/index.md`, `spec/databases/index.md`, `openehr/spec/index.md`). Specification-driven: read `spec/` before work; where files disagree the spec wins.

## Layout

Twenty-two crates, **each its own Cargo workspace; there is no root workspace** - run `cargo` from inside a crate directory. Published to crates.io (8): `openehr`, `openehr-store`, `openehr-sqlite`, `openehr-postgresql`, `openehr-mysql`, `openehr-mariadb`, `openehr-mssql`, `openehr-oracle`. `publish = false` (14): `openehr-axa`, `openehr-assets`, the four focused crates (`openehr-aql`, `openehr-json`, `openehr-archetype`, `openehr-server`), and eight fuzz harnesses (`openehr-fuzz`, `openehr-<engine>-fuzz`, `openehr-store-fuzz`). Local manifests and crates.io are at 0.18.0; integration tests are one binary per crate (`cargo test --test main <module>::`); check `agents/publishing.md` for what is actually published, since it is the only file that tracks current version state.

Conformance ladder (`spec/index.md`, `W0.x`): Dialect < Schema < Store < Verified. Today: sqlite and postgresql Verified; mysql, mariadb, mssql, oracle Schema; `openehr-axa` states evidence, not a level (`W0.32`). Never describe a crate above its level.

Other top-level: `agents/` (adding-an-engine, auditing, conformance, openehr-concepts, publishing), `spec/` (plus `spec/audit.md`, `spec/databases/`), `scripts/` (`check-docs.py`, `check-coverage.py`, `check-trademarks.py`, `check-databases-matrix-coverage.py`, `generate-corpus-index.py`, `generate-llms-files.py`), `bin/` (`check-crates`, `check-locks`, `test-benchmarks`, `test-coverage`, `make-ci-minimum-supported-rust-version`), `Makefile`, `coverage-floor.tsv`, `deny.toml`, `compose.yaml`, `Containerfile`, `plan.md`, `tasks.md`, `GOVERNANCE.md`, `MAINTAINERS.md`, `openehr-rust.github.io/`.

## The five rules

1. Never claim more than is verified (`W0.3`); read the last CI run (`gh run list`).
2. A gap not written down reads as a pass (`W0.4`): record it in the audit register (`spec/audit.md`, `openehr/spec/audit.md`, `spec/databases/audit.md`).
3. A guard is only as wide as its input list; derive lists from the tree.
4. Never create a crate by copying a sibling (that is how mariadb became mysql under another name).
5. Specification first (`W0.19`). Requirement ids are permanent; never renumber (withdrawn ones keep numbers). Two trees overlap: qualify `lib:S1.4` vs `db:S1.4`.

## Commands

```sh
cd openehr && cargo test
cd openehr && RUSTFLAGS="-D warnings" cargo clippy --all-targets   # CI's flag
cargo fmt --check                          # CI checks all twenty-two workspaces
bin/check-crates                           # every buildable crate (ten), names failures
(cd openehr-assets && cargo run -- check)  # committed DDL/schema assets fresh? (`-- write` regenerates)
python3 scripts/check-docs.py [--fix]      # counts, versions, levels, shared blocks, id form and qualification, closed findings called open, driver and route tables
python3 scripts/check-trademarks.py
(cd openehr && cargo bench -- --test)      # one-iteration benches (also openehr-store)
sh openehr-store/scripts/verify-schema.sh postgresql|mysql|mariadb|mssql|oracle   # needs podman
cargo mutants --in-diff <diff> / --re '<fn>'   # CI re-checks only the pushed range; run locally by function
cargo nextest run --no-fail-fast && cargo test --doc   # optional faster loop
```

Lints: `unsafe_code` forbid (manifest `[lints.rust]` AND `#![forbid(unsafe_code)]` at every crate root and fuzz target), `missing_docs`/`missing_errors_doc`/`missing_panics_doc` deny, clippy pedantic, zero warnings. MSRV is N-2 (1.99 now; the `msrv` job re-derives it, expect it red after each Rust release: fix the number, do not pin the toolchain). Use podman, never Docker Desktop. The corpus of ADL archetypes is never vendored (`OPENEHR_ADL_CORPUS`; results in `openehr/spec/corpus.md`).

## CI (`.github/workflows/ci.yml`)

Jobs: test, msrv, examples, bench, schema (real engines in containers; fail rather than skip), assets, supply-chain (`cargo deny` + `cargo audit`, one root `deny.toml`), fuzz (short regression), layering (openehr/openehr-store depend inward only), claims (no unbacked conformance claims; matrices complete; all crates declare same seven licences), trademarks, coverage (llvm-cov; `coverage-floor.tsv` is a ratchet, an unlisted crate owes 100%), format, mutants (`--in-diff`).

## Publishing

A published version is immutable and a conformance claim becomes permanent on publish (`W0.21`): never publish with an open finding against its claims. Read [`../agents/publishing.md`](../agents/publishing.md) (the only file that tracks the current version) and `spec/trusted-publishing` first; publish order is in that file. Breaking changes within 0.x are a minor bump. Keep `CHANGELOG.md` current; bump `README.md` install snippets (check-docs enforces). See also the repo-wide authority notes in `GOVERNANCE.md` / `AI_STATEMENT.md`.

## Traps

- `ColTy` is deliberately not `#[non_exhaustive]`; never add a `_` arm.
- Constructors validate, `Deserialize` does not: run `validate()` on JSON input.
- A path resolving to nothing is an empty match, not an error.
- Unstated `occurrences` is `None` (`lib:A-71`); use `CObject::effective_occurrences(owner)`.
- A duplicated passage must be marked `<!-- shared: name (copy) -->` so `check-docs.py` compares it byte for byte.
- Eight fuzz crates once had no `[lints]` table; keep all twenty-two uniform.
- Other sessions leave uncommitted work and feature branches here; branch before editing, never stash or reset blindly.
- `spec/databases/` was rewritten 2026-08-01: withdrawn requirements keep their numbers, marked, at the foot of each section, so a citation still resolves. Do not renumber.
- A path that resolves to nothing is silently indistinguishable from "no data here" unless you test that the attribute exists. A new accessor on a navigable RM class needs an arm in `Node::children` or a reasoned entry in `openehr/tests/navigation_reach.rs`, which fails otherwise (`lib:Q12.7k`). Paths follow openEHR's spelling: a code is at `…/defining_code/code_string`, a time at `…/value`.
- Read the last CI run before believing a claim about CI (`gh run list`); a red job on the default branch has been missed here before.
- The mutation job re-checks only the lines a push carried (`event.before..HEAD`): a survivor in earlier code is never seen again. Run `cargo mutants --in-diff` over the exact range and `--re '<function>'` over any function you touched; a `TIMEOUT` is a hang and counts as a survivor.
- Anything arriving as JSON must go through `validate()`: a derived `Deserialize` writes fields straight in, so no accessor may rely on a constructor's guarantee.
- A new RM accessor returning a checkable value must be read by `validation.rs`, or `openehr/tests/validation_reach.rs` fails (`lib:A-132`). Reference types are checked by their reader instead (`lib:I2.21a`).
- `W0.x` ids (`W0.3`, `W0.4`, ...) are the repository-wide rules in `spec/index.md`.

## Where to go deeper

- [`../CLAUDE.md`](../CLAUDE.md) - the short version, plus this repository's own trip-ups in full.
- [`../AGENTS.md`](../AGENTS.md) - the full operational guide.
- [`../agents/index.md`](../agents/index.md) - topic guides: adding an engine, conformance levels, publishing, openEHR concepts for a FHIR-background reader, and auditing.
- [`../spec/index.md`](../spec/index.md), [`../openehr/spec/index.md`](../openehr/spec/index.md), [`../spec/databases/index.md`](../spec/databases/index.md) - the specifications, which decide what must be true.
- [`../spec/audit.md`](../spec/audit.md), [`../openehr/spec/audit.md`](../openehr/spec/audit.md), [`../spec/databases/audit.md`](../spec/databases/audit.md) - what is known to be wrong right now.
