# Changelog

Covers the eight published crates as a set: `openehr`, `openehr-store`,
`openehr-sqlite`, `openehr-postgresql`, `openehr-mysql`, `openehr-mariadb`,
`openehr-mssql`, `openehr-oracle`. They are versioned in lockstep and released
together.

## Unreleased

- `openehr-postgresql`: a statement the server refuses is reported with its `SQLSTATE`
  and the table, column or constraint that refused it. It said `db error`. The
  server's message and detail are still left out, since they can quote a row
  (`db:D-67`). PostgreSQL cannot store U+0000 in text, which SQLite can; the
  dialect annex now says so (`M14.17`, `db:D-68`).

- `openehr-axa`: a commit that sends `openehr-item-tag` or `openehr-version-item-tag`
  is refused with `501`. The tags were dropped and the commit accepted (`db:D-66`).

- `openehr-axa`: `GET …/composition/{uid}?version_at_time=…` answers with the version
  current then. It ignored the time and answered with the latest (`db:D-64`).
- `openehr-axa`: `POST /query/aql` applies `offset` and `fetch`, which it ignored, and
  refuses them beside a `LIMIT` or `OFFSET` in the query (`db:D-65`).

**Documents 0.22.0 read are now refused** (`lib:J9.18`, `lib:A-202`). Each lost
data when it was read: a `DV_CODED_TEXT` where only a `DV_TEXT` can be held lost
its code, a `PARTY_RELATED` where only a `PARTY_IDENTIFIED` can lost its
relationship, an `ATTESTATION` given as an `AUDIT_DETAILS` lost its reason and
proof, and a `LOCATABLE_REF` given as an `OBJECT_REF` lost its path. The error
names the attribute. Anything already stored after such a read does not hold it.

- A reference (`OBJECT_REF` and its subclasses) no longer writes back a `_type`
  that names neither it nor a subclass of it; it is ignored (`lib:A-204`).

- `openehr-axa` takes an OPT 1.4 template over HTTP, at ITS-REST's
  `POST definition/template/adl1.4`, from a token whose `openehr_templates` claim
  lists `add` (`db:S1.28`, `db:PR12.28`). It writes it into the `OPENEHR_TEMPLATES`
  folder, so the database is unchanged.
- `openehr-axa` serves ITS-REST's `versioned_composition` and `versioned_ehr_status`
  resources: the object, its revision history, and its versions by time or by id,
  as `ORIGINAL_VERSION`s (`db:S1.29`).

## 0.22.0 — unreleased

All eight crates move to 0.22.0. `openehr` 0.22.0 was published on 2027-01-01; the
other seven are not yet published. A minor release because validation gives
different verdicts and more archetypes and templates are read.

Security advisory: [`GHSA-xwgc-69hc-425q`](https://github.com/openehr-rust/openehr-rust/security/advisories/GHSA-xwgc-69hc-425q).

**Security:** `openehr::am::flatten` in 0.21.0 could turn a short archetype into
more than memory holds. Upgrade from 0.21.0 if you flatten archetypes from a
source you do not control (`lib:A-200`).

**If you validate records against archetypes, check your results again.**
Records that were refused may now pass, and date and time patterns now fail
records that do not follow them.

- `openehr-axa` lists the templates it holds, and serves each as XML, at ITS-REST's
  `definition/template/adl1.4` (`db:S1.27`). `openehr::am::IngestedOpt14` has the
  template's `concept`.
- `openehr-axa` says why a request body could not be read: the kind of failure, the
  line and column, and the name of a missing attribute. It used to answer a bare
  `422`. `StoreError::Json` names a missing attribute too (`db:PR12.27`, `db:D-62`).
- A deployment can hold its records to operational templates.
  `openehr_store::Templates` says whether a composition may be committed under the
  OPT 1.4 template it names, and what of the template could not be decided
  (`db:H5.26`). `Store` does not ask it. `openehr-axa` does when
  `OPENEHR_TEMPLATES` names a folder of them, and answers `422` to a composition
  that is refused (`db:S1.26`). `StoreError` has a new variant, `NotAdmitted`.
- `openehr::am::parse_opt14_xml`, `IngestedOpt14`, and `Opt14Error` ingest
  OPT 1.4 XML `<template>` documents into `OperationalTemplate` with SHA-256
  provenance, coded texts, quantities, ordinals and scales included. What has no
  exact equivalent is refused by name (`lib:K15.53`, `lib:K15.16`,
  `lib:A-193`). 71 of the 75 templates in EHRbase's openEHR_SDK are read.
- An archetype that only constrains an optional attribute, as in
  `precision matches {1}`, no longer requires it. `parse_definition` states no
  `occurrences` for a value written inline (`lib:A-197`).
- An attribute the Reference Model does not give a class, such as
  `EVENT.offset`, is reported as unchecked. It was taken for one the record left
  out. `is_integral` is reached by a path, and `openehr::am` has
  `rm_class_has_attribute` (`lib:A-196`).
- Validation knows an embedded archetype by its `archetype_node_id`, with
  `archetype_details` or without. Records that leave them out were refused
  (`lib:A-195`).
- Validation tries each of several siblings that share a node code, and counts
  them apart. It used to check the first only, and refused valid records
  (`lib:A-194`). Only an archetype built in memory or read from JSON could have
  such siblings before.
- What an archetype can cost is bounded. `openehr::am::flatten` in 0.21.0 could
  turn a short archetype whose references double into more than memory holds. It
  now refuses more than 100,000 objects or 64 levels written out, as template
  expansion does, and validation leaves unchecked what would take too many
  combinations of alternatives (`lib:K15.34`, `lib:A-200`).
- Validation checks the parameter of `DV_INTERVAL<DV_COUNT>`, `REFERENCE_RANGE<…>`,
  `HISTORY<…>` and `EVENT<…>` against what the record holds. It used to report
  each as unchecked, and could not tell apart alternatives that differ in it
  (`lib:K15.56`).
- Validation applies the pattern of a date, time or duration, such as
  `yyyy-mm-ddTHH:MM:SS` or `PWD`, which it used to report as unchecked. A record
  whose value lacks a required part, or has a forbidden one, now has a violation
  (`lib:K15.55`).
- `openehr::am::parse_definition` gives a primitive with no constraint, such as
  `String[id3]`, its own kind. It was a `C_BOOLEAN`, so every valid value was
  refused. `matches {*}` is read as no constraint, and `∈` as `matches`
  (`lib:K15.54`, `lib:A-199`).
- `openehr::am::convert_adl14`, `ConvertedAdl14`, and `ConversionProvenance`
  convert ADL 1.4 archetypes into AOM2 with SHA-256 provenance. Coded texts,
  quantities, ordinals, slots and ADL 1.4's own defaults are included, and what has
  no exact equivalent is refused by name (`lib:K15.52`, `lib:K15.8`, `lib:K15.9`,
  `lib:A-198`). 563 of the 593 ADL 1.4 files in openEHR's archetype library are
  converted.
- `openehr::am::expand_template`, `OperationalTemplate`, and
  `validate_against_opt` expand a template archetype with its lineage and
  `C_ARCHETYPE_ROOT` fillers into a self-contained OPT2 validated offline
  against embedded `component_terminologies` (`lib:K15.51`, `lib:K15.14`,
  `lib:K15.15`, `lib:K15.17`). What an archetype prohibits stays in the
  template, where OPT2 removes it, so that it is still refused (`lib:A-190`).
- `openehr::am::parse_rules` parses the core ADL 2 `rules` statement and
  expression grammar (`base_expressions.g4`) into `RuleStatement` / `RuleExpr`
  carried losslessly on `Archetype` and reported unchecked during validation
  until evaluated (`lib:K15.50`, `lib:K15.10`). An expression or type nests at
  most 64 levels, chains of operators included (`lib:A-201`).
- `openehr::am::parse_adl2` reads a whole ADL 2 archetype document into an
  `Adl2Document` (header, `language`, `description`, `definition`,
  `rules`, `terminology`, `annotations`, and `component_terminologies`)
  (`lib:K15.49`). A `description` or `annotations` it refuses is reported in
  `refused_metadata`, and the archetype is kept.
- `openehr::am::parse_component_terminologies` reads an ADL 2
  `component_terminologies` section keyed by archetype identifier
  (`lib:K15.48`).
- `openehr::am::flatten` now writes a `use_node` inline when a child
  restates the same reference alongside deeper path edits, instead of
  refusing it as unsupported (`lib:K15.43`).

## 0.21.0 — 2026-12-29

All eight crates are published at 0.21.0. A minor release because
archetype validation now follows `use_node` references, flattening adds
`exclusive_redefinitions` to flat JSON, and `openehr::am::parse_annotations`
is added.

**If you validate records against archetypes, check your results again.**
`use_node` references that previously stayed unchecked now produce verdicts.

- Validation now follows `use_node` references to complex objects in a flat
  archetype, including references inside a slot filler. Previously it
  reported every reference as unchecked. Errors point to the reference
  in the record. Unresolved targets still leave checks open.
- Flattening previously allowed some replacements to widen the target's
  class or occurrence limit. It now checks both and refuses references
  to other references (`lib:A-188`).
- Inherited `use_node` paths now follow a unique replacement. If the
  target is excluded, a reference with its own count keeps the target's
  content constraints and resolves nested references inside it (expanding
  nested locally counted references to excluded targets, while refusing
  cycles and missing targets). The initial implementation could lose them
  and accept a Boolean where text was required (`lib:A-189`).

- `openehr::am::flatten` preserves the shared limit when several optional
  alternatives replace one optional container member (`lib:K15.43`).
  Flat JSON stores the replaced codes in `exclusive_redefinitions` and
  omits the field when empty. Older readers ignore this limit. Use an
  updated reader to validate records against these flat archetypes. A
  member matching several alternatives counts once towards their shared
  limit (`lib:K15.41`).

- A `C_STRING` regular expression previously allowed its own spelling as a
  literal (`lib:A-185`). Redirected `use_node` references are now reported
  as unsupported. They previously produced a spurious type error
  (`lib:A-187`).

- `openehr::am::parse_annotations` reads ADL 2 documentation by language,
  path and tag (`lib:K15.47`). The ADL 2 header reader previously described
  several sections with separate readers as unimplemented. Its error now
  explains where the header ends. The annotations JSON reader now ignores
  unknown fields, including `_type` (`lib:A-186`).

- PostgreSQL's live restore drill now compares a logical dump with recovery
  from a base backup and archived WAL (`db:O10.19`). The test harness
  allocates its own loopback ports (`db:D-61`).

- The AQL parser now keeps pending `FROM` operators and grouped conditions
  off the thread stack. The nesting limits remain at 128. The combined
  limits previously needed about 3 MiB in debug builds (`lib:A-88`).

- The `openehr-axa` container image ships its `Cargo.lock`, so that a scanner
  can list all locked crates, including those for other targets, without
  the separate SBOM (`W0.43`).

## 0.20.1 — 2026-12-27

All eight crates are published at 0.20.1. This patch keeps every public
Rust API signature and wire format unchanged in the eight published crates.

- **Persistence and diagnostics** (`db:D-60`, `W-36`). The HTTP service
  requires a filesystem path for SQLite and refuses all `file:` URIs.
  JSON parser failures report a fixed category and position. Rejected
  values no longer leak through quotes embedded in error messages.
- **Queries and command-line tools.** Authenticated searches record malformed
  pagination and missing filters as refusals. The server preflight handles
  either flag order. AQL accepts native paths and resolves temporal values
  with their owning nodes. Empty archetype directory cycles fail checking.
- **Verification.** Every SQL client must succeed on both DDL passes and
  prove that both append-only tables refuse deletion. Mutation testing
  covers the buildable workspaces. Container checks compare package identities,
  block known exploited vulnerabilities and verify signed image restores.
- **Rootless Podman containerization (`W0.43`)**: digest-pinned non-Docker,
  non-Google container base images (`containers/images.sh`), static `musl`
  `FROM scratch` `openehr-axa` runtime image (`Containerfile`), hardened
  `compose.yaml`, local Fedora 43 signed-package recipes for PostgreSQL 18
  (`containers/postgresql-18/`) and MySQL 8.4 (`containers/mysql-8.4/`), static
  policy guard (`scripts/check-containers.py`), and end-to-end verification
  script (`bin/verify-containers`).
- **Homebrew and Winget CLI packaging (`W0.44`)**: release workflow
  (`.github/workflows/release.yml`), formula generator (`bin/homebrew-formula`),
  Windows archive and Winget manifest generators (`bin/package-windows`,
  `bin/winget-manifest`), and `spec/{homebrew,winget}/index.md` covering the
  four focused command-line tools.
- **Dependency updates and Dependabot coverage**: refreshed all 22 `Cargo.lock`
  files and compatible manifest floors to the latest Rust 1.99 releases, and
  registered the four focused crates in `.github/dependabot.yml` (22 of 22
  workspaces, enforced by `scripts/check-docs.py`).

## 0.20.0 — 2026-12-25

All eight crates move to 0.20.0. A minor release because
checking a record against an archetype gives different answers. No public signature
changed.

**If you validate records against archetypes, check your results again.** Much that
was reported unchecked now passes or is a violation.

- **A record is checked against a specialised archetype and all of its parents**
  (`lib:K15.44`). `validate_with_repository` takes the parents from the repository
  you give it, for the archetype itself and for one that fills a slot. When a parent
  cannot be found or merged, the report says why and does not pass.
- **A slot accepts an archetype that specialises the one it names** (`lib:K15.41`),
  such as a pump where the slot names a device. `validate_with_repository` looks its
  parents up, and checks the content against its own archetype. One that does not
  specialise it is now a violation. Both were reported unchecked.
- **A slot's `include` and `exclude` are evaluated** (`lib:K15.46`). An archetype they
  keep out is the new violation `ARCHETYPE_SLOT.includes` or
  `ARCHETYPE_SLOT.excludes`. As ADL 2 has it, one of them alone is only advice.
- **What fills an open slot is checked against its own archetype** when you give a
  repository. It was not looked at. One the repository does not have is now reported
  unchecked.
- **Regular expressions on text are evaluated** (`lib:K15.45`), for the forms ADL 2
  lists. They were reported unchecked. Any other form still is.
- **A text that matches an expression passes when a literal is listed beside it**
  (`lib:A-184`). It was reported as a violation. ADL cannot state such a list, so
  this affects only constraints built in code or read from JSON.
- `am::flatten` refuses an archetype that fills a slot its parent keeps it out of
  (`VARXS`).
- `am::flatten_with_repository` does the merge alone. To check many records against
  one archetype, merge it once and give the result.
- **A slot that names `v1` accepts `v1.0.3` from the repository** (`lib:A-183`). Before,
  the version had to match as text, so a slot that names only a major version, as most
  published ones do, was reported unchecked.
  If your repository returns a release for a major version, records now get a verdict
  there, and can have new violations.

## 0.19.0 — 2026-12-24

All eight crates move to 0.19.0. A minor release because
checking a record against an archetype gives different answers. No public signature
changed.

**If you validate records against archetypes, upgrade and check your results
again.** Versions through 0.18.0 report some conforming records as violations, and pass a record
checked against a specialised archetype alone (`lib:A-177`–`A-180`).

- **A specialised archetype no longer passes a record by itself** (`lib:K15.42`,
  `lib:A-178`). It states only what it changes, so the report now lists its root as
  unchecked and `is_conformant` is false. If yours is already merged with its
  parent, say so with `Archetype::as_flat`; `Archetype::is_flat` answers which.
- **An archetype that fills a slot is recognised** (`lib:A-177`). It was always
  reported as `Unrecognised_node_id`.
- **A class accepts those that inherit from it** (`lib:A-179`): a `DV_CODED_TEXT`
  where `DV_TEXT` is allowed, a `POINT_EVENT` for `EVENT`.
  `am::rm_class_conforms_to` answers the question for any two classes.
- **A choice of data values is decided** (`lib:A-180`), by class and then by trying
  each alternative. A value that breaks them all is the new violation
  `Alternatives`.

**A specialised archetype can be merged with its parent** (`lib:K15.43`), so records
can be checked against both.

- `am::flatten(child, parent)` returns an archetype that states everything. The
  parent must be flat, so merge a longer lineage from the top down.
- A child that widens its parent is refused, with the openEHR rule and the path. One
  this crate cannot merge yet is refused with the reason: `FlattenError` keeps the
  two apart. 207 of the 267 specialised archetypes in openEHR's public collection
  merge.
- `am::NodeIdSyntax::redefined` gives the code that a specialised code redefines.
- **The strength of a terminology constraint is read** (`lib:A-182`).
  `{preferred [ac1]}` was misread as a node of class `preferred`, without an error.

1,008 of the 1,379 ADL 2 files in openEHR's public collection now build an
`Archetype`, up from 926.

- **An archetype may leave the `cardinality` of a list unwritten** (`lib:K15.39`).
  A child allowed more than once under `items`, `events` or another openEHR list
  was refused (`VACSO`) unless the archetype wrote one.
- `CAttribute::is_multiple` says whether an attribute is a list, and
  `CAttribute::multiple` builds one with no stated size. The JSON form carries
  `is_multiple` for such a list only.
- `CObject::effective_occurrences` answers `0..*` for a child of such a list with
  no `occurrences` of its own. It answered `0..1`.
- `Archetype::new` and `check` ask for a term on each node directly under such a
  list (`VATID`). Before, they listed it in `undefined_codes`.
- **Ordering markers are read** (`lib:K15.40`). `after [id3]` and `before [id3]`, by
  which a specialised archetype places its nodes among its parent's, were refused.
  `CObject::sibling_order` returns the marker as a `SiblingOrder`. `Archetype::new`
  and `check` refuse one that cannot be right (`VSSM`); `am::flatten` checks that the
  parent has the node it names.

## 0.18.0 — 2026-12-24

All eight crates move to 0.18.0. A minor release because the minimum Rust version
and a public signature changed.

**If you validate records against archetypes read from ADL, upgrade.** Versions
through 0.17.0 report conforming records as violations, and pass some that are
not (`lib:A-173`, `lib:A-174`).

What can stop your code compiling:

- **The minimum Rust version is 1.99**, up from 1.98: two releases behind stable,
  which is now 1.101 (`RV1`).
- `am::CAttribute::existence` returns `Option<&MultiplicityInterval>`. `None`
  means the archetype states none. `CAttribute::single` and `container` take an
  `Option` there too; passing a `MultiplicityInterval` still compiles, but an
  argument written `x.into()` needs its type named.

What can behave differently:

- `am::validate_against_archetype` and `validate_with_repository` report fewer
  violations and find some they missed (first two entries below).
- `am::Archetype::new` and `check` accept archetypes they refused, and refuse a
  few they accepted. The rules they name have changed too.
- `Archetype::specialisation_depth` can return a different number.
- `ArchetypeTerminology::with_value_set` refuses a set whose own `ac`-code has no
  definition.

What changed, in detail:

- **What an archetype leaves unstated is no longer a violation** (`lib:K15.38`).
  Mentioning an optional attribute does not make it required (`lib:A-173`), a list
  with no written `cardinality` is not limited to one member (`lib:A-175`), and an
  attribute with no child constraints allows any value (`lib:A-176`).
- **Two broken constraints are now reported** (`lib:A-174`): an attribute the
  archetype prohibits, and a required child of an attribute that is absent.
- The JSON form of an archetype leaves out an unstated `existence`. One written by
  an earlier version has it filled in as `1..1`; read the ADL again to correct it.
- **An ADL 2 file can become an `Archetype`** (`lib:K15.35`). `am::parse_language`
  and `am::parse_terminology` read the two sections that had no reader; with
  `parse_adl2_header` and `parse_definition` they supply all of
  `Archetype::new`. 926 of the 1,379 ADL 2 files in openEHR's public collection
  build one. `rules` and `annotations` still have no reader.
- **The `description` section is read** (`lib:K15.37`). `am::parse_description`
  returns a `ResourceDescription`: authors, licence, lifecycle state, and purpose
  and use in each language.
- **Valid archetypes are no longer refused for an undefined code**
  (`lib:A-170`, `lib:K15.36`). A node needs a term under a container, as AOM2
  says, not everywhere. `Archetype::undefined_codes` lists what was let through.
  The value codes a constraint names are now checked, in tuples too, and so is
  the root's concept code.
- **A constraint whose value set is elsewhere is reported as unchecked**, not as
  a violation (`lib:A-170`).
- **Specialisation depth comes from the concept code** (`lib:A-171`), not from
  hyphens in the name.
- **A leading byte-order mark is read past** by both header readers
  (`lib:A-172`).
- The `VARDT` error names the class the definition constrains; it named nothing.
- `ArchetypeTerminology` gained `with_translation`, `definition_in`,
  `languages` and `value_set_codes`.

## 0.17.0 — 2026-12-24

All eight crates move to 0.17.0, published 2026-12-24. A minor release because
public types changed and some input that used to be accepted is now refused.

What can stop your code compiling:

- `openehr::aql::IdentifiedPath` has a new field, `predicate`; it and `OrderBy`
  are no longer `Eq`; `Predicate` has two new variants.
- `openehr_sqlite::rusqlite` is now 0.44.
- For a `Store` written outside this repository,
  `version_at_time_candidates_sql` takes five bindings, not four.

What can behave differently:

- Times with a missing minute or second, and dates and times in AQL, are
  compared by what they mean, and refused or "not comparable" where the record
  does not say.
- AQL refuses `TERMINOLOGY(…)` and unknown string escapes, and reads the known
  escapes.
- `interval_start_time` keeps fractions of a second.

What changed, in detail:

- **A failed SQLite commit no longer leaves the store inside its transaction**
  (`db:D-56`, `db:H5.23` clarified). When another connection's read blocked the
  `COMMIT` of `create_ehr_with_status` or `commit_ehr_status_with_contribution`,
  the store went on to read back the record it had not saved and to refuse every
  later write until it was reopened. It now rolls back and can be retried.
- **AQL compares and sorts dates, times and durations by what they mean**
  (`db:D-57`, `db:P6.27` added). They were compared as text, so with mixed UTC
  offsets a time filter left out matching records and `ORDER BY` ran in the wrong
  order, with no error. **Some queries that were answered are now refused**:
  where the record does not establish an order (a time to the minute against a
  limit inside that minute, a time with no offset against one with, a literal
  that is not a date or time), and `ORDER BY` over such values.
- **A partial time is no longer compared as if it were exact** (`lib:A-166`,
  `lib:D3.14` and `lib:V8.6` clarified). `09:00Z` against `09:00:30Z` is now "not
  comparable" from `semantic_cmp`; it was `Less`. An encounter that ends in the
  minute it began is accepted, and an as-of read returns a version committed at
  `09:00Z` from `09:01`. An interval from `09:00Z` to `09:00:30Z` is now refused,
  as any interval with unordered bounds already was. `DateTime::earliest_cmp` is
  new. **Breaking for a `Store` written outside this repository**:
  `version_at_time_candidates_sql` takes five bindings, not four.
- **Fractions of a second survive interval arithmetic** (`lib:A-167`,
  `lib:R4.12c` and `lib:R4.16` clarified). `interval_start_time` dropped or
  rounded them; it is now exact. `is_period_consistent` and
  `History::offset_seconds` answer `None` where a fraction is left over, instead
  of a rounded verdict.
- **`orion` 0.18.2 in `openehr-axa` and `openehr-server`**, for
  `RUSTSEC-2026-0705` and `RUSTSEC-2026-0710`. The service only verifies Ed25519
  tokens and did not reach the affected code. Neither crate is published.
- **Every buildable crate is under the coverage gate** (`W-23`). Five were
  measured by nothing. `openehr-postgresql` reached 100% of lines and
  functions, so no crate is on a lower floor. Its new tests cut the connection
  after every message of a commit: each time the caller gets an engine error and
  nothing is written. The cryptography inventory now also fails on an
  unclassified dependency of a cryptographic package (`W-33`).
- **A tuple's attribute names are checked** (`lib:A-168`). `parse_definition`
  accepted `[/, magnitude] matches {…}`, a tuple over an attribute called `/`.
  It is now refused by name, as the same name on an ordinary attribute was.
- **A real number with a leading zero in an archetype stays refused**
  (`lib:A-169`, `lib:K15.6` amended). ADL allows `007.5`; reading it would
  change the text the author wrote. The error now says so, where it said "not a
  valid REAL".
- **No line is excluded from coverage because it "cannot run"** (`W-23` closed,
  `W0.41` amended). 38 such lines are rewritten away, and five remain, each in
  an arm Rust requires. Two of the reasons given were wrong; both inputs were
  refused correctly and are now tested.
- **The compliance and privacy documents match the code** (`W-34`). They denied
  read recording, the digest chain, grant checks and the PostgreSQL store.
  Altered rows are now shown to be detected on PostgreSQL as well as SQLite
  (`db:D-59`); the store did not change.
- **Four focused crates, not yet published** (`spec/focused-crates/index.md`,
  `FC1`–`FC8`): `openehr-aql`, `openehr-json`, `openehr-archetype` and
  `openehr-server`. Each is a library and a command-line tool over one job
  `openehr` or `openehr-axa` already does, and adds no rule of its own. They
  are `publish = false` until the owner publishes them, and `openehr-server`
  cannot be published before `openehr-axa` is. None of the eight published
  crates changed.
- **The ADL header readers accept `specialise`** (`lib:A-153`). The grammar's
  keyword is `speciali[sz]e` in any case; only `specialize` was read, so 170
  corpus files that write the British spelling were refused at the header.
  `openehr-archetype` reads 1,031 of the corpus's 1,972 whole files, up from
  1,006.
- **AQL comments are read, and every unmodelled construct is refused by
  name** (`lib:A-154`, `lib:A-155`; `Q12.9f` added, `Q12.9a` amended).
  `-- …` to the end of a line is whitespace, as AQL's grammar defines it.
  `TERMINOLOGY(…)` used to parse as an ordinary function call and is now
  refused; `COUNT(*)`, `COUNT(DISTINCT …)`, `TOP n FORWARD` and a URI or
  terminology code were already refused, and now say so naming `Q12.9a`.
  A query that called `TERMINOLOGY` and parsed before is refused now. Found
  by running the AQL specification's example queries through `openehr-aql`.
- **Dependencies updated, and `openehr-sqlite` re-exports `rusqlite` 0.44**
  (breaking for a caller that uses `openehr_sqlite::rusqlite`, or pins its own
  `rusqlite` at 0.43 to share types with it). `rusqlite` 0.43 to 0.44 bundles
  `libsqlite3-sys` 0.41; its `SqliteFailure` now holds the extended code as
  `NonZero<i32>`, and the one comparison against it reads `.get()`. Every
  lockfile is refreshed within semver on 2026-12-23, to versions at least two
  days old.
  `openehr-postgresql` requires `postgres` 0.19.15.
  Outside the published crates, `openehr-axa` and `openehr-server` take `axa`
  0.27, with no source change. `matchit` stays at 0.8.4, pinned by `axum`.
- **`IntervalEvent::interval_start_time` refuses a start before year 0000
  without walking to it** (`lib:A-164`, `R4.16a` added). It stepped back one
  day at a time until the year underflowed `i32`, so a width of
  `PT9000000000000000000S` took 395 s of CPU before refusing. It now refuses
  where the arithmetic leaves year 0000. A start that goes below year 0000 is
  now `Error::Unsupported` (out of range) rather than the `Error::Parse` that
  formatting the year gave. The refusals now cite `R4.16`; they cited `R4.9`,
  which is about `ITEM_TABLE`.
- **AQL names a misplaced `ORDER BY`, `TIMEWINDOW`, and an `AS` name
  used as a path root** (`lib:A-163`, `Q12.9j` added, `Q12.14` amended).
  `LIMIT 5 ORDER BY …` and `TIMEWINDOW …` were refused as "unexpected
  trailing input"; they now say `ORDER BY` must come before `LIMIT`, and
  that SPECQUERY-20 removed `TIMEWINDOW`. `WHERE uid = …` after
  `AS uid` now says `uid` is a column's `AS` name. What is refused is
  unchanged. Found in EHRbase's integration-test queries.
- **An ISO 8601 basic-format date or time is refused by name** (`lib:A-161`,
  `D3.13a` amended). `20190114` was refused as "year is not four digits" and
  `091500` as "hour is not two digits"; both now name the basic format and
  `D3.13a`. What is refused is unchanged; only the reason changed.
- **AQL `ORDER BY` reads `ASCENDING` and `DESCENDING`; `NULL` is refused
  by name** (`lib:A-160`, `Q12.9` and `Q12.9a` amended). The grammar
  allows the long direction words, which were refused as "unexpected
  trailing input"; they render as `ASC` and `DESC`. A `NULL` literal was
  read as a path rooted at an unbound alias `NULL` and is now refused
  naming `Q12.9a`. Found by running the 869 queries in EHRbase's
  integration tests through `openehr-aql`.
- **AQL node-id predicates combine with `AND` and `OR`** (`lib:A-158`,
  `Q12.9c` amended): `c[at001 or at002, 'x']` parses, each node id read as
  the condition it abbreviates. It was refused.
- **AQL string escapes mean what the grammar says** (`lib:A-157`, `Q12.9i`).
  A backslash before `n`, `t`, `r`, `a`, `b`, `f` or `v` is that control
  character, a backslash, `u` and four hex digits is that code point, and
  octal escapes are read; each used to be read as the character after the
  backslash, so a condition comparing against one matched nothing. A
  backslash before any other character is now refused. A query that wrote
  such an escape now matches a different string, or is refused.
- **BREAKING: AQL parses the `VERSION` class and a predicate on a path's
  root alias** (`Q12.9g`, `Q12.9h`, `Q12.9a` amended). The two most common
  refusals among the AQL queries quoted in EHRbase's sources (28 and 24 of
  65). `FROM EHR e CONTAINS VERSION v[LATEST_VERSION] CONTAINS COMPOSITION c`
  and `SELECT c[openEHR-EHR-COMPOSITION.x.v1]/uid` now parse and render
  back. `aql::IdentifiedPath` gains a `predicate` field, and with it
  `IdentifiedPath` and `OrderBy` are no longer `Eq`; `aql::Predicate` gains
  `LatestVersion` and `AllVersions`. `archetype_ids()` now also returns an
  archetype named on a path's root alias, and `parameters()` a parameter
  used there or in `ORDER BY`. `openehr_store::aql::execute` refuses both by
  name (`db:P6.24` amended): it applies no root predicate and reads no
  versions.
