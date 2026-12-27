# AI statement

| | |
| --- | --- |
| Version | 1.3.0 |
| Effective date | 2026-08-26 (§4/§8's publish-execution carve-out, commit-trailer correction, and release-readiness carve-out: all 2026-09-02) |
| Status | Active |
| Owner | Joel Parker Henderson, sole maintainer ([`MAINTAINERS.md`](MAINTAINERS.md)) |
| Canonical location | `AI_STATEMENT.md` at the repository root |
| Review | at every release, and on any trigger in §9 |

**What this is.** A disclosure of how artificial-intelligence tools are used to
build this software, written for the person doing supplier due diligence on a
library that will hold clinical records. It is a self-declaration by the
maintainer. It is not a certification, it has not been audited, and the only
reason to believe it is that the repository contains machine-checked artefacts
that would contradict it if it were false (§5).

**Not normative** (`W0.2`): the specifications in [`spec/`](spec/index.md)
decide what must be true of the code. This document describes practice.

## 1. Scope, and the thing that is not in scope

This covers the use of AI tools to produce everything in this repository: crate
code, tests, fuzz targets, the SQL dialects, the specification tree, the
operational guides, and this file.

**This software ships no AI.** No model is trained, embedded, downloaded, or
called. Nothing in any of the twenty-two crates performs inference, and
`openehr-axa` — the HTTP service — talks to a database and nothing else. AI is
used to *write* this software, in the sense that a compiler and a linter are
used to build it.

## 2. Which rules actually apply

Borrowed authority is worse than none, so, plainly:

- **The EU AI Act places no obligation on this project.** It binds providers and
  deployers of AI systems. This project is not one, because it contains none.
  This disclosure is voluntary.
- **This is not a medical device and makes no clinical claim.** These crates
  store, validate, and retrieve records. A downstream product that gives that a
  medical purpose brings *itself* into scope, and that classification is the
  integrator's to make — this file exists partly so they can answer their own
  supplier questions.
- **No standard is claimed as conformity.** The words *certified*, *audited*,
  *validated*, and *compliant* apply to nothing here, and appear in this
  document only in this sentence to say so.

## 3. Vocabulary

Borrowed from the W3C AI Content Disclosure vocabulary rather than invented:
**none** (entirely human-authored), **ai-assisted** (human-authored, AI edited
or completed), **ai-generated** (AI-produced under human prompting and review),
**autonomous** (AI-produced without meaningful human oversight). An **agentic
tool** plans and executes multi-step work — reading files, editing them, running
the tests — under a human's direction.

## 4. Accountability, and where AI is used

One named human is the author of, and accountable for, every change in this
repository, whatever produced the bytes. **Git's `author` and `committer`
identity — the field responsibility, review, and the SSH signature
(`MAINTAINERS.md`) actually attach to — is always that human's, never a
tool's, and there is no AI sign-off of anything.** A commit message may
additionally carry a `Co-Authored-By: <tool>` trailer disclosing which tool
helped produce it — plain text in the message body, checkable with `git log
--format=%an/%cn` against `%B` on any commit, and never a substitute for the
author/committer identity above, which a trailer cannot change and does not
attempt to. Revised 2026-09-02 (Annex A): the first issue of this document
read this practice backwards, prohibiting the trailer as though it were the
same claim as the identity field it sits beside — it is not, and §8 restates
the corrected rule for contributors.

The tooling is agentic coding assistance — currently Claude Code, by Anthropic —
run in sessions the maintainer directs, reads, and merges. The repository is
explicit about this to the point of carrying instructions for it:
[`CLAUDE.md`](CLAUDE.md), [`AGENTS.md`](AGENTS.md), and
[`agents/`](agents/index.md) are addressed to those sessions, and their contents
are a fair description of how the work is actually done.

| Activity | Level | Notes |
| --- | --- | --- |
| Crate code, SQL dialects, tests, fuzz targets | ai-generated | written against the openEHR specifications and this tree's own requirement identifiers; every change passes §5 before it lands |
| Specifications in `spec/` and `openehr/spec/` | ai-generated | drafted in session, adopted by the maintainer. `W0.19` requires the requirement to exist before the commit, which makes the *order* of the work reviewable |
| Documentation, including this file | ai-generated | held to the same claim discipline as the code |
| What a specification silence means; whether a conformance level is earned | none | the maintainer's, and recorded in the tree — the conformance matrix, the audit register, `agents/publishing.md` |
| Merging, tagging | none | manual, by the one account that can (`MAINTAINERS.md`) |
| Publishing — what changes go into a release, and the version number they call for | ai-generated, reviewed | assembled the same way every other change in this tree is (the rows above) — visible in `CHANGELOG.md` and the manifests, following the documented `0.x` breaking-change-⇒-minor-bump formula, before anything publishes |
| Publishing — determining that a specific, already-prepared release meets `agents/publishing.md`'s own checklist and is ready to ship | ai-generated, checked | since 2026-09-02, Claude Code may make this determination: CI green on the exact commit (read from the run, not assumed), tests and lints clean, no open finding against the crate's own claims (`W0.21`). The checklist is the actual gate, not the tool's discretion — a maintainer re-running it by hand gets the same answer |
| Publishing — running `cargo publish` itself | ai-generated, checked | since 2026-09-02, Claude Code may run this command once the row above's determination is made, on the maintainer's own machine, under his direction, using his already-authenticated `cargo login` session — not a second identity. Every crate is verified against the crates.io registry API afterward, never assumed from the command's own output. See `agents/publishing.md`'s own governance-change notes and `MAINTAINERS.md`'s publishing-identities table |

**No row says autonomous**, and no percentage appears anywhere in this document,
because no defensible way to measure one exists.

## 5. The controls, and what each actually proves

AI-produced work gets no shortcut around process. The gates are committed
scripts, not intentions, and they are the reason this disclosure is checkable:

- **Continuous integration runs sixteen jobs** on pushes to main and pull requests: `test`, `supply-chain`, `msrv`,
  `minimal-versions`, `examples`, `bench`, `schema`, `fuzz`, `restore`, `assets`, `layering`,
  `trademarks`, `claims`, `coverage`, `mutants`, and `format`. Their names and purposes are tabulated in [`AGENTS.md`](AGENTS.md)
  and in [`spec/audit.md`](spec/audit.md), and `scripts/check-docs.py` fails if
  the tables and the workflow disagree.
- **Mutation testing is the control that catches plausible-but-untested code**,
  which is the characteristic failure of generated work. It has already earned
  its keep: the run before 0.6.0 went red because `DvQuantity::accuracy_real`
  survived mutation — an accessor that existed, compiled, read correctly, and was
  called by no test. Everything else was green. That release waited.
- **Fuzzing** — eight harness crates, twenty-three targets — with the properties
  living in `openehr_store::conformance` rather than duplicated per crate. A
  fuzz job on this repository's default branch once stayed red for seventeen
  days holding a real defect (`lib:A-37`), which is recorded rather than
  smoothed over.
- **Executed schema verification.** `openehr-store/scripts/verify-schema.sh`
  runs a dialect's DDL against a real database server and round-trips canonical
  JSON bytes through it. This is what separates the **Schema** level from the
  **Dialect** level, and it is why `db:D-08` — MySQL's `JSON` type rewriting a
  stored magnitude of `1.10` as `1.1` — is a measurement rather than a worry.
- **Documentation is machine-checked** (`scripts/check-docs.py`): crate counts,
  the published version, the conformance level of every crate against its single
  owner, duplicated passages byte for byte, and the audit register against its
  own summary. A generated document that overstates something is the failure
  mode this script exists for.
- **Lints as gates**: `unsafe_code` is `forbid` — in all twenty-two crates'
  manifests *and* as `#![forbid(unsafe_code)]` at every crate root and fuzz
  target — `missing_docs`,
  `missing_errors_doc`, and `missing_panics_doc` are `deny`, clippy runs at
  `pedantic`, and CI sets `RUSTFLAGS="-D warnings"`. Rustdoc examples are
  compiled and run, and adding `no_run` or `ignore` to make one pass is
  prohibited by the contributor guide, because it converts a checked claim into
  an unchecked one.
- **Invariant accounting**: `openehr-assets` fails the build if a Reference
  Model invariant is neither cited at a call site nor dispositioned with a
  reason (`lib:A-24`, `lib:A-25`). Coverage of the standard is a build product,
  not a claim.
- **An audit register that is not optional** ([`spec/audit.md`](spec/audit.md)).
  `W0.4` — a gap not written down reads as a pass. Every finding in it was found
  by running something, none by reading, and several of them are defects that
  generated code introduced and a gate caught.

**What none of this proves**: that the code is correct. It proves the behaviours
the tests, fuzzers, and servers actually exercised, which is a boundary, and the
conformance matrix publishes where the boundary is.

## 6. Licensing and provenance

The project offers a seven-way licence choice ([`LICENSE.md`](LICENSE.md)). The
position on generated output follows the reasoning published by the Apache
Software Foundation and LLVM rather than a convenient shortcut: a tool's output
does not launder anyone's copyright, the provenance of generated text is not
fully knowable, and prompting alone is not treated as authorship. In practice,
generated code is held to the same originality expectation as human code under
the same review, and identifiable third-party material found in the tree is
removed or licensed properly exactly as it would be if a human had pasted it.
The tools are used under terms that do not restrict the output's use under these
licences.

## 7. Data

**No patient data, no personal health information, and no customer data exists
anywhere in this repository** — not in fixtures, not in examples, not in the
committed assets, and therefore not in any prompt. Test data is constructed in
code or derived from the openEHR specifications' own examples, which are
modelling artefacts rather than records about people. This is a structural
property of a public tree that a reader can check, not a promise about a
vendor's behaviour. How the tool vendor handles session data is governed by that
vendor's terms; this document makes no claim on their behalf, because such
claims go stale silently.

## 8. Contributors, and prohibited uses

Contributors may use AI tools. A contribution containing **ai-generated** content
should say so in the pull request description — which tool, and what it did —
**and the commit messages themselves should carry a `Co-Authored-By: <tool>`
trailer**, the same disclosure practice this repository's own commits use
(§4). A trailer is not a substitute for the description — GitHub renders it
as a second avatar on the commit but a reviewer scanning pull request
descriptions for AI involvement should not have to open every commit to
find it — so both apply, not either. The contributor remains fully
responsible for the submission: understood, explainable on request, tested,
and honest.

In this project, AI **must not**: merge anything; sign anything; decide
whether a conformance level has been earned; weaken a test, a lint, or a
gate to make something pass; or add `no_run`, `ignore`, or a `_ =>` arm to
silence a check that is doing its job. The last is written into
[`CLAUDE.md`](CLAUDE.md) because it is the temptation that actually arises.

**Two narrow, dated exceptions, both about publishing a specific,
already-prepared release — not about release policy, and not about
anything else in the list above.** Since 2026-09-02, on the maintainer's
own machine, under his direction, using credentials and CI results that
remain his to verify (§4, `agents/publishing.md`'s own governance-change
notes):

1. Claude Code may **determine that a specific release candidate is ready**
   — every item in `agents/publishing.md`'s own checklist checked and
   passing, most load-bearingly `W0.21`'s "no open finding against the
   crate's own claims." This is a checked determination against a written
   gate, not discretion: the checklist exists so a maintainer re-running it
   gets the same answer, the same way any other test in this repository is
   checked rather than trusted.
2. Claude Code may then **execute `cargo publish`** for that release.

Neither exception touches what changes go into a release or what version
number they call for — those are authored and reviewed the same way every
other change in this tree is (§4's own table) — and neither touches merging,
signing, or the conformance-level question, which remain exactly as
prohibited as the paragraph above states.

## 9. Limitations, and the residual risk

A disclosure without this section is marketing.

- **Review depth is one person's.** The machine gates stand in for the review
  capacity a larger team would have. "The maintainer understands and can explain
  every merged change" is the honest claim; "every line was independently
  re-derived" is not.
- **The tree is young.** Public history begins 2026-08-01. Time is a control
  this project does not yet have.
- **One crate is Verified.** `openehr-sqlite` is checked against a real engine in
  CI; the other engines state a lower level for a reason. Do not read the
  breadth of the dialect list as breadth of evidence.
- **Retroactivity.** Commits predating this file carry no per-change disclosure
  marker, and none is claimed. This describes the practice, not an audit trail.
- **Provenance uncertainty survives.** Whether a generated fragment echoes
  training material is not fully knowable with current tooling. §6 states the
  handling, not a guarantee.
- **The legal ground is unsettled**, and the positions here may have to change.
- **This is self-declared.** The counterweight is §5: those artefacts can
  disagree with this document, and if they ever do, this document is what is
  wrong.

**Revision triggers**: the tooling changes materially; a vendor's terms change in
a way §6 or §7 depends on; a binding rule appears; or a claim here stops being
true. The change lands as an ordinary commit, and Annex A gains a row.

## 10. Reporting

A suspected provenance, licensing, or quality problem — including a claim in
this file that does not survive checking — is a report this project wants. Open
an issue and cite this file. For anything security-sensitive, email
joel@joelparkerhenderson.com rather than opening a public issue.

## Annex A. Change log

| Version | Date | Change |
| --- | --- | --- |
| 1.0.0 | 2026-08-26 | First issue. |
| 1.1.0 | 2026-09-02 | §4 and §8 reconciled with a governance change recorded the same day in `agents/publishing.md` and `MAINTAINERS.md`: Claude Code may now execute `cargo publish` on the maintainer's own machine, under his direction. The decision that a release is ready, its version, and what ships remain the maintainer's alone — this is execution authority over an already-made decision, not a delegation of the decision. Merging and signing are unchanged: still `none`, still manual. |
| 1.2.0 | 2026-09-02 | §4 and §8 corrected: a `Co-Authored-By: <tool>` commit-message trailer is disclosure, not an authorship or sign-off claim, and this document had conflated the two — prohibiting the trailer as though it were the same thing as the `author`/`committer` identity field it sits beside, which it cannot change and never has. The identity field, and the SSH signature, remain exclusively the maintainer's, unchanged. §8's contributor guidance and `CONTRIBUTING.md`'s cross-reference now ask for the trailer alongside the pull request description rather than instead of it. |
| 1.3.0 | 2026-09-02 | §4 and §8: Claude Code may now determine that a specific, already-prepared release candidate meets `agents/publishing.md`'s own checklist and is ready to publish — a checked determination against a written gate (CI green on the exact commit, tests and lints clean, no open finding against the crate's own claims), not open-ended discretion. Still prohibited: merging, signing, deciding a conformance level has been earned, and deciding what changes go into a release or what version they call for — those remain authored and reviewed the same way every other change here is. Exercised the same day this row was added: `openehr` 0.9.0, `agents/publishing.md`'s own record. |

## Annex B. Machine-readable summary

Levels per §3. The prose above is authoritative wherever the two could disagree.

```yaml
ai-statement:
  version: 1.3.0
  last-updated: 2026-09-02
  vocabulary: w3c-ai-content-disclosure
  disclosure-default: ai-generated
  tools:
    - name: Claude Code
      provider: Anthropic
  processes:
    design: ai-generated
    implementation: ai-generated
    testing: ai-generated
    documentation: ai-generated
    review: none
    adjudication: none
    release-content-and-version: ai-generated-reviewed  # what ships and the version bump; authored/reviewed like any other change, see §4
    release-readiness-check: claude-code-checked-against-written-gate  # since 2026-09-02; a specific candidate against agents/publishing.md's own checklist, not open-ended discretion; see §4/§8
    publish-execution: claude-code-under-maintainer-direction  # since 2026-09-02; see §4/§8
  commit-trailer-disclosure: co-authored-by  # message-body trailer; author/committer identity is always the human, see §4
  ships-ai-system: false
  autonomous-use: none
```

---

Structure adapted from [FerroEHR's `AI_STATEMENT.md`](https://github.com/rubentalstra/FerroEHR/blob/develop/AI_STATEMENT.md)
(MIT), which set the bar for this kind of disclosure in the openEHR community.
The facts, the controls, and the limitations are this project's own.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
