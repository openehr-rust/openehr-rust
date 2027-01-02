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
use openehr::rm::common::Version;
use openehr::rm::data_types::DvDateTime;
use openehr::rm::ehr::{Composition, EventContext};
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

/// The schema version is written last. If the server refuses it, the install
/// failed, and the caller must hear so.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_install_that_cannot_record_its_version_is_an_engine_error() {
    let mut store = installed();
    store
        .client()
        .batch_execute("DELETE FROM openehr_schema_version")
        .expect("as if never recorded");
    refuse_inserts_into(&mut store, "openehr_schema_version");
    let error = store.install().expect_err("refused");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
}

/// A contribution whose declared versions cannot be read declares nothing that
/// can be checked (`db:H5.22`), so neither kind of version may join it.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_contribution_whose_declaration_cannot_be_read_admits_no_version() {
    let (mut store, ehr_id) = seeded();
    store
        .client()
        .batch_execute(
            "ALTER TABLE openehr_contribution \
             ALTER COLUMN versions_json TYPE integer USING 0",
        )
        .expect("make the declaration unreadable");
    let status = conformance::sample_ehr_status_version(1, None, 1, true);
    let error = store
        .commit_ehr_status(
            &ehr_id,
            &conformance::in_contribution(&status, CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect_err("refused");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    composition_commit_fails_cleanly(store, &ehr_id);
}

/// `db:H5.13`: a stored commit time that is no time is an error. Skipping the
/// row would answer with an older version, or say there was none.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_unreadable_commit_time_is_an_error_not_a_missing_version() {
    let mut store = committed();
    store
        .client()
        .batch_execute(
            "ALTER TABLE openehr_version DISABLE TRIGGER USER; \
             UPDATE openehr_version SET audit_time_committed_text = 'not a time'",
        )
        .expect("corrupt the stored time");
    let at = DvDateTime::new("2030-01-01T00:00:00Z").expect("literal");
    let error = store.version_at_time(&record(), &at).expect_err("refused");
    assert!(!matches!(error, StoreError::NotFound { .. }), "{error:?}");
}

/// The last hour of year 9999 west of Greenwich is year 10000 in UTC, which
/// the `timestamptz` conversion cannot hold. The commit is refused by name and
/// leaves nothing, rather than storing a clamped instant.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_event_time_past_the_last_representable_instant_is_refused_whole() {
    const LAST: &str = "9999-12-31T23:30:00-01:00";
    for (start, end) in [(LAST, None), ("2026-08-01T09:00:00Z", Some(LAST))] {
        let (mut store, ehr_id) = seeded();
        let mut context = EventContext::new(
            DvDateTime::new(start).expect("start"),
            openehr::terminology::setting::HOME,
        )
        .expect("context");
        if let Some(end) = end {
            context = context
                .with_end_time(DvDateTime::new(end).expect("end"))
                .expect("end after start");
        }
        let mut json =
            serde_json::to_value(conformance::sample_version(1, None, 1)).expect("serialise");
        json["data"]["context"] = serde_json::to_value(context).expect("serialise");
        let version: Version<Composition> = serde_json::from_value(json).expect("deserialise");
        let error = store
            .commit_composition(
                &ehr_id,
                &conformance::in_contribution(&version, CONTRIBUTION),
                CONTRIBUTION,
            )
            .expect_err("refused");
        assert!(
            error.to_string().contains("not a representable instant"),
            "{error}"
        );
        assert!(matches!(
            connect().latest_version(&record()),
            Err(StoreError::NotFound { .. })
        ));
    }
}

