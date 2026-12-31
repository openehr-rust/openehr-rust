# openehr-postgresql

openEHR® persistence for **PostgreSQL 18** — the schema dialect and a real
`Store`.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

## Conformance level: Verified

The store requires verified TLS. `PostgresqlStore::connect` uses the platform
trust store; `connect_with_ca` replaces it with an explicitly supplied PEM CA
for a private deployment. Both verify the configured server name and refuse
plaintext fallback. See [finding D-15](../spec/databases/audit.md#d-15--postgresql-connected-without-tls--high-fixed).

### Key exchange

The client offers the hybrid group `X25519MLKEM768` first, using the
`aws-lc-rs` provider, and keeps classical groups for older servers
(`db:O10.22`; building it needs a C compiler, and see below). **The server
decides whether it is used.** PostgreSQL 18 does not offer it by default. With OpenSSL 3.5 or
later on the server, set:

```
ssl_groups = 'X25519MLKEM768:X25519:prime256v1'
```

Test every other client of that server before and after. This crate does not
report which group a connection negotiated (`db:D-36`), and the server's
certificate is still classical: this is not a "quantum-safe" claim. New in
0.13.0; the published 0.12.0 does not offer the hybrid.

`PostgresqlStore` implements `openehr_store::Store` and passes the shared
conformance suite — `conformance::run`, `run_ehr_status`,
`run_is_modifiable_gate` — against a real PostgreSQL 18 server, plus every
`openehr-sqlite`-only test this crate had an equivalent for: concurrency,
the tamper-evident chain, the checkpoint, schema-version refusal. Re-checked
in CI on pushes to `main` and pull requests (the `schema` job's `postgresql` leg), green
run
[34710118312](https://github.com/openehr-rust/openehr-rust/actions/runs/34710118312),
2026-09-12.

```sh
sh scripts/verify-store.sh
```

The script builds the shared [PostgreSQL 18 image](../containers/postgresql-18/README.md)
from Fedora 43 packages. Earlier instructions still named the retired
Alpine image. It provisions disposable servers for hybrid-only TLS,
default-group TLS and plaintext, publishes runtime-assigned loopback ports
and removes the containers on exit.

See
[`spec/databases/conformance-matrix.md`](../spec/databases/conformance-matrix.md),
the one file that owns this claim.

See [`openehr-store/spec/conformance.md`](../openehr-store/spec/conformance.md)
for what each level means and why they are stated this bluntly.

```rust
use openehr_postgresql::PostgresqlDialect;
use openehr_store::ddl_script;

println!("{}", ddl_script(&PostgresqlDialect));
```


### What building needs

`aws-lc-sys` compiles native code, so a C compiler and linker are needed.
Checked on 2026-12-07 (`aws-lc-sys` 0.47.0), CMake and NASM were not:

| Target | Where | Without |
| --- | --- | --- |
| `aarch64-unknown-linux-gnu`, `-musl` | `rust:1.99-slim`, `rust:1.99-alpine` | CMake, NASM, `make`, `g++` (Alpine: Perl too) |
| `aarch64-apple-darwin` | a Mac with Apple clang | CMake, NASM |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | GitHub runners | CMake and NASM off the `PATH` |

`x86_64` Linux and macOS also build, on runners that have CMake installed. This
was a one-off check: CI builds `x86_64` Linux only.

## Install

```toml
[dependencies]
openehr-postgresql = \"0.21\"
openehr-store = \"0.21\"
```

Requires Rust 1.99+ (edition 2024).

## What this crate owns

Two things: the dialect — type spellings, identifier quoting, placeholder
style, and how the engine enforces append-only — and `PostgresqlStore`, the
driver glue that runs the shared logic against a real connection. Everything
in between — which tables exist, which columns, which indexes, the
projection from openEHR objects onto rows, the commit rules, the conformance
suite — lives in [`openehr-store`](../openehr-store) and is shared by all six
engines; this crate does not reimplement any of it.

That boundary is deliberate. The sibling FHIR monorepo in this repository gave
each of six ports a full copy of the DDL generator, and one of the copies spent
the fork's whole life emitting another engine's types (**F-08**). A dialect that
owns only spellings cannot do that, and
`openehr-sqlite/tests/dialects.rs` compares all six to make sure.

## PostgreSQL-specific choices

| Decision | Why |
| --- | --- |
| `text`, not `varchar(n)` | PostgreSQL stores both identically; the length would only add a check that rejects a long-but-legal `ARCHETYPE_ID`. |
| `text`, **not** `jsonb`, for canonical JSON | `jsonb` reorders keys and rewrites numbers — measured on PostgreSQL 18, not assumed. The chain's content digest is SHA-256 over the exact bytes committed (`M3.16`), so those bytes must be reproducible from storage; `jsonb` produces an equivalent document, not the same one (`M3.43`, `D-08`). |
| `timestamptz` for derived instants | The authoritative instant is stored as `text` alongside it — see below. `PostgresqlStore` converts through `time::OffsetDateTime` on both sides, since `postgres-types` has no `ToSql`/`FromSql` between a raw integer and `timestamptz`. |
| An append-only trigger | The guarantee lives in the database, not in application code, where it would end the first time somebody opened `psql`. |
| `postgres`, blocking, with Rustls | A synchronous driver matches `Store`'s own synchronous trait — no async runtime for a caller to bring. The driver does run a private tokio runtime of its own, so tokio is in the dependency tree; that departure from `db:S1.7` is declared as `M14.2` in the dialect annex. TLS is mandatory, the certificate chain and configured server name are verified, and failed negotiation does not fall back to plaintext. |

## Every instant is stored twice, and that is the point

openEHR times are ISO 8601 **strings** with deliberate partial precision:
`2024-05` is a date known to the month, and it is not `2024-05-01`. A native
timestamp column silently completes it — fabricating a clinical fact — and
normalises the lexical form, breaking round-trip fidelity.

So each time occupies `…_text` (authoritative, exact) and `…_utc` (derived,
nullable, for ordering). The derived column is `NULL` whenever the instant is
not established, which is the same answer the library gives, so SQL and Rust
cannot disagree about one record.

## Testing

```sh
cargo test              # golden DDL tests: no server needed
sh scripts/verify-store.sh   # the Store, against a real, disposable server
```

The live script requires Podman and the
`openssl` command used to generate its short-lived test CA and certificate.
The golden tests assert the SQL this crate's dialect emits, including that it
is *not* another engine's SQL. The `Store` tests are `#[ignore]`d — they need
`OPENEHR_POSTGRESQL_URL` pointing at a real server and
`OPENEHR_POSTGRESQL_CA` naming its PEM CA, which `verify-store.sh` provisions,
uses, and tears down. The script also proves that a wrong server name, an
untrusted issuer, and a plaintext-only server are refused.

### Restore drill

From this crate, run the drill on its own with timings.

```sh
sh scripts/verify-store.sh cargo test --locked --test main restore_drill:: -- --ignored --test-threads=1 --nocapture
```

The test compares a logical dump with PostgreSQL's
[point-in-time recovery](https://www.postgresql.org/docs/18/continuous-archiving.html)
(`db:O10.6`, `db:O10.19`). It takes a physical backup after the first
version, marks the recovery point after the third, then commits a fourth
and drops the source database. A separate cluster replays the archived
write-ahead log (WAL) to the marker. Both restores must reproduce the
first three versions, the as-of read and every chain checkpoint recorded
outside the database. PostgreSQL must refuse a write in each read-only
verification session.

Set `OPENEHR_RESTORE_COMPOSITIONS=1000` before the command for a larger
synthetic run. Half the additional compositions are committed before
the base backup and the rest after it. The default is two. Both clusters
and the WAL archive share one disposable container. This exercises the
restore procedure without measuring off-host transfer or a production
recovery objective.

## What is not here

| Not here | Why |
| --- | --- |
| Archetype or template validation | A commit checks the Reference Model only. `openehr_store::Templates` checks a composition against its OPT 1.4 template, and the caller has to ask it before committing (`db:H5.26`). |
| General AQL execution | `openehr-store` runs a bounded subset against this store and refuses the rest by name (`db:P6.20`). |
| A keyed-chain test | A gap in `openehr_store::conformance`'s own shared fixtures, not in this crate — `db:D-14`. The former two-system-race gap is closed (`db:D-17`). |

## Fuzzing

Identifier quoting is fuzzed by
[`openehr-postgresql-fuzz`](../openehr-postgresql-fuzz), because an identifier that
escapes its own delimiter is SQL injection and archetype ids reach a `WHERE`
clause from caller input. Run in CI on every push.

## Specification

This crate implements the shared persistence specification; it defines nothing
of its own beyond its dialect.

- [`spec/databases/`](../spec/databases/index.md) — the storage model, the
  dialect boundary, the conformance ladder
- [`spec/databases/conformance-matrix.md`](../spec/databases/conformance-matrix.md)
  — what is verified for **this** engine today
- [`spec/audit.md`](../spec/audit.md) — known gaps

## Licence


Any of these, at your option — MIT, Apache-2.0, BSD-3-Clause, GPL-2.0-only, GPL-3.0-only, OGL-UK-3.0, or
CC-BY-SA-4.0. See [`LICENSE.md`](LICENSE.md).
