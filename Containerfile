# Multi-stage, fully static build for `openehr-axa` (`W0.43`).
#
# - Base image: digest-pinned Fedora 43 from `registry.fedoraproject.org`
#   (no Docker Hub or Google registries).
# - Compiler toolchain: standalone Rust MSRV (N-2) tarballs from
#   `static.rust-lang.org`, verified by exact SHA-256 before extraction.
# - Runtime stage: `FROM scratch` carrying only the statically linked `musl`
#   executable, CA trust bundle, time zone data, explicit non-root user/group
#   records (`65532:65532`), Cargo.lock, and `/home/openehr/data`. No compiler, package
#   manager, shell, or debugging tool is present in the final image.

# version: Fedora 43
FROM registry.fedoraproject.org/fedora:43@sha256:540a478fc25d266a6c63f13050b6dfd6232e9937c8af9025e7eb3c4e6e7d8a51 AS toolchain

ARG RUST_MSRV=1.99
ARG RUST_VERSION=1.99.0
ARG RUST_X86_64_GNU_SHA256=891c6366d7100feda0bca4c03ce63f3c9ac827cbebbc283e7433061d42c6a376
ARG RUST_AARCH64_GNU_SHA256=5a30ce742be0835d9b23fc862db5cbbbc71464e1c9b1fca22917e10e4ba32a92
ARG RUST_STD_X86_64_MUSL_SHA256=b106b0aa4565cc3525fd3161c69203a9e39044e6e6b4d618f261c3eeda14ad50
ARG RUST_STD_AARCH64_MUSL_SHA256=ea8fd309578a09c9e12401621a470e6d6b1047f25933207fb8a39d66647d4561

# Fedora 43 ships `curl-minimal` in the base image; install explicit build
# tools without weak dependencies. `musl-gcc`, `musl-devel`, and
# `musl-libc-static` produce a fully static executable (`+crt-static`) with
# bundled SQLite (`libsqlite3-sys`) and `aws-lc-sys`.
RUN dnf install -y --setopt=install_weak_deps=False \
        binutils \
        ca-certificates \
        cmake \
        coreutils \
        findutils \
        gcc \
        gcc-c++ \
        kernel-headers \
        make \
        musl-devel \
        musl-gcc \
        musl-libc-static \
        perl \
        tar \
        tzdata \
        xz \
    && dnf clean all \
    && rm -rf /var/cache/dnf \
    && arch="$(uname -m)" \
    && mkdir -p "/usr/${arch}-linux-musl/include" \
    && for h in linux asm asm-generic; do \
         if [ -d "/usr/include/${h}" ] && [ ! -e "/usr/${arch}-linux-musl/include/${h}" ]; then \
           ln -s "/usr/include/${h}" "/usr/${arch}-linux-musl/include/${h}"; \
         fi; \
       done

RUN set -eu; \
    arch="$(uname -m)"; \
    case "${arch}" in \
        x86_64)  rust_sha="${RUST_X86_64_GNU_SHA256}"; std_sha="${RUST_STD_X86_64_MUSL_SHA256}" ;; \
        aarch64) rust_sha="${RUST_AARCH64_GNU_SHA256}"; std_sha="${RUST_STD_AARCH64_MUSL_SHA256}" ;; \
        *) echo "unsupported architecture: ${arch}" >&2; exit 1 ;; \
    esac; \
    rust_pkg="rust-${RUST_VERSION}-${arch}-unknown-linux-gnu"; \
    std_pkg="rust-std-${RUST_VERSION}-${arch}-unknown-linux-musl"; \
    curl -fsSL "https://static.rust-lang.org/dist/${rust_pkg}.tar.xz" -o "/tmp/${rust_pkg}.tar.xz"; \
    curl -fsSL "https://static.rust-lang.org/dist/${std_pkg}.tar.xz" -o "/tmp/${std_pkg}.tar.xz"; \
    printf '%s  /tmp/%s.tar.xz\n%s  /tmp/%s.tar.xz\n' \
        "${rust_sha}" "${rust_pkg}" \
        "${std_sha}" "${std_pkg}" \
      | sha256sum -c -; \
    mkdir -p /tmp/rust-unpack; \
    tar -xJf "/tmp/${rust_pkg}.tar.xz" -C /tmp/rust-unpack; \
    "/tmp/rust-unpack/${rust_pkg}/install.sh" --prefix=/usr/local --without=rust-docs; \
    tar -xJf "/tmp/${std_pkg}.tar.xz" -C /tmp/rust-unpack; \
    "/tmp/rust-unpack/${std_pkg}/install.sh" --prefix=/usr/local; \
    rm -rf /tmp/rust-unpack "/tmp/${rust_pkg}.tar.xz" "/tmp/${std_pkg}.tar.xz"; \
    rustc --version; \
    cargo --version

