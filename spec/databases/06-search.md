# 6. Search

**Rewritten 2026-08-01.** The previous text specified FHIR search: compiled
`SearchParameter` definitions, `:exact`/`:contains` modifiers, `_count` and
opaque paging cursors, `_include`/`_revinclude` expansion, and case- and
accent-insensitive string matching over a Unicode fold. None of it applies —
there is no text search here, and there are no search parameters to compile. See
[`spec/audit.md`](../audit.md) **W-04**.

Withdrawn requirements keep their numbers (`C0.5`); new ones start at `P6.10`
(`C0.19`).

Requirement prefix: `P6`.

## What "search" means here

- **P6.10** The queryable surface MUST be the index over Reference-Model
  attributes (`M3.20`, `M3.32`), and nothing else. Content inside a stored
  document is **not** queryable by this layer.

  This follows directly from the storage model. Archetyped content has no fixed
  shape, so there is nothing stable to index and no parameter set to compile.
  What the index offers is the envelope an AQL `FROM` clause filters on before it
  reaches into content — which is the useful part, and the part that can be made
  fast without knowing any archetype.

- **P6.11** A store MUST offer at least: a version by identifier, the latest
  version of a container, the version current at a time, every version of a
  container (`H5.3`), and compositions in a record matching an archetype id.
- **P6.12** Archetype-id lookup is the query the index principally exists for —
  AQL's `CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]` — and MUST
  be served by an index rather than a scan.

## Indexes

- **P6.4** *(amended)* The schema MUST declare, and every dialect MUST emit,
  these indexes:

  | Index | Serves |
  | --- | --- |
  | `ix_versioned_object_ehr` | list a record's containers by type without scanning every version |
  | `ix_version_container_trunk` (**unique**) | one row per position in a version tree; also makes a duplicate commit fail in the database (`H5.10`) |
  | `ix_version_time` | `version_at_time` without scanning a container's whole history |
  | `ix_version_preceding` | walk a version tree forwards |
  | `ix_contribution_ehr_time` | a record's change history in commit order |
  | `ix_composition_archetype` | the archetype query of `P6.12` |
  | `ix_composition_context_start` | encounters in a date range |

- **P6.13** Every index MUST record **which query it exists for**. An index whose
  query nobody wrote down is an index nobody dares drop.
- **P6.14** Time-ranged queries MUST use the derived UTC column, never the
  lexical one (`M3.28`), and MUST therefore skip versions whose instant is not
  established. Ordering on the lexical form sorts
  `2026-07-31T09:00:00+02:00` after `2026-07-31T08:30:00Z`.

## Search targets and adjuncts

Added 2026-08-02. `D-08` changed a premise this section was rewritten under.

- **P6.16** Every column a query filters, orders, joins, or groups on is a
  **search target**, and MUST declare the kind of search it serves — identity,
  prefix, range, membership, or containment. See
  [`search-adjuncts.md`](search-adjuncts.md) `AD1`–`AD2`.

  `P6.13` requires an index to record the query it exists for. This is the same
  obligation one level down, and it exists because the remedy for a column an
  engine cannot search depends entirely on *which* search: the two adjuncts
  answer different questions and neither answers both.

- **P6.17** Where an engine cannot serve a search target's declared kind on the
  column's own type, that dialect MUST emit the adjuncts
  [`search-adjuncts.md`](search-adjuncts.md) specifies, and MUST NOT answer the
  search from an adjunct alone (`AD11`, `AD12`).

- **P6.18** **No search target requires an adjunct today.** Every indexed column
  in the schema is `Id(n)`, `Int`, or `InstantUtc`, and all six engines index
  and compare those. `P6.16`–`P6.17` bind the first target that is not, and are
  written in advance because one is now foreseeable rather than hypothetical.

