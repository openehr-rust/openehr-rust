//! A connection lost mid-session is an engine error from every method,
//! never an absence (`spec/rust-checked-arithmetic`'s RCA-IN-6, as
//! `absent_if_undefined_table` in `src/store.rs` applies it).
//!
//! A store whose server has gone away must not answer "no such record" or
//! "an empty list": a caller would read that as data, and an AQL front end
//! would return zero rows for a patient who has records. Each method here is
//! called on a store whose own backend has just been terminated, and each
//! must return `StoreError::Engine`. Before this file, coverage showed that
//! no test reached most of this store's driver-error paths; a mapping that
//! turned one of them into `NotFound` would have passed every other suite.
//!
//! `#[ignore]`d for the same reason `tests/store.rs` is; see that file's
//! module doc for how to provision a server.

use openehr::base::{HierObjectId, ObjectVersionId};
use openehr::rm::data_types::DvDateTime;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Store, StoreError, conformance};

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

/// A store whose server-side backend has been terminated: the client still
/// exists, and every statement it sends fails.
fn severed() -> PostgresqlStore {
    let mut store = connect();
    // The statement ends its own session, so it cannot succeed.
    let _ = store
        .client()
        .batch_execute("SELECT pg_terminate_backend(pg_backend_pid())");
    store
}

fn engine<T: std::fmt::Debug>(what: &str, result: &Result<T, StoreError>) {
    assert!(
        matches!(result, Err(StoreError::Engine { .. })),
        "{what} on a lost connection must be an engine error, got {result:?}"
    );
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn every_read_on_a_lost_connection_is_an_engine_error() {
    let store = severed();
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id();
    let container = HierObjectId::from_uid_str(conformance::RECORD).expect("literal");
    let uid: ObjectVersionId = conformance::composition_version_uid(1)
        .parse()
        .expect("literal");
    let at = DvDateTime::new("2026-08-01T09:00:00Z").expect("literal");

    engine("get_ehr", &store.get_ehr(ehr_id));
    engine("get_version", &store.get_version(&uid));
    engine("latest_version", &store.latest_version(&container));
    engine(
        "versioned_object_owner",
        &store.versioned_object_owner(&container),
    );
    engine("version_at_time", &store.version_at_time(&container, &at));
    engine("all_versions", &store.all_versions(&container));
    engine("chain_checkpoint", &store.chain_checkpoint(&container));
    engine(
        "find_compositions_by_archetype",
        &store.find_compositions_by_archetype(ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1"),
    );
    engine(
        "versions_page_in",
        &store.versions_page_in(ehr_id, &container, "COMPOSITION", 0, 10),
    );
    engine(
        "find_compositions_by_archetype_page",
        &store.find_compositions_by_archetype_page(
            ehr_id,
            "openEHR-EHR-COMPOSITION.encounter.v1",
            0,
            10,
        ),
    );
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn every_write_on_a_lost_connection_is_an_engine_error() {
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    let contribution = conformance::sample_contribution_of(CONTRIBUTION, &[1], &[1]);
    let composition =
        conformance::in_contribution(&conformance::sample_version(1, None, 1), CONTRIBUTION);
    let status = conformance::in_contribution(
        &conformance::sample_ehr_status_version(1, None, 1, true),
        CONTRIBUTION,
    );

    engine("install", &severed().install());
    engine("create_ehr", &severed().create_ehr(&ehr));
    engine(
        "create_contribution",
        &severed().create_contribution(&ehr_id, &contribution),
    );
    engine(
        "commit_composition",
        &severed().commit_composition(&ehr_id, &composition, CONTRIBUTION),
    );
    engine(
        "commit_ehr_status",
        &severed().commit_ehr_status(&ehr_id, &status, CONTRIBUTION),
    );
    engine(
        "create_ehr_with_status",
        &severed().create_ehr_with_status(&ehr, &contribution, &status),
    );
    engine(
        "commit_ehr_status_with_contribution",
        &severed().commit_ehr_status_with_contribution(&ehr_id, &contribution, &status),
    );
}
