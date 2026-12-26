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
| Deployment runtime | `Containerfile` (`runtime`) | `scratch` (empty OCI base; static `musl` binary, CA bundle, `zoneinfo`, `/etc/passwd`, `/etc/group`, `/home/openehr/data`) | OCI `scratch` | No | None required (built locally) |
| Test service (shared base) | `containers/postgresql-18/Containerfile` | `registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51` | Fedora 43 (PostgreSQL 18 signed RPMs, OpenSSL 3.5) | No | Rebuild from verified Fedora RPM mirror, or Debian `mmdebstrap` with `deb.debian.org` and `apt.postgresql.org` |
| Test service | MySQL (`verify-schema.sh mysql`, amd64) | `container-registry.oracle.com/mysql/community-server:8.4.9@sha256:cacfc18f25b8f861bbcf30c7874399c6136b2eb8d5f982a58dabc86298817cfd` | MySQL Community Server 8.4.9 (x86_64) | No | Mirror digest to `zot`, or build MySQL from source/distro RPMs |
| Test service | MySQL (`verify-schema.sh mysql`, arm64) | `container-registry.oracle.com/mysql/community-server:8.4.9-aarch64@sha256:752f8a2e1ed3bfd417b37fdc88a4843479a398c0d3353bd68d4c0f31cc703212` | MySQL Community Server 8.4.9 (aarch64) | No | Mirror digest to `zot`, or build MySQL from source/distro RPMs |
| Test service | MariaDB (`verify-schema.sh mariadb`) | `quay.io/mariadb-foundation/mariadb-devel:11.4@sha256:db7cc5851e577a32f24559f992139624b53de9eacb2ce0ed16ccf3aef1127537` | MariaDB 11.4.14 (MariaDB Foundation) | No | Flagged below; rebuild from Fedora 43 `mariadb-server` RPMs or Debian `mmdebstrap` |
| Test service | SQL Server (`verify-schema.sh mssql`) | `mcr.microsoft.com/mssql/server:2022-latest@sha256:aa8b3d8c1fcfbc2613c30c9f47df4cdb83cca7d1af3793809be23d9268dc8aff` | SQL Server 2022 CU18 16.0.4335.5 (x86_64) | No | Mirror digest to `zot`; proprietary engine binary cannot be built from source |
| Test service | Oracle Database Free (`verify-schema.sh oracle`) | `ghcr.io/gvenzl/oracle-free:latest@sha256:188ff1612d2abe1f33a8999aa9a5495a372031fc71b68fca8f375315f28e065d` | Oracle Database Free 26ai | No | Build locally from `github.com/gvenzl/oci-oracle-free` on Oracle Linux 8 + `yum.oracle.com` (see flagged notes below) |
| Tool download | Rust MSRV compiler & musl stdlib (`Containerfile`) | `https://static.rust-lang.org/dist/rust-1.99.0-{x86_64,aarch64}-unknown-linux-gnu.tar.xz` and `rust-std-1.99.0-{x86_64,aarch64}-unknown-linux-musl.tar.xz` (SHA-256 verified in `Containerfile` and `containers/images.sh`) | Rust 1.99.0 | No | Serve the SHA-256-verified tarballs from an internal HTTP mirror or local cache |
| Crate registry | Rust dependencies (`Cargo.lock`) | `https://static.crates.io` (crates.io index & tarballs) | Locked per `*/Cargo.lock` | No | Run `cargo vendor` once and build offline with `--offline` and a local `.cargo/config.toml` |
| Package mirror | Fedora 43 RPMs (`toolchain`, `postgresql-18`) | Fedora Project GPG-signed mirrors (`mirrors.fedoraproject.org`) | Fedora 43 | No | Point DNF `baseurl` at an internal RPM mirror |
| Vulnerability DB | Trivy vulnerability database | `ghcr.io/aquasecurity/trivy-db:2` | Trivy DB v2 | No | Mirror `trivy-db:2` into `zot` and pass `--db-repository` |
| Vulnerability DB | RustSec advisory database | `https://github.com/rustsec/advisory-db` | Git HEAD at scan time | No | Mirror the git repository internally and pass `--db` to `cargo audit` |
| Scanner binary | Trivy (CI installation) | `https://github.com/aquasecurity/trivy/releases` (tarball + SHA-256 checksum) | Pinned in `.github/workflows/ci.yml` | No | Install from OS packages or internal artifact mirror |
| Signing | Release digest & provenance signing | OpenSSH `ssh-keygen -Y sign` / `ssh-keygen -Y verify` with Ed25519 keys (no Sigstore, Fulcio, Rekor, or Google OIDC) | Host OpenSSH | Maintainer key for release; ephemeral key for CI smoke test | Replace with any independently controlled OpenSSH Ed25519 or post-quantum `mldsa44-ed25519` keypair and separate `allowed_signers` file |
| Identity provider | Clinical API bearer tokens | Deployer-supplied `OPENEHR_PASETO_PUBLIC_KEYS` (`v4.public`, verify only) | PASETO `v4.public` | Deployer issuer | Self-hosted or deployer-chosen issuer; no Google or Docker identity dependency |
| CI helpers | `.github/workflows/ci.yml` | `actions/checkout`, `actions/upload-artifact`, `Swatinem/rust-cache`, `taiki-e/install-action`, `pnpm/action-setup` | Pinned in `.github/workflows/ci.yml` | No | All build, scan, check, and release logic lives in repository scripts (`bin/`, `scripts/`) runnable on any CI provider (GitLab CI, Woodpecker, Forgejo Actions, cron) |

