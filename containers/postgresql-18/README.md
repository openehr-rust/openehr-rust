# Shared PostgreSQL 18 test-service image

This directory holds the version-controlled recipe for `localhost/openehr-test-postgresql:18`, the shared PostgreSQL 18 container image used by `openehr-store/scripts/verify-schema.sh postgresql` and `openehr-postgresql/scripts/verify-store.sh`.

## Why built locally from Fedora 43 signed packages

- **Supply-chain independence (`W0.43`)**: built directly from digest-pinned `registry.fedoraproject.org/fedora:43` and GPG-signed Fedora RPMs, with no Docker Hub or Google registry dependency even upstream.
- **Multi-architecture**: Fedora 43 provides native `amd64` and `arm64` packages, unlike some prebuilt `amd64`-only PostgreSQL 18 images.
- **Hybrid post-quantum TLS (`db:O10.22`)**: Fedora 43 ships OpenSSL 3.5, supporting `ssl_groups = 'X25519MLKEM768'` tested by `verify-store.sh`.
- **Explicit non-root user**: runs as UID:GID `26:26` (`postgres:postgres`).

## Packages

Installed explicitly with `install_weak_deps=False`:

- `postgresql-server` (PostgreSQL 18)
- `postgresql` (client tools including `psql`, `pg_dump`, and `pg_restore`)
- `openssl` (OpenSSL 3.5)
- `glibc-langpack-en`
- `findutils`
- `coreutils`

Exact installed package NEVRAs are recorded in `/etc/openehr-base-packages.txt` inside every built image.

## Rebuild

```sh
podman build --format oci \
  -t localhost/openehr-test-postgresql:18 \
  -f containers/postgresql-18/Containerfile \
  containers/postgresql-18
```

## Test

```sh
sh openehr-store/scripts/verify-schema.sh postgresql
sh openehr-postgresql/scripts/verify-store.sh
```

The store harness also exercises physical recovery. It enables SCRAM-authenticated
replication for `postgres` on the test server's Unix socket so that
`pg_basebackup` can run there. It archives WAL under `/var/lib/postgresql/archive`
and starts the recovered cluster in a private directory under `/tmp` on
container port 5433. These settings apply only to the disposable store
test. The image's default configuration stays unchanged.

## Debian `mmdebstrap` alternative

If Fedora mirrors are unavailable, an equivalent minimal PostgreSQL 18 filesystem can be bootstrapped with `mmdebstrap` using an explicit package list against a verified Debian mirror (`deb.debian.org`) and the PGDG APT repository (`apt.postgresql.org`), importing the resulting rootfs into Podman with `podman import`.

## Security updates and ownership

Owner: the sole maintainer listed in [`MAINTAINERS.md`](../../MAINTAINERS.md). Digest bumps to the Fedora 43 base image are tracked in [`containers/images.sh`](../images.sh) and checked with `bin/update-container-digests --check`.
