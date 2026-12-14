//! Store a record end to end: install, commit, read, query, verify, refuse.
//!
//! ```sh
//! cargo run --example 01_store_a_record
//! ```
//!
//! `openehr`'s five tutorials build and validate documents in memory. This is
//! the other half — what happens when one reaches a database — and it is the
//! only runnable tutorial for the persistence layer, which is why it walks the
//! whole loop rather than one call.
//!
//! It runs against a real SQLite database, in process, with no setup. That is
//! the reason `openehr-sqlite` is the crate this tutorial lives in: it needs
//! no server. It is at conformance level **Verified** and has a `Store`;
//! `openehr-postgresql` is also **Verified** but needs a running PostgreSQL.
//! The four other engine crates supply a `Dialect` and no more, so there is
//! nothing to demonstrate here that would not be a claim about code that does
//! not exist (`C0.11`). The owning table is
//! `spec/databases/conformance-matrix.md`.

use openehr::base::{HierObjectId, ObjectVersionId};
use openehr::rm::common::Version;
use openehr::rm::data_types::DvDateTime;
use openehr::rm::ehr::Composition;
use openehr_sqlite::SqliteStore;
use openehr_store::conformance::{
    CONTRIBUTION, RECORD, sample_contribution, sample_ehr, sample_version,
};
use openehr_store::{CommitOutcome, Store, StoreError};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ---- 1. Install ------------------------------------------------------
    //
    // `install()` creates six tables and seven indexes and records
    // `SCHEMA_VERSION`. It is idempotent: running it twice is a no-op, which is
    // what `verify-schema.sh` checks against every engine's own server, because
    // a DDL script that only works on an empty database is one nobody can
    // redeploy.
    let mut store = SqliteStore::in_memory()?;
    store.install()?;
    println!("installed on {}", store.engine());

    // ---- 2. A record, and a change set -----------------------------------
    //
    // Every version belongs to a CONTRIBUTION -- openEHR's unit of change. Two
    // compositions committed by one clinician in one sitting share it, and that
    // is how a reader later asks "what else changed at the same time". Each
    // version names it too, and the store refuses one that names another
    // (`db:H5.22`); the sample versions name `CONTRIBUTION`.
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    store.create_contribution(&ehr_id, &sample_contribution(CONTRIBUTION, &[1, 2]))?;

    // ---- 3. Commit, then amend -------------------------------------------
    //
    // The store validates before writing (`db:V9.8`). It has to: serde writes
    // fields straight in and calls no constructor, so a composition that
    // arrived as JSON has been checked by *nothing* until this point. A store
    // that wrote it anyway would leave every later reader's `validate()`
    // failing on data they cannot fix.
    let first: Version<Composition> = sample_version(1, None, 0);
    let outcome: CommitOutcome = store.commit_composition(&ehr_id, &first, CONTRIBUTION)?;
    assert!(
        outcome.created_container,
        "the first version of a container creates it"
    );
    println!("committed  {}", outcome.version_uid);

    // A second version naming the first as its predecessor. Naming the *wrong*
    // predecessor is refused, below.
    let second: Version<Composition> = sample_version(2, Some(1), 5);
    store.commit_composition(&ehr_id, &second, CONTRIBUTION)?;
    println!("amended    version 2");

    // ---- 4. Read it back -------------------------------------------------
    let container: HierObjectId = RECORD.parse()?;
    let latest = store.latest_version(&container)?;
    println!(
        "latest     {} ({}), committed {}",
        latest.uid, latest.audit_change_type_code, latest.audit_time_committed.text
    );

    // Two columns for every time (`db:M3.31`). `…_text` is the authoritative
    // lexical form and `…_utc` is derived and nullable, because `2024-05` is a
    // date known to the month and is not `2024-05-01`. Ordering uses the
    // derived column; display uses the exact one.
    println!(
        "           text {:?}, derived utc {:?}",
        latest.audit_time_committed.text, latest.audit_time_committed.utc_seconds
    );

    // History is oldest-first -- the order `REVISION_HISTORY` requires
    // (`db:V8.7a`). openEHR contradicts itself about this in prose; the
    // `most_recent_version` postcondition settles it.
    let history = store.all_versions(&container)?;
    println!("history    {} versions, oldest first", history.len());

    // Point-in-time read: which version was current at 09:02, between the two
    // commits?
    let at = DvDateTime::new("2026-08-01T09:02:00Z")?;
    println!("at 09:02   {}", store.version_at_time(&container, &at)?.uid);

    // ---- 5. The one query the index exists for ---------------------------
    //
    // `AQL`'s `CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]`.
    // Archetyped content is stored as canonical JSON rather than shredded into
    // columns (`db:P6.10`), so the queryable surface is this index over
    // Reference-Model attributes -- not the document body.
    let found =
        store.find_compositions_by_archetype(&ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1")?;
    println!(
        "indexed    {} composition(s) of that archetype",
        found.len()
    );

    // ---- 5a. An AQL query, executed ------------------------------------
    //
    // `openehr_store::aql` runs a bounded subset of AQL against any `Store`:
    // the index narrows the candidates, and each path is resolved on the
    // record itself. The paths are openEHR's own spelling — the code under a
    // coded text's `defining_code`, the composer's `name` — and the record
    // answers with its current version only, not the one it amended.
    let query: openehr::aql::AqlQuery = "
        SELECT c/name/value AS title, c/composer/name AS composer
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        WHERE c/category/defining_code/code_string = '433'
        LIMIT 10
    "
    .parse()?;
    let parameters = std::collections::HashMap::from([(
        "ehrUid".to_owned(),
        openehr::aql::Literal::String(ehr_id.to_string()),
    )]);
    let result = openehr_store::aql::execute(&store, &query, &parameters)?;
    assert_eq!(result.columns, ["title", "composer"]);
    assert_eq!(
        result.rows.len(),
        1,
        "one record, answered by its current version"
    );
    // The index holds a row for each committed version; the answer is the
    // amendment, not the version it replaced.
    assert_eq!(
        result.rows[0][0],
        openehr_store::aql::Cell::Str("Encounter 2".to_owned())
    );
    println!("AQL        {:?} -> {:?}", result.columns, result.rows[0]);

    // ---- 6. The commit rules refuse what they should ---------------------
    //
    // A version naming a predecessor that is not the head. Two clinicians
    // amending the same composition from the same starting point is the case
    // this catches, and it is a lost-update bug in any store that does not.
    let stale: Version<Composition> = sample_version(3, Some(1), 10);
    match store.commit_composition(&ehr_id, &stale, CONTRIBUTION) {
        Err(StoreError::Commit(e)) => println!("refused    stale predecessor: {e}"),
        other => panic!("a stale predecessor must be refused, got {other:?}"),
    }

    // ---- 7. Tamper-evidence ----------------------------------------------
    //
    // Every version carries a digest over its content, chained to the version
    // before it, so altering or removing one in the *middle* invalidates
    // everything after it (`db:M3.16`).
    //
    // The chain cannot detect **truncation**: delete the newest version and
    // what remains is a shorter chain that verifies perfectly. The checkpoint
    // closes that gap, and only if it is published somewhere the database
    // administrator does not control (`db:M3.16c`) -- one stored beside the
    // data it attests to is worth nothing.
    //
    // It carries a count, a head digest, and an identifier, and **no clinical
    // content**, so it is safe to ship to a log or a witness that must never
    // hold patient data.
    println!("checkpoint {}", store.chain_checkpoint(&container)?);

    // ---- 8. Append-only is enforced by the database ----------------------
    //
    // Not by this crate's code: by triggers in the DDL. A store is not the only
    // thing with a connection, and a rule enforced only in Rust is a rule an
    // administrator with `psql` does not have.
    let uid: ObjectVersionId = format!("{RECORD}::ehr1.example.org::1").parse()?;
    let direct = store.connection().execute(
        "UPDATE openehr_version SET lifecycle_state_code = '523' WHERE uid = ?1",
        [uid.to_string()],
    );
    match direct {
        Err(e) => println!("refused    direct UPDATE: {e}"),
        Ok(n) => panic!("append-only must refuse an UPDATE, but it changed {n} row(s)"),
    }

    // And the row is intact -- which is the half a refusal alone does not
    // prove (`C0.12`).
    let after = store.get_version(&uid)?;
    assert_eq!(after.lifecycle_state_code, latest_state(&history));
    println!("intact     version 1 unchanged after the refused UPDATE");

    Ok(())
}

/// The lifecycle state version 1 was committed with, read from the history
/// rather than restated, so this assertion cannot drift from the fixture.
fn latest_state(history: &[openehr_store::record::VersionRow]) -> String {
    history
        .first()
        .expect("the history has at least one version")
        .lifecycle_state_code
        .clone()
}
