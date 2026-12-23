//! Concurrency, tested adversarially rather than assumed (`db:T11.6`).
//!
//! Every other test in this crate drives one store from one thread, which
//! cannot distinguish "the commit rules hold" from "the commit rules hold when
//! nothing else is happening". `db:D-02` recorded both concurrency requirements
//! as unverified for exactly that reason; this file is what closes it.
//!
//! These tests use a **file** database with a connection per thread. An
//! in-memory database is private to its connection, so a concurrent test
//! against `in_memory()` would run N independent databases and pass without
//! testing anything — the same shape as a guard whose list is incomplete.

use openehr::base::HierObjectId;
use openehr_sqlite::SqliteStore;
use openehr_store::{Store, StoreError, conformance};
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

/// A unique database path for one test.
fn scratch(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "openehr-concurrency-{}-{name}.sqlite3",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&p);
    p
}

fn container() -> HierObjectId {
    HierObjectId::from_uid_str(conformance::RECORD).expect("literal")
}

/// Every version either test commits, declared up front (`db:H5.22`): versions
/// 1 to 24 from the fixture's own system, and version 2 from each racing
/// writer's.
fn declared() -> Vec<String> {
    (1..=24)
        .map(conformance::composition_version_uid)
        .chain((0..8).map(|i| format!("{}::writer-{i}.example.org::2", conformance::RECORD)))
        .collect()
}

/// Whether a losing writer's error is one `db:H5.4` allows: a commit refusal,
/// or SQLite's lock error after the busy timeout ran out.
///
/// The second was decided by the owner on 2026-12-16, after run 49678934068
/// failed on an overloaded runner (a 180 s suite that takes 1 s): a writer that
/// waits longer than `SqliteStore::open`'s five-second busy timeout never takes
/// the write lock, so no commit rule ever ran for it. It did not lose a rule;
/// it ran out of time. Reporting that as `Commit` would claim a rule decision
/// that was never made. What is still refused is any other engine error: the
/// match is on SQLite's own message, not on `Engine` as a whole, so a loser
/// that reached the unique index and surfaced as an engine error (`db:D-06`)
/// still fails here.
fn allowed_loser_error(error: &StoreError) -> bool {
    match error {
        StoreError::Commit(_) => true,
        StoreError::Engine { engine, message } => {
            *engine == "SQLite" && message == "database is locked"
        }
        _ => false,
    }
}

/// Installs the schema, an EHR, a contribution, and version 1.
fn seeded(path: &std::path::Path) {
    let mut store = SqliteStore::open(path).expect("open");
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            ehr.ehr_id(),
            &conformance::sample_contribution_declaring("c1", &declared()),
        )
        .expect("contribution");
    store
        .commit_composition(
            ehr.ehr_id(),
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(1, None, 0),
                "c1",
            ),
            "c1",
        )
        .expect("version 1");
}

