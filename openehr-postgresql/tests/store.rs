//! The shared conformance suite, run against a real `PostgreSQL` server.
//!
//! `#[ignore]`d, because — unlike `SqliteStore`, embedded and needing
//! nothing else — this needs a real server to connect to. Provisioning one
//! is `openehr-postgresql/scripts/verify-store.sh`, which stands up
//! `postgres:18-alpine` in a container with its port published to the host
//! (unlike `openehr-store/scripts/verify-schema.sh`'s own container, reached
//! only via `podman exec` from inside the container's own namespace — a real
//! client, not a shell, needs a real address), sets `OPENEHR_POSTGRESQL_URL`,
//! and tears the container down after:
//!
//! ```sh
//! sh openehr-postgresql/scripts/verify-store.sh
//! # or, against a server already running:
//! OPENEHR_POSTGRESQL_URL="host=127.0.0.1 port=5432 user=postgres password=... dbname=openehr" \
//!   cargo test -- --ignored
//! ```

use openehr::base::HierObjectId;
use openehr::rm::common::{AuditDetails, Contribution, PartyIdentified, PartyProxy, Version};
use openehr::rm::data_types::{DvDateTime, DvIdentifier};
use openehr::rm::ehr::Composition;
use openehr::terminology::audit_change_type;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Store as _, conformance};

fn connect() -> PostgresqlStore {
    let params = std::env::var("OPENEHR_POSTGRESQL_URL").expect(
        "set OPENEHR_POSTGRESQL_URL to a postgres connection string, or run \
         sh openehr-postgresql/scripts/verify-store.sh, which does both",
    );
    let ca = std::fs::read(
        std::env::var("OPENEHR_POSTGRESQL_CA")
            .expect("set OPENEHR_POSTGRESQL_CA or run verify-store.sh"),
    )
    .expect("read test CA");
    PostgresqlStore::connect_with_ca(&params, &ca).expect("verified TLS connect")
}

/// Drops every table this crate's own DDL creates, so each test starts from
/// the schema being absent rather than from whatever the previous test left
/// — the same "fresh database" precondition `SqliteStore`'s own tests get
/// for free from `SqliteStore::in_memory()`, since nothing here can open a
/// throwaway database per test the way an in-memory `SQLite` file can.
fn reset(store: &mut PostgresqlStore) {
    store
        .client()
        .batch_execute(
            "DROP TABLE IF EXISTS openehr_composition_index, openehr_version, \
             openehr_versioned_object, openehr_contribution, openehr_ehr, \
             openehr_schema_version CASCADE",
        )
        .expect("reset");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn historical_reads_preserve_fractional_commit_times() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_fractional_history(&mut store).expect("historical reads");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_as_of_read_waits_for_a_partial_commit_time_to_pass() {
    // `lib:A-166`.
    let mut store = connect();
    reset(&mut store);
    conformance::run_partial_history(&mut store).expect("partial commit times");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn aql_compares_times_as_instants() {
    // `db:P6.27`, `db:D-57`.
    let mut store = connect();
    reset(&mut store);
    conformance::run_aql_times(&mut store).expect("AQL times suite");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn validation_uses_the_compositions_declared_language_before_commit() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_language_validation(&mut store).expect("language-aware validation");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_shared_suite_passes_against_a_real_database() {
    let mut store = connect();
    reset(&mut store);
    conformance::run(&mut store).expect("conformance suite");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_ehr_status_suite_passes_against_a_real_database() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_ehr_status(&mut store).expect("EHR_STATUS conformance suite");
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_is_modifiable_gate_suite_passes_against_a_real_database() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_is_modifiable_gate(&mut store).expect("is_modifiable gate conformance suite");
}

/// The bounded AQL executor (`db:P6.20`–`P6.24`) is engine-agnostic — it
/// calls only `Store::find_compositions_by_archetype` and
/// `Store::get_version` — so this is the same suite `openehr-sqlite` runs,
/// proving that claim against a second, real engine rather than assuming it
/// from the fact both share one `Store` trait.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_bounded_aql_executor_passes_against_a_real_database() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_aql(&mut store).expect("AQL conformance suite");
}

/// `lib:Q12.7`: the paths openEHR's AQL examples write resolve on a
/// composition read back from a real PostgreSQL server.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_paths_openehr_writes_resolve_on_a_stored_composition() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_aql_paths(&mut store).expect("AQL paths suite");
}

/// `db:H5.18`, `db:H5.19`, `db:D-19`: the same chart-ownership suite
/// `openehr-sqlite` runs, against a real PostgreSQL server.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_record_reads_and_commits_only_its_own_containers() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_ehr_scope(&mut store).expect("EHR scope conformance suite");
}

