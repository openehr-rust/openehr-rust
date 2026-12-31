# Containerization dependency and verification inventory

Inventory for [`index.md`](index.md) (`W0.43`). Single owner of external image
pins in executable code: [`containers/images.sh`](../../containers/images.sh).
Checked statically by `scripts/check-containers.py` and dynamically by
`bin/verify-containers`.

Owner for image recipes, digest bumps, and security updates: the sole
maintainer listed in [`MAINTAINERS.md`](../../MAINTAINERS.md).

## External dependencies

| Category | Component / stage | Source / reference | Human-readable version | Auth required | Replacement instructions |
| --- | --- | --- | --- | --- | --- |
| Build base | `Containerfile` (`toolchain`, `devcontainer`, `builder`) | `registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51` | Fedora 43 | No | Mirror to a self-hosted OCI registry (e.g., `zot`) or bootstrap a minimal filesystem from verified Fedora or Debian (`mmdebstrap`) packages |
| Deployment runtime | `Containerfile` (`runtime`) | `scratch` (empty OCI base; static `musl` binary, service `Cargo.lock`, CA bundle, `zoneinfo`, `/etc/passwd`, `/etc/group`, `/home/openehr/data`) | OCI `scratch` | No | None required (built locally) |
| Test service (shared base) | `containers/postgresql-18/Containerfile` | `registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51` | Fedora 43 (PostgreSQL 18 signed RPMs, OpenSSL 3.5) | No | Rebuild from verified Fedora RPM mirror, or Debian `mmdebstrap` with `deb.debian.org` and `apt.postgresql.org` |
| Test service (shared base) | `containers/mysql-8.4/Containerfile` | `registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51` | Fedora 43 (MySQL 8.4 signed RPMs) | No | Rebuild from verified Fedora RPM mirror, or Debian `mmdebstrap` with `deb.debian.org` and the MySQL APT repository |
| Test service (shared base) | `containers/mariadb-11.4/Containerfile` | `registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51` | Fedora 43 (MariaDB 11.4.14 signed RPMs) | No | Rebuild with another base that the archive has packages for |
| Test service | SQL Server (`verify-schema.sh mssql`) | `mcr.microsoft.com/mssql/server:2022-latest@sha256:aa8b3d8c1fcfbc2613c30c9f47df4cdb83cca7d1af3793809be23d9268dc8aff` | SQL Server 2022 CU18 16.0.4335.5 (x86_64) | No | Mirror digest to `zot`; proprietary engine binary cannot be built from source |
| Test service | Oracle Database Free (`verify-schema.sh oracle`) | `ghcr.io/gvenzl/oracle-free:latest@sha256:188ff1612d2abe1f33a8999aa9a5495a372031fc71b68fca8f375315f28e065d` | Oracle Database Free 26ai | No | Build locally from `github.com/gvenzl/oci-oracle-free` on Oracle Linux 8 + `yum.oracle.com` (see flagged notes below) |
| Tool download | Rust MSRV compiler & musl stdlib (`Containerfile`) | `https://static.rust-lang.org/dist/rust-1.99.0-{x86_64,aarch64}-unknown-linux-gnu.tar.xz` and `rust-std-1.99.0-{x86_64,aarch64}-unknown-linux-musl.tar.xz` (SHA-256 verified in `Containerfile` and `containers/images.sh`) | Rust 1.99.0 | No | Serve the SHA-256-verified tarballs from an internal HTTP mirror or local cache |
| Crate registry | Rust dependencies (`Cargo.lock`) | `https://static.crates.io` (crates.io index & tarballs) | Locked per `*/Cargo.lock` | No | Run `cargo vendor` once and build offline with `--offline` and a local `.cargo/config.toml` |
| Package mirror | Fedora 43 RPMs (`toolchain`, `postgresql-18`, `mysql-8.4`, `mariadb-11.4`) | Fedora Project GPG-signed mirrors (`mirrors.fedoraproject.org`) | Fedora 43 | No | Point DNF `baseurl` at an internal RPM mirror |
| Package mirror | MariaDB 11.4.14 RPMs (`mariadb-11.4`) | `https://archive.mariadb.org/mariadb-11.4.14/yum/`, signed with the key at `https://supplychain.mariadb.com/MariaDB-Server-GPG-KEY` (SHA-256 pinned) | MariaDB 11.4.14 for RHEL 10 | No | Mirror the release directory and change `baseurl` |
| Vulnerability DB | Trivy vulnerability database | `ghcr.io/aquasecurity/trivy-db:2` | Trivy DB v2 | No | Mirror `trivy-db:2` into `zot` and pass `--db-repository` |
| Known exploitation | CISA KEV catalog | https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json | Current at scan time | No | Mirror the official feed with authenticated updates |
| Vulnerability DB | RustSec advisory database | `https://github.com/rustsec/advisory-db` | Git HEAD at scan time | No | Mirror the git repository internally and pass `--db` to `cargo audit` |
| Scanner binary | Trivy (CI installation) | `https://github.com/aquasecurity/trivy/releases` (tarball + SHA-256 checksum) | Pinned in `.github/workflows/ci.yml` | No | Install from OS packages or internal artifact mirror |
| Signing | Release digest & provenance signing | OpenSSH `ssh-keygen -Y sign` / `ssh-keygen -Y verify` with Ed25519 keys (no Sigstore, Fulcio, Rekor, or Google OIDC) | Host OpenSSH | Maintainer key for release; ephemeral key for CI smoke test | Replace with any independently controlled OpenSSH Ed25519 or post-quantum `mldsa44-ed25519` keypair and separate `allowed_signers` file |
| Identity provider | Clinical API bearer tokens | Deployer-supplied `OPENEHR_PASETO_PUBLIC_KEYS` (`v4.public`, verify only) | PASETO `v4.public` | Deployer issuer | Self-hosted or deployer-chosen issuer; no Google or Docker identity dependency |
| CI helpers | `.github/workflows/ci.yml` | `actions/checkout`, `actions/upload-artifact`, `Swatinem/rust-cache`, `taiki-e/install-action`, `pnpm/action-setup` | Pinned in `.github/workflows/ci.yml` | No | All build, scan, check, and release logic lives in repository scripts (`bin/`, `scripts/`) runnable on any CI provider (GitLab CI, Woodpecker, Forgejo Actions, cron) |

