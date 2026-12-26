# Shared MySQL 8.4 test-service image

This directory holds the version-controlled recipe for `localhost/openehr-test-mysql:8.4`, the shared MySQL 8.4 container image used by `openehr-store/scripts/verify-schema.sh mysql`.

## Why built locally from Fedora 43 signed packages

- **Supply-chain independence (`W0.43`)**: built directly from digest-pinned `registry.fedoraproject.org/fedora:43` and GPG-signed Fedora RPMs, with no Docker Hub, Google, or Oracle Container Registry dependency.
- **Multi-architecture**: Fedora 43 provides native `amd64` and `arm64` packages.
- **Explicit non-root user**: runs as UID:GID `27:27` (`mysql:mysql`), avoiding rootful `chown` and daemonization quirks under rootless Podman.

## Packages

Installed explicitly with `install_weak_deps=False`:

- `mysql-server` (MySQL 8.4)
- `mysql` (client tools)
- `glibc-langpack-en`
- `findutils`
- `coreutils`

Exact installed package NEVRAs are recorded in `/etc/openehr-base-packages.txt` inside every built image.

## Rebuild

```sh
podman build --format oci \
  -t localhost/openehr-test-mysql:8.4 \
  -f containers/mysql-8.4/Containerfile \
  containers/mysql-8.4
```

## Test

```sh
sh openehr-store/scripts/verify-schema.sh mysql
```

## Debian `mmdebstrap` alternative

If Fedora mirrors are unavailable, an equivalent minimal MySQL 8.4 filesystem can be bootstrapped with `mmdebstrap` using an explicit package list against a verified Debian mirror (`deb.debian.org`) and the MySQL APT repository, importing the resulting rootfs into Podman with `podman import`.

## Security updates and ownership

Owner: the sole maintainer listed in [`MAINTAINERS.md`](../../MAINTAINERS.md). Digest bumps to the Fedora 43 base image are tracked in [`containers/images.sh`](../images.sh) and checked with `bin/update-container-digests --check`.
