# Conformance matrix

**Rewritten 2026-08-01.** The previous matrix recorded six ports satisfying
requirements no crate in this repository implements — lossless shredding
round-trips, snapshot reads, consumption audits, "94.8% of R5 measured on pg
only" — and cited requirement ids that are now withdrawn. It was imported with
the rest of the specification and described a different codebase. See
[`spec/audit.md`](../audit.md) **W-04**.

**Non-normative.** This file records what is true **today**, not what is
intended. Where it disagrees with a crate's documentation, this file is the one
to trust — a README is descriptive (`W0.2`), and READMEs are where the
overstatements have historically been.

**Assessed 2026-08-02.** Anything not in this file is not claimed.

This file contradicted itself until 2026-08-02 — two requirements were marked
satisfied *and* listed as absent, and two rows described gaps that had been
closed. See [`audit.md`](audit.md) **D-09**. A CI check now refuses the first of
those; the rest is still assessed by hand.

## Legend

| Mark | Means |
| --- | --- |
| **•** | Satisfied, and a test demonstrates it. |
| **~** | Partially satisfied — the cell says how. |
| **?** | Appears implemented; **no test exercises it** (`C0.20`). |
| **✗** | Not implemented. |
| **—** | Not applicable to this crate. |

**?** is not a softer **•**. "The same code path works elsewhere" is not
evidence (`W0.3`).

## Conformance levels

| Crate | Level | Evidence |
| --- | --- | --- |
| `openehr-sqlite` | **Verified** | `conformance::run` against a real in-process database, in CI on every push |
| `openehr-postgresql` | **Verified** | `PostgresqlStore` implements `Store`; `conformance::run`/`run_ehr_status`/`run_is_modifiable_gate` plus every `SqliteStore`-only test ported (concurrency, tamper, checkpoint) pass against a real PostgreSQL 18 server, reproducibly (`openehr-postgresql/scripts/verify-store.sh`), and in CI on every push — the `schema` job's own `postgresql` matrix leg, green run [34710118312](https://github.com/openehr-rust/openehr-rust/actions/runs/34710118312), 2026-09-12 |
| `openehr-mysql` | **Schema** | DDL executed against MySQL 8.4, in CI on every push |
| `openehr-mariadb` | **Schema** | DDL executed against MariaDB 11.4, in CI on every push |
| `openehr-mssql` | **Schema** | DDL executed against SQL Server 2022, in CI on every push |
| `openehr-oracle` | **Schema** | DDL executed against Oracle Database Free 26ai, in CI on every push |