/// `db:H5.22`, `db:D-26`: the contribution-membership suite.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_version_is_committed_only_into_its_declared_contribution() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_contribution_membership(&mut store).expect("membership suite");
}

/// `db:H5.23`, `db:D-33`: an EHR and its first status in one transaction.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_ehr_and_its_first_status_are_created_together_or_not_at_all() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_atomic_creation(&mut store).expect("atomic creation suite");
}

/// `db:H5.25`: a status amendment and its contribution in one transaction.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_status_amendment_and_its_contribution_are_one_change() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_status_amendment(&mut store).expect("status amendment suite");
}

/// `db:P6.25`: the paging suite, against `PostgresqlStore`'s own paged
/// lookups (one `REPEATABLE READ` snapshot per page).
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_page_matches_the_whole() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_paging(&mut store).expect("paging suite");
}

/// `db:H5.20`, `db:D-23`: the same status-binding suite `openehr-sqlite`
/// runs, against a real PostgreSQL server.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_record_reads_and_gates_on_only_a_status_it_owns() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_ehr_status_binding(&mut store).expect("EHR status binding suite");
}

/// `db:H5.2`, `db:D-37`: the same deletion suite `openehr-sqlite` runs.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_deletion_carries_no_content() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_deletion_content(&mut store).expect("deletion suite");
}

/// `db:H5.8`, `db:D-38`: the same append-order suite `openehr-sqlite` runs.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_accepted_successor_is_the_head() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_append_order(&mut store).expect("append order suite");
}

/// `db:H5.22`, `db:D-39`: the same identity suite `openehr-sqlite` runs.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_version_is_committed_into_the_contribution_it_names() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_contribution_identity(&mut store).expect("contribution identity suite");
}

/// `db:H5.24`, `db:D-40`: the same round-trip suite `openehr-sqlite` runs.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_accepted_ehr_reads_back_as_given() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_ehr_round_trip(&mut store).expect("EHR round trip suite");
}

/// `db:H5.13`, `lib:A-89`: the same agreement suite `openehr-sqlite` runs.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_store_and_the_library_agree_on_history() {
    let mut store = connect();
    reset(&mut store);
    conformance::run_historical_agreement(&mut store).expect("historical agreement suite");
}

/// Installing twice must be safe: a deployment runs migrations on every
/// boot. `SqliteStore`'s own suite checks this inline (`conformance::run`);
/// checked again here because `install`'s idempotence rests on
/// `CREATE TABLE IF NOT EXISTS`/`ON CONFLICT DO NOTHING`, both engine-
/// specific SQL this crate writes itself rather than inherits.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn installing_twice_is_a_no_op() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("first install");
    store.install().expect("second install must not fail");
}

/// A database installed under a different schema version is refused, not
/// half-upgraded — `SqliteStore`'s own three-state check
/// (`check_schema_version`), ported rather than assumed to behave the same
/// against a real server.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_database_from_another_schema_version_is_refused() {
    use openehr_store::StoreError;

    let mut store = connect();
    reset(&mut store);
    store.install().expect("fresh install");

    store
        .client()
        .execute("UPDATE openehr_schema_version SET version = 99", &[])
        .expect("rewrite version");

    match store.install() {
        Err(StoreError::SchemaVersionMismatch { found, expected }) => {
            assert_eq!(found, 99);
            assert_eq!(expected, openehr_store::SCHEMA_VERSION);
        }
        other => panic!("expected a version mismatch, got {other:?}"),
    }
}