- **Three more AQL constructs are refused by name** (`lib:A-156`, `Q12.9a`
  amended): a predicate on a path's root alias (`c[openEHR-…]/content`), an
  archetype predicate with a name, and a parameter as a whole class
  predicate. Each was already refused, under a reason that named nothing.
  Found by running the AQL quoted in EHRbase's sources through `openehr-aql`.
- **SQLite race tests accept a lock timeout as a losing outcome** (`db:H5.4`,
  amended 2026-12-16). A writer that waits past the five-second busy timeout
  gets `SQLite: database is locked`; no commit rule ran for it. Any other engine
  error from a loser still fails the tests. No library behaviour changed.
- **`openehr-postgresql` declares that its driver runs tokio** (`M14.2`, amends
  `db:S1.7`; `db:D-52` fixed). The `postgres` client has always run a private
  runtime; the README and the annex now say so. No code changed.
- **`openehr-postgresql` tests reading back an event context** against a real
  server. No earlier test had read a `context_start_*` or `context_end_*`
  column from PostgreSQL, the one place this store converts a time rather than
  binding it. They pass: the offset is applied and the text kept. New tests also
  cover `connect`, which refuses a private CA against the platform roots, and a
  stored digest of the wrong length. A further test cuts the store's connection
  and checks that every read and write then returns an engine error, never
  "not found" or an empty list. Tests with triggers make the server refuse an
  insert, or the `COMMIT` itself, partway through a write. Each write reports
  an engine error and leaves nothing behind: no version without its index row,
  and no record without its status. Installing on a read-only session is an
  engine error and creates nothing. Uncovered lines fell from 71 to 30. No
  library behaviour changed.
- **The archetype parser reads two more ADL 2 duration spellings** (`lib:A-148`).
  A duration pattern narrowed by a range, `PWD/|PT0S..P50W|`, and a one-sided
  temporal range, `|>=PT0S|`, were refused. Real gestation, pregnancy and
  fasting-time archetypes use both. `am::parse_definition` now reads them into
  `CPrimitive::Duration`'s `pattern` and `range`. 12 more files of the
  public archetype corpus parse (969 → 981), and none that parsed is now refused.
- **The archetype parser reads an unwrapped date, time or duration range**
  (`lib:A-149`), such as `attr matches {|PT0S..PT1H|}`. Its kind comes from its
  first bound, as an unwrapped single value's does. 7 more corpus files parse
  (981 → 988).
- **The archetype parser reads generic RM types** (`lib:A-150`), such as
  `DV_INTERVAL<DV_COUNT>[id5]`. The name is kept whole, as AOM2 keeps it.
  `validate_against_archetype` matches the class and reports the parameters as
  unchecked. 64 more corpus files parse (988 → 1,052). ADL 1.4's embedded ODIN
  block (`C_DV_QUANTITY < property = … >`) is now refused under its own name.

## 0.16.0 — 2026-12-16

All eight crates move to 0.16.0, published 2026-12-16. A minor release because
public signatures changed and input that used to be accepted is now refused.

**Breaking changes, in one place.** Each is described in full in its entry below.

- **Paths:** `…/defining_code` and `…/normal_status` yield `Node::CodePhrase` (`lib:A-136`);
  `…/time`, `…/origin`, `…/start_time` and `…/expiry_time` yield `Node::DateTime`
  (`lib:A-137`); `…/null_flavour` yields `Node::CodedText` (`lib:A-138`). Code that
  matched `Node::Scalar` there gets the structure; read one step further
  (`code_string`, `value`). The store's AQL executor still reads the shorter
  paths as before, except `null_flavour`, which it now refuses as a structure.
- **AQL text:** `AqlQuery`'s `Display` drops redundant parentheses (`lib:A-05`);
  code comparing rendered queries as text sees new output.
- **`CONTRIBUTION.versions`** holds `ObjectRef`s (`lib:A-103`); `Contribution::new`
  takes `Vec<ObjectRef>`, and a contribution serialized by 0.15.0 no longer reads.
- **`RevisionHistory::most_recent_version`** and `most_recent_version_time_committed`
  return `Option` (`lib:A-116`).
- **Violation names:** an empty party is `PARTY_IDENTIFIED.Basic_validity`
  (`lib:A-113`), and the integral check is named as openEHR names it (`lib:A-123`).
- **Documents now refused:** references that break their constructor's rules
  (`lib:A-118`), and the stricter `validate()` checks below; a document that read
  or validated under 0.15.0 may not.
- **`StoreError::Json`'s text** names the failure's kind and position, and its
  `source()` is gone (`db:D-54`).

**Dependency floors are true** (`spec/audit.md` **W-32**, `RV9`, `SJ3`). Every
published crate now declares `serde_json` 1.0.149 or later: up to 1.0.148, which
`"1"` admitted, a `Real` written `1e5` was stored as written rather than as
`1e+5`, so one release gave one number two canonical texts and two digests
depending on a downstream lock file. `openehr` also needs `zeroize` 1.5 (earlier
releases do not compile it) and `serde` 1.0.220; `openehr-postgresql` needs
`rustls` 0.23.22. A new CI job builds and tests each crate at those floors.

**A store error no longer echoes stored clinical content** (`db:D-54`,
`db:M3.38`). `StoreError::Json` displayed `serde_json`'s message, which quotes
the value it could not read — reading back a damaged row could put a record's
content into a log or an HTTP response. It now says only the kind of failure and
its position, and the `serde_json::Error` is no longer its `source()`.

**A text's mappings and hyperlink are navigable** (`lib:A-146`, `lib:Q12.7m`):
`…/value/mappings/target/code_string` reaches a local code's mapped equivalent,
and a coded text answers every `DV_TEXT` attribute (language, encoding,
formatting, hyperlink, mappings). A multimedia value's `compression_algorithm`,
`integrity_check_algorithm` and `thumbnail` resolve (`lib:A-147`).

**Participations and references are navigable** (`lib:A-144`, `lib:A-145`,
`lib:Q12.7l`): who took part, when, and in what role
(`context/participations/performer/name`, `…/time/lower/value`), an
entry's `workflow_id` and `guideline_id`, instruction details' `instruction_id`,
a party's `external_ref` and `identifiers`, an activity's `timing` and an
instruction's `wf_definition`.

**No accessor of a navigable class is silently unreachable** (`lib:A-143`,
`lib:Q12.7k`). `tests/navigation_reach.rs` fails when an RM class a path can
stand on has an accessor no path answers and no listing explains. It found, and
this makes navigable, `magnitude_status` on every quantified class, a quantity's
`units_system`, `units_display_name` and `accuracy`, a history's `period` and
`duration`, and an ISM transition's `reason`.