/// A store holding composition version 1.
fn committed() -> PostgresqlStore {
    let (mut store, ehr_id) = seeded();
    store
        .commit_composition(
            &ehr_id,
            &conformance::in_contribution(&conformance::sample_version(1, None, 1), CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect("commit");
    store
}

/// `db:H5.13`: the as-of read takes its candidates as the server produces
/// them, so a failure can arrive in place of a row. It is an engine error, not
/// the end of the candidates.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_candidate_the_server_cannot_produce_is_not_the_end_of_the_history() {
    let mut store = committed();
    // A temporary view hides the table from this session only.
    store
        .client()
        .batch_execute(
            "CREATE FUNCTION pg_temp.unreadable(text) RETURNS boolean LANGUAGE plpgsql \
             AS $$ BEGIN RAISE EXCEPTION 'injected fault'; END $$; \
             CREATE TEMP VIEW openehr_version AS SELECT * FROM public.openehr_version \
             WHERE pg_temp.unreadable(uid)",
        )
        .expect("install the fault");
    let at = DvDateTime::new("2030-01-01T00:00:00Z").expect("literal");
    let error = store.version_at_time(&record(), &at).expect_err("refused");
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
}

/// A digest column that does not hold bytes cannot vouch for a version, so the
/// version is refused rather than returned without it.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_version_whose_digests_cannot_be_read_is_refused() {
    let uid = conformance::composition_version_uid(1)
        .parse()
        .expect("literal");
    for column in ["chain_digest", "chain_tag_mac"] {
        let mut store = committed();
        store.get_version(&uid).expect("readable before the fault");
        let sql = format!(
            "ALTER TABLE openehr_version ALTER COLUMN {column} \
             TYPE text USING encode({column}, 'hex')"
        );
        store
            .client()
            .batch_execute(&sql)
            .expect("change the column");
        let error = connect().get_version(&uid).expect_err("refused");
        assert!(
            matches!(error, StoreError::Engine { .. }),
            "{column}: {error:?}"
        );
    }
}

/// The message of the engine error `result` must be.
fn message<T: std::fmt::Debug>(result: Result<T, StoreError>) -> String {
    match result {
        Err(StoreError::Engine { message, .. }) => message,
        other => panic!("expected an engine error, got {other:?}"),
    }
}

/// What an operator is given when the server refuses a statement: its
/// `SQLSTATE` and the names of what refused it. The driver's own text for every
/// such error is `db error`, which says nothing; the server's message and detail
/// can quote the row (`db:D-67`).
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_server_refusal_names_its_sqlstate_and_what_refused_and_no_value() {
    let mut store = installed();
    store
        .client()
        .batch_execute("ALTER TABLE openehr_ehr ADD CONSTRAINT probe CHECK (false)")
        .expect("constraint");
    assert_eq!(
        message(store.create_ehr(&conformance::sample_ehr())),
        "SQLSTATE 23514, table openehr_ehr, constraint probe"
    );

    let mut store = installed();
    store
        .client()
        .batch_execute("ALTER TABLE openehr_ehr ADD COLUMN probe text NOT NULL")
        .expect("column");
    assert_eq!(
        message(store.create_ehr(&conformance::sample_ehr())),
        "SQLSTATE 23502, table openehr_ehr, column probe"
    );
}

/// `M14.3`: PostgreSQL's `text` cannot hold U+0000. A commit carrying one in a
/// column is refused whole, by `SQLSTATE`, and the value is not repeated.
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_nul_in_a_text_column_is_refused_by_name_and_writes_nothing() {
    let (mut store, ehr_id) = seeded();
    let nul = format!("secret{}name", char::from(0));
    let mut version = serde_json::to_value(conformance::in_contribution(
        &conformance::sample_version(1, None, 1),
        CONTRIBUTION,
    ))
    .expect("json");
    version["data"]["composer"]["name"] = nul.into();
    let version: Version<Composition> = serde_json::from_value(version).expect("reads");
    assert_eq!(
        message(store.commit_composition(&ehr_id, &version, CONTRIBUTION)),
        "SQLSTATE 22021"
    );
    let record = HierObjectId::from_uid_str(conformance::RECORD).expect("literal");
    assert!(matches!(
        store.latest_version(&record),
        Err(StoreError::NotFound { .. })
    ));
}
