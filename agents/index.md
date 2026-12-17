# agents

Topic guides for working in this repository. Start with
[`../AGENTS.md`](../AGENTS.md), which covers the layout, the build commands, and
the rules that matter most.

**None of this is normative.** These files describe how to work. The
specifications decide what must be true (`W0.2`):
[`spec/index.md`](../spec/index.md),
[`spec/databases/`](../spec/databases/index.md),
[`openehr/spec/`](../openehr/spec/index.md).

## Guides

| Guide | Read it when |
| --- | --- |
| [adding-an-engine.md](adding-an-engine.md) | Adding a SQL engine crate, or changing a dialect. |
| [conformance.md](conformance.md) | Claiming or checking a conformance level. |
| [publishing.md](publishing.md) | Publishing to crates.io. |
| [openehr-concepts.md](openehr-concepts.md) | You know FHIR, or you are new to openEHR. |
| [auditing.md](auditing.md) | Auditing the tree, or you found something wrong. |
| [testing.md](testing.md) | Writing or running a test, fuzz target, or mutation run. |
| [glossary.md](glossary.md) | You meet an openEHR term you do not know. |

## The one-paragraph version

Twenty-two crates, each its own Cargo workspace. `openehr` is the Reference
Model. `openehr-store` holds everything about persistence that is not a SQL
spelling — the five-table schema, the projection onto rows, the commit rules,
and the conformance suite. Six engine crates each supply one `Dialect`, owning
exactly four things: type spellings, identifier quoting, placeholder style,
and append-only enforcement. `openehr-sqlite` and
`openehr-postgresql` also have a `Store`.
`openehr-axa` puts an HTTP API in front of it, outside the conformance
ladder (`W0.32`). `openehr-assets` regenerates the committed DDL/schema files
and fails the build if one is stale. Four focused crates — `openehr-aql`,
`openehr-json`, `openehr-archetype`, `openehr-server` — each wrap one job of
`openehr` or `openehr-axa` in a library and a command-line tool
(`spec/focused-crates/index.md`). Eight fuzz harnesses drive 23 targets —
six over the dialects, `openehr-fuzz` over the Reference Model parsers, and
`openehr-store-fuzz` over projection and the integrity check.

The eight publishable crates (`openehr`, `openehr-store`, and the six dialect
crates) are live on crates.io at **0.16.0**; the other fourteen — `openehr-axa`,
`openehr-assets`, the four focused crates, and the eight fuzz harnesses — are
`publish = false`.
[`publishing.md`](publishing.md) is the file that tracks versions; this
paragraph restates one and is not the place to change it. Each engine crate
carries a dialect annex at `spec/14-<engine>-dialect.md`.

## The failure this architecture is shaped by

The sibling FHIR monorepo gave each of six ports a full copy of the DDL
generator. One copy spent that fork's entire life emitting another engine's
types, because nothing ever compared the copies.

So here the shared logic lives once and the dialects own only spellings. That is
necessary and it was not sufficient: this repository reproduced the same defect
in `openehr-mariadb`, which was a name-substituted copy of `openehr-mysql`
emitting byte-identical DDL while claiming a MariaDB server had accepted it. The
guard that exists to catch exactly that compared five dialects, and this was the
sixth.

Two lessons are worth carrying into anything you do here:

1. **A guard is only as wide as its input list.** Check the guard's coverage, not
   just its result.
2. **A claim nobody re-ran is a claim nobody checked.** Every finding in
   [`spec/audit.md`](../spec/audit.md) was found by running something, never by
   reading something.
