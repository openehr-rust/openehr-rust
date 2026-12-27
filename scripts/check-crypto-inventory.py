#!/usr/bin/env python3
"""Fails when the cryptography inventory is behind the tree (`W0.42`).

1. Every cryptographic package in any `Cargo.lock` is named in the first column
   of the dependency table in `spec/post-quantum-cryptography/inventory.md`.
2. `ring`, which has no post-quantum key exchange, is built by no crate except
   those excepted below.

3. Every direct dependency of a cryptographic package is either one itself or
   listed in `PLAIN`, so that a new one is looked at once.

Packages are recognised by name, so the first rule is only as wide as `KNOWN`.
The third is what widens it: `fiat-crypto` arrived under `orion` and passed
unnoticed until an advisory named it (**W-33**).
"""

import pathlib
import re
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
INVENTORY = ROOT / "spec/post-quantum-cryptography/inventory.md"
# `openehr-server` runs `openehr-axa` unchanged (`FC7`), so it builds the
# same tree; the exception is the same one, not a second decision.
RING_EXCEPTED = {"openehr-axa", "openehr-server"}
KNOWN = re.compile(
    r"^(ring|aws-lc.*|rustls.*|openssl.*|native-tls|schannel|security-framework.*"
    r"|untrusted|x509.*|der|spki|pkcs.*|pasetors|jsonwebtoken|ed25519.*|curve25519.*"
    r"|x25519.*|p256|p384|p521|k256|rsa|ecdsa|elliptic-curve|ml-kem|ml-dsa|slh-dsa"
    r"|libcrux.*|oqs.*|pqcrypto.*|orion|ct-codecs|sha1|sha-1|sha2|sha3|md5|md-5"
    r"|blake.*|hmac|hkdf|pbkdf2|argon2|bcrypt|scrypt|digest|crypto-.*|aes.*"
    r"|chacha.*|poly1305|subtle|zeroize.*|rand|rand_.*|getrandom"
    r"|fiat-crypto|cmov|ctutils)$"
)
# Direct dependencies of the packages above that do no cryptography: encodings
# and parsers, build tools, platform bindings, and general-purpose libraries.
PLAIN = set(
    """
    base64ct bitflags block-buffer cc cfg-if cmake const-oid core-foundation
    core-foundation-sys cpufeatures der_derive dunce flagset hybrid-array js-sys
    libc once_cell pkg-config ppv-lite86 proc-macro2 quote r-efi regex serde serde_json
    syn time tls_codec wasi wasip2 wasm-bindgen windows-sys
    """.split()
)


def main() -> int:
    named = set()
    for line in INVENTORY.read_text().split("## Cryptographic dependencies")[1].splitlines():
        if line.startswith("|"):
            named.update(re.findall(r"`([^`]+)`", line.split("|")[1]))

    locks = sorted(ROOT.glob("*/Cargo.lock"))
    manifests = sorted(ROOT.glob("*/Cargo.toml"))
    failures = []
    if len(locks) < len(manifests):
        failures.append(f"{len(manifests)} crates but only {len(locks)} lock files")

    found = {}
    for lock in locks:
        for name in re.findall(r'^name = "([^"]+)"$', lock.read_text(), re.MULTILINE):
            if KNOWN.match(name):
                found.setdefault(name, set()).add(lock.parent.name)
    for name in sorted(set(found) - named):
        failures.append(f"`{name}` is not in the inventory ({', '.join(sorted(found[name]))})")

    unclassified = {}
    for lock in locks:
        for package in tomllib.loads(lock.read_text())["package"]:
            if not KNOWN.match(package["name"]):
                continue
            for dependency in package.get("dependencies", []):
                # `name`, or `name version` where the lock holds two.
                name = dependency.split()[0]
                if not KNOWN.match(name) and name not in PLAIN:
                    unclassified.setdefault(name, set()).add(package["name"])
    for name, users in sorted(unclassified.items()):
        failures.append(
            f"`{name}`, used by {', '.join(sorted(users))}, is unclassified: add it to "
            f"KNOWN and the inventory if it does cryptography, or to PLAIN if not"
        )

    for lock in locks:
        crate = lock.parent.name
        if "ring" not in found or crate not in found["ring"] or crate in RING_EXCEPTED:
            continue
        tree = subprocess.run(
            ["cargo", "tree", "--locked", "-e", "normal,build,dev", "-i", "ring"],
            cwd=lock.parent,
            capture_output=True,
            text=True,
            check=False,
        )
        if tree.returncode != 0:
            failures.append(f"{crate}: cargo tree failed: {tree.stderr.strip()}")
        elif tree.stdout.strip():
            failures.append(f"{crate} builds `ring`:\n{tree.stdout}")

    for failure in failures:
        print(f"FAIL: {failure}", file=sys.stderr)
    if not failures:
        print(f"{len(found)} cryptographic packages in {len(locks)} lock files, all inventoried")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
