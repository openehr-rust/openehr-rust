# Security policy

## Reporting a vulnerability

**Email joel@joelparkerhenderson.com.** Put `SECURITY` in the subject.

Or use GitHub's private vulnerability reporting — enabled on this repository
2026-08-26 — to open a draft advisory at
<https://github.com/openehr-rust/openehr-rust/security/advisories/new>. Both
channels reach the same one maintainer; use whichever you prefer. (An earlier
revision of this file correctly said private reporting was not enabled and
email was the only private channel; that gap is closed.)

**Do not open a public issue for a vulnerability** until it is fixed or until
the window below has passed.

### Never send patient data

This is a clinical-record library, and the reflex to attach "the document that
broke it" is the wrong one here. **A reproduction must be synthetic.** If a real
record triggered the bug, reconstruct it with invented values — the structure is
what matters, and the structure is what this project can act on.

A report containing real patient data will be deleted rather than filed, and you
will be asked for a synthetic reproduction. That is not pedantry: this project
has no lawful basis to hold your patients' data, no agreement with you covering
it, and no environment approved to store it.

### What to include

The version (`openehr 0.7.4`, a commit, or both), what you did, what you
expected, what happened, and why you think it is a security problem rather than
a defect. A failing test is the strongest possible form of this.

## What to expect

One person maintains this ([`MAINTAINERS.md`](MAINTAINERS.md)), so these are
commitments a single human can keep rather than a corporate SLA:

| Stage | Commitment |
| --- | --- |
| Acknowledgement | within **5 working days** |
| An assessment — is it a vulnerability, and how bad | within **14 days** of acknowledgement |
| Fix, or a stated reason there will not be one | agreed with you, based on severity |
| **If you get no acknowledgement within 14 days** | consider yourself released from coordinated disclosure, and publish |

That last row is deliberate. A disclosure policy that asks for silence without
promising a reply is a way of burying reports, and a one-person project is
exactly where that happens. If this project goes quiet on you, the fault is
here, and publishing is your call.

## Supported versions

**The newest published version only.** There are no backports and no long-term
support branch; a fix ships as a new release of all eight crates, which are
versioned in lockstep.

A published crate version is **immutable**. It cannot be edited, and yanking it
does not change its metadata or its documentation — a yank removes it from
resolution and leaves everything it claimed readable. So a vulnerable version
stays on crates.io, and pinning to it stays possible. `Cargo.lock` is committed
in every crate here, which makes an audit of what a given commit actually built
straightforward.

## Scope

**In scope** — the eight published crates, the DDL they emit, and
`openehr-axa`:

- Anything that makes this crate **disclose protected health information** it
  was supposed to withhold. `X11.7` forbids node content in errors, no `Display`
  renders an identifier or a media blob, and `security::redact` masks rather
  than deletes and counts rather than names. A path around any of those is a
  vulnerability, not a defect.
- **Access control that fails open.** `X11.24` requires an unevaluatable access
  scheme to deny. An input that turns a denial into a permit is the highest
  severity this project has.
- **Integrity**: a way to alter stored content while `verify_versions` still
  passes, to break the audit chain, or to make canonical JSON round-trip to
  different bytes than were stored (`db:M3.43`).
- **Append-only enforcement**: DDL that permits `UPDATE` or `DELETE` on a
  version row where the schema is supposed to refuse it.
- **Injection**: any input that reaches emitted SQL as syntax rather than as
  data — identifiers, table names, and DDL parameters included.
- **Memory-safety or panic-based denial of service** from a document, a path, or
  an AQL query that a service would plausibly accept. `unsafe_code` is `forbid`,
  so this means panics and unbounded resource use rather than corruption.
- `openehr-axa`'s **PASETO verification** and its authorisation checks.

**Out of scope** — real, but not this project's to fix:

- Your deployment: transport security, key management, authentication, network
  exposure. `S1.11` and `S1.14` state that the crate neither encrypts nor
  authenticates; those are deliberately the caller's.
- The database engines themselves. Report those upstream — and tell this project
  too if the schema depends on the behaviour.
- The openEHR specifications. Report those to openEHR International; if this
  project implemented one wrongly, that is in scope.
- Dependency advisories: report upstream first. Dependabot alerts and
  automated security fixes are **enabled** on this repository (2026-08-26),
  so an advisory affecting these crates should reach the maintainer through
  automation — but every crate here pins a committed `Cargo.lock`, so tell
  this project too if the advisory affects a pinned version.

## Documented boundaries that are not vulnerabilities

Each of these is a stated design decision with a requirement id. Reporting one
gets a citation back rather than a fix — **unless you can show it reaches
further than the boundary says**, in which case it is a real report and a
valuable one.

| Behaviour | Where it is stated |
| --- | --- |
| `Deserialize` does not validate; a document read from JSON has passed no gate until `validate()` runs | `L10.1a`, `lib:A-23` |
| Deserialization depth is not bounded by this crate; a caller reading untrusted documents must bound it | `S1.15` |
| No encryption, and `ATTESTATION.proof`'s OpenPGP signature is not verified | `S1.11` |
| No authentication; the crate records who acted and does not establish who they are | `S1.14` |
| `validate()` checks the Reference Model only, so a valid `COMPOSITION` may violate its archetype. That check is a separate call, and a store does not make it | `K15.30`, `db:H5.26` |
| External terminology codes are carried opaquely and never resolved | `S1.10` |
| The `openehr` crate never executes AQL. `openehr-store`'s bounded executor does, and is **in scope** | `S1.5`, `db:P6.20` |
| An `EHR_ACCESS` may carry no policy at all, and a deployment must not read that as permission | `S1.20`, `X11.24` |