/// `db:O10.15`, `db:D-47`: with more than one recorded version, the newest
/// decides, as in `openehr-sqlite`'s test of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_newest_recorded_schema_version_decides() {
    use openehr_store::StoreError;

    let current = openehr_store::SCHEMA_VERSION;
    let mut store = connect();
    reset(&mut store);
    store.install().expect("fresh install");
    let record = |version: i64| {
        format!(
            "INSERT INTO openehr_schema_version (version, applied_text, applied_utc) \
             VALUES ({version}, '1970-01-01T00:00:00Z', to_timestamp(0))"
        )
    };

    store
        .client()
        .batch_execute(&record(current - 1))
        .expect("older row");
    store.install().expect("the newest row is ours");

    store
        .client()
        .batch_execute(&record(current + 1))
        .expect("newer row");
    assert!(matches!(
        store.install(),
        Err(StoreError::SchemaVersionMismatch { found, .. }) if found == current + 1
    ));
}

/// The append-only triggers `PostgresqlDialect::append_only_sql` generates
/// actually fire against a real server — `openehr-store/scripts/
/// verify-schema.sh` already proves this at the DDL level (`RAISE
/// EXCEPTION` on `UPDATE`/`DELETE`); this proves it again through the
/// `Store`'s own write path, the shape `db:D-06`'s own concurrency test
/// cares about: a refusal a caller can tell apart from an ordinary error.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_database_itself_refuses_to_mutate_a_version() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("create ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution("22222222-3333-4444-5555-666666666666", &[1]),
        )
        .expect("contribution");
    store
        .commit_composition(
            ehr.ehr_id(),
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(1, None, 5),
                "22222222-3333-4444-5555-666666666666",
            ),
            "22222222-3333-4444-5555-666666666666",
        )
        .expect("commit");

    let update = store.client().execute(
        "UPDATE openehr_version SET lifecycle_state_code = '523'",
        &[],
    );
    assert!(update.is_err(), "an UPDATE on openehr_version succeeded");
    let delete = store.client().execute("DELETE FROM openehr_version", &[]);
    assert!(delete.is_err(), "a DELETE on openehr_version succeeded");

    let row = store
        .latest_version(&conformance::RECORD.parse().expect("literal"))
        .expect("still readable");
    assert_eq!(row.lifecycle_state_code, "532");
}

/// Fails if an invalid composition can reach storage. A store that accepted
/// one would make every later reader's `validate()` fail on data it cannot
/// fix. Ported from `openehr-sqlite`'s own test of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_invalid_composition_is_refused_before_it_is_written() {
    use openehr::rm::common::{AuditDetails, LocatableAttrs, OriginalVersion, PartyIdentified};
    use openehr::rm::data_types::{CodePhrase, DvDateTime};
    use openehr::rm::ehr::Composition;
    use openehr::terminology::{audit_change_type, composition_category, version_lifecycle_state};

    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("create ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution("22222222-3333-4444-5555-666666666666", &[1]),
        )
        .expect("contribution");

    // No `archetype_details`, so not an archetype root (`E6.6a`).
    let rootless = Composition::new(
        LocatableAttrs::named("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1").unwrap(),
        composition_category::EVENT,
        PartyIdentified::named("Dr A Nurse").unwrap().into(),
        CodePhrase::new("ISO_639-1", "en").unwrap(),
        CodePhrase::new("ISO_3166-1", "GB").unwrap(),
    )
    .unwrap();
    let owner = openehr::base::ObjectRef::new(
        "local",
        "EHR",
        openehr::base::ObjectId::HierObjectId(ehr.ehr_id().clone()),
    )
    .unwrap();
    let version = OriginalVersion::new(
        format!("{}::{}::1", conformance::RECORD, conformance::SYSTEM)
            .parse()
            .unwrap(),
        None,
        version_lifecycle_state::COMPLETE,
        Some(rootless),
        AuditDetails::new(
            conformance::SYSTEM,
            DvDateTime::new("2026-08-01T09:05:00Z").unwrap(),
            audit_change_type::CREATION,
            PartyIdentified::named("Dr A Nurse").unwrap().into(),
        )
        .unwrap(),
        owner,
    )
    .unwrap();

    let result = store.commit_composition(
        ehr.ehr_id(),
        &openehr_store::conformance::in_contribution(
            &version.into(),
            "22222222-3333-4444-5555-666666666666",
        ),
        "22222222-3333-4444-5555-666666666666",
    );
    assert!(
        matches!(result, Err(openehr_store::StoreError::Invalid(_))),
        "an invalid composition was accepted"
    );

    // And nothing was written — the refusal is before the transaction, not
    // inside a rolled-back one that left a container behind.
    let count: i64 = store
        .client()
        .query_one("SELECT COUNT(*) FROM openehr_versioned_object", &[])
        .expect("query")
        .get(0);
    assert_eq!(count, 0, "a refused commit left a container behind");
}

