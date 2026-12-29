# Focused crates: `openehr-aql`, `openehr-json`, `openehr-archetype`, `openehr-server`

**Normative.** Requirement prefix: `FC`. RFC 2119 keywords, per
[`index.md`](../index.md).

*(Written 2026-12-17, before the four crates' code landed, per `W0.19`.)*

## Why these exist

Four names a reader would reach for when looking for openEHR tooling in Rust:
`openehr-aql`, `openehr-json`, `openehr-archetype`, and `openehr-server`.
The capability behind the first three already lives inside `openehr`, as the
`aql`, `rm` + `validation`, and `am` modules, and the fourth's lives in
`openehr-axa`. Each crate here is a thin owner of one job a user would
otherwise have to assemble: a query inventory and safe parameter binding, a
whole-document read that says what it lost, a whole-file archetype read, and a
configuration check before the service boots. Each also ships a command-line
binary, so the job can be done without writing Rust.

They are deliberately **not** re-exports of a module: a crate that only
re-exports another is a name held for its own sake, and crates.io's usage
policy forbids that.

This is its own document rather than a section of [`index.md`](../index.md)
for the reason [`rust-msrv-n-minus-2/index.md`](../rust-msrv-n-minus-2/index.md)
is: it is one decision that four crates share, and no existing section owns it.

## Requirements

### What all four share

- **FC1** A focused crate depends inward only, on `openehr`, or for
  `openehr-server` on `openehr-axa`, and adds **no clinical rule of its
  own**. Every verdict it reports comes from a function of the crate it wraps.
  A rule enforced in a focused crate and not in `openehr` would stop applying
  the moment somebody calls `openehr` directly: the reason `openehr-axa`
  adds none either.
- **FC2** Each crate is a library plus a command-line binary of the same name.
  The binary exits **0** when every input is clean, **1** when any input is
  refused or has findings, and **2** on a usage error or an input it could not
  read. A script piping files through it needs to tell "the data is wrong"
  from "the command was wrong", and one non-zero status for both cannot.
- **FC3** The binary writes human-readable text by default and
  machine-readable JSON under `--json`. It **MUST NOT** report an input as
  clean that it did not read (`W0.3`): an unreadable file is a verdict of its
  own, never an omission from the totals.
- **FC8** A focused crate stays `publish = false` until the owner publishes
  it. Its version matches its siblings (`0.20.1` today), and it satisfies
  every repository-wide rule that applies to the eight published crates:
  licence (`W0.22`), MSRV (`RV1`), lints, the trademark notice, and
  supply-chain checks. Publishing is what reserves a name on crates.io, and
  publishing is never done here without the owner (`agents/publishing.md`).

### `openehr-aql`

- **FC4** `analyse` parses a query with `openehr::aql`, runs
  `AqlQuery::check`, and returns an inventory:
  - the canonical text;
  - each `FROM` class with its alias and archetype id;
  - the parameters;
  - the identified paths, grouped by alias;
  - `DISTINCT`, `TOP`, `LIMIT` and `OFFSET`.

  `format` returns the canonical text, and the formatted text **MUST** parse
  to an AST equal to the original. A construct that does not round-trip is a
  finding against `openehr::aql`'s `Display`, and is registered as one, not
  worked around here.
- **FC4a** `bind` substitutes parameters **in the AST**, never by splicing
  text, so a bound string value cannot change the query's shape. It refuses,
  naming them, any parameter left unbound and any binding the query does not
  use. A binding the query ignores is most often a misspelt name, and a query
  run with the misspelt parameter unbound does not do what its caller
  believes.

### `openehr-json`

- **FC5** `read` dispatches on the top-level `_type` to the `openehr`
  class it names. It refuses, by name:
  - an input that is not JSON;
  - an input that is not a JSON object;
  - an object with no `_type`;
  - a `_type` it does not read.

  Every document it reads is validated with `openehr`'s `Validate`. A class
  with no validation **MUST NOT** be reported as clean.
  On a parser failure, library and CLI diagnostics MUST use a fixed failure
  category and the parser's position. They MUST NOT copy the parser's
  message, which can contain unquoted input (`lib:X11.7`). The dispatch
  error for an unknown class may name bounded design-time vocabulary
  (`lib:X11.7a`).
- **FC5a** `check` reports every member of the input that writing the
  document back does not reproduce, by JSON pointer. That is the defect class
  of `lib:A-101`: reading a document dropped attributes, and every test still
  passed, because each test compared the reader against itself.

### `openehr-archetype`

- **FC6** `read` reads a whole ADL file:
  - it takes the dialect (ADL 2 or ADL 1.4) from the header, and reads the
    header with that dialect's reader;
  - it cuts the `definition` section at the column-zero section keywords,
    the rule `openehr/tests/adl_corpus.rs` uses;
  - it parses the section with `openehr::am::parse_definition`.

  A refusal names the stage that refused (header, no definition section, or
  definition) and keeps the underlying error, so a refusal by name
  (`lib:K15.6`) stays distinguishable from a failure. A partial parse is never
  accepted (`lib:K15.7`).
- **FC6b** *(added 2026-12-24)* `build` goes on from `read` to an
  `openehr::am::Archetype`, for an ADL 2 file. It hands the `language` and
  `terminology` sections to `openehr`'s readers (`lib:K15.35`) and the parts to
  `Archetype::new`, and keeps each refusal's stage and error as `read` does. An
  ADL 1.4 file is refused whole, not converted (`lib:K15.8`). The result
  **MUST** list every section the file has that was not read, and its
  `check --build` line **MUST** show that list and the codes left undefined
  (`lib:K15.36`): "built" is not "valid". It reads each optional metadata
  section, `description` (`lib:K15.37`) and `annotations` (`lib:K15.47`),
  independently. A refusal of either leaves the constraints intact. The
  result **MUST** keep each section or its refusal and the line **MUST**
  show every such refusal. A repeated section that `build` reads **MUST**
  be refused at the second keyword to avoid silently dropping its contents.
- **FC6a** Checking a tree of files gives **every** file a verdict: parsed (or
  built, `FC6b`), refused by name, failed, or unreadable. Files are listed in a stable, sorted
  order, so two runs over the same tree can be compared line by line. The
  archetype corpus is read where it is and never vendored, and test fixtures
  are written for the purpose.

### `openehr-server`

- **FC7** `openehr-server` runs the `openehr-axa` service unchanged. It
  **MUST NOT** fork or reimplement the service (rule 4 of `CLAUDE.md`), and
  it adds no route. Its own work is the preflight, `check`. The preflight:
  - reads the configuration the service reads at boot, through
    `openehr-axa`'s own parsing functions;
  - reports every problem at once, not only the first;
  - opens no listener and writes nothing to the store.

  A service that refuses to start names one problem per attempt. An operator
  fixing a deployment one restart at a time is the failure the preflight
  removes.
- **FC7a** `openehr-server` cannot be published before `openehr-axa` is, because
  a published crate cannot depend on an unpublished one. Its README says so.

## Status

| Requirement | Evidence |
| --- | --- |
| `FC1`–`FC8` | The tests of each crate, run by the `test` CI job. Nothing here is published. |
