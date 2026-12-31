#!/bin/sh
# Single source of truth for external container image pins, human-readable
# versions, and pinned Rust standalone toolchain tarball SHA-256 checksums
# (`spec/containerization-with-podman/index.md`, `W0.43`).
#
# Sourced by `openehr-store/scripts/verify-schema.sh`,
# `openehr-postgresql/scripts/verify-store.sh`, and `bin/verify-containers`,
# and parsed by `scripts/check-containers.py` and `bin/update-container-digests`.
#
# No Docker Hub (`docker.io`) or Google (`gcr.io`, `*.pkg.dev`, `mirror.gcr.io`)
# registries are used. Every external image is fully qualified and pinned by
# SHA-256 digest, with a human-readable version recorded alongside it.

# Builder base image for `Containerfile` and shared base for `containers/postgresql-18/`, `containers/mysql-8.4/` and `containers/mariadb-11.4/`
# Multi-arch manifest list (amd64, arm64, ppc64le, s390x) from Fedora Project.
BUILDER_IMAGE="registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51"
BUILDER_IMAGE_VERSION="Fedora 43"

POSTGRESQL_BASE_IMAGE="registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51"
POSTGRESQL_BASE_IMAGE_VERSION="Fedora 43 (PostgreSQL 18 signed RPMs)"

MYSQL_BASE_IMAGE="registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51"
MYSQL_BASE_IMAGE_VERSION="Fedora 43 (MySQL 8.4 signed RPMs)"

MARIADB_BASE_IMAGE="registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51"
MARIADB_BASE_IMAGE_VERSION="Fedora 43 (MariaDB 11.4.14 signed RPMs)"

# Standalone Rust MSRV (N-2) tarballs from https://static.rust-lang.org/dist/
# Verified with sha256sum before extraction in `Containerfile`.
RUST_VERSION="1.99.0"
RUST_X86_64_GNU_SHA256="891c6366d7100feda0bca4c03ce63f3c9ac827cbebbc283e7433061d42c6a376"
RUST_AARCH64_GNU_SHA256="5a30ce742be0835d9b23fc862db5cbbbc71464e1c9b1fca22917e10e4ba32a92"
RUST_STD_X86_64_MUSL_SHA256="b106b0aa4565cc3525fd3161c69203a9e39044e6e6b4d618f261c3eeda14ad50"
RUST_STD_AARCH64_MUSL_SHA256="ea8fd309578a09c9e12401621a470e6d6b1047f25933207fb8a39d66647d4561"

# Database test-service images (unauthenticated, non-Docker, non-Google)
MSSQL_IMAGE="mcr.microsoft.com/mssql/server:2022-latest@sha256:aa8b3d8c1fcfbc2613c30c9f47df4cdb83cca7d1af3793809be23d9268dc8aff"
MSSQL_IMAGE_VERSION="SQL Server 2022 CU18 16.0.4335.5 (x86_64)"

ORACLE_IMAGE="ghcr.io/gvenzl/oracle-free:latest@sha256:188ff1612d2abe1f33a8999aa9a5495a372031fc71b68fca8f375315f28e065d"
ORACLE_IMAGE_VERSION="Oracle Database Free 26ai"

# Builds the version-controlled shared MySQL 8.4 test image from signed
# Fedora 43 RPMs (supports both amd64 and arm64, runs as non-root 27:27)
# and prints its local OCI image name.
ensure_mysql_test_image() {
    _container="${1:?container runtime required}"
    _root="${2:?repository root required}"
    _tag="localhost/openehr-test-mysql:8.4"
    "$_container" build \
        --format oci \
        -t "$_tag" \
        -f "$_root/containers/mysql-8.4/Containerfile" \
        "$_root/containers/mysql-8.4" >/dev/null
    printf '%s\n' "$_tag"
}

# Builds the version-controlled shared MariaDB 11.4 test image from MariaDB's
# archived, signed 11.4.14 RPMs (amd64 and arm64, non-root 27:27) and prints
# its local OCI image name.
ensure_mariadb_test_image() {
    _container="${1:?container runtime required}"
    _root="${2:?repository root required}"
    _tag="localhost/openehr-test-mariadb:11.4"
    "$_container" build \
        --format oci \
        -t "$_tag" \
        -f "$_root/containers/mariadb-11.4/Containerfile" \
        "$_root/containers/mariadb-11.4" >/dev/null
    printf '%s\n' "$_tag"
}

# Builds the version-controlled shared PostgreSQL 18 test image from signed
# Fedora 43 RPMs (supports both amd64 and arm64 and OpenSSL 3.5 X25519MLKEM768)
# and prints its local OCI image name.
ensure_postgresql_test_image() {
    _container="${1:?container runtime required}"
    _root="${2:?repository root required}"
    _tag="localhost/openehr-test-postgresql:18"
    "$_container" build \
        --format oci \
        -t "$_tag" \
        -f "$_root/containers/postgresql-18/Containerfile" \
        "$_root/containers/postgresql-18" >/dev/null
    printf '%s\n' "$_tag"
}