/// Fails if a stored instant loses its lexical form. The whole two-column
/// design exists for this (`D3.10`). Ported from `openehr-sqlite`'s own test
/// of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_partial_or_offset_instant_survives_storage_verbatim() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("create");

    let read = store.get_ehr(ehr.ehr_id()).expect("read");
    assert_eq!(
        read.time_created().as_str(),
        ehr.time_created().as_str(),
        "the authoritative lexical form was altered by a round trip"
    );
}

/// The **derived** UTC value round-trips to the exact instant committed, not
/// merely to *some* value that happens to sort correctly.
///
/// Found worth adding by `cargo mutants`: every other test here orders or
/// filters on `audit_time_committed_utc` through SQL — `version_at_time`,
/// `all_versions`'s own ordering — which the database computes over the
/// *stored* column, unaffected by how `PostgresqlStore::
/// timestamptz_to_utc_seconds` converts it back into a `VersionRow` for a
/// caller. A mutant that made that conversion always return `Some(0)`
/// survived every other test in this file and was `MISSED` until this one
/// existed. `openehr_store::record::StoredInstant::from_date_time` — not
/// this crate's own code, so not what is under test — supplies the
/// independently-computed expectation to compare the round trip against.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_derived_utc_instant_round_trips_to_the_exact_value_committed() {
    use openehr_store::record::StoredInstant;

    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");
    let contribution = "22222222-3333-4444-5555-666666666666";
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution(contribution, &[1]),
        )
        .expect("contribution");
    // `sample_version(1, None, 5)`'s audit time is `2026-08-01T09:05:00Z`.
    let expected = StoredInstant::from_date_time(&"2026-08-01T09:05:00Z".parse().expect("literal"))
        .utc_seconds;
    store
        .commit_composition(
            ehr.ehr_id(),
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(1, None, 5),
                contribution,
            ),
            contribution,
        )
        .expect("commit");

    let row = store
        .latest_version(&conformance::RECORD.parse().expect("literal"))
        .expect("read back");
    assert_eq!(
        row.audit_time_committed.utc_seconds, expected,
        "the derived UTC instant did not round-trip to the value committed"
    );
}

