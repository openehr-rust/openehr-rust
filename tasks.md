# Tasks

Triaged backlog for taking this repository from "honest library and embeddable
store" to something a professional can put in front of patient data. Rationale
and workstreams live in [`plan.md`](plan.md). A `[x]` here means the work is
**verified done**, not intended — check items off in the same change that
completes them, with the evidence named.

**This file is not engineering status.** Capability is read from
[`openehr/spec/conformance-matrix.md`](openehr/spec/conformance-matrix.md) and
[`spec/databases/conformance-matrix.md`](spec/databases/conformance-matrix.md);
open engineering findings live in the three audit registers
(`spec/audit.md`, `openehr/spec/audit.md`, `spec/databases/audit.md`). Nothing
here speaks for the matrices, and a task that adds capability starts with a
requirement (`W0.19`), never with code.

**Rewritten 2026-09-03** against the FerroEHR announcement thread on the openEHR
Discourse — [*FerroEHR – a new Rust-based openEHR CDR, looking for
testers*](https://discourse.openehr.org/t/ferroehr-a-new-rust-based-openehr-cdr-looking-for-testers/17230),
21 posts, 2026-08-24 to 08-27, read in full — because that thread is the
clearest available record of what openEHR's implementers, SEC members, and
integrators actually inspect when a new Rust implementation appears. The
earlier version of this file (the professionalization checklist, nearly all
`[x]`) is condensed into §Done below; its full evidence text is in
`git show 4761700:tasks.md` (its last revision, 2026-08-30) and, restated, in
`plan.md`, `SECURITY.md`, `MAINTAINERS.md`, and `NEWS.md`.

## Handoff — 2026-12-29, `review-container-and-backlog`

Resume from signed commit `dfc96778b5df` (`lib:A-189`). The branch is local.
The library tests, Clippy, rustdoc, coverage, documentation, and site checks
passed. All 2,029 external verdicts matched the baseline. The 267 merge
reports were unchanged ([run 22](openehr/spec/corpus.md)). The regression
tests in `openehr/tests/archetype_flattening.rs` exercise the new behavior.

- [x] **Run mutation testing on the latest implementation before merging.**
      The deferred run through `1f9a116` caught all 33 viable mutants. Host
      load delayed the next run. Ran 2026-12-29 on `1f9a116..dfc96778b5df`
      (`openehr/src`): 24 mutants tested, 19 caught, 5 unviable, 0 missed,
      0 timed out. Recorded under the recurring mutation task below.

- [x] **Continue flattening** (`lib:K15.11`, `lib:K15.43`). Start with
      `update_references` in `openehr/src/am/flatten.rs`. A live reference
      to an excluded target containing another reference is still refused.
      Cover a resolvable nested target, a missing target, and a cycle before
      relaxing that refusal. Keep ambiguous replacements and explicit
      retargeting separate. The two `CLUSTER.move` fixtures redirect to
      other siblings, outside ADL 2 §9.5.6.
      *Done 2026-12-29:* `expand_excluded` and `resolve_nested_proxies`
      preserve nested references inside excluded targets, follow unique
      redefinitions, expand chained locally counted references recursively,
      and refuse missing/ambiguous nested targets and direct or mutual cycles.
      Verified with `bin/check-crates openehr`, `bin/test-coverage openehr`
      (100.00% lines and functions), `python3 scripts/check-corpora.py`
      (2,029 external files), and `cargo mutants --in-diff` (10 mutants:
      8 caught, 2 unviable, 0 missed).

## What the thread says a professional checks

Each row records the gap at intake. The dated tasks below track subsequent work.

| Checked by the community | Thread | At intake |
| --- | --- | --- |
| **Conformance that is not self-graded**: a machine-readable catalogue, every case citing the spec section, negative twins for every refusal, cross-run against EHRbase, a bring-your-own-server runner, a public ambiguities register | #15 (Haarbrandt, SEC), #16 | A conformance *ladder* and two matrices, self-checked counts, three audit registers — strong on honesty, but no external corpus has ever been run through this code, no test cites a spec section by id, and `db:D-11` says 144 of 221 database requirements have never been assessed at all |
| **Which spec generation, pinned where**: RM/BASE/LANG releases coupled as openEHR publishes them; a `stable` profile refusing surfaces the released specs do not define | #7 (Iancu, SEC), #8 | Release targets exist per requirement (`S1.16`, `K15.2`) and terminology provenance is recorded to the file and date, but there is no one table of every specification release this tree is transcribed from |
| **Lifecycle edge cases**: `is_modifiable` toggled inside one contribution | #5, #6 | **Done at the `Store` level, 2026-09-12** (`db:H5.17`): `SqliteStore::commit_composition` refuses content while deactivated and admits it again once reactivated, even later in the same contribution. `openehr-axa`'s `GET …/ehr_status` HTTP endpoints are done the same day; `PUT` waits on the `POST /ehr` request-shape fix below |
| **Performance**, with an outsider offering to rerun the numbers | #4, #14 | Benchmarks exist and are run-never-gated (`W0.35`); no store commit latency or HTTP round-trip has ever been published |
| **Runs in sixty seconds**: `podman compose up`, a Codespace, a hosted sandbox with Swagger, and a *correct* quickstart | #9, #10, #11, #13, #21 | `Containerfile`, compose file, and devcontainer exist and are verified (`curl /openehr/v1/metadata` → 200); no OpenAPI document yet, and `openehr-axa` is still `publish = false`, SQLite-only |
| **A REST surface tools can talk to**: ITS-REST 1.1.0, AQL over HTTP, templates, EHR_STATUS, an admin scheme — openEHR Explorer added FerroEHR as a server type within three days | #1, #21 | EHR and EHR_STATUS, contribution, composition commit/read/history/vread, one index search, a bounded `/query/aql`, and OPT 1.4 templates listed, read and added. `DELETE` answers `501`, there is no admin scheme, and no client has been tried |
| **AQL that executes** | #1 | AQL is parsed and statically checked and **not executed** — a deliberate rule (`S1.5`, reaffirmed `K15.29`) that a CDR reader will read as the headline gap |
| **Templates**: OPT 1.4, ADL 2.4, WebTemplate, FLAT/STRUCTURED, validated at upload | #1 | AOM2 types, `am::validate`, whole ADL 2 files, template expansion, and OPT 1.4 read into OPT2 (`K15.49`–`K15.53`), which reads 71 of EHRbase's 75 test templates. The service checks compositions against them at commit and takes uploads. No WebTemplate or FLAT |
| **Strict readers and typed errors**: undeclared/duplicate JSON keys refused, every error naming path and rule | #1, #21 | Constructors validate and `validate()` runs on JSON ingress (`lib:A-23`); duplicate keys **are** already refused (`serde`'s own derived behavior, unconditionally). Undeclared keys are not — and a stated posture already exists, the opposite way: `J9.9` requires ignoring them, deliberately, for forward compatibility with future openEHR minor releases |
| **One edition, security included**: RBAC/ABAC, ATNA audit, multi-tenancy all in the open-source build | #18 | Tamper-evident audit chain, PHI redaction, PASETO auth; no RBAC, no read audit at the store (`db:D-04`), no SBOM, no TLS statement |
| **Upstreaming spec defects** — SEC asked for the 228 inconsistencies rather than let them be discarded | #18, #19 | This repository adjudicates spec silences inside its audit registers and has reported none of them upstream |
| **Transparent AI disclosure** — praised first, before anything technical | #2, #7, #19 | `AI_STATEMENT.md` exists and is candid; keep it that way |

## Triage

**P0** — this week; credibility and the outreach date. **P1** — the
capabilities a CDR reader looks for first; each begins with a requirement.
**P2** — operability and evidence. **P3** — larger scope or awaiting a
decision. Size: S (hours), M (days), L (weeks), XL (a track).

### Audit intake 2026-12-26 and follow-up code review

Numbers refer to the [audit of `0f9f78e`](docs/audits/2026-12-26.md).
The review also compared changes on `main` from 13–26 December. A check
marks a code or documentation correction. Release evidence that still needs
an external system is listed separately below.

**P0 — data loss and disclosure**

- [x] **01. Require a persistent SQLite file.** Reject temporary and memory
      databases in service startup and preflight. Verify that a normal file
      keeps a record across restarts (`db:PR12.24`, `FC7`).
- [x] **02. Keep rejected values out of JSON diagnostics.** Use fixed parser
      categories and positions. Test embedded quotes, backticks and unquoted
      values through the library, both check formats and canonical output
      (`lib:X11.7`, `FC5`).

**P1 — missing checks and overstated evidence**

- [x] **03. Run the service preflight regardless of flag order.** With no
      verification key, both `check -e test` and `-e test check` must fail.
- [x] **04. Audit authenticated searches that fail argument extraction.**
      Assert one refusal record for a missing filter and for a malformed count.
- [x] **05. Exercise contribution deletion in every live schema check.**
      Check both seeded rows survive and distinguish trigger and foreign-key refusals.
- [x] **06. Check client exit status on both DDL runs.** Simulate lost
      connections and SQL errors on each engine before crediting idempotence.
- [x] **07. Include every buildable crate in mutation testing.** Derive
      membership and test that a diff in each dialect reaches the job.
- [x] **08. Block known exploited vulnerabilities independently of severity
      and fix status.** Check SBOM package identities against the build.
- [x] **09. Enforce container verification policy on the verifier itself.**
      Check rootless operation, runtime constraints and graceful shutdown.
- [x] **10. Tie the release tag to the verified image digest.** Check the
      signed archive, loaded image and version tag. Add a separate restore
      job that takes trust material from outside the bundle.
- [x] **11. Select both native Windows smoke tests.** The packaging script
      now requires a matching host and runs each packaged executable. The
      selection self-test covers x64 and both ARM64 host names.
- [x] **12. Correct Homebrew availability.** The guide and specification now
      describe a planned distribution channel. The public formula was
      unavailable to the reviewer on 27 December (GitHub API 404).

**P2 — edge cases and maintenance**

- [x] **13. Refuse a directory cycle with no archetypes.** Test the same
      tree with one file and require exactly one verdict.
- [x] **14. Handle non-Unicode AQL arguments without panicking.** Test the
      executable with invalid bytes and require exit 2 on unreadable input.
- [x] **15. Derive the dialect comparison set from the tree.** Prove the
      guard detects an engine missing from both manual lists.
- [x] **16. Exclude inline test modules from production coverage.** Annotate
      the four modules in the report and check all buildable crates for
      missing exclusions in `scripts/check-docs.py`.
- [x] **17. Correct publication, build, benchmark and CI trigger claims.**
      Extend the documentation checks to catch the missed phrasings.
- [x] **Share path metadata access.** Use `Node::locatable` for the node id,
      archetype details and name in `openehr/src/path.rs`. Retain exhaustive
      checks for new variants and test all locatable kinds.
- [x] **Resolve AQL filter and sort paths once.** Return the scalar and
      temporal metadata together in `openehr-store/src/aql.rs`. Test both
      path spellings, missing and repeated matches, and temporal ordering.
- [x] **Restore fuzz executions per target.** `3453f8a` corrected `6cd9580`
      on 2026-12-24. `bin/fuzz-targets` defaults to two jobs and records
      the execution ratios measured on both runners.

**Local verification on 27 December**

- Rust 1.99 on Linux passed formatting, tests and Clippy with warnings
  denied in each buildable workspace, including a separate server rerun.
  Across the final runs 1,872 tests passed and 83 were ignored.
- The schema probes passed on all five servers. PostgreSQL used the
  full script. For the others, existing DDL binaries produced SQL identical
  to the committed assets after the generated header. The probes used that
  output directly. Oracle used a temporary memory volume.
- Nightly Linux LCOV with library tests and only the four attributes
  toggled counted 144 then 107 lines in `openehr-aql/src/bind.rs` and
  1,088 then 983 in `openehr-postgresql/src/store.rs`. The four modules
  had contributed 17 functions to those reports. This comparison measures
  the exclusions only.
- Rootless Podman on ARM64 built the service and rebuilt it offline with
  host-backed build directories. Cargo audit and deny passed. Trivy
  accounted for all 233 package identities including the root application.
  The signed archive restored locally with a separate test trust file.
  The service shut down cleanly and retained the test record.
  A temporary tag matched the signed identity and an unrelated image failed
  the same check. That local test used a disposable signing key.

**Release verification and handoff on 27 December**

- [x] **10.** [CI run 52096065399](https://github.com/openehr-rust/openehr-rust/actions/runs/52096065399)
      restored the signed archive and smoke-tested it on a fresh runner
      with a separately supplied CI public key. The image ID was
      `5b6edbc6cad2b2a9586a9eebe7aba696f585139c00be21881f944e1f09399158`.
      Both runners loaded the signed manifest with digest
      `sha256:8ccf7076ba156484512a55cda805fa13cbefbd855af7284a3d15e41f4d0154d9`.
- [x] **11.** All four Windows tools ran on
      [x64](https://github.com/openehr-rust/openehr-rust/actions/runs/52107055926/job/161121345621)
      and [ARM64](https://github.com/openehr-rust/openehr-rust/actions/runs/52107055926/job/161121345581).
      Git Bash reported x64 under emulation on ARM64 in run 52105114626.
      The corrected check reads the Windows OS architecture. The release
      ZIPs also passed PE architecture and manifest checksum checks.
- [x] **Finish binary release 0.20.1.** All eight jobs of
      [run 52107055926](https://github.com/openehr-rust/openehr-rust/actions/runs/52107055926)
      and main [CI run 52107026742](https://github.com/openehr-rust/openehr-rust/actions/runs/52107026742)
      succeeded. Verified all six release archives against `SHA256SUMS`,
      archive contents, and GitHub SLSA build-provenance attestations
      (`gh attestation verify`), kept the signed tag `v0.20.1` on `8d6efd5`,
      and updated the [release notes](https://github.com/openehr-rust/openehr-rust/releases/tag/v0.20.1).
- [x] **12.** Published the four `0.20.1` bottles on
      [`openehr-rust/homebrew-tap` release `openehr-0.20.1`](https://github.com/openehr-rust/homebrew-tap/releases/tag/openehr-0.20.1)
      and `Formula/openehr.rb` (`8cebc98`). All four `Test` workflow jobs
      (`macos-latest`, `macos-15-intel`, `ubuntu-latest`, and
      `ubuntu-24.04-arm`) passed `brew install --force-bottle` and
      `brew test` ([run 52120792933](https://github.com/openehr-rust/homebrew-tap/actions/runs/52120792933)),
      and the published `arm64_big_sur` bottle executables ran cleanly on
      this Apple Silicon host (`/opt/homebrew` itself is owned by
      `brew:admin`). Updated `INSTALL.md` and `spec/homebrew/index.md`.
- [ ] **Winget.** Generated and attached the `0.20.1` manifests from the
      published ZIPs, verified `winget validate`, `winget install --manifest`,
      command execution, and `winget uninstall` on Windows x64
      ([run 52120919950](https://github.com/openehr-rust/openehr-rust/actions/runs/52120919950),
      `.github/workflows/winget-test.yml`), and pushed branch
      [`openehr-rust.openehr-0.20.1`](https://github.com/joelparkerhenderson/winget-pkgs/tree/openehr-rust.openehr-0.20.1/manifests/o/openehr-rust/openehr/0.20.1)
      (`81b4ed0`). GitHub CLI's `gho_*` OAuth token cannot open a pull
      request against `microsoft/winget-pkgs` directly (`CreatePullRequest`
      blocked by organization OAuth App restrictions): open the pull request
      from [the prepared branch](https://github.com/microsoft/winget-pkgs/compare/master...joelparkerhenderson:winget-pkgs:openehr-rust.openehr-0.20.1?expand=1)
      per [WG6](spec/winget/index.md), then verify
      `winget install --id openehr-rust.openehr` after Microsoft merges it
      and update `INSTALL.md` and `spec/winget/index.md`.
- [x] **Verify the runtime lockfile in PR #252.** The 2026-12-28 local
      ARM64 run of `bin/verify-containers` compared the archived file and
      checked coverage separately for both reports. See `W-37` and the
      [test report](spec/containerization-with-podman/inventory.md#test-independence-report).
- [ ] **Operational deployment.** Supply the maintainer-controlled image
      signer and separate trust file, destination registry and deployment
      target before publishing the service image. Follow the
      [release procedure](spec/containerization-with-podman/inventory.md#publishing-signing-and-restoring-releases).
- [ ] **Branch cleanup.** Confirm ownership and continued use before
      removing the merged remote branches on GitHub, GitLab and CodeFloe.
      Review the seven local branches with unique commits separately.

### P0 — land what exists, and stop saying stale things

- [x] **Reach and hold 100% production-source test coverage** (`W0.41`,
      `W-23`). *Done 2026-12-23: every buildable crate is at 100%, gated, and
      five lines are excluded.* Baseline measured 2026-11-19 with `cargo llvm-cov 0.9.1
      --all-targets`: `openehr` 94.29% lines / 93.14% functions;
      `openehr-store` 53.88% / 69.71%; `openehr-sqlite` 82.08% / 51.49%.
      Those initial figures include inline test support; the normative command
      is now nightly LCOV with test modules excluded, registry source filtered,
      and physical source lines coalesced across generic instantiations.
      Measure the other seven buildable workspaces, add owner-crate tests for
      every reachable production path, and install a tree-derived CI gate for
      both line and function coverage. Do not hide reachable code with
      exclusions or borrow coverage from a downstream crate.
      First owner-crate AQL tests raised `openehr-store::aql` from 0% to
      55.06% lines and the crate from 53.88% to 59.70%; writing them exposed
      and fixed mixed-scalar comparison defect `db:D-18`. A test-only memory
      `Store` now runs all six shared conformance stories in the owner
      workspace; complete dialect-contract, historical-read, integrity, and AQL
      tests bring `openehr-store` to 100% executable lines (1,444/1,444) and
      functions (112/112). Five safe-Rust-unreachable lines in fail-closed arms
      over external `#[non_exhaustive]` enums are SHA-256-pinned in the audited
      exclusion register. Continue with the other nine workspaces, then install
      the tree-derived gate.
      The first `openehr` pass established the honest owner baseline at 90.77%
      physical lines / 91.40% functions after excluding 39 inline test modules.
      Focused tests for parser refusals, identifier and serde boundaries,
      intervals, temporal values, access control, audit-chain reconstruction,
      and public accessors raised that to **92.76% physical lines
      (9,630/10,382) / 94.16% functions (1,499/1,592)**; only 14 production
      files retain uncovered executable lines at this checkpoint.
      It also found and fixed `lib:A-84`: serializing a directly constructed
      non-finite `Real` could silently substitute zero. `lib:D3.18g` now
      requires construction-time refusal; the fallible API rejects `NaN` and
      both infinities, while a valid out-of-range JSON number still round-trips
      by authoritative text.
      **Work-in-progress checkpoint, 2026-11-20:** all ten buildable workspaces
      pass locked tests and strict Clippy; all four benchmark suites run in
      smoke mode; generated assets, formatting, shell syntax, documentation
      claims, and patch hygiene pass. **Continuation checkpoint:** `lib:A-84`
      is specified and fixed; the full locked suite (500 unit tests, all local
      integration suites, and 90 doctests) and the refreshed production-only
      LCOV run pass after the API change. `Real` now has no uncovered line.
      Resume with an external `parse_definition` contract suite: `am/cadl.rs`
      is the largest remaining owner gap at 241 lines because its extensive
      inline tests are correctly excluded from the production denominator.
      The suite mapping is complete: exercise the public parser with nested
      complex objects; wrapped and inline primitive kinds; occurrences,
      existence, and cardinality modifiers; archetype roots, proxies, and
      slots; attribute tuples and differential paths; then the named refusal
      boundaries for malformed delimiters, multiplicities, wildcards,
      unsupported sibling order, and trailing input. Leave microtests that
      call private lexer/pattern helpers inline; do not expose internals or
      count those test helpers as production merely to raise the percentage.
      **Stopped work-in-progress, 2026-11-20:**
      `openehr/tests/cadl_contract.rs` now contains the external public-parser
      suite, but it is deliberately committed unfinished and its three tests
      currently fail. Two failures are fixture corrections: the `":"` refusal
      reaches `expected '['` rather than `RM type name`, and the `use_node`
      example needs attribute cardinality compatible with occurrences
      `{0..3}`. The third exposed a production defect: `cadl_lexer` consumes
      the comma separating a `Date` primitive list as part of the ISO-8601
      token, even though comma must remain available as the decimal sign in a
      time such as `10:30:00,5`. Before resuming code, specify and register
      this as the next `lib:A-*` finding, add its archetype requirement and
      matrix evidence, then make comma tokenization context-sensitive and add
      positive contracts for both date lists and comma-decimal temporal
      values. Re-run this test target, the full locked `openehr` suite, strict
      Clippy, and production-only LCOV before updating the baseline.
      Then close the other 13 `openehr` files; measure and close
      `openehr-sqlite`, `openehr-postgresql`, the four schema-only dialect
      crates, `openehr-axa`, and `openehr-assets`; and finally make the
      tree-derived line-and-function coverage checker a required CI gate.

- [x] **Check chronology and readiness claims across boundaries** (2026-11-19).
      The UTC day-boundary regression failed before the fix and passed after
      it (`lib:A-83`). The corrected documentation check detected 13 stale
      level cells (`W-22`). The repaired Make target completed locked checks
      and tests on Rust 1.98 and 1.99.1 in all ten non-fuzz workspaces.

- [x] **Require verified PostgreSQL transport for a remote store**
      (`db:O10.7`, `db:O10.18`, `db:D-15`). Exercise the public connector
      against a disposable TLS-enabled server. Assert a trusted certificate
      for the configured host succeeds and that a wrong hostname, unknown
      issuer, and plaintext-only server each fail before a record is written.
      Document trust-root configuration alongside `PostgresqlStore::connect`.
      Completed 2026-11-19: Rustls with platform roots is the default;
      `connect_with_ca` supplies a private PEM CA. A disposable live test
      accepts the correctly named trusted server and refuses a wrong name,
      unrelated CA, and plaintext-only server, then runs the complete store
      and concurrency suites over the verified connection.

- [x] **Preserve fractional commit times in historical reads** (`db:D-16`).
      With commits at `.100` and `.900` in one UTC second, assert no version
      at `.099`, version one at `.100` and `.500`, and version two at `.900`.
      Repeat with an equivalent offset across midnight in the shared suite
      on SQLite and PostgreSQL. Specify how existing databases retain correct
      reads before changing the index or the on-disk format (`db:O10.14`).
      Done 2026-11-19. The shared test covers comma and full-stop decimal
      signs, offsets crossing midnight, equal instants with different lexical
      precision, a later trunk committed earlier, an unestablished query, and
      fractions beyond milliseconds. Both live stores pass. Existing rows
      need no migration because their authoritative text already retains the
      fraction. Mutation testing found four caught and one unviable mutant,
      with no survivors or timeouts.

- [x] **Exercise a two-system version-tree race and make the index effective**
      (`db:D-17`). Eight distinct creating systems previously produced eight
      successful trunk version 2 commits because nullable branch columns
      defeated uniqueness. Schema version 5 stores zero for absent branch
      components and decodes it back to absence. The regression now yields one
      winner and seven typed refusals on live SQLite and PostgreSQL 18. A
      focused mutation run caught all five viable conflict/decode mutants; two
      were unbuildable and none survived.

- [x] **Prove every composition index fact is recoverable from stored JSON**
      (`db:R4.10`). The shared suite reads each engine's canonical JSON,
      deserializes it, re-runs the shared projection, and compares the complete
      index row. Verified on SQLite and PostgreSQL 18.

- [x] **Push the twelve unpushed commits and read the CI run.** Local `main`
      is twelve commits ahead of `origin/main` (`A-58`–`A-69`, 2026-09-02);
      `gh run list` shows CI last ran on the 0.9.0 publication commits. Two
      of the twelve are **breaking** (`A-63`, `A-69`), so the next release is
      0.10.0 by this repository's own rule, not 0.9.1. *Evidence:* `git
      status -sb` shows no `ahead`; `gh run list --limit 1` green on the
      pushed head; `agents/publishing.md` untouched until the release is
      actually cut. — **S**
      - Done 2026-09-03. The first push (`bd17de3`, run 33775455452) was
        **red** on one job: `changed lines are mutation-tested (openehr)`,
        14 missed mutants and 3 timeouts, every one a test gap in the
        `A-58`–`A-69` code. Fixed in `e461b99`, with the survivors re-run
        locally by name (a push is mutated against `event.before..HEAD`
        only, so CI would not have re-checked them) and 14 further
        survivors found by mutating the whole of `assumed_value_conforms`
        rather than its changed lines. Run 33781305464 on `e461b99`: 33
        of 33 jobs green. `A-70` and the corpus runner went in the same
        push; `A-71` (breaking, a third reason the next release is 0.10.0)
        followed in `caccca1`/`4725d8c`, run 33785547358 green.
- [x] **Correct the claims the last two weeks made false.**
      `COMPARISONS.md:43` still says "**no validation of data against an
      archetype**" and "28 of those 32 requirements have no code";
      `openehr::am::validate` has existed since 0.8.0 and `A-40`'s own status
      line now lists what is built. Re-derive every `openehr/spec/
      conformance-matrix.md` row dated 2026-08-02 that the `am` work touched
      (`W0.10` says undated re-checks are the defect). *Done 2026-09-03: the
      matrix's `K15.18`–`K15.23` row cited two test names renamed by `A-60`
      and `A-63` — found by checking every cited name against `cargo test
      -- --list` (630 tests), which nothing in CI does; corrected.
      `K15.6`–`K15.7` moved to **•** with nine named tests (the refusal
      discipline is a property of a parser, and `am::cadl` plus the two
      header readers now exist to be held to it), so eighteen unsatisfied
      became sixteen. The tally was re-derived mechanically by expanding
      every `Id` cell: 270 •, 33 doc, 16 spec, 13 type, 8 —, 3 ?, 1
      withdrawn, 344 total, matching the table. Restatements fixed in
      `15-archetypes.md` (§ preamble and `K15.5`'s own refused-list), the
      `A-40` paragraph, `README.md`, `COMPARISONS.md`, `am/mod.rs`'s
      capability table, and two rustdoc comments still saying `Node` does not
      expose `ARCHETYPED.archetype_id`; a dated `NEWS.md` entry added rather
      than the 2026-08-26 entry rewritten. `check-docs.py`, `check-trademarks
      .py`, CI's own exact-once coverage script, `cargo doc`, clippy at
      `-D warnings`, and 437 tests all green.* — **S**
- [x] **Remove the stray build directories.** `openehr-cdr-{mariadb,mssql,
      mysql,oracle,postgresql,sqlite}/` contain only `target/` and are not
      crates; `openehr-axa-fuzz/` is untracked. Either add the fuzz crate
      with a target and a CI row (`W-13`: a guard is only as wide as its
      list) or delete it. *Done 2026-09-03: `openehr-axa-fuzz/` held only a
      cargo-fuzz `corpus/` (2,324 inputs) and two empty `artifacts/`
      directories for targets named `paseto_token` and `ehr_json`, which
      exist in no crate in the tree — run output from a harness that was
      never committed, not a crate, and with nothing found; deleted along
      with the six `openehr-cdr-*` directories. `git status --short` shows no
      untracked entry; `check-docs.py` still counts 18 crates and 8 fuzz
      harnesses.* — **S**
- [ ] **Answer the thread, and email its author, by 2026-09-05** — the date
      `help/outreach/index.md` §11 already set. The right content is what
      this repository does that FerroEHR does not claim: `base::Real`
      precision (`lib:D3.18d`, `db:D-08`), a file-based store with no daemon,
      a conformance ladder whose lowest rungs are stated. Offer to run their
      published conformance corpus's JSON fixtures through `openehr`'s RM
      reader and report what refuses. Never "safe", "compliant", "certified",
      or "clinically" (outreach §1). *Evidence:* the post and the reply,
      linked from `NEWS.md`. *Draft written 2026-09-03,
      `help/outreach/drafts/2026-09-ferroehr-thread-reply.md`; updated
      2026-09-05 (the due date) to report the external corpus run actually
      completed in the meantime (`A-70`–`A-77`, 178 to 969 of 1,379 files,
      `openehr/spec/corpus.md`) rather than only offer one. Every claim
      re-checked against the tree; sending is the maintainer's action and
      has not happened.* — **S**
- [x] **Decide the `regex` dependency.** *Decided by the maintainer 2026-12-25, in
      merging #246: a documented subset, no dependency (`lib:K15.45`).* `K15.10`'s remainder — evaluating a
      carried `ARCHETYPE_SLOT` assertion against a filler's identity — needs a
      regex engine, and `openehr/Cargo.toml` has never had one; every
      dependency there carries a justifying comment. Options: add `regex`
      (safe, well-audited, heavy), hand-roll a documented subset, or leave
      assertions carried-not-evaluated and say so in the matrix. This is a
      maintainer decision, not code. *Evidence:* a dated line in `plan.md`
      §Open decisions and, if adopted, the comment in `Cargo.toml`. — **S**

### P1 — the capabilities a CDR reader looks for, specification first

- [x] **Validate rubrics in the record's language** (`lib:D3.7a`, `lib:A-81`).
      Carry the applicable language through the validation walk. Use the
      existing Spanish corpus case and a synthetic commit to prove the
      English-only table cannot cause a refusal. Assert that an unknown rubric
      is reported as unchecked and that a wrong English rubric is still detected.
      Completed 2026-11-19: a coded text's own language overrides its enclosing
      composition; otherwise `COMPOSITION.language` is used. Spanish and an
      unknown language are unchecked, the English negative control is refused,
      and the Spanish composition commits through live SQLite and PostgreSQL 18.

- [x] **AQL execution over the SQLite store.** `S1.5`/`K15.29` forbid it
      today; amend under `C0.19` with the reasoning kept, then specify in
      `spec/databases/` before writing code: candidate compositions selected
      through the archetype index (`db:P6.12`), `CONTAINS`/`WHERE` evaluated
      in process by `crate::path::Node` over the stored canonical JSON, the
      unsupported constructs `Q12.9` lists refused at planning time (the
      thread's own praise for FerroEHR: "rejects unsupported constructs
      explicitly"). SQLite first — it is the only crate at **Verified**.
      *Evidence:* new `Q12.x`/`db:` requirements, a conformance-suite test
      per operator, the matrix row, and `POST /query/aql` in `openehr-axa`.
      — **XL**

      **2026-09-13, done — as a deliberately bounded first slice, not
      general AQL.** First checked which requirement actually forbids
      this: the task's own citation, `S1.5`/`lib:K15.29`, turned out to be
      the *library's* boundary (`openehr` has no repository, so it
      genuinely cannot execute AQL, and that stays true and unamended) —
      the real blocker was `db:S1.6`, "the core MUST NOT execute AQL",
      which the two share no relationship to beyond the coincidence of
      thread notes conflating them. Amended `db:S1.6` (`spec/databases/
      01-scope.md`) from a blanket prohibition to a bounded permission,
      and specified the bound itself as new requirements `P6.20`–`P6.24`
      (`spec/databases/06-search.md`) before writing any code (`W0.19`):
      one `EHR`, scoped by a predicate naming its `ehr_id` (a literal or a
      parameter — `find_compositions_by_archetype` takes exactly one),
      one archetype-predicated `COMPOSITION` containment level, `WHERE`/
      `SELECT`/`ORDER BY` over scalar leaves resolved through
      `openehr::path::Pathable`, `LIMIT` required rather than silently
      defaulted (`P6.15`). Everything else — a second containment level,
      `NOT CONTAINS`, `OR` in `FROM`, any function call, `EXISTS`,
      `MATCHES {…}`, `DISTINCT`, `TOP`, a missing `EHR` scope or `LIMIT`,
      a path rooted at any alias but the `COMPOSITION`'s — refused by
      name, before any store is queried, exactly `Q12.9`'s own discipline
      applied a second time at the planning boundary.

      New `openehr_store::aql` module (`execute`, re-exported
      `execute_aql`; `Cell`/`QueryResult`) calling only
      `Store::find_compositions_by_archetype` and `Store::latest_version`
      — no dialect, no SQL, so **not SQLite-specific after all**: the
      shared conformance test, `conformance::run_aql`, passes against
      both `openehr-sqlite` and `openehr-postgresql`, proving the
      engine-agnostic design rather than assuming it. Covers a plain
      query, every `CompareOp` `P6.22` permits individually (not only
      `=`), `AND`/`OR`/`NOT`, `LIMIT`/`OFFSET`, a missing-`LIMIT` refusal,
      and a two-level-`CONTAINS` refusal.

      **A real bug found and fixed building it, not merely a gap left
      open.** `openehr_composition_index` keeps one row per version ever
      committed with content — nothing rewrites or removes an older row
      when a container is later amended or logically deleted (`H5.2`) —
      so a first draft that read a candidate's own *indexed* version
      directly could answer a query with content a record no longer has.
      Found by `openehr-axa`'s own HTTP fixture, which happened to reuse
      one composition name across two containers, one later deleted;
      fixed by reading each candidate's *container* current state
      (`Store::latest_version`) instead, and given its own direct
      regression case in `run_aql` (a fourth container, committed then
      deleted) rather than left to that coincidence to keep catching it.

      `POST /openehr/v1/query/aql` in `openehr-axa`, ITS-REST's own
      request/response shape (`q`/`query_parameters` in,
      `q`/`columns`/`rows` out); the new `StoreError::AqlUnsupported`
      maps to `400`, a caller-fixable request, not the `501` this service
      uses for a capability it lacks outright. Mutation-tested: the
      executor itself is architecturally unreachable from inside
      `openehr-store`'s own test suite (the same shape `run`/
      `run_ehr_status`/`run_is_modifiable_gate` already have, and now
      excluded the same way, `.cargo/mutants.toml`); `openehr-axa`'s new
      controller: 6 caught, 6 unviable, 0 missed.

      **Deliberately not attempted**: anything the bounded subset
      excludes by design — a second containment level, functions,
      `EXISTS`, `MATCHES`, cross-`EHR` queries. Each would need either a
      new index this schema does not build or the archetype engine
      `lib:A-40` already tracks as absent; extending the bound is a
      separate, later decision, not a residual of this one.
- [ ] **OPT 1.4 ingestion and validation at commit.** `K15.16` is in force
      with no code. Every client in the thread — EHRbase, FerroEHR, openEHR
      Explorer — uploads an operational template 1.4 XML first and commits
      compositions against it. Read OPT 1.4 into the AOM2 types this tree
      already has, then have `openehr-store` refuse a composition its
      template does not admit, with the violation naming path and rule
      (`K15.20`, `K15.21`). Template validation *at upload*, not deferred
      (thread #1). *Evidence:* a CKM-published OPT round-trips; `am::
      validate` runs against it in the commit path; matrix rows for `K15.16`,
      `K15.18` flip. — **L**

      **Scope investigated 2026-09-13, before writing any of it.** This
      item's own premise — "read OPT 1.4 into the AOM2 types this tree
      already has" — does not hold, checked against the primary
      specification rather than assumed. openEHR's own `AM` specification
      states it directly: "This specification describes an Operational
      Template based on ADL2/AOM2, rather than the original OPT, which is
      an XML-schema format based on ADL 1.4 archetypes"
      ([`AM/OPT2.html`](https://specifications.openehr.org/releases/AM/Release-2.3.0/OPT2.html)).
      **OPT 1.4 and AOM2 are two different meta-model generations, not two
      serialisations of one model.** `openehr::am` — every type this crate
      has, `ArchetypeHrid` included — is AOM2-only; there is no AOM1.4
      representation anywhere in this tree to read OPT 1.4 *into*. Reading
      a real OPT 1.4 file therefore needs a genuine AOM1.4→AOM2 translation
      layer, not an XML deserialiser alone — the two meta-models differ in
      documented, non-cosmetic ways (this session did not enumerate them;
      that enumeration is itself part of the missing scope). Checked
      directly rather than assumed: no XML-parsing crate is a dependency
      anywhere in this eighteen-crate tree, so even the deserialisation
      half needs one — a new dependency for `openehr`, the same weight
      class as the still-undecided `regex` item above.

      **The newer alternative, `OPT2` (AOM2-native, embeds `cadl_text`
      `am::cadl::parse_definition` could plausibly read close to as-is),
      side-steps the translation problem entirely — at the cost of
      dropping the task's own stated motivation.** Real-world CKM-published
      templates and every CDR the thread names (EHRbase, FerroEHR, openEHR
      Explorer) publish and consume OPT 1.4 today, not `OPT2` — a claim
      this file already carried from the thread and not re-verified here,
      but not contradicted by anything this pass found either. Building
      against `OPT2` would be the smaller, cleaner engineering task and
      the wrong one for interop with anything a real deployment actually
      has.

      **Not started.** Two decisions this session cannot make on its own
      stack before code: which format this crate targets (`OPT 1.4`, real
      interop, AOM1.4→AOM2 translation plus a new XML dependency; or
      `OPT2`, smaller, AOM2-native, but unproven against real templates),
      and — if `OPT 1.4` — the same XML-dependency decision the `regex`
      item already stands on, for a different crate. Re-sized **XL**;
      recorded in `plan.md` §Open decisions.

      **Reading is done, 2026-12-31** (`K15.53`, `lib:A-193`). OPT 1.4 is
      converted to AOM2 by `am::parse_opt14_xml`, with a small XML reader of
      its own and no new dependency. 71 of the 75 templates in EHRbase's SDK
      are read ([corpus run 23](openehr/spec/corpus.md)). **What remains** is
      this item's second half: keep a template at upload, and refuse a
      composition it does not admit at commit.

      **Refusing at commit is done, 2026-12-31** (`db:H5.26`, `db:S1.26`), for
      templates `openehr-axa` reads from a folder at startup. **What remains** is
      keeping one that is uploaded, which needs a table for it.

      **Upload is done, 2027-01-01** (`db:S1.28`, `db:PR12.28`), without a table: an
      uploaded template is written into the folder. Replacing or removing one
      over HTTP is not provided.
- [x] **`is_modifiable` at commit, order-independent.** Thread #5/#6 found
      the sequencing bug and #6 published the adjudication with spec
      citations (FerroEHR's own tracker, `#2673`; the `versions` List-vs-Set
      defect it reports upstream is their `#2674`): refuse content members
      only when the EHR is deactivated *and* the contribution does not
      reactivate it. Specify it as a `db:H5.x` commit rule, then test both
      orderings against `openehr-sqlite`. *Evidence:* the requirement, two
      conformance cases, and `EHR_STATUS` read/update in the `Store` trait
      and `openehr-axa` (`GET`/`PUT …/ehr_status`). — **M**
      - **Scope corrected 2026-09-06, before writing any of it.** `Ehr.ehr_status`
        (`openehr::rm::ehr`) is only an `ObjectRef` — a pointer to a
        `VERSIONED_EHR_STATUS` elsewhere, per RM — and `openehr-store`'s
        `Store` trait has no method to create, commit, or read an
        `EhrStatus` version at all; `openehr_version`'s own `rm_class`
        column already admits `EHR_STATUS` generically (`schema.rs`), but
        nothing calls it that way. So this task's real prerequisite is
        **versioned `EhrStatus` persistence** — a `Version<EhrStatus>`
        counterpart to `commit_composition`/`get_version`/`latest_version`,
        the same shape composition versioning already has — not merely the
        one commit-rule check the task's own headline names. That
        prerequisite is close in size to the composition-versioning work
        itself, not a small addition to it. Re-sized **L**, and the `db:H5.x`
        commit rule itself is unaffected — it is one check on data this
        prerequisite must exist to supply.
      - **2026-09-12, the prerequisite itself, done — smaller than the
        2026-09-06 estimate.** Investigation before writing anything found
        most of the "composition-versioning work" was already generic:
        `VersionRow::project<T: Serialize>`, and every read method
        (`get_version`/`latest_version`/`all_versions`/`version_at_time`/
        `chain_checkpoint`) — none names `Composition` in its own
        implementation, so none needed to change. The one real gap was a
        write path: `Store::commit_ehr_status`, added alongside
        `commit_composition`, sharing its commit-rule check
        (`openehr_store::check_commit_rules`, factored out — behaviour-
        preserving, every existing test unchanged) rather than duplicating
        it. `openehr-store::conformance::run_ehr_status` is the new shared
        test — commits two `EHR_STATUS` versions, reads each generic method
        back, refuses a duplicate — and passes against `openehr-sqlite`.
        Mutation-tested (`cargo mutants --in-place`, `agents/auditing.md`'s
        own documented workaround for this crate's sibling path
        dev-dependencies): `check_commit_rules` had no direct test in
        `openehr-store` itself before this — added six, now catches both
        mutants that survived; `commit_ehr_status`'s own one candidate
        mutant is unviable for the same reason `commit_composition`'s
        already-accepted one is (`CommitOutcome` has no `Default`), not a
        new gap. **Breaking** (`CHANGELOG.md`): a new required trait
        method. **Not done in this pass**: the `db:H5.x` commit rule itself
        (refuse content only when deactivated *and* the contribution does
        not reactivate) and `openehr-axa`'s `GET`/`PUT …/ehr_status` — the
        prerequisite was the whole scope, deliberately, so it could be
        verified on its own rather than folded into a larger, harder-to-
        review change.

        **Found and fixed pushing it: a real CI gap, `db:W-20`.** The
        `mutants (openehr-sqlite)` job turned red on this push —
        `cargo build failed in an unmutated tree` — because
        `cargo-mutants`'s isolated copy cannot resolve this crate's five
        sibling dev-dependencies (`agents/auditing.md` already documented
        the cause and the `--in-place` remedy; the CI workflow itself had
        never used it, for any crate). This was the first direct push in a
        long time to change mutable code in this crate's own `src/` rather
        than a test, a doc, or a comment, so nothing had surfaced it before.
        Fixed in `.github/workflows/ci.yml`, scoped to this one crate in the
        matrix. A second, smaller gap closed the same way: `run_ehr_status`
        (the new shared conformance test) has no `Store` to call inside
        `openehr-store` itself, so its own mutation could not be caught
        there either — excluded via a new `openehr-store/.cargo/mutants.toml`,
        alongside `run` (the pre-existing composition half of the same
        suite, carrying the identical characteristic unnoticed until now).
        Both reproduced locally against the exact failing commit before
        trusting the fix. Full account in `spec/audit.md`'s new **W-20**.
      - **2026-09-12, the commit rule itself, done.** Specified as
        `db:H5.17` in `spec/databases/05-versioning-and-history.md`: a
        content commit is refused when the EHR's current `EHR_STATUS` has
        `is_modifiable = false`, checked fresh on every call rather than
        cached — the exact sequencing `#2673` names. `SqliteStore` gained a
        private `ehr_is_modifiable`, called from `commit_composition`
        before the write; `StoreError::NotModifiable` is the new refusal.
        `openehr-axa`'s `status_for` maps it to `409 Conflict`, beside
        `Conflict`/`Commit`, for the reason both already are (well-formed
        request, conflicting state). Two conformance orderings, both in
        `openehr_store::conformance::run_is_modifiable_gate`, run against
        `openehr-sqlite` in CI: content refused while deactivated, and
        admitted once reactivated earlier in the same `CONTRIBUTION`.
        Matrix row added (`spec/databases/conformance-matrix.md`).
        **Breaking** (`CHANGELOG.md`): existing callers whose workflows
        relied on committing against a deactivated record will now be
        refused.

        **A real fixture defect surfaced writing this, before any commit
        landed.** `sample_ehr()`'s `EHR.ehr_status` `ObjectRef` and
        `sample_version()`'s composition container had shared one uid
        (`RECORD`) since the fixture was first written — inert as long as
        nothing ever looked up "whatever is committed at the container
        `EHR.ehr_status` names". `ehr_is_modifiable` does exactly that
        lookup, so any test committing both a composition and an
        `EHR_STATUS` retrieved the composition's own JSON and failed to
        parse it as an `EhrStatus` (`missing field 'subject'`) — surfaced
        first as two failing `openehr-sqlite` concurrency tests. Fixed by
        giving `EHR_STATUS` its own distinct container constant,
        `EHR_STATUS_RECORD`, in `openehr-store::conformance` — the
        production-correct shape, since two different `VERSIONED_OBJECT`s
        never share a uid. All tests pass, including the two that regressed.

        **Not done in this pass, deliberately**: `openehr-axa`'s
        `GET`/`PUT …/ehr_status` endpoints. The commit-rule guarantee holds
        for every caller of the `Store` trait directly, and for
        `openehr-axa`'s existing composition endpoints, without them; what
        remains is exposing `EHR_STATUS` itself — reading the current one
        and toggling `is_modifiable` — over HTTP, a separate, self-contained
        slice left for a follow-up rather than folded into this one.

      **2026-09-12, the `GET` half.** `openehr-axa::controllers::ehr_status`:
      `GET /openehr/v1/ehr/{ehr_id}/ehr_status` (with `?version_at_time=`,
      the one query parameter ITS-REST defines for this resource) and
      `GET …/ehr_status/{version_uid}` (vread, path shape matched to
      ITS-REST's own — `ehr_status/{version_uid}`, not
      `ehr_status/version/{version_uid}` the way composition's vread is).
      Both read through the `Store` trait exactly as the composition
      endpoints do; nothing new in `openehr-store` or `openehr-sqlite`.
      Five new `tests/http.rs` cases, including the unauthenticated-route
      enumeration.

      **`PUT` investigated, not attempted — it is not a small addition.**
      ITS-REST's own `EHR` API states an `EHR_STATUS` "needs to be always
      created and committed" alongside the `EHR` itself: `POST /ehr`'s real
      request body is an *optional* `EHR_STATUS`, with the server minting
      the `EHR` and its container references around it. This crate's
      `POST /ehr` instead takes a whole, caller-built [`Ehr`] — confirmed by
      reading `Ehr::new`'s own signature, which requires `ehr_status`/
      `ehr_access` as parameters rather than minting them — a real,
      already-tracked divergence (the ITS-REST item below, found
      2026-09-08). The practical consequence: **no `EHR` created through
      this service has ever had an `EHR_STATUS` committed for it**, so
      there is no established "current version" a `PUT` could require
      `If-Match` against, and no settled answer for what a *first* `PUT`
      should do — create outright, the way `POST /composition` does with no
      precondition, or refuse for want of one, the way `PUT
      /composition/{uid}` does. Deciding that belongs with fixing
      `POST /ehr`'s own request shape, not as a guess bolted onto this
      module — so `GET` is done and correct on its own (it needs no change
      once `PUT` exists), and `PUT` waits on that larger, already-tracked
      fix rather than being forced now.
      **2026-12-07, the `PUT` half, done.** `POST /ehr` has followed ITS-REST
      since 2026-11-27, so the blocker above is gone. `db:S1.25` and
      `db:H5.25`; `Store::commit_ehr_status_with_contribution` (**breaking**
      for other `Store` implementors), `conformance::run_status_amendment` on
      the owner store, SQLite and live PostgreSQL, and two HTTP tests. Not
      honoured: `Prefer` and the `openEHR-*` audit headers. Not run against
      EHRbase.
- [x] **PostgreSQL `Store`.** Every CDR in the thread runs on PostgreSQL
      18; this repository's only `Store` is SQLite. Implement
      `openehr-postgresql`'s store against the existing DDL, run
      `conformance::run` against a real server in CI (the `schema` job
      already provisions one), and promote in `spec/databases/
      conformance-matrix.md` — the one file that owns a level (`W0.40`).
      *Evidence:* the matrix row moves Schema → Store → Verified with the
      job named. — **L**

      **2026-09-12: Schema → Store → Verified, all three, same day.**
      `PostgresqlStore` (`postgres` crate, blocking, `NoTls` — a real
      connection needed a driver dependency this crate never had, unlike
      `SqliteStore`'s embedded `rusqlite`). The client sits behind a
      `RefCell`: `Store`'s shared trait gives every read method `&self`,
      which `rusqlite::Connection` tolerates and `postgres::Client` does
      not — every one of its methods, reads included, takes `&mut self`.
      The one real conversion this engine needs that `SqliteStore` does
      not: `timestamptz` has no `ToSql`/`FromSql` against a raw `i64`, so
      the derived UTC column goes through `time::OffsetDateTime` on both
      sides — found needing its own dedicated test
      (`the_derived_utc_instant_round_trips_to_the_exact_value_committed`)
      after `cargo mutants` showed nothing else asserted the *value*, only
      orderings the database itself computes over the stored column.

      Verified locally, reproducibly: `openehr-postgresql/scripts/
      verify-store.sh` originally provisioned a disposable `postgres:18-alpine`
      container (now the Fedora-based image, `db:D-61`) with its port published to the host (`verify-schema.sh`'s
      own container only ever needs `podman exec`, since nothing there is
      a real client) and runs the three shared suites plus every
      `SqliteStore`-only test this crate had an equivalent for —
      concurrency (`tests/concurrency.rs`, ported), the tamper-evident
      chain, the checkpoint, schema-version refusal (all ported into
      `tests/store.rs`, `#[ignore]`d, needing `OPENEHR_POSTGRESQL_URL`).
      Mutation-tested against the live server (`cargo mutants --in-place`,
      `-- -- --ignored --test-threads=1` — the double `--` is required,
      the first ending cargo-mutants' own options and the second `cargo
      test`'s): 54 diff mutants, 35 caught, 15 unviable, 4 missed — traced
      to a real gap, but in the *shared* conformance suite's own fixtures
      (no keyed chain, no two-system race, so nothing exercises either
      engine's equivalent logic for those two cases), not in this crate.
      Recorded as `db:D-14` rather than patched narrowly here, since a real
      fix needs a fixture change re-verified against every engine with a
      `Store`, not just the one whose mutation testing happened to find it.

      A CI step now runs `verify-store.sh` on `schema`'s own `postgresql`
      matrix leg (a step, not a new job — the CI-job-count checks track
      top-level jobs only). The first push carrying it (`db3cbef`) failed
      CI anyway, on an unrelated staleness check
      (`llms.txt`/`llms.json` not regenerated after a `Cargo.toml`
      description change) — a genuine reminder that "the commit that added
      the job" and "a run that passed" are different claims, exactly the
      distinction `openehr-store/spec/conformance.md`'s own `openehr-sqlite`
      paragraph already makes. Fixed and repushed; the very next run,
      [34710118312](https://github.com/openehr-rust/openehr-rust/actions/runs/34710118312),
      went green in full, `schema / postgresql`'s new step included —
      the real evidence Verified requires. Matrix, both READMEs, rustdoc,
      and every other place a level is restated all now say Verified,
      citing that run, checked by `check-docs.py`'s own cross-check.
- [x] **MSSQL and Oracle parsed by a real server.** Two of six dialects had
      "never been parsed by a server" (`spec/databases/conformance-matrix
      .md`). Both now run in containers — `mcr.microsoft.com/mssql/server`
      and `gvenzl/oracle-free` — `verify-schema.sh` gained both, the
      `M14.6`/`M14.7` departures are met, and both rows promote to Schema.
      *Evidence:* `spec/databases/conformance-matrix.md`; `schema / oracle`
      run [34040865467](https://github.com/openehr-rust/openehr-rust/actions/runs/34040865467);
      `schema / mssql` run
      [34045294037](https://github.com/openehr-rust/openehr-rust/actions/runs/34045294037). — **M**

      **2026-09-06, closed.** `openehr-oracle` needed two script fixes and no
      dialect change: `gvenzl/oracle-free` (a public image, unlike the
      official ones the blocker was originally about) let its DDL reach a
      real server, where it parsed, was idempotent, round-tripped canonical
      JSON byte-exact, and enforced append-only on the first real attempt.
      `openehr-mssql` took seven rounds to reach the same result, six of them
      fixing `verify-schema.sh` itself (two `set -eu` bugs that swallowed the
      real error, two different readiness-race diagnoses against `MSSQL_DB`'s
      asynchronous database creation, a host/container filesystem-boundary
      mistake — `sqlcmd -i` names a file for the *container* to open, not the
      host running `mktemp` — and `sqlcmd`'s own column padding hiding behind
      what looked like a clean byte-exact JSON comparison) and one a genuine
      defect in the dialect: `append_only_sql`'s `CREATE OR ALTER TRIGGER`
      shared a batch with every statement before it, which SQL Server refuses
      outright (`Msg 111`). Recorded as `spec/databases/audit.md` **D-12**,
      fixed by giving `MssqlDialect` its own statement terminator (`\nGO`,
      the same technique `OracleDialect` already uses). Both crates are
      **Schema**; **no engine crate remains at Dialect**. Neither dialect
      annex was ratified — the three earlier Schema engines' annexes are
      still *proposed* too, so ratification and reaching Schema are
      independent axes, and ratifying either was left as a separate,
      editorial judgement rather than made here. Updated everywhere the level
      is restated: `conformance-matrix.md`, both dialect annexes, both
      crates' `lib.rs`/`README.md`, `AGENTS.md`, `CLAUDE.md`, `README.md`,
      `index.md`, `openehr-store`'s `README.md`/`spec/conformance.md`,
      `agents/conformance.md`, the CI `claims` job's guard, `spec/audit.md`
      and `spec/databases/audit.md`'s dated corrections, `CHANGELOG.md`,
      `RFC.md`, `COMPARISONS.md`, and the outreach draft/index.
- [ ] **ITS-REST completeness, and say which release.** *Compared with the
      specification on 2027-01-01 (`ITS-REST` `72a5750`).* Done since the notes
      below were written: `EHR_STATUS`, `POST /ehr`, `/query/aql`, the OPT 1.4
      definition routes, and `versioned_composition` and `versioned_ehr_status`.
      Of the `EHR`, `Definition` and `Query` APIs, not served: `GET /ehr` by
      subject, `directory`, `GET contribution` (the `Store` has no read for one),
      item tags, ADL 2 templates, example compositions and stored queries.
      `DELETE` answers `501`, and `/composition` has this crate's own shapes.
      State the ITS-REST
      version `openehr-axa` targets and its base path (`/openehr/v1` here;
      `/rest/openehr/v1` is what tooling expects — thread #21 had to add a
      per-server URL scheme). Add `EHR_STATUS`, `VERSIONED_COMPOSITION`
      (`…/versioned_composition/{uid}`), `POST /query/aql` (blocked on the
      first P1 item), and the definition endpoints for OPT 1.4 (blocked on
      the second). Replace `DELETE → 501` with the deletion version openEHR
      actually specifies. Publish an OpenAPI 3 document generated from the
      routes and check it in. *Evidence:* openEHR Explorer connects with no
      server-specific branch; every endpoint has an `http.rs` test. — **L**

      **2026-09-08: three more concrete divergences, found running the new
      conformance runner against a real EHRbase 2.35.1**
      (`openehr-axa/spec/conformance-runs.md`), not read off its docs:
      `POST /ehr` expects a caller-built `Ehr` object here, against
      query parameters or an `EHR_STATUS` body there — a real request-shape
      mismatch, not only a base-path one; the real ITS-REST history and
      version-read resource is `versioned_composition/{uid}/...`, confirmed
      against EHRbase's own `/v3/api-docs`, not `composition/{uid}/_history`
      as this crate has it; and `GET /composition` (search) is not part of
      ITS-REST at all — absent from EHRbase's own OpenAPI paths — so it is
      this crate's own invention with nothing to check it against, and
      belongs off this item's list rather than on it.

      **2026-09-12, the `POST /ehr` divergence made concrete.** Investigating
      the `is_modifiable` item's own `GET`/`PUT …/ehr_status` evidence line
      found the exact shape of the mismatch this item already names, rather
      than only that one exists: ITS-REST's `POST /ehr` request body is an
      *optional* `EHR_STATUS`, with the server minting the `EHR` and its
      `ehr_status`/`ehr_access` container references around it — and per
      the spec, an `EHR_STATUS` "needs to be always created and committed"
      for every `EHR`. `Ehr::new`'s own signature requires those references
      as caller-supplied parameters rather than minting them, so fixing
      `POST /ehr` to match is not a request-shape edit alone; it needs
      `openehr-axa` to generate fresh container identifiers and call
      `commit_ehr_status` with a default (or caller-supplied) `EhrStatus`
      as part of the same handler. This is also the reason
      `PUT …/ehr_status` remains undone (`tasks.md`'s `is_modifiable`
      item, 2026-09-12 note): no `EHR` this service has ever created has an
      established "current version" to require `If-Match` against, so a
      `PUT`'s first-time semantics cannot be decided until this is fixed.

      **Same day, the fix's own scope investigated before starting it.**
      Sized to see whether it was a same-cycle slice on top of the `GET`
      work above. It is not, for one decision this crate cannot make up on
      its own: minting `Ehr.system_id` fresh per request, the obvious way
      to fill a field `Ehr::new` requires, would be **wrong**, not merely
      untidy — `H5.7` states the reason the field exists at all: it "keeps
      two systems' 'version 2' distinct", which only holds if one
      deployment's records all carry the *same* `creating_system_id` over
      time. Nothing in `openehr-axa` today reads a configured system
      identity (`grep -rn "system_id" src config` finds nothing at all),
      so fixing `POST /ehr` properly means adding one to
      `config/production.yaml` and threading it through `AppContext`
      first — genuinely a separate, small decision, not an inline default
      to invent inside a handler. Three smaller, real costs stack on top
      of it: no `uuid`-shaped crate is a dependency anywhere in this
      eighteen-crate tree today (checked directly, not assumed), so minting
      `ehr_id` and the two container identifiers needs one, justified the
      way every other dependency in `openehr-axa/Cargo.toml` already is;
      a default `EHR_STATUS`'s `is_queryable`/`is_modifiable` values are a
      real, if small, policy choice; and `ehr_access`'s own container gets
      an identifier under this fix but still nothing ever commits an
      `EHR_ACCESS` version into it — `EhrAccess` is not a type this crate
      models at all, so that residual is inherited, not introduced, and is
      named here rather than silently carried forward again.

      Not started. The system-identity decision blocks the rest, and is
      the one a maintainer should make once rather than have invented
      under it. Recorded in `plan.md` §Open decisions, the same footing
      the `regex` and RM-multiplicity decisions already stand on there.

      **2026-09-12, the `DELETE` sub-item investigated, not started.**
      Fetched the real spec (`ITS-REST` `ehr.html`, not a paraphrase)
      rather than assuming the shape from EHRbase's own docs alone. One
      real, confirmed divergence: `DELETE`'s own `uid_based_id` path
      parameter is a full `OBJECT_VERSION_ID` — "taken from `VERSION.uid.
      value`" — naming the *specific version* being superseded, not the
      bare container uid `PUT /composition/{uid}` takes with `If-Match`
      naming the version separately. This crate's routes have no such
      parameter shape anywhere today.

      **What remains genuinely unclear, checked against two sources that
      disagreed rather than trusted from one.** A third-party course site
      states services "MUST accept `openEHR-VERSION` and
      `openEHR-AUDIT_DETAILS` custom request headers" so a caller can
      supply the deletion's committer and reason — which would resolve
      this crate's own stated reason for refusing `DELETE` outright ("a
      bare `DELETE` carries no reason, and this service will not invent
      one"). Fetching `ITS-REST`'s own `ehr.html` directly found the
      `DELETE` endpoint's path, parameter, and response codes exactly as
      above, but **no mention of either custom header in that section at
      all** — so either the requirement lives elsewhere in the
      specification and this fetch missed it, or the third-party
      description is describing an `EHRbase` extension rather than
      `ITS-REST` itself. The header's own value encoding, quoted by that
      same third-party source as something like `change_type=(code_
      string="251"), description=(value="..."), committer=(name="...",
      external_ref.id="...", ...)` — an attribute-value grammar, not JSON
      — is exactly the kind of detail this project's own culture requires
      reading from the primary source before implementing against, not
      from a course site's paraphrase, and that reading has not been done.

      Not started. Implementing the path-parameter shape alone would not
      change caller-visible behaviour (the endpoint still refuses
      unconditionally), and implementing the header without confirming
      its real grammar against the primary specification text risks
      shipping a parser for a format that is not actually what `ITS-REST`
      requires.
- [ ] **Strict readers.** Thread #1's strictness list is the bar: refuse
      undeclared keys and duplicate keys on the canonical-JSON ingress path,
      and make every refusal name the JSON path and the requirement. Decide
      `deny_unknown_fields` per RM class as a stated policy (`lib:`
      requirement), not crate-by-crate accident; duplicate-key refusal needs
      a custom `serde_json` map visitor. *Evidence:* invalid twins for each
      refusal beside the valid fixture, the way #16 describes. — **M**

      **Scope corrected 2026-09-06, before landing any of it.** Both halves
      of this task's own premise turned out to be wrong, in opposite
      directions.

      **Duplicate-key refusal needs no code at all.** `serde`'s own derived
      struct/enum `Deserialize` already refuses a repeated key by default —
      verified against a scratch crate and then against
      `openehr::rm::ehr::Composition` directly: `{"name":"a","name":"b",…}`
      returns `Err("duplicate field `name`")`, with no custom visitor,
      through `#[serde(flatten)]` and through `#[serde(tag = "_type")]`
      internally-tagged dispatch alike (`DataValue`, `ContentItemWire`). This
      has evidently been true throughout; the "needs a custom map visitor"
      line was never checked. The only path that loses this guarantee is
      deserializing into `serde_json::Value` first — which nothing on the
      ingestion path (`axum::Json<Version<Composition>>` in
      `openehr-axa`) does.

      **`deny_unknown_fields` cannot be adopted as this task describes,
      because a stated policy already exists and says the opposite:
      `J9.9`** — "The crate MUST ignore attributes it does not model rather
      than rejecting the document. openEHR adds attributes between minor
      releases, and a strict reader rejects tomorrow's payload for
      containing something it does not need." This is not an oversight to
      correct; it was deliberately reaffirmed once already, in `lib:A-23`'s
      own fix ("Deserialization stays lenient rather than being made to
      refuse, because `J9.9` says so and the reason holds: a document that
      cannot be read cannot be inspected, repaired, or reported on").
      `J9.7` names the specific case this task's own JSON would hit: "A
      `_type` on a concrete class MAY be ignored, because there it is
      redundant" — `CODE_PHRASE` is a real example that does not model its
      own `_type`, and adding `deny_unknown_fields` across
      `openehr::rm`'s ~85 `Deserialize`-deriving types (confirmed
      mechanically achievable — `#[serde(deny_unknown_fields)]` composes
      correctly with `#[serde(flatten)]` in every arrangement tested,
      contrary to a real historical `serde` limitation this task may have
      been written against) broke it immediately: 7 existing tests failed,
      two of them asserting `J9.9` itself by name
      (`validation::tests::a_version_envelope_is_checked_on_data_that_arrived_as_json`,
      `security::redact::tests::a_redacted_composition_is_still_valid`).
      Reverted rather than landed.

      So this is not an implementation gap; it is two stated goals in
      direct conflict — Thread #1's "refuse the undeclared" against this
      crate's own forward-compatibility guarantee — and **choosing between
      them is a maintainer decision, not code**, the same footing
      `tasks.md`'s own regex item already stands on. One shape that
      resolves it without repealing `J9.9`: strictness as an opt-in posture
      at the ingestion boundary (`openehr-axa`, or a `Store::commit_*`
      flag) rather than baked into the RM's own `Deserialize` — refusing at
      the edge an operator chooses to run strict, while the library itself
      keeps reading tomorrow's payload. Not decided here.

      *2026-12-08:* the duplicate-key claim above was wrong for the
      hand-written readers; fixed (`lib:A-100`, `lib:J9.16`). Left open: the
      unknown-key decision.
- [ ] **Run an external corpus, and cite the spec per test.** The single
      strongest answer to #15: fixtures nobody here wrote. Feed the openEHR
      SDK's canonical JSON examples and Better's web-template test
      compositions through `serde_json → validate()`, and **every CKM
      archetype** through `am::cadl::parse_definition`, recording per file
      whether it parsed, refused by name (`K15.6`), or failed for a reason
      this tree does not yet state. Add a `spec_refs` line to every
      conformance case naming the section it tests, and generate an index
      from it. *Evidence:* a committed results table with dated counts, and
      a CI job that fails when a previously-parsing file stops parsing.
      — **M**
      - [x] 2026-09-03: the archetype half, first run.
        `openehr/tests/adl_corpus.rs` (ignored; `OPENEHR_ADL_CORPUS`) over
        `openEHR/adl-archetypes` at `093c77ea`, results in
        [`openehr/spec/corpus.md`](openehr/spec/corpus.md). Two findings
        from it fixed the same day: `A-70` (differential-form attributes)
        and `A-71` (an unstated `occurrences`, two thirds of every refusal;
        `K15.32`), taking parsed `.adls` from 178 to 774 of 1,379. Run 2
        recorded there with the next candidates.
      - [x] 2026-09-05: the JSON half, first run.
        `openehr/tests/json_corpus.rs` (ignored; `OPENEHR_JSON_CORPUS`) over
        `ehrbase/openEHR_SDK`'s own canonical-JSON reference fixtures at
        `e57511c`, results in
        [`openehr/spec/json_corpus.md`](openehr/spec/json_corpus.md).
        Two findings from it: `A-78` (a comma decimal sign in a
        fractional second, refused though openEHR's own ADL grammar names
        it — 21 of 57 fixtures) and `A-79` (`TEMPLATE_ID` refusing
        whitespace a real template name needs) fixed the same day; one
        needed no new number — the run also falsified one of the two
        grounds `A-02` (already open, "ISO 8601 basic format refused")
        gives for its own refusal, corrected in place rather than left
        standing on a claim now known false; a fourth, `A-81`, examined
        every invariant `validate()` reported on a parsing file and found
        one real gap — a correct Spanish rubric reported as a violation,
        not *unchecked*, because the rubric table this crate carries is
        English-only — left open by decision, with a new `D3.7a`. "Better's
        web-template test compositions" named in this item's own text
        turned out not to fit: WebTemplate is a
        simplified, non-canonical format this crate has no reader for
        (`K15.14`–`K15.17`, not implemented), so running it through
        `validate()` would test nothing real — noted rather than forced.
      - [x] `spec_refs` per conformance case, and the index.
        **Scoped 2026-09-06, before starting.** "Conformance case" is
        undefined here, and the two readings are far apart in size. Narrow:
        the corpus runners' own disposition tables already name a section
        per file/finding (`corpus.md`, `json_corpus.md` — e.g. `K15.6`,
        `D3.13a` per row), so this sub-item may already be substantially
        met for the corpus half specifically, and "the index" could be a
        small, mechanical reverse-mapping generated from those two tables.
        Wide: every `#[test]` in the tree — 95 in `openehr/tests/*.rs`
        alone, before the far larger count of `#[cfg(test)] mod tests`
        unit tests inside `src/` (630+ tests total, `A-58`'s own count) —
        annotated with a *new*, machine-checked citation tag, when an
        *informal* version of exactly this already exists and is already
        common: 74 distinct requirement ids cited in backtick-quoted doc
        comments across `openehr/tests/guarantees.rs`, `invariants.rs`, and
        `properties.rs` alone, unchecked by anything. Building the
        wide reading properly needs a new scanner (`openehr-assets`
        already has one shape of this, `regex_citations`, but for RM
        invariant calls, not doc-comment requirement ids; it is not a
        drop-in), a decision about what counts as "a conformance case" at
        all, and a decision about whether to formalise the citations
        already there or add a second, parallel convention beside them —
        each its own design question, not a mechanical add. Sized on the
        wide reading, this is its own item, not a sub-bullet of this one;
        left unscoped rather than started on a guess. The narrow reading
        (corpus-table index) is achievable and not yet attempted.

        **2026-09-08, the narrow reading.** `scripts/generate-corpus-index.py`
        (`--write`/check, the same convention as `generate-llms-files.py`)
        scans `corpus.md` and `json_corpus.md` for backtick-quoted ids —
        findings (`A-71`) and requirements (`K15.6`, `D3.13a`) — and
        generates `openehr/spec/corpus-index.md`: a reverse map from id to
        every place a run cites it, by file, section, and the citing line.
        Adds no new citation and no new convention; it makes the ones the
        two run reports already carry askable in the other direction. 24
        ids, 74 citations, first run. Wired into the `claims` CI job (a new
        step, not a new job) so a corpus run that adds a citation and
        forgets to regenerate the index fails the build the same way a
        stale `llms.txt` does. Both `corpus.md` and `json_corpus.md` gained
        a one-line cross-reference to it. Rows in `AGENTS.md` and
        `spec/audit.md`'s `claims` job descriptions updated to mention it;
        `check-docs.py`'s "12 CI jobs have a row" count is unaffected — a
        step, not a job. `check-trademarks.py` unaffected — the generated
        file does not use the openEHR mark in prose.
      - [x] 2026-12-29. The `openehr` CI test now invokes
        `python3 scripts/check-corpora.py` against two temporary pinned
        checkouts (`W0.45`). ADL run 18 and SDK run 4 matched the baseline
        locally for all 2,029 files. Missing results, duplicates and a
        swap hiding a regression fail the checker tests (`W-40`).
      - [ ] Confirm the first hosted run and record its link. The ADL
        checkout covers the reference and regression corpus. Coverage
        of the full CKM catalogue remains unverified.
- [x] **Close the corpus's open candidates, largest first** (`corpus.md`
      §Candidates; each needs its test and grammar reading before an `A-`
      number, `W0.19`). *Done 2026-09-03, run 3 (916 of 1,379 parsed):*
      (4) the unwrapped interval's kind, decided by token (`A-72`); the
      closed slot `A-71` had unlocked (`A-73`); the relop interval
      spelling `|>=0.0|` that surfaced behind it (`A-74`). *Done
      2026-09-04, runs 4–6 (969 of 1,379 parsed):* (1) and (5) together,
      temporal patterns and unwrapped temporal literals (`A-75`); (2),
      `primitive_kind`'s case-insensitive match, reproduced for real
      chasing `A-75`'s own residual (`A-76`); (7), a negative unwrapped
      number had no dispatch at all (`A-77`); (8), the `VACMCU` refusal
      `A-76` surfaced examined and closed with no code change — seven
      files share one boilerplate `SECTION` whose own cardinality and
      mandatory children contradict each other (the archetype's own
      defect, correctly refused), the eighth is the reference suite's own
      invalid fixture. *Remaining, correctly left open rather than forced*:
      (3) refusal names correct but unhelpful, and (6) the unused `+/-`
      spelling — neither has a next action a corpus run can supply; the
      Reference Model multiplicity decision moved to `plan.md`'s own open
      decisions, where a design call belongs. *Evidence:* run 6 in
      `corpus.md`, dated, with the counts. — **M**

      **2026-09-13: (3) closed too (`A-82`) — "neither has a next action" was
      wrong for this one, corrected rather than left standing.** Checked
      both halves against the real grammars (`openEHR/openEHR-antlr4`)
      rather than trusted from this item's own six-run-old wording, which
      turned out stale for the second case (the corpus's current message is
      "expected an attribute name", not "RM type name" as first recorded).
      Both constructs are genuinely outside ADL 2's grammar, so the
      refusals were never wrong — only the names, which now say what the
      writer actually did (an ADL 1.5-form `use_archetype` with no id code;
      ADL 1.4's `matches {*}` wildcard) instead of what the token happens
      to look like out of context. Message-only: run 7 (`corpus.md`)
      confirms the totals unchanged, byte-for-byte run 6's. (6) remains
      open, still unused in the corpus. Mutation-testing the fix found a
      real hang, not just a style question: the first lookahead loop hid
      its own exit condition in a match arm cargo-mutants could delete,
      the identical shape CI run 33775455452 already found once in this
      same module; rewritten as a `while let`, whose exit condition is
      the loop itself running out of tokens, matching that fix exactly
      (`A-82`, `spec/audit.md`).

### P2 — operability and evidence

- [x] **`Containerfile`, `docker-compose.yml`, `.devcontainer/`.** Thread #9
      lost an afternoon to a compose override; #21's whole review was "one
      `podman compose up` and it's running". Build `openehr-axa` as a
      static binary in a multi-stage image, compose it with nothing but a
      volume, and add a devcontainer so a Codespace boots the published
      image. *Evidence:* `podman compose up` answers `curl /openehr/v1/
      metadata` on a clean machine; the quickstart in `INSTALL.md` is the
      command, not a paragraph. — **M**

      **2026-09-08.** Two scope corrections against the task's own words,
      both because there is no publishing pipeline for `openehr-axa`
      images (it is `publish = false`, `AGENTS.md`) and standing one up is
      a maintainer-level release decision, not this task's to make:
      "static binary" is scoped to what is actually true — `rusqlite`'s
      `bundled` feature means no `libsqlite3` at runtime, but the binary
      still links `glibc`, so the runtime stage is `debian:bookworm-slim`,
      not `scratch` (the `Containerfile`'s own header comment says so, rather
      than let "static" overclaim). "Boots the published image" became
      "the devcontainer builds from the local `Containerfile`" —
      `.devcontainer/devcontainer.json` uses `rust:1.98-bookworm` (the
      builder stage's own base, since a Codespace needs the compiler the
      runtime stage deliberately drops), not an image nowhere exists to
      pull.

      Two real defects found only by actually building and running the
      image, not by reading the Dockerfile:

      1. No `.dockerignore` existed, so `COPY openehr ./openehr` (and the
         three crates beside it) sent each crate's `target/` — a combined
         ~37 GB on this machine — into the build context. The first build
         attempt looked hung for that reason; it was copying tens of
         gigabytes nothing downstream can use (a host `target/` cannot be
         reused by a different toolchain and path inside the image).
         Fixed by adding `.dockerignore` (`**/target/`, `.git/`); the four
         `COPY` steps went from indefinite to instant.
      2. Loco's own default environment is `development`
         (`loco_rs::environment::DEFAULT_ENVIRONMENT`) unless `LOCO_ENV`
         says otherwise, and nothing in the first version of the
         `Containerfile` set it — so the container would have silently loaded
         `config/development.yaml`, whose `binding: localhost` is exactly
         the mistake `config/production.yaml` (this task's own prerequisite
         fix, `development.yaml` bound to `localhost` being unreachable
         from outside a container) exists to avoid. Fixed with
         `ENV LOCO_ENV=production` in the runtime stage; confirmed by the
         container's own startup banner logging `environment: production`.

      One more found and fixed as a robustness improvement, not a
      network-only workaround: the runtime stage's original
      `apt-get install ca-certificates` duplicates a package the builder
      stage's `rust:*-bookworm` image already carries (it is
      `buildpack-deps`-based). Changed to `COPY --from=builder
      /etc/ssl/certs /etc/ssl/certs`, which removes a second,
      independent package-index fetch from the runtime stage entirely —
      worth doing regardless of any one day's network conditions, though
      it was this session's own flaky path to `deb.debian.org` (`apt-get`
      caught in an `Ign:`/re-`Get:` retry loop on the same 8.6 MB file,
      confirmed not podman-specific by a bare `curl` from the host timing
      out against the same mirror) that surfaced it. What was **not**
      changed in anything committed: verifying the build on this
      machine also needed `podman build --pull=never` plus a bind-mounted
      host `~/.cargo/registry`, because pulls to `docker.io` and
      `crates.io` were, independently, too slow or actively failing
      (`SSL_ERROR_SYSCALL` mid-transfer) today — neither belongs in
      `Containerfile` or `docker-compose.yml`, since a normal network needs
      neither, and baking in a local cache path would silently break the
      image for anyone without this machine's exact cache.

      Full, real verification, in order: `podman build` (multi-stage,
      producing `openehr-axa:test`) → `podman run` with the port, volume,
      and env vars `docker-compose.yml` declares → `cargo run --example
      generate_test_token` for a throwaway key → `curl
      http://localhost:5150/openehr/v1/metadata` → `200`. Then the actual
      committed `docker-compose.yml` itself, end to end: `podman compose up
      -d` (Podman's Compose v2 delegate) → the same `curl` → `200`, log
      line `environment: production`, `listening on http://0.0.0.0:5150` →
      `podman compose down -v`, clean teardown, no leftover containers,
      volumes, or images. `INSTALL.md` gained a "Run the HTTP service"
      section ending in exactly that `curl` command — the quickstart is the
      command, not a paragraph. `scripts/check-docs.py` and
      `scripts/check-trademarks.py` both clean; no Rust source changed, so
      no crate's `cargo test`/`clippy` run was needed.
- [x] **Publish measured numbers.** Add store commit and read benchmarks
      to `openehr-store/benches/store.rs` and an HTTP round-trip benchmark
      for `openehr-axa`, run them on a named machine, and put the numbers
      with their date and hardware in `BENCHMARKS.md`. Keep `W0.35`/`W0.36`:
      run, never gated. Then take #4's offer. *Evidence:* dated numbers in
      the file, reproducible by the command beside them. — **M**

      **2026-09-07.** The commit/read benchmarks could not go in
      `openehr-store/benches/store.rs` as literally written: that crate has
      no connection to round-trip through (its own bench file says so —
      "everything else in a write is a round trip to a server, which no
      benchmark in this process can measure honestly"), and adding
      `openehr-sqlite` as any kind of dependency of `openehr-store`, even
      dev-only, would be the exact inward-only layering cycle the `layering`
      CI job exists to catch. Went in `openehr-sqlite/benches/store.rs`
      instead — the crate with the real connection — which is consistent
      with, not a departure from, the store crate's own stated reasoning.
      New benches: `commit/composition`, `read/get_version`,
      `read/latest_version` (`openehr-sqlite`) and `http/read_composition`
      (`openehr-axa`, `tower::oneshot` in process, no socket opened).
      Numbers dated 2026-09-07 in `BENCHMARKS.md`, same machine as the
      2026-08-26 measurement it sits beside rather than replaces. `cargo
      test`/`clippy -D warnings` clean in both crates; `check-docs.py`'s
      `bench_crates` count moved from 2 to 4, mechanically, with nothing
      elsewhere in the tree asserting the old number. **Taking #4's offer is
      not done here** — posting to the thread is the maintainer's own
      action (`GOVERNANCE.md` §Machines do not decide), same as the
      Discourse reply draft.
- [x] **Supply chain: SBOM, `cargo-deny`, `cargo-audit`, push protection.**
      `SECURITY.md` names "no SBOM" as an open gap. Add `cargo auditable`
      builds and a CycloneDX SBOM per release artefact, `cargo deny check`
      and `cargo audit` as CI jobs (Dependabot only *alerts*), and turn
      secret-scanning push protection on. Trusted Publishing stays on its
      stated condition (`spec/trusted-publishing/`). *Evidence:* the jobs in
      `ci.yml` with rows in `AGENTS.md` and `spec/audit.md` (the `claims`
      gate requires them); the gap struck through in `SECURITY.md`. — **S**

      **2026-09-06.** Three of four done in full; the fourth narrowed rather
      than forced. Push protection: enabled via the GitHub API, verified with
      a `GET` immediately after (`{"status":"enabled"}`), against a
      repository with zero existing secret-scanning alerts — nothing
      retroactive to worry about. `cargo deny check` and `cargo audit`: a new
      `supply-chain` CI job, all eighteen crates including the eight fuzz
      crates (a check silently skipped on the fuzz crates would be exactly
      `W-13`'s shape again), one shared `deny.toml` at the repository root
      since there is no root workspace for either tool to find a config in on
      its own. Real findings along the way, not a rubber stamp: a yanked
      `chacha20` fixed by `cargo update`; two missing-but-legitimate licences
      added (`0BSD`, `CDLA-Permissive-2.0` for `openehr-axa`'s mail
      dependencies; `NCSA` for every fuzz crate's `libfuzzer-sys`); a `bans`
      false positive from `wildcards = "deny"` misreading this monorepo's own
      unversioned sibling path-dependencies as registry wildcards, reverted
      to the tool's own default; and three RUSTSEC advisories
      (`RUSTSEC-2026-0194`, `-0195`, `-0235`) confirmed unfixable by hand
      (`cargo update --precise` refused each, naming the exact upstream pin
      in `opendal`/`rust_decimal`) rather than assumed so, accepted with
      dated reasons in `deny.toml` and the workflow. **SBOM narrowed, not
      closed:** `cargo cyclonedx` verified and documented as a pre-publish
      step (`agents/publishing.md`), but no release has cut since, so no SBOM
      has yet accompanied a real one. `cargo auditable` (embeds a dependency
      manifest into a *binary*) has no target at all yet — `openehr-axa` is
      the one crate that builds a binary, and nothing distributes it
      anywhere (no Docker image, no release artefact); that gap belongs to
      the `Containerfile`/`docker-compose.yml` item below, not manufactured
      here. `SECURITY.md` updated to match exactly this state, not more.
- [x] **State the production perimeter.** `openehr-axa` has no TLS, no
      rate limiting, no read audit at the store (`db:D-04`, "fixed above the
      store"), no RBAC. Write the deployment statement — TLS terminated by
      a reverse proxy, what is and is not audited, that one PASETO key set
      is the whole authorisation model — into `openehr-axa/README.md` and
      `PHI.md` §Known limits, and add rate limiting at the router. *Evidence:*
      a reviewer can answer `PHI.md`'s questionnaire section from the
      documents alone. — **S**

      **2026-09-08.** Rate limiting: `tower_governor`'s `GovernorLayer`,
      layered over the whole router in a new `Hooks::after_routes` (nothing
      previously implemented that hook). Keyed on `GlobalKeyExtractor`, not
      the crate's own default (peer IP) — deliberately, and stated as such
      in three places (`after_routes`'s own doc comment, the README, and
      `PHI.md`): behind the reverse proxy this service is meant to sit
      behind, the peer IP this process sees is always the proxy's, so a
      per-IP limiter would silently become a global one anyway, while
      implying more protection than it delivers. Trusting
      `X-Forwarded-For` to recover the real caller was considered and
      rejected — the same shape of mistake `auth.rs` already refuses for
      identity, and not worth reopening for rate limiting. 50 requests
      burst, replenished one per second; verified directly (`tests/http.rs`'s
      own router-building fixture never calls `after_routes`, so it could
      not have caught a limiter wired up wrong or not at all — the same
      gap `install`'s test already closes for `before_run`): a new test in
      `src/app.rs` drives 51 requests through `after_routes`'s own output
      and asserts the 51st, and only the 51st, is `429`. Mutation-checked
      (`cargo mutants --re after_routes`): 1 mutant (the whole function
      body replaced with `Ok(Default::default())`), caught.

      The deployment statement itself: a new "§The deployment perimeter"
      section in `openehr-axa/README.md` (no TLS in this process — a
      reverse proxy terminates it; one PASETO key set is the whole
      authorization model, not authentication *and* authorization; rate
      limiting is global, stated with the reasoning above; read auditing
      is off by default and per-deployment), and four new bullets in
      `PHI.md` §Known limits carrying the same three points plus a
      cross-reference from the existing read-auditing bullet to the HTTP
      edge log `openehr-axa` can turn on. `PHI.md` §If you are filling in
      a questionnaire now points a deployer of `openehr-axa` at its
      README section directly, closing the evidence bar in the task's own
      words: the questionnaire is answerable from the documents, not
      assembled from source by the reviewer.

      Test count moved from 53 to 54 in three places (`README.md`,
      `openehr-axa/README.md`, and the new test itself) — `cargo test`
      confirms 54 (18 lib + 29 http + 7 tasks). `RUSTFLAGS="-D warnings"
      cargo clippy --all-targets` and `cargo deny check` both clean with
      `tower_governor` and its transitive dependencies (`governor`,
      `quanta`, …) added; the pre-existing `winnow`/`windows-sys`
      duplicate-version warnings `cargo deny` reports are unrelated,
      already present before this change, and are warnings under
      `deny.toml`'s policy, not failures. `check-docs.py` and
      `check-trademarks.py` clean.
- [x] **Assess the 144 unassessed database requirements (`db:D-11`).** In
      batches by section, `M3` and `S1` first as the finding recommends,
      then wire `scripts/check-databases-matrix-coverage.py` into CI once it
      would pass on day one. *Evidence:* the script green in CI; `D-11`
      closed. — **L**

      **2026-09-09, batch 1 of N: `M3` and `S1`, 27 of 144.** Read each
      against the real code (`openehr-store/src/schema.rs`, `record.rs`,
      `error.rs`, and every core crate's `Cargo.toml`), not assumed from the
      surrounding architecture. 15 landed `•` (a real test or an
      unambiguous structural fact — e.g. `M3.29` bounded-by-construction via
      `ColTy::Id(n)`/`Text(n)`, `M3.28` a real SQL clause plus `H5.13`'s own
      test), 11 landed `?` (true on inspection, not actively guarded —
      `S1.6`–`S1.12`'s "core MUST NOT" list, `M3.20`/`M3.21`/`M3.38`), 1
      landed `—` (`S1.21`, a statement about the specification's own
      structure, not this crate's code), 0 landed `✗`. Full account,
      row by row, in `spec/databases/audit.md` **D-11**'s own dated
      paragraph; the matrix rows themselves carry the per-requirement
      evidence. Found and fixed in passing: `D-11`'s own text listed `doc`
      as one of this file's marks — this matrix's Legend has only five
      (`•`, `~`, `?`, `✗`, `—`); `doc` belongs to the *library* matrix's
      legend, a different file. `check-databases-matrix-coverage.py`:
      144 → 117 missing. Still **not** wired into CI — 117 remain, so it
      would not pass on day one, exactly the condition this item's own text
      sets for wiring it in.

      **2026-09-09, batch 2: `C0`, 21 of 21 — the whole section.** `D-11`
      itself predicted this section would resolve like the library
      matrix's own `C0` rows, marked `doc`. Checked rather than assumed,
      and it could not resolve that way for the reason batch 1 already
      found: this matrix has no `doc` mark. 7 landed `—` (pure reading
      conventions and editorial-process rules — RFC 2119 interpretation,
      rationale, what counts as a departure, how an amendment is
      conducted — not claims about any crate's code at all), 9 landed `•`
      against real, already-existing checks (the ladder table in this same
      file, `check-docs.py`'s level-consistency and shared-block checks,
      the `schema` CI job running each dialect against its own server —
      the actual fix for `W-01`, `verify-schema.sh`'s row-present insert,
      all six dialect annexes' `M14.x` entries, and the literal absence of
      `07-`/`08-`/`14-` numbered files), 5 landed `?` (id-format and
      no-reuse-and-next-ordinal discipline, cross-directory qualification,
      and departure review — all followed in practice, none enforced by a
      script), 0 landed `✗`. Full account in `spec/databases/audit.md`
      **D-11**'s own dated paragraph. `check-databases-matrix-coverage.py`:
      117 → 96 missing.

      **2026-09-09, batch 3: `W16`, 18 of 18.** Repository/release
      conventions, more concretely checkable than `C0`'s prose. 11 landed
      `•` against real existing checks — `check-docs.py`'s crate counts,
      version-agreement, and level-consistency checks; `X15.15`'s
      cross-dialect DDL comparison (the actual mechanism that found
      `W-01`); `agents/publishing.md`'s documented pre-publish checklist;
      the `examples` CI job; direct inspection for two structural facts
      (every engine crate's `spec/` holds one dialect annex and nothing
      else; all eighteen crates declare their own `[workspace]`). 6 landed
      `?` (true by inspection, none independently tested). 1 landed `~`
      (`W16.12`, once `CHANGELOG.md` was found to exist but cover the eight
      crates as a set, not literally one-per-crate). 0 landed `✗`. **Found
      and fixed in passing, twice**: `16-repository-and-release.md`'s own
      text said the crates "currently share `0.2.0`" (six releases stale —
      `check-docs.py`'s version check reads this file but looks for
      phrasings this sentence does not use, so the drift passed through
      unflagged) and "No crate here has one yet" about a changelog
      (`CHANGELOG.md` exists). Both corrected in place, dated.
      `check-databases-matrix-coverage.py`: 96 → 78 missing.

      **2026-09-09, batch 4: `T11`, 14 of 14 — and a real defect found
      along the way, `db:D-13`.** Tracing `T11.8`'s own "no chain exists
      (`M3.16`)" back to its source turned up a genuine, five-week-stale
      self-contradiction: `03-storage-model.md`'s Digests section said no
      digest was stored anywhere and the chain did not exist, while
      `M3.16`'s own bullet two pages earlier already said *(amended —
      implemented)*, and the store-level table's own `M3.16`/`M3.39`–`M3.42`
      rows were already marked `•`. `openehr_version` has carried real
      `chain_previous`/`chain_content`/`chain_digest` columns since
      `f951556`, 2026-08-02. Fixed in both places the claim appeared
      (`03-storage-model.md` and `T11.8` itself, which also cited a
      three-engine count six weeks out of date and an "each algorithm"
      framing `M3.39` had already made moot) — full account in
      `spec/databases/audit.md`'s new **D-13**.

      The batch itself: 11 of 14 landed `•`, most citing evidence already
      on the matrix for a different id — `T11.15`/`T11.16`/`T11.17`/
      `T11.20` restate `G2.9`/`M3.36`/`X15.15`–`X15.16` exactly; `T11.18`
      restates `X15.18`; `T11.21` restates the `W16.9` row just added;
      `T11.10` cites the `mutants` CI job; `T11.13` cites `C0.8`'s own
      ladder; `T11.19` cites `ci.yml`'s own stated principle of invoking
      `verify-schema.sh` identically to a contributor; `T11.6` cites
      `openehr-sqlite/tests/concurrency.rs`, the same test `H5.4`/`R4.5`
      already use. 1 landed `~` (`T11.8`, corrected as above — real
      tamper-evidence coverage now, minus key-rotation specifically). 2
      landed `?` (`T11.11`'s narrowest-assertion style discipline; `T11.14`,
      vacuously true since no database crate currently has an `#[ignore]`d
      test). 0 landed `✗`. `check-databases-matrix-coverage.py`: 78 → 64
      missing.

      **2026-09-10, batch 5: `O10`, 13 of 13.** Operations — logging,
      install idempotence, schema versioning, connection security, backup,
      release evidence. 7 landed `•`, two of them from an exhaustive,
      direct finding rather than a pointer to an existing test:
      `openehr-store` and `openehr-sqlite` emit **no log line at all** —
      no `tracing`, `log`, `println!`, or `eprintln!` anywhere in either
      crate — which settles both `O10.2` (no stored content in a log) and
      `O10.13` (no bound parameter logged) at once. `O10.16` cites a real
      test (`openehr-sqlite/tests/conformance.rs` deletes the
      schema-version row from a database holding data and gets exactly
      the refusal the requirement names); `O10.4` cites `G2.13` and
      `verify-schema.sh`'s twice-run requirement; `O10.10` cites the
      `supply-chain` CI job and every crate's committed `Cargo.lock`;
      `O10.11` cites `agents/publishing.md`'s tag-as-part-of-publishing
      step; `O10.12` cites `T11.19`, which this requirement's own text
      already names. 5 landed `?` (backup format, connection encryption
      and TLS documentation — the latter two vacuously true, since no
      engine crate opens a live network connection yet — schema-version
      bumping discipline, and point-in-time restore as a logical but
      untested consequence of `M3.17`). 1 landed `—` (`O10.4a`, already
      self-classified *not applicable* in its own text). 0 landed `✗`.
      `check-databases-matrix-coverage.py`: 64 → 51 missing.

      **2026-09-10, batch 6: `X15`, 10 of 10 — plus two more copies of
      `db:D-13`'s stale premise.** Portability/dialect-boundary section,
      largely restating facts this file had already evidenced elsewhere:
      9 landed `•` (`X15.1`/`X15.14` restate `S1.1`/`M3.22`; `X15.2`
      restates `R4.11`; `X15.3` cites the one shared schema declaration;
      `X15.7`/`X15.8` restate `C0.14`/`W16.5`; `X15.12` cites `X15.15`/
      `X15.19`, named in its own text; `X15.13` cites the `Dialect`
      trait's own method list; `X15.20` restates `M3.35`), 1 landed `?`
      (`X15.17`, true after `W-01`'s fix, unenforced against a future
      copy), 0 landed `✗`. Assessing this section surfaced two more
      instances of `db:D-13`'s stale "no chain exists" premise —
      `X15.11` itself, and `openehr-oracle`'s own `M14.8` departure — both
      corrected in place, `D-13` extended to record all four. Full
      account in `spec/databases/audit.md`. `check-databases-matrix-
      coverage.py`: 51 → 41 missing.

      **2026-09-10, batch 7: `P6`, 9 of 9 — the first two genuine `✗` in
      the whole assessment.** Every prior batch (77 requirements) landed
      `0 ✗`. This one found two real, unmet requirements: `P6.16` (every
      search target must declare a kind — the framework exists, but no
      declaration exists for any of the seven real indexed columns) and
      `P6.7` (`find_compositions_by_archetype` returns every match,
      unbounded, no `LIMIT`, no page parameter — `openehr-axa` bounds it
      above the store, the same shape as `PR12.5`, so it joins that table
      rather than getting a bare `✗`). 4 landed `•` (`P6.4`'s seven named
      indexes confirmed in the one shared declaration; `P6.11`'s five
      required query capabilities exercised in `conformance.rs`; `P6.14`
      restates `M3.28`; `P6.19` restates `P6.18`). 3 landed `?`. Full
      account, including why neither `✗` is a documentation defect like
      `db:D-13`'s, in `spec/databases/audit.md`. `check-databases-matrix-
      coverage.py`: 41 → 32 missing.

      **2026-09-10, batch 8: `G2`, 8 of 8.** Schema generation — emission
      order, idempotence, identifiers — mostly structural fact rather than
      runtime behaviour, since the schema is declared, not generated. 7
      landed `•`: `G2.7` against `schema::TABLES`'s own const declaration;
      `G2.10`/`G2.11` against the shared `Dialect::ddl` default (no dialect
      overrides it — tables, then all indexes, then append-only, in that
      order); `G2.12` restates `M3.23`; `G2.14` against the `Idempotence`
      enum's own shape; `G2.17` against `openehr-mysql`'s real
      `index_idempotence` returning `Inline` while `openehr-mariadb` is
      deliberately left at the default; `G2.18` restates `X15.3`. 1 landed
      `?` (`G2.19` — true by inspection, longest identifier today 29
      bytes, nothing would catch a longer one). 0 landed `✗`.
      `check-databases-matrix-coverage.py`: 32 → 24 missing.

      **2026-09-10, batch 9: `V9`, 7 of 7 — every one a bullet.**
      Validation: validate before writing, the two-gate discipline, what
      a refusal reports, what validation does not claim. The first batch
      of the whole assessment where every requirement landed `•`, because
      `lib:A-23`'s own fix — validate the whole `Version` a caller sent,
      not just the `Composition` inside it — already built exactly what
      this section asks for, months before this assessment read it.
      Strongest single piece of evidence: `error::Violation::detail` is
      `&'static str`, so `V9.7` ("never a submitted value") holds
      structurally, not by discipline — a compile-time constant cannot
      embed a runtime value. `V9.9` cites `/metadata`'s own
      `not_implemented` list naming "archetype and template validation"
      by name. 0 landed `?`, `~`, or `✗`. `check-databases-matrix-
      coverage.py`: 24 → 17 missing.

      **2026-09-10, batch 10: `H5`, 7 of 7 — a third genuine gap, found
      in the code's own comment this time.** Versioning and history. 6
      landed `•` (`H5.3` restates `P6.11`; `H5.5`/`H5.6`/`H5.7` against
      `openehr_version`'s own table shape and columns; `H5.9` against
      `CommitError`'s four distinguishable variants; `H5.14` against
      `openehr_contribution` plus `M3.17`). `H5.11` is the batch's own
      `✗`: it requires `is_deleted` to be indexed, and
      `openehr_version`'s own doc comment claimed it was — none of the
      table's three real indexes name it. The comment asserted something
      about its own file the file did not do; corrected in place
      (`openehr-store/src/schema.rs`), `assets/schema.json` regenerated
      to match. Closer to `P6.16`'s shape (written in advance, never
      applied) than `D-13`'s (true once, then drifted) — full account in
      `spec/databases/audit.md`. `check-databases-matrix-coverage.py`:
      17 → 10 missing.

      **2026-09-11, batch 11: `PR12` and `R4`, 10 of 10 — closed.** 9
      landed `•` (`PR12.3a`/`PR12.4`/`R4.9` restate `M3.34`/`M3.15`/`M3.35`;
      `PR12.9` against `AuditDetails.committer`'s required, un-`Default`ed
      type; `PR12.10` against `openehr_contribution`'s own audit columns;
      `R4.3` against the same `V9.9` evidence; `R4.6` against every `Store`
      method taking a typed identifier, never a bare string; `PR12.8` and
      `PR12.11` each found in the code's own words — `openehr-axa/src/
      auth.rs` and `PHI.md` both cite their requirement by number). 1
      landed `?` (`R4.10`, plausible by construction, untested). 0 landed
      `✗`/`~`.

      **All 144 of the originally-unassessed 221 requirements now carry a
      mark** — `check-databases-matrix-coverage.py` reports zero missing
      for the first time since it was written. Three genuinely unmet
      requirements found along the way (`P6.7`, `P6.16`, `H5.11`) and one
      stale claim traced to four places and fixed (`db:D-13`) — real
      findings, not a clean pass manufactured by guessing. Wired the
      script into CI (`claims` job) per the item's own stated condition:
      it would pass on day one, because this is the day it does.
      `AGENTS.md` and `spec/databases/audit.md`'s own `claims`-job rows
      updated; `db:D-11` itself closed, "Medium, fixed". Full account in
      `spec/databases/audit.md`.
- [x] **A specification-release pin table.** One file — `spec/releases.md`
      or a section of `openehr/spec/index.md` — naming the RM, BASE, AM,
      TERM, QUERY, and ITS-REST releases every module here was transcribed
      from, with the date and the source file, the way `terminology.rs`
      already does for one of them. Then a re-vendor check: when a release
      moves, which modules to re-read. Thread #7 and #8 are about exactly
      this risk. *Evidence:* the table; `S1.16`/`K15.2` cite it. — **S**

      **2026-09-06.** `openehr/spec/releases.md`, checked against each
      specification repo's own GitHub API (tags/releases, and per-file commit
      history) rather than assumed from what was already cited in the tree.
      The honest result is not the tidy table the headline implies: only
      `TERM` has both a file and a date, and re-reading it today reproduces
      exactly what was read on 2026-07-31, since the cited file has not
      changed since. `RM` names a version target (1.1.0, matching the latest
      tag exactly) but no file. `BASE` and `AM` cite specific files that
      *have* changed on `master` since the last numbered release — confirmed
      by comparing blob shas at the tag versus `master` for one sampled file
      each, not merely by comparing dates. **Correction 2026-12-29.** The
      September review missed `am::AM_RELEASE`, which has named 2.3.0 since
      `fe01c63`. The matrix correctly marks `K15.2` satisfied. The version
      test now checks both JSON fields and equality after reading them back.
      The provenance gap for the sampled files remains. Both `S1.16` and
      `K15.2` cite the table. The "re-vendor check" the item's own text asks for is
      in the file: read `ITS-REST` first (its own latest release, `1.1.0`,
      postdates `openehr-axa`'s work on it by weeks), then `QUERY` (no
      citation to go stale — the first read is the first citation), then
      `BASE`/`AM` (confirmed drifted), `RM` last (stable, matches its tag).
- [ ] **An ambiguities register, and file it upstream.** SEC asked (#19)
      that spec inconsistencies not be discarded. Collect the spec silences
      and contradictions this tree has already adjudicated — `versions` typed
      `List` but described as a set, `is_modifiable` evaluation time, the
      `C_STRING` regex-in-list shape (`A-63`), `ARCHETYPE_HRID` vs
      `ARCHETYPE_REF` (`A-49`), the `TERM` repository that disagrees with
      the computable one — into `openehr/spec/ambiguities.md` with the
      disposition each got, and open one openEHR tracker issue per entry.
      *Evidence:* the file, and issue links beside each entry. — **M**

      **2026-09-09, the register itself.** `openehr/spec/ambiguities.md`,
      all five named entries, each with the specific citation (grammar
      files, class definitions, module docs) rather than a restated
      summary — the `TERM` repository's exact disagreeing codes, the three
      ADL identifier grammars' exact differences, `C_STRING`'s one
      interpretive decision beyond the type fix, `is_modifiable`'s
      not-yet-implemented status stated plainly rather than implied
      finished, and `versions` List-vs-Set noting FerroEHR's own `#2674`
      rather than duplicating it. Linked from `openehr/spec/index.md`.
      **Filing upstream is not done here** — opening issues against an
      openEHR tracker on this project's behalf is a maintainer action
      (`GOVERNANCE.md` §Machines do not decide), the same footing as the
      Discourse reply draft and the benchmarks thread post. Every entry
      says "Filed upstream: not yet" (two — `is_modifiable` and `versions`
      — cite FerroEHR's own existing tracker numbers instead, since those
      were filed by thread #6, not by this project). `check-docs.py` and
      `check-trademarks.py` clean; the latter correctly does not scan
      `openehr/spec/*.md` at all (`ROOT.glob("*.md")` is root-level only),
      so this file joining `corpus.md`/`json_corpus.md`/`releases.md`
      outside its scope is consistent, not a gap.
- [x] **A conformance runner anyone can point at any server.** Thread #16's
      `scripts/conformance.sh` with bring-your-own-SUT is the model: a
      catalogue of HTTP cases against ITS-REST, runnable against
      `openehr-axa`, EHRbase, or FerroEHR, with verdicts committed. Start
      with the eleven endpoints that exist. *Evidence:* the runner, a
      committed run against `openehr-axa`, and one against a stock EHRbase.
      — **M**

      **2026-09-08.** "The eleven endpoints" turned out not to be one shared
      catalogue's worth, checked directly against a real, running EHRbase
      2.35.1 rather than assumed: `POST /ehr`'s request body genuinely
      differs between the two (a caller-built `Ehr` here, query parameters
      or an `EHR_STATUS` body there); every composition and contribution
      case is blocked on template infrastructure this tree does not have
      (`OPT 1.4 ingestion`, a separate P1 item — EHRbase refuses a
      template-less composition outright, confirmed by posting one); and
      `GET /composition` (search) and `GET /metadata` are not part of
      ITS-REST at all, absent from EHRbase's own OpenAPI paths, with nothing
      to check them against. What is genuinely shared, checked and
      landed: reading an EHR that exists, and reading one that does not —
      [`openehr-axa/scripts/conformance.sh`](openehr-axa/scripts/conformance.sh)
      plus [`openehr-axa/examples/generate_test_token.rs`](openehr-axa/examples/generate_test_token.rs)
      (a throwaway PASETO keypair and token, for running it by hand), with
      both required runs committed and dated in
      [`openehr-axa/spec/conformance-runs.md`](openehr-axa/spec/conformance-runs.md)
      — `2 passed, 0 failed` against `openehr-axa` (a keypair from the new
      example, `cargo run -- start`) and against a real EHRbase 2.35.1
      (`podman`, no Keycloak needed despite the upstream compose file making
      it a startup dependency — confirmed by using Basic auth successfully
      without it, not assumed). Three genuinely new, verified divergences
      fed back into the "ITS-REST completeness" item above rather than
      re-stated here. A small claim next to the item's own headline, and
      the honest one — two endpoints, not eleven, with the other nine's
      blockers named precisely enough that closing this further is now a
      matter of sequencing (OPT ingestion; deciding `POST /ehr`'s contract;
      renaming two paths to `versioned_composition/...`), not investigation.
- [ ] **Close `A-40`'s own residual wording and the matrix dates** after
      each P1 item lands, not at the end — the register said this file's
      predecessor "went stale as capability was added underneath it" and
      that is `W0.4` read backwards. — **S**, recurring

      **2026-12-29 pass** after corpus run 22. Updated `A-40` and
      the `K15.43` tests for replaced and excluded reference targets.

      **2026-12-29 pass** after corpus run 21. Updated `A-40`, the
      validation tests in the matrix, and the old multiplicity assumption
      in `K15.32` to agree with `K15.39`.

      **2026-12-29 pass** after corpus run 20. Recorded the new shared
      limit in `A-40` and the `K15.43` tests in the matrix.

      **2026-12-29 pass** after `K15.47`. Updated the count to 47 and
      recorded the annotations reader in `A-40`. All 13 open §15
      requirements remain open, including whole-file parsing.

      **2026-12-29 pass** after the external regression check. Corrected
      `A-40` on ordering markers, partial flattening and slot assertions.
      The matrix now separates the 13 open §15 requirements from `S1.21`
      and dates the recount. No requirement moved status.

      **2026-12-17 pass**, after `A-148`–`A-150` (three `am::cadl` fixes
      in one night). `openehr/spec/conformance-matrix.md` was stale in two
      places: `K15.5`'s citation list stopped at `A-77`, and the `K15.6`–`K15.7`
      row counted four refusals in a test that now has three. Both corrected.
      `A-40`'s own paragraph, `src/am/mod.rs` and the `am::cadl` module doc
      were already current. `openehr-rust.github.io/content` still carries the
      old text until the site is next synchronised and published (owner).

      **2026-09-07 pass.** No P1 item landed since the last pass — this
      session's own work (Supply chain, the release pin table) is P2, not
      capability under `am::cadl` — but checked anyway rather than assumed
      clean, and found one real drift: `A-40`'s own "sixteen requirements
      have no code" paragraph still named a closed `ARCHETYPE_SLOT` as
      something `am::cadl` could not read, alongside `SIBLING_ORDER`. `A-73`
      closed that gap on 2026-09-03, the same day, and `src/am/mod.rs`'s own
      module doc was corrected at the time — this one paragraph in
      `openehr/spec/audit.md` was not. Corrected in place, dated, citing
      `A-73`; the sixteen-count itself is unaffected (a closed slot was
      description within `K15.5`'s already-unmet scope, not its own id).
      `conformance-matrix.md`'s `K15.5` row was already current (cites
      `A-72`–`A-77` by name) and needed no change. Checked and found nothing
      else stale in `A-40`'s text against the current `am::` module docs.

      **2026-09-12 pass.** Five `am::`/`base::` capability commits landed
      since the last pass — `A-45` (`C_DATE`/`C_TIME`/`C_DATE_TIME`/
      `C_DURATION` in `am::validate`), `A-46` (`C_PRIMITIVE_OBJECT.node_id`),
      `A-47` (`Terminology_code`/`Terminology_term`, `base::`, not §15),
      `A-48` (`C_PRIMITIVE_OBJECT.assumed_value`), `A-49` (`ArchetypeHrid`,
      fixing the ADL header readers' grammar) — the most since any prior
      pass. Checked each against `A-40`'s own prose and every `K15.*` row
      individually, by diff rather than by assumption, and found **no
      drift this time**: `A-40` already speaks at a level none of the five
      changes: the "unmodelled primitive kind" example in its `K15.18`–
      `K15.23` paragraph was always generic, not naming date/time/duration,
      so `A-45` narrows the real gap without falsifying the sentence
      describing it; the two `node_id`/`assumed_value` additions
      (`A-46`, `A-48`) are pure field additions `A-40` never asserted were
      missing; `A-47` is a `base::` type outside §15 entirely; and `A-49`'s
      header-reader fix changes what type a header field holds, not
      whether the reader still stops at the header — exactly the boundary
      `A-40` and the matrix's `K15.5`/`K15.6`–`K15.7` rows already state.
      `am/validate.rs`'s own module doc, which `A-40` explicitly defers to,
      was itself updated in the same commit as `A-45` and remains
      consistent with `A-40`'s text. No matrix row touched by any of the
      five commits.

      **2026-09-13 pass.** Two P1 items landed since the last pass — bounded
      AQL execution (`db:S1.6`, `openehr-store`) and `A-82` (two corpus
      refusal messages, `am::cadl`) — neither touching §15 scope: the AQL
      work is the *store's* own spec tree, a different requirement
      namespace (`db:` not `lib:`), and `A-82` only renamed two messages a
      construct outside ADL 2's grammar already correctly refused, not a
      construct §15 tracks as missing. Checked and confirmed no drift from
      either, the same way the 2026-09-12 pass checked its own five
      commits — by diff, not assumption.

      That check turned up something the two prior passes had not, because
      neither had re-read this far back: `A-40`'s own **"Evidence a reader
      can check"** paragraph, written at the original 2026-08-26 reversal
      and never revisited by either pass since, claimed "no parser module,
      no flattening, no retrieval" — false, and had been since 2026-08-30
      (`am::repository`, `K15.24`–`K15.27`) and 2026-09-02 (`am::cadl`,
      `K15.5`–`K15.7`), both landed and both already named by `A-40`'s own
      status line, just never checked against this older sentence. Its
      row count ("twenty-two … spec … fourteen … •") was the same
      original-day snapshot, also unrefreshed. Both corrected in place in
      `openehr/spec/audit.md`, dated, with the real count re-derived
      mechanically (32 `K15.x` ids: 15 `spec`, 17 `•`, expanding every
      ranged row) rather than retyped from memory, and reconciled against
      the existing "sixteen … 2026-09-03" figure via `git log` on
      `conformance-matrix.md` — no `K15.x` row has changed *status* since
      that date; the one-id difference is `K15.32`, born already `•` the
      same day (`A-71`), a same-day sequencing artefact between two edits
      rather than a requirement satisfied and never counted.
      `conformance-matrix.md` itself needed no change: its own 2026-09-03
      derivation (`S1.21`'s row, "seventeen of thirty-three … sixteen
      spec") already includes `S1.21` in the denominator the way `A-40`'s
      §15-only count does not, and both are still correct today — verified
      by the same `git log` pass, not assumed because the arithmetic
      happened to reconcile.

### P3 — larger scope, or awaiting a decision

- [x] **ADL 1.4 body parsing and conversion** (`K15.8`, `K15.52`, `A-198`).
      2026-12-31: `am::convert_adl14` converts 563 of the 593 `.adl` files in
      `openEHR/adl-archetypes` (`openehr/spec/corpus.md`, run 25). `invariant`
      sections are still refused, and wait for `rules` (`K15.10`).
- [x] **Merging an archetype with its parent** (`K15.12`, `K15.13`, `K15.43`).
      2026-12-24: `am::flatten`, one level for each call. 207 of the corpus's 267
      specialised archetypes merge (`openehr/spec/corpus.md`, run 16).
- [x] **Merging a whole lineage through a repository** (`K15.44`, `A-183`).
      2026-12-24: `am::flatten_with_repository`, which `validate_with_repository`
      uses for the archetype it is given and for each filler.
- [x] **A filler that specialises the archetype a slot names** (`K15.41`).
      2026-12-24: `validate_with_repository` follows its parents to find out.
- [x] **Which archetypes a slot lets in** (`K15.45`, `K15.46`, `A-184`).
      2026-12-24: `include` and `exclude` are evaluated, and so are the regular
      expressions of a `C_STRING`.
- [ ] **The rest of flattening** (`K15.11`), including shared counts outside
      the optional case, ambiguous replacements, and references inside
      excluded targets (`K15.43`). — **M**
      - [x] 2026-12-30, write a `use_node` inline when restated with the
        same target alongside deeper path edits (`lib:K15.43`).
      - [x] 2026-12-29, follow a unique replacement at each step of a
        `use_node` path. Preserve constraints at a locally counted reference
        when the target is excluded (`A-189`). ADL 2 §9.5.6 leaves explicit
        retargeting outside the language.
      - [x] 2026-12-29, resolve local `use_node` targets during validation
        and check the target's class and inherited count during flattening
        (`A-188`).
      - [x] 2026-12-29, multiple optional replacements of one optional
        container member share its upper bound through later merges and
        JSON round trips. Corpus run 20 merged 212 of 267, including all
        65 marked `PASS`. Two redirected references remain unsupported.
- [ ] **Template expansion and the operational template** (`K15.14`,
      `K15.15`, `K15.17`). — **XL**
- [ ] **RBAC/ABAC and multi-tenancy** — decide, in `plan.md` §Non-goals or
      as a `db:` requirement, whether this repository will ever carry them.
      Thread #18's argument for one open edition applies to whatever *is*
      shipped; it does not oblige shipping everything. — decision
- [ ] **A hosted sandbox** (thread #13: serverless, nightly wipe, demo data
      only) — only after P2's perimeter statement, rate limiting, and the
      compose image exist, and only with synthetic data (`PHI.md`
      §Development data). — **M**, gated
- [ ] **A second maintainer.** The bus factor is one (`MAINTAINERS.md`), and
      the thread's kindest critique of FerroEHR (#1's own caveat) is the same
      sentence. The Collabrathon on 5 November and EHRCON26 on 22–23
      September are where the conversation starts (outreach §11). — **L**,
      human
- [x] **BMM-driven cross-check of the RM.** FerroEHR generates its spec
      layer from BMM/XSD/OpenAPI (#8). Generation is out of scope here, but a
      *test* that reads the published BMM and asserts every class and
      attribute has a field in `openehr::rm` — or is listed in `01-scope.md`
      as deliberately absent — would catch the next `db:D-07` (four `VERSION`
      attributes silently dropped) before a reviewer does. — **M**

      **Scope investigated, not started, 2026-09-12.** Two premises checked
      before writing anything, one confirmed easier than expected and one
      confirmed harder.

      **Easier: the BMM itself.** `openEHR/specifications-ITS-BMM` is
      Apache-2.0 (unlike `adl-archetypes`, which has no licence file and is
      therefore read where it sits, never vendored — `openehr/spec/
      corpus.md` §Licence) — a specific `.bmm.json` file could actually be
      committed as a fixture, not only pointed at through an env var. The
      RM's own JSON serialisation (`components/RM/json/
      openehr_rm_1.2.0.bmm.json`, ~90 classes, ~20,000 lines) is a regular,
      parseable schema: `class_definitions.<NAME>.properties.<name>` is
      either `P_BMM_SINGLE_PROPERTY` (`type`, `is_mandatory`) or
      `P_BMM_CONTAINER_PROPERTY` (`type_def.container_type`/`type_def.type`,
      `cardinality`). `serde_json` reads this with no new parser and no new
      dependency.

      **Harder: there is no RM-side list to compare it against.** The
      task's own premise — "asserts every class and attribute has a field
      in `openehr::rm`" — needs, for each of ~90 Rust types, the list of
      field names `serde` actually (de)serialises. Rust has no runtime
      reflection, and this crate derives `Serialize`/`Deserialize` directly
      on hand-written structs rather than through a schema-generating macro,
      so nothing today can answer "what are `Composition`'s field names" by
      inspection. Two ways to get one, both real costs rather than a test
      body:

      1. A `schemars`-shaped dependency, deriving a JSON Schema per RM type
         and reading field names back out of *that*. A genuine new
         dependency in `openehr`'s own `Cargo.toml` — every one there
         carries a justifying comment — which puts this on the same footing
         as the still-undecided `regex` item above: a maintainer decision
         about what this crate depends on, not something to add silently
         inside an unrelated test.
      2. A hand-maintained table, `RM class → field list`, checked by eye
         against `openehr::rm`'s own source once and then trusted. This is
         exactly the shape `W-13` already named a defect in this repository:
         "a guard whose input list was written by hand" — a second,
         independent list that agrees with the code on the day it is
         written and silently stops being checked the day either one
         changes without the other.

      Neither is a small addition to what the task describes; both are
      decisions, not code, the same footing `tasks.md`'s own `regex` item
      already stands on. Re-sized **L**.

      **The narrow pilot this re-scoping would otherwise propose has
      already been run, once, by hand — that is what `db:D-07` is.**
      Checked while investigating this item rather than assumed: `D-07`'s
      own finding text reads the RM 1.1.0 BMM for exactly `VERSION`,
      `ORIGINAL_VERSION`, and `AUDIT_DETAILS`, and found and fixed the same
      four dropped attributes this task's own motivating example names —
      it is not a hypothetical near-miss this task is worried about, it is
      the one real instance of the exact defect class this task exists to
      prevent from recurring. What `D-07` did not do, and what remains the
      actual gap, is make that check *standing*: it read one class family
      once, by a person, rather than every class, automatically, on every
      push. Turning it into that is exactly the two-way dependency decision
      above — a one-off manual read does not need Rust reflection, because
      a person did the field-matching; a repeatable one does.

      *Done 2026-12-08*, by a third way that needed neither: a document is
      built for each class from the published model and read and written
      (`openehr-assets/tests/rm_attributes.rs`, `lib:J9.17`). It found
      `lib:A-101` (fixed), `A-103` and `A-104`.
- [x] **Apply the accuracy rules in `validate()`** (`lib:A-102`). — **S**
      *Done 2026-12-08;* it also found and fixed `lib:A-105`. `A-106` (typed
      attributes) was fixed 2026-12-10, not released (`lib:D3.21c`), including
      `FEEDER_AUDIT` and `PARTICIPATION.time`.
- [x] **Read `CONTRIBUTION.versions` as `OBJECT_REF`** (`lib:A-103`). — **M**
      *Done 2026-12-13* (`lib:V8.16a`): `Contribution::new` takes
      `Vec<ObjectRef>`, `from_version_ids` keeps the old argument; breaking,
      not released.

### Release 0.13.0, 2026-12-05

- [x] **Publish 0.13.0.** All eight on crates.io 2026-12-05 from `44bec6e`,
      checksums verified against the registry; tagged `v0.13.0`; an SBOM per
      crate is on the GitHub release; the publish-age waiver is recorded in
      `spec/audit.md`. It carries `db:D-37` to `D-40` and `lib:A-89`, marked
      "not committed or released" below as of 2026-12-04.
- [x] **Check the C compiler requirement** of `openehr-postgresql` on every
      supported platform. Meant to precede the release; not done separately.
      — **S**
      *Done 2026-12-07:* a C compiler is enough where it was possible to tell; the
      table is in `openehr-postgresql/README.md`. No supported-platform list
      exists, so these are the ones that could be run.

- [ ] **Decide the old, unmerged branches** (none touched 2026-12-05/06). On
      GitHub, GitLab and Codeberg: `chore/publish-pages-via-subtree` (the site
      publish script; see `W-24`), `chore/github-topics-for-outreach`,
      `chore/publish-openehr-loco`, `chore/sync-fuzz-lockfiles-and-node-pin`,
      `refactor/lily-design-system-npm`. Local only, so deleting loses them:
      `feat/its-rest-versioned-composition-paths`,
      `feat/openehr-cdr-subprojects`. Merge, rebase or delete each; compared by
      commit, not by feature, so some may be redone on `main`. A Dependabot
      branch for `adapter-static` 4.0.1 also remains on GitHub. — **S**, owner

### Release 0.12.0, 2026-12-03

- [x] **Publish 0.12.0.** All eight on crates.io 2026-12-03, verified against
      the registry; tagged `v0.12.0`; the publish-age waiver is recorded in
      `spec/audit.md`.
- [ ] **Explain two one-off coverage failures.** On 2026-12-03
      `bin/test-coverage` failed once for `openehr-store` and once for
      `openehr` on a loaded machine; neither recurred in 12 reruns and no log
      was kept of the cause. Keep the full output when it happens again. — **S**
      - [x] 2026-12-29. `bin/test-coverage` now prints the private log path
        for each failed workspace (`W0.41b`). `scripts/test_coverage_runner.py`
        simulates a measurement failure, sends incomplete coverage to the
        real checker, then passes a third workspace. Both logs survive and
        the command exits nonzero. The original cause remains unknown.
      - [x] 2026-12-29. A separate local failure retained its log.
        Homebrew Rust preceded rustup and lacked `llvm-profdata` at
        Cargo's expected path. The script now selects nightly's binaries
        directly (`W-41`).
      - [x] 2026-12-29. The annotation reader's integration coverage was
        attributed to a second source path. Coverage now disables compiler
        wrappers so the unit and integration hits share a path (`W-41`).
- [x] **Reduce AQL stack use in unoptimised builds** (`lib:A-88`).
      2026-12-29. Moved pending `FROM` operators and grouped conditions
      off the thread stack. Kept the limits at 128. All 54 AQL unit tests
      passed locally in debug and release, including parse, render and
      reparse at 2 MiB and 1 MiB respectively (`lib:Q12.15c`). The
      `bench` job now also runs the optimised library tests.
- [x] **Review the documentation in full.** The 2026-12-03 pass corrected
      versions, counts, and release statements; it did not reread `README.md`,
      `index.md`, `CONTRIBUTING.md`, the tutorials, or the skills for accuracy.
      — **M**
      *Done 2026-12-07* for the files named. The README's Rust snippets were
      compiled and all but the DDL one run; one did not compile and one failed
      at run time. Four files gave three different counts of unbuilt archetype
      requirements, now checked by `check-docs.py`. Nothing re-compiles the
      README snippets in CI. `agents/`, `INSTALL.md` and the other root
      documents were not reread.
- [ ] **Delete the merged branch** `production-readiness-2026-11-27` on the four
      remotes once nobody needs it. — **S**, owner
- [x] **`pnpm run sync:lily` is broken.** `bin/sync-lily.mjs` fails on a
      missing helper
      (`lily-design-system-svelte-theme-picker/ThemePicker.svelte`). Fix the
      source path. — **S**
      *Done 2026-12-14:* Lily moved each helper to a top-level package
      (`lily-design-system-svelte-theme-picker/`), out of
      `lily-design-system-svelte-helpers/`. The script reads them there now, and
      ran clean against a sparse checkout of Lily `7076ab4a6` (15 components, 2
      helpers, 6 themes). The vendored files were **not** updated: that run would
      change about 24,000 lines, most of them theme CSS, which is a decision about
      the site's look rather than a fix — left for whoever re-vendors.
      *Re-vendored 2026-12-16* at the owner's word, from Lily `48e7c320b`. The
      new components import a shared `dev-warning` module, and the pickers are
      now an icon button and a listbox imported from
      `@lilydesignsystem/svelte-headless`; the script copies those modules and
      writes `src/lib/lily/headless.js`, which `vite.config.js` aliases. Built,
      links checked, and the home and specification pages screenshotted. Then
      driven in headless Chrome over the DevTools protocol: both picker menus
      open, choosing Dracula loads `/themes/dracula.css` and sets
      `data-theme`, and all 36 pages fit a 375 px phone viewport (scroll width
      equals client width). An earlier 390 px screenshot that seemed to overflow
      was headless Chrome's 500 px minimum window, not the site.
      *2026-12-06:* it now checks every source before removing anything, so a
      failed run leaves the vendored files alone (tried against a stand-in
      tree). The path is not fixed: no Lily checkout was on the machine.
- [x] **Re-resolve the remaining lockfiles.** A full `cargo update` in
      `openehr-assets`, `-axa`, `-sqlite`, `-postgresql` and the PostgreSQL fuzz
      crate failed on 2026-12-03 because a needed `pin-project-lite` was younger
      than the publish-age limit. — **S**
      *Done 2026-12-07:* all five updated; no version added is younger than two
      days. `hyper` 1.13.1, `getrandom` 0.4.4, `memchr` 2.8.4, `block-buffer`
      0.12.2 and `ctutils` 0.4.9 were held back as too new. The two-day limit
      was not in force in the shell that ran this, so the ages were checked
      against crates.io by hand.
- [ ] **Run the mutation check before a long-lived branch merges.** CI runs it
      only for pull requests and pushes to `main`, so weeks of branch commits
      reached it at once with 21 misses and timeouts. — **S**
      - [x] 2026-12-29, local `review-container-and-backlog` against
        `03a0414`, including the working tree. Of 30 `openehr` diff mutants,
        19 were caught and 11 did not compile. None survived or timed out.
        The `openehr-store` and `openehr-sqlite` source diffs changed
        documentation only and produced no mutants. Repeat for subsequent
        source changes before merging.
      - [x] 2026-12-29, changes since `45c4bda`, including the annotations
        reader and optional alternatives. Of 55 `openehr` mutants, 46 were
        caught and nine did not compile. Of 24 `openehr-archetype` mutants,
        17 were caught and seven did not compile. None survived or timed out.
      - [x] 2026-12-29, the deferred `openehr` change from `496fd8e`
        through `1f9a116`. Of 49 mutants, 33 were caught and 16 did not
        compile. None survived or timed out.
      - [x] 2026-12-29, the deferred `openehr` change from `1f9a116`
        through `dfc96778b5df`. Of 24 mutants, 19 were caught and five did
        not compile. None survived or timed out.
      - [x] 2026-12-29, nested `use_node` expansion inside excluded targets
        (`openehr/src/am/flatten.rs`). Of 10 mutants, eight were caught and
        two did not compile. None survived or timed out.
      - [x] 2026-12-30, `component_terminologies` (`lib:K15.48`),
        `openehr-archetype` integration, restated `use_node` flattening
        (`lib:K15.43`), and `parse_adl2` (`lib:K15.49`). `openehr`: 7 + 5 + 22
        = 34 mutants (27 caught, 7 unviable); `openehr-archetype`: 12 mutants
        (8 caught, 4 unviable). None survived or timed out.
- [ ] **Reply on issue #3** (the FerroEHR author), open since 2026-09-01; the
      last comment is the owner's. — **S**, owner

### Audit intake 2026-11-25 — three external audits, unverified until reproduced

Taken from three audit reports at commit `320e1e8` (since removed from
`docs/audits/`). Per `W0.3` none of these is a fact until reproduced here; a
finding that does not reproduce is closed with that said. Findings that
reproduce go to the audit register (`W0.4`) before any fix lands.

**Software engineering / VS Code audit** (GPT-6.2 Astra, high):

- [x] **Nightly fuzz and coverage jobs select the stable compiler.** All eight
      fuzz jobs failed at "Build fuzz targets": `rust-toolchain.toml` outranks
      `rustup default nightly`, so `-Zsanitizer=address` is rejected. Set
      `RUSTUP_TOOLCHAIN=nightly` on the fuzz and coverage invocations and
      print `rustc -Vv` in the same environment. Done when every fuzz target
      reaches its run step and coverage measures with nightly. Preserve the
      floors; the store reported 96 uncovered lines against a floor of one,
      and `cadl_contract` failed under coverage and on the MSRV job —
      follow up each separately. — **S**
      *Edited 2026-11-25, not yet verified:* `RUSTUP_TOOLCHAIN=nightly` set on
      the fuzz install/build/run steps and the coverage job in `ci.yml`. Close
      this only after a pushed run shows nightly in `rustc -Vv` and the fuzz
      matrix reaching its run step.
      *Verified 2026-12-03:* CI run 47183521142 on `1fa7aa7`:
      all fuzz and coverage jobs green.
- [x] **The documented pre-PR loop exits 0 on failure.** The `echo "FAIL $d"`
      loop in `CLAUDE.md`/`CONTRIBUTING.md`/`INSTALL.md` takes `echo`'s status.
      Give per-crate clippy+test one script accepting a crate directory,
      aggregate failures as `bin/make-ci-minimum-supported-rust-version`
      does, exit nonzero. Test with a deliberate early failure. Also align
      with CI (`RUSTFLAGS="-D warnings"`, `--all-targets`). — **S**
      *Done 2026-11-25 (not yet committed):* `bin/check-crates [dir…]`; a
      missing early crate followed by `openehr-assets` exits 1 and names it,
      all-pass exits 0. The six loops in `INSTALL.md`, `CONTRIBUTING.md`,
      `AGENTS.md`, `CLAUDE.md`, `agents/auditing.md`, `agents/publishing.md`
      now call it. CI's matrix has not been switched to it yet.
      *Verified 2026-12-03:* `bin/check-crates` is committed and
      passes over all ten crates.
- [x] **Six fuzz lockfiles fail `cargo metadata --locked`** (`openehr-fuzz`,
      `-store-fuzz`, `-mariadb-`, `-mssql-`, `-mysql-`, `-oracle-fuzz`; the
      `openehr` dependency recorded at 0.10.0, manifest says 0.11.0). The
      working tree already has uncommitted lock edits: review and commit
      them, then add full `cargo metadata --locked --format-version 1` per
      manifest to the version-change checks (`--no-deps` missed this). — **S**
      *Done 2026-11-25 (not committed):* reproduced on a `git archive HEAD`
      (exit 101); the pending lock edits are 15 lines of `0.10.0` → `0.11.0`
      and nothing else, and with them all 18 resolve. `bin/check-locks`
      added, a step in the CI `claims` job, and a note in
      `agents/publishing.md`. Commit the six locks with it.
      *Verified 2026-12-03:* `bin/check-locks` resolves all 18; committed.
- [ ] **VS Code setup.** Recommend `rust-lang.rust-analyzer` in
      `.vscode/extensions.json`; document Open Folder at root vs single
      crate; do not set `linkedProjects` without a measured need. Add a
      CodeLLDB launch for `openehr-sqlite` example `01_store_a_record` with
      `CARGO_PROFILE_DEV_DEBUG=full` at build time, a task for the per-crate
      script above, and one for the SQLite conformance test. Verify problem
      matcher paths resolve under a root-opened folder. — **S**
      *Written 2026-11-25, not yet verified in a desktop VS Code:*
      `.vscode/{extensions,launch,tasks}.json` (rust-analyzer + CodeLLDB; the
      SQLite tutorial launch; tasks for `bin/check-crates`, one crate, SQLite
      conformance, `bin/check-locks`, `check-docs`) and `!.vscode/` in
      `.gitignore` (a global ignore otherwise hides them). The three files
      parse. Still to observe: the debugger stopping with variables, a
      diagnostic click opening `openehr/tests/cadl_contract.rs` from a
      root-opened folder (the `${input:crate}` in a problem matcher's
      `fileLocation` is the part least sure to resolve), and navigating
      `Store`.
      *2026-12-28:* documented both ways to open the repository in
      `CONTRIBUTING.md`. The crate picker includes the focused crates.
      `scripts/check-docs.py` rejected the old picker (`W-38`).
- [ ] **Check the current dev container from VS Code.** The Fedora
      `devcontainer` stage replaced the former Docker-in-Docker setup.
      Verified 2026-12-28 with rootless Podman on ARM64, using the cached
      toolchain and the repository toolchain file mounted read-only.
      The offline build and post-create commands passed as UID:GID
      `1000:1000` with Rust and Cargo 1.99.0, Clippy, and rustfmt.
      Still to run from **Reopen in Container** are the SQLite tutorial
      and a request to the metadata route. An offline Podman scratch build
      using the repository's `.containerignore` copied `openehr/control`
      and excluded `openehr/target/sentinel`. See `INSTALL.md` for host Compose.
- [x] **Coverage is not comparable local vs CI.** `make test-coverage` runs
      Tarpaulin for `openehr` only; CI uses nightly LLVM coverage and the
      `coverage-floor.tsv` ratchet. One command producing LCOV and calling
      `scripts/check-coverage.py`, for the three CI workspaces; confirm a
      lowered test fails identically in both (`W-23`, `W0.41`). — **M**
      *Done 2026-11-25 (not committed):* `bin/test-coverage [workspace…]`
      now runs nightly `cargo llvm-cov` then `check-coverage.py` (was
      Tarpaulin on `openehr` only), and the CI `coverage` job calls it. Run
      locally on `openehr-store`: passes at 1 uncovered line / floor 1 — so
      CI's reported 96 was the stable-toolchain bug, not real; with the floor
      temporarily set to 0 it fails naming `record.rs:166` (floor restored).
      `openehr` and `openehr-sqlite` not yet run through it; `openehr`'s
      `cadl_contract` failure is in the uncommitted lexer work and is a
      separate follow-up. The CI run is the remaining evidence.
      *Verified 2026-12-03:* `bin/test-coverage` and the CI
      `coverage` job pass at 100% in all four workspaces.
- [x] **First-contribution text is stale.** `CONTRIBUTING.md` asks for first
      SQL Server and Oracle runs and says there is no script; the SQLite
      tutorial calls SQLite the only verified store. The matrix records both
      schema runs and a verified PostgreSQL store. Replace with links to the
      matrix; extend `scripts/check-docs.py` so this class is caught. — **S**
      *Text fixed 2026-11-25 (not committed):* `CONTRIBUTING.md` priority 1
      (it said five of six dialects were below Store, two never run, no
      script; the matrix says four are at Schema and `verify-schema.sh`
      already takes `mssql` and `oracle`) and the tutorial header (now names
      PostgreSQL as Verified too). Doctests and examples still build.
      Still open: the `check-docs.py` extension — a rule that catches
      "only … Verified"-style claims against the matrix.
      *Done 2026-12-06:* `check_exclusive_level_claims`
      (`W0.40` amended); it found `W-28`, now corrected.
- [x] **CI "claims" job failed on audit-summary counts** at the reviewed
      commit. Read the last run, fix, and say what drifted. — **S**
      *Fixed 2026-11-25 (not committed):* the failing step was "The audit
      summary counts itself correctly" (run 45506501991): paragraph said 76
      fixed / 7 open, table had 77 / 6. The open count was already one high at
      `HEAD` because the prose still counted **A-19**, which is *classified*
      (CI counts that as closed); your uncommitted A-85 then raised the total
      without the paragraph. `openehr/spec/audit.md` now says 84 / 78 / 6 and
      the A-19 sentence says why it is not open; the CI step's own script,
      run locally, prints "paragraph agrees". Same red run, still open and
      separate: `test / openehr` Clippy (two raw-string lints), the MSRV job's
      `cadl_contract` failure, and `fuzz`/`coverage` (the toolchain item
      above). Nothing checks the *prose* about which findings are open —
      only the numbers — so that half of this drift can recur.
      *Verified 2026-12-03:* the job is green on `1fa7aa7`.
**Clinical safety audit** (GPT-6.2 Astra; synthetic-data evaluation only
recommended until the first three close):

- [x] **Bind every returned item to its chart (High, source inspection).**
      Composition/EHR-status handlers fetch by container or version id
      without establishing the owning EHR; the read audit can record the
      requested EHR id for a row it does not own. Add a store lookup scoped
      by EHR, container, and expected type; use it for current, historical,
      vread and amendment targets. Acceptance: two synthetic charts; a
      mismatched selection returns no content; authorized-for-both vs
      authorized-for-one; third-party subjects (family history) still work.
      *FIXED 2026-11-25 (not committed); see `db:D-19`'s "Fixed" paragraph: scoped
      lookups chosen by the maintainer, breaking `Store` change accepted; also
      closed a commit-side hole (`H5.19`). Verified on real SQLite, the owner
      store and HTTP; **PostgreSQL's new live test not run** (since run: passed
      2026-12-07 on PostgreSQL 18.7). Original
      reproduction notes follow.* *Reproduced 2026-11-25 for the three composition read routes (200
      under a nonexistent EHR id); registered as `db:D-19`. `update` and
      `EHR_STATUS` vread also reproduced, worse (serves a composition by
      version id: no type check); `PUT` under a nonexistent EHR is refused
      404, under a second *real* EHR untested (needs a two-EHR fixture —
      build that first, it is the acceptance test too). Fix not started.* — **M**
      *2026-12-06:* the second-real-EHR HTTP test is written, and the
      PostgreSQL scope suite runs in CI (`db:D-19`). Open only for the
      third-party-subject case, for which no test was found.
      *Done 2026-12-07:* an entry about the patient's mother reads from the
      patient's chart and no other, over HTTP.
- [x] **AQL returns an amended composition twice (High, reproduced on
      SQLite per the report).** *Closed 2026-11-27: the withdrawal and
      archetype-changing cases added; owner store, SQLite and live PostgreSQL
      pass (`db:D-20`).* One commit → one row; after a successor in
      the same container the same query returns two rows of the *current*
      content. Resolve each distinct container once, then match archetype on
      current content, then filter/order/page. Do not dedupe by displayed
      value. Add a shared conformance story: original, two amendments, a
      second encounter with the same name, a withdrawal; SQLite and
      PostgreSQL agree. — **M**
      *Reproduced 2026-11-25 on SQLite (1, 2, 3 identical rows after 1, 2, 3
      versions); registered as `db:D-20` in `spec/databases/audit.md` (the
      persistence register's, not `spec/audit.md`). Also suspected, not
      reproduced: a stale index row still matching after an amendment
      changed the archetype. *Fixed 2026-11-25 (not committed) on SQLite and the
      owner store; see `db:D-20`'s progress paragraph. Negative control run
      (dedupe removed → the new story fails on real SQLite). PostgreSQL not
      run — CI's `run_aql` on `openehr-postgresql` is the remaining evidence.
      Withdrawal-of-an-amended-container and an archetype-changing amendment
      on a real engine are untested.*
- [x] **`DvOrdered::is_abnormal()` loses the qualifier (High, reproduced).**
      *Fixed 2026-11-26 (not committed): `lib:D3.14b`,
      `DvOrdered::range_position` with three states, and a validator using the
      same answer; all 15 `position_in` mutants caught, and the 4 pre-existing
      `Range_is_simple` survivors closed too. `~` values are always
      `Indeterminate`: confirmed by the maintainer, 2026-11-26.*
      Against 3–5 mg/L: `< 4 mg/L` → `Some(false)`; `4 mL` →
      `Some(true)`. Needs a tri-state (inside/outside/indeterminate + reason)
      deciding on the whole set of possible values; the validator's
      flag-agreement check uses it. `lib:D3.14a` prose states the opposite
      boolean for the incomparable case — reconcile spec and code. Tests:
      endpoints, overlap, entirely outside, incomparable units, no range. — **M**
      *Reproduced 2026-11-25 and registered as `lib:A-86` (High):
      `<`/`>` are ignored, so `< 4` and `> 4` both read "inside" and `< 6`
      reads "outside". The `4 mL` → `Some(true)` row is **not** a defect:
      `lib:D3.14a` specifies fail-closed, so the audit's claim that the prose
      says the opposite is wrong. Fix not started.*
- [x] **Blood-pressure tutorial emits `DV_TEXT` "Sitting" for posture**
      (`at0008` requires `DV_CODED_TEXT`, `local::at1001`, in
      `blood_pressure.v2` 2.0.17). Emit the coded value, record the
      archetype revision, keep free text as a negative case. A commit alone
      does not show template conformance — say so in the tutorial. — **S**
      *Done 2026-11-25 (not committed):* checked against the pinned
      archetype (CKM mirror commit `0b9fb3b`, revision 2.0.17: `at0008` is
      `DV_CODED_TEXT`, `local::at1001` = Sitting) and fixed in
      `openehr/examples/01_build_composition.rs`, which now emits
      `DV_CODED_TEXT` and says why plain `validate()` could not catch it.
      Output run: 0 violations, coded posture present. Not done: a negative
      case — nothing in this tree checks a value against an ADL constraint
      yet (`am::validate` expects a flat definition), so the free-text
      version cannot be made to fail. `benches/rm.rs` and
      `tests/canonical_json.rs` still build the free-text posture; they are
      fixtures for speed and round-tripping, not claims about the archetype.
- [x] **Read accounting and write attribution gaps (High for deployments
      relying on them).** *Both halves done: `db:D-21` and `db:D-22`, fixed
      2026-11.* The AQL handler returns rows without calling the
      read-audit recorder; `every_read_route_records_who_read_what` iterates
      a list omitting it; metadata lists AQL execution as absent while a
      bounded executor is served. Record resolved EHR/actor/action/outcome
      before releasing query results (no literals or values logged), cover
      every content-returning route including log failure, derive the
      capability statement from that coverage. For writes, retain a stable
      committer *identifier* on the version and contribution — the stored row
      keeps only the optional display name, so two same-named clinicians are
      indistinguishable. — **M**
      *Read half reproduced 2026-11-25 and registered as `db:D-21`: AQL
      returned rows, 0 access-log lines, and metadata still says AQL is not
      implemented. The write-attribution half (display name only) is not
      reproduced.
      *Read half fixed 2026-11-25 (not committed): `POST /query/aql` records
      before releasing rows (4 new HTTP tests, store test + coverage held at
      1485/1486), metadata no longer calls AQL absent. The guard now
      enumerates the router (`every_mounted_route_is_either_…`, two negative
      controls run) and `db:D-21` is closed. Left: the write half —
      the stored committer keeps only an optional display name —
      **reproduced 2026-11-25 and registered as `db:D-22`** (a read-back of a
      commit made as `clinician-4417` carries no committer field and the
      subject appears nowhere; the identifier is checked, then discarded). It
      needs a schema change + migration (`db:O10.14`), so it waits on a design
      decision. The two-same-named-clinicians case was inferred from
      `party_name`, not run.*
- [ ] **Clinical pilot evidence** (when a pilot is real): one workflow,
      hazard log linking each failure to harm/owner/control/test, and the
      four synthetic chart-review scenarios (corrected result, allergy
      unknown/withheld/NKA, order without administration, family history). — **L**

**Mistral Medium 3.5 onboarding/promotion list** — largely generic and partly
stale (it claims AQL execution, archetype validation, PostgreSQL `Store` and
UCUM handling are missing; they are not, check `agents/` and the matrices
before acting). Items worth keeping, each to be checked against the tree first:

- [x] README "Quick Start" five-minute path, and project badges (CI,
      crates.io, docs.rs, MSRV, licence) if absent. — **S**
      *Done 2026-12-07:* the snippet was run against the published 0.13.0 and the
      badge URLs resolved. Nothing re-runs the snippet in CI.
- [x] A contributor testing guide (adding tests, mutation workflow, fuzz
      patterns) and a "good first issue" template/label. — **S**
      *Done 2026-12-07:* `agents/testing.md` and an issue template; whether the
      label exists on GitHub was not checked.
- [x] Fuzz the ADL/cADL parser (`openehr::am`) and the AQL executor
      (`openehr-store`); no target drives either. Needs a working nightly. — **M**
      *Done 2026-12-07:* found `lib:A-98` (stack overflow) and `lib:A-99`
      (panic), both fixed and released in 0.13.1.
- [x] **Release the cADL parser fixes** (`lib:A-98`, `lib:A-99`).
      Published in 0.13.1 on 2026-12-07 (`agents/publishing.md`).
      GitHub advisory `GHSA-5chv-p6p5-mmvv` was published on 2026-12-08.
      RustSec declined an entry for notability (rustsec/advisory-db pull 3728).
      The release SBOMs were attached on 2026-12-24. Replacing unverified
      tags remains a separate owner decision.
- [x] **Release 0.15.0.** Published 2026-12-10 from `1411e3e`. Signed tag
      `v0.15.0` pushed 2026-12-10. SBOMs attached 2026-12-24.
- [x] **Release 0.14.0.** Published 2026-12-08 from `16943fc`. Tag `v0.14.0`
      pushed. SBOMs attached 2026-12-24.
- [x] ADRs for the standing decisions (document-centric schema, N−2 MSRV,
      byte-preserving JSON). — **M**
      *Done 2026-12-11, differently:* each is already decided, with its reasons,
      in a requirement (`db:S1.5`, `db:M3.43`, `RV1`); separate ADRs would
      restate them (`W0.38`). `spec/decisions.md` lists them, and three more, with
      links and no reasoning of its own. (Its first version said the reason for
      committing `Cargo.lock` was written nowhere; it is `db:O10.10`, corrected
      the same day.)
- [x] A glossary of openEHR terms for newcomers (link from `openehr-skill`). — **S**
      *Done 2026-12-07:* `agents/glossary.md`. Writing it found `W-29`.
- [ ] Outreach: This Week in Rust, awesome lists, openEHR community
      channels. Owner decision; not engineering. — **S**
- [x] ~~Verify `cargo deny` covers all non-fuzz crates~~ — checked
      2026-11-25: the CI `supply-chain` job's matrix lists **all 18** crates, fuzz
      crates included, so the report's premise was wrong. Open: a CycloneDX SBOM
      per release (`agents/publishing.md`). — **S**
- [ ] Not taken: cargo-crev, OpenTelemetry, connection pooling, chaos
      testing, a logo, a video, a survey — no requirement or finding behind
      them yet (`W0.19`).

### Audit intake 2026-11-26 — production-readiness review at `ec029cf`

Taken from an external production-readiness review (GPT-6.2 Astra, high)
of revision `ec029cf`: a one-page summary in `docs/audits/` (since removed)
and its full queue, `audits/2026-11-25-production-readiness.md` (removed
2026-11-27; every row of it is an item below). The review
already registered `db:D-23`–`db:D-30` in `spec/databases/audit.md` and
corrected six rows of the database matrix; those register entries own the
evidence and acceptance cases, and nothing here restates them. **Decision it
reaches:** integration with synthetic records, yes; a multi-user clinical
deployment of `openehr-axa`, hold. That matches this file's own reading.

**Assessment.** Its verified claims (993 tests passed / 27 ignored; locks,
assets, docs, RustSec snapshot clean) are consistent with this tree. Its two
directly observed defects were re-run here on 2026-11-26 and **reproduce**:
a mistyped `OPENEHR_SQLITE_PATH` creates an 86 KB six-table database even when
`task checkpoint` then refuses its arguments (`db:D-27`), and
`openehr-fuzz/fuzz_targets/{object_id,path}.rs` had `rustfmt` diffs. The
HTTP and persistence findings (`D-23`–`D-26`, `D-28`–`D-30`) came from
source inspection and **have not been reproduced here**; each item below
starts with that. `lib:A-86` is the existing P3 item above, not a new task.
Its sequence is the right one: identity of the record operated on before
attribution, attribution before uncertainty, then failure honesty, recovery,
authorization, cost, interoperability.

- [x] **1 · Bind every read and update to its record** (`db:D-23`,
      `db:D-24`, High). *Done 2026-11-26 (not committed):* both reproduced
      over HTTP first (`200` with another chart's status; a `PUT` to one
      composition committed another), then fixed against new `db:H5.20` and
      `db:H5.21`; shared story `run_ehr_status_binding` on the owner store
      and SQLite. **PostgreSQL wired but not run** (needs a live server; since
      run: passed 2026-12-07 on PostgreSQL 18.7). Current and as-of `EHR_STATUS` reads follow the
      stored `ehr_status` reference without checking its owner or type; a
      composition `PUT` checks the URL's preceding version, then commits the
      object named by the body. Start in `controllers/ehr_status.rs`,
      `controllers/composition.rs` and the scoped `Store` `_in` methods
      (`db:H5.18`). Reproduce first with two charts and two compositions
      in one chart; done when every owner/type/target disagreement leaves
      both histories intact, on SQLite and PostgreSQL, with router tests. — **M**
- [x] **2 · Make writes attributable after restart** (`db:D-25`,
      `db:D-26`, with `db:D-22`; High). Contribution creation skips the
      committer comparison; a version commit does not prove membership in its
      declared contribution. Specify verified actor, declared committer and
      contribution linkage (`W0.19`) before the schema change
      (`db:O10.14` migration). Done when two same-named clinicians read back
      distinct after restart, a contribution links several versions in its
      EHR, a refused declaration leaves nothing, and `PHI.md`'s identity
      claim is corrected. — **L**
      *Done 2026-11-26 (not committed) as schema 6: `db:PR12.25` and
      `db:H5.22` specified; the committer stored whole on versions and
      contributions; contributions declare their versions; and every commit
      is checked against them. Two same-named clinicians are distinct after a
      restart; `PHI.md` corrected. PostgreSQL passed live on 2026-11-27
      (`verify-store.sh`, 28/28), and the schema-6 DDL passed `verify-schema.sh`
      on four engines. SQL Server's image stalls under arm64 emulation here;
      CI's x86 job is its evidence.*
- [x] **3 · Qualified lab results keep their uncertainty** (done 2026-11-26) — tracked as the
      `DvOrdered::is_abnormal()` item above (`lib:A-86`); the review
      reproduced it independently (`<4` against 3–5 → normal, `<6` →
      abnormal). Add its five cases (exact, wholly outside, overlapping,
      open bound, no range) to that item's tests. — **(M, above)**
- [x] **4 · Read failures and audit outcomes agree** (`db:D-28`,
      `db:D-29`, `db:D-30`). *Done 2026-11-26 (not committed):
      `PR12.23` amended and `PR12.24` added; a negative control was run for
      each. Not run: the Compose stack with a protected route (needs
      podman).* Undecodable stored JSON is served as
      `data: null` (looks like a withdrawal); some outcomes are recorded
      before they are known; an invalid optional environment value disables
      a configured protection instead of refusing to start. Check response
      and access record together for valid, withdrawn, missing, unreadable,
      invalid-page, and recorder-down; test unset and malformed settings in
      subprocesses. For `D-30`, `axa::Settings::refuse` (Axa 0.23.1) is the
      shape a refusal should take. — **M**
- [x] **5 · Backup inspection is read-only** (`db:D-27`, High).
      Reproduced and fixed 2026-11-26. `SqliteStore::open_read_only` and
      `openehr-axa`'s `open_store_read_only` refuse missing databases and
      missing containers without installing a schema or changing the bytes
      (`db:O10.20`). The SQLite live `VACUUM INTO` drill passed that day.
      The SQLite README also describes the online backup API. PostgreSQL
      logical restore passed 2026-11-27, including a late-dump negative control.
      - [x] 2026-12-29. PostgreSQL point-in-time recovery from WAL
        (`db:O10.19`). `openehr-postgresql/tests/restore_drill.rs` takes a
        base backup at version 1 and a logical dump and named restore point
        at version 3. Both restores excluded version 4 and returned version
        2 at 09:12. Moving the marker past version 4 in a temporary copy
        failed the count check (six versions instead of five including the
        two additional compositions).
      - [x] Larger synthetic drill, same day. With
        `OPENEHR_RESTORE_COMPOSITIONS=1000`, half the extra compositions
        preceded the base backup and half came after it. Verified all
        1,003 versions across 1,001 chains against external checkpoints.
        Last recoverable commit on the amended chain was
        `87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::3`.
        Local elapsed times were 0.357 s for the dump, 4.419 s for logical
        restore and checks, 1.515 s for the base backup and 7.158 s for
        archiving the last segment, WAL recovery and checks. These figures
        cover one synthetic EHR on a single host.
        The full PostgreSQL live suite passed (74 tests). Nightly coverage
        measured all 960 executable lines and 132 functions in the crate.
- [ ] **Check recovery at deployment scale.** The synthetic drill cannot
      establish recovery times for a representative deployment. Repeat
      with the deployment's data volume and off-host transfer.
- [x] **6 · Prove the deployment's authorization boundary** (`db:PR12.18`).
      *Decided 2026-11-26: inside the service. Done (not committed):
      `PR12.18` amended; `openehr_axa::authz` enforces the token's
      `openehr_grants` on every clinical route; tests are derived from the
      route list, with a negative control. Through the real ingress, done
      2026-11-27: `tests/ingress.rs` drives the Compose-built container with
      auditing on (`compose.yaml` now audits reads by default).*
      The repository assigns access decisions to the deployment; name the
      component and policy owner for the delivered one, then cover allowed
      and denied EHR/action pairs through the real ingress for reads,
      writes, history and AQL, with read auditing on. Owner decision first. — **M**
- [ ] **7 · Bound query work and measure contention** (`db:P6.7`).
      *History and search paging done 2026-11-26 (not committed):
      `db:P6.25`; `Store::versions_page_in` and
      `find_compositions_by_archetype_page`, cut in SQL by SQLite; shared story
      `run_paging`; `openehr-axa` uses them. AQL work budget done the same day
      (`db:P6.26`, a refusal with zero content read, mutation-checked). In
      passing, `openehr-store`'s `mutants.toml` stopped excluding `aql.rs`, whose
      reason for exclusion was stale. PostgreSQL overrides done 2026-11-27
      (one `REPEATABLE READ` snapshot per page; live 28/28, negative control
      run). Contention measured 2026-11-27
      (`openehr-axa/examples/contention.rs`, `BENCHMARKS.md`): throughput is
      flat in clients (one lock), and the health check waited for the whole
      run, up to 1.9 s (`db:D-34`, fixed: a contended lock is waited for in
      `block_in_place`; `db:O10.21`). Left: `spawn_blocking` or a store thread
      for the holder's SQL, unmeasured and not needed by the finding.* History
      and search collect every match before paging; AQL gathers, reads
      current versions and sorts before its `LIMIT`; synchronous store and
      audit work runs in async handlers under one mutex. Push paging into
      SQL with stable order and totals; specify an explicit refusal for an
      AQL work budget; measure rows read, peak memory, latency and health
      responsiveness by chart size (benchmarks run, never gated — `W0.35`);
      benchmark `spawn_blocking` before a larger change. — **L**
- [x] **8 · One independently tested workflow** — *Done 2026-11-27 (Run 3:
      9/9 on both after `db:D-31` was fixed and `db:D-32` decided).* *2026-11-27: `POST`/`PUT
      /ehr` follow ITS-REST (`db:S1.22`), and the runner was run against this
      service and EHRbase 2.38.0: 6/8 here, 9/9 there. The two failures are
      registered as `db:D-31` (status read shape) and `db:D-32`
      (archetype-root strictness), each awaiting a decision. Transcript in
      `conformance-runs.md`, Run 2.* EHR creation plus
      immediate `EHR_STATUS` read, per ITS-REST 1.1.0 (which requires
      creating the initial status; the handler persists only the reference).
      Settle server-generated identifiers in the service spec; run default
      status, supplied status, readback and an invalid request against this
      service and EHRbase through one runner, bodies and headers included;
      publish the transcript in `openehr-axa/spec/conformance-runs.md`. — **M**
- [ ] **Release evidence after remediation.** ~~Complete `db:D-20`'s
      amendment, withdrawal and changed-archetype fixtures on SQLite and live
      PostgreSQL~~ *(done 2026-11-27; rerun at the candidate revision)*; ~~extend the coverage ratchet to
      `openehr-axa`~~ *(done 2026-11-27: floor 72/32, 95.05% of production
      lines; it found `db:D-33` and `lib:A-87`)*; ~~install and restart the packaged
      service on a disposable volume~~ *(done 2026-11-27: `openehr-axa/tests/
      ingress.rs` restarts the Compose stack on its volume and checks the
      record, its revision history, an in-container `task checkpoint` taken
      before and after, `task verify`, and that the access log was appended to;
      negative control `down -v` fails it. One earlier run answered `401` to
      the first authenticated call and did not reproduce in three later runs;
      unexplained)*; extend the coverage ratchet (`W-23`)
      to live PostgreSQL, where these findings arose. Keep
      a failed checkpoint, a refused update and an indeterminate measurement
      as release fixtures. — **M**
- [x] **Create an EHR atomically** (`db:D-33`, Medium, **reproduced
      2026-11-27**). *Done 2026-11-27 (not committed): `db:H5.23`,
      `Store::create_ehr_with_status`, `run_atomic_creation` on the owner
      store, SQLite and live PostgreSQL with negative controls; `openehr-axa`
      uses it; the trigger abort is an engine error.* A `Store` operation that creates the EHR, its contribution
      and its first `EHR_STATUS` in one transaction (requirement first), on the
      owner store, SQLite and PostgreSQL, held by a shared story;
      `openehr-axa` calls it, and the `#[ignore]`d fault test in `tests/http.rs`
      is un-ignored. Also: an injected trigger abort is reported as a
      `409` "already exists". — **M**
- [x] **`rustfmt` in every workspace.** *Done 2026-11-26:* the two diffs in
      `openehr-fuzz/fuzz_targets/` reproduced and are formatted; `cargo fmt
      --check` passes in all 18 workspaces. CI's new `format` job runs it on a
      crate list derived from the tree; it ran green on `3d266d2`, after
      catching an unformatted `openehr-postgresql` test on its first run. — **S**

### Audit intake 2026-11-30 — Antigravity audit, remediation re-checked 2026-12-04

From `doc/audits/antigravity.md` (outside this tree, removed after this
transcription), written against `c683b09` plus uncommitted changes. It carried
its own remediation record: `AG-01` to `AG-11`, `AG-13` and `AG-16` to `AG-23`
marked fixed, in `4d632ab` and later.

**Re-checked 2026-12-04** on the current working tree: `cargo test` passes in
`openehr`, `openehr-store`, `openehr-sqlite` and `openehr-axa`; `rustfmt` is
clean in all workspaces; `/bin/sh bin/check-locks` passes; the main change for
each fix was found by search. The two PostgreSQL runs the record left pending
(`AG-04`, `AG-11`) are covered by the 34 of 34 live tests run the same day for
`db:O10.22`. Not repeated: the original reproductions against unfixed code,
coverage, mutants, the container test. One claim did not hold (`AG-13`, in part).

**Advice.** Nothing here outranks the 2026-12-03 findings below. The record's
"fixed" is mostly sound; what is left is publication, CI reach and bookkeeping.
Do the two **S** corrections first, then the `ingress` job.

- [x] **Correct the funding sentence in `SECURITY.md`** *Done 2026-12-04.* (`W-24`, from `AG-13`).
      — **S**
- [x] **Publish the site, and decide which copy is the source** (`W-24`,
      `AG-14`): *done 2026-12-05 from `d95372e`; live repository `0aae93e`. The
      tracked directory is the source, as its README says.*
- [x] **Put repeatable site publication on `main`** (`W-24`). Verified
      `make publish` on 2026-12-27. The site retained its history and
      the deployed tree matched the source (run 52096114194).
- [x] **Run `openehr-axa/tests/ingress.rs` in CI** (`W-25`, `AG-12`). *Passed in
  CI 2026-12-05, with no 401.*
- [x] **Add `openehr-postgresql` to `mutants` and `coverage`** (`W-25`, `W-23`).
  *Both passed in CI 2026-12-05.*
- [x] **Watch the first CI run of the three new checks,** then close `W-25`.
  *Done 2026-12-05. The Linux coverage figures matched the floor.*
- [x] **Raise `openehr-postgresql` coverage** from that floor (`W0.41a`).
      *Closed 2026-12-23.* The last floor was removed. See `coverage-floor.tsv`
      and `W-23` for the production line and function results.
      *2026-12-16:* 80 → 71 → 52 → 41 uncovered lines; `tests/lost_connection.rs`
      terminates the store's own backend and requires `Engine` from every method.
      → 34: `tests/faults.rs` injects server refusals with triggers (an insert,
      or the `COMMIT`) and requires that nothing was written. → 30: a read-only
      install, and the dialect's `$n` placeholder. `tests/event_context.rs`
      reads an `EVENT_CONTEXT` back (none had), `tls.rs` calls `connect`
      against platform roots, and `store.rs` tests a short digest and an
      unrepresentable instant. What remains is almost all `map_err(engine)`
      on driver calls that need a failing connection to reach.
- [x] **Check `db` register counts in CI** (`W-25`). *Done 2026-12-04, in
      `check-docs.py`; passed in CI 2026-12-05.* — **S**
- [x] **Register the fixed findings that have no entry.** *Done 2026-12-05:
      `lib:A-90` to `A-96`, `db:D-41` to `D-49`, `W-26`, `W-27`.*
- [x] **Test the two parts of `db:D-47` that nothing holds** (schema-version read,
      budget check before fetching), and `db:D-44`'s store-side messages. — **S**
      *Done 2026-12-06:* three tests, each seen to fail without
      its fix. The third found `db:D-50` (AQL refusals echoed query literals),
      fixed in the same change.
- [x] **Test `db:X15.10` and `X15.11` across SQLite and PostgreSQL.** The same
      commits through both give the same logical rows, and each verifies the
      other's chain. Testable since 2026-09-12; nothing did it (`W-28`). — **M**
      *Done 2026-12-07:* `openehr-sqlite/tests/cross_engine.rs` and a CI step,
      run locally against PostgreSQL 18.7, not yet in CI. `X15.11` holds for
      the unkeyed chain only: neither store signs.
- [x] **Run the new PostgreSQL schema-version test** against a server
      (`verify-store.sh`; CI will). No podman machine existed on 2026-12-06. — **S**
      *Done 2026-12-07:* it failed on its own SQL; corrected, 40 live tests pass.
- [x] **Truncate echoed identifiers in AQL refusals** (`lib:X11.7a`,
      `db:D-50`), the library's own alias check included. — **S**
      *Done 2026-12-06:* `lib:A-97`; tests in all three crates.
- [x] **Say how to run SQLite with more than one process** (`AG-04`). *Done
      2026-12-04: `db:O10.23`, the `openehr-sqlite` README and a test.* The
      earlier note here that `from_connection` set no busy timeout was wrong in
      effect: `rusqlite` gives every connection five seconds. A test of a real
      backup against a writing server, and of WAL, was not made.
- [x] **Decide on branches in the hash chain** (`AG-04`): *ordering settled by
      `H5.8` with `db:D-38`.* `ix_version_preceding`
      is not unique. Settle it with `db:D-38`, not separately.
- [x] **Check the development toolchain** (`AG-12`). The standalone
      MSRV installation in `Containerfile` runs offline, without fetching
      the host rustup toolchain. See the 2026-12-28 dev container check above.
- [ ] **Owner decisions** (the audit's P3): whether `openehr-axa` serves from
      PostgreSQL; template support (`lib:A-40`, already under P1); and who holds
      the key for a keyed audit chain (`db:D-14`). — owner

### Audit intake 2026-12-03 — Codex audit, all five reproduced 2026-12-04

From `docs/audits/codex-2026-12-03.md` (outside this tree, removed after this
transcription), written against 0.12.0 at `5617517`. All five reproduced on
2026-12-04 with a throwaway probe on in-memory SQLite, with the results the
report gives. PostgreSQL was read in the report, not run, here or there.
Registered as `db:D-37` to `D-40` and `lib:A-89`. All five are in the
published 0.12.0.

**Advice.** Treat these as ahead of everything in P1. Do `D-37` first
(smallest, and it shows withdrawn clinical content), then `D-38`, `D-39`,
`D-40`, `A-89`. Each changes what is accepted or answered, so release them
together as a minor version. Each needs its requirement amended first
(`W0.19`), a test in the shared conformance suite that fails today, a run on
PostgreSQL (`verify-store.sh`), and the matching conformance-matrix row
corrected: `H5.2`, `H5.8` and `H5.12` are marked satisfied and are not.

- [x] **`db:D-37` Refuse a deletion that carries content.** *Done 2026-12-04,
      not committed or released; see the register entry.* High. Enforce at
      the store's commit boundary, before the version or index is written (for
      composition and status commits, both stores); `H5.2` is a storage rule,
      so do not assume the library should refuse it too. Make AQL skip a deleted
      head even when the row has content, because existing rows can. Shared
      case: the refusal leaves head and index unchanged; a valid deletion then
      gives zero AQL rows and history keeps the original. Give operators a query
      for existing rows with `is_deleted` set and `data_json` not null; such
      rows cannot be updated (append-only), so say what to do with them. — **S**
- [x] **`db:D-38` Refuse a successor that would not become the head.** *Done
      2026-12-04 as recommended, not committed or released. The branch question
      above (`AG-04`) is settled for ordering by `H5.8`; `ix_version_preceding`
      stays non-unique.* High.
      Decide in `H5.8` which trunk and branch successors are legal, then pass
      the incoming tree position to `check_commit_rules`, inside the write
      transaction. Recommended: require every accepted append to sort after the
      current head, rather than add a commit-order column, which is a schema
      change with no migration before 1.0 (`db:O10.14`). Check what that does
      to branch commits, which numeric trunk ordering handles badly. Test: each
      acknowledged append is the head and verifies; a refused one leaves the
      checkpoint unchanged. Say how to find existing broken histories
      (`verify_versions`). — **M**
- [x] **`db:D-39` Require the version's contribution reference to agree.**
      *Done 2026-12-04, not committed or released.*
      High. Check its type is `CONTRIBUTION` and its identifier is the one
      passed, including the outer reference of an imported version. **This breaks
      more than the report says:** the shared fixtures
      (`openehr-store/src/conformance.rs`) set the field to an `EHR`
      reference, as does `openehr-axa`'s first status
      (`controllers/ehr.rs`, which must mint the contribution id first), so
      callers who copied them will be refused. Fix fixtures, tutorials and the
      controller in the same change and put it in the changelog. Test two
      contributions, a wrong type and a match; a refusal writes nothing.
      Discarded references in existing rows cannot be recovered. — **M**
- [x] **`db:D-40` Do not accept an `EHR` the store cannot give back.** *Refusal
      done 2026-12-04, not committed or released. Preserving the shapes is an
      owner decision (schema change).* High.
      First step, recommended now: refuse before writing every shape that does
      not round-trip (non-`local` namespace, non-`HIER_OBJECT_ID` identifier,
      any composition, contribution or folder reference), and document that
      boundary. Preserving them needs a schema change; decide that separately.
      Test `get_ehr(create_ehr(e)) == e` for each accepted shape, and that a
      refused id can be used again. Both stores. — **S** (preserving: **M**)
- [x] **`lib:A-89` Make `version_at_time` pick the greatest eligible
      instant.** *Done 2026-12-04, not committed or released.* Medium. Define the tie rule once, as the stores have it (instant,
      then trunk version), and say what it means across branches. Run one
      backdated sequence through both, with cutoffs before, between and after, an
      equal-instant tie and a fractional-second boundary. A behaviour change in
      the published library. — **S**
- [x] **Confirm service startup and shutdown.** *Confirmed 2026-12-04 on a host
      that can bind: `a_configured_service_starts_and_stops_on_sigterm` passes.* The audit's one failing test
      (`openehr-axa`, `SIGTERM` after "listening") failed where loopback bind
      was refused; it is not evidence either way. Run it on a host that can
      bind. — **S**

### Post-quantum cryptography, 2026-12-04

Done: the PostgreSQL client prefers `X25519MLKEM768` (`db:O10.22`,
`db:D-35`) and the inventory is checked (`W0.42`,
[inventory](spec/post-quantum-cryptography/inventory.md)). PostgreSQL is
already at 18, so no upgrade was made.

- [x] **Release it.** *Released in 0.13.0, 2026-12-05.*
- [ ] **Record the negotiated group** (`db:D-36`). Needs a TLS connector that
      exposes the session, or an upstream change. — **M**
- [x] **Drop the service exceptions for `ring`.** Verified 2026-12-28.
      Both service workspaces already lock `axa` 0.31.1. The dependency
      tree leads through `rustls` to `aws-lc-rs`, which needs the C compiler
      installed in `Containerfile`. `scripts/check-crypto-inventory.py`
      checked every lockfile, including target-specific dependencies via
      `cargo tree --target all`. A temporary Windows-only `ring` dependency
      failed the check in each previously excepted workspace (`W0.42`).
- [ ] **Deployer measurements:** the reverse proxy in front of
      `openehr-axa`, the hop behind it, and each production PostgreSQL
      server's `ssl_groups`. — owner
- [ ] **Have the inventory reviewed,** and decide the guidance's open questions
      (FIPS 140, retention periods, which dates apply). — owner
- [x] **Sync the site** (`openehr-rust.github.io/content`) with the changed
      README, specification and register pages. *Done and published with 0.13.0.*
- [x] **Move off `pin-project-lite` 0.2.18,** *done 2026-12-04, to 0.2.19 within
      the publish-age rule.* It was yanked
      (`cargo audit` warns; it predates this change). — **S**

### Next, as of 2026-12-12

Follow-up on PRs #46–#84 and subsequent releases.

- [x] **Release 0.20.1 on crates.io.** Published 2026-12-27 from `8d6efd5`
      (CI run 52096065399, all 80 jobs passed). Verified the signed tag,
      the registry version and archive SHA-256 for each of the eight crates.
      All eight docs.rs builds succeeded. Verified eight CycloneDX SBOMs on
      the [release](https://github.com/openehr-rust/openehr-rust/releases/tag/v0.20.1).
      Site commit `29c0d40` matched `6296770` and
      [deployment 52105644969](https://github.com/openehr-rust/openehr-rust.github.io/actions/runs/52105644969)
      served the dated changelog.
- [x] **Release 0.20.0.** Published 2026-12-25 from `154ef32` (CI run
      51790491073). The tag `v0.20.0` is signed and is on that commit, and the
      SBOMs are on its GitHub release.
- [x] **Release 0.19.0.** Published 2026-12-24 from `f1f908c` (CI run
      51677223450). The tag `v0.19.0` is signed and is on that commit, and the
      SBOMs are on its GitHub release. The site is live from `6baeeb3` (`W-24`).
- [x] **Release 0.18.0.** Published 2026-12-24 from `de45d03` (CI run
      51628750958). The tag `v0.18.0` is signed and is on that commit, and the
      SBOMs are on its GitHub release. The site is live from `4230176` (`W-24`).
- [x] **Release 0.17.0.** Published 2026-12-24 from `a41a381` (CI run
      51463413934). The tag `v0.17.0` is signed, the SBOMs are on its GitHub
      release, and the site is live from `54c8abd` (`W-24`).
- [x] **Release 0.16.0.** Published 2026-12-16 from `28a699a` (CI run
      49678934068). The signed tag `v0.16.0` and the SBOMs were added 2026-12-24.
- [x] **A SQLite race test can fail on an overloaded runner.**
      `concurrency::racing_non_colliding_successors_preserve_the_hash_chain`
      failed once, in run 49678934068 on `28a699a`: `round 3: loser must fail with
      Commit, got SQLite: database is locked`. That job's suite took 180 s; the
      re-run took 1 s and passed. The loser waited longer than the store's 5 s
      busy timeout (`SqliteStore::open`), so it got the engine's lock error, not a
      conflict. The chain stayed intact; only the error's kind differed. Decide
      whether a busy timeout is an acceptable loser outcome (then widen the
      assertion and say so in `db:H5.4`) or whether the store should retry or
      map it to `Commit`. First failure in at least 60 CI runs. — **S**
      *Done 2026-12-16:* the owner chose the lock error. `db:H5.4` says a loser
      that outwaits the busy timeout may get it, and both SQLite race tests accept
      exactly `SQLite: database is locked` beside `Commit`; any other engine
      error still fails them.
- [x] **Decide `db:D-52`** (tokio via the `postgres` driver). *Done
      2026-12-16:* the owner permitted it; declared as `M14.2` in the PostgreSQL
      annex, and `D-52` is fixed.
- [x] **A full local mutation pass over every crate** (2026-12-16, `cargo-mutants`
      27.1; the CI job only mutates each push's diff). Survivors were fixed by
      tests or removed as dead code, crate by crate: `openehr` (#182–#186, about
      3,600 mutants), `openehr-store` (#187), `openehr-postgresql` against a
      live server (#188, `db:D-55`). `openehr-sqlite`, the four Schema dialects
      and `openehr-axa` had none. Left, each with its reason in a PR: equivalent
      mutants (`parse_path`'s `i *= 1`, base64's `|`/`^`,
      `PartySelf::anonymous`, `append_only_sql`'s default), the
      `run_language_validation` harness that only engine crates run, and
      `optional_digest_column` (`db:D-14`, open).
- [x] **Republish the site** (`W-24`). Published 2026-12-16 with 0.16.0: the
      sibling repository is at `bc4b824` (from `3290034`), and the deploy run passed.
- [ ] **Decide `lib:A-02`** — owner. BASE Release 1.2.0 *Foundation Types*
      §6.2 says both ISO 8601 forms "should be supported"; `D3.13a` refuses the
      compact one. Recorded in `openehr/spec/ambiguities.md` (PR #49).
- [ ] **File the ambiguities upstream** — owner. Seven entries in
      `openehr/spec/ambiguities.md`, each "Filed upstream: not yet" (two added
      2026-12-12: ISO 8601 compact form, a party with no `_type`).
- [x] **Finish the rustdoc example sweep.** Rechecked 2026-12-28
      (`W-39`). `VersionRow::project`, `ContributionRow::project`, and
      `version_uid_at_time` already had examples. The SQLite crate example
      “Checking ownership and modifiability” runs `require_owned` and
      `ehr_is_modifiable` against an in-memory database. Both functions
      point to it so `openehr-store` keeps its dependency direction.
      Added constructor examples for `History`, `PartyAttrs`, and `Contact`.
      Existing type or module examples exercise `ItemTag`, the time
      specifications, `SiblingOrder`, and redaction. The scan also found
      test harness functions in `conformance.rs`, exercised by the engine
      suites. Doctests passed in `openehr`, `openehr-store`, and
      `openehr-sqlite`.
- [x] **SBOMs and GitHub release pages** for 0.13.1, 0.14.0, 0.15.0 and 0.16.0.
      *Done 2026-12-24.* Every published package of the four was compared with its
      tagged tree first, and matched. 0.17.0's SBOMs covered macOS only and were
      replaced (`agents/publishing.md`).
- [ ] **Whether to re-create the unverified tags** `v0.13.1` and `v0.14.0` (a
      force-push) — owner.
- [x] **ADL 2 annotations** (`lib:K15.47`, `FC6b`). 2026-12-29. The library
      reads documentary annotations by language, path and tag. The builder
      keeps each metadata refusal and detects repeated sections.
- [ ] **The rest of an ADL 2 file** (`K15.5`), including `rules` and `template`
      files (`description` was done 2026-12-24, `K15.37`; ordering markers too,
      `K15.40`; `annotations`, `K15.47`, 2026-12-29; `component_terminologies`,
      `K15.48`, and whole-file `parse_adl2`, `K15.49`, 2026-12-30). The largest
      groups still refused are the ADL 1.5 forms (`openehr/spec/corpus.md`,
      run 15). — **M**
- [x] **Containers with no written `cardinality`** (`K15.39`). 2026-12-24: the
      parser knows openEHR's containers, and the 25 corpus files refused as
      `VACSO` build. `openehr-assets/tests/rm_containers.rs` checks the table
      against `assets/rm-1.1.0-model.json`.
- [x] **Which constraint a node is checked against** (`K15.41`, `K15.42`;
      `A-177`–`A-180`). 2026-12-24: filled slots, subclasses, a choice of values,
      and a specialised archetype without its parent.

## Done (condensed; full evidence in `git show 4761700:tasks.md`)

All verified on the dates given; none is re-asserted here without the source.

- [x] Eight crates published, 0.9.0 since 2026-09-02; CI runs test, msrv,
      examples, bench, schema, fuzz, assets, layering, trademarks, claims,
      mutants; the library matrix is machine-derived and the audit counts
      self-check (`claims` job).
- [x] Root document set: README, LICENSE.md, `LICENSES/`, CITATION.cff,
      NEWS, COMPARISONS, BENCHMARKS, INSTALL, CONTRIBUTING, MAINTAINERS,
      CHANGELOG, AI_STATEMENT, GOVERNANCE, SECURITY, PHI, RFC, TRADEMARKS,
      CODE_OF_CONDUCT, `CODEOWNERS` at root, `index.md`, `llms.txt`/`llms.json`.
- [x] Trademarks: openEHR International's permission (2026-08-27), the
      Foundation's prescribed notice on every document and crate, checked by
      `scripts/check-trademarks.py` in CI (`trademarks` job).
- [x] Repository security settings enabled and re-verified live 2026-08-29
      (private vulnerability reporting, Dependabot alerts and security
      fixes, secret scanning); `.github/dependabot.yml` covers every
      workspace with version-update PRs capped at zero. Push protection
      remains off (P2 above).
- [x] Commits and tags SSH-signed from 2026-08-27, verified on GitHub and
      GitLab; release tags `v0.2.0`–`v0.9.0` on all three remotes.
- [x] Trusted Publishing and attestation: decided 2026-08-28, on a stated
      condition (`spec/trusted-publishing/index.md`), not adopted yet.
- [x] Issue templates and a stated response expectation (read within a
      week); `CODE_OF_CONDUCT.md` with the claim-accuracy clause.
- [x] Governance: AI may execute `cargo publish` (2026-09-02) and determine
      that a specific prepared release meets `agents/publishing.md`'s
      checklist; `Co-Authored-By` trailers kept and explained
      (`AI_STATEMENT.md` §4, `GOVERNANCE.md` §Machines do not decide).
- [x] Funding: GitHub Sponsors verified live 2026-08-28; no Open Collective
      (needs a fiscal host the owner must choose).
- [x] Site: `openehr-rust.github.io` live since 2026-08-28, linked from
      README and `index.md`.
- [x] GitHub topics set — `aql`, `ehr`, `healthcare`, `interoperability`,
      `openehr`, `rust`, `sqlite` — verified 2026-09-03 with `gh api
      repos/openehr-rust/openehr-rust/topics`; this closes the last open
      row of the outreach readiness checklist.
- [x] Database matrix: exact-once derivation decided against 2026-08-27
      with reasons; the coverage floor script written, its finding filed as
      `db:D-11` (P2 above).
- [x] Archetype Model: `S1.4` withdrawn, §15 in force, `A-40` open and its
      status line current as of 2026-09-03 (`A-58`–`A-71` closed: tuple
      evaluation, slots, `ARCHETYPED` on `Node`, `use_archetype`/`use_node`/
      `allow_archetype`, assumed values, ISO8601 literals, `CONTAINED_REGEXP`,
      `C_ATTRIBUTE_TUPLE`, `ArchetypeHrid` as the archetype's own identity,
      differential-form attributes, an unstated `occurrences` carried and
      inferred by AOM2's rule under the new `K15.32`). 16 of 33 ids remain
      `spec`.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