## Flagged upstream dependencies and alternatives

1. **MariaDB**: no longer an upstream image. Until 2026-12-31 this was
   `quay.io/mariadb-foundation/mariadb-devel:11.4`, built on Ubuntu, whose
   pinned digests upstream deleted within days (`spec/audit.md` W-43).
   `containers/mariadb-11.4` builds it from MariaDB's archived, signed RPMs.
2. **Oracle Database Free (`ghcr.io/gvenzl/oracle-free:latest`)**: Oracle's
   official `container-registry.oracle.com/database/free` requires Oracle SSO
   credentials, which breaks unauthenticated contributor builds (`index.md`,
   "let contributors build and test without registry credentials"). The
   unauthenticated `ghcr.io/gvenzl/oracle-free` build is used instead.
   **Workable alternative**: build locally from
   `https://github.com/gvenzl/oci-oracle-free` using Oracle Linux 8 base
   images and Oracle Free RPMs from `yum.oracle.com`.
3. **SQL Server 2022 (`mcr.microsoft.com/mssql/server:2022-latest`)**:
   proprietary single-arch (`amd64`) image built on Ubuntu 22.04. No source
   rebuild exists; CI runs it on `x86_64` runners.
4. **Historical EHRbase references (`openehr-axa/spec/conformance-runs.md`)**:
   dated historical records preserve the exact `docker.io/ehrbase/...` image
   names tested on those dates (`W0.6`). To run EHRbase independently without
   Docker Hub, build it from source at `https://github.com/ehrbase/ehrbase`.

## Runtime privilege baseline and justified permissions

| Control | Value in `Containerfile` / `compose.yaml` | Justification |
| --- | --- | --- |
| User / Group | `65532:65532` (explicit numeric non-root) | Separate control from rootless Podman |
| Root filesystem | `read_only: true` | Immutable application binary, CA bundle, and zoneinfo |
| Linux capabilities | `cap_drop: [ALL]` | Port `5150` is unprivileged (`> 1024`); no capabilities needed |
| Privilege escalation | `no-new-privileges:true` | Prevents setuid/capability acquisition |
| Writable paths | `tmpfs: /tmp:rw,nosuid,nodev,noexec,size=64m` and volume `/home/openehr/data` | SQLite database, WAL/journal files, and optional `access.jsonl` audit log only |
| Port binding | `127.0.0.1:5150:5150` (default) | Loopback by default for local development; override with `OPENEHR_BIND_ADDRESS` behind a TLS reverse proxy |
| Resource limits | `cpus: 2.0`, `mem_limit: 512m`, `pids_limit: 128` | Bounds CPU, memory, and process exhaustion |
| Secrets | None required by `openehr-axa` (`OPENEHR_PASETO_PUBLIC_KEYS` is a public verification key, `db:PR12.15`) | Deployers supplying external proxy/TLS keys should use Podman `--secret` mounts, never build args, layers, or committed `.env` files |
| Outbound network / DNS / TLS | `openehr-axa` opens no outbound connections | CA bundle (`/etc/ssl/certs/ca-certificates.crt`) and `SSL_CERT_FILE` are included in `scratch` for future TLS clients and verified present |