**Six value classes' own attributes are navigable** (`lib:A-142`,
`lib:Q12.7j`): a proportion's `type` and `precision`, a `DV_STATE`, a
`DV_PARSABLE`, a multimedia value's `media_type`, `alternate_text` and `size`, a
paragraph's `items`, and a text's `language`, `encoding` and `formatting`.

**An AQL query renders without redundant parentheses** (`lib:A-05`, now
classified). `AqlQuery`'s `Display` parenthesises only where the grammar needs
it: `EHR e CONTAINS COMPOSITION c CONTAINS OBSERVATION o` rather than
`… CONTAINS (COMPOSITION c CONTAINS OBSERVATION o)`, and `a AND b OR c` rather
than `((a AND b) OR c)`. The rendering still reparses to an equal query
(`Q12.15`); code that compared rendered text will see the change.

**Links and feeder audits are navigable** (`lib:A-141`, `lib:Q12.7i`).
`…/links/target/value` and `…/feeder_audit/originating_system_audit/system_id`
resolve, as do a `DV_IDENTIFIER`'s `issuer`, `assigner` and `type`.

**An interval event's `width`, `math_function` and `sample_count` are navigable**
(`lib:A-140`, `lib:Q12.7h`), so a query can tell a 24-hour mean from a point
reading. `width` is a `Node::Duration`, read as its text at the end of a path.

**Every `LOCATABLE`'s `uid` and `archetype_details` are navigable** (`lib:A-139`,
`lib:Q12.7g`). `c/uid/value`, `…/archetype_node_id` and
`c/archetype_details/template_id/value` resolve; they matched nothing before.
`HierObjectId`, `ObjectVersionId`, `UidBasedId` and `ArchetypeId` gain `value()`,
the whole identifier as written.

**An element's `null_flavour` is a coded text** (`lib:A-138`, `lib:Q12.7f`).
`…/null_flavour/defining_code/code_string` resolves, and `null_reason` is
navigable. A path ending at `…/null_flavour` yields `Node::CodedText` rather
than the code, and the store's AQL executor refuses it as a whole structure.

**A composition's context and composer are navigable** (`lib:A-137`,
`lib:Q12.7e`). `c/context/start_time/value`, `c/composer/name`, a composition's
`language` and `territory`, and an entry's `subject`, `provider`, `language` and
`encoding` resolve; they matched nothing before. A typed date-time (`time`,
`origin`, `expiry_time`, `start_time`) is now a `Node::DateTime` with `value`;
at the end of a path the store's executor and archetype validation still read it
as its text. Code that matched `Node::Scalar` at `…/time` now gets
`Node::DateTime`.

**`…/defining_code/code_string` resolves** (`lib:A-136`, `lib:Q12.7d`). A coded
text's `defining_code` and a value's `normal_status` are now `CODE_PHRASE` nodes
with `code_string`, `terminology_id/value` and `preferred_term`; they resolved to
the bare code before, so openEHR's own spelling matched nothing and a query
filtering on it returned no rows. A path ending at `defining_code` still reads
as the code in the store's AQL executor and in archetype validation. Code that
matched `Node::Scalar` at `…/defining_code` now gets `Node::CodePhrase`.
`TerminologyId::value` returns the whole identifier.

`FeederAuditDetails` gains `location`, `subject` and `provider` with their
builders, and `EntryAttrs` gains `workflow_id` and `with_workflow_id`: all four
were carried and unreachable. `validate()` checks a feeder audit's three
parties and its `other_details` (`lib:A-135`, `lib:L10.24`).

**Paths reach the instruction workflow** (`lib:A-133`, `lib:Q12.7c`):
`ACTION.ism_transition` and `instruction_details`, `INSTRUCTION.expiry_time`, the
`ACTIVITY` node, and `protocol` on every care entry. A query filtering
medication orders by state returned no rows before. **Behaviour change:** an
instruction's `activities` now yields each `ACTIVITY` — so
`activities[at0001]/description` resolves — where it yielded the activity's
`description` directly; a path that relied on the old shortcut must add
`/description`. `Node` gains `Activity`, `IsmTransition` and
`InstructionDetails` (it is `#[non_exhaustive]`).

`Evaluation`, `Instruction` and `Action` gain `care_entry` and `with_care_entry`,
and `Entry` gains `care_entry`; their `protocol` was carried and unreachable,
and `validate()` now checks it (`lib:A-134`, `lib:L10.23`).

`ItemTag` implements RM 1.1.0's `ITEM_TAG` (`lib:V8.20`, `lib:A-104`): a key, an
optional value, the tagged object, an optional path into it, and its owner,
with `Validate`. The other RM 1.1.0 classes this crate does not carry —
`CITATION`, `VIEW_SECTION` and the resource-use classes — are now declared in
scope §1 (`lib:S1.22`).

`validate()` on a version checks its attestations, and the durations a history
and an interval event hold are checked as `DV_DURATION`s (`lib:A-132`,
`lib:L10.22`). A new test fails the build when a public accessor returning a
checkable value is read by nothing in `validate()`.

`validate()` checks values held outside an element (`lib:A-131`,
`lib:L10.21`): an activity's `timing`, an instruction's `wf_definition` (now
readable through `Instruction::wf_definition` and settable through
`with_wf_definition`), an attestation's `attested_view`, a feeder audit's item
ids, and a multimedia value's own `uri` and `thumbnail`.

`validate()` reports an empty `LINK` meaning or type, an empty reference-range
meaning and an empty actor language (`lib:A-130`, `lib:L10.20`).

`validate()` reaches more of the instruction workflow (`lib:A-129`,
`lib:L10.19`): each `ACTIVITY`'s own `LOCATABLE` rules, an `ISM_TRANSITION`'s
`careflow_step` and `reason`, and `INSTRUCTION_DETAILS.wf_details`, which also
gains an accessor and a builder (`InstructionDetails::wf_details`,
`with_wf_details`); it was carried and unreachable.

`validate()` on a party now reaches its parts (`lib:A-128`, `lib:L10.18`):
identities, contacts and addresses, relationships and a role's capabilities,
each checked as a `LOCATABLE` with its item structure validated. A party whose
details, identity, address or credentials held an invalid element validated
before, and no longer does.

`Folder` implements `Validate` (`lib:A-127`, `lib:L10.17`): a folder, the
structure in its `details` and its subfolders are checked. It had no
implementation, so a folder read from a document could not be validated.

`validate()` reports an empty `system_id` in a feeder audit's details
(`lib:A-122`, `lib:L10.16`), and `DvProportion::new` now names the rule it
refuses a fractional kind under as `Fraction_validity`, the name
`validate()` and openEHR use; it said `Is_integral_validity` (`lib:A-123`). A
caller matching on that error's text will see the new name.

**`validate()` checks intervals** (`lib:A-121`, `lib:L10.15`). An interval read
from a document is now held to `Limits_consistent` — its lower bound at or
below its upper, the two comparable — and an unbounded end may not be marked
included, wherever an interval is held: a `DV_INTERVAL` value, a normal or
reference range, `PARTICIPATION.time`, a demographic `time_validity`. A
`DV_INTERVAL`'s bounds and a `DV_STATE`'s value are validated as values. All
of these passed `validate()` before.

**A reference read from a document meets its constructor's rules**
(`lib:A-118`, `lib:I2.21a`). `ObjectRef`, `PartyRef`, `LocatableRef` and
`AccessGroupRef` are now read through their constructors, so a document
holding a reference with a malformed namespace, an empty type, a `PARTY_REF`
type outside the demographic classes, an empty `LOCATABLE_REF.path`, or an
`ACCESS_GROUP_REF` of another type is refused when read. These were read and
passed `validate()` before; a document carrying one no longer reads. A
`GenericId` read on its own now needs a value and a scheme too, as one read
inside an `ObjectId` already did (`lib:A-119`).

**Breaking: `CONTRIBUTION.versions` holds references** (`lib:A-103`,
`lib:V8.16a`). The RM types it `List<OBJECT_REF>`; it was a list of bare
version ids, so a contribution in the canonical form every openEHR server
writes failed to read, and one written here was not that form.
`Contribution::new` now takes `Vec<ObjectRef>` and `versions()` returns
`&[ObjectRef]`; `Contribution::from_version_ids` takes the old argument and
makes a `local` reference of type `VERSION` for each id. A contribution
serialized by 0.15.0 or earlier no longer reads. `openehr-store` projects
each reference's id into `versions_json`, so the column's contents and the
membership rule (`db:H5.22`) are unchanged.

**Validation is stricter again.** `validate()` now applies the accuracy and
`DV_ORDERED` checks to a date-time held as a typed attribute — `EVENT.time`,
`HISTORY.origin`, an `EVENT_CONTEXT`'s start and end, an audit's
`time_committed`, `EHR.time_created`, a version container's `time_created`, an
`ACTION`'s `time` and an `INSTRUCTION`'s `expiry_time` (`lib:A-106`,
`lib:D3.21c`), both ends of `PARTICIPATION.time`, the times of a `FEEDER_AUDIT`'s
audits, and the `original_content` it kept, which no check reached before.
Documents that validated before may not now.

`validate()` also reports a `FEEDER_AUDIT.original_content` that is not a
`DV_PARSABLE` or `DV_MULTIMEDIA`, which only the builder refused (`lib:A-107`,
`lib:M5.10a`).

`validate()` now repeats ten rules that only data-value constructors enforced
(`lib:A-108`, `lib:L10.12`): a unitary proportion's denominator is 1 and a
percentage's is 100; a proportion's parts and a scale's value are finite; a
`DV_PARSABLE` has a value and a formalism; a `DV_IDENTIFIER` has an id; a
`DV_PARAGRAPH` has items; `formatting` and `code_string` are not empty. A
non-empty `DV_TEXT` value used to reach no check at all.

And seven that only the constructors of structures enforced (`lib:A-109`,
`lib:L10.13`): an `EHR`'s `directory` is the first of its folders when it has a
folder list; a party has a uid and identities; a contact has addresses; an
activity has an `action_archetype_id`; an action's `instruction_details` names
its activity; an identified party's name is not empty.

`Contribution`, `RevisionHistory` and `RevisionHistoryItem` now implement
`Validate` (`lib:A-110`, `lib:L10.14`); they had no check but their
constructors'. An empty `code_string` is reported in the `language` and
`territory` of a composition, the `language` and `encoding` of an entry or a
text, and the `charset`, `language` and `media_type` of an encapsulated value
(`lib:A-111`).

**A renamed violation.** A party with no name, identifier or reference is now
reported as `PARTY_IDENTIFIED.Basic_validity`, at the path of the attribute
holding it (`/composer`, `/committer`, `/subject`, `/provider`, `/performer`).
It was reported as `COMPOSITION.Composer_valid`, `AUDIT_DETAILS.Committer_valid`,
`ENTRY.Subject_valid`, `ENTRY.Provider_valid` or `PARTICIPATION.Performer_valid`,
names openEHR does not declare (`lib:A-113`). Code that matches on those names
needs updating.

`FeederAudit` gains `feeder_system_audit()` and `feeder_system_item_ids()`,
fields that were read and written but could not be asked for, and the builders
`with_feeder_system_audit` and `with_feeder_item_id`.

**Breaking: two accessors return `Option`.** `RevisionHistory::most_recent_version`
and `most_recent_version_time_committed` now return `Option<&…>`. Both
panicked on a history read from JSON with no items, and the second on a last
item with no audits; constructors refuse those and `validate()` reports them,
but a deserialized value has passed neither (`lib:A-116`, `lib:L10.1c`). For a
history you built with `RevisionHistory::new`, `.expect(…)` the result.

Reading an `ArchetypeHrid` from JSON now refuses a `release_version` that is
not one to three numbers. `major_version` panicked on one (`lib:A-116`). The
JSON form is unchanged, and a `Build` status still reads.

AQL reads the node-id shorthand (`lib:A-30`, `lib:Q12.9c`): `c[at0001]` is
`c[archetype_node_id = 'at0001']`, and `c[at0001, 'Systolic']` adds
`AND name/value = 'Systolic'`. Both used to be refused. They parse to the tree
of the long form, so a query renders in the long form, and a node id is never
reported by `archetype_ids()`. `openehr-store`'s executor still requires a
`COMPOSITION` predicated by an archetype id.

## 0.15.0 — 2026-12-10

All eight crates move to 0.15.0, published 2026-12-10. A minor release because input
that used to be accepted is now refused.

**Validation is stricter.** `validate()`, and so a commit, now reports an
accuracy that breaks the `DV_AMOUNT` rules in a document, such as 500%
(`lib:D3.21b`), and applies the reference-range checks to dates, times and
durations, which had none (`lib:A-105`). `DvCount` gains accuracy methods.

**Reading a document no longer drops attributes** (`lib:J9.17`, `lib:A-101`).
Up to and including 0.14.0, `magnitude_status` and `accuracy` of
`DV_PROPORTION` were not carried, so "> 5%" was written back as "5%"; nor was
`accuracy` of `DV_DATE`, `DV_TIME`, `DV_DATE_TIME` and `DV_DURATION`, nor
`FEEDER_AUDIT_DETAILS.other_details`. Data stored after such a read does not
hold them. Check any proportion you received and stored through these crates.

**An object naming a member twice is now refused** where the last one used to win
(`lib:J9.16`, `lib:A-100`): identifiers, access-control settings, and the
Archetype Model's maps. Data that read before may not read now. An access policy
of a foreign scheme holding an integer wider than 64 bits now loads.

Not published: `openehr-axa` refuses an AQL query parameter sent twice
(`db:PR12.26`).

## 0.14.0 — 2026-12-08

All eight crates move to 0.14.0, published 2026-12-08. A minor release because it is
**breaking** for anything that implements `openehr_store::Store`: a new required
method, `commit_ehr_status_with_contribution`, which writes an `EHR_STATUS`
version and its contribution as one change (`db:H5.25`). It has no default body,
because two separate calls can leave a contribution declaring a version that was
never written. `openehr-sqlite` and `openehr-postgresql` implement it, and
`conformance::run_status_amendment` checks it.

Not published: `openehr-axa` serves `PUT /ehr/{ehr_id}/ehr_status` (`db:S1.25`).

## 0.13.1 — 2026-12-07