/// `M3.16` / `D-03`: the chain links successive versions in a container, and
/// a mutation to stored content is detectable. Ported from
/// `openehr-sqlite`'s own test of the same name — the one difference is the
/// trigger name to drop: `PostgresqlDialect::append_only_sql` generates one
/// combined `BEFORE UPDATE OR DELETE` trigger per table, where `SQLite`'s own
/// dialect generates two.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn the_chain_links_versions_and_notices_a_rewrite() {
    use openehr::security::{Chain, Digest256};

    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution("c1", &[1, 2, 3]),
        )
        .expect("contribution");

    for n in 1..=3u32 {
        let preceding = (n > 1).then(|| n - 1);
        store
            .commit_composition(
                ehr.ehr_id(),
                &openehr_store::conformance::in_contribution(
                    &conformance::sample_version(n, preceding, n),
                    "c1",
                ),
                "c1",
            )
            .unwrap_or_else(|e| panic!("commit {n}: {e}"));
    }

    let container = ehr.ehr_id().clone();
    let all = store.all_versions(&container).expect("all_versions");
    assert_eq!(all.len(), 3);

    assert_eq!(all[0].chain.previous, [0u8; 32], "first links to genesis");
    for pair in all.windows(2) {
        assert_eq!(
            pair[1].chain.previous, pair[0].chain.digest,
            "version {} does not link to {}",
            pair[1].uid, pair[0].uid
        );
    }

    let mut recomputed = Chain::new();
    for row in &all {
        let content: serde_json::Value = row
            .data_json
            .as_deref()
            .map(|j| serde_json::from_str(j).expect("stored JSON parses"))
            .expect("a committed version has content");
        recomputed
            .append(row.uid.clone(), &Some(content), None)
            .expect("append");
    }
    assert_eq!(
        recomputed.head(),
        Digest256::from_bytes(all[2].chain.digest),
        "the chain recomputed from stored rows must reach the stored head"
    );

    // Now rewrite a row behind the store's back and show the chain notices.
    // The append-only trigger blocks UPDATE, so this goes around it the way a
    // determined operator would: drop the trigger first.
    store
        .client()
        .batch_execute("DROP TRIGGER trg_append_only_openehr_version ON openehr_version;")
        .expect("drop trigger");
    store
        .client()
        .execute(
            "UPDATE openehr_version SET data_json = replace(data_json, 'Encounter 2', 'Tampered') \
             WHERE trunk_version = 2",
            &[],
        )
        .expect("rewrite");

    let after = store.all_versions(&container).expect("all_versions");
    let mut recheck = Chain::new();
    for row in &after {
        let content: serde_json::Value =
            serde_json::from_str(row.data_json.as_deref().expect("content")).expect("parses");
        recheck
            .append(row.uid.clone(), &Some(content), None)
            .expect("append");
    }
    assert_ne!(
        recheck.head(),
        Digest256::from_bytes(after[2].chain.digest),
        "a rewritten version must not recompute to the stored head — \
         the chain would be evidence of nothing"
    );
}

/// A database predating the version table is refused too. Ported from
/// `openehr-sqlite`'s own test of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_database_predating_the_version_table_is_refused() {
    use openehr_store::StoreError;

    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");

    // Erase the version row, leaving data behind: exactly what an older
    // database looks like.
    store
        .client()
        .execute("DELETE FROM openehr_schema_version", &[])
        .expect("clear version");

    assert!(
        matches!(
            store.install(),
            Err(StoreError::SchemaVersionMismatch { found: 0, .. })
        ),
        "a populated database with no recorded version must be refused"
    );
}

/// An **empty** database predating the version table installs; a populated
/// one is refused. Ported from `openehr-sqlite`'s own test of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_empty_database_predating_the_version_table_still_installs() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    // Remove the version record, leaving the tables and no rows: a database
    // installed by a build older than versioning, never written to.
    store
        .client()
        .execute("DELETE FROM openehr_schema_version", &[])
        .expect("delete");

    store
        .install()
        .expect("an empty database has nothing to lose and is treated as fresh");

    // With a record in it, the same absence means something else entirely.
    store
        .client()
        .execute("DELETE FROM openehr_schema_version", &[])
        .expect("delete");
    store.create_ehr(&conformance::sample_ehr()).expect("ehr");
    assert!(
        matches!(
            store.install(),
            Err(openehr_store::StoreError::SchemaVersionMismatch { found: 0, .. })
        ),
        "a populated database with no version was treated as fresh"
    );
}