- **P6.19** The canonical JSON column MUST NOT be given a structural or
  path index (`AD18`). Content inside a stored document is not queryable here
  (`P6.10`), and a path index requires the engine to parse and reinterpret the
  column — which `M3.43` forbids, because the bytes it then returns are not the
  bytes the content digest was taken over (`M3.16d`).

  This is the requirement most likely to be proposed as an optimisation by
  somebody who has read `P6.10` and concluded that indexing content is merely
  unimplemented rather than excluded.

## AQL execution

Added 2026-09-13, amending `S1.6` (§1) from a blanket prohibition to a
bounded permission — see that requirement for why the reversal does not
touch `S1.5`, `P6.10`, or `P6.19`, all of which stay exactly as written.

- **P6.20** `openehr-store` MUST provide an AQL executor implementing
  exactly the subset `P6.21`–`P6.23` state, over `openehr::aql`'s own
  parsed, statically-checked `AqlQuery` — never a second parser, and never
  a query the library's own `check` (`lib:Q12.x`) has not already passed.
- **P6.21** The executor MUST accept only a `FROM` clause of the shape
  `EHR alias[predicate] CONTAINS COMPOSITION alias[archetype_id]` — one
  `EHR`, scoped by a predicate naming a literal or parameter compared
  against `ehr_id/value`, containing exactly one archetype-predicated
  `COMPOSITION`. `Store::find_compositions_by_archetype` (`P6.11`,
  `P6.12`) takes one `EHR` and one archetype id; a `FROM` clause naming
  neither, or naming more than one containment level, has no query this
  executor can serve without a cross-`EHR` or cross-archetype index this
  schema does not build.
- **P6.22** `WHERE` MUST be limited to `Compare`, `And`, `Or`, and `Not`
  over an `IdentifiedPath` rooted at the `COMPOSITION` alias and a
  `Literal` or parameter operand, evaluated by resolving the path with
  `openehr::path::Pathable::item_at_path` against the committed content
  and comparing the `Scalar` it names. The *shape* of `WHERE` — which
  operands and combinators it uses — is exactly what `P6.24`'s "before any
  store is queried" refusal applies to, and is checked once, from the
  query alone. Whether a *given path*, on a *given composition*, matches
  nothing, matches more than once, or names something that is not a
  `Scalar` cannot be known until that composition is actually read — no
  amount of reading the query decides it — so these three are per-row
  outcomes of evaluation, not failures of planning:

  - **Nothing** MUST evaluate the comparison as `false`, not as an error —
    the same answer `crate::path` already gives a wrong attribute (`lib:`
    `Node::children`'s own convention) — because a composition simply
    lacking an optional structure is not malformed data.
  - **More than one** match, or a match that is not a `Scalar` (an
    interval, a whole `DATA_VALUE`), MUST abort evaluating the *whole*
    query with an error naming the path and the container — never skip
    only that row, which would silently under-report rather than refuse.
    Guessing which of several repeated nodes was meant is exactly the
    silent choice `Pathable::item_at_path` itself already refuses to
    make; extending that refusal to one row and answering with the rest
    would just move the silent choice from "which node" to "which rows".
  - Integer and real-number scalars belong to one numeric family and MUST be
    compared by numeric value. Scalars from different families (string,
    numeric, boolean) MUST compare unequal: `=` is false, `!=` is true, and
    every ordering comparison is false. A total ordering used internally for
    sorting MUST NOT leak into `WHERE` equality or range semantics. A NaN
    supplied through the Rust API is unordered. Against any non-null operand
    only `!=` is true.
  - For HTTP query parameters, a JSON number written without a decimal point
    or exponent MUST bind to an exact signed 64-bit integer. For an authorized
    request, a value outside that range MUST yield HTTP 400 naming the
    parameter (`RCA-CONV-4`).
    Decimal and exponent forms bind to a real and MUST fit a finite `f64`.
- **P6.23** `SELECT` MUST be limited to a list of `IdentifiedPath` columns
  rooted at the `COMPOSITION` alias, each optionally aliased with `AS`, and
  `ORDER BY` (when present) to `IdentifiedPath` terms rooted the same way —
  both resolved and reported exactly as `P6.22` states for `WHERE`: nothing
  matched projects or sorts as `NULL`/first, more than one match or a
  non-`Scalar` match aborts the whole query. `LIMIT` MUST be present and
  MUST be honoured; a query with no `LIMIT` MUST be refused at planning
  time rather than answered with a silently-applied default (`P6.15`) or
  an unbounded scan (`P6.7`).

  For a path that yields different scalar families across compositions, this
  executor MUST sort ascending by family in the order NULL, boolean, numeric,
  string. Descending reverses that order. Integers and reals share their
  numeric order, with equal values tied for the next sort term. For sorting,
  all NaNs tie after other numbers. Dates and times follow every other family
  and are ordered by `P6.27`.
- **P6.24** Every construct outside `P6.21`–`P6.23` — a second containment
  level, `NOT CONTAINS`, `OR` in `FROM`, a function call anywhere, `EXISTS`,
  `MATCHES {…}`, `DISTINCT`, `TOP`, an absent `EHR` scope, an absent
  `LIMIT`, a `SELECT`/`ORDER BY`/`WHERE` path rooted at any alias but the
  `COMPOSITION`'s, *(amended 2026-12-18)* a predicate on a path's root alias
  (`lib:Q12.9h`), and a `VERSION` class (`lib:Q12.9g`) — MUST be refused **before** any store is queried, in an
  error naming the specific construct, never executed partially and never
  silently ignored. This is `Q12.9`'s own discipline (refuse by name, at
  the front end, rather than skip or return a partial tree) applied a
  second time, at the planning boundary between a query that parses and a
  query this executor can run.

  The executor MUST check every referenced parameter before looking up
  candidate rows. A missing binding MUST produce an error naming the
  parameter, including when there are no candidates or Boolean evaluation
  would skip the operand.

