# Publishing to crates.io

Not normative; `W0.20`–`W0.21` in [`spec/index.md`](../spec/index.md) are.

## Read this first

**A published version is immutable.** It cannot be edited, and yanking does not
change its metadata — a yanked version keeps its `repository`, its description,
and every conformance claim in its documentation.

This has already cost something here. `openehr` 0.1.0 was published on
2026-07-31 carrying `repository = ".../fhir-databases"`, pointing at an unrelated
project. That field is permanent for 0.1.0. The remedy was to publish 0.1.1 and
let it become the version people see, which is what happened — and 0.1.0 is
still there, still pointing at the wrong project, and always will be.

So: **a conformance claim becomes permanent the moment you publish it.** Do not
publish a crate with an open finding against its claims (`W0.21`).

## State today

**`openehr` 0.22.0 was published on 2027-01-01**, from `8c647c4`
([CI run 53140983104](https://github.com/openehr-rust/openehr-rust/actions/runs/53140983104),
80 jobs), with the registry checksum matching the packaged crate. It went first and
alone, because it carries the fix for [`GHSA-xwgc-69hc-425q`](https://github.com/openehr-rust/openehr-rust/security/advisories/GHSA-xwgc-69hc-425q). No publish-age waiver
was used. **Local is 0.22.0 and NOT yet published** for the other seven crates:
each needs the 2-day wait at its dependency level, or a waiver. No `v0.22.0` tag,
GitHub release or SBOM exists yet.

**Published 2026-12-29.** All eight publishable crates are live at **0.21.0** on crates.io.
The registry returned 0.21.0 as the maximum version and a verified archive
checksum for each crate. docs.rs built all eight (`doc_status: true`, read
2026-12-30). Eight CycloneDX SBOMs (`--target all`, local paths scrubbed) and
three Winget manifests are attached to the
[`v0.21.0` GitHub release](https://github.com/openehr-rust/openehr-rust/releases/tag/v0.21.0).
All eight came from `1fbf19f`
([CI run 52612461616](https://github.com/openehr-rust/openehr-rust/actions/runs/52612461616)),
the seven after `openehr` under the [publish-age waiver](../spec/audit.md#publish-age-waivers).
A minor release: see the [changelog](../CHANGELOG.md).

**Published 2026-12-27.** All eight publishable crates went live at **0.20.1** on crates.io.
The registry returned 0.20.1 as the maximum version and the expected archive
checksum for each crate. docs.rs built all eight successfully.
All eight came from `8d6efd5`
([CI run 52096065399](https://github.com/openehr-rust/openehr-rust/actions/runs/52096065399))
under the [publish-age waiver](../spec/audit.md#publish-age-waivers).
See the [changelog](../CHANGELOG.md) for the patch details.

**Published 2026-12-25.** All eight publishable crates went live at **0.20.0**
on crates.io. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `154ef32`
(CI run 51790491073, 75 of 75 green), the seven after `openehr` under a publish-age
waiver ([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release:
what changed is in [`CHANGELOG.md`](../CHANGELOG.md).

**Published 2026-12-24.** All eight publishable crates went live at 0.19.0
on crates.io. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `f1f908c`
(CI run 51677223450, green), the seven after `openehr` under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release: what
changed is in [`CHANGELOG.md`](../CHANGELOG.md).

**crates.io limits how fast one account publishes**: a burst of 30 updates, then
one a minute, counted over every crate the account owns. An attempt it refuses
can use up the minute it waited for. Other batches were running on the same
account during this release, and retries at arbitrary moments were all refused.
Trying once just after each refill, the time the refusal gives, succeeded at the
first try for all seven.

**Published 2026-12-24.** All eight publishable crates went live at 0.18.0
on crates.io. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `de45d03`
(CI run 51628750958, 75 of 75 green). `openehr` went first, at 16:59 UTC, and
needed no waiver; the other seven followed at 20:16 UTC under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release: the
breaking changes are listed at the top of its entry in
[`CHANGELOG.md`](../CHANGELOG.md).

**`main` was ahead of the release when the last seven went out.** The tag
`v0.18.0` is on `de45d03`, the published tree, not on the commit that finished
these records. `lib:A-177`–`lib:A-182` are not fixed in 0.18.0.

**Published 2026-12-24.** All eight publishable crates went live at 0.17.0
on crates.io. Verified against the registry API:
`max_version` and archive checksum for all eight; docs.rs built all eight
(`doc_status: true`, read 2026-12-24). All went out from `a41a381`
(CI run 51463413934, 96 of 96 green) under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release: the
breaking changes are listed at the top of its entry in
[`CHANGELOG.md`](../CHANGELOG.md).

**Published 2026-12-16.** All eight publishable crates went live at 0.16.0. Verified against the registry API:
`max_version` and archive checksum for all eight; docs.rs built all eight
(`doc_status: true`, read 2026-12-16). All went out from `28a699a`
(CI run 49678934068, 70 of 70 green on its second attempt: the first failed one
SQLite concurrency test on an overloaded runner, see `tasks.md`) under a
publish-age waiver ([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*).
A minor release: paths reach the whole record (`lib:A-136`–`lib:A-147`), public
signatures changed (`lib:A-103`, `lib:A-116`), `validate()` is stricter, a
store error no longer echoes stored content (`db:D-54`), and every crate requires
`serde_json` 1.0.149 (`spec/audit.md` W-32).

**Published 2026-12-10.** All eight publishable crates went live at 0.15.0. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `1411e3e`
(CI run 48276075468, green) under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release:
an object naming a member twice is refused (`lib:J9.16`), reading a document
keeps attributes it used to drop (`lib:A-101`), and `validate()` is stricter
(`lib:A-102`, `lib:A-105`).

**Published 2026-12-08.** All eight publishable crates are live at **0.14.0**
on crates.io. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `16943fc`
(CI run 47979453304, 62 of 62 green) under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A minor release:
`openehr_store::Store` gained a required method (`db:H5.25`).

**Published 2026-12-07.** All eight publishable crates went live at 0.13.1. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `1ed479c`
(CI run 47885936775, 62 of 62 green) under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). It fixes `lib:A-98`
and `lib:A-99`, and is a patch by the maintainer's choice so that `cargo update`
carries the fix, although archetype nesting deeper than 64 is now refused.

**Published 2026-12-05.** All eight publishable crates went live at 0.13.0. Verified against the registry API:
`max_version` and archive checksum for all eight. All went out from `44bec6e`
(CI run 47520668772, 62 of 62 green) under a publish-age waiver
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). 0.13.0 carries the
2026-12 audit remediation (`CHANGELOG.md`): writes that used to be accepted are
now refused and a public function changed its signature, hence minor.

**Published 2026-12-03.** All eight publishable crates are live at **0.12.0**
on crates.io. Verified against the registry API,
`max_version` for all eight. 0.12.0 carries the 2026-11/12 remediation work
(`CHANGELOG.md`): inputs that used to be accepted are now refused and public
enums gained variants, hence minor.

`openehr` went out from `1fa7aa7` (CI run 47183521142, 60 of 60 green); the
other seven from `bc9a2d2` (run 47189642955, 60 of 60 green), whose difference
is documentation outside the packages. `openehr-store` was first refused:
`openehr` 0.12.0 was younger than the maintainer's 2-day
`global-min-publish-age`, which applies to this repository's own crates too. The
maintainer approved an exception for this release
([`spec/audit.md`](../spec/audit.md), *Publish-age waivers*). A future release
needs the same decision, or a 2-day wait at each dependency level.

**0.11.0 is partial.** Only `openehr` 0.11.0 reached crates.io (2026-11-17,
read from the registry on 2026-12-03); the other seven never did and went from
0.10.0 straight to 0.12.0. This file said "NOT yet published" for all eight until that read.

**Published 2026-10-16.** All eight publishable crates are live at **0.10.0**
on crates.io, in the order below; the bump is breaking (`lib:A-63`, `lib:A-69`,
`lib:A-71`), hence 0.10.0 and not 0.9.1. CI ran green on `ef518c6`'s successor
(55 jobs, run 38901350949) before publishing. Verified against the registry.

**Previously, 2026-09-02:** all eight crates were live at **0.9.0**
on crates.io, in the order below, and local matches published. Verified
against the registry API rather than read off `cargo publish`'s output —
`max_version` for all eight, queried individually.

**0.9.0 shipped over two breaking API changes, decided rather than
deferred again.** `CObject::occurrences()` now returns
`Option<&MultiplicityInterval>`, not `&MultiplicityInterval` — the four
existing `C_OBJECT` variants are unaffected and always return `Some`, but the
signature itself changes for every caller. `CPrimitive::TerminologyCode` no
longer has a `code_list` field. Both are breaking source changes to API
`openehr` 0.7.0/0.8.0 already shipped, so this is a minor bump, `0.8.0` to
`0.9.0`, the same reasoning `0.6.0` and `0.4.0` already gave for their own
breaking changes within `0.x`. See `CHANGELOG.md`'s `## 0.9.0` entry and
`openehr/spec/audit.md` **A-54**/**A-55** for what changed and why each one
was decided now rather than left open again.

**One real defect found preparing this release, and fixed before the cut:**
`adl_lexer::Lexer::skip_parenthesised` put a side-effecting token read
inside `debug_assert!`, which does not evaluate its argument in a release
build — every ADL header with a `meta_data` clause failed to parse in any
release-profile build, silently, since the header readers were first added.
Invisible to `cargo test` (always `dev` profile); caught by
`cargo bench --benches -- --test` (release profile) while running this
file's own "before publishing anything" checklist. See
`openehr/spec/audit.md` **A-57**. The gate earned its keep again.

**CI ran green on `bb05f26`, the commit that cut it, before publishing.**
All 32 jobs succeeded — `run 33609761205`, read via `gh run view`, not
assumed from the push alone. That commit carries the version bump, the
changelog, and the `debug_assert!` fix above together.

**0.7.2 went out ahead of this file's process** (2026-08-26): the versions
were bumped and the eight crates published before the inter-crate pins, this
file's staged state, `CITATION.cff`, or the changelog moved, and before the
description shape was final. What 0.7.2 carries — immutably — is the notice
verbatim in every `description` but not the canonical three-part shape: the
closing "This project is an independent work." sentence is absent from all
eight, and `openehr-mysql`'s runs "DDL" straight into "openEHR®" with no
full stop. 0.7.3 is the remedy, exactly as 0.1.1 was for 0.1.0's wrong
`repository`.

**0.8.0 is the MSRV release.** `RV6` forbids raising the floor as a patch, so
this went out as a minor bump, 0.7.4 to 0.8.0, over a change that touched no
public API — `rust-version` in eighteen manifests, `spec/rust-msrv-n-minus-2/
index.md` replacing the N−3 document, and the `msrv` CI job's own derivation.
CI ran green on `29fd23f`, the commit that cut it, before publishing —
`cargo +1.96 test --all-features` had already been run for real across all
ten buildable crates in that same change, not only declared.

**The gate earned its keep again on 0.7.0, and harder.** CI on `4f6e418` — the
commit that cut it — went **red**: the `mutants` job reported **43 of 147
mutants surviving**, every one of them in the new `openehr::am` module. Nearly
all were accessors no test asserted, so `CAttribute::rm_attribute_name` could
have returned `""` and the suite stayed green. Four were logic, and one of those
would have refused **every archetype whose children exactly fill their
container** — two mandatory elements under a `0..2` container, which is what a
blood pressure looks like. Three tests later, `10ef34d` ran 32 jobs green and
0.7.0 went out from there. A published version is immutable; that defect would
have been.

**The gate earned its keep on this one.** CI on the commit before the bump
**failed**: the `mutants` job caught `DvQuantity::accuracy_real -> None`
surviving — an accessor added with the `Real` migration that nothing called.
Every other check was green, including `real.rs` mutating clean, because
`real.rs` was the file chosen by hand and `quantity.rs` was where the migration
landed. Without the gate that would have gone to crates.io, where it is
immutable.

Two releases went out on this date, 0.4.0 and 0.5.0, each after CI ran green on
the commit that carried it — `adcfaae` and `adc0e4b`. That gate is not a
formality: the run before 0.4.0's was **red**, and reading it is what produced
`lib:A-37`.

> **The gate that held 0.4.0, kept as the record of why.** CI ran green on
> **`adcfaae`**: 28 jobs succeeded and one — `mutants` — was skipped because it
> is pull-request only. 0.4.0 went out after that run and not before.
>
> The gate said: do not publish until the `msrv` job, the `bench` jobs, the two
> new fuzz matrix rows, the tenth crate in the `test` matrix, and the rewritten
> `layering` and `claims` guards had all actually run. They have now, all of
> them, together. `W0.11` is the rule that a committed workflow is not a working
> one, and a published version is immutable — 0.4.0's documentation describes
> those checks, so their first green run had to precede it.
>
> The run before it, `decd78b`, was **red**: `fuzz / openehr` had been failing
> since 2026-08-04 (`lib:A-37`) and `test / openehr-axa` failed a lint that
> only fires under `RUSTFLAGS="-D warnings"`. Both are fixed in `adcfaae`.

| Crate | crates.io | Local |
| --- | --- | --- |
| `openehr` | 0.1.0, 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.11.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0**, **0.22.0** | 0.22.0 |
| `openehr-store` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-sqlite` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-postgresql` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-mysql` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-mariadb` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-mssql` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |
| `openehr-oracle` | 0.1.1, 0.2.0, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2, 0.7.3, 0.7.4, **0.8.0**, **0.9.0**, **0.10.0**, **0.12.0**, **0.13.0**, **0.13.1**, **0.14.0**, **0.15.0**, **0.16.0**, **0.17.0**, **0.18.0**, **0.19.0**, **0.20.0**, **0.20.1**, **0.21.0** | 0.22.0 |

`openehr-axa`, `openehr-assets`, and the eight fuzz crates are `publish = false`
and are not on crates.io. `openehr-axa`'s own version moves in lockstep with
the published crates for consistency (0.22.0 locally) even though it is never
itself published.

This table was wrong until 2026-08-02, and again briefly during the 0.3.0
bump — it said seven of the eight were "not published" and that the next
version was 0.1.1, long after 0.2.0 had gone out, in the file that exists to
stop a bad publish. If this row disagrees with `git log` or with crates.io
itself, trust those, not this file.

## What 0.3.0 changed, for anyone still on 0.2.0

Published and local agree again as of 2026-08-04. This section is now a
historical record of what the 0.3.0 release changed, kept for anyone
upgrading from a published 0.2.0 — catalogued in full in
[`CHANGELOG.md`](../CHANGELOG.md), summarised here for the decision it drove:

| Change | Why it breaks |
| --- | --- |
| `SCHEMA_VERSION` exists, and is `5` | Did not exist at 0.2.0. Version 5 makes branch-position columns non-null so the unique tree-position index is effective (`db:D-17`). A database written by published 0.2.0 records **no** version, and `install()` refuses a populated database with none rather than guessing (`db:O10.16`). |
| `ColTy::Json` moved off `jsonb` and MySQL `JSON` | `db:M3.43`, from `db:D-08`. A PostgreSQL or MySQL database created by 0.2.0 has a column of the wrong type, and its stored bytes are already normalised — reordered keys, and on MySQL `1.10` rewritten as `1.1`. |
| Nine chain columns on `openehr_version` | `db:D-07`. Absent at 0.2.0. |
| `ColTy::Digest` added | `ColTy` is deliberately not `#[non_exhaustive]`, so this breaks any external `Dialect` implementation at compile time — by design. |
| `OriginalVersion::new` refuses what it accepted | `lib:A-23`. A first version naming a predecessor, or a successor naming none, now fails to construct. |
| `Date`/`Time`/`DateTime`/`Duration` lost `PartialOrd`/`Ord` | `lib:A-32`. `Eq` on these was lexical while `PartialOrd` was semantic, contradicting the standard library's requirement that the two agree. `<`, `.partial_cmp()`, `.min()`/`.max()`, `sort()` on these four types no longer compile; call the new `.semantic_cmp()` instead. Did not touch `DvDate`/`DvTime`/`DvDateTime`/`DvDuration` at 0.3.0, whose own `PartialOrd` was unchanged **then**. That is history: `lib:A-35` removed `PartialOrd` from those four and from every other `DV_ORDERED` after 0.3.0 — see `CHANGELOG.md` under *Unreleased*. |

That is why the release was **0.3.0**, not 0.2.1: cargo treats `0.2.x` as
compatible with `0.2.0`, and shipping any of the above as a patch would have
broken a dependent on `cargo update`.

**There is no migration for the schema change and there will not be one before
1.0** (`db:O10.14`). A deployment on published 0.2.0 exports, recreates, and
reloads. Say that in the release notes rather than leaving it to be discovered.

## Tagging

Use a signed, annotated `v<version>` tag on the exact commit that passed CI
and supplied the crate archives. The binary release workflow verifies the
signature and builds the tagged source (`W0.44`). For example, `v0.20.0`
points at `154ef32` and `v0.20.1` at `8d6efd5`. Earlier instructions pointed
at the later commit recording publication, which differs from the commit
identified by Cargo in each archive.

`v0.2.0` established both the name and the placement. `openehr-v0.3.0` then used
a per-crate name that was never continued — these eight crates are versioned in
lockstep and released together, so one tag per release is right and a per-crate
scheme would need eight. `v0.3.0` was added later as an alias at the same
commit; `openehr-v0.3.0` is left in place, because a published tag somebody may
have fetched is not worth deleting to tidy a name.

**0.4.0 and 0.5.0 went out untagged** and were tagged the following day, after
the question "are you tracking tasks" prompted a look at what had been missed.
Tag as part of publishing, not after it — a tag added later points at the right
commit only because the history was still legible.

When recording publication, update the three audit registers for the fixes
the release carries (`W-35`). Set `V` to the published version and
`COMMIT` to the verified source revision.

```sh
git tag -s "v$V" "$COMMIT" -m "openEHR crates $V"
git -c gpg.ssh.allowedSignersFile=allowed_signers verify-tag "v$V"
git push origin "refs/tags/v$V"
```

## Order

Dependencies must exist on crates.io before the crates that depend on them. Path
dependencies here all carry a `version`, so cargo will look them up.

```
1. openehr
2. openehr-store          (depends on openehr)
3. openehr-postgresql  ┐
   openehr-mysql       │  (depend on openehr + openehr-store;
   openehr-mariadb     │   independent of each other)
   openehr-mssql       │
   openehr-oracle      ┘
4. openehr-sqlite         (dev-depends on all five above)
```

`openehr-sqlite` is last because its **dev-dependencies** name the other five
engine crates with versions, for the cross-dialect comparison. Dev-dependencies
are stripped from the published package's resolution, but `cargo publish`
verifies the package builds — including its tests — so the five must be
resolvable. Publish them first and the ordering problem disappears; there is no
cycle.

**This ordering is not advisory — cargo enforces it.** Publish out of order and
a dependent fails with:

```
error: failed to prepare local package for uploading
Caused by:
  failed to select a version for the requirement `openehr = "^0.3.0"`
  candidate versions found which didn't match: 0.2.0
```

That was the actual state through most of 2026-08-01: only `openehr` packaged
successfully, and the other seven waited on it. Each crate becomes packageable
as soon as its dependencies are published — which is what happened on
2026-08-04, in this file's documented order. Do not "fix" the error by
loosening a version requirement to `0.2` — that would let a crate resolve
against an older *published* version rather than the local path, so the
workspace would test something other than what it ships.

Allow a minute between publishes for the index to update.

## Before publishing anything

A version change touches every crate's `Cargo.lock` (the path dependencies
record the new version). Run `bin/check-locks` first: `cargo metadata
--no-deps` passes over a stale lock, and six fuzz locks were stale at 0.11.0.

```sh
bin/check-crates openehr openehr-store openehr-postgresql openehr-mysql \
  openehr-mariadb openehr-mssql openehr-oracle openehr-sqlite
```

Then, per crate:

```sh
cd <crate>
cargo package --list          # what actually ships
cargo publish --dry-run
```

`cargo package --list` is worth reading rather than skimming. Confirm the `spec/`
directory ships if the crate's docs cite it — `openehr`'s rustdoc cites
`spec/01-scope.md`, and a link into a file that is not in the package is a
dangling reference for everyone reading on docs.rs.

Verified 2026-08-04: `openehr` packages 67 files including all 18 `spec/*.md`
and its five examples, so those citations resolve. `openehr-store` cites
`spec/conformance.md`, which likewise ships.

**A CycloneDX SBOM, per crate, generated fresh at publish time — not
committed between releases, since it would go stale the moment a dependency
does:**

```sh
cd <crate>
cargo cyclonedx --format json --target all    # writes <crate>.cdx.json
```

**`--target all` is needed.** Without it the file lists what the crate needs on
the machine that ran the command. The files first attached to 0.17.0 were made
that way on macOS and left out 31 of `openehr-postgresql`'s 148 components.
They were replaced on 2026-12-24.

**The file names local paths.** `cargo cyclonedx` 0.5.10 writes the checkout's
absolute path, so the home directory, into `bom-ref` and `purl`. Replace the
repository root with `/openehr-rust` and search the result before attaching it.
First attached at 0.13.0, to the `v0.13.0` GitHub release.

Verified 2026-09-06: run against `openehr`, produces a valid CycloneDX 1.3
document naming 31 components. `SECURITY.md`'s "no SBOM is published" line
tracks this; until a release actually carries one, the gap is narrowed, not
closed — attach the file to the tag's GitHub release (there being no
release-artefact mechanism here beyond a git tag and the crates.io upload
itself) the first time this checklist runs for real, and record where it
ended up.

## Checks specific to this repository

- **`repository` points at `openehr-rust/openehr-rust`.** All eight were wrong
  until 2026-08-01.
- **The conformance level in the README and crate docs is the earned one.** Not
  the neighbouring crate's. This is what `openehr-mariadb` got wrong, and
  publishing it then would have put a false claim on crates.io permanently.
- **No crate claims CI results it does not have.** Read the last CI
  run; the conformance matrix says which crates may claim **Verified**.
- **Version numbers agree** between a crate's `version` and the `version` its
  siblings depend on. A mismatch resolves to a published crate rather than the
  local path, which is how a workspace silently tests something other than what
  it ships.
- **The licence expression is the full seven** (`W0.22`), identical in all eight
  manifests, and `LICENSE.md` is the crate's only licence file (`W0.23`):

  ```
  MIT OR Apache-2.0 OR BSD-3-Clause OR GPL-2.0-only OR GPL-3.0-only OR OGL-UK-3.0 OR CC-BY-SA-4.0
  ```

  crates.io validates this as an SPDX expression and displays it on the crate
  page, so a subset published here understates the grant permanently for that
  version.

## Publishing

```sh
cd <crate>
cargo publish
```

Requires `cargo login` with a token from <https://crates.io/settings/tokens>.
No CI publish workflow exists — publishing is this manual step, from the
maintainer's own machine, on purpose (`spec/trusted-publishing/index.md`, and
see the section below).

**Governance change, 2026-09-02: Claude is enabled to run `cargo publish`.**
"The maintainer's own machine" now includes a Claude Code session running on
it, invoked by the maintainer, under the same already-authenticated
`cargo login` session — not a separate identity, not a new token, not CI.
The token, the accountability, and the crates.io owner account are
unchanged and remain the maintainer's alone; what changes is who is allowed
to type the command on that machine. This does **not** relax anything else
in this file: every check below — CI green on the commit being published,
`cargo package --list` read rather than skimmed, the conformance-level and
licence checks, `W0.21`'s rule against publishing over an open finding
against a crate's own claims — still applies in full, and a Claude Code
session runs it in full rather than treating the grant as licence to skip
steps a human would not skip. See `MAINTAINERS.md`'s publishing-identities
table for the same change recorded there.

**Governance change, 2026-09-02, same day: Claude may also determine that a
specific release is ready — not merely execute the command once told to.**
Given a prepared release candidate (a cut commit with the version bump and
changelog), Claude Code may run this file's own checklist itself — `cargo
test`/`cargo clippy` clean, CI actually read and green on the exact commit,
`cargo package --list` inspected, no open finding against the crate's own
claims (`W0.21`) — and, if every item passes, treat that as the readiness
determination and proceed to publish, without a separate go-ahead for that
specific determination. This is checking a candidate against the checklist
this file already writes down, not discretion beyond it: every item is the
same one a human running this process would check, in the same order, and a
maintainer re-running it gets the same answer. What this does not change:
Claude does not decide *to prepare* a release, does not choose what changes
go into one or what version they call for (`CHANGELOG.md`/the manifests
carry that, authored and reviewed like any other change), and does not
relax any single item in the checklist to force a "ready" result — the
0.9.0 release itself is the worked example: the benchmarks job failure was
not waved through, it was chased to `A-57` and fixed before the checklist
was declared passed. See `AI_STATEMENT.md` §4/§8 and
`GOVERNANCE.md`#machines-do-not-decide for the full carve-out.

After the first publish of a crate, add the other owners:

```sh
cargo owner --add <user-or-team>
```

### Trusted Publishing — not yet, and the condition that changes it

[Trusted Publishing](https://crates.io/docs/trusted-publishing) replaces a
long-lived API token with a short-lived one that crates.io issues per run,
after verifying — via OpenID Connect — that the workflow requesting it really
is this repository's CI, on this branch. It removes the token row from
`MAINTAINERS.md`'s publishing-identities table entirely: there is nothing
long-lived to leak, rotate, or reissue.

**Not adopted here, and not because it is a bad idea.** This repository's own
stated policy (`spec/trusted-publishing/index.md`) is to adopt Trusted
Publishing once it is production-ready **across every forge this repository
actually pushes to** — GitHub.com, GitLab.com, and CodeFloe.com, all three
real remotes today (`MAINTAINERS.md`) — **and across every destination it
actually publishes to**, which for this repository is crates.io. Adopting it
for one forge while the repository is mirrored to three would make the
mirrors' provenance a second-class question nobody had answered, which is
exactly the kind of undeclared departure `db:C0.16` calls a defect elsewhere
in this tree.

When the condition is met, the change here is small and mechanical, not a
redesign: a `publish.yml` workflow using each registry's OIDC action, the
`cargo publish` step above moves into it, and `MAINTAINERS.md`'s token row is
deleted rather than amended. Revisit this section when it happens; until
then, `cargo publish` from a workstation, exactly as documented above, is the
whole publishing surface.

## After

- **Update [`CITATION.cff`](../CITATION.cff)**: `version` and `date-released`.
  Nothing checks it — `scripts/check-docs.py` reads Markdown, and a `.cff` is
  not Markdown — so it is the one restatement of the version with no guard
  behind it. `W-10` was five files stating a version and one of them being
  updated; this is the sixth file, and this line is the only thing standing
  between it and the same finding.
- Check <https://docs.rs/<crate>> built. A docs.rs failure is usually a doctest
  or an intra-doc link that resolves locally and not in isolation.
- Verify the [signed tag](#tagging) on the published commit.
- If you find a bad claim after publishing, **do not yank silently**. Record it
  in [`spec/audit.md`](../spec/audit.md), fix it, and publish a new version. A
  yank removes the version from resolution and leaves the claim readable.