/// `M3.16c` / `T11.8`: a **truncated** chain still verifies clean, and only
/// the checkpoint reveals it. Ported from `openehr-sqlite`'s own test of the
/// same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_truncated_chain_verifies_clean_and_only_the_checkpoint_notices() {
    use openehr::security::{Chain, Digest256};

    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution("c1", &[1, 2, 3]),
        )
        .expect("contribution");
    for n in 1..=3u32 {
        store
            .commit_composition(
                ehr.ehr_id(),
                &openehr_store::conformance::in_contribution(
                    &conformance::sample_version(n, (n > 1).then(|| n - 1), n),
                    "c1",
                ),
                "c1",
            )
            .expect("commit");
    }

    let container = ehr.ehr_id().clone();
    let before = store.chain_checkpoint(&container).expect("checkpoint");
    assert!(before.starts_with("entries=3 "), "{before}");
    assert!(
        !before.contains("Encounter"),
        "a checkpoint must carry no clinical content: {before}"
    );

    // Truncate: remove the newest version, as an operator with write access
    // would. The append-only trigger blocks DELETE, so it goes first.
    store
        .client()
        .batch_execute("DROP TRIGGER trg_append_only_openehr_version ON openehr_version;")
        .expect("drop trigger");
    // The index row references the version, so a foreign key blocks deleting
    // the version alone.
    store
        .client()
        .execute(
            "DELETE FROM openehr_composition_index WHERE version_uid IN \
             (SELECT uid FROM openehr_version WHERE trunk_version = 3)",
            &[],
        )
        .expect("remove index row");
    store
        .client()
        .execute("DELETE FROM openehr_version WHERE trunk_version = 3", &[])
        .expect("truncate");

    // The remaining chain is *perfectly consistent*. Every link still holds.
    let after = store.all_versions(&container).expect("all_versions");
    assert_eq!(after.len(), 2);
    let mut rebuilt = Chain::new();
    for row in &after {
        let content: serde_json::Value =
            serde_json::from_str(row.data_json.as_deref().expect("content")).expect("parses");
        rebuilt
            .append(row.uid.clone(), &Some(content), None)
            .expect("append");
    }
    assert_eq!(
        rebuilt.head(),
        Digest256::from_bytes(after[1].chain.digest),
        "the truncated history verifies against itself — which is exactly the \
         problem, and why a checkpoint is not optional"
    );

    // Only the checkpoint, held elsewhere, shows the loss.
    let now = store.chain_checkpoint(&container).expect("checkpoint");
    assert!(now.starts_with("entries=2 "), "{now}");
    assert_ne!(
        before, now,
        "a checkpoint published before the truncation must not match after it"
    );
}

/// A contribution is actually written, and declaring one twice conflicts.
/// Ported from `openehr-sqlite`'s own test of the same name — found there by
/// mutation testing (`lib:A-09`), and this crate's own `commit_conflict`
/// needed the same evidence (`cargo mutants`' own `MISSED` on
/// `create_contribution`'s duplicate-uid path before this test existed).
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_contribution_is_persisted_and_cannot_be_declared_twice() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");

    let uid = "7C2E4B90-1A3D-4E58-9F6B-0D8C7A5E4B31";
    let contribution = conformance::sample_contribution(uid, &[1]);
    store
        .create_contribution(&ehr_id, &contribution)
        .expect("first declaration");

    // The row is there. Asserted directly, because the `Store` trait offers
    // no way to read a contribution back — which is why the no-op survived
    // in `SqliteStore` until this exact test was written.
    let count: i64 = store
        .client()
        .query_one(
            "SELECT count(*) FROM openehr_contribution WHERE uid = $1",
            &[&uid],
        )
        .expect("query")
        .get(0);
    assert_eq!(count, 1, "the contribution was not written");

    // And a second declaration of the same change set conflicts rather than
    // overwriting: one act, one contribution.
    assert!(
        matches!(
            store.create_contribution(&ehr_id, &contribution),
            Err(openehr_store::StoreError::Conflict { .. })
        ),
        "a duplicate contribution was accepted"
    );
}

/// The checkpoint carries a real digest, and the store names itself. Ported
/// from `openehr-sqlite`'s own test of the same name.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_checkpoint_carries_a_real_digest_and_the_store_names_itself() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    assert_eq!(store.engine(), "PostgreSQL");

    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    let contribution = "22222222-3333-4444-5555-666666666666";
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution(contribution, &[1]),
        )
        .expect("contribution");
    store
        .commit_composition(
            &ehr_id,
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(1, None, 5),
                contribution,
            ),
            contribution,
        )
        .expect("commit");

    let container = openehr::base::HierObjectId::from_uid_str(conformance::RECORD).expect("uid");
    let checkpoint = store.chain_checkpoint(&container).expect("checkpoint");

    // The head digest, in full, and matching what the row actually holds.
    let head = store.latest_version(&container).expect("head");
    let expected = head.chain.digest.iter().fold(String::new(), |mut acc, b| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{b:02x}");
        acc
    });
    assert_eq!(expected.len(), 64);
    assert!(
        checkpoint.contains(&expected),
        "the checkpoint carries no digest: {checkpoint}"
    );
    assert_ne!(expected, "0".repeat(64), "that is the genesis digest");
}