## What happens after a report

1. A fix lands with the requirement written first (`W0.19`) and a test that
   fails without it (`C0.10`).
2. A finding goes in the audit register with evidence, because a gap that is not
   written down reads as a pass (`W0.4`).
3. A new version of all eight crates is published, and
   [`CHANGELOG.md`](CHANGELOG.md) says what it was — plainly, not euphemistically.
4. A **GitHub security advisory** is published on this repository. **Do not rely
   on `cargo audit` to report a vulnerability in these crates**: the RustSec
   advisory database declined the first one submitted (2026-12-08), because the
   crate does not meet its minimum notability criteria
   ([advisory-db#3728](https://github.com/rustsec/advisory-db/pull/3728)). Watch
   this repository's advisories and the changelog.
5. **You are credited** by the name or handle you choose, unless you ask not to
   be.

There is **no bug bounty** and no payment for a report. The project can be
sponsored through the maintainer's personal GitHub Sponsors account, and nothing
is promised in return ([`CONTRIBUTING.md`](CONTRIBUTING.md) says what that is and
is not).

## Known gaps in this project's own security posture

Stated because a security policy that hides its own weaknesses is worse than
none (`W0.3`):

- ~~**Commits and tags are not signed** (`git log --format=%G?` reports
  `N`).~~ Closed, 2026-08-27: this repository's `git config` signs commits
  and tags with an SSH key
  (`SHA256:Ah1MPQNTLGuOy0JwLcU7LbnhSa7cRVqMaDggXwllRXc`), `git log
  --format=%G?` reports `G` from that commit forward, and the key is
  registered as a signing key on **both** remotes — confirmed independently,
  not taken on trust: `gh api repos/openehr-rust/openehr-rust/commits/<sha>`
  reports `verified: true` on GitHub, and GitLab's
  `.../repository/commits/<sha>/signature` reports
  `"verification_status":"verified"` against the same key. See
  [`MAINTAINERS.md`](MAINTAINERS.md#publishing-identities) for both checks in
  full. Every commit before 2026-08-27 is unsigned and stays that way;
  authorship there is attested by each platform's account controls and
  nothing stronger. **Two exceptions since:** commits made from 2026-12-06 to
  2026-12-08 on a second machine are unsigned (`W-30`), and from 2026-12-08
  that machine signs with a second key that AI-assisted sessions can use, so its
  signature is not evidence of the maintainer's review
  ([`MAINTAINERS.md`](MAINTAINERS.md#publishing-identities)).
- ~~**GitHub private vulnerability reporting, Dependabot, and secret scanning
  are all disabled** on the repository, checked 2026-08-26.~~ Closed
  2026-08-26, later the same day: all four settings — private vulnerability
  reporting, Dependabot alerts, automated security fixes, secret scanning —
  are enabled, each verified with a `GET` after the change. ~~Secret scanning
  **push protection** remains off, so a pushed secret is reported rather
  than blocked.~~ Closed 2026-09-06: push protection is enabled, verified
  with a `GET` of `security_and_analysis.secret_scanning_push_protection`
  immediately after the change (`{"status":"enabled"}`), against a
  repository with zero existing secret-scanning alerts at the time — nothing
  currently in the tree was retroactively affected.
- ~~**No dependency licence, ban, or advisory check runs anywhere.**~~ Closed
  2026-09-06: `cargo deny check` and `cargo audit` run as the CI `supply-chain`
  job, against every crate (fuzz crates included — a check run on ten
  and silently skipped on eight would be a guard only as wide as its own
  list, `W-13`). One shared [`deny.toml`](deny.toml) at the repository root,
  since there is no root workspace here for either tool to discover a config
  in automatically. No advisory is currently ignored in `deny.toml` (`ignore = []`):
  the three advisories previously accepted via `loco-rs` were eliminated when
  `openehr-axa` dropped that dependency.
- **No release artefacts are attested.** Publishing
  uses a long-lived crates.io API token from the maintainer's workstation, not
  [Trusted Publishing](https://crates.io/docs/trusted-publishing)'s
  short-lived, OIDC-issued ones — stated policy rather than an oversight:
  [`spec/trusted-publishing/index.md`](spec/trusted-publishing/index.md)
  adopts it once it is production-ready across every forge this repository
  pushes to (GitHub, GitLab, CodeFloe) and every destination it publishes to
  (crates.io), because adopting it for one forge while mirrored to three
  would leave the mirrors' provenance an unanswered question.

  **Narrowed 2026-09-06.** A CycloneDX SBOM per crate is now a documented,
  verified step in [`agents/publishing.md`](agents/publishing.md)'s
  pre-publish checklist (`cargo cyclonedx --format json`, run and read once
  per crate against this tree — 31 components for `openehr` alone). From 0.13.0 the
  files are attached to the GitHub release for the tag, one per crate, resolved
  for `aarch64-apple-darwin` only and not signed. What remains open:
  `cargo auditable` — embedding
  a dependency manifest into a **binary** — has no published artefact yet:
  `openehr-axa` is the one crate here that builds a binary, and although a
  `Containerfile` and `compose.yaml` exist in the repository for local/operator
  builds, no prebuilt container image or release binary is published for
  `cargo auditable` to ship into.
- **The bus factor is one**, and every publishing identity terminates at one
  account ([`MAINTAINERS.md`](MAINTAINERS.md)). A report arriving while the
  maintainer is unavailable will sit until they return.
- **No third party has audited this code**, and the machine gates prove what
  they test rather than correctness ([`AI_STATEMENT.md`](AI_STATEMENT.md) §9).

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
