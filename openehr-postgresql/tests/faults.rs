//! Failures the server raises partway through a write, injected with
//! triggers (`db:H5.23`, `db:R4.4`).
//!
//! The shared conformance stories exercise refusals the store makes itself.
//! None makes the *server* refuse a statement after earlier statements of the
//! same transaction have succeeded, and coverage showed that no test of this
//! crate reached those paths: a commit whose index insert failed, or whose
//! `COMMIT` was refused, had never run. The property each test holds is the
//! one a caller depends on: the failure is reported as an engine error, and the
//! transaction leaves nothing behind (no version without its index row, no
//! record without its status). `openehr-sqlite/tests/uncovered_paths.rs` and
//! `faults.rs` are the `SQLite` counterparts.
//!
//! `#[ignore]`d for the same reason `tests/store.rs` is; see that file's
//! module doc for how to provision a server.

use openehr::base::HierObjectId;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Store as _, StoreError, conformance};

const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";

fn connect() -> PostgresqlStore {
    let params = std::env::var("OPENEHR_POSTGRESQL_URL")
        .expect("set OPENEHR_POSTGRESQL_URL or run scripts/verify-store.sh");
    let ca = std::fs::read(
        std::env::var("OPENEHR_POSTGRESQL_CA")
            .expect("set OPENEHR_POSTGRESQL_CA or run scripts/verify-store.sh"),
    )
    .expect("read test CA");
    PostgresqlStore::connect_with_ca(&params, &ca).expect("verified TLS connect")
}

/// A clean, installed schema, and the trigger function every fault calls.
/// Dropping the tables drops their triggers with them.
fn installed() -> PostgresqlStore {
    let mut store = connect();
    store
        .client()
        .batch_execute(
            "DROP TABLE IF EXISTS openehr_composition_index, openehr_version, \
             openehr_versioned_object, openehr_contribution, openehr_ehr, \
             openehr_schema_version CASCADE; \
             CREATE OR REPLACE FUNCTION openehr_test_fault() RETURNS trigger \
             LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected fault'; END $$;",
        )
        .expect("reset");
    store.install().expect("install");
    store
}

/// A statement-level fault: every insert into `table` is refused.
fn refuse_inserts_into(store: &mut PostgresqlStore, table: &str) {
    store
        .client()
        .batch_execute(&format!(
            "CREATE TRIGGER fault BEFORE INSERT ON {table} \
             FOR EACH ROW EXECUTE FUNCTION openehr_test_fault()"
        ))
        .expect("install the fault");
}

/// A fault the server raises only at `COMMIT`: a deferred constraint trigger.
/// Every statement of the transaction succeeds; the transaction does not.
fn refuse_at_commit_on(store: &mut PostgresqlStore, table: &str) {
    store
        .client()
        .batch_execute(&format!(
            "CREATE CONSTRAINT TRIGGER fault AFTER INSERT ON {table} \
             DEFERRABLE INITIALLY DEFERRED \
             FOR EACH ROW EXECUTE FUNCTION openehr_test_fault()"
        ))
        .expect("install the fault");
}

/// An installed store holding the sample EHR and a contribution that declares
/// composition 1 and statuses 1 and 2.
fn seeded() -> (PostgresqlStore, HierObjectId) {
    let mut store = installed();
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution_of(CONTRIBUTION, &[1], &[1, 2]),
        )
        .expect("contribution");
    (store, ehr_id)
}

fn record() -> HierObjectId {
    HierObjectId::from_uid_str(conformance::RECORD).expect("literal")
}