/// A container with no history has a checkpoint that says so, in the same
/// string `openehr-sqlite` gives.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn a_container_with_no_history_has_an_empty_checkpoint() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let absent = openehr::base::HierObjectId::from_uid_str(conformance::RECORD).expect("uid");
    assert_eq!(
        store.chain_checkpoint(&absent).expect("checkpoint"),
        format!("entries=0 head={} last_version=-", "0".repeat(64))
    );
}

// `db:D-22`, `db:PR12.25`: the same story as `openehr-sqlite`'s
// `attribution.rs`, because a committer column one engine fills says nothing
// about another's.
const A: &str = "11111111-aaaa-4444-8888-000000000001";
const B: &str = "11111111-bbbb-4444-8888-000000000002";

fn clinician(id: &str) -> PartyProxy {
    PartyIdentified::new(
        Some("Dr A Nurse".to_owned()),
        vec![DvIdentifier::new(id).expect("literal")],
        None,
    )
    .expect("literal")
    .into()
}

/// `conformance::sample_version`'s version `n`, committed by `party`.
fn version_by(n: u32, preceding: Option<u32>, party: &PartyProxy) -> Version<Composition> {
    let mut json =
        serde_json::to_value(conformance::sample_version(n, preceding, n * 5)).expect("json");
    json["commit_audit"]["committer"] = serde_json::to_value(party).expect("json");
    serde_json::from_value(json).expect("deserialise")
}

fn contribution_by(uid: &str, n: u32, party: PartyProxy) -> Contribution {
    Contribution::from_version_ids(
        HierObjectId::from_uid_str(uid).expect("literal"),
        vec![
            conformance::composition_version_uid(n)
                .parse()
                .expect("literal"),
        ],
        AuditDetails::new(
            conformance::SYSTEM,
            DvDateTime::new("2026-08-01T09:05:00Z").expect("literal"),
            audit_change_type::CREATION,
            party,
        )
        .expect("literal"),
    )
    .expect("literal")
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn two_clinicians_with_one_name_are_told_apart_after_a_reconnect() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    for (uid, n, preceding, id) in [
        (A, 1, None, "clinician-0001"),
        (B, 2, Some(1), "clinician-0002"),
    ] {
        store
            .create_contribution(&ehr_id, &contribution_by(uid, n, clinician(id)))
            .expect("contribution");
        store
            .commit_composition(
                &ehr_id,
                &conformance::in_contribution(&version_by(n, preceding, &clinician(id)), uid),
                uid,
            )
            .expect("version");
    }
    drop(store);

    let mut store = connect();
    let rows = store
        .all_versions(&HierObjectId::from_uid_str(conformance::RECORD).expect("literal"))
        .expect("history");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].audit_committer_name, rows[1].audit_committer_name,
        "same display name"
    );
    let committer =
        |json: &str| -> PartyProxy { serde_json::from_str(json).expect("stored committer") };
    assert_eq!(
        committer(&rows[0].audit_committer_json),
        clinician("clinician-0001")
    );
    assert_eq!(
        committer(&rows[1].audit_committer_json),
        clinician("clinician-0002")
    );

    // The contributions carry their own committer, whole, too (`db:PR12.10`).
    for (uid, id) in [(A, "clinician-0001"), (B, "clinician-0002")] {
        let row = store
            .client()
            .query_one(
                &format!(
                    "SELECT audit_committer_json FROM openehr_contribution WHERE uid = '{uid}'"
                ),
                &[],
            )
            .expect("contribution row");
        assert_eq!(committer(&row.get::<_, String>(0)), clinician(id));
    }
}
