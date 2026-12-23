//! A composition with an `EVENT_CONTEXT`, written to and read back from a
//! real `PostgreSQL` server (`db:M3.28`, `db:M3.31`).
//!
//! The sample composition of `openehr_store::conformance` has no context, so
//! before this file no test of this crate had ever read back a
//! `context_start_*` or `context_end_*` column. Those are the columns this
//! store converts rather than binds: `utc_seconds` goes in as `timestamptz`
//! and comes back through `OffsetDateTime` (`PostgresqlStore`'s own
//! `utc_seconds_to_timestamptz`). A conversion that dropped the offset, or a
//! read that dropped both columns, passed every other suite here. Coverage
//! found it on 2026-12-16: the read path's closure for a present instant had
//! never run. `openehr-sqlite/tests/uncovered_paths.rs` is the `SQLite` twin.
//!
//! `#[ignore]`d for the same reason `tests/store.rs` is; see that file's
//! module doc for how to provision a server.

use openehr::rm::common::Version;
use openehr::rm::data_types::DvDateTime;
use openehr::rm::ehr::{Composition, EventContext};
use openehr::terminology::setting;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Store as _, conformance};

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

/// The conformance sample version 1, with an `EVENT_CONTEXT` from 09:00Z to
/// 10:45+01:00 (09:45Z) put into its composition.
fn contextual_version() -> Version<Composition> {
    let context = EventContext::new(
        DvDateTime::new("2026-08-01T09:00:00Z").expect("literal"),
        setting::PRIMARY_MEDICAL_CARE,
    )
    .expect("literal")
    .with_end_time(DvDateTime::new("2026-08-01T10:45:00+01:00").expect("literal"))
    .expect("literal");
    let mut json =
        serde_json::to_value(conformance::sample_version(1, None, 1)).expect("serialise");
    json["data"]["context"] = serde_json::to_value(context).expect("serialise");
    serde_json::from_value(json).expect("deserialise")
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_event_context_is_indexed_and_read_back_with_both_instants() {
    let mut store = connect();
    reset(&mut store);
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution(CONTRIBUTION, &[1]),
        )
        .expect("contribution");
    store
        .commit_composition(
            &ehr_id,
            &conformance::in_contribution(&contextual_version(), CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect("commit");

    let rows = store
        .find_compositions_by_archetype(&ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1")
        .expect("search");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let start = rows[0]
        .context_start
        .as_ref()
        .expect("context start indexed");
    let end = rows[0].context_end.as_ref().expect("context end indexed");
    // The text is authoritative and kept exactly as written, offset included.
    assert_eq!(start.text, "2026-08-01T09:00:00Z");
    assert_eq!(end.text, "2026-08-01T10:45:00+01:00");
    // The derived column survives the `timestamptz` round trip to the second:
    // 2026-08-01T09:00:00Z is 1_785_574_800 seconds after the epoch.
    assert_eq!(start.utc_seconds, Some(1_785_574_800));
    assert_eq!(
        end.utc_seconds,
        Some(1_785_574_800 + 45 * 60),
        "the end's offset must be applied, not ignored"
    );
}