/// `H5.4`: N racing commits to one position in a version tree produce exactly
/// one success and N−1 refusals, and the refusals are **commit refusals** —
/// not engine errors — except a writer that timed out waiting for the lock
/// (`allowed_loser_error`).
///
/// The distinction matters. A caller that gets `Commit` knows another writer
/// won and can re-read and retry against the new head. A caller that gets
/// `Engine("database is locked")` knows only that something went wrong, and the
/// version tree is exactly the place where guessing is not allowed.
#[test]
fn racing_commits_to_one_position_produce_one_winner() {
    const WRITERS: usize = 8;
    let path = scratch("race");
    seeded(&path);

    let barrier = Arc::new(Barrier::new(WRITERS));
    let outcomes: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..WRITERS)
            .map(|i| {
                let path = path.clone();
                let barrier = Arc::clone(&barrier);
                let minute = u32::try_from(i).expect("writer count fits");
                scope.spawn(move || {
                    let mut store = SqliteStore::open(&path).expect("open");
                    let ehr_id = container();
                    let creating_system_id = format!("writer-{i}.example.org");
                    let version = conformance::sample_version_for_system(
                        2,
                        Some(1),
                        10 + minute,
                        &creating_system_id,
                    );
                    barrier.wait();
                    store.commit_composition(
                        &ehr_id,
                        &openehr_store::conformance::in_contribution(&version, "c1"),
                        "c1",
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("thread"))
            .collect()
    });

    let winners = outcomes.iter().filter(|r| r.is_ok()).count();
    assert_eq!(
        winners, 1,
        "exactly one writer may take a position in a version tree; {winners} did"
    );

    for outcome in &outcomes {
        if let Err(error) = outcome {
            assert!(
                allowed_loser_error(error),
                "a losing writer must be refused by the commit rules, \
                 or time out on the lock, not fail in the engine: {error}"
            );
        }
    }

    // The tree must read back intact: two versions, no more.
    let store = SqliteStore::open(&path).expect("open");
    let all = store.all_versions(&container()).expect("all_versions");
    assert_eq!(all.len(), 2, "the version tree gained a duplicate position");
    assert_ne!(
        all[1].creating_system_id,
        conformance::SYSTEM,
        "the winning version must prove the race used a distinct version UID"
    );
    let _ = std::fs::remove_file(&path);
}

/// `R4.5`: a reader looping against a writer never observes a torn commit.
///
/// A commit writes the version row and its index row in one transaction
/// (`db:R4.4`). If a reader can see the first without the second, the record is
/// briefly present and unfindable — which reads as data loss to anyone querying
/// by archetype.
#[test]
fn a_reader_never_observes_a_torn_commit() {
    const COMMITS: u32 = 24;
    let path = scratch("torn");
    seeded(&path);
    let ehr_id = container();

    std::thread::scope(|scope| {
        let writer_path = path.clone();
        let writer = scope.spawn(move || {
            let mut store = SqliteStore::open(&writer_path).expect("open");
            let id = container();
            for n in 2..=COMMITS {
                let version = conformance::sample_version(n, Some(n - 1), n);
                store
                    .commit_composition(
                        &id,
                        &openehr_store::conformance::in_contribution(&version, "c1"),
                        "c1",
                    )
                    .unwrap_or_else(|e| panic!("writer failed at version {n}: {e}"));
            }
        });

        let reader_path = path.clone();
        let reader = scope.spawn(move || {
            let store = SqliteStore::open(&reader_path).expect("open");
            let id = container();
            for _ in 0..400 {
                let Ok(head) = store.latest_version(&id) else {
                    continue;
                };
                // Every version the reader can see must have its index row.
                let indexed = store
                    .find_compositions_by_archetype(&ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1")
                    .expect("archetype query");
                assert!(
                    indexed.iter().any(|row| row.version_uid == head.uid),
                    "read a version ({}) whose index row was not visible — a torn commit",
                    head.uid
                );
            }
        });

        writer.join().expect("writer");
        reader.join().expect("reader");
    });

    let store = SqliteStore::open(&path).expect("open");
    let all = store.all_versions(&container()).expect("all_versions");
    assert_eq!(all.len(), COMMITS as usize, "a commit was lost");
    let _ = std::fs::remove_file(&path);
}

/// Commit version 2 on a second connection just as SQLite produces the count
/// row. WAL lets the writer finish while the reader holds its snapshot.
fn check_page_snapshot(name: &str, read_page: impl Fn(&SqliteStore) -> (usize, usize)) {
    use rusqlite::trace::{TraceEvent, TraceEventCodes};

    let path = scratch(name);
    seeded(&path);
    let mut connection = rusqlite::Connection::open(&path).expect("reader");
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .expect("WAL");
    let mut writer = Some(SqliteStore::open(&path).expect("writer"));
    connection
        .trace_v2(
            TraceEventCodes::SQLITE_TRACE_ROW,
            Some(move |event: TraceEvent<'_>| {
                if let TraceEvent::Row(statement) = event
                    && statement.sql().starts_with("SELECT count(*)")
                    && let Some(mut store) = writer.take()
                {
                    store
                        .commit_composition(
                            &container(),
                            &openehr_store::conformance::in_contribution(
                                &conformance::sample_version(2, Some(1), 1),
                                "c1",
                            ),
                            "c1",
                        )
                        .expect("concurrent commit");
                }
            }),
        )
        .expect("install trace");
    let reader = SqliteStore::from_connection(connection).expect("store");
    let during_commit = read_page(&reader);
    assert_eq!(read_page(&reader), (2, 2), "writer committed version 2");
    assert_eq!(during_commit, (1, 1), "page and total describe version 1");
    drop(reader);
    std::fs::remove_file(path).expect("remove fixture");
}

#[test]
fn history_page_and_total_share_a_snapshot() {
    check_page_snapshot("history-page", |store| {
        let page = store
            .versions_page_in(&container(), &container(), "COMPOSITION", 0, 10)
            .expect("history");
        (page.total, page.rows.len())
    });
}

#[test]
fn search_page_and_total_share_a_snapshot() {
    check_page_snapshot("search-page", |store| {
        let page = store
            .find_compositions_by_archetype_page(
                &container(),
                "openEHR-EHR-COMPOSITION.encounter.v1",
                0,
                10,
            )
            .expect("search");
        (page.total, page.rows.len())
    });
}

/// Two writers racing with distinct tree positions (`trunk=2` vs `trunk=3`)
/// that both name `v1` as predecessor must still serialize: neither collides on
/// `ix_version_container_trunk`, so without a transaction starting before the
/// head read both would link `chain_previous` to `v1` and corrupt the
/// append-only hash chain (`db:H5.4`, `db:M3.16`).
#[test]
fn racing_non_colliding_successors_preserve_the_hash_chain() {
    use openehr_store::integrity;

    for round in 0..8 {
        let path = scratch(&format!("non-colliding-{round}"));
        seeded(&path);
        let barrier = Arc::new(Barrier::new(2));
        let outcomes: Vec<_> = std::thread::scope(|scope| {
            let h1 = {
                let path = path.clone();
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    let mut store = SqliteStore::open(&path).expect("open");
                    let v = conformance::sample_version(2, Some(1), 10);
                    barrier.wait();
                    store.commit_composition(
                        &container(),
                        &openehr_store::conformance::in_contribution(&v, "c1"),
                        "c1",
                    )
                })
            };
            let h2 = {
                let path = path.clone();
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    let mut store = SqliteStore::open(&path).expect("open");
                    let v = conformance::sample_version(3, Some(1), 11);
                    barrier.wait();
                    store.commit_composition(
                        &container(),
                        &openehr_store::conformance::in_contribution(&v, "c1"),
                        "c1",
                    )
                })
            };
            vec![h1.join().expect("t1"), h2.join().expect("t2")]
        });

        let winners = outcomes.iter().filter(|r| r.is_ok()).count();
        assert_eq!(
            winners, 1,
            "round {round}: expected 1 winner, got {outcomes:?}"
        );
        for outcome in &outcomes {
            if let Err(err) = outcome {
                assert!(
                    allowed_loser_error(err),
                    "round {round}: loser must fail with Commit or a lock \
                     timeout, got {err}"
                );
            }
        }
        let store = SqliteStore::open(&path).expect("open");
        let all = store.all_versions(&container()).expect("all_versions");
        assert_eq!(all.len(), 2, "round {round}: expected 2 versions");
        assert!(
            integrity::verify_versions(&all, &[]).is_intact(),
            "round {round}: hash chain corrupted: {:?}",
            integrity::verify_versions(&all, &[])
        );
        let _ = std::fs::remove_file(&path);
    }
}

