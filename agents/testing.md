# Testing

Not normative. [`spec/index.md`](../spec/index.md) and the two domain
specifications are.

## The one rule

**A test that cannot fail proves nothing** (`lib:C0.10`). Before you call a test
evidence, break the behaviour it checks and watch it go red. Break it in a way
that changes the value: upper-casing an identifier made of digits changes
nothing, and the test passes for the wrong reason.

## Running

There is no root workspace. From a crate directory:

```sh
cargo test
RUSTFLAGS="-D warnings" cargo clippy --all-targets
```

From the repository root, `bin/check-crates` does both, and the format check,
for every non-fuzz crate.

Live-server tests are `#[ignore]`d, so a plain `cargo test` does not run them.
With Podman and `openssl`:

```sh
# openehr-postgresql, against servers the script starts and removes
sh openehr-postgresql/scripts/verify-store.sh

# SQLite against PostgreSQL (db:X15.10, db:X15.11)
sh openehr-postgresql/scripts/verify-store.sh \
  cargo test --manifest-path openehr-sqlite/Cargo.toml --test main cross_engine -- --ignored

# a dialect's DDL against its engine
sh openehr-store/scripts/verify-schema.sh postgresql
```

SQL that SQLite accepts can still be refused by PostgreSQL, which is stricter
about column types. Compiling a live test is not running it.

## Where a test goes

| The behaviour | The test |
| --- | --- |
| every store must have it | a function in `openehr_store::conformance`, called from each store's own test |
| one engine spells it its own way (DDL, triggers, corruption) | that engine crate |
| a private function | a `#[cfg(test)]` module in the same file |
| an HTTP behaviour | `openehr-axa/tests/http.rs` |
| a dialect property | `openehr_store::conformance::check_dialect`, never six copies |

`openehr`, `openehr-sqlite`, `openehr-postgresql` and `openehr-axa` build one
integration-test binary. A new file in `tests/` needs a `mod` line in
`tests/main.rs`, or it does not run at all.

Name a test for the claim it makes, and cite the requirement id in its doc
comment. Use synthetic data only.

## Assert more than the case that prompted the test

- A predicate needs both answers asserted.
- An optional accessor needs a present case; a constant `None` passes every
  absent one.
- Give each numeric component a distinct, non-zero value.
- A new navigable attribute in `path.rs` needs a row in its
  `every_navigable_attribute_of_a_*_node_reaches_its_value` test, because a
  missing arm resolves to nothing rather than failing. A new accessor on a
  navigable class needs an arm or a reasoned entry in
  `tests/navigation_reach.rs`, which fails the build otherwise (`lib:Q12.7k`).

## Mutation testing

CI mutates only the lines a push or pull request changed. How to run it locally,
and how to read a survivor or a timeout, is in
[`auditing.md`](auditing.md#mutation-testing). `openehr-sqlite` needs
`--in-place`.

## Fuzzing

Needs nightly and `cargo-fuzz`. Run from the crate being fuzzed:

```sh
cd openehr
cargo +nightly fuzz run --fuzz-dir ../openehr-fuzz canonical_json -- -max_total_time=60
```

- Assert a property, not only "does not panic": a round trip, a fixed point,
  two entry points that agree.
- Properties shared between targets live in `openehr_store::conformance`; a
  target is a thin call.
- Commit seeds as `corpus/<target>/seed-*`. Structured seeds should include one
  input that is accepted and one that is refused (`openehr/tests/fuzz_seeds.rs`).
- A new target also goes in the `fuzz` job's matrix in
  `.github/workflows/ci.yml`; a target nothing runs is only a claim.

## Before opening a pull request

The commands are in [`../CONTRIBUTING.md`](../CONTRIBUTING.md). If a file listed
in `coverage-exclusions.tsv` changed, run `bin/test-coverage`: exclusions are
pinned by line number and hash.