Security advisory, published 2026-12-08:
[`GHSA-5chv-p6p5-mmvv`](https://github.com/openehr-rust/openehr-rust/security/advisories/GHSA-5chv-p6p5-mmvv).
RustSec declined an entry on 2026-12-08
([advisory-db#3728](https://github.com/rustsec/advisory-db/pull/3728)), so
`cargo audit` does not report it.

All eight crates move to 0.13.1, published 2026-12-07. **Upgrade for the two crashes in
`openehr::am::parse_definition`.** A patch release, so that `cargo update` brings
it to anyone on 0.13, though it does refuse one thing 0.13.0 accepted: archetype
objects nested more than 64 deep. No public signature changed.

- `serde_json` is 1.0.157 in every committed lockfile, for `RUSTSEC-2026-0649`
  and `RUSTSEC-2026-0650`. Both involve its `raw_value` feature, which
  `openehr-axa` has enabled through a dependency; whether a request could reach
  either was not tested.
- `openehr-store`'s AQL refusals no longer echo values from the query or its
  parameters (`lib:X11.7`, `db:D-50`). They name the construct, the column
  position, or a path up to its first predicate. The message text changed; the
  error variants did not.
- Identifiers named in an AQL refusal, from the parser's alias check too, are
  truncated to `ParseError::MAX_ECHO` characters (`lib:X11.7a`, `lib:A-97`).
- **`am::parse_definition` no longer crashes on hostile archetype text.** Deeply
  nested input overflowed the stack and aborted the process (`lib:A-98`), and a
  multi-byte character in a timezone panicked (`lib:A-99`). Objects nested more
  than 64 deep are now refused (`lib:K15.34`).

## 0.13.0 — 2026-12-05

All eight crates move to 0.13.0, published 2026-12-05. A minor bump: commits that 0.12.0 accepted are
now refused, `openehr_store::check_commit_rules` changed its signature, public
enums gained variants, and building `openehr-postgresql` needs a C compiler.

- `openehr-postgresql` offers the hybrid TLS key exchange `X25519MLKEM768`
  first, from the `aws-lc-rs` provider it names itself, and still reaches
  servers with classical groups only (`db:O10.22`, `db:D-35`). It replaces
  `ring`, so **building the crate now needs a C compiler**. The server must
  offer the group: PostgreSQL 18 needs `ssl_groups` set. Certificates are
  unchanged, and the negotiated group is not reported (`db:D-36`).
- **A deletion that carries content is now refused** (`db:H5.2`, `db:D-37`).
  0.12.0 accepted it and its AQL executor returned the content as current.
  Rows already written cannot be changed; queries and resource reads now ignore
  their content, and `db:D-37` gives the SQL that finds them.
- **A successor that would not become the head is now refused** (`db:H5.8`,
  `db:D-38`), with the new `CommitError::NotAfterLatest`. 0.12.0 accepted trunk
  versions in the order 1, 3, 2 and the history then failed verification.
  **Breaking:** `openehr_store::check_commit_rules` takes the identifier of the
  version being committed.
- **A version must name the contribution it is committed into** (`db:H5.22`,
  `db:D-39`): its `contribution` reference must be of type `CONTRIBUTION` and
  match, or the commit is refused (`409` over HTTP). **Check your callers:**
  0.12.0 ignored the reference, and its own sample versions and `openehr-axa`
  put an `EHR` reference there. `openehr_store::conformance` gains
  `CONTRIBUTION` and `in_contribution`, and `openehr` gains
  `Version::contribution`.
- **An `EHR` that could not be read back is now refused** (`db:H5.24`,
  `db:D-40`): a non-`local` or non-`HIER_OBJECT_ID` status or access
  reference, any composition, contribution or folder reference, or an extra
  attribute of `time_created`. 0.12.0 accepted these and dropped them, or
  stored a record it could not read. New:
  `openehr_store::require_storable_ehr`, which a third-party `Store` should
  call.
- **`version_at_time` answers by commit time, not commit order**
  (`lib:V8.6`, `lib:A-89`): `VersionedObject` returns the greatest instant at or
  before the one asked, as the stores did. Among equal instants, the library and
  the stores take the later tree position.
- A cryptography inventory, and a CI check that fails when it is behind the tree
  or `ring` is built outside `openehr-axa` (`W0.42`).
- Published with the 2-day minimum publish age waived, by the maintainer, for
  this release's own crates only: each depends on another published minutes
  before it. No third-party version in any packaged lockfile differed from the
  committed one (`spec/audit.md`, *Publish-age waivers*).

## 0.12.0 — 2026-12-03

All eight crates move to 0.12.0, published 2026-12-03. A minor bump because inputs that were accepted
are now refused (below) and public enums gained variants.

- Only `openehr` 0.11.0 was ever on crates.io; the other seven go from 0.10.0
  to 0.12.0, so their 0.11.0 notes below apply to this release too.
- Integration tests are one binary per crate (`tests/main.rs`); run one suite
  with `cargo test --test main <module>::`.
- The AQL depth limit bounds tree height and parenthesis nesting separately
  (`lib:Q12.15c`, `lib:A-88`): the rendering of an accepted query is accepted.
- Parser scans over path predicates, words, and `AND` conjunctions are written
  so that they end whatever their bodies do, and the mutation run over this
  release's changed lines catches every viable mutant.
- Published with the 2-day minimum publish age waived, by the maintainer, for
  this release's own crates only: each depends on another published minutes
  before it. No third-party version in any packaged lockfile differed from the
  committed one (`spec/audit.md`, *Publish-age waivers*).
- Toolchain pin 1.100.1; `sha2` 0.11.3; `openehr-axa` takes `axa` 0.24.2.
- `openehr-axa`'s `SIGTERM` startup test waits for the "listening" line; it
  raced the signal handler on a loaded machine.

- `DvMultimedia`'s base64 decoder now rejects trailing characters after `=`,
  excess or incomplete padding, dangling 6-bit symbols, and non-zero trailing
  pad bits (RFC 4648 §3.5) rather than silently truncating corrupted payloads.
  `DvMultimedia::verify_integrity` also returns
  `IntegrityCheck::UnsupportedAlgorithm` instead of guessing `SHA-256` when
  `integrity_check_algorithm` is absent.

- `openehr::aql::AqlQuery::from_str` now enforces a maximum AST nesting /
  chain depth (`128`) across parenthesised expressions, `NOT`, nested function
  calls, `CONTAINS`, and `AND`/`OR` chains, preventing stack-overflow DoS on
  untrusted AQL queries submitted to `POST /openehr/v1/query/aql`.

- `openehr-axa` token verification (`Principal::from_trusted`) now refuses
  empty or whitespace-only `sub` claims as `Denial::NoSubject` and treats an
  empty `name` claim as absent, preventing empty read-audit subjects and `500`
  errors when constructing `PARTY_IDENTIFIED` on `POST`/`PUT /ehr`.

- `openehr::security::audit_chain::Chain::verify` now returns
  `ChainStatus::MissingTag { at }` instead of `ChainStatus::Verified` when a
  chain mixes tagged and untagged entries (`lib:X11.13`). Previously, stripping
  tags from a suffix of a keyed chain and recomputing SHA-256 digests still
  verified as `ChainStatus::Verified`.

- `openehr_store::integrity::verify_versions` now reports
  `Integrity::MalformedTag { at, uid }` when only one of `chain_tag_key_id` or
  `chain_tag_mac` is populated (previously `.zip()` silently dropped half-tags
  to unkeyed) and `Integrity::MissingTag { at, uid }` for mixed keyed/unkeyed
  chains (`lib:X11.13`). Neither counts as intact.

- `openehr::security::access::AccessControlSettings` now refuses a non-string
  `scheme` and rejects unknown fields on `GroupSettings` (`deny_unknown_fields`),
  preventing untagged or foreign policies from silently degrading into an empty
  reference policy (`lib:X11.3`, `lib:X11.3a`).

- `DataValue::display_value` for `DV_PROPORTION` now preserves recorded `Real`
  precision on numerator and denominator (`lib:D3.18e`).

- `openehr::security::redact::Redactor` now strips `feeder_audit` on every
  masked `ELEMENT` and below any matched `RedactionRule::ArchetypeRoot`, and
  under `ArchetypeRoot` also masks `INSTRUCTION.narrative` and strips optional
  `INSTRUCTION.wf_definition` and `ACTIVITY.timing` while keeping redacted
  compositions valid (`lib:X11.20`–`X11.25`).

- `Store::commit_ehr_status` (`SqliteStore`, `PostgresqlStore`, and the owner
  conformance store) now enforces that the committed version's container matches
  `ehr.ehr_status()` (`openehr_store::require_ehr_status_container`, `db:H5.20`),
  preventing orphan `EHR_STATUS` containers. `check_schema_version` now queries
  `SELECT MAX(version) FROM openehr_schema_version` instead of unordered
  `LIMIT 1`.

- `openehr-store::execute_aql` now scopes candidate reads through
  `Store::latest_version_in(&ehr_id, &container, "COMPOSITION")` and checks the
  candidate budget (`db:P6.26`) via a zero-row count page before materialising
  index rows.

- `openehr-axa` read handlers now authorise and validate path/query inputs
  before acquiring the store mutex and release the store mutex before
  synchronous access-log disk flushes; `outcome_of` now delegates to
  `outcome_of_status` so `5xx` store failures log `"error"` consistently
  (`db:PR12.23`).

- `SqliteStore` and `PostgresqlStore` now run all pre-commit reads
  (`ehr_is_modifiable`, container head, contribution membership, and
  predecessor chain digest) inside the write transaction (`BEGIN IMMEDIATE`
  with a five-second busy timeout on SQLite; per-EHR `SELECT ... FOR UPDATE`
  inside `BEGIN` on PostgreSQL) (`db:H5.4`, `db:H5.17`). Previously, two
  concurrent writers with distinct tree positions naming the same predecessor
  could both commit and break the container's append-only hash chain, and a
  composition commit could race past an `EHR_STATUS` deactivation.

- `DataValue::display_value` now preserves non-exact `magnitude_status`
  qualifiers (`<`, `<=`, `>`, `>=`, `~`) on `DV_QUANTITY` and `DV_COUNT` and
  keeps `DV_QUANTITY`'s recorded decimal precision (`lib:D3.14b`, `lib:D3.18e`).
  Previously `< 0.01 ng/mL` rendered as `"0.01 ng/mL"` and `1.50 mg` as
  `"1.5 mg"`.

- `openehr-axa` startup now refuses empty, whitespace-only, and `:memory:`
  values for `OPENEHR_SQLITE_PATH` (`db:PR12.24`). Previously an empty setting
  passed `""` to SQLite, opening a temporary database deleted on process exit.

- `openehr-axa` `PUT /openehr/v1/ehr/{ehr_id}/composition/{uid}` now answers
  `204 No Content` with `ETag` and `Location` when committing a logical
  deletion (`db:H5.2`, `db:S1.23`), and `DELETE` now directs callers to `PUT`
  with `If-Match` instead of `POST`. Previously `PUT` committed the deletion
  and returned `410 Gone` without headers.

- `openehr-axa` `POST /openehr/v1/query/aql` and `openehr-store::execute_aql`
  no longer echo caller-supplied non-scalar or wrong-typed parameter values in
  error messages (`lib:X11.7a`, `db:M3.38`).

- `openehr-axa`'s rate limiter now exempts `/_health/*` probes (`db:O10.21`)
  and is configurable via `OPENEHR_RATE_LIMIT_BURST` (default `50`) and
  `OPENEHR_RATE_LIMIT_PER_SECOND` (default `25`), refusing zero or malformed
  values at startup (`db:PR12.24`).

- Malformed openEHR paths now report byte offsets in the original input
  (`lib:Q12.2`). Previously, leading whitespace shifted the reported
  location, and an invalid second predicate term pointed to the first.

- openEHR paths now accept an equals sign in a quoted shorthand name such as
  `/items['Lead=II']`. Rendering `/items["Patient's reading"]` now preserves
  the name when the path is parsed again (`lib:Q12.1`, `lib:Q12.8`).

- AQL static checking now reports unbound aliases inside function arguments
  and `MATCHES` set members (`lib:Q12.14`). Previously, a query such as
  `SELECT COUNT(o/value) FROM COMPOSITION c` passed the check.

- AQL now accepts paths such as `e/items['phase [A']/value` that contain
  brackets inside a quoted name. An unfinished path predicate in `ORDER BY`
  previously parsed and absorbed the sort direction when rendered. It now
  reports the byte offset of the opening bracket (`lib:Q12.9`).

- AQL rejects decimal literals that overflow to infinity and reports the first
  digit of the literal (`lib:Q12.9e`). Previously these values could enter a
  comparison and render as `inf.0`, which the parser reads as a name.

- AQL queries now accept `-9223372036854775808`, the smallest signed 64-bit
  integer (`lib:Q12.9b`). The parser previously rejected its digits before
  applying the minus sign.

- AQL HTTP parameters written as integers now require a signed 64-bit value
  (`db:P6.22`). The service used to round larger integers to floating point,
  so a query comparing `9223372036854775809` with `9223372036854775808.0`
  could return a matching record. An authorized request with an out-of-range
  integer now receives HTTP 400 naming the parameter. With read auditing
  enabled, the service records the refusal against the resolved EHR.

- AQL `ORDER BY` now orders mixed scalar values consistently (`db:P6.23`).
  Sorting `true`, `"pending"`, and `false` ascending previously returned
  `true` as the first row. The executor now sorts NULLs, booleans, numbers,
  then strings. In `WHERE`, a NaN supplied through the Rust API satisfies
  only inequality against a non-null operand.

- AQL now reports a missing `WHERE` parameter before reading the archetype
  index (`db:P6.24`). Previously an empty result or a short-circuited
  condition could hide the missing binding. The HTTP endpoint returns 400
  and names the parameter in both cases.

- Composition version reads, composition history, and EHR status revision
  history now require the stored committer to decode as an explicitly tagged
  party (`db:PR12.25`). An empty object in storage previously came back as
  `{}` in a composition version and as the patient in status history. Both
  now return HTTP 500 and record the failed read when access logging is enabled.

- SQLite history and archetype-search pages now return rows and a total from
  the same snapshot (`db:P6.25`). A commit on a second connection could
  previously make a page contain two rows while its total was one.

- `PartyProxy` now rejects JSON arrays (`lib:M5.12`, `lib:A-87`). An empty
  array in a stored committer used to appear in revision history as the
  patient. Reading that history now returns HTTP 500. Untagged JSON objects
  still follow the documented party inference rules.

- **`GET /ehr/{ehr_id}/versioned_ehr_status/revision_history`** (`db:S1.24`): ITS-REST's
  revision history for the status, with each version's commit audit and
  committer. It is where a status version's committer is readable, now that
  the status read answers with the resource. It is scoped, needs `read`, and
  is recorded. Run 4 against EHRbase 2.38.0: 10/10 on both.

- **BREAKING (`openehr-axa`): ITS-REST routes answer with the resource**
  (`db:S1.23`, `db:D-31`).
  - **Resource, not wrapper.** `GET …/ehr_status`, `…/ehr_status/{version_uid}`
    and `GET …/composition/{uid_based_id}` answer with the `EHR_STATUS` or
    `COMPOSITION` itself, and so do composition `POST`/`PUT`. Before, each
    came wrapped in a version view. `ETag` and `Location` name the version.
  - **Version ids.** The composition read accepts a version id as ITS-REST
    defines it.
  - **Own routes unchanged.** `_history`, `…/version/{version_uid}` and search
    keep the version view (chain digest, committer).
  - **Strictness kept.** A supplied `EHR_STATUS` without `archetype_details`
    stays refused (`db:D-32`, decided).
  - **Conformance.** `scripts/conformance.sh` now runs every case even when one
    fails. Run 3 against EHRbase 2.38.0: 9/9 on both.

- **BREAKING (`openehr-axa`): `POST /ehr` follows ITS-REST** (`db:S1.22`).
  - **New contract.** The server mints the `ehr_id`, takes an optional
    `EHR_STATUS` body (the default when there is none), and commits that
    status as version 1. It is committed by the verified caller, in a
    contribution created for it, with the service's `OPENEHR_SYSTEM_ID`
    (default `openehr-axa.local`). The answer is `201` with `Location` and
    `ETag`.
  - **New `PUT /ehr/{ehr_id}`** does the same with the caller's id, and
    answers `409` if it exists.
  - **Grants.** `POST` needs a `write` grant on `"*"`. `PUT` needs `write`
    on the record.
  - **Upgrading.** A caller-built `Ehr` body is no longer accepted: it is not
    an `EHR_STATUS`, so it is `400`.
  - **Conformance.** `scripts/conformance.sh` gained the creation cases. Run 2
    against EHRbase 2.38.0 found two divergences here, registered as `db:D-31`
    and `db:D-32`.

- **BREAKING (`openehr-axa`): access is what the token grants** (`db:PR12.18`,
  amended by the maintainer's decision).
  - **The claim.** A token must carry `openehr_grants`:
    `[{"ehr": "<id>" | "*", "actions": ["read", "write"]}]`.
  - **The check.** Every clinical route checks it before touching the store:
    `read` for reads and AQL, `write` for EHR creation, contributions and
    commits. Anything not covered is `403`, the same whether or not the record
    exists. A malformed claim is `401`, and denied reads are recorded as
    `denied`.
  - **Upgrading.** Tokens without the claim, which is every token issued
    before this change, can no longer read or write any record. Issuers must
    add grants.
  - **Verified in the deployment.** `tests/ingress.rs` (`#[ignore]`d, needs
    podman) checks the same rules through the Compose-built container and its
    published port, with the access log read back from the data volume.
    `compose.yaml` now sets `OPENEHR_ACCESS_LOG` to a path on that volume by
    default, so the documented deployment audits reads. The same test then
    stops and restarts the stack on its volume. The record, its status
    history, its chain checkpoint (`task checkpoint`, run in the container) and
    the access log all survive, and `task verify` passes. A negative control
    that wipes the volume on the stop fails it.
  - **API.** New `openehr_axa::authz` and `Principal::grants`. `/metadata` no
    longer lists authorization as absent. It lists the care-relationship policy
    as absent instead, since that stays the issuer's.

- **BREAKING: schema 6. Writes are attributable, and versions belong to the
  change set that declared them** (`db:D-22`, `db:D-25`, `db:D-26`,
  `db:PR12.25`, `db:H5.22`).
  - **Stored committer.** `audit_committer_json` holds the whole committer,
    identifiers included, on every version and contribution. Before, only a
    display name was stored, so two clinicians with one name were
    indistinguishable. `openehr-axa`'s version view returns `committer`.
  - **Declared versions.** A contribution now stores the versions it declares
    (`versions_json`), and a version row has a foreign key to its contribution.
  - **Membership check.** `commit_composition` and `commit_ehr_status` refuse a
    version that its named contribution does not declare, or whose
    contribution is absent or another record's, with the new
    `StoreError::NotInContribution` (`409` over HTTP).
  - **Contribution check.** `POST …/contribution` checks the contribution's own
    committer against the verified caller (`403`/`422`).
  - **Other API.** New `ContributionRow`, `check_membership`, and conformance
    fixtures `sample_contribution_of`, `sample_contribution_declaring`,
    `composition_version_uid`, `status_version_uid`, plus a new story
    `run_contribution_membership`.
  - **Migration.** A schema-5 database is refused (`db:O10.15`). Export,
    recreate and reload (`db:O10.14`). Its rows hold no committer identity to
    recover.
  - **Verified on real engines, 2026-11-27.** PostgreSQL 18 passes the live
    `Store` suite (28/28). `verify-schema.sh` passes on PostgreSQL, MySQL 8.4,
    MariaDB 11.4 and Oracle Free. SQL Server was not run: its amd64-only image
    stalls before it is ready under arm64 emulation, so CI's x86 `schema` job
    is the evidence for it. That run first found the script's own seed
    `INSERT`s missing the new `NOT NULL` columns, which would have turned CI's
    `schema` job red. They now name their columns.

- **`openehr-axa`'s health check no longer waits for the store** (`db:O10.21`,
  `db:D-34`). A handler waiting for the store lock blocked its runtime worker,
  so under 16 clients `GET /metadata` answered up to 1.9 s late. A contended
  lock is now waited for in `block_in_place`, and the worst lateness measured
  is 7 ms. Throughput on a large chart is unchanged; on a small chart under
  heavy contention it is about 30% lower. New `examples/contention.rs`, with
  the numbers in `BENCHMARKS.md`.
- **BREAKING: an EHR and its first status are created as one change**
  (`db:H5.23`, `db:D-33`). New required `Store::create_ehr_with_status`, with
  no default body: a `Store` outside this tree must implement it. SQLite uses
  one savepoint, and `commit_ehr_status` now opens a savepoint so that it
  nests. PostgreSQL uses one transaction. `openehr-axa`'s `POST`/`PUT /ehr`
  used to make three calls, and an engine failure after the first left a
  record with no status that a retry could only answer `409`. New shared
  story `conformance::run_atomic_creation`. Also, `SqliteStore::create_contribution`
  reports only a primary-key collision as `Conflict`; any other constraint,
  a trigger's included, is an engine error.
- **`openehr-axa` coverage is gated** (`W-23`). The CI `coverage` job and
  `bin/test-coverage` now measure `openehr-axa` too, at a floor of 72 lines
  and 32 functions: 95.05% of production lines, from 89%. New tests cover the
  query-parameter and result-cell conversions, the system id, every
  authentication denial's challenge, a configured issuer, refusals on
  malformed identifiers and `If-Match`, damaged stored rows (`500` or `410`,
  never a guess), and the binary's startup refusals, clean `SIGTERM`, `check`,
  and Axa's `db` commands, which refuse even in a development shell that has
  set `AXA_DESTROY_DATA`. They found two defects: `db:D-33` (an EHR whose
  status fails to commit is left behind, fixed below) and `lib:A-87` (an
  untyped party decodes as the record subject, open).
- **`openehr-axa` is on Axa 0.24** (from 0.23). `app::run` uses Axa's own
  command dispatch — `Cli::environment`, `cli::answer` for `check` and
  `health`, `Cli::config` (`Config::for_task` for a task, with
  `--binding`/`--port` applied), and `Tasks::run_or_list` — in place of the
  same logic written by hand. No behaviour change: `task` with no name still
  prints one tab-separated line per task. 0.24.0 was under the two-day minimum
  publish age and was taken with that check waived for `axa` alone.
- **AQL has a work budget** (`db:P6.26`). The executor counts its candidates
  before reading any content. Above the budget it refuses with
  `StoreError::AqlBudgetExceeded { candidates, budget }`, and `openehr-axa`
  answers `400`. It used to read, decode, filter and sort every candidate
  before applying `LIMIT`. New `execute_aql_with_budget`. `execute_aql` uses
  `aql::DEFAULT_CANDIDATE_BUDGET`, which is 10 000 index rows.
  `openehr-store`'s `cargo mutants` configuration no longer excludes `src/aql.rs`.
- **History and search pages are cut by the store** (`db:P6.25`). New
  `Store::versions_page_in` and `Store::find_compositions_by_archetype_page`
  return a `RowPage { rows, total }`. Their default bodies read everything and
  slice. `SqliteStore` and `PostgresqlStore` override both with `COUNT(*)` and
  `LIMIT`/`OFFSET`; PostgreSQL reads the two in one read-only `REPEATABLE READ`
  transaction, so the total describes the page's own snapshot.
  `openehr-axa`'s `_history` and archetype search used to load every match
  before applying `_count`/`_offset`, and now use them. One side effect: a bad
  `_count` is refused before the store is asked, so it is `400` even for a
  container the `EHR` does not own (it was `404`). New shared story
  `conformance::run_paging`.
- **A restore drill for PostgreSQL** (`db:O10.6`, `db:O10.19`).
  `openehr-postgresql/tests/restore_drill.rs`, run by `verify-store.sh`, takes a
  `pg_dump -Fc` while the store is connected, commits once more, drops the
  source, and restores into a new database opened read-only. The restored
  history is exactly the dumped prefix, its chain re-verifies, its checkpoint
  equals the witness, and writes are refused. Not covered: WAL point-in-time
  recovery.
- **A restore drill for SQLite** (`db:O10.6`, `db:O10.19`).
  `openehr-sqlite/tests/restore_drill.rs` takes a `VACUUM INTO` backup of a
  live store, restores it read-only, and checks it against a witness. The
  README now says how to back up (the engine's own mechanism) and how to check
  a restored copy.
- **A qualified result is no longer judged against its range as if exact**
  (`lib:A-86`, `lib:D3.14b`). `< 4 mg/L` against 3–5 mg/L was "normal".
  New `DvOrdered::range_position` returns `RangePosition::{Inside, Outside,
  Indeterminate(Indeterminate::{Qualified, Approximate, Incomparable})}`. It
  has a default, so an implementation outside the crate still compiles.
  **Behaviour changes:**
  - `is_abnormal` is now "not established inside": `Some(true)` for an
    indeterminate value, so `< 4` against 3–5 is `Some(true)`, and so is every
    `~` value that has a range.
  - The `Normal_range_and_status_consistency` check no longer reports a flag
    beside an undecided value, including an incomparable one.
- **A protection setting that cannot be read refuses startup** (`db:D-30`,
  `db:PR12.24`). `OPENEHR_ACCESS_LOG` treated every read error, invalid
  Unicode included, as "auditing off". The issuer, audience and implicit
  assertion went through `.ok()`. Now an empty `OPENEHR_ACCESS_LOG` refuses
  startup (unset it to turn auditing off), and the path is read as an OS path.
  An empty claim setting is unset, matching Compose's `${…:-}` defaults, which
  used to install an empty audience. A non-Unicode value refuses startup,
  naming the setting. **Behaviour change:** `OPENEHR_ACCESS_LOG=` no longer
  starts the service. New `openehr_axa::settings`, `AccessLog::from_lookup`,
  and `PasetoVerifier::from_lookup`.
- **An unreadable stored document is an error, not missing content**
  (`db:D-28`). The HTTP view decoded stored JSON with `.ok()`, so a
  content-bearing row that did not decode was served `200` with `data: null`,
  the shape of a deletion. It is now `500`, and it fails a whole history page.
  After a commit, the readback's `500` says the commit succeeded.
- **Access records state the outcome the caller actually got** (`db:D-29`,
  `db:PR12.23` amended). History and search were recorded `ok` before a bad
  `_count` refused them, and a status lookup under a missing `EHR` was not
  recorded at all. New outcome `error`. The status read's record target is now
  `ehr_status`.
- **A record's `EHR_STATUS` is read and enforced only if the record owns
  it** (`db:D-23`, `db:H5.20`). `GET /ehr/{id}/ehr_status` read the
  container the record's reference named, unscoped, so an `EHR` created
  naming another chart's status container was served that chart's status.
  Both the current and the as-of reads are now scoped. New
  `Store::version_at_time_in` is a default method, so it is not breaking.
  New `openehr_store::ehr_is_modifiable` and `ehr_status_container` replace
  the private copies in `openehr-sqlite` and `openehr-postgresql`.
  **Behaviour change:** content committed under an `EHR` whose status
  reference names a container it does not own is now refused with
  `StoreError::Conflict { kind: "ehr_status" }`. Before, it was judged by the
  other container's status. New shared story
  `conformance::run_ehr_status_binding`; PostgreSQL has not been run.
- **An update commits to the composition its path names** (`db:D-24`,
  `db:H5.21`). A `PUT` to one composition, with that composition's current
  version in `If-Match`, committed a new version of whichever composition the
  body named. Now `400` when the body's container is not the path's, or when
  its `preceding_version_uid` is not the `If-Match` version.
- **The inspection tasks no longer create the database they inspect**
  (`db:D-27`, `db:O10.20`). `task checkpoint` and `task verify` used the
  server's open-and-install path, so a mistyped `path:` became a new six-table
  database and `checkpoint` printed an empty witness with exit 0. New
  `SqliteStore::open_read_only` (no create, no install, refuses an unrecorded
  or foreign schema version) and `openehr_axa::app::open_store_read_only`.
  `checkpoint` now refuses a container the database does not hold.
- **`openehr-sqlite` coverage: 99.3% lines, 68/69 functions** (`W0.41a`
  floor 16/19 → 5/1). New `tests/uncovered_paths.rs`: a composition with an
  `EVENT_CONTEXT` is indexed and read back with both instants (no SQLite test
  had ever written a `context_start_*`/`context_end_*` column); an
  unopenable path, a read-only database at `install`, and a commit refused
  only at `COMMIT` (a deferred foreign key) are each an `Engine` error that
  writes nothing. The 34 identical `|e| engine(&e)` closures are one
  `.map_err(engine)` adapter, which removed 38 compiler-generated functions
  from the count — so part of the function-percentage gain is that
  denominator, not new tests — and `tag_mac` binds as `[u8; 32]` without a
  per-commit copy. The ratchet is also deterministic now: the database-level
  `NotLatest`/`DuplicateVersion` arms were reached only when
  `concurrency.rs`'s race happened to overlap, so the uncovered count
  flickered between 6 and 8. A temporary trigger now forces each one.

- **BREAKING: `Store` gains `versioned_object_owner` and three scoped lookups;
  a container now belongs to one `EHR`** (`db:D-19`, `db:H5.18`, `db:H5.19`).
  `openehr-axa` served any chart's composition under any `EHR` id in the path
  (including one that exists nowhere), and its `EHR_STATUS` version read returned
  a composition by version id. Separately, `commit_composition` and
  `commit_ehr_status` ignored their `ehr_id` argument for an existing container,
  so a commit addressed to the wrong `EHR` was appended to the right container.
  Now: `latest_version_in`, `all_versions_in` and `get_version_in` take the
  owning `EHR` and the expected `rm_type` and answer a mismatch with the same
  `NotFound` an absent container gets; both commits refuse a container owned by
  another `EHR` or of another `rm_type`, writing nothing. **Implementors of
  `Store` must add `versioned_object_owner`**; the scoped methods have default
  bodies. Callers reading through a request path should switch to the `_in`
  forms. PostgreSQL is implemented and compiled but its new live test has not
  been run.
- **AQL no longer returns an amended composition once per version** (`db:D-20`).
  `openehr_store::execute_aql` answered once per *index row*, and the index has
  a row per content-bearing version, so a composition amended twice came back
  three times and repeated rows displaced others from a `LIMIT` page. It now
  answers once per container, judged on its **current** content: an amendment
  that changes the composition's archetype stops matching the old one. Rows are
  de-duplicated by container, never by displayed value. Behaviour change for
  any caller that was (unknowingly) relying on the duplicates. The shared
  `run_aql` story also covers a withdrawn amended container and an amendment
  that changes archetype; it passes on SQLite and live PostgreSQL.
- **`POST /openehr/v1/query/aql` records the read** (`db:D-21`). It wrote no
  access record while serving clinical rows with read auditing on; it now
  records `query`, actor, resolved EHR and outcome before the rows are released,
  and answers 503 if the record cannot be written. New
  `openehr_store::aql_scoped_ehr`. `GET /metadata` no longer lists "AQL
  execution" under `not_implemented`.
- **`openehr/examples/01_build_composition` codes the blood-pressure
  position** as `DV_CODED_TEXT` (`local::at1001`), as `blood_pressure.v2`
  (revision 2.0.17) requires.

- **Licence option changed: `CC-BY-NC-SA-4.0` is now `CC-BY-SA-4.0`.** The SPDX
  expression in every crate's `Cargo.toml`, `LICENSE.md`, and
  `LICENSES/cc-by-sa-4.0/` carry the change; the NonCommercial restriction is
  gone from that option. Versions already published (0.10.0 and 0.11.0) keep the
  expression they were published with, which cannot be edited.
- **Wrong-length chain tag MAC is an error** (`spec/rust-checked-arithmetic`
  RCA-IN-2, RCA-IN-6). `VersionRow::project` turned a tag MAC that was not 32
  bytes into `None`, indistinguishable from an unkeyed chain. It now returns
  `StoreError::Engine`; only a missing tag yields no MAC. No signature change.
- **Schema probes no longer swallow errors** (`spec/rust-checked-arithmetic`
  RCA-IN-6). `SqliteStore::install` and `PostgresqlStore::install` treated any
  failure of the schema-version and legacy-data probes as "fresh database"
  (`.optional().unwrap_or(None)` / `.ok().flatten()`). Only a missing table
  (`SQLite` "no such table"; PostgreSQL SQLSTATE 42P01) is now "absent"; every
  other database error is returned as `StoreError::Engine`. An install against
  a database that fails these probes for another reason now errors instead of
  proceeding.
- **Input rejection** (`spec/rust-checked-arithmetic` RCA-IN-2..7). A supplied
  invalid input is an error, never a clamp or a default. `openehr-axa`:
  `_count` outside `1 ..= 100` (including `0`) is now 400 naming `_count`
  instead of being clamped to 100; an absent `_count` is still 20. A
  non-Unicode `OPENEHR_SQLITE_PATH` fails `open_store` instead of using
  `openehr.sqlite3`. A history row that does not serialize is a 500, not
  `null`. `openehr-store` AQL: an `OFFSET` or `LIMIT` that does not fit
  `usize` is `StoreError::AqlUnsupported` instead of `usize::MAX`.
  `openehr`: `ArchetypeHrid` refuses a release-version component that does not
  fit `u32` (it could panic in `major_version`); `to_canonical_string` returns
  an error rather than an empty string if the bytes were not UTF-8.
- **Checked arithmetic** (`spec/rust-checked-arithmetic`), banned patterns only.
  Breaking while 0.11.0 is unpublished: `VersionTreeId::next` is now
  `checked_next`, returning `None` at a full counter instead of panicking, and
  `Duration::approx_seconds` returns `Option<f64>` (`None` for a non-finite
  length; a seconds component written with a comma was read as zero and is now
  read). An `INTERVAL_EVENT` width or `HISTORY` period that is not a whole
  number of `i64` seconds is refused or unknown, not saturated. Integer against
  float comparison in the AQL executor is exact above 2^53. An absent
  `DV_MULTIMEDIA.size` is `None` when the data length does not fit `i64`. The
  required occurrences of a container attribute's children are summed with
  checked adds. Every workspace root turns on `overflow-checks` in
  `[profile.release]`, and each buildable crate has a `clippy.toml`.
- Raised honest production-only owner-workspace coverage in `openehr` from
  90.77% lines / 91.40% functions to **92.76% (9,630/10,382) / 94.16%
  (1,499/1,592)**. New tests cover exact parser refusals, identifier and serde
  boundaries, interval shapes, temporal values, stored archetype HRIDs,
  access-control dispatch, and audit-chain reconstruction. The pass also found
  and fixed `lib:A-84`: computed non-finite `Real` values could serialize as
  zero. `Real::from_f64` is now fallible, infallible `From<f64>` is removed,
  and serialization never substitutes a plausible number (`lib:D3.18g`).
- Established production-only owner-workspace coverage for `openehr-store`
  (`W0.41`, `W-23`): a test-only memory store runs every shared conformance
  story locally, and projection, dialect, historical-read, integrity, and AQL
  tests bring the crate to **100% executable-line and function coverage**.
  The checker coalesces generic instantiations and hash-pins five safe-Rust-
  unreachable, fail-closed arms over external `#[non_exhaustive]` enums. The
  repository-wide work remains open until the other nine buildable crates also
  reach 100% under a tree-derived CI gate.
- Fixed bounded AQL treating values from different scalar families as equal
  and admitting them through `>=`/`<=` (`db:P6.22`, `db:D-18`). Integer and
  real-number values remain one numeric family; string, numeric, and boolean
  families now compare unequal and cannot satisfy cross-family ordering.
- Fixed non-English openEHR rubrics being rejected against the bundled
  English-only terminology table (`lib:D3.7a`, `lib:A-81`). Validation now
  uses a coded text's declared language or its enclosing composition's;
  languages other than `ISO_639-1::en` are explicitly unchecked. Spanish,
  unknown-language, English-negative, SQLite-commit, and live PostgreSQL-commit
  cases are covered.
- `PostgresqlStore` now requires verified TLS (`db:O10.7`, `db:O10.18`,
  `db:D-15`). `connect` uses platform trust roots and the new
  `connect_with_ca` constructor replaces them with an explicit PEM CA. Both
  force encryption, verify the configured server name and certificate chain,
  and refuse plaintext fallback. Live PostgreSQL 18 tests cover trusted,
  wrong-name, unrelated-CA, and plaintext-only endpoints.
- Fixed Reference Model date-time comparison across UTC day boundaries
  (`lib:D3.18`, `lib:A-83`). Equal instants written on different local
  dates now compare equal. A local date-time compared with an offset-bearing
  date-time gives an indeterminate result even when their dates differ. The
  comparison now retains every authored fractional digit instead of rounding
  chronology to milliseconds.
- Fixed `Store::version_at_time` returning a version committed later within
  the query's UTC second (`db:H5.13`, `db:D-16`). SQLite and PostgreSQL retain
  the existing indexed whole-second bound and resolve exact fractions from the
  authoritative timestamp text. Existing databases require no migration.
- Fixed concurrent writers with distinct creating systems all taking the same
  trunk position (`db:H5.10`, `db:D-17`). Branch-position columns are now
  non-null and encode an absent branch as zero, closing the nullable hole in
  every dialect's generated unique index. `SCHEMA_VERSION` is now 5; pre-1.0
  deployments must export, recreate, and reload as specified by `db:O10.14`.
- The shared store suite now rebuilds each composition index row from canonical
  JSON read back from the database and compares the complete projection
  (`db:R4.10`).

## 0.11.0 - 2026-11-17

**The MSRV moves from 1.97 to 1.98** (N−2 of current stable 1.100), in every
manifest — a breaking change for a consumer building below the new floor, which
is why this is a minor bump (`RV6`). Lockfiles refreshed within the two-day
publish-age floor; no API changes.

`rusqlite` 0.40 to 0.43 in `openehr-sqlite`, which moves the bundled SQLite
(`libsqlite3-sys` 0.38.2 to 0.40.0) past RUSTSEC-2026-0459 / CVE-2026-119375
(uninitialised page-cache memory returned for a mismatched `-wal` file).

## 0.10.0 - 2026-10-16

Three breaking changes to the Archetype Model surface (`lib:A-63`, `lib:A-69`,
`lib:A-71`) and the bounded AQL executor, listed below; plus dependency
updates (`hmac` 0.13, `sha2` 0.11, `rusqlite` 0.40, lockfile refresh). The
`clippy::assert_is_empty` pedantic lint is allowed crate-wide.

**The MSRV moves from 1.96 to 1.97** (N−2 of current stable 1.99), in every
manifest — a breaking change for a consumer building below the new floor, which
is why this is a minor bump (`RV6`).

- `openehr-store` executes a bounded subset of AQL: `db:S1.6` — "the core
  MUST NOT execute AQL" — is amended to permit exactly one `EHR`, one
  archetype-predicated containment level, `WHERE`/`SELECT`/`ORDER BY` over
  scalar leaves, with every other construct refused by name before any
  store is queried (new requirements `P6.20`–`P6.24`). The new
  `openehr_store::aql` module (`execute`, re-exported as
  `execute_aql`, plus `Cell` and `QueryResult`) calls only
  `Store::find_compositions_by_archetype` and `Store::latest_version` —
  no dialect, no SQL, no driver — so it works against any engine with a
  `Store` today: `SQLite` and `PostgreSQL`, both passing the new shared
  conformance test, `conformance::run_aql`. `openehr-axa` gains
  `POST /openehr/v1/query/aql` (ITS-REST's own request/response shape —
  `q` and `query_parameters` in, `q`/`columns`/`rows` out), mapping the
  new `StoreError::AqlUnsupported` to `400` — a caller-fixable request,
  not a capability this service lacks outright. A real bug was found and
  fixed building this, not merely a gap: the archetype index keeps one
  row per version ever committed with content, never rewritten or removed
  by a later amendment or deletion, so reading a candidate's own indexed
  version directly could answer with content a composition no longer has;
  the executor reads each candidate's *current* version instead, and
  `conformance::run_aql` commits and then deletes a fourth composition to
  keep that regression covered. Not breaking — `StoreError` is
  `#[non_exhaustive]`, and every other item is new. See
  `spec/databases/06-search.md` (`P6.20`–`P6.24`) and
  `spec/databases/01-scope.md` (`S1.6`, amended).
- `am::cadl` names two refusals it already made correctly, but not
  helpfully: an ADL 1.5-form `use_archetype` with no id code (`` `CIMI` is
  not a valid id-, at-, or ac-code ``, blaming the archetype reference's
  first word for not being a code) now names the missing code instead,
  and ADL 1.4's `matches {*}` wildcard — no counterpart in the ADL 2
  grammar this parser implements — now names that construct instead of
  reporting the token as a malformed attribute name. Both were open since
  the first external corpus run's own third candidate. See `A-82`. Not a
  breaking change: message text only, verified against a full corpus
  re-run to change nothing else — the same files parse and the same
  files refuse.
- `openehr-postgresql` reaches conformance level **Verified**:
  `PostgresqlStore` implements `openehr_store::Store` (blocking, via the
  `postgres` crate, `NoTls`) and passes the shared conformance suite —
  `conformance::run`/`run_ehr_status`/`run_is_modifiable_gate` — against a
  real PostgreSQL 18 server, plus every `openehr-sqlite`-only test this
  crate had an equivalent for (concurrency, the tamper-evident chain, the
  checkpoint, schema-version refusal), reproducibly from
  `openehr-postgresql/scripts/verify-store.sh`, and now in CI on every push
  (the `schema` job's own `postgresql` matrix leg; green run
  [34710118312](https://github.com/openehr-rust/openehr-rust/actions/runs/34710118312)).
  Mutation-tested: 35 of 39 viable diff mutants caught; the remaining 4
  trace to a gap in `openehr_store::conformance`'s own shared fixtures (no
  keyed-chain test, no two-system-race test) rather than to this crate,
  recorded as `db:D-14` and left open. New public items:
  `openehr_postgresql::store` and its re-export, `PostgresqlStore`; two new
  dependencies, `postgres` (`with-time-0_3`) and `time`. Not breaking —
  purely additive. See `spec/databases/conformance-matrix.md`.
- `openehr-oracle` reaches conformance level **Schema**: its DDL has been
  executed against a real Oracle server (`gvenzl/oracle-free`, Oracle
  Database Free 26ai) — parses, is idempotent, round-trips canonical JSON
  byte-exact, and enforces append-only — both locally and in CI on every
  push (`M14.7`, met). No code change in this crate; the dialect held up on
  first real contact. See `spec/databases/conformance-matrix.md`.
- `openehr-mssql` reaches conformance level **Schema**: its DDL has been
  executed against a real SQL Server 2022 in CI on every push (`M14.6`,
  met). Unlike Oracle, this one is a genuine code fix, not only a
  verification-script fix: `append_only_sql`'s `CREATE OR ALTER TRIGGER`
  shared a batch with every statement before it, which SQL Server refuses
  outright (`Msg 111`, `'CREATE TRIGGER' must be the first statement in a
  query batch`). `MssqlDialect` now gives every statement its own batch
  (`terminator()` returns `"\nGO"`, the same technique `OracleDialect`
  already uses for its own batching rule). This changes the exact bytes
  `ddl_script(&MssqlDialect)` returns (`;` between statements, now `\nGO`);
  no Rust signature changes, but anyone snapshot-testing or diffing the
  emitted script against a prior version will see a difference, and the
  DDL is now genuinely installable where it was not before. See
  `spec/databases/audit.md` **D-12** and
  `spec/databases/conformance-matrix.md`.
- Documented, not fixed: `DV_CODED_TEXT.check_openehr_rubric` reports a
  violation, not *unchecked*, for a valid rubric written in any language
  but English, because the rubric table this crate carries has only one.
  See `A-81`/`D3.7a` in `openehr/spec/audit.md` — found running the JSON
  corpus against a Spanish-language `EHRbase` fixture. No code change;
  recorded so the gap is visible rather than silently passed over.
- `base::iso8601::Time`/`DateTime`/`Duration` now accept `,` alongside `.`
  as a fractional second's decimal sign, per `openEHR/adl-antlr`'s own
  `SECOND_DEC_SEP : '.' | ',' ;` (`base_lexer.g4`) — refused before, though
  21 of 57 real fixtures in `EHRbase`'s own reference test corpus write it
  this way. See `A-78`/`D3.10b` in `openehr/spec/audit.md`. Not a breaking
  change: an accepted-input widening, and the exact text — separator
  included — round-trips exactly either way, since `Display` never
  reconstructs from the parsed digits.
- `base::TemplateId` no longer refuses whitespace — a rule its own
  documentation already warned would "reject valid identifiers from
  conformant tools," and did: `EHRbase`'s corpus names a real template
  `Virologischer Befund`. Only an empty string is refused now. See `A-79`/
  `I2.16` (corrected in place, id unchanged). Not a breaking change.
- `am::cadl` now decides an unwrapped interval's kind by its first bound's
  token — `|0..100|` is a `C_INTEGER`, `|0.0..100.0|` a `C_REAL`, which is
  what `odin_values.g4` says — instead of refusing every one as undecidable
  (`A-67`'s stated reason, which was wrong). `C_ATTRIBUTE_TUPLE` rows with
  a range parse for the same reason. An unwrapped *temporal* interval and a
  bound mixing the kinds are still refused, by name. See `A-72` in
  `openehr/spec/audit.md`. Not a breaking change: inputs that were refused
  now parse; nothing that parsed changes shape.
- `am::cadl` parses `allow_archetype … closed`, refused since `A-62` only
  because `ArchetypeSlot` could not leave `occurrences` unstated, which
  `A-71` changed. See `A-73`. Not a breaking change.
- `am::cadl` reads the relop interval spelling — `|>=0.0|`, `|<10|`, `|5|`
  — as a half-open (or point) `Interval`, for both numeric kinds. It had
  been failing inside the range reader with a message naming the `=`, not
  the construct. The `+/-` spelling is refused by name. See `A-74`. Not a
  breaking change.
- `am::cadl` reads a temporal `*_CONSTRAINT_PATTERN` (`yyyy-mm-??`,
  `??:??:??`, `yyyy-mm-ddThh:mm:ss`, a bare `PnYnMnD` letter pattern) for
  `Date`/`Time`/`Date_time`/`Duration`, wrapped or unwrapped, and reads all
  four kinds unwrapped at all (previously five of the nine
  `c_inline_primitive_object` kinds only). See `A-75`. Not a breaking
  change: `CPrimitive::Date::pattern` and its siblings already existed and
  were already carried, not evaluated, by `am::validate`; this only fills
  them from real text instead of always leaving them `None`.
- `am::cadl`'s `primitive_kind` now matches a wrapped `rm_type_id` against
  a primitive kind name exactly, not case-insensitively — a genuine RM
  class spelled like one in capitals (`DATE`) was being read as the
  primitive and misparsed. See `A-76`. Not a breaking change: no
  archetype in the corpus this crate has run wraps a genuine primitive
  constraint in any casing at all.
- `am::cadl` reads a negative unwrapped `C_INTEGER`/`C_REAL` (`{-3}`,
  `DV_ORDINAL`'s own canonical `[value, symbol]` tuple item), refused
  before as "expected a primitive value, found `-`" because the sign
  tokenizes on its own and nothing dispatched on it. See `A-77`. Not a
  breaking change.
- **Breaking.** `am::CComplexObject::new`, `am::CPrimitiveObject::new`,
  `am::ArchetypeSlot::new`, and `am::CArchetypeRoot::new` take
  `Option<MultiplicityInterval>` for `occurrences`, and
  `CComplexObject::occurrences()` returns `Option<&MultiplicityInterval>`,
  because AOM2's `C_OBJECT.occurrences` is `0..1` and this crate could not
  represent an unstated one (only `CComplexObjectProxy` could, since
  0.9.0). `am::cadl` now carries an omitted `occurrences` as `None` instead
  of refusing the node, and `CObject::effective_occurrences(owner)` plus
  `MultiplicityInterval::from_zero_to` implement AOM2's own inference rule;
  `am::validate` checks the effective value. Wrap an existing argument in
  `Some(...)` to migrate. See `A-71` in `openehr/spec/audit.md` and the new
  `K15.32`; the first external corpus run found the old refusal to be two
  thirds of every refusal the parser made (`openehr/spec/corpus.md`).
  Serialised form: `occurrences` is now absent, not required, when
  unstated; JSON written before this change still reads.
- `am::CAttribute` gains `differential_path`/`with_differential_path()`/
  `differential_path()`, AOM2's `C_ATTRIBUTE.differential_path`, and
  `am::cadl` now parses `c_attribute`'s `ADL_PATH` form — `/data/events
  cardinality matches {2..8; ordered}`, the way a specialised archetype
  states what it redefines. Before, the lexer's fallback let `/` through as
  an attribute name and a valid archetype was refused as a `VOKU` duplicate
  named `""`; a name that is not an identifier is now refused by name. See
  `A-70` in `openehr/spec/audit.md`, found by the first external-corpus run
  (`openehr/spec/corpus.md`). Not a breaking change: an additive field,
  absent on the wire when unset, and `am::validate` reports a differential
  attribute *unchecked* rather than reading it under the wrong object —
  resolving one is flattening (`K15.11`).
- `openehr/tests/adl_corpus.rs`: an `#[ignore]`d discovery run over an
  external directory of `.adls`/`.adl` files (`OPENEHR_ADL_CORPUS`), giving
  every file's `definition` section a verdict; results are recorded, dated
  and with the corpus commit, in `openehr/spec/corpus.md`.
- `am::validate` now actually evaluates a `C_ATTRIBUTE_TUPLE` constraint
  against instance data, rather than reporting every one of them `Unchecked`
  unconditionally — closes `A-50`'s own residual. See `A-58` in
  `openehr/spec/audit.md`. Not a breaking change: no public type or function
  signature changes, only what `validate_against_archetype` reports for
  archetypes using the tuple form (AOM2's replacement for ADL 1.4's
  `C_DV_QUANTITY`/`C_DV_ORDINAL`).
- `am::ArchetypeSlot` gains `is_closed`/`closed()`/`is_closed()`/
  `any_allowed()`, AOM2's `ARCHETYPE_SLOT.is_closed` and its function, which
  had no counterpart at all before now. See `A-59` in
  `openehr/spec/audit.md`. Not a breaking change: an additive field
  defaulting to AOM2's own stated default, `#[serde(default)]` on the wire.
  Carried, not enforced — `am::validate` cannot check it yet, for the same
  reason it cannot check a slot's filler at all.
- `path::Node` gains `archetype_details()`, exposing `ARCHETYPED` at an
  archetype root — closes `A-59`'s own residual. `am::validate` now reports
  a real violation when a closed `ARCHETYPE_SLOT` was filled anyway, and no
  longer reports `Unchecked` for a slot correctly left open or filled by an
  unrestricted one. See `A-60` in `openehr/spec/audit.md`. Not a breaking
  change: an additive accessor, and `am::validate`'s report only becomes
  *more* precise for archetypes using `ARCHETYPE_SLOT`, never less.
- `am::TermDefinition` gains `other_items`/`with_other_item()`/
  `other_items()`, AOM2's `ARCHETYPE_TERM.other_items`, which had no
  counterpart at all before now. See `A-61` in `openehr/spec/audit.md`. Not
  a breaking change: an additive field defaulting to an empty map,
  `#[serde(default)]` on the wire. Carried, not interpreted — AOM2 names no
  fixed set of recognised keys to check against.
- `am::cadl` now parses `use_archetype` and `use_node` in full, and
  `allow_archetype` for its unrestricted form (no `matches` clause) —
  previously all three were refused outright. See `A-62` in
  `openehr/spec/audit.md`. Not a breaking change: `parse_definition` accepts
  strictly more input than before; `closed` and a restricted
  `allow_archetype ... matches {...}` remain refused by name, each for a
  distinct, real reason stated in `am::cadl`'s own module documentation.
- **Breaking.** `CPrimitive::String` loses its `pattern: Option<String>`
  field — it had no counterpart in AOM2's actual `C_STRING.constraint`,
  which is a single `List<String>` where a regex is simply a `/…/`- or
  `^…^`-delimited element of the same list, the same defect shape `0.9.0`
  already fixed once for `TerminologyCode::code_list`. See `A-63` in
  `openehr/spec/audit.md` for the finding and what stays carried, not
  evaluated. A `match` naming both fields exhaustively will not compile
  against this release; conformance behaviour for existing archetypes is
  unchanged once `pattern` is refolded into `list`.
- `am::cadl` now parses a primitive constraint's own assumed value —
  `'; ' <value>` for eight kinds, `[ac3; at5]` for `Terminology_code` — and
  attaches it via `CPrimitiveObject::with_assumed_value` (`A-48`). See
  `A-64` in `openehr/spec/audit.md`. Not a breaking change:
  `parse_definition` accepts strictly more input than before.
- `am::cadl` now parses ISO8601 date, time, date-time, and duration
  literals at all — previously none of the four temporal `CPrimitive`
  kinds could be parsed, discovered writing `A-64`'s own tests. See `A-65`
  in `openehr/spec/audit.md`. Not a breaking change: `parse_definition`
  accepts strictly more input than before.
- `am::cadl` now parses `ARCHETYPE_SLOT`'s `include`/`exclude` assertions,
  for the shape (`bound_path matches {/regex/}`) every real archetype this
  repository has found actually uses, and a `C_STRING` regex written via
  `c_attribute`'s own shorthand (`value matches {/regex/}`). See `A-66` in
  `openehr/spec/audit.md`. Not a breaking change: `parse_definition`
  accepts strictly more input than before. `am::validate` is unchanged —
  a restricted slot's filler is still reported `Unchecked`; carrying an
  assertion is not the same as evaluating one.
- `am::cadl` now parses `C_ATTRIBUTE_TUPLE` (`[units, magnitude] matches
  {...}`) — previously refused outright, though `am::CAttributeTuple` and
  `am::validate`'s own evaluation of it have existed since `A-50`/`A-58`.
  See `A-67` in `openehr/spec/audit.md` for what this does and does not
  cover (a tuple row using an interval still hits a separate, pre-existing
  ambiguity; a discrete-valued row parses cleanly). Not a breaking change:
  `parse_definition` accepts strictly more input than before.
- `am::CPrimitiveObject` gains `is_enumerated_type_constraint`/
  `with_is_enumerated_type_constraint()`/`is_enumerated_type_constraint()`,
  AOM2's own `C_PRIMITIVE_OBJECT.is_enumerated_type_constraint`, which had
  no counterpart at all before now. See `A-68` in
  `openehr/spec/audit.md`. Not a breaking change: an additive field
  defaulting to `None`, `#[serde(default)]` on the wire. Carried, not
  enforced — this crate has no Reference Model enumeration table to check
  it against.
- **Breaking.** `am::Archetype::archetype_id()` returns `&am::ArchetypeHrid`
  now, not `&base::ArchetypeId` — AOM2 states `ARCHETYPE.archetype_id:
  ARCHETYPE_HRID`, and `ArchetypeId::from_str` rejects a namespace prefix
  and a prerelease suffix `ARCHETYPE_HRID`'s own grammar allows, which a
  real archetype using either could previously not even be held by
  `Archetype::new`. `Archetype::new`'s own first parameter and
  `am::validate::ArchetypeViolation::archetype_id()` change the same way.
  See `A-69` in `openehr/spec/audit.md`. `parent_archetype_id`,
  `ArchetypeRepository::resolve`, and `CArchetypeRoot.archetype_ref` are
  unchanged — reference forms, not the archetype's own declared identity.
- **Breaking.** `openehr_store::Store` gains a new required method,
  `commit_ehr_status`, versioning `EHR_STATUS` the same way
  `commit_composition` already versions `COMPOSITION` — the schema's own
  `openehr_versioned_object.rm_type` column already named `EHR_STATUS` as
  admitted (`M3.21`'s own note), but nothing called it that way until now.
  `get_version`/`latest_version`/`all_versions`/`version_at_time` needed no
  change at all: nothing in their own implementation names `Composition`,
  so they already served a second versioned class once one existed to
  commit. The commit rules themselves — a duplicate, a mis-parented
  version, a stale predecessor — are shared rather than duplicated beside
  `commit_composition`'s own copy: a new public function,
  `openehr_store::check_commit_rules`, factored out of the existing,
  already-tested logic (behaviour-preserving; every existing test still
  passes unchanged) and now called by both. An external `Store`
  implementation with no `commit_ehr_status` will not compile against this
  release. This is the storage prerequisite thread #5/#6's `is_modifiable`
  sequencing item needs (`tasks.md`, re-scoped 2026-09-06); the commit rule
  itself and `openehr-axa`'s `GET`/`PUT …/ehr_status` endpoints are not
  part of this change.
- **Breaking.** `openehr-sqlite::SqliteStore::commit_composition` now
  refuses a content commit — a `COMPOSITION`, a `FOLDER` — when the `EHR`'s
  current `EHR_STATUS` has `is_modifiable = false`, returning the new
  `openehr_store::StoreError::NotModifiable` (`db:H5.17`). A caller whose
  workflow committed content against a deactivated record and relied on
  that succeeding will now see it refused; reactivating first (a new
  `EHR_STATUS` version with `is_modifiable = true`, via
  `commit_ehr_status`) admits the content again — even later in the same
  `CONTRIBUTION`, since the check re-reads `is_modifiable` fresh on every
  call rather than caching an answer across a request. `openehr-axa` maps
  the new variant to `409 Conflict`, alongside `Conflict` and `Commit`, for
  the same reason both are already there: the request is well-formed and
  conflicts with the record's current state, not malformed. This is
  thread #5/#6's `is_modifiable` sequencing item itself (`tasks.md`),
  built on the prerequisite above; `openehr-axa`'s `GET`/`PUT …/ehr_status`
  endpoints remain a separate, not-yet-done slice.

## 0.9.0 — 2026-09-02

**A minor bump, not a patch, over two breaking API changes.** Cargo treats
`0.8.x` as compatible with `0.8.0`, and both changes below break a build
that resolves against the local path today: `CObject::occurrences()`'s
return type changes for every caller, and `CPrimitive::TerminologyCode`
loses a field a `match` naming it exhaustively would no longer compile
against. Both are decided rather than deferred again — see `A-54`/`A-55` in
`openehr/spec/audit.md` for the residuals they close and why now rather than
earlier — and both are additive in spirit: neither removes anything AOM2
itself expresses, only the shape this crate used to say it in.

Everything else below is additive: the whole `openehr::am` archetype-model
surface this release adds — `C_ATTRIBUTE_TUPLE`/`C_PRIMITIVE_TUPLE`,
`constraint_status`, `RM_OVERLAY`, `C_COMPLEX_OBJECT_PROXY`, a bounded cADL
`definition` parser, `Inv_valid_assumed_value` checking — plus the four
temporal primitive kinds, `C_PRIMITIVE_OBJECT`'s `node_id`, and
`base::TerminologyCode`/`TerminologyTerm`, all landed in this release too
and are documented below in the order they were built.

**New: `openehr::am::parse_adl2_header` — read an ADL 2 archetype's
`archetype` and `specialize` lines.** Returns the archetype's own
identifier and its parent's identifier if it specialises one — checked
against the real ADL 2 grammar (`openEHR/adl-antlr`, `adl2.g4`). ADL 2
drops the `concept` section ADL 1.4 has, so unlike
`parse_adl14_header` this returns no concept code; confirmed by a test
that a source shaped like an ADL 1.4 header (with a trailing `concept
[at0000]`) is refused rather than silently accepted.

**Scope, stated rather than implied.** This is not `K15.5`: it does not
parse `language`, `description`, `definition`, `rules`, `terminology`, or
`annotations`, cannot build an `Archetype`, and refuses by name the
moment it reaches anything past the header, per `K15.6`/`K15.7`. See
`openehr::am::adl2`'s own module documentation, and `K15.5` in
[`openehr/spec/15-archetypes.md`](openehr/spec/15-archetypes.md).

**New: `openehr::am::parse_adl14_header` — read an ADL 1.4 archetype's
`archetype` and `concept` lines.** Returns the archetype's own identifier,
its parent's identifier if the archetype specialises one, and the local
concept term code — checked against the real ADL 1.4 grammar
(`openEHR/adl-antlr`) and tested against a real published archetype's actual
header bytes (`openEHR-EHR-OBSERVATION.blood_pressure.v1`), not an invented
fixture.

**Scope, stated rather than implied.** This is not `K15.8`: it does not
parse `language`, `description`, `definition`, `invariant`, or `ontology`,
cannot build an `Archetype` (which needs a `definition` and a
`terminology`, neither read here), and refuses by name — never silently —
the moment it reaches anything past `concept [<code>]`, per `K15.6`/`K15.7`'s
discipline. It is useful for identifying and cataloguing ADL 1.4 source, and
is explicitly not a step toward `K15.8`'s full conversion, which
`spec/audit.md` **A-40**'s residual already scopes at several weeks of work.
See `openehr::am::adl14`'s own module documentation, and `K15.8` in
[`openehr/spec/15-archetypes.md`](openehr/spec/15-archetypes.md).

**New: `openehr::am::validate` — validate a Reference Model instance against
an archetype (`K15.18`–`K15.23`).** Existence, cardinality, occurrences, RM
class and node identity, and primitive value constraints (`C_BOOLEAN`,
`C_STRING` list, `C_INTEGER`, `C_REAL`, `C_TERMINOLOGY_CODE` against the
archetype's own internal codes, and `C_DATE`/`C_TIME`/`C_DATE_TIME`/
`C_DURATION` ranges) are checked by walking the instance and the archetype's
`definition` in parallel. The verdict is a new type, `ArchetypeReport`, kept
separate from Reference-Model validation's own verdict (`K15.19`) rather than
folded into it.

**The four temporal primitive kinds were added after the rest**, once
`base::Interval<T>` could be bounded on `base::Date`/`Time`/`DateTime`/
`Duration` — none of the four implemented `SemanticOrd` before this, so
`Interval<Date>` was a compile error, not a missing check. Each is a list of
ranges rather than `C_INTEGER`/`C_REAL`'s discrete-list-plus-one-range shape,
matching AOM2's own `C_DATE` etc. (`List<Interval<Iso8601_date>>`); a
`pattern` (e.g. `"YYYY-??-??"`) is carried and never evaluated, the same
choice already made for `C_STRING`'s own pattern field. This closes a gap
that mattered in practice: `path.rs` already exposed
`DV_DATE`/`DV_TIME`/`DV_DATE_TIME`/`DV_DURATION` as their ISO 8601 text, so
the missing piece was purely the constraint side, and most realistic
archetypes constrain at least one date or time field.

**Scope, stated rather than implied.** This validates against an `Archetype`
already held in memory, not against a flattened operational template: this
crate still does not parse ADL (`K15.5`) or flatten a specialised archetype's
inherited constraints (`K15.11`–`K15.13`, `K15.14`–`K15.17`). A construct it
cannot check — a bare `ARCHETYPE_SLOT`, an unmodelled primitive constraint, a
`C_STRING` pattern (carried but not compiled or applied) — is reported
**unchecked**, and `ArchetypeReport::is_conformant` is `false` whenever
anything is unchecked, never a silent pass (`K15.20`). See
`openehr::am::validate`'s own module documentation, and `A-40` in
[`spec/audit.md`](spec/audit.md) for what in §15 is still open.

**New: `openehr::am::repository` — resolve a `C_ARCHETYPE_ROOT` filler through
a repository you supply (`K15.24`–`K15.27`).** `ArchetypeRepository` is one
method, `resolve`; `openehr` itself performs no network or filesystem I/O
(`K15.25`), so no implementation of the trait lives in this crate. New
`validate_with_repository` resolves a `C_ARCHETYPE_ROOT` filler through one and
validates the same subtree against the filler's own definition and
terminology, attributing any violation to the *filler's* archetype id, not
the outer one. Verifies the repository answered the identifier actually
requested, requires `RepositoryOptions::allow_unestablished_provenance` before
validating against a `Resolved` with no `Provenance` (recording every such use
in `ArchetypeReport::unverified_provenance` regardless, `K15.26`), and reports
a retrieval failure as unchecked, never as a pass (`K15.27`). A bare
`ARCHETYPE_SLOT` is unaffected: which archetype fills it lives on the
instance's `ARCHETYPED.archetype_id`, which `crate::path::Node` does not
expose, so nothing here can name what to resolve — a stated gap, not a silent
one.

**New: `CPrimitiveObject::with_node_id`/`node_id()`, and
`CPrimitiveObject::PRIMITIVE_NODE_ID`.** Every `C_OBJECT` has a `node_id`
(`org.openehr.am.aom2.c_object.adoc`: `1..1`), and `CObject::node_id`'s
dispatcher already read `CPrimitiveObject`'s field, but nothing could ever
set it — it stayed `None` unconditionally. `with_node_id` mirrors
`CArchetypeRoot`'s own pair, and accepts one value `NodeIdSyntax::of` alone
would reject: `PRIMITIVE_NODE_ID`, the literal string
`"Primitive_node_id"`, AOM2's own sentinel for a `C_PRIMITIVE_OBJECT`
written inline in ADL with no node id of its own. See `openehr/spec/audit.md`
**A-46**.

**New: `openehr::base::TerminologyCode`/`TerminologyTerm`.** BASE Foundation
Types, not `CODE_PHRASE`: `Terminology_code.terminology_id` is a bare
namespace string rather than a structured `TerminologyId`, and it carries an
optional `terminology_version` and `uri` besides. This is the declared type
of `AUTHORED_RESOURCE.original_language`, `RESOURCE_DESCRIPTION_ITEM.language`,
and `TRANSLATION_DETAILS.language` — none of which this crate models, and
`S1.1` does not commit it to the `resource` package they belong to. Added on
its own because it is independently well-formed, not because those three
classes are now in progress. See `openehr/spec/audit.md` **A-47**.

**New: `openehr::am::PrimitiveValue`, and `CPrimitiveObject::with_assumed_value`
/`assumed_value()`.** `C_PRIMITIVE_OBJECT.assumed_value: Any` had no field at
all. `PrimitiveValue` covers `Boolean`, `Integer`, `Real` (`base::Real`, not
`f64`), and one `Text` variant standing in for `C_STRING`, `C_DATE`,
`C_TIME`, `C_DATE_TIME`, `C_DURATION`, and `C_TERMINOLOGY_CODE` alike —
the same collapsing `crate::path::Scalar::Str` already makes for the
corresponding `DataValue`s. **`Inv_valid_assumed_value` — that the value
conforms to the node's own `constraint` — is not checked**, the same choice
already made for `C_STRING`'s `pattern`: a `Boolean` assumed value attached
to a `C_INTEGER` constraint is accepted exactly as given. See
`openehr/spec/audit.md` **A-48**.

**Fixed: `parse_adl14_header`/`parse_adl2_header` used the wrong
archetype-identifier grammar for the header's own line.** Both grammars name
it `ARCHETYPE_HRID`, not `ArchetypeId` — a richer token allowing an optional
`namespace::` prefix and a prerelease version suffix (`-rc.4`, `-alpha`,
`-beta`), which `ArchetypeId` accepts neither of. **New:
`openehr::am::ArchetypeHrid`/`VersionStatus`**, modelling `ARCHETYPE_HRID`
faithfully and checked against `openEHR/adl-antlr`'s real lexer grammar;
`Adl14Header.archetype_id` and `Adl2Header.archetype_id` now hold one. The
`specialize` line's identifier is unchanged (`Option<ArchetypeId>`) and
remains narrower than its own grammar (`ARCHETYPE_REF`, or for ADL 2 either
`ARCHETYPE_HRID` or `ARCHETYPE_REF`) allows — declared, not fixed, in this
pass; see `openehr/spec/audit.md` **A-49**.

**New: `openehr::am::CAttributeTuple`/`CPrimitiveTuple`, and
`CComplexObject::with_attribute_tuples`/`attribute_tuples()`.** AOM2's
mechanism for a co-varying constraint — `{units, magnitude}` on a
`DV_QUANTITY`, `{value, symbol}` on a `DV_ORDINAL` — "replaces all
domain-specific constraint types defined in ADL/AOM 1.4, including
`C_DV_QUANTITY` and `C_DV_ORDINAL`", and had no counterpart here at all:
`CComplexObject` had nowhere to put one, so it vanished silently on JSON
read. A structural invariant is checked at construction — every tuple row's
arity must match the number of co-varying attributes. `am::validate` reports
a node governed by one as `Unchecked`, naming the attributes it covers,
rather than evaluating it. See `openehr/spec/audit.md` **A-50**.

**New: `CPrimitive::TerminologyCode::constraint_status`, and
`openehr::am::ConstraintStatus`.** Fixes a false violation on conformant
data: AOM2 states that an `extensible`/`preferred`/`example` terminology
constraint is satisfied by *any* terminology code, and with no field to
carry that, `am::validate` checked every `C_TERMINOLOGY_CODE` as though it
were `required` — a real archetype using the specification's own
recommended `extensible` pattern would have every conformant instance whose
code is not already in the value set reported as a violation. See
`openehr/spec/audit.md` **A-51**.

**New: `openehr::am::RmOverlay`/`RmAttributeVisibility`/`VisibilityType`, and
`Archetype::with_rm_overlay`/`rm_overlay()`.** `ARCHETYPE.rm_overlay` had no
counterpart at all — visibility and aliasing statements for RM attributes
outside the constrained structure vanished silently on JSON read.
`Inv_alias_validity` is checked at construction. Authoring-tool metadata
only; `am::validate` does not read it. See `openehr/spec/audit.md` **A-52**.

**New: `openehr::am::CComplexObjectProxy`, and `CObject::Proxy`.**
`C_COMPLEX_OBJECT_PROXY` — a node that references another node's constraint
by path instead of repeating it — had no counterpart under any name.
`am::validate` reports a node governed by one as `Unchecked`, naming
`target_path`, rather than resolving it. See `openehr/spec/audit.md`
**A-53**.

**BREAKING: `CObject::occurrences()` now returns
`Option<&MultiplicityInterval>`, not `&MultiplicityInterval`.** Closes
`A-53`'s own residual: only this widening lets `CComplexObjectProxy`
represent AOM2's `use_target_occurrences()` — `None` meaning "defer to the
target node's own occurrences", which this crate does not resolve. The four
other `C_OBJECT` variants are unaffected in every other respect and always
return `Some`; `CAttribute::single`/`container`'s own construction-time
checks treat a deferred child per AOM2's own stated default (assume a lower
bound of `0`; the upper-bound checks do not apply to it, since its effective
upper bound depends on a target this crate does not resolve). See
`openehr/spec/audit.md` **A-54**, and see there too for why this is an
ordinary source change rather than a version bump: this repository's own
history already treats a breaking `0.x` API change as a normal commit,
version-bumped only at the next actual `cargo publish`
(`agents/publishing.md`).

**BREAKING: `CPrimitive::TerminologyCode` no longer has a `code_list`
field.** Closes `A-51`'s own residual: `code_list` had no counterpart in
AOM2's actual single-valued `constraint: String` attribute. `constraint:
Option<String>` now carries either an `at`-code (an exact required value) or
an `ac`-code (a value set), distinguished by AOM2's own `"ac"` leader
convention rather than by which field a caller populated; multiple
alternative codes are now expressed as sibling `C_OBJECT`s, the same
alternative-matching shape every other node kind already uses. See
`openehr/spec/audit.md` **A-55**.

**New: `openehr::am::parse_definition` — a bounded cADL parser for
`definition`'s own grammar rule.** Reads `c_complex_object`
(`openEHR/adl-antlr`, `cadl2.g4`) — the constraint tree itself — for a real
subset of node kinds (`C_COMPLEX_OBJECT`, `C_PRIMITIVE_OBJECT`, both the
wrapped and unwrapped primitive forms) and primitive constraint kinds
(`Boolean`/`String`/`Integer`/`Real`/`Terminology_code` wrapped or
unwrapped; the four temporal kinds wrapped only), refusing everything else
by name: `C_ATTRIBUTE_TUPLE`, `ARCHETYPE_SLOT`, `C_ARCHETYPE_ROOT`,
`C_COMPLEX_OBJECT_PROXY`, `SIBLING_ORDER`, `default_value`, string/date
patterns, a terminology assumed-value, more than one disjoint range on one
node, and the relop/`+/-` interval forms. Tested against a real archetype's
own bytes (`openEHR/adl-archetypes`,
`openEHR-EHR-CLUSTER.device.v1.0.0.adls`), confirming the honest outcome
`K15.6`/`K15.7` require on real text this parser cannot fully consume: a
named refusal, never a silent partial tree. **Not `K15.5`** — see
`openehr/spec/15-archetypes.md`'s own `K15.5` entry and
`am::cadl`'s module documentation for the exact boundary and why it is
drawn where it is; this does not build an `Archetype`, and does not
compose with `am::adl2::parse_header` into more of `K15.5` than either
addition is alone.

**Fixed: `Inv_valid_assumed_value` — a `C_PRIMITIVE_OBJECT`'s
`assumed_value` conforming to its own `constraint` — was never checked.**
Closes `A-48`'s own residual. A kind-mismatched assumed value (`Boolean` on
a `C_INTEGER` constraint) or an out-of-range one was accepted silently all
the way through to a caller who never suspected either. Checked in
`Archetype::check`, not at `CPrimitiveObject::with_assumed_value` — which
stays exactly as permissive as documented, since it builds one node in
isolation, before the terminology a `Terminology_code` `ac`-code needs is in
scope. `C_UNSUPPORTED` is excluded from the check rather than guessed at,
the same reasoning `VASID`/`VACSD` already state for what this crate cannot
establish at all. See `openehr/spec/audit.md` **A-56**.

**Fixed: ADL 2 and ADL 1.4 header parsing (`am::adl2::parse_header`,
`am::adl14::parse_header`) silently failed on a `meta_data` clause in any
release-profile build.** `adl_lexer::Lexer::skip_parenthesised` put a
side-effecting token read inside `debug_assert!`, whose argument is not
evaluated at all when `debug-assertions` is off — the default for
`cargo build --release` and for any downstream consumer's own release
build. A well-formed `(adl_version=2.4.0; ...)` block was refused as
`"unterminated (...) metadata"`. Invisible to `cargo test`, which always
builds in the `dev` profile; caught by `cargo bench --benches -- --test`
while preparing this release, and reproduced before being touched. See
`openehr/spec/audit.md` **A-57**.

## 0.8.0 — 2026-08-29

**BREAKING: the MSRV floor moved from N−3 to N−2 — 1.95 to 1.96.** `RV1`
([`spec/rust-msrv-n-minus-2/index.md`](spec/rust-msrv-n-minus-2/index.md)) now
tracks stable two minor releases back instead of three; `RV6` requires this to
be stated here and to not go out as a patch, because raising the floor breaks
a consumer building below it — Cargo refuses the build with a clear message
rather than miscompiling, but "your dependency silently stopped supporting
your toolchain" is a thing a user is entitled to read before it happens.

`rust-version = "1.96"` in all eighteen manifests, the `msrv` CI job's
derivation changed from `N − 3` to `N − 2`, and every prose statement of the
floor updated to match — `python3 scripts/check-docs.py` and the `msrv` job's
own manifest/prose check both pass against the new number. Nothing else about
the public API changed.

## 0.7.4 — 2026-08-27

**The notice becomes the Foundation's own prescribed attribution.** openEHR
granted this project permission to use their trademarks (owner-reported,
2026-08-27; `TRADEMARKS.md` §Permission is the record), and at the owner's
direction every notice site — the crate descriptions and rustdoc that ship
to crates.io and docs.rs, the crate READMEs, and every root and help
document — now carries the attribution openehr.org/logos/ prescribes,
verbatim: "openEHR® is the registered trademark of the openEHR Foundation
and is used with the permission of openEHR International. Use of the
trademark does not constitute endorsement of this product by openEHR
International or openEHR Foundation." The descriptions keep the three-part
shape; `scripts/check-trademarks.py`'s enforced constant moved with the
wording and was plant-tested against a broken rustdoc section and a broken
description. `TRADEMARKS.md` is new at the root: the mark-by-mark table
with the verified registrations, what is and is not claimed, and the dated
permission record.

The 0.7.1–0.7.3 crates on crates.io carry the previous wording, which a
published version keeps forever; this release exists so the pages people
read state the permission in the mark owner's own words. No code changed.

## 0.7.3 — 2026-08-26

**Every crate `description` gets the owner-specified three-part shape, and
the checker enforces it.** The shape is `<short description>. <notice> This
project is an independent work.` — 0.7.2's descriptions carry the notice but
not the closing independent-work sentence, and `openehr-mysql`'s runs "DDL"
straight into "openEHR®" with no full stop. Both are immutable in 0.7.2;
this release is the remedy. `openehr-axa` carries the same shape by the
lockstep convention even though it is never published.

**`scripts/check-trademarks.py` now verifies the descriptions**: every
publishable manifest's `description` must end with the notice verbatim
followed by the independent-work sentence, with a full stop between the
short description and the notice. Both failure modes were plant-tested
against a deliberately broken manifest and reported on exactly that
manifest.

No code changed.

## 0.7.2 — 2026-08-26

**The trademark notice reaches the crate `description` and gets prominent in
the crate READMEs.** Every publishable crate's `Cargo.toml` `description` —
what crates.io shows in search results and at the top of the crate page — now
carries the notice verbatim, the crate READMEs open with it as a blockquote,
and the short descriptions write the mark as `openEHR®`.

Released ahead of the process in `agents/publishing.md`: the description
shape was not yet final (see 0.7.3), and the inter-crate pins, staged state,
and this changelog moved afterwards. No code changed.

## 0.7.1 — 2026-08-26

**Trademark notice reworded to the owner-specified text.** Every page that
carries the notice now reads "openEHR® is the registered trademark of the
openEHR Foundation. Use of the trademark does not constitute endorsement of
this product by openEHR International or openEHR Foundation.", and
`scripts/check-trademarks.py` enforces that wording. The 0.7.0 crates on
crates.io carry the previous wording, which a published version keeps forever;
this release exists so the crate pages and rustdoc show the owner-specified
text. No code changed — the release is the notice, plus the install snippets
in the eight crate READMEs moving off a stale `"0.2"` to `"0.7"`, since those
READMEs are what crates.io renders.

## 0.7.0 — 2026-08-26

**`#![forbid(unsafe_code)]` at every crate root and every fuzz target** — 32
files, added 2026-08-26. The ten buildable crates already forbade it through
`[lints.rust]` in their manifests; the attribute states the same guarantee in
the source, where removing it is a visible edit to the file it protects rather
than a line in a manifest.

**The eight fuzz crates were not covered before this.** They carried no
`[lints]` table, so `unsafe_code` was not forbidden in any of the 21 fuzz
targets, while this repository's documentation said the tree forbids it. No
`unsafe` was present — `grep -rn '\bunsafe\b' --include='*.rs'` finds one hit,
in a comment explaining why a test cannot drive `App::before_run` — so the claim
was true of the code and false of the configuration.

Both halves are now in place in all eighteen crates: `unsafe_code = "forbid"` in
every manifest, covering files not yet written, and the attribute in every
existing root and target, surviving a manifest edit. Verified with
`cargo fuzz build` across all eight fuzz crates and `cargo test` plus
`RUSTFLAGS="-D warnings" cargo clippy --all-targets` across the ten buildable
ones.

**Scope change, specification only — no code changed.** The Archetype Model is
now in scope. `S1.4` — *the crate MUST NOT implement the Archetype Model* — was
withdrawn on 2026-08-26 under the new `C0.19`, and `S1.21` plus
[`openehr/spec/15-archetypes.md`](openehr/spec/15-archetypes.md) require AOM2,
ADL 2 parsing, ADL 1.4 ingestion, specialisation and flattening, template
expansion, operational templates, validation of Reference Model data against an
operational template, and a repository abstraction for retrieval.

**Added: `openehr::am`, the AOM2 object model** (`K15.1`–`K15.4`). `Archetype`,
`CComplexObject`, `CAttribute`, `CObject`, `CPrimitive`, `ArchetypeSlot`,
`CArchetypeRoot`, `MultiplicityInterval`, `Cardinality`,
`ArchetypeTerminology`, and `TermDefinition`, with construction-time checking of
the AOM2 validity conditions that one artefact decides on its own — `VARDT`,
`VATDF`, `VACDF`, `VATCD`, `VOKU` — and `Archetype::check` to re-run them on
anything that arrived as JSON, because `Deserialize` writes fields straight in
(`L10.1a`). `am::AM_RELEASE` names the targeted release, 2.3.0.

A primitive constraint this crate cannot model becomes
`CPrimitive::Unsupported` and survives a round trip rather than being dropped:
a dropped constraint silently widens an archetype, which is the failure the
withdrawn `S1.4` predicted.

**Twenty-eight of the thirty-two requirements remain unimplemented**, and the
practically important one is among them: **this crate still cannot tell you
whether a `COMPOSITION` conforms to its archetype.** No ADL parser, no
flattening, no template expansion, no operational template, no retrieval. The
conformance matrix marks each `spec` and `A-40` tracks them. `validate()` is
unchanged and remains Reference-Model-level.

`L10.2` is amended: validation now has two levels, and a verdict must say which
one produced it. `S1.5` is unchanged — AQL is still parsed and not executed
(`K15.29`).

## 0.6.0 — 2026-08-22

**A representation change, and the reason it is not 0.5.1.** The source API is
additive — `magnitude()` still returns `f64`, `Real` and the `_real` accessors
are new — but **serialization changes**: a document carrying `1.50` now
round-trips as `1.50` rather than `1.5`, and its canonical digest differs from
what 0.5.0 produces for the same input. Cargo treats `0.5.x` as compatible, so a
patch would reach dependents on `cargo update` and silently change their
digests.

**Stored data is unaffected.** `db:M3.43` keeps canonical JSON byte-preserving
and `verify_versions` hashes the bytes that were stored, so records written by
0.5.0 keep their bytes and still verify. What changes is the bytes produced for
new commits from input that carried digits an `f64` discards.


- **BREAKING (representation, not signature): the Reference Model's real
  numbers preserve the digits they were written with** (`lib:D3.18d`–`D3.18f`).
  `1.50 mg` and `1.5 mg` are now different records and hash differently.

  `DV_QUANTITY.magnitude` and `.accuracy`, `DV_SCALE.value`,
  `DV_PROPORTION.numerator` and `.denominator`, and `DV_COUNT.accuracy` are
  `openehr::base::Real` instead of `f64`. `serde_json`'s `arbitrary_precision`
  feature is enabled, which is what makes the literal text reachable.

  **The `f64` accessors are unchanged.** `magnitude()` still returns `f64`;
  `magnitude_real()` is new and returns the text. Same for `value`, `accuracy`,
  `numerator`, `denominator`. Code that reads magnitudes compiles untouched.

  What does change for a caller: a struct-literal construction of these types
  (there is none in the public API — all go through constructors), and any code
  matching on the field types. Serialized output changes only where the input
  carried digits an `f64` discards, which is the point.

  Every digit survives, including trailing zeros and significant digits beyond
  what an `f64` can hold. One measured exception: exponent notation normalises,
  `1e5` and `1E5` both to `1e+5`, with no digit lost and the value unchanged.

  `db:D-08` is this same loss one layer out — MySQL rewrote a stored `1.10` as
  `1.1`, changing bytes a content digest covered, and `db:M3.43` moved canonical
  JSON onto a byte-preserving column for it. The crate had been discarding the
  digits before storage ever saw them, and `security::canonical`'s own test
  recorded that as the limit of the guarantee. It no longer is.

- **`serde_json`'s `float_roundtrip` feature is enabled**, closing `lib:A-38`.
  A `DV_QUANTITY` magnitude no longer drifts across repeated canonical round
  trips: `serde_json`'s parser was one ULP off `core::str::parse` for some
  inputs, so it was not the inverse of its own serializer.

  Recorded here because the effect is visible to a dependent: a value read back
  is now bit-identical to the value written, where before it could move. The
  digest over the *stored* bytes was never affected (`db:M3.43`).

  `arbitrary_precision` is deliberately **not** enabled — it is incompatible
  with this crate's `#[serde(tag)]` and `#[serde(flatten)]` layout, and its
  benefit applies to `serde_json::Number` rather than to the `f64` fields the
  Reference Model uses. See `spec/serde-json-float-roundtrip-arbitrary-precision/`.


- **`conformance::check_projection` and `check_verify_versions` now return what
  they checked** — `bool` for whether the composition projected, `usize` for how
  many versions had their tamper detection provoked (`db:D-10`). Not breaking:
  a caller ignoring the result still compiles.

  They return anything because otherwise they could not fail. Both were
  replaceable with `()` and nothing in the repository noticed — they are called
  only from `openehr-store-fuzz`, `cargo test` does not run fuzz targets, and a
  property that asserts nothing never crashes. `check_verify_versions` also now
  **provokes** what it is about: for a history that verifies, editing each
  version's content must make the chain report `ContentAltered`.

- **No behaviour change in `openehr`**, but two matches in `DataValue` gained
  the tests that make them non-deletable (`lib:A-39`), and
  `INTERVAL<T>::contains` treating "not comparable" as *not contained* is now
  stated as a requirement rather than left implicit (`lib:D3.14a`).

## 0.5.0 — 2026-08-21

**A feature and a behaviour change, neither an API break.** 0.5.0 rather than
0.4.1 because cargo treats `0.4.x` as compatible: a dependent on `openehr =
"0.4"` picks up a patch on `cargo update`, and the rendering change below is
visible to anyone asserting on the text of a rendered query.


- **AQL accepts negative numeric literals** (`lib:Q12.9b`, closing `lib:A-27`).
  `WHERE o/value/magnitude > -2.5` — a base excess, a temperature difference, a
  scale scored below zero — parses. So does `MATCHES {-1, 0, 1}`.

  The sign is resolved by the parser at operand position, never by the number
  scanner, so an archetype id is unaffected:
  `openEHR-EHR-COMPOSITION.encounter.v1` begins with a letter and is scanned as
  a word that absorbs its own hyphens. `> -openEHR-EHR-…` is an error, not a
  guess. `LIMIT`/`OFFSET` refuse a sign deliberately and say why (`Q12.9d`).

- **A real numeric literal renders with a decimal point** (`lib:Q12.9e`).
  `Number(0.0)` rendered as `0` and reparsed as `Integer(0)` — a literal
  changing type across a round trip. Pre-existing; found by fuzzing the widened
  grammar above.

## 0.4.0 — 2026-08-21

**Breaking.** Two of the three items below change an API; the third raises the
minimum toolchain. Every affected line in a dependent is a **compile error**,
never a silent change in behaviour — which is the property that made the
`PartialOrd` removal safe to do at all.


- **MSRV raised from 1.90 to 1.95, and it is now a rule rather than a number:
  N−3, three Rust releases behind stable**
  (`spec/rust-msrv-n-minus-3/index.md` (superseded 2026-08-29 by `spec/rust-msrv-n-minus-2/index.md`)).

  Raising a floor is breaking for a user below it (`RV6`), so it is recorded
  here rather than left to be discovered by a build error. Cargo refuses with a
  clear message rather than miscompiling, so the damage is bounded.

  1.90 was never verified: no job had ever compiled this repository with a 1.90
  toolchain, and the claim was **false** for `openehr-axa`, whose framework
  requires 1.94. CI now derives N−3 from the stable toolchain it installs and
  builds and tests every crate on it (`spec/audit.md` **W-09**).

- **A runnable tutorial for the persistence layer**:
  `openehr-sqlite/examples/01_store_a_record.rs`, run by CI on every push. The
  five existing tutorials build and check documents in memory; this is the other
  half — install, commit, amend, read the history, resolve a point-in-time read,
  query the archetype index, watch a stale predecessor be refused, print a
  tamper-evidence checkpoint, and watch the database's own trigger refuse a raw
  `UPDATE` that went around the `Store`.

- **Criterion benchmarks** in `openehr` and `openehr-store`. A number from them
  is not a conformance claim and nothing is gated on wall-clock (`W0.34`,
  `W0.35`); CI runs them with `--test`, one iteration, so they cannot rot
  (`W0.36`).

- **`scripts/check-docs.py`**, run by the `claims` job: derives the crate count,
  the published version, the fuzz-target and tutorial counts, the CI job list,
  and every crate's conformance level from the tree, and fails when a document
  disagrees. Duplicated passages are bound to one owner with
  `<!-- shared: NAME (owner) -->` markers and compared byte for byte (`W0.38`).
  Three findings were drift of exactly this kind (**W-10**, **W-11**, **W-16**).

- **AQL string literals are no longer corrupted, and rendering no longer changes
  what a query asks** (`lib:A-37`, `lib:Q12.15`, `lib:Q12.15a`, `lib:Q12.15b`).

  The lexer copied a string literal one UTF-8 **byte** at a time, so `'Müller'`
  became `'MÃ¼ller'` and a `WHERE` against it matched nobody — the query parsed,
  checked clean, and was about a different string. Separately, the `FROM`
  renderer omitted parentheses its own grammar needs, so
  `(EHR e CONTAINS COMPOSITION c) OR EHR x` rendered as text that re-parsed to
  `EHR e CONTAINS (COMPOSITION c OR EHR x)` — a query over different records.
  Rendering also now escapes `'` and `\` in string literals.

  Not a breaking API change; a behaviour fix. Code that round-tripped a query
  through `to_string()` was getting a different query back, and now is not.

- **Known limitation, upstream: `serde_json` reads back a number it did not
  write** (`lib:A-38`). Its float parser is one ULP below `core::str::parse`
  for some inputs, so a magnitude **drifts** across repeated canonical-JSON
  round trips — three applications before it settled in the observed case, with
  no bound established. Reported upstream as
  [serde-rs/json#1336](https://github.com/serde-rs/json/issues/1336). **Stored bytes, and the
  content digest over them, are unaffected** — `db:M3.43` stores canonical JSON
  byte-preserving and the integrity check hashes the stored bytes rather than
  re-deriving them, so no false tamper alarm is reachable. Recorded rather than
  worked around; the fix is upstream.

- **The `agents/` directory is lowercase** (`AG1`, `spec/agents-directory-name-is-lowercase/index.md`).
  `AGENTS/` became `agents/`; the file `AGENTS.md` keeps its name, which is a
  cross-tool convention. Affects nobody depending on these crates.

- **BREAKING: no `DV_ORDERED` implements `PartialOrd` any more, and neither
  does `DATA_VALUE`** (`lib:D3.18b`, closing `lib:A-35`). Comparison is
  `DvOrdered::semantic_cmp`; `INTERVAL<T>` is bounded on the new
  `openehr::base::SemanticOrd` rather than on `PartialOrd` (`lib:D3.18c`).

  All ten types derived `PartialEq` over every field — including the
  `OrderedAttrs` each carries, and `DV_QUANTITY`'s `precision` and
  `units_display_name` — while comparing only the magnitude. So
  `5 mg precision 1` was `!=` to `5 mg precision 2` while `<=` and `>=` were
  both true of it, which is exactly what Rust's `PartialOrd` contract forbids.
  Invisible inside this crate; a wrong answer inside a caller's `binary_search`
  or `dedup_by`.

  **Migrating**: `a < b` becomes `a.semantic_cmp(&b) == Some(Ordering::Less)`,
  `a.partial_cmp(&b)` becomes `a.semantic_cmp(&b)`, and `DvOrdered` must be in
  scope. Every affected line is a compile error, never a silent change — the
  four crates in this repository that depend on `openehr` needed no edits at
  all. **No behaviour changed**: the comparison logic is the same logic, reached
  through a different name.

- **`DV_URI` and `DV_EHR_URI` are validated, and reading one no longer panics**
  (`lib:A-36`). A `DV_URI` deserialized from `{"value":"nocolon"}` panicked in
  `scheme()`; a `DV_EHR_URI` deserialized from `{"value":"https://…"}` reported
  scheme `https`, which is what that type exists to make impossible.

  `DvUri::scheme()` and `rest()` now return `""` where there is no scheme, and
  `validate()` reports `DV_URI.Value_valid`, `DV_URI.Uri_well_formed`, and
  `DV_EHR_URI.Scheme_valid` — including on `LINK.target`, on every `LOCATABLE`,
  which was validated nowhere. **Behaviour change for callers:** a document that
  previously validated clean and carried a malformed or foreign-scheme URI now
  reports violations, and code matching on `scheme()` for a value built by
  `Deserialize` gets `""` instead of a panic.

## 0.3.0

**Breaking.** No migration path exists or is planned before 1.0
(`db:O10.14`). A deployment on 0.2.0 exports its data, upgrades, recreates the
schema, and reloads.

- **`SCHEMA_VERSION` now exists, and is `4`.** A database written by 0.2.0
  records no schema version at all. `Store::install()` now refuses to open a
  *populated* database that has none, rather than guessing which schema it
  is (`db:O10.16`). A fresh, empty database installs normally.
- **`ColTy::Json` moved off `jsonb` (PostgreSQL) and `JSON` (MySQL) onto a
  byte-preserving text type** (`db:M3.43`, `db:D-08`). Both prior types
  normalise on the way in — reordering object keys, and on MySQL rewriting a
  magnitude of `1.10` as `1.1` — which changes the bytes a content digest was
  taken over. A database created under 0.2.0 has columns of the old type and
  already-normalised content; it cannot be upgraded in place.
- **Nine columns added to `openehr_version`**, carrying the tamper-evident
  hash chain (`db:D-07`). Absent from the 0.2.0 schema.
- **`ColTy::Digest` added.** `ColTy` is deliberately not `#[non_exhaustive]`,
  so any `Dialect` implementation outside this repository fails to compile
  against 0.3.0 until it handles the new variant — intentional, not an
  oversight.
- **`OriginalVersion::new` refuses input it previously accepted**
  (`lib:A-23`): a first version naming a preceding version, or a
  non-first version naming none, is now a construction error rather than a
  silently inconsistent value.
- **`Date`, `Time`, `DateTime`, and `Duration` no longer implement
  `PartialOrd`/`Ord`** (`openehr::base::iso8601`; `lib:A-32`). `Eq` on these
  types is lexical — two values are equal only when written the same way —
  while chronological (or, for `Duration`, length) order compares what the
  value denotes, and Rust requires `PartialOrd` to agree with `Eq` wherever
  it is implemented. It cannot, for either of these types, without giving up
  something load-bearing (record identity for `Eq`, or the query the ordering
  exists for), so the trait impl is gone rather than left contradicting
  itself. Callers using `<`, `<=`, `.partial_cmp()`, `.min()`, `.max()`, or
  `sort()` directly on these four types call the new inherent method
  `.semantic_cmp(&self, other: &Self) -> Option<core::cmp::Ordering>`
  instead. **This does not affect** `DvDate`, `DvTime`, `DvDateTime`, or
  `DvDuration` in `openehr::rm::data_types` — their own `PartialOrd` impls are
  unchanged and still work with `<` and friends; only the four bare ISO 8601
  types lost the trait.

**Fixed**, not breaking:

- A normal range on a `DV_DATE`, `DV_TIME`, `DV_DATE_TIME`, or `DV_DURATION`
  was silently unreachable by path and never contributed to `is_abnormal()`
  — the four temporal types were missing from the internal list of classes
  carrying `DV_ORDERED` attributes, despite implementing it (`lib:A-29`).
  They now behave as documented; no signature changed.

See [`spec/audit.md`](spec/audit.md) and [`openehr/spec/audit.md`](openehr/spec/audit.md)
for the full findings this release closes, and
[`agents/publishing.md`](agents/publishing.md) for the publishing process
itself.

## 0.2.0 and earlier

Not tracked here. See the git history and crates.io.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
