# Shared MariaDB 11.4 test-service image

The recipe for `localhost/openehr-test-mariadb:11.4`, used by
`openehr-store/scripts/verify-schema.sh mariadb`.

## Why it is built here

`quay.io/mariadb-foundation/mariadb-devel:11.4`, used before, is a rolling
development tag. Upstream rebuilds it about daily and deletes the earlier
manifests, so a digest pin stopped resolving within days (`spec/audit.md` W-43).

- **One exact release.** The packages come from
  `archive.mariadb.org/mariadb-11.4.14/`, MariaDB's archive of releases.
- **Signed.** DNF checks each package against MariaDB's signing key
  (`177F 4010 FE56 CA33 3630 0305 F165 6F24 C74C D1D8`), and the key file is
  pinned by SHA-256.
- **RHEL 10 packages on Fedora 43.** The archive has none for Fedora 43, and
  Fedora 43 itself packages 10.11, 11.8 and 12.3 but not 11.4.
- **Non-root.** Runs as UID:GID `27:27`, on `amd64` and `arm64`.

Exact package versions are in `/etc/openehr-base-packages.txt` in the image.

## Rebuild and test

```sh
sh openehr-store/scripts/verify-schema.sh mariadb
```

## Update

Change `MARIADB_VERSION` in the `Containerfile` to a release that
<https://archive.mariadb.org/> lists, and the version in
[`inventory.md`](../../spec/containerization-with-podman/inventory.md).

Owner: the sole maintainer listed in [`MAINTAINERS.md`](../../MAINTAINERS.md).