**`openehr-sqlite` is at Verified** as of green run 30713623082, 2026-08-01. All
five Schema claims are checked by CI on every push rather than attested once —
**no engine crate remains at Dialect** ([`spec/audit.md`](../audit.md)
**W-02**, closed). `openehr-oracle` joined them 2026-09-06 (run
[34040865467](https://github.com/openehr-rust/openehr-rust/actions/runs/34040865467),
job `schema / oracle`) once `gvenzl/oracle-free` — a public, unauthenticated
image — was found; its DDL held up on first real contact, and every attempt
before that found nothing wrong with it, only with the script trying to
verify it. `openehr-mssql` joined them the same day (run
[34045294037](https://github.com/openehr-rust/openehr-rust/actions/runs/34045294037),
job `schema / mssql`), after seven rounds of real fixes — most in
`verify-schema.sh` itself, but one, `M14.6`/`D-12`, a genuine defect in this
crate's own DDL: `append_only_sql`'s `CREATE OR ALTER TRIGGER` shared a batch
with every statement before it, which SQL Server refuses outright. See
`spec/databases/audit.md` **D-12** for the full account.

**`openehr-postgresql` reached Store, then Verified, 2026-09-12** — the first
engine besides `SQLite` to implement `Store` at all, and the second to reach
Verified. `PostgresqlStore` uses the blocking `postgres` crate with Rustls;
TLS is mandatory, with platform roots by default or a caller-supplied PEM CA,
and both certificate-chain and configured-server-name verification,
with the client behind a `RefCell` because every one of its methods takes
`&mut self` where `rusqlite::Connection` allows a shared borrow — the shared
trait's read methods take `&self` regardless of engine, so the interior
mutability has to live somewhere. The original local run used a disposable
`postgres:18-alpine` container. Today `scripts/verify-store.sh` builds the
[Fedora-based image](../../containers/postgresql-18/README.md) (`D-61`).
The original run covered the three shared
conformance suites, plus every `SqliteStore`-only test this crate had
(concurrency, tamper-chain, checkpoint, schema-version refusal) ported rather
than assumed to hold unchanged. Mutation-tested (`cargo mutants --in-place`, a
live server, `--ignored --test-threads=1`): 54 diff mutants, 35 caught, 15
unviable (the same `Result`-return-type shape already accepted for every
other handler in this tree), 4 missed — three remain the keyed-chain fixture
gap in `db:D-14`; the fourth, the absent two-system race, later exposed and
closed the real schema defect `db:D-17`. Reached Verified the same day: the CI step
(`schema` job, `matrix.engine == 'postgresql'`) ran green on the very next
push, run
[34710118312](https://github.com/openehr-rust/openehr-rust/actions/runs/34710118312)
— the first push after the Store-level commit itself had failed CI, on an
unrelated staleness check (`llms.txt`/`llms.json` not regenerated after a
`Cargo.toml` description change), a reminder that "the commit that added it"
and "a run that passed" are not the same claim, the exact distinction this
page's own `openehr-sqlite` paragraph above states.

## Per-engine requirements

Columns: **pg** PostgreSQL, **lt** SQLite, **my** MySQL, **ma** MariaDB,
**ms** SQL Server, **or** Oracle.

| Requirement | pg | lt | my | ma | ms | or | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- |
| `G2.8` DDL derived from shared schema | • | • | • | • | • | • | no dialect defines a table |
| `G2.9` deterministic emission, golden tests | • | • | • | • | • | • | `tests/ddl.rs` in each crate |
| `G2.13` idempotence declared per statement kind | • | • | • | • | • | • | |
| `G2.15` declared `Guard` actually wraps | — | — | — | — | • | • | only mssql and oracle declare `Guard` |
| `G2.16` emitted clauses match the declaration | • | • | • | • | • | • | cross-dialect test, both directions |
| `G2.20` identifiers quoted by the dialect | • | • | • | • | • | • | |
| `M3.31` `Instant` ≠ `InstantUtc` type | • | • | • | • | • | • | cross-dialect test |
| `M3.36` append-only emitted for both tables | • | • | • | • | • | • | `check_dialect` fails a dialect that inherits the empty default |
| `M3.17` engine **actually refuses** UPDATE/DELETE | • | • | • | • | • | • | verified with a row present, every engine |
| `M3.37` no drop-then-create trigger window | • | • | ✗ | • | ? | ? | MySQL must drop first; MariaDB uses `CREATE OR REPLACE` |
| `X15.18` differs from nearest neighbour, tested | • | • | • | • | • | • | mariadb's is the newest and the reason `X15.18` exists |
| `T11.2` DDL executed against a real server | • | • | • | • | • | • | mssql and oracle since 2026-09-06, runs 34045294037 and 34040865467 |
| `S1.4` engine floor declared | • | • | • | • | • | • | each stated in its annex, with the dialect fact that sets it |
| `P6.4` all seven named indexes declared and emitted | • | • | • | • | • | • | `openehr-store::schema::TABLES`, one declaration, all six derive from it |
| `G2.7` the schema is compile-time Rust data, not generated | • | • | • | • | • | • | `openehr_store::schema`'s `TABLES` const |
| `G2.10` `ddl()` emits tables, then indexes, then append-only, in that order | • | • | • | • | • | • | the shared `Dialect::ddl` default — no dialect overrides it |
| `G2.11` indexes come after all tables, not per-table | • | • | • | • | • | • | the same `ddl()` default |
| `G2.12` tables emit in `TABLES` order, needing no deferred constraints | • | • | • | • | • | • | the same `M3.23` evidence, plus the same `ddl()` default |
| `G2.14` idempotence declares exactly `IfNotExists`, `Guard`, or `Inline` | • | • | • | • | • | • | the `Idempotence` enum's own shape |
| `G2.17` `Inline` is MySQL's answer; MariaDB does not use it | • | • | • | • | • | • | `openehr-mysql`'s `index_idempotence` returns `Inline`; MariaDB is left at the default |
| `G2.18` table and index names are identical on every engine | • | • | • | • | • | • | the same `X15.3` evidence |
| `G2.19` every identifier fits the tightest engine's limit | • | • | • | • | • | • | `openehr-sqlite/tests/dialects.rs::every_created_identifier_fits_the_tightest_engine_limit` reads every name each of the six dialects' DDL creates, and the schema's table and column names, against **63 bytes** — PostgreSQL's, the tightest among the declared floors (Oracle's floor is 12.2, where the limit is 128). *Corrected 2026-12-14:* this said the longest name was 29 bytes, under Oracle's pre-12.2 limit of 30; the trigger names reach 36, which is why the Oracle annex sets its floor at 12.2 |
| `X15.6` dialect annex exists | ~ | ~ | ~ | ~ | ~ | ~ | all six written; all six **proposed**, not ratified (`X15.9`) |
| `M3.6` `ColTy` declared once, dialect maps it | • | • | • | • | • | • | `col_sql` implemented in all six; `X15.19`/`M3.31` test the mapped differences directly |
| `M3.29` `Id`/`Text` carry a maximum length | • | • | • | • | • | • | bounded by construction — `ColTy::Id(n)`/`Text(n)` take the length as a parameter, not by convention |

## Store-level requirements

The column below records the SQLite assessment. PostgreSQL store runs are
recorded in the levels table above. The per-requirement marks here cover SQLite.

| Requirement | sqlite | Note |
| --- | :-: | --- |
| `R4.8` whole canonical JSON stored | • | |
| `R4.11` canonicalized in Rust, not by the engine | • | shared `to_canonical_string` |
| `R4.12` reads reconstruct from JSON, not index columns | • | |
| `R4.13` validate before writing | • | |
| `V9.1` a store validates against the Reference Model before writing, refuses a failure | • | the same `R4.13` evidence |
| `V9.4` terminology validation is out of scope; no `CHECK` constraint enumerates a value set | • | no dialect emits `CHECK` anywhere in the schema — code columns are plain `Id(n)` |
| `V9.5` validation uses `openehr`'s own `validate()`, never a reimplementation | • | `commit_composition`'s `version.validate_ok()` — literally `Validate::validate().into_result()` |
| `V9.6` a refusal is a structured report: path, class, invariant | • | `error::Violation { path, class, invariant, detail }` |
| `V9.7` a validation report never contains a submitted value | • | `Violation::detail` is `&'static str` — a compile-time constant cannot embed a runtime value, structurally |
| `V9.8` construction-time checking alone is not the only guard | • | `commit_composition` validates the whole `Version`, not just its data — the fix `lib:A-23` made for JSON-arrived content that never went through a constructor |
| `V9.9` validation is Reference-Model-level only, never described as archetype/template validation | • | `/metadata`'s own `not_implemented` list names "archetype and template validation" (`lib:S1.4`) explicitly |
| `R4.2` lossless round-trip incl. lexical instants | • | including the four `VERSION`/`AUDIT_DETAILS` attributes `D-07` found dropped |
| `R4.4` commit is one transaction | • | |
| `R4.5` snapshot reads | • | a reader looping against a writer never sees a version without its index row |
| `H5.1` commit appends, never modifies | • | |
| `H5.8` commit rules refuse mis-parented / duplicate / stale / not-after-head | • | the last held by `run_append_order` on SQLite and live PostgreSQL (`D-38`, fixed 2026-12-04) |
| `H5.10` unique index makes a duplicate fail in the database | • | branch columns are non-null; eight distinct version UIDs race for one tree position and exactly one wins on live SQLite and PostgreSQL (`D-17`) |
| `H5.2` deletion is a new version | • | a deletion carrying content is refused before anything is written, held by `run_deletion_content` on SQLite and live PostgreSQL (`D-37`, fixed 2026-12-04) |
| `H5.12` `all_versions` oldest first | • | order by tree position is commit order since `H5.8` refuses a successor that does not sort after the head (`D-38`, fixed 2026-12-04) |
| `H5.13` historical read at an established instant | • | Shared exact-boundary suite passes on live SQLite and PostgreSQL, including offsets and fractions beyond milliseconds (`D-16`, fixed). `conformance::run_partial_history` covers commit times written to the hour or minute (`lib:A-166`) |
| `H5.11` `is_deleted` is a derived, **indexed** column | ✗ | derived: yes. Indexed: no — `openehr_version`'s own three indexes none include it. The column's own comment claimed it was indexed; corrected in place while assessing this row, 2026-09-10 — no query filters on it yet, so nothing has felt the absence |
| `H5.14` a `CONTRIBUTION` is its own row, append-only | • | `openehr_contribution` (`M3.21`), append-only by the same `M3.17` mechanism; since schema 6 it stores its declared `versions_json` and its whole committer |
| `H5.4` concurrent commits produce one winner | • | 8 systems with distinct version UIDs race for one position; one winner and typed refusals on live SQLite and PostgreSQL (`D-06`, `D-17`); a SQLite loser that outwaits the busy timeout may instead get `database is locked` (amended 2026-12-16) |
| `H5.3` a store offers version-by-id, latest, at-time, every-version | • | the same `P6.11` evidence |
| `H5.5` every version is a row in `openehr_version`, no separate history table | • | one version table in the six-table schema (`M3.21`) — there is no second to split into |
| `H5.6` version identity stored whole and decomposed | • | `openehr_version.uid` (whole) plus `versioned_object_uid`/`creating_system_id`/`trunk_version`/`branch_number`/`branch_version` (decomposed); zero encodes absent trunk branch components and decodes back to absence |
| `H5.7` `creating_system_id` stored, never dropped | • | its own required column, same table |
| `H5.9` commit refusals enforced and distinguishable | • | `openehr::rm::common::CommitError`'s four named variants (`WrongObject`, `DuplicateVersion`, `PrecedingVersionMismatch`, `NotLatest`), wrapped not restated by `StoreError::Commit`; "every engine" is the one engine that has a `Store` today |
| `H5.17` a deactivated `EHR` refuses new content, checked fresh every commit | • | `openehr_store::ehr_is_modifiable` (one gate for every engine since 2026-11-26, scoped per `H5.20`) re-reads `latest_version` of the `EHR_STATUS` container on every `commit_composition`; `StoreError::NotModifiable`; `conformance::run_is_modifiable_gate` covers both orderings — deactivated-then-refused, and reactivated-then-admitted within the same `CONTRIBUTION` |
| `H5.18` a scoped read returns content only for the owning `EHR` and expected `rm_type`; a mismatch is `NotFound`, indistinguishable from absent | • | Scoped store lookups (`version_at_time_in` added 2026-11-26), composition reads, status vread, and current and as-of status reads are exercised on SQLite and the owner store (`run_ehr_scope`, `run_ehr_status_binding`), and over HTTP (`an_ehr_status_is_not_served_under_an_ehr_that_does_not_own_it`). PostgreSQL: passed live 2026-11-27 (`verify-store.sh`, 28/28) |
| `H5.20` an `EHR`'s status is the named container only if it owns it and it holds `EHR_STATUS`; the write gate tells never-committed from inconsistent | • | `conformance::run_ehr_status_binding` on the owner memory store and SQLite: a record naming another chart's status, or a composition container, reads no status (current or as-of) and its content commit is a `Conflict` that writes nothing; the owner's deactivation holds; never committed and no-`HIER_OBJECT_ID` are open. HTTP: `GET` answers `404` and the read is recorded `not_found`. Reproduced failing first (`D-23`). PostgreSQL: passed live 2026-11-27 (`verify-store.sh`, 28/28) |
| `H5.21` an update commits to the container its path names, replacing the version its precondition names | • | `openehr-axa` `bind_update` and `bind_predecessor`: a body for another container, or one whose predecessor is not the `If-Match` version, is `400`, and both histories are unchanged. Stale `If-Match` is still `412` and a wrong `EHR` still `404`. Reproduced failing first (`D-24`) |
| `H5.22` a version commits only into an existing contribution of the same `EHR` that declared it | • | `openehr_store::check_membership` on both write paths of SQLite, PostgreSQL and the owner store; a foreign key from version to contribution; `conformance::run_contribution_membership` (declared, undeclared, absent, another record's) on the owner store and SQLite; HTTP `409` (`D-26`). PostgreSQL: passed live 2026-11-27 (`verify-store.sh`, 28/28). The version's own reference is checked too, held by `run_contribution_identity` on the owner store, SQLite and live PostgreSQL (`D-39`, fixed 2026-12-04) |
| `H5.23` creating an `EHR` with its first status is one change: all three rows or none | • | A failed `COMMIT` leaves nothing open: `openehr-sqlite`'s `a_commit_another_reader_blocks_leaves_no_trace_and_can_be_retried` (`D-56`). A status or composition commit cut off after any message: `openehr-postgresql/tests/cut_connection.rs`. `Store::create_ehr_with_status` (no default body); `conformance::run_atomic_creation` refuses at steps two and three, leaves nothing, then reuses the refused contribution id. Owner store, SQLite, and PostgreSQL live 2026-11-27 (29/29); negative controls fail on all three (`D-33`) |
| `H5.24` an accepted `EHR` reads back as given, and what cannot is refused | • | `openehr_store::require_storable_ehr`, called by SQLite, PostgreSQL and the owner store; `conformance::run_ehr_round_trip` on the owner store, SQLite and live PostgreSQL (`D-40`, fixed 2026-12-04). A third-party `Store` must call it itself |
| `H5.25` a status version and the contribution declaring it are one change | • | `Store::commit_ehr_status_with_contribution` (no default body); `conformance::run_status_amendment` on the owner store, SQLite and live PostgreSQL (2026-12-07). On SQLite, removing the transaction fails it |
| `H5.26` a deployment may hold records to templates: a composition that names none held, or breaks the one it names, is refused by rule and path; what is not decided is returned | • | `openehr_store::Templates::admit`; `template::tests`, one for each outcome. `Store::commit_composition` does not call it. |
| `H5.19` a commit to an existing container under a different `EHR` or `rm_type` is refused and writes nothing | • | checked in `commit_composition` and `commit_ehr_status` of `SqliteStore` and `PostgresqlStore`; `run_ehr_scope` case 4 (refused, no row written), with a negative control on SQLite: disabling the check made the commit return `Ok`. **PostgreSQL not run here** |
| `P6.12` archetype lookup served by an index | • | |
| `P6.8` values bound as parameters | • | |
| `M3.16` tamper-evidence chain | • | per container; a rewritten row fails to recompute |
| `M3.16c` checkpoint over the chain | • | a truncated chain verifies clean; only the checkpoint notices |
| `M3.39`–`M3.42` digest is SHA-256, 32 raw bytes | • | `ColTy::Digest`, binary in all six dialects |
| `O10.15` schema version recorded, mismatch refused | • | three states, all tested |
| `M3.33` projection refuses a non-archetype-root | • | |
| `M3.16d` content verified from the **stored bytes** | • | `openehr-sqlite/tests/tamper.rs` and `openehr-postgresql/tests/tamper.rs` edit a row through a second connection with the triggers out of the way (`D-59`); `integrity`'s own unit tests catch 15 of 15 viable mutants (`lib:A-09`) |
| `T11.6` concurrency tested adversarially, against a database the threads genuinely share | • | `openehr-sqlite/tests/concurrency.rs` — the same test `H5.4`/`R4.5` above cite; `openehr-postgresql/tests/concurrency.rs` does it against a server |
| `O10.16` no recorded version but data present is refused, not treated as fresh | • | `openehr-sqlite/tests/conformance.rs`: deleting `openehr_schema_version` from a database holding data yields `SchemaVersionMismatch { found: 0, .. }`, real test |
| `O10.17` the schema version is bumped for a schema-incompatible change, never the crate version | ? | the mechanism (`O10.15`) is real and tested; remembering to bump it whenever a change actually needs it is a discipline, not machine-enforced |
| `O10.20` an inspection tool opens read-only, creates and installs nothing, refuses a missing database, an unrecorded or foreign schema version, and an absent container | • | `openehr-sqlite/tests/read_only.rs` (missing path stays absent; empty file left empty; other version refused; populated bytes unchanged, writes refused); `openehr-axa/tests/tasks.rs` through the binary (`D-27`) |
| `O10.19` a point-in-time restore cannot lose a version without losing the rows after it | • | SQLite's `restore_drill.rs` restores versions 1–3, excluding 4, and checks the chain, checkpoint and as-of read. PostgreSQL 18's `tests/restore_drill.rs` compares a logical dump at version 3 with WAL replay from a version 1 base backup to a named point at version 3. Both reproduce the historical read and the external checkpoints after the source database is dropped. Schema version and read-only refusal are checked on each. Live 2026-12-29 with 1,000 additional synthetic compositions. Negative controls failed as expected with the dump taken after version 4 (2026-11-27) and the WAL marker moved after version 4 (2026-12-29). |
| `M3.43` canonical JSON in a byte-preserving column | • | the store round-trips it; the per-engine claim is below |
| `M3.34` anonymous committer stored as `NULL` | • | |
| `PR12.3a` anonymous `PARTY_SELF` committer stored `NULL` | • | the same `M3.34` evidence |
| `PR12.4` every version records `AUDIT_DETAILS` | • | the same `M3.15` evidence |
| `PR12.9` no inferred, defaulted, or synthesized committer | • | `AuditDetails.committer: PartyProxy` is a required field with no `Default` impl — structurally impossible to construct or deserialize without one |
| `PR12.10` a `CONTRIBUTION` carries its own audit, distinct from its versions' | • | `openehr_contribution`'s own `audit_*` columns, separate from `openehr_version`'s |
| `R4.3` content is not rejected for archetyped structure the crate does not interpret | • | the same `V9.9` evidence — no archetype-validation code path exists to reject on |
| `R4.6` identifiers satisfy openEHR's lexical grammars before reaching a column, never normalised | • | `Store` trait methods take typed `HierObjectId`/`ObjectVersionId`, never a bare string — malformed input is refused at parse, before it can reach a column |
| `R4.9` the projection is a pure function, no SQL, shared by every engine | • | the same `M3.35` evidence |
| `R4.10` a projected column is never the only home of a fact | • | the shared store suite parses canonical JSON read back from each engine, re-projects it, and compares the complete row with the stored index result; passes on live SQLite and PostgreSQL |
| `M3.15` audit attributes on every version/contribution row | • | committing system, change type, committer, and the commit-time pair — the same columns `R4.2`'s own note names |
| `M3.19` canonical JSON is the record, stored whole | • | `M3.43`/`R4.8`/`R4.11` together are this claim, tested |
| `M3.20` the relational part is an index, never shredded content | • | `openehr-store` `schema::tests::the_index_holds_only_rm_fixed_attributes_and_nothing_else_is_indexed` pins `openehr_composition_index`'s columns to `M3.32`'s RM-fixed attributes (plus the keys tying a row to its version and record); an added column fails, naming the requirement to amend |
| `M3.28` ordering and range scans use the derived column | • | `version_at_time_candidates_sql` bounds candidates through `audit_time_committed_utc`; `version_uid_at_time` resolves the exact cutoff from authoritative text (`D-16`) |
| `M3.32` composition index carries only RM-fixed attributes | • | `openehr_composition_index`'s column list matches exactly: archetype id, template id, category, composer, language, territory, setting, context start/end |
| `M3.35` projection is one function, shared | • | one `project` function in `openehr-store::record`; the guarantee is structural — today only `openehr-sqlite` calls it, since it is the only `Store` |
| `P6.11` a store offers version-by-id, latest, at-time, every-version, and archetype search | • | all five exercised in `openehr-store/src/conformance.rs`, including `find_compositions_by_archetype` |
| `P6.14` time-ranged queries use the derived UTC column | • | the same indexed candidate bound as `M3.28`; exact fractional resolution uses authoritative text (`D-16`) |
| `P6.15` no silent truncation of a result set | • | The paged lookups (`P6.25`) return the true `total` beside every page, and `run_paging` checks it at every boundary, past the end included. The unpaged lookups apply no bound, so nothing there truncates |
| `P6.20` the executor calls only `Store` trait methods, never SQL | • | `openehr-store::aql` depends on `openehr::aql`/`openehr::path` and `Store::find_compositions_by_archetype`/`latest_version` alone — no dialect, no driver |
| `P6.21` `FROM` limited to one `EHR`-scoped, archetype-predicated `COMPOSITION` | • | `single_containment`/`ehr_id_from_predicate` in `openehr-store::aql`, refusing every other `FROM` shape by name |
| `P6.22` `WHERE` limited to `Compare`/`And`/`Or`/`Not` over scalar leaves; no match is `false`, an ambiguous or non-scalar match aborts the query | • | `check_expr` and `resolve_scalar`; all six operators plus `AND`/`OR`/`NOT`; owner-crate tests prove integer/real numeric comparison and that different scalar families cannot compare equal or satisfy an ordering predicate (`D-18`); the live suite also covers a stale/deleted archetype-index candidate. The HTTP test `a_large_integer_query_parameter_cannot_match_its_rounded_neighbor` verifies rejection of an out-of-range binding and its access record |
| `P6.23` `SELECT`/`ORDER BY` limited the same way; `LIMIT` required | • | the same shape checks and a missing-`LIMIT` refusal test. `run_aql` checks ascending and descending mixed-family pages (owner store, SQLite, and live PostgreSQL, 2026-11-28). `order_by_scalar_families_and_numeric_ties_are_consistent` checks pairwise order, including signed zeros and NaNs |
| `P6.24` every other construct refused by name before any store is queried | • | `DISTINCT`, `TOP`, a second `CONTAINS` level, a function call, `EXISTS`, `MATCHES`, an unrooted path, a predicate on a path's root alias, a `VERSION` class — each its own `StoreError::AqlUnsupported` (`aql::tests::every_unsupported_query_shape_is_refused_by_name_in_the_owner_crate`). `aql::tests::missing_where_parameters_are_refused_before_the_index_is_read` checks missing bindings with empty and populated indexes |
| `P6.27` a date or time is compared and sorted by what it means; refused where no order is established | • | `conformance::run_aql_times` on the owner store and SQLite: mixed offsets, both path spellings, `ORDER BY` both ways, and four refusals. `aql::tests::dates_and_times_compare_by_meaning_on_either_side`, `…::dates_and_times_with_no_established_order_are_never_answered`, `…::sorting_dates_and_times_is_stable_total_or_refused` (`D-57`) |
| `P6.25` a paged read is cut by the engine, in a stable order, with the true total; past the end is an empty page | ~ | SQLite and PostgreSQL override `versions_page_in` and `find_compositions_by_archetype_page` with `COUNT(*)` plus `LIMIT`/`OFFSET`, so both are bounded by construction (rows read are not measured). SQLite holds the count cursor open through the page read. The SQLite concurrency tests `history_page_and_total_share_a_snapshot` and `search_page_and_total_share_a_snapshot` commit through a second connection after the count and verify both reads. PostgreSQL reads the count and page in one read-only `REPEATABLE READ` transaction. `conformance::run_paging` holds every engine to the unpaged answer, on the owner store, SQLite and PostgreSQL (live, 2026-11-27, 28/28; a negative control shifting PostgreSQL's `OFFSET` by one fails `a_page_matches_the_whole`). `openehr-axa` history and search use them |
| `P6.26` the AQL executor bounds its own work: candidates counted before any content is read, refused by name above a stated budget, never answered from a subset | • | `aql::execute_with_budget` and `DEFAULT_CANDIDATE_BUDGET` (10 000 index rows, chosen, not measured). The owner-crate test asserts the refusal names both numbers, happens with **zero** content reads, and that the budget is inclusive; all 11 mutants are caught. `openehr-axa` maps the refusal to `400`. Counting is bounded only where the engine pages in SQL (`P6.25`: SQLite) |
| `S1.13` `openehr-sqlite` pins its engine rather than discovering it | • | the `bundled` `rusqlite` feature (`Cargo.toml`) |

## Service requirements

`openehr-axa` only. It sits **outside the conformance ladder** — every rung
there is defined by DDL, a `Store`, or a database server (`W0.32`) — so it
states evidence and takes no level. Nothing here is published.

| Requirement | Status | Note |
| --- | :-: | --- |
| `S1.20` deleted is `410`, never-existed is `404` | • | `tests/http.rs`, mutation-checked |
| `S1.22` the server creates an `EHR` as ITS-REST defines it: minted or named id, first `EHR_STATUS` committed by the verified caller in its own contribution | • | One change (`H5.23`, `D-33` fixed): an engine failure part-way answers `5xx` and leaves no record. `tests/http.rs`: `POST` mints the id and commits the default status, read back at once with the caller as committer. `PUT` creates the named record once (`409` after), with the status supplied. A malformed body is `400`, an invalid status `422`, and neither leaves a record. The grant rules are in the route test. Run 3 against EHRbase 2.38.0 (`conformance-runs.md`): 9/9 on both |
| `S1.23` ITS-REST routes answer with the resource, the version in `ETag`/`Location`; own routes keep the version view; a minimal status without `archetype_details` stays refused | • | `tests/http.rs`: status read and vread are the `EHR_STATUS`; the composition read is the `COMPOSITION`, with its `Location` readable by version id; a deletion by version id is `410`; a commit answers with the `COMPOSITION`. Run 3: 9/9 on both (`D-31` fixed, `D-32` closed by decision) |
| `O10.22` a network engine's TLS client prefers `X25519MLKEM768` from its own provider, keeps classical groups, pins no list | • | `openehr-postgresql` (`D-35`). `verify-store.sh`, PostgreSQL 18, 2026-12-04: the main server's `ssl_groups` is the hybrid alone and the suite connects; a client without the hybrid is refused there; a server on the default groups is still reached. Unit test: the hybrid is first in the provider's list. **The negotiated group of a live connection is not recorded** (`D-36`) |
| `O10.23` a SQLite connection waits for a lock before reporting busy | • | `rusqlite`'s five-second default, set again by `SqliteStore::open`; `read_only::an_inspector_waits_for_a_writer_rather_than_failing`, which fails with the timeout at zero. The five seconds themselves are not timed |
| `O10.21` a request that needs no store does not wait for store work | • | `openehr-axa`: a contended store lock is waited for in `block_in_place` (`D-34`). `tests/http.rs` `metadata_answers_while_a_store_request_waits_for_the_lock`: one worker, the lock held elsewhere, `/metadata` answers while a store request waits; it fails on the old lock. Measured with `examples/contention.rs` (`BENCHMARKS.md`) |
| `S1.24` the status's `REVISION_HISTORY`, oldest first, each item with its commit `AUDIT_DETAILS` and committer | ~ | `tests/http.rs`: a server-side create's history names the token subject, change type `249`; two versions come back oldest first; a record naming another chart's container gets `404`; the route is in the grant test (14 routes). Run 4: 10/10 on this service and EHRbase 2.38.0. **Not carried:** attestations; the description comes back as plain text |
| `S1.25` `PUT /ehr/{ehr_id}/ehr_status` commits the caller's next status version, with a precondition | • | `tests/http.rs`: `a_status_amendment_is_the_callers_next_version_and_gates_content` and `a_refused_status_amendment_writes_nothing` (`428`, `412`, `400`, `422`, `404`); the grant rules are in the route test. Not run against EHRbase |
| `S1.26` a service configured with templates reads them all before it listens, refuses a composition they do not admit with `422`, and says what was not decided | • | `openehr-axa`: `tests/startup.rs` `a_template_that_cannot_be_read_refuses_startup` runs the binary on each bad folder; `tests/http.rs` `a_composition_its_template_refuses_is_422_and_writes_nothing` and `a_commit_says_how_many_constraints_were_not_decided`. `a_configured_service_starts_and_stops_on_sigterm` starts the binary with a template. The templates in the tests are hand-written; the binary was also started by hand with one of EHRbase's (2026-12-31) |
| `S1.27` a client can list and read the templates a service holds | • | `openehr-axa` HTTP tests `the_templates_held_are_listed_with_filters`, `a_template_is_served_as_it_was_read` and `a_template_is_read_with_a_token_and_no_grant`. Not run against a client |
| `S1.28` a client can add a template to the folder a service reads, once for each id | • | `openehr-axa` HTTP tests `a_template_added_is_kept_read_again_and_held_to`, `a_template_is_added_only_as_the_claim_permits_and_only_once` and `an_id_another_process_has_added_is_not_replaced`. Not run against a client |
| `S1.29` a client can read a versioned object, its revision history and its versions as the Reference Model's classes | • | `openehr-axa` HTTP tests `a_composition_is_read_as_a_versioned_object_and_its_versions`, `an_ehr_status_is_read_as_a_versioned_object_and_its_versions` and `a_versioned_read_answers_only_for_what_the_path_names`; `controllers::versioned::tests` for every stored attribute and each column that does not decode. Not run against a client |
| `S1.30` a composition read at a time answers with the version current then | • | `openehr-axa` HTTP test `a_composition_read_at_a_time_answers_with_the_version_current_then` (`D-64`). Not run against a client |
| `S1.31` a query's `offset` and `fetch` are applied or refused | • | `openehr-axa` HTTP test `a_query_is_paged_as_the_request_asks_or_refused` (`D-65`). Not run against a client |
| `S1.32` a commit that asks for item tags is refused before anything is written | • | `openehr-axa` HTTP test `a_commit_that_asks_for_item_tags_is_refused_and_writes_nothing` (`D-66`). Not run against a client |
| `PR12.13` verifies an assertion, does not authenticate | • | relying party; no credential is held |
| `PR12.14` PASETO `v4.public`, never JWT | • | a `v4.local` token offered as `v4.public` is refused |
| `PR12.15` verification key only, no signing path | • | by construction; no secret key is loaded |
| `PR12.16` refuses to start with no verification key | • | observed by hand, and the verifier is built before the store |
| `PR12.17` no non-expiring token; audience may be bound | • | Expiry and audience checks are tested with explicit verifier settings, and since 2026-11-26 also through `PasetoVerifier::from_lookup`: a configured audience stays enforced, and the Compose empty default is unset (`D-30`, `PR12.24`) |
| `PR12.24` protection settings fail closed and the writable SQLite store requires a file path | • | `openehr_axa::settings` unit tests, verifier and access-log readers. `openehr-axa/tests/startup.rs` runs the binary (empty log path, non-Unicode audience and SQLite memory URIs exit non-zero), with a negative control. `openehr-server/tests/binary.rs` checks URI refusal in preflight (`D-60`). **Compose stack not run** |
| `PR12.27` a request body that cannot be read is answered with the kind of failure, the line and column, and the name of a missing attribute, and none of what it holds | • | `openehr-axa` HTTP tests `a_body_that_cannot_be_read_is_answered_with_where_and_why`, on every route that takes a body, and `a_body_that_does_not_deserialize_is_refused_without_quoting_it` |
| `PR12.28` a template is added only for a token whose claim permits it, and the addition is recorded first | • | `openehr-axa` HTTP tests `a_template_is_added_only_as_the_claim_permits_and_only_once` and `adding_a_template_is_recorded_before_it_is_kept`; `openehr_axa::authz::may_add_templates` |
| `PR12.26` a request naming a member or query parameter twice is refused | • | `openehr-axa` HTTP test `a_query_parameter_named_twice_is_refused`; the typed bodies refuse through `lib:J9.16` and serde's derived readers, not tested route by route |
| `PR12.25` the committer of every version and contribution is stored whole and readable back | • | schema 6 `audit_committer_json`; the version view returns `committer`. HTTP tests `a_stored_committer_that_does_not_decode_is_500_and_quotes_nothing` and `a_stored_committer_keeps_its_explicit_party_class` cover damaged and tagged stored parties. `openehr-sqlite/tests/attribution.rs`: two same-named clinicians are distinct after a restart, on versions and contributions (`D-22`). PostgreSQL: passed live 2026-11-27 (`verify-store.sh`, 28/28) |
| `PR12.18` access is the issuer's per-record, per-action grants, enforced before the store, denied by default, nothing inferred (amended 2026-11-26) | • | `openehr_axa::authz` (`openehr_grants`, `read`/`write`, `"*"`). `every_clinical_route_refuses_what_the_grants_do_not_cover` is derived from the mounted-route list (12 routes). For each, no grants, another EHR's grant, or the other action gets `403`, and the right grant passes; a negative control (check removed from `history`) fails it. Also tested: the same `403` for an existing and an absent record; denied reads recorded `denied`; a malformed claim `401`; a `roles` claim grants nothing. **Through the real ingress, 2026-11-27:** `openehr-axa/tests/ingress.rs` (`#[ignore]`d, needs podman) builds the image, starts `compose.yaml` with its own key and auditing on, and checks over the published port: create needs `write`, and a read is refused (`403`) without `read`, with another record's grant, with no grants, and for an absent record. AQL needs `read` on the record it resolves to. The access log on the data volume holds the 5 denials and 2 reads, and no content |
| `PR12.19` committer must be the verified caller | • | Composition writes and, since 2026-11-26, contribution creation compare subject and committer with the same `check_committer` (`D-25`): `403` for someone else, `422` for no identifier, nothing written |
| `PR12.21` no header may stand in for a token | • | spoofed identity headers, alone and alongside a token; mutation-checked |
| `PR12.5`, `PR12.6` read auditing, durability stated | • | The configured recorder flushes before release and refuses on write failure. An empty or unreadable log setting refuses startup rather than turning recording off (`PR12.24`, `D-30`, fixed 2026-11-26) |
| `PR12.22` an access record names ids, never content | • | the response carries the composition, the log does not |
| `PR12.23` a failed read is recorded, distinguishably | • | Outcomes `ok`, `not_found`, `gone`, `refused` and `error` are derived from the response about to be sent (`controllers::recorded`). A refused page, a missing parent `EHR`, and an unreadable document are each recorded as what the caller got (`D-28`, `D-29`). Authenticated requests with a missing search filter or malformed page count each record one refusal (`openehr-axa/tests/http.rs`) |
| `PR12.20` a token is not an audit trail | • | auditing is opt-in and `/metadata` says which |
| `H5.15` update requires a precondition; `412` not `409` | • | Stale, absent, and wildcard preconditions are tested. Since 2026-11-26 the submitted version must also be for the URL's container and replace the `If-Match` version (`H5.21`, `D-24`) |
| `H5.16` both `W/"uid"` and the bare uid accepted | • | |
| `PR12.12` tamper detection | — | the store's, not the service's |
| `S1.19` a service crate implements no clinical behaviour | ? | no controller calls `validate()` or any store-internal check directly (`openehr-axa/src/controllers/`) — true by absence, and an absence is not what a test demonstrates |

## Cross-cutting

| Requirement | Status | Note |
| --- | :-: | --- |
| `X15.15` no two dialects emit the same DDL | • | all six compared |
| `X15.16` the comparison's coverage is asserted | • | Dialect names compared with engine workspaces discovered by DDL example |
| `X15.19` types that differ in reality differ in code | • | booleans ≥ 4 spellings, JSON ≥ 3 |
| `X15.10` SQLite and PostgreSQL agree on logical content | • | `cross_engine` in `openehr-sqlite`, against a live PostgreSQL 18 (local run 2026-12-07; a CI step since): the same history gives the same rows in every content table, and each store reads the other's. One history, not every shape of one |
| `X15.11` one engine's chain verifies on the other | ~ | the same test, for the unkeyed chain both ways. Neither store signs an entry, so verification with shared key material has nothing to run over |
| `T11.9` fuzzing, run not merely committed | ~ | 24 targets across 8 fuzz crates, seeded, in CI on every push; the seed corpora are themselves checked (`W0.30`, **W-15**). The library parsers and the AQL executor each have a target (**D-51**); `openehr-axa`'s request handling was not surveyed |
| `M3.22` schema declared once | • | |
| `M3.23` foreign keys point backwards only | • | |
| `M3.27` every `_text` has a nullable `_utc` partner | • | asserted over the whole schema |
| `M3.30` `ColTy` not `non_exhaustive`, no wildcard arms | • | by construction |
| `P6.18` no index over a column an engine cannot search | • | schema test; refuses `LongText`/`Json`, and a new `ColTy` fails to compile |
| `P6.13` every index records the query it exists for | • | schema test over `Index::note` |
| `W16.19` one licence expression, one licence file | • | checked in CI |
| `W16.15` `repository` names the real repository | ~ | correct since 0.1.1 and in the current 0.2.0; `openehr` **0.1.0 is published with the wrong one and is immutable** (**W-03**) |
| `S1.1` one engine-agnostic storage model | • | schema, projection, commit rules, and the conformance suite all live in `openehr-store`, unduplicated; `layering` CI job keeps the six dialect crates and `openehr-sqlite` depending on it rather than reimplementing it |
| `S1.2` targets RM 1.1.0, matching `openehr` | • | inherited from `openehr` (`lib:S1.16`); `Cargo.toml`'s version dependency is what would break first if the two drifted |
| `S1.3` stores every class `openehr` models, without loss | • | `R4.2`'s lossless round-trip, including the four `VERSION`/`AUDIT_DETAILS` attributes `D-07` found dropped |
| `S1.5` no per-attribute shredding | • | six tables total (`M3.21`), none per-attribute; archetyped content stays in `data_json` (`M3.43`) |
| `S1.6` *(amended 2026-09-13)* `AQL` execution limited to the bounded subset `P6.20`–`P6.24` state, refusing every other construct by name | • | `openehr_store::aql::execute`; `conformance::run_aql` covers a plain query, `WHERE`, `LIMIT`/`OFFSET`, a missing-`LIMIT` refusal, and a two-level `CONTAINS` refusal, run against both `openehr-sqlite` and `openehr-postgresql` — see `P6.20`–`P6.24` below for the subset itself |
| `S1.7` no HTTP dependency or server in the core | ~ | `scripts/check-docs.py` `check_core_has_no_service_dependencies`: no web framework, HTTP client or server, or async runtime in the direct `[dependencies]` of `openehr`, `openehr-store` or the six engine crates (shown failing 2026-12-14 on `tokio` added to `openehr-mysql`). **Partial:** transitive dependencies are not read by the script. `openehr-postgresql`'s `postgres` client brings tokio transitively; that is declared as `M14.2` in its annex (`db:D-52`, fixed 2026-12-16), and `cargo tree -e normal -i tokio` finds it in no other core crate (checked by hand 2026-12-16). `openehr-axa` is the stated exception |
| `S1.8` the core does not authenticate or authorize | ? | no credential, key, or principal type anywhere in the core; `openehr-axa` verifies without authenticating (`PR12.13`–`PR12.15`, service table), which is a different crate |
| `S1.9` no terminology resolution, unit conversion, or timing interpretation | ? | inherited exclusion from `openehr` (`lib:S1.8`–`lib:S1.10`); unchecked at this layer specifically |
| `S1.10` no encryption at rest or key management | ? | no such code exists in the core; both belong to the deployment and the engine |
| `S1.11` an unimplemented operation returns `StoreError::Unsupported`, never a default | ? | the variant exists with exactly this shape (`engine`, `what`, `spec_ref`) but is constructed nowhere in the tree — no engine crate below Store level implements enough of `Store` to reach it yet |
| `S1.12` no engine below Store level ships a partial `Store` | • | `check_core_has_no_service_dependencies` fails when a crate below Store (per this matrix's levels) has an `impl … Store for` anywhere in `src/` (shown failing 2026-12-14). *Corrected:* this said only `openehr-sqlite` implements `Store`; `openehr-postgresql` has since 2026-09-12, at Verified |
| `S1.21` sections 7 and 8 stay retired | — | a statement about which specification sections are active, not a claim about this crate's code |
| `M3.21` five data tables plus one metadata table, no more without an amendment | • | `openehr-store` `schema::tests::the_schema_has_exactly_the_tables_m3_21_names` pins the six names in order; a seventh fails, naming the requirement to amend first |
| `M3.24` an instant is stored as two columns | • | `every_instant_has_a_derived_partner_and_the_partner_is_nullable` (`openehr-store/src/schema.rs`), the same test `M3.27` cites |
| `M3.25` the `_text` column is authoritative on read | • | `R4.2`'s round-trip returns the exact lexical form from `_text`; `_utc` is a different, non-lexical type, so there is no path by which a read could take the value from it instead |
| `M3.26` `_utc` is nullable, `NULL` when unestablished | • | the same schema test as `M3.24`/`M3.27` |
| `M3.38` a store error never echoes stored content | • | `openehr-store` `error::tests::a_json_failure_never_echoes_the_stored_value`: a stored row that does not read back yields its failure's kind and position, never `serde_json`'s quoted value, and exposes no `source()` that would. *Corrected 2026-12-14:* this said true by construction; `StoreError::Json` echoed the stored value (`db:D-54`) |
| `C0.1` RFC 2119 keywords, normative only when capitalized | — | a convention for reading this specification, not a claim about any crate's code |
| `C0.2` unmarked prose is rationale, not an obligation | — | same — a reading convention |
| `C0.3` examples/numbers in rationale are illustrative; the requirement governs on conflict | — | same |
| `C0.4` every requirement id follows `<prefix><section>.<ordinal>[<suffix>]` | ~ | `scripts/check-docs.py` `check_requirement_id_form`: every id-shaped bold bullet in a numbered section or dialect annex has the form (259 today; shown failing 2026-12-14 on an injected `M3x`). **Partial:** `search-adjuncts.md` is normative and numbers its requirements `AD1`–`AD20`, without a section — `db:D-53`, open. *Corrected:* this said the form held for every id in the directory |
| `C0.5` ids are stable and never reused | ~ | **Never reused** is checked: `scripts/check-docs.py` `check_requirement_ids_unique` fails when a requirement id is defined twice in `spec/databases/` or a dialect departure `M14.x` twice across the annexes, which allocate from one sequence (232 ids, 7 departures; shown failing 2026-12-14 on a second `M14.1`). **Stable** — never renumbered — needs history and stays a discipline. `M14.9`–`M14.16` were never allocated: skipped numbers, not reuses. A citation in a specification of an id nothing defines fails `check_cited_ids_exist` (`W-45`, 2027-01-02; shown failing on `M14.9`) |
| `C0.6` section gaps 7, 8, 14 are deliberate, not renumbered | • | `spec/databases/` has no `07-*.md`, `08-*.md`, or `14-*.md` — directly checkable by listing the directory |
| `C0.7` ids in this directory are scoped to it; `openehr/spec/` allocates the same prefixes with different meanings | • | `scripts/check-docs.py` `check_ambiguous_ids_qualified`: an id both trees define (47 today) cited bare in a document the two share — `CLAUDE.md`, `AGENTS.md`, `README.md`, `RFC.md`, `INSTALL.md`, `CONTRIBUTING.md`, `agents/` — fails, naming `lib:` and `db:`. It found 23 such citations on 2026-12-14, each qualified by its meaning, and was shown failing on an injected bare `S1.4` |
| `C0.8` the four-level ladder | • | this file's own "Conformance levels" table, above, is the ladder — `check-docs.py`'s "every conformance level restated in the tree matches conformance-matrix.md" |
| `C0.9` a crate states its level in its README and crate docs | • | same `check-docs.py` check |
| `C0.10` a level's evidence MUST come from the crate's own engine | • | the `schema` CI job runs each of the five dialects against its own server, separately — the exact fix for `W-01`, the finding this requirement's own rationale names |
| `C0.11` docs MUST NOT describe a capability above the crate's level | • | same `check-docs.py` check as `C0.9` |
| `C0.12` Schema's "with a row present" clause | • | `verify-schema.sh` inserts a row into `openehr_version` before testing `UPDATE`/`DELETE` refusal, every dialect, every run |
| `C0.13` a level is present-tense; Verified needs CI green on `main` | • | this file's own "Conformance levels" section, above, cites the specific green run for each claim |
| `C0.14` a departure is a numbered `M14.x` requirement in the crate's dialect annex | • | all six annexes carry at least one `M14.x` entry |
| `C0.15` a departure MUST NOT weaken an engine-independent invariant | ? | a review-time judgement on any new departure; true of the six that exist today, not machine-enforced |
| `C0.16` an undeclared departure is a defect, not retroactively an amendment | — | a definitional/classification rule for how findings are written up, not a claim about code |
| `C0.17` prose describing an engine is not itself a departure | — | same — definitional |
| `C0.18` a specification change is one copy, one commit | • | `check-docs.py`'s shared-block check (`4 shared blocks match their 1 owners`) is the general enforcement this requirement asks for |
| `C0.19` a new requirement takes the next unused ordinal, never inserted mid-sequence | ? | followed throughout this session's own batch of additions; a discipline, not a script |
| `C0.21` a silent amendment is forbidden; the commit states which crate's behaviour drove it | — | a commit-message discipline, not a property of the code or the document at rest |
| `C0.22` every amendment is checked against the matrix and `audit.md` | — | same — an editorial-process rule |
| `W16.1` twenty-two crates, eight published, fourteen not | • | `check-docs.py`'s own derived counts: `crates=22`, `published=8`, `unpublished=14` |
| `W16.2` an engine crate's name matches the engine it targets | • | `X15.15`'s cross-dialect DDL comparison is the mechanism that would catch a violation of this shape — it is how `W-01` (`openehr-mariadb` emitting `openehr-mysql`'s DDL under its own name) was found |
| `W16.3` a crate's description names its engine and does not overclaim | • | `scripts/check-docs.py` `check_crate_descriptions`: each engine crate's description names its engine; one below Store (per this matrix's levels) says "schema" and never "store"; a store crate says "store". Shown failing 2026-12-14 on an `openehr-mysql` description naming MariaDB and claiming a store |
| `W16.4` a crate declares only the drivers it uses | • | `scripts/check-docs.py` `check_driver_dependencies`: a Dialect- or Schema-level crate (per this matrix's levels) declaring a known database client in `[dependencies]` fails, and so does a store crate declaring one nothing in its `src/` uses; both directions shown failing 2026-12-14 (`sqlx` added to `openehr-mysql`, an unused `duckdb` to `openehr-sqlite`) |
| `W16.5` normative text lives in `spec/` once; an engine crate's `spec/` holds only its dialect annex | • | every engine crate's `spec/` directory holds exactly one `14-<engine>-dialect.md` and nothing else |
| `W16.6` CI verifies no two dialects emit the same DDL, covering every engine | • | `X15.15`/`X15.16`, above — the same rows, the same evidence |
| `W16.7` a shared-behaviour change is one edit in `openehr-store`, not reproduced in engine crates | ? | true by inspection — no commit-rule or projection logic is duplicated in any dialect crate — not actively tested for regression |
| `W16.8` no documentation is text-substituted from another crate | ? | the one known violation (`W-01`) is fixed; nothing automated guards against a recurrence beyond review |
| `W16.9` a documentation code example runs, and CI runs it | • | the `examples` job, plus every rustdoc example being compiled and run as a doctest |
| `W16.10` a measured number names what measured it and when | ? | true of the numbers checked this session (`BENCHMARKS.md`'s convention) — no script scans the whole tree for an unattributed measured number |
| `W16.11` crates may version independently; they currently share one version | • | `check-docs.py`: "versions agree: live 0.9.0 everywhere" — found and fixed in passing while assessing this row: the requirement's own rationale said `0.2.0`, six releases stale (`16-repository-and-release.md`) |
| `W16.12` a changelog describes the crate it sits in | ~ | `CHANGELOG.md` exists (found and fixed in passing: the requirement's own text said "no crate here has one yet") but covers the eight published crates as a declared set, not strictly one crate each — not a substitution, but not literally this requirement's own words either |
| `W16.13` pre-publish: tests and lints pass, the package is clean, every linked file ships | • | `agents/publishing.md`'s documented `cargo publish --dry-run` and `cargo package --list` checklist, followed for every release recorded there |
| `W16.14` a crate is not published above its level, and says which level | • | the same `check-docs.py` level-consistency check as `C0.9`/`C0.11`, applied to the eight published crates specifically |
| `W16.16` every crate is its own Cargo workspace | • | confirmed for all eighteen crates' `Cargo.toml` while assessing this row |
| `W16.17` a sibling dependency's declared version matches the sibling's actual version | • | `check-docs.py`: "versions agree... manifests and inter-crate pins included" |
| `W16.18` no crate is published while a finding against its claims is open | • | `agents/publishing.md`'s documented checklist checks this explicitly before every release |
| `W16.20` a behaviour change bumps the incompatible version, never a patch | ? | followed in practice — 0.9.0's own two breaking changes bumped minor, not patch, per `CLAUDE.md`'s own dated account — no automated semver-diff check enforces it |
| `T11.8` an audit test asserts committing-system/change-type AND database-enforced append-only | ~ | append-only: • on all six dialects (`M3.17`, per-engine). Tamper evidence: truncation-under-checkpoint and content-verification are tested (`M3.16`, `M3.16c`, `M3.16d`); key-rotation additivity is not, at this layer (`db:D-13`) |
| `T11.10` a test proven to fail without its fix | • | `cargo mutants --in-diff`, the `mutants` CI job — the continuous, automated form of exactly this check |
| `T11.11` a regression pinned by the narrowest assertion that catches it | ? | followed throughout this session's own additions (exact values and named sets, not thresholds) — a style discipline, not machine-enforced |
| `T11.12` coverage does not degrade silently; a skip that checks nothing fails | • | the `verify` task's own behaviour: "exits non-zero when the history is not intact, including when it verified nothing" (`openehr-axa/README.md`) |
| `T11.13` a self-skipping test is not the sole evidence for a level | • | `C0.8`'s own ladder, above — Schema and above require a CI job that fails, not skips, without the engine |
| `T11.14` an `#[ignore]`d test has a matrix entry | • | Every ignored test needs a live server, says which in its `#[ignore = "…"]`, and runs in CI. `openehr-postgresql/tests/store.rs`, `openehr-postgresql/tests/tls.rs`, `openehr-postgresql/tests/concurrency.rs`, `openehr-postgresql/tests/event_context.rs`, `openehr-postgresql/tests/faults.rs`, `openehr-postgresql/tests/lost_connection.rs`, `openehr-postgresql/tests/restore_drill.rs`, `openehr-postgresql/tests/tamper.rs` and `openehr-postgresql/src/store.rs` (its error classifiers, against server-raised errors) run in `scripts/verify-store.sh` with `--ignored` (the `schema` job's `postgresql` leg). `openehr-sqlite/tests/cross_engine.rs` runs in that leg's "Compare the SQLite and PostgreSQL stores" step. `scripts/check-docs.py` `check_ignored_tests_are_tracked` fails on a file with an `#[ignore]` this row does not name, or an ignore without a reason. *Corrected 2026-12-14:* this said no database test was ignored |
| `T11.15` every dialect has golden DDL tests | • | the same `tests/ddl.rs` evidence as `G2.9`, above |
| `T11.16` every dialect is checked by `conformance::check_dialect` | • | the same mechanism `M3.36`'s own row cites |
| `T11.17` every dialect compared against every other, coverage asserted | • | `X15.15`/`X15.16`, above — the same rows |
| `T11.18` a golden test names the specific spellings that would indicate a copy | • | `X15.18`'s own row: compared against the nearest neighbour specifically, the shape that would have caught `W-01` |
| `T11.19` the CI check invokes the same script a contributor runs locally | • | `verify-schema.sh`, invoked identically by `ci.yml` and by a contributor's own terminal — stated as a principle in both places |
| `T11.20` a guard over a list asserts the list's completeness | • | the same `X15.16` row |
| `T11.21` a documentation example is compiled and run | • | the same `W16.9` row |
| `O10.2` no stored content in a log line | • | `openehr-store`/`openehr-sqlite` emit no log line at all — no `tracing`, `log`, `println!`, or `eprintln!` anywhere in either crate, confirmed exhaustively |
| `O10.4` `install()` is idempotent | • | the same `G2.13` evidence (declared per statement kind); `verify-schema.sh` runs every dialect's DDL twice and requires the second run clean |
| `O10.4a` a recompute path for the one derived value, `…_utc` | — | the requirement's own text: *(amended — not applicable)* — no migration machinery exists to need one, and the projection already recomputes `…_utc` from `…_text` |
| `O10.6` no bespoke backup format | ~ | SQLite: `openehr-sqlite/tests/restore_drill.rs` backs up with the engine's own `VACUUM INTO` while the store is open, restores it read-only, and verifies it (2026-11-26). PostgreSQL: `pg_dump -Fc` and `pg_restore` (2026-11-27), plus `pg_basebackup` and archived WAL in `tests/restore_drill.rs` (2026-12-29). No bespoke format exists, but nothing guards against one being added |
| `O10.7` the database connection is encrypted unless in-process | • | PostgreSQL's public connector forces verified TLS; a live plaintext-only PostgreSQL 18 server is refused (`D-15`). SQLite runs in process. |
| `O10.10` a release ships supply-chain evidence | • | the `supply-chain` CI job (`cargo deny check`, `cargo audit`, all twenty-two crates) plus `Cargo.lock` committed in every one |
| `O10.11` a published version matches the source that claims it | • | `agents/publishing.md`'s documented process tags the release as part of publishing, from the exact commit, not after it |
| `O10.12` a contributor's local check and CI run the same script | • | the same `T11.19` row — this requirement's own text cites it |
| `O10.13` no bound parameter logged at a level a production deployment would enable | • | the same zero-logging evidence as `O10.2` |
| `O10.18` a network driver documents TLS and verifies the connection by default | • | `PostgresqlStore::connect` uses platform roots and `connect_with_ca` replaces them with an explicit PEM CA. Live tests accept the trusted configured name and reject a wrong name, unrelated issuer, and plaintext fallback (`D-15`). |
| `PR12.8` the trust boundary is stated plainly: this layer does not authenticate | • | `openehr-axa/src/auth.rs`'s own module doc cites this requirement by number: "the practical consequence is that `db:PR12.8` still holds" |
| `PR12.11` append-only is not tamper evidence, and documentation must not conflate them | • | `PHI.md`'s own text draws exactly this distinction, citing `db:PR12.11` by number |
| `X15.1` the portable core exists in exactly one crate, not copied | • | the same `S1.1` evidence — `openehr-store` is the one crate; the `layering` job keeps it that way |
| `X15.2` canonical form is computed in Rust, one shared function, never delegated to the database | • | the same `R4.11` evidence: shared `to_canonical_string` |
| `X15.3` table and index names are identical on every engine | • | names come from `openehr-store::schema`'s one declaration (`M3.22`); a dialect's `col_sql`/`quote` affect spelling, never naming |
| `X15.7` a departure cites the core requirement by number and states what holds instead | • | the same `C0.14` evidence — read directly while investigating `db:D-13`'s `M14.8`: every annex entry names its number and states the replacement |
| `X15.8` an annex does not restate core requirements it does not change | • | the same `W16.5` evidence — every engine crate's `spec/` holds exactly its own dialect annex |
| `X15.12` a cross-engine test exists for whatever can be compared without two stores | • | this requirement's own text names `X15.15`/`X15.19`'s own tests as exactly that test |
| `X15.13` a dialect owns exactly `col_sql`, `quote`, `placeholder`, `append_only_sql`, plus idempotence, `guard`, `terminator` | • | the `Dialect` trait's own method list (`openehr-store/src/dialect.rs`) — structurally cannot own more |
| `X15.14` a dialect does not own the schema | • | the same `M3.22` evidence |
| `X15.17` a new engine crate is not created by copying an existing one | ? | true today, after `W-01`'s fix (`openehr-mariadb` rewritten from the `Dialect` trait) — a process discipline, nothing machine-enforced against a future copy |
| `X15.20` the projection is one shared function | • | the same `M3.35` evidence |
| `P6.10` the queryable surface is the index, nothing else | • | the same test pins every index over every table (seven, by table, name and columns); a path or structural index over content cannot be added without it failing |
| `P6.16` every search target declares its kind (identity, prefix, range, membership, containment) | ✗ | `search-adjuncts.md`'s `AD1`–`AD2` define the framework, but no declaration exists for any of the seven real indexed columns `P6.4` names — written in advance of the columns it would apply to, not yet applied to them |
| `P6.17` where an engine cannot serve a target's kind, the dialect emits the required adjuncts | ? | vacuous today — `P6.18` already establishes no target currently needs one; nothing exercises the obligation this binds |
| `P6.19` the canonical JSON column gets no structural or path index | • | the same `P6.18` evidence — `Json`/`LongText` cannot be indexed at all, structurally, so neither can be given a path index specifically |

## Not implemented in the store

Specified, and absent **from `openehr-store` and its engines**. A requirement
satisfied by `openehr-axa` above them can still appear here — `PR12.5` does —
because a program embedding the store directly gets the store's behaviour and
not the service's.

Listed so the gap is visible rather than inferred from silence (`W0.4`).

| Requirement | Subject | Note |
| --- | --- | --- |

| `M3.18` | GDPR Art. 17 erasure | no erasure operation |
| `PR12.5`, `PR12.6` | read auditing **in the store** | `openehr-axa` records reads above it (see the service table); a program embedding `openehr-store` directly still records none, which is the case `PR12.5` was written for |
| `O10.14` | schema migration | no migration mechanism, and none before 1.0 by decision. The applied version **is** recorded — see `O10.15` above |
| `P6.7` | bounded result sets **in the store** | Partly closed 2026-11-26: paged history and archetype search exist (`P6.25`), cut in SQL by SQLite and PostgreSQL. Still unbounded: `all_versions`/`find_compositions_by_archetype` themselves (by name, as `P6.7` allows). The AQL executor is bounded by a refusal above its work budget (`P6.26`) |


| `T11.7` | redaction test over emitted logs | |

## How to read this file

1. Find the crate you are deploying, not the reference one. A requirement
   verified against SQLite is not thereby verified against Oracle.
2. Treat **?** as unverified. It is recorded rather than promoted precisely
   because promoting it is the failure this repository has committed most often.
3. Check [`spec/audit.md`](../audit.md) for open findings before trusting any
   row.

The single most useful line here, current as of 2026-09-06: **every engine
crate has now had a statement parsed by the engine it names.** Of the five
that reached Schema by an actual live run rather than by import (`sqlite`'s
own history is `W-02`'s), four were found wrong at Dialect level the moment a
real server saw their DDL — PostgreSQL and MySQL (`A-13`, `A-14`, `A-15`),
MariaDB (emitting another engine's script entirely, `W-01`), and SQL Server
(`D-12`: `append_only_sql`'s `CREATE TRIGGER` shared a batch with everything
before it, which the engine refuses outright). **`openehr-oracle` is the one
exception**: its DDL held up on first real contact, and the seven-round arc
that got `openehr-mssql` to Schema found six of its seven real bugs in
`verify-schema.sh` itself, not in the dialect — two `set -eu` bugs that
swallowed the actual error, two different readiness-race diagnoses, a
host/container filesystem-boundary mistake in how the script delivered SQL to
`sqlcmd`, and a display artifact (`sqlcmd`'s own column padding) that could
have hidden a real difference behind a byte-exactness check that looked
green. The count to carry into any future promotion: **five defects found by
running DDL against a real server, one dialect that had none.**

---

Part of the [openEHR persistence specification](index.md).