/// The lock error `allowed_loser_error` admits is the one SQLite really
/// gives: a writer that cannot take the write lock before its busy timeout runs
/// out. Without this the accepted string could drift from the engine's and the
/// widened assertion would admit nothing, or the wrong thing, unnoticed.
#[test]
fn a_writer_that_outwaits_the_lock_gets_the_allowed_lock_error() {
    let path = scratch("lock-timeout");
    seeded(&path);
    let holder = rusqlite::Connection::open(&path).expect("holder");
    holder
        .execute_batch("BEGIN IMMEDIATE")
        .expect("take the write lock");

    let waiter = rusqlite::Connection::open(&path).expect("waiter");
    waiter
        .pragma_update(None, "busy_timeout", 0)
        .expect("zero timeout");
    let mut store = SqliteStore::from_connection(waiter).expect("store");
    let error = store
        .commit_composition(
            &container(),
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(2, Some(1), 10),
                "c1",
            ),
            "c1",
        )
        .expect_err("the write lock is held");
    assert!(
        allowed_loser_error(&error),
        "SQLite's lock error is not the one H5.4 admits: {error}"
    );
    assert!(
        !matches!(error, StoreError::Commit(_)),
        "a timed-out writer ran no commit rule, so it cannot be a Commit: {error}"
    );

    holder.execute_batch("ROLLBACK").expect("release");
    drop(store);
    let _ = std::fs::remove_file(&path);
}

