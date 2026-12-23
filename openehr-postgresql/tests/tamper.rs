//! Altering a stored row in `PostgreSQL`, and watching the store notice
//! (`db:PR12.12`, `db:M3.16d`, `db:D-59`).
//!
//! `PR12.12` lets a crate call its storage tamper-evident only once a test
//! alters a row *in that engine* and shows that it is noticed. The cases are
//! the ones `openehr-sqlite/tests/tamper.rs` runs, and that file says why each
//! one matters; the judgement, `verify_versions`, is shared. What differs is
//! how someone gets past append-only enforcement: here, a role that owns the
//! tables disables the triggers.
//!
//! `tests/store.rs` also rewrites a row, and compares a chain rebuilt from
//! **parsed** documents. That is not the check `M3.16d` requires, which hashes
//! the text the column returned, so it never ran the detector a caller has.
//!
//! `#[ignore]`d for the same reason `tests/store.rs` is; see that file's
//! module doc for how to provision a server.

use openehr::base::HierObjectId;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{
    Store as _, conformance,
    integrity::{Breach, Integrity, verify_versions},
};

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

fn container() -> HierObjectId {
    HierObjectId::from_uid_str(conformance::RECORD).expect("literal")
}

/// Three committed versions of one composition, in a schema of its own making.
fn seed() {
    let mut store = connect();
    store
        .client()
        .batch_execute(
            "DROP TABLE IF EXISTS openehr_composition_index, openehr_version, \
             openehr_versioned_object, openehr_contribution, openehr_ehr, \
             openehr_schema_version CASCADE",
        )
        .expect("reset");
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution(CONTRIBUTION, &[1, 2, 3]),
        )
        .expect("contribution");
    for (n, preceding) in [(1, None), (2, Some(1)), (3, Some(2))] {
        store
            .commit_composition(
                ehr.ehr_id(),
                &conformance::in_contribution(
                    &conformance::sample_version(n, preceding, n * 5),
                    CONTRIBUTION,
                ),
                CONTRIBUTION,
            )
            .expect("commit");
    }
}

/// Edits the database behind the store's back, over a connection of its own,
/// and puts the triggers back so that the schema shows no trace.
fn tamper(sql: &str) {
    connect()
        .client()
        .batch_execute(&format!(
            "ALTER TABLE openehr_version DISABLE TRIGGER USER; {sql}; \
             ALTER TABLE openehr_version ENABLE TRIGGER USER;"
        ))
        .expect("tamper");
}

/// Removes a version and the index row that points at it, so that no foreign
/// key is left to notice.
fn excise(trunk_version: u32) {
    tamper(&format!(
        "DELETE FROM openehr_composition_index WHERE version_uid LIKE '%::{trunk_version}'; \
         DELETE FROM openehr_version WHERE uid LIKE '%::{trunk_version}'"
    ));
}

/// What a store opened afterwards makes of the history.
fn verdict() -> Integrity {
    let rows = connect().all_versions(&container()).expect("read back");
    verify_versions(&rows, &[])
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_untampered_history_verifies() {
    seed();
    // The start of every test below, so that their failures mean something.
    assert_eq!(verdict(), Integrity::Unkeyed);
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn editing_a_stored_document_is_detected() {
    seed();
    // Every chain column is left as written, so the links alone still agree.
    tamper(
        "UPDATE openehr_version SET data_json = replace(data_json, 'Encounter 2', 'Encounter X') \
         WHERE uid LIKE '%::2'",
    );
    match verdict() {
        Integrity::Broken { at, uid, reason } => {
            assert_eq!(reason, Breach::ContentAltered);
            assert_eq!(at, 1, "the second version was the one edited");
            assert!(uid.ends_with("::2"), "{uid}");
        }
        other => panic!("an edited clinical document was not detected: {other:?}"),
    }
}

/// `M3.16d`: the bytes are hashed, not the meaning. A space between two JSON
/// tokens parses to the same document, so a check that parsed first, as the one
/// in `tests/store.rs` does, would call this history sound.
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn an_edit_that_parses_to_the_same_document_is_detected() {
    seed();
    tamper("UPDATE openehr_version SET data_json = data_json || ' ' WHERE uid LIKE '%::2'");
    match verdict() {
        Integrity::Broken { at, reason, .. } => {
            assert_eq!(reason, Breach::ContentAltered);
            assert_eq!(at, 1);
        }
        other => panic!("altered bytes were not detected: {other:?}"),
    }
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn removing_a_version_from_the_middle_is_detected() {
    seed();
    excise(2);
    match verdict() {
        Integrity::Broken { at, reason, .. } => {
            assert_eq!(reason, Breach::PreviousMismatch);
            assert_eq!(at, 1, "the break is at the row that no longer follows");
        }
        other => panic!("a version removed from the middle was not detected: {other:?}"),
    }
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn rewriting_one_chain_column_is_detected() {
    seed();
    tamper(
        "UPDATE openehr_version SET chain_digest = decode(repeat('00', 32), 'hex') \
         WHERE uid LIKE '%::1'",
    );
    match verdict() {
        Integrity::Broken { at, reason, .. } => {
            assert_eq!(reason, Breach::DigestMismatch);
            assert_eq!(at, 0);
        }
        other => panic!("a rewritten chain digest was not detected: {other:?}"),
    }
}

/// A **limit**, not a guarantee: a shorter chain verifies. The checkpoint's
/// count is what shows it, to whoever kept an earlier one (`M3.16c`).
#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn truncating_the_newest_version_is_seen_only_by_the_checkpoint() {
    seed();
    let before = connect().chain_checkpoint(&container()).expect("before");
    assert!(before.starts_with("entries=3 "), "{before}");
    excise(3);
    assert_eq!(verdict(), Integrity::Unkeyed);
    let after = connect().chain_checkpoint(&container()).expect("after");
    assert!(after.starts_with("entries=2 "), "{after}");
}
