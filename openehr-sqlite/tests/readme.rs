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

/// The tables and indexes in a store's database, as `SQLite` lists them.
fn installed_shape(store: &openehr_sqlite::SqliteStore) -> rusqlite::Result<(i64, i64)> {
    let count = |kind: &str| -> rusqlite::Result<i64> {
        store.connection().query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite_%'",
            [kind],
            |row| row.get(0),
        )
    };
    Ok((count("table")?, count("index")?))
}

/// `INSTALL.md`'s fragment, run, and its comment's counts checked against
/// what `install()` creates (`lib:A-125`): it said five tables, and there are six.
#[test]
fn the_install_fragment_creates_what_it_says() -> Result<(), Box<dyn std::error::Error>> {
    use openehr_sqlite::SqliteStore;
    use openehr_store::Store;

    let mut store = SqliteStore::in_memory()?; // or `SqliteStore::open(path)?`
    store.install()?; // idempotent: six tables and seven indexes

    assert_eq!(installed_shape(&store)?, (6, 7));
    store.install()?;
    assert_eq!(installed_shape(&store)?, (6, 7), "install() is idempotent");
    Ok(())
}
