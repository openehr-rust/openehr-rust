# Install

## Requirements

- **Requires Rust 1.99+ (edition 2024).** The minimum supported version is a
  formula, not a number — N−2, where N is current stable — and it moves on the
  Rust release schedule rather than on this project's
  ([`spec/rust-msrv-n-minus-2/index.md`](spec/rust-msrv-n-minus-2/index.md)).
- **Nothing else** for the library, `openehr`.
- **A C compiler** for `openehr-sqlite` and `openehr-postgresql`.
  `openehr-sqlite` bundles its own SQLite through `rusqlite`'s `bundled`
  feature rather than linking whatever the host ships, because the emitted DDL
  and the JSON1 functions the store uses are version-dependent; that SQLite is
  compiled from C source at build time. `openehr-postgresql`'s TLS uses
  aws-lc-rs, which is built the same way.
- **A database server** only if you want a dialect other than SQLite, and
  **podman** only if you want to re-run the schema verification
  yourself.

## Install command-line tools

Prebuilt binaries for `openehr-aql`, `openehr-archetype`, `openehr-json`, and
`openehr-server` are packaged for [Homebrew](spec/homebrew/index.md) and
[winget](spec/winget/index.md) (`W0.44`):

- **macOS and Linux (Homebrew)**:
  ```sh
  brew install openehr-rust/tap/openehr
  ```
- **Windows (winget)** — *not yet published in `microsoft/winget-pkgs`*:
  ```sh
  winget install --id openehr-rust.openehr
  ```

## Add it to a project

```sh
cargo add openehr
cargo add openehr-store openehr-sqlite   # if you want persistence
```

or, in `Cargo.toml`:

```toml
[dependencies]
openehr = \"0.21\"

# and, if you want persistence:
openehr-store = \"0.21\"
openehr-sqlite = \"0.21\"
```

The eight published crates are versioned in lockstep and released together, so
take the same minor version of each. **There are no Cargo features to choose**;
nothing here is behind a flag.

| Add this | To get |
| --- | --- |
| `openehr` | Reference Model types, validation, openEHR paths, AQL parsing, change-control security |
| `openehr-store` | the storage model, projection onto rows, commit rules, the `Store` and `Dialect` traits, and the conformance suite |
| `openehr-sqlite` | a complete embedded store, and the SQLite dialect |
| `openehr-postgresql` | a PostgreSQL store and dialect. Its connector requires verified TLS, using platform roots or an explicit private CA. |
| `openehr-mysql`, `openehr-mariadb`, `openehr-mssql`, `openehr-oracle` | that engine's DDL. **A dialect is not a store** — it emits schema; you write the driver code |

Which of those has been verified how far is one table in one place:
[`spec/databases/conformance-matrix.md`](spec/databases/conformance-matrix.md).
Read it before choosing an engine; the levels are the point.

## Use it: an embedded store in ten lines

```rust
use openehr_sqlite::SqliteStore;
use openehr_store::Store;

let mut store = SqliteStore::in_memory()?;   // or `SqliteStore::open(path)?`
store.install()?;                            // idempotent: six tables and seven indexes
```

Then commit a contribution, read a version back, query it, and verify the stored
digests. The runnable version of that whole loop is one file:

```sh
(cd openehr-sqlite && cargo run --example 01_store_a_record)
```

For the library itself, six numbered tutorials run in order and each prints
what it did:

```sh
cd openehr
cargo run --example 01_build_composition     # build and validate a composition
cargo run --example 02_validate_incoming     # validate what arrived as JSON
cargo run --example 03_paths_and_aql         # address it, query it
cargo run --example 04_versioning_and_audit  # contributions, versions, audit trail
cargo run --example 05_access_and_redaction  # disclosure and redaction
cargo run --example 06_check_against_an_archetype  # conformance to a clinical model
```

**Validate anything that arrives as JSON.** A constructor checks the Reference
Model's invariants; a derived `Deserialize` does not, and writes fields straight
in (`lib:A-23`). `validate()` is what reports the bad ones.

## Get the DDL for another engine

Each engine crate prints its schema, so you can read it without running anything
against a database:

```sh
cargo run -q --manifest-path openehr-postgresql/Cargo.toml --example ddl
cargo run -q --manifest-path openehr-oracle/Cargo.toml --example ddl
```

From code, `openehr_store::ddl_script(&openehr_postgresql::PostgresqlDialect)`
returns the same text.

## Build from source