## Query construction

- **P6.8** Every predicate MUST bind user-supplied values as **parameters**,
  using the dialect's placeholder style. String interpolation of a value into SQL
  is forbidden without exception.

  This is the one requirement in this section with a security consequence, and it
  is why `Placeholder` is part of the `Dialect` trait rather than left to each
  store: an archetype id arriving from a caller is untrusted input, and it is
  interpolated into a `WHERE` clause on the commonest query in the system.

- **P6.7** *(amended)* A query MUST have a bounded cost. A store MUST NOT offer
  an operation whose result set grows without limit in the size of a record
  unless the caller has asked for exactly that — `all_versions` is deliberately
  such an operation, and is named so the caller knows.
- **P6.25** *(added 2026-11-26)* A paged read, whether a container's history
  or an archetype search, MUST be answered **by the engine**. The store returns
  the requested page in a stable order together with the total size of the
  result (`P6.15`), and MUST NOT read every matching row to produce one page.
  An offset past the end is an empty page with the true total, not an error.
  The rows and total MUST describe the same snapshot even when another
  connection commits during the read.

  The store offers this as `versions_page_in` and
  `find_compositions_by_archetype_page`. Their default bodies, for an engine
  that has not overridden them yet, read everything and slice. That is
  correct, but it is not bounded, and the conformance matrix says which
  engines override them. Found by the 2026-11-25 production-readiness review:
  `openehr-axa` loaded the whole history and the whole search result before
  applying `_count` and `_offset`.
- **P6.26** *(added 2026-11-26)* The AQL executor MUST bound its own work.
  Its cost is its candidate set: one archetype-index row per content-bearing
  version, each read and decoded. Before reading any content it counts the
  candidates, and above a stated budget it MUST refuse the query by name
  (`StoreError::AqlBudgetExceeded`, with the count and the budget), never
  examine a subset (`P6.15`). The default budget is
  `openehr_store::aql::DEFAULT_CANDIDATE_BUDGET`. A caller that needs another
  passes one to `execute_with_budget`. `LIMIT` does not bound the work,
  because `WHERE` and `ORDER BY` have to see every candidate before the
  limit applies. Counting is bounded only where the engine pages in SQL
  (`P6.25`).
