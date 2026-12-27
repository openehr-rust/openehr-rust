# Cryptography inventory

This project's rows for [the guidance](index.md), read from the tree on
2026-12-04. **No cryptographer or security officer has reviewed it.** It is not
a claim that anything here is "quantum-safe" (`W0.42`).

## Uses

| Use | Where | Library and algorithm | Quantum risk | Other end owned by | Status |
|---|---|---|---|---|---|
| Store to PostgreSQL, TLS | `openehr-postgresql/src/store.rs` | `rustls` with `aws-lc-rs`; `X25519MLKEM768` preferred, classical groups kept; TLS 1.2 and 1.3 | Key exchange, now | Deployer (server `ssl_groups`) | Hybrid offered and verified against PostgreSQL 18 (`db:O10.22`). **The negotiated group is not recorded** (`db:D-36`) |
| Server certificate | the same | the server's, verified by `rustls`; classical signatures | Later | Deployer | Unchanged |
| Database password authentication | `postgres` driver | SCRAM-SHA-256 (`sha2`, `hmac`), or `md-5` if the server asks | No | Deployer | Prefer `scram-sha-256` on the server |
| Client to `openehr-axa` | not in this tree | plain HTTP; TLS ends at the deployer's reverse proxy | Key exchange, now | Deployer | Proxy and the hop behind it are the deployer's to configure and measure |
| Caller's token | `openehr-axa/src/auth.rs` | `pasetors`, PASETO `v4.public`, Ed25519; verify only | Later | Token issuer | Keep v4 explicit under `db:PR12.14`. The pasetors 0.9 default is v6. |
| Version history chain | `openehr/src/security/audit_chain.rs` | SHA-256, HMAC-SHA-256 with key ids | No | This project | Unchanged. The stored digest names no algorithm; changing it needs a schema change |
| `VERSION.signature` | `openehr_version.signature` | carried, never verified (`db:S1.11`) | Later, for whoever signs | Writer | Column is unbounded text, so a larger signature fits |
| Data at rest, backups | the engine's | none here | Wrapped keys: now | Deployer | Includes how backup keys are wrapped |
| Releases | crates.io trusted publishing, git | theirs | Theirs | Registry and host | Not changed here |

## Cryptographic dependencies

Every package of these names in any `Cargo.lock`. The check reads this table's
first column.

| Package | Why it is here |
|---|---|
| `rustls`, `rustls-webpki`, `rustls-pki-types` | TLS and certificate verification |
| `aws-lc-rs`, `aws-lc-sys` | the TLS crypto provider (native code; needs a C compiler) |
| `rustls-native-certs`, `openssl-probe`, `schannel`, `security-framework`, `security-framework-sys` | reading the platform trust store |
| `ring` | **excepted, `openehr-axa` and `openehr-server` only**: `axa` depends on `rustls` with `ring` unconditionally. `openehr-axa` opens no TLS connection and no listener. `openehr-server` runs `openehr-axa` unchanged (`FC7`) and so builds the same tree; its own `check` opens nothing. Elsewhere it appears in lock files as an optional dependency that is not built |
| `untrusted` | parsing, under `rustls-webpki` |
| `x509-cert`, `der`, `spki` | channel binding in `tokio-postgres-rustls` |
| `pasetors`, `ed25519-compact`, `orion`, `ct-codecs` | token verification |
| `fiat-crypto` | field arithmetic, under `orion` for its X25519, which token verification does not use |
| `sha2`, `hmac`, `md-5`, `digest`, `crypto-common` | hashing, MACs, database authentication |
| `subtle`, `cmov`, `ctutils`, `zeroize`, `zeroize_derive` | constant-time comparison and wiping keys |
| `chacha20`, `rand`, `rand_core`, `rand_chacha`, `rand_xorshift`, `getrandom` | randomness |

The check knows cryptographic packages by name
(`scripts/check-crypto-inventory.py`). It also fails when one of them gains a
direct dependency nobody has classified. A new one under a name it does not know,
used by none of these, still passes unnoticed; add the name there when one is
found.

## Review

Yearly, and when a runtime, a driver, a standard, or a contract changes. Owner:
the maintainer ([`MAINTAINERS.md`](../../MAINTAINERS.md)).