/// Commits composition version 1 and requires an engine error that left no
/// version and no index row behind.
fn composition_commit_fails_cleanly(mut store: PostgresqlStore, ehr_id: &HierObjectId) {
    let error = store
        .commit_composition(
            ehr_id,
            &conformance::in_contribution(&conformance::sample_version(1, None, 1), CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect_err("the injected fault refuses the commit");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    let reader = connect();
    assert!(
        matches!(
            reader.latest_version(&record()),
            Err(StoreError::NotFound { .. })
        ),
        "a refused commit must leave no version behind"
    );
    assert!(
        reader
            .find_compositions_by_archetype(ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1")
            .expect("search")
            .is_empty(),
        "nor an index row"
    );
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_composition_whose_container_insert_fails_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    refuse_inserts_into(&mut store, "openehr_versioned_object");
    composition_commit_fails_cleanly(store, &ehr_id);
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_composition_whose_version_insert_fails_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    refuse_inserts_into(&mut store, "openehr_version");
    composition_commit_fails_cleanly(store, &ehr_id);
}

/// `db:R4.4`: the version and its index row are one write. A version the
/// index lost would be present and unfindable.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_composition_whose_index_insert_fails_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    refuse_inserts_into(&mut store, "openehr_composition_index");
    composition_commit_fails_cleanly(store, &ehr_id);
}

/// The one failure a store must not report as success after it has already
/// run every insert.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_composition_commit_refused_at_commit_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    refuse_at_commit_on(&mut store, "openehr_version");
    composition_commit_fails_cleanly(store, &ehr_id);
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_status_whose_container_insert_fails_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    refuse_inserts_into(&mut store, "openehr_versioned_object");
    let version = conformance::sample_ehr_status_version(1, None, 1, true);
    let error = store
        .commit_ehr_status(
            &ehr_id,
            &conformance::in_contribution(&version, CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect_err("the injected fault refuses the commit");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    let container = HierObjectId::new(version.uid().object_id().clone(), None).expect("uid");
    assert!(matches!(
        connect().latest_version(&container),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_ehr_whose_insert_fails_is_an_engine_error() {
    let mut store = installed();
    refuse_inserts_into(&mut store, "openehr_ehr");
    let ehr = conformance::sample_ehr();
    let error = store.create_ehr(&ehr).expect_err("refused");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    assert!(matches!(
        connect().get_ehr(ehr.ehr_id()),
        Err(StoreError::NotFound { .. })
    ));
}

/// `db:H5.23`: a record and its first status are one change. Refused at
/// `COMMIT`, neither exists afterwards.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_record_with_its_status_refused_at_commit_leaves_neither() {
    let mut store = installed();
    refuse_at_commit_on(&mut store, "openehr_version");
    let ehr = conformance::sample_ehr();
    let contribution = conformance::sample_contribution_of(CONTRIBUTION, &[], &[1]);
    let error = store
        .create_ehr_with_status(
            &ehr,
            &contribution,
            &conformance::in_contribution(
                &conformance::sample_ehr_status_version(1, None, 30, true),
                CONTRIBUTION,
            ),
        )
        .expect_err("the injected fault refuses the commit");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    assert!(matches!(
        connect().get_ehr(ehr.ehr_id()),
        Err(StoreError::NotFound { .. })
    ));
}

/// Installing against a server that refuses writes (a read-only replica, or a
/// session with `default_transaction_read_only`) is an engine error, and
/// records no schema version: a version row written by a failed install would
/// make the next attempt believe the schema was already there.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn install_on_a_read_only_session_is_an_engine_error() {
    let mut store = connect();
    store
        .client()
        .batch_execute(
            "DROP TABLE IF EXISTS openehr_composition_index, openehr_version, \
             openehr_versioned_object, openehr_contribution, openehr_ehr, \
             openehr_schema_version CASCADE; \
             SET default_transaction_read_only = on;",
        )
        .expect("reset, then read-only");
    let error = store
        .install()
        .expect_err("a read-only session cannot install");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    let tables: i64 = connect()
        .client()
        .query_one(
            "SELECT count(*) FROM information_schema.tables \
             WHERE table_name LIKE 'openehr_%'",
            &[],
        )
        .expect("count")
        .get(0);
    assert_eq!(tables, 0, "a refused install must create nothing");
}

/// A stored record whose references do not parse is an error on read, never
/// a panic and never a record with an invented reference.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_stored_ehr_with_a_malformed_reference_is_refused_on_read() {
    let (mut store, ehr_id) = seeded();
    store
        .client()
        .execute(
            "UPDATE openehr_ehr SET ehr_status_uid = 'not a uid' WHERE ehr_id = $1",
            &[&ehr_id.to_string()],
        )
        .expect("corrupt the stored reference");
    assert!(store.get_ehr(&ehr_id).is_err());
}