/// Deterministic proof that `commit_composition` checks `ehr_is_modifiable` and
/// `head` inside a write-acquiring transaction: a second connection attempting
/// to deactivate the EHR or commit a rival successor while the head query runs
/// is blocked by the active write lock rather than slipping in between check
/// and insert.
#[test]
fn pre_commit_checks_run_inside_a_write_transaction() {
    use openehr_store::integrity;
    use rusqlite::trace::{TraceEvent, TraceEventCodes};

    let path = scratch("pre-commit-tx");
    seeded(&path);
    let mut connection = rusqlite::Connection::open(&path).expect("writer a");
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .expect("WAL");

    let rival_path = path.clone();
    let mut rival_attempted = false;
    let rival_succeeded = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rival_succeeded_cb = Arc::clone(&rival_succeeded);
    connection
        .trace_v2(
            TraceEventCodes::SQLITE_TRACE_ROW,
            Some(move |event: TraceEvent<'_>| {
                if let TraceEvent::Row(statement) = event
                    && statement
                        .sql()
                        .starts_with("SELECT uid, trunk_version FROM openehr_version")
                    && !rival_attempted
                {
                    rival_attempted = true;
                    // Rival tries to commit trunk=3 (distinct tree position, same predecessor v1)
                    // with zero busy timeout so it fails immediately if Writer A holds the write lock.
                    let rival_conn = rusqlite::Connection::open(&rival_path).expect("rival");
                    rival_conn
                        .pragma_update(None, "busy_timeout", 0)
                        .expect("zero timeout");
                    let mut rival = SqliteStore::from_connection(rival_conn).expect("rival store");
                    if rival
                        .commit_composition(
                            &container(),
                            &openehr_store::conformance::in_contribution(
                                &conformance::sample_version(3, Some(1), 12),
                                "c1",
                            ),
                            "c1",
                        )
                        .is_ok()
                    {
                        rival_succeeded_cb.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                }
            }),
        )
        .expect("trace");

    let mut store = SqliteStore::from_connection(connection).expect("store");
    store
        .commit_composition(
            &container(),
            &openehr_store::conformance::in_contribution(
                &conformance::sample_version(2, Some(1), 10),
                "c1",
            ),
            "c1",
        )
        .expect("writer a commits");
    assert!(
        !rival_succeeded.load(std::sync::atomic::Ordering::SeqCst),
        "a rival writer committed between head lookup and INSERT"
    );
    let all = store.all_versions(&container()).expect("all_versions");
    assert_eq!(all.len(), 2);
    assert!(
        integrity::verify_versions(&all, &[]).is_intact(),
        "hash chain broken: {:?}",
        integrity::verify_versions(&all, &[])
    );
    drop(store);
    let _ = std::fs::remove_file(&path);
}

/// `db:H5.23`, `db:H5.25`, `db:D-56`: a `COMMIT` that fails leaves nothing
/// behind. A second connection holds a read transaction, so SQLite refuses the
/// commit and keeps the transaction open. Until this was fixed the store then
/// answered with the EHR it had not saved, and refused every later write.
#[test]
fn a_commit_another_reader_blocks_leaves_no_trace_and_can_be_retried() {
    let path = scratch("blocked-commit");
    let connection = rusqlite::Connection::open(&path).expect("open");
    connection
        .busy_timeout(std::time::Duration::from_millis(50))
        .expect("timeout");
    let mut store = SqliteStore::from_connection(connection).expect("store");
    store.install().expect("install");

    let ehr = conformance::sample_ehr();
    let contribution_uid = "9E107D9D-3722-4EA4-A8DB-0F79A9B4E5D2";
    let contribution = conformance::sample_contribution_of(contribution_uid, &[], &[1]);
    let status = conformance::in_contribution(
        &conformance::sample_ehr_status_version(1, None, 5, true),
        &contribution.uid().to_string(),
    );

    let reader = rusqlite::Connection::open(&path).expect("open reader");
    let count = || -> i64 {
        reader
            .query_row("SELECT count(*) FROM openehr_ehr", [], |row| row.get(0))
            .expect("count")
    };
    reader.execute_batch("BEGIN").expect("begin");
    assert_eq!(count(), 0);

    let blocked = store.create_ehr_with_status(&ehr, &contribution, &status);
    assert!(
        matches!(&blocked, Err(StoreError::Engine { message, .. }) if message.contains("locked")),
        "{blocked:?}"
    );
    assert!(
        matches!(
            store.get_ehr(ehr.ehr_id()),
            Err(StoreError::NotFound { .. })
        ),
        "the store answers with an EHR it did not save"
    );

    reader.execute_batch("ROLLBACK").expect("end read");
    store
        .create_ehr_with_status(&ehr, &contribution, &status)
        .expect("the same change succeeds once the reader has finished");
    assert_eq!(count(), 1);
    let _ = std::fs::remove_file(&path);
}
