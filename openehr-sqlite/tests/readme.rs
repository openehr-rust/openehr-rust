//! `README.md`'s fragment, compiled and run with its context filled in
//! (`lib:A-124`). `scripts/check-docs.py` fails if the fragment and the body
//! below differ other than in whitespace.

use openehr::base::HierObjectId;
use openehr::rm::data_types::DvDateTime;
use openehr_store::conformance::{CONTRIBUTION, RECORD, sample_version};

// The fragment's `use` lines follow the `let`s that supply its context, so
// it stays one contiguous run of text for `check-docs.py`.
#[allow(clippy::items_after_statements)]
#[test]
fn the_readme_fragment_runs() -> Result<(), Box<dyn std::error::Error>> {
    let uid = CONTRIBUTION;
    let version = sample_version(1, None, 0);
    let container: HierObjectId = RECORD.parse()?;
    let at = DvDateTime::new("2026-08-01T12:00:00Z")?;

    use openehr_sqlite::SqliteStore;
    use openehr_store::{Store, conformance};

    let mut store = SqliteStore::in_memory()?;
    store.install()?;

    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr)?;
    store.create_contribution(ehr.ehr_id(), &conformance::sample_contribution(uid, &[1]))?;
    // `version.contribution()` must name `uid` as a CONTRIBUTION (`db:H5.22`).
    store.commit_composition(ehr.ehr_id(), &version, uid)?;

    // The record as it stood at a moment in time.
    let then = store.version_at_time(&container, &at)?;

    assert_eq!(then.uid, version.uid().to_string());
    Ok(())
}