**There is no root workspace.** Each of the twenty-two crates is its own Cargo
workspace, so run cargo from inside a crate directory:

```sh
git clone https://github.com/openehr-rust/openehr-rust.git
cd openehr-rust/openehr
cargo test
```

To check the whole tree the way CI does. `bin/check-crates` sets
`RUSTFLAGS="-D warnings"` itself, as CI does; without it a lint that only fires
under `-D warnings` passes locally and fails in CI. `check-docs.py` needs
Python 3.11 or later (`tomllib`):

```sh
bin/check-crates   # exits nonzero, naming the crates, if any fails

python3 scripts/check-docs.py     # the documentation's counts, versions, levels
```

`Cargo.lock` is committed in every crate, unusually for libraries, so a build
from a given commit resolves the dependency versions that commit was tested
with. Leave it in place.

## Verify a dialect against a real engine yourself

This is the step that separates a claim from a check, and you can run it:

```sh
sh openehr-store/scripts/verify-schema.sh postgresql   # or mysql, mariadb, mssql, oracle
```

It starts the engine in a container, executes the DDL twice, confirms the
append-only tables refuse `UPDATE` and `DELETE` with a row present, and
round-trips canonical JSON bytes through the server unchanged.

## Run the HTTP service

`openehr-axa` is the one crate here that is a service rather than a library
(`AGENTS.md`). A `podman compose up` is the whole quickstart — the only input
it needs is a PASETO public key to verify bearer tokens against, and there is
no default for that (`compose.yaml`'s own comment explains why: this
service verifies tokens against a key it is given and holds no secret of its
own). Generate a throwaway one:

```sh
cd openehr-axa && cargo run --example generate_test_token
```

That prints an `OPENEHR_PASETO_PUBLIC_KEYS=k4.public…` line and an
`Authorization: Bearer …` line. The token carries an `openehr_grants` claim
for every record, read and write. The service refuses any clinical request a
token's grants do not cover (`db:PR12.18`), and a real issuer grants per
record. The Compose stack also audits reads to
`/home/openehr/data/access.jsonl` on its data volume. Set
`OPENEHR_ACCESS_LOG` to change the path, or unset it in `compose.yaml` to turn
auditing off. To hold compositions to operational templates, set
`OPENEHR_TEMPLATES` to a folder of `.opt` files the container can read. Export the first and start the service:

```sh
export OPENEHR_PASETO_PUBLIC_KEYS=k4.public...   # from the line above
podman compose up --build
```

The compose stack binds to loopback (`127.0.0.1:5150`) by default with a
read-only root filesystem, all Linux capabilities dropped,
`no-new-privileges`, and non-root UID:GID `65532:65532`.

In another shell, using the `Authorization` value from the same output:

```sh
curl -H "Authorization: Bearer ..." http://127.0.0.1:5150/openehr/v1/metadata
```

The image is a multi-stage OCI build (`Containerfile`, repo root) on a
digest-pinned Fedora 43 builder with SHA-256-verified Rust MSRV tarballs and a
`FROM scratch` runtime stage carrying only the statically linked `musl` binary
(with bundled SQLite), CA certificates, time zone data, user/group records
(`65532:65532`), the service's `Cargo.lock` for scanners, and
`/home/openehr/data`. The [scanner coverage notes](spec/containerization-with-podman/inventory.md#scanner-coverage)
explain which crates the lockfile includes.

Run the Compose commands on the host. In VS Code, **Reopen in Container**
uses the `devcontainer` stage of the same `Containerfile`. It runs the
standalone MSRV compiler, Cargo, Clippy, and rustfmt without rustup or a
nested container engine (`W0.43`). The host's `rust-toolchain.toml` pin
applies to rustup installations.

## Documentation

- API documentation: [docs.rs/openehr](https://docs.rs/openehr),
  [docs.rs/openehr-store](https://docs.rs/openehr-store),
  [docs.rs/openehr-sqlite](https://docs.rs/openehr-sqlite)
- What must be true, and why: [`spec/index.md`](spec/index.md)
- Known defects, with evidence: [`spec/audit.md`](spec/audit.md)
- How to work in this repository: [`AGENTS.md`](AGENTS.md)

## Licence

Take **any one** of MIT, Apache-2.0, BSD-3-Clause, GPL-2.0-only, GPL-3.0-only, OGL-UK-3.0, or
CC-BY-SA-4.0 — whichever suits your project. You do not need to satisfy all
seven. Full text and SPDX identifiers: [`LICENSE.md`](LICENSE.md).

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