- **P6.27** *(added 2026-12-22, `D-57`)* Where a path ends at a `DV_DATE`,
  `DV_TIME`, `DV_DATE_TIME` or `DV_DURATION`, the executor MUST compare and sort
  by what the value means (`lib:D3.14`), never by its text. As text,
  `2026-08-01T09:00:00+02:00` is after `2026-08-01T08:00:00Z`; it is an hour
  before it. The class of the value decides, not the look of the text: a
  `DV_TEXT` of `2024` is text.

  - A string literal or parameter compared with such a path MUST be read as a
    value of the same class.
  - Where no order is established (different precision within the same minute,
    an offset on one side only, a literal that is not a value of the class), the
    executor MUST refuse the query, naming the path and never the value.
    Answering `false` would leave a record that may match out of the result
    without saying so.
  - `ORDER BY` MUST refuse for the same reason, and also when date-times with
    and without a time of day meet: a day has no offset, so ordering it among
    instants can run in a circle. Two classes at one path sort date, time,
    date-time, duration.

  `NULL` and other scalar families keep `P6.22`'s answers.
- **P6.15** A store MUST NOT silently truncate a result set. If a bound is
  applied, the caller MUST be able to tell that it was.

  A truncated result that looks complete is a clinical safety problem, not a
  performance trade: "this patient has no further encounters" and "I stopped
  looking" are different answers.

## Withdrawn

Withdrawn 2026-08-01. Numbers are retained and MUST NOT be reused (`C0.5`).

| Id | Was | Why withdrawn |
| --- | --- | --- |
| `P6.1` | compile all standard `SearchParameter`s of each version | a FHIR construct; there are no search parameters (`P6.10`) |
| `P6.2` | case-insensitive prefix match with `:exact`/`:contains` | no text search |
| `P6.3` | `_count`, opaque paging cursors, `_include`/`_revinclude` | FHIR REST result parameters; §7 is retired (`C0.6`) |
| `P6.4a` | fallback where an engine cannot index a bound text column | no unbounded searchable text columns existed; the obligation returns as `P6.17` — see the note below |
| `P6.5` | unsupported search parameters return a warning and are ignored | no search parameters; an unsupported operation refuses (`S1.11`) |
| `P6.6`, `P6.6a` | Unicode case/accent fold; prefix search as a range predicate | no text search and no fold |
| `P6.9` | unbounded text columns need a bounded adjunct and a checksum adjunct | same; superseded by `P6.17` and `AD1`–`AD20` — see the note below |

The two cross-cutting documents that supported these —
[`locale-accent-folding.md`](locale-accent-folding.md) and
[`unbounded-string-search-must-have-bounded-adjunct-and-checksum-adjunct.md`](unbounded-string-search-must-have-bounded-adjunct-and-checksum-adjunct.md)
— stay withdrawn. They specify machinery for case- and accent-insensitive text
search, which this layer still does not have.

**One half of that reasoning stopped being true.** These were withdrawn partly
because no unbounded searchable column existed. `D-08` moved canonical JSON off
`jsonb` and MySQL's `JSON` onto a byte-preserving text type (`M3.43`), and on
Oracle that is a `CLOB` — a column that engine can neither index nor `=`
compare. The largest column in the schema is now the one fewest engines can
search.

So the adjunct obligation returns, under new numbers, in
[`search-adjuncts.md`](search-adjuncts.md). The **fold** does not: `AD8`
requires a binary collation precisely so that no second definition of string
identity is introduced. Numbers are not reused (`C0.5`) — `P6.4a`, `P6.6`,
`P6.6a`, `P6.9` and `U1`–`U10` remain withdrawn, and the successors supersede
rather than revive them.

---

Part of the [openEHR persistence specification](index.md).