## Flagged upstream dependencies and alternatives

1. **MariaDB (`quay.io/mariadb-foundation/mariadb-devel:11.4`)**: upstream
   builds from an unqualified `FROM ubuntu:24.04` base. Mirroring alone does
   not establish rebuild independence from Docker Hub. **Workable
   alternative**: build a local `containers/mariadb-11.4/Containerfile` from
   digest-pinned `registry.fedoraproject.org/fedora:43` using signed
   `mariadb-server` RPMs, or bootstrap with Debian `mmdebstrap` against
   `deb.debian.org`.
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

## Vulnerability exception register

Every row requires a non-empty reason, owner, mitigation, and ISO-8601 expiry
date strictly in the future. `scripts/check-containers.py` fails on missing
fields or expired entries.

| Advisory / CVE | Package | Reason | Owner | Mitigation | Expires |
| --- | --- | --- | --- | --- | --- |

## Publishing, signing, and restoring releases

1. Build, scan, generate SBOM & provenance, sign, verify, and smoke-test:
   ```sh
   bin/verify-containers --output-dir ./dist/container-release
   ```
   Set `OPENEHR_CONTAINER_SIGNING_KEY` to the maintainer's Ed25519 key (and
   `OPENEHR_CONTAINER_SIGNER_ID` / `OPENEHR_CONTAINER_ALLOWED_SIGNERS`) for
   release signing.
2. Push the signed OCI image to a replaceable registry (for example, a
   self-hosted `zot` instance):
   ```sh
   podman push --format oci localhost/openehr-axa:<version> \
     zot.example.org/openehr/openehr-axa:<version>
   ```
3. Retain `openehr-axa.oci.tar`, `openehr-axa.cdx.json`,
   `openehr-axa.provenance.json`, `release-manifest.sha256`, and
   `release-manifest.sha256.sig` for airgapped verification and restore via
   `ssh-keygen -Y verify` and `podman load -i openehr-axa.oci.tar`.
4. Automate digest update checks with `bin/update-container-digests --check`
   (or `--write`). `.github/workflows/ci.yml` runs on a weekly schedule
   (`0 6 * * 1`) to rescan images and dependencies even without code changes.

## Test independence report

Verified live 2026-12-26 with `bin/verify-containers` on rootless Podman
(`rootless=true`, `arch=arm64`, base digest
`sha256:479387a5ed2a41f77aadbd54f0d3c33b45e4bf516aa3fa46b688d9b3e5556213`,
232 CycloneDX 1.5 SBOM components).

| Step | Check | Status | Notes |
| --- | --- | --- | --- |
| 1 | Build and verify with Podman blocking Docker and Google domains (`--add-host`) | Passed (2026-12-26) | Built static `aarch64-unknown-linux-musl` ELF (`0 PT_INTERP`, `0 NEEDED`) into `FROM scratch` with CA bundle, `TZif`, `65532:65532`, and 0 shells/tools |
| 2 | Repeat build with `--network=none --pull=never` from cached/vendored inputs | Passed (2026-12-26) | Full `cargo build --locked --offline --release` from `cargo vendor` cache completed cleanly with external networking disabled |
| 3 | Verify OCI archive, SBOM, provenance, and `ssh-keygen -Y` signature against separate `allowed_signers`, load without registry, and run hardened smoke test | Passed (2026-12-26) | `bin/check-supply-chain openehr-axa` (`cargo deny` + `cargo audit`, 253 deps) and `trivy image` + `trivy sbom` (233 SBOM packages scanned, 0 fixable HIGH/CRITICAL) passed; Ed25519 signature verified against separate `allowed_signers`; loaded from OCI archive without registry; runtime checked `65532:65532`, `read_only`, `cap_drop=ALL`, `no-new-privileges`, `tmpfs`, resource limits, `--secret`, `/_health/live`, `/_health/ready`, `/openehr/v1/metadata`, `401`, `201 PUT`, `200 GET`, `200 AQL`, graceful `SIGTERM`, and restart durability |
| 4 | Remaining provider dependencies | Documented above | GitHub Actions runners/helpers (replaceable via repo scripts), Fedora RPM mirrors, crates.io (vendorable), Trivy DB (`ghcr.io`, mirrorable), MariaDB upstream Ubuntu base, Oracle Free (`ghcr.io/gvenzl`), proprietary MSSQL (`mcr.microsoft.com`) |