# Development container stage: explicit non-root user, no Docker-in-Docker.
FROM toolchain AS devcontainer
RUN groupadd --gid 1000 dev \
    && useradd --uid 1000 --gid 1000 --create-home --home-dir /home/dev dev
USER 1000:1000
WORKDIR /workspaces/openehr-rust
ENTRYPOINT ["/bin/bash"]

FROM toolchain AS builder

ARG CARGO_OFFLINE=false
ARG BUILD_NONCE=default

WORKDIR /build

COPY openehr ./openehr
COPY openehr-store ./openehr-store
COPY openehr-sqlite ./openehr-sqlite
COPY openehr-axa ./openehr-axa

WORKDIR /build/openehr-axa

# Compile statically against musl and verify actual ELF linkage in-stage:
# zero `PT_INTERP` dynamic loader segments and zero `NEEDED` shared libraries.
RUN set -eu; \
    echo "build-nonce=${BUILD_NONCE}" >/dev/null; \
    arch="$(uname -m)"; \
    target="${arch}-unknown-linux-musl"; \
    target_cc_var="CC_$(printf '%s' "${target}" | tr '-' '_')"; \
    target_linker_var="CARGO_TARGET_$(printf '%s' "${target}" | tr '[:lower:]-' '[:upper:]_')_LINKER"; \
    export "${target_cc_var}=musl-gcc"; \
    export "${target_linker_var}=musl-gcc"; \
    export RUSTFLAGS="-C target-feature=+crt-static"; \
    if [ "${CARGO_OFFLINE}" = "true" ]; then \
        cargo build --locked --offline --release --target "${target}" --bin openehr-axa; \
    else \
        cargo build --locked --release --target "${target}" --bin openehr-axa; \
    fi; \
    mkdir -p /out; \
    cp "target/${target}/release/openehr-axa" /out/openehr-axa; \
    chmod 0755 /out/openehr-axa; \
    readelf -h /out/openehr-axa; \
    if readelf -l /out/openehr-axa | grep -q 'INTERP'; then \
        echo "ERROR: openehr-axa is dynamically linked (PT_INTERP present)" >&2; \
        readelf -l /out/openehr-axa >&2; \
        exit 1; \
    fi; \
    if readelf -d /out/openehr-axa | grep -q 'NEEDED'; then \
        echo "ERROR: openehr-axa has NEEDED shared libraries" >&2; \
        readelf -d /out/openehr-axa >&2; \
        exit 1; \
    fi; \
    echo "Verified static ELF binary: zero PT_INTERP, zero NEEDED"

# Stage minimal runtime filesystem entries for `FROM scratch`.
RUN set -eu; \
    mkdir -p /rootfs/etc/ssl/certs /rootfs/usr/share /rootfs/home/openehr/data; \
    cp /etc/pki/tls/certs/ca-bundle.crt /rootfs/etc/ssl/certs/ca-certificates.crt; \
    cp -a /usr/share/zoneinfo /rootfs/usr/share/zoneinfo; \
    printf 'openehr:x:65532:65532:openEHR service:/home/openehr:/sbin/nologin\n' > /rootfs/etc/passwd; \
    printf 'openehr:x:65532:\n' > /rootfs/etc/group; \
    chmod 0644 /rootfs/etc/passwd /rootfs/etc/group /rootfs/etc/ssl/certs/ca-certificates.crt; \
    chmod 0750 /rootfs/home/openehr /rootfs/home/openehr/data

# version: OCI scratch (empty base)
FROM scratch AS runtime

COPY --from=builder /rootfs/etc/passwd /etc/passwd
COPY --from=builder /rootfs/etc/group /etc/group
COPY --from=builder /rootfs/etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=builder /rootfs/usr/share/zoneinfo /usr/share/zoneinfo
COPY --from=builder --chown=65532:65532 /rootfs/home/openehr /home/openehr
COPY --from=builder /out/openehr-axa /usr/local/bin/openehr-axa
# Scanner input includes all locked crates, even those for other targets.
COPY --from=builder /build/openehr-axa/Cargo.lock /usr/share/doc/openehr-axa/Cargo.lock

USER 65532:65532
WORKDIR /home/openehr

ENV PATH=/usr/local/bin \
    SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt \
    TZ=UTC \
    APP_ENV=production \
    BINDING=0.0.0.0

VOLUME ["/home/openehr/data"]
EXPOSE 5150

ENTRYPOINT ["/usr/local/bin/openehr-axa"]
CMD ["start"]