## Scanner coverage

Under `W0.43`, the runtime image carries the build's `openehr-axa/Cargo.lock`
at `/usr/share/doc/openehr-axa/Cargo.lock`. The verifier compares the bytes
in the archive with the source file and checks that the image scanner lists
every locked package by name and version. The lockfile includes packages
for other targets and development. A match alone does not establish that
the executable uses a package. The separate CycloneDX check compares
the target's normal and build dependencies with the SBOM and checks that
the SBOM scanner covered every component, including the service.

## Vulnerability exception register

Every row requires a non-empty reason, owner, mitigation, and ISO-8601 expiry
date strictly in the future. `scripts/check-containers.py` fails on missing
fields or expired entries.

| Advisory / CVE | Package | Reason | Owner | Mitigation | Expires |
| --- | --- | --- | --- | --- | --- |

## Publishing, signing, and restoring releases

1. Provide an independently controlled Ed25519 signing key through
   `OPENEHR_CONTAINER_SIGNING_KEY`, set `OPENEHR_CONTAINER_SIGNER_ID` and
   supply the trusted public key file in `OPENEHR_CONTAINER_ALLOWED_SIGNERS`.
   Run `bin/verify-containers --release-tag --output-dir ./dist/container-release`.
   The verifier checks the loaded manifest digest and image ID against the
   signed provenance. It refuses to overwrite a different image at the version tag.
2. Transfer the bundle to a second host. Supply the signer identity and
   allowed signers there through a separate trusted channel. Run
   `bin/verify-containers --restore ./dist/container-release` with rootless
   Podman and cached inputs for the test token example. This verifies the
   signature, checks all three artifacts, loads locally and repeats the
   smoke tests with pulls disabled. The CI restore job takes an ephemeral
   test key separately as a job output. Release trust comes from
   the maintainer's separately provisioned public key.
3. On the build host, after successful verification, push the exact image
   ID from the verified provenance to the chosen registry. Replace VERSION
   with the release version and confirm that the destination manifest digest
   matches the signed image digest before deployment.
   ```sh
   id=$(python3 -c 'import json; print(json.load(open("dist/container-release/openehr-axa.provenance.json"))["predicate"]["runDetails"]["imageId"])')
   podman push --format oci --digestfile pushed.digest "$id" zot.example.org/openehr/openehr-axa:VERSION
   ```
4. Automate digest update checks with `bin/update-container-digests --check`
   (or `--write`). `.github/workflows/ci.yml` runs on a weekly schedule
   (`0 6 * * 1`) to rescan images and dependencies even without code changes.

## Test independence report

On 2026-12-28, `bin/verify-containers` ran on ARM64 with rootless Podman.
The archived service lockfile matched the checkout. Trivy covered 253
locked packages in the image and 233 identities in the CycloneDX report
(232 components plus the application). Cargo deny and audit passed.
The same host verified the disposable test signature and loaded manifest
`sha256:f57f6f14a88e0e8c85a1ff726086090b5019e4b5d95b5ad0503f7c979f53efa3`
offline. The smoke test exercised the HTTP routes and read the test record
after a clean stop and restart. Step 3 below records the earlier CI bundle.

| Step | Check | Status | Notes |
| --- | --- | --- | --- |
| 1 | Build and verify with Podman blocking Docker and Google domains (`--add-host`) | Passed (2026-12-28) | Built static `aarch64-unknown-linux-musl` ELF (`0 PT_INTERP`, `0 NEEDED`) into `FROM scratch` with CA bundle, `TZif`, `65532:65532`, and 0 shells/tools |
| 2 | Repeat build with `--network=none --pull=never` from cached/vendored inputs | Passed (2026-12-28) | Full `cargo build --locked --offline --release` from `cargo vendor` cache completed cleanly with external networking disabled |
| 3 | Signed restore on a second host | Passed in CI (2026-12-27) | [Run 52096065399](https://github.com/openehr-rust/openehr-rust/actions/runs/52096065399) transferred the bundle to a fresh x86-64 runner. The test key arrived separately. The runner verified the signature and image identity, passed the smoke test and shut down cleanly. An operational deployment still needs maintainer trust. |
| 4 | Remaining provider dependencies | Documented above | GitHub Actions runners/helpers (replaceable via repo scripts), Fedora RPM mirrors, crates.io (vendorable), Trivy DB (`ghcr.io`, mirrorable), `archive.mariadb.org`, Oracle Free (`ghcr.io/gvenzl`), proprietary MSSQL (`mcr.microsoft.com`) |
