//! A connection lost **partway through** an operation (`db:H5.23`, `db:R4.4`).
//!
//! `lost_connection.rs` calls each method on a session that is already dead,
//! so each fails at its first statement. A commit is about ten statements, and
//! a network can fail between any two. Here a proxy stands between the store
//! and the server and closes both sides after a set number of TLS records from the
//! client. Each operation is repeated with one more record allowed each time,
//! until it succeeds, so the connection is lost once at every point it can be.
//!
//! At every one of them the caller must get an engine error, and the server
//! must hold nothing of the change. The record that finds the connection
//! closed is never delivered, so a lost `COMMIT` here is one the server did not
//! receive. A `COMMIT` that arrives and whose answer is lost is a different
//! case, which no client can tell apart, and is not tested.
//!
//! `#[ignore]`d for the same reason `tests/store.rs` is; see that file's
//! module doc for how to provision a server.

use openehr::base::HierObjectId;
use openehr::rm::data_types::DvDateTime;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Result, Store as _, StoreError, conformance};
use std::io::{Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";
const ARCHETYPE: &str = "openEHR-EHR-COMPOSITION.encounter.v1";
/// Far more records than any one operation sends. Reaching it means the
/// operation never succeeded.
const LIMIT: usize = 200;

fn connect_to(params: &str) -> PostgresqlStore {
    let ca = std::fs::read(
        std::env::var("OPENEHR_POSTGRESQL_CA")
            .expect("set OPENEHR_POSTGRESQL_CA or run scripts/verify-store.sh"),
    )
    .expect("read test CA");
    PostgresqlStore::connect_with_ca(params, &ca).expect("verified TLS connect")
}

fn params() -> String {
    std::env::var("OPENEHR_POSTGRESQL_URL")
        .expect("set OPENEHR_POSTGRESQL_URL or run scripts/verify-store.sh")
}

/// A store whose connection closes once it has sent `allowed` more records.
fn cut_after(allowed: usize) -> PostgresqlStore {
    let params = params();
    let port = params
        .split_whitespace()
        .find_map(|p| p.strip_prefix("port="))
        .expect("the URL names a port");
    let server = TcpStream::connect(format!("127.0.0.1:{port}")).expect("reach the server");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the proxy");
    let proxy = listener.local_addr().expect("address").port();
    // Unlimited until the session is up: the handshake is not under test.
    let left = Arc::new(AtomicUsize::new(usize::MAX));
    let budget = Arc::clone(&left);
    std::thread::spawn(move || {
        let (client, _) = listener.accept().expect("accept the store");
        let (mut from_server, mut to_client) = (
            server.try_clone().expect("clone"),
            client.try_clone().expect("clone"),
        );
        std::thread::spawn(move || std::io::copy(&mut from_server, &mut to_client));
        let (mut from_client, mut to_server) = (&client, &server);
        // One TLS record is forwarded for each unit of the budget. A TCP read
        // is not a unit: it holds one record or several, as timing has it, so
        // the number of cut points changed from one run of the operation to the
        // next and a sweep could step from cutting a query straight to success,
        // never losing the `COMMIT` after it (`spec/audit.md` W-44). The record
        // header is not encrypted: one byte of type, two of version, two of
        // length.
        // Ahead of TLS the client sends PostgreSQL's 8-byte `SSLRequest`, which
        // is not a record.
        let mut request = [0; 8];
        from_client
            .read_exact(&mut request)
            .expect("the store's SSLRequest");
        to_server.write_all(&request).expect("forward it");
        let mut header = [0; 5];
        while from_client.read_exact(&mut header).is_ok() {
            let mut record = header.to_vec();
            record.resize(
                5 + usize::from(u16::from_be_bytes([header[3], header[4]])),
                0,
            );
            if from_client.read_exact(&mut record[5..]).is_err() {
                break;
            }
            // Spent before it is forwarded, so the store cannot set the budget
            // while the last record of the handshake is still being counted.
            let left = budget.load(Ordering::SeqCst);
            if left == 0 {
                break;
            }
            budget.store(left - 1, Ordering::SeqCst);
            if to_server.write_all(&record).is_err() {
                break;
            }
        }
        // Already closed, if the other side went first.
        let _ = client.shutdown(Shutdown::Both);
        let _ = server.shutdown(Shutdown::Both);
    });
    let store = connect_to(&params.replace(&format!("port={port}"), &format!("port={proxy}")));
    left.store(allowed, Ordering::SeqCst);
    store
}

/// Runs `operation` with the connection cut at each point in turn. Until it
/// succeeds it must be an engine error every time, and `unchanged` must hold.
fn at_every_point<T: std::fmt::Debug>(
    what: &str,
    mut operation: impl FnMut(&mut PostgresqlStore) -> Result<T>,
    unchanged: impl Fn(&PostgresqlStore) -> bool,
) -> T {
    let reader = connect_to(&params());
    for allowed in 0..LIMIT {
        match operation(&mut cut_after(allowed)) {
            Ok(done) => {
                assert!(allowed > 1, "{what} succeeded without a connection");
                return done;
            }
            Err(StoreError::Engine { .. }) => assert!(
                unchanged(&reader),
                "{what}, cut after {allowed} records, left something behind"
            ),
            Err(other) => panic!("{what}, cut after {allowed} records: {other:?}"),
        }
    }
    panic!("{what} did not succeed within {LIMIT} records");
}

/// A record with version 1 of a composition and of its status, and a
/// contribution that declares version 2 of each.
fn seeded() -> HierObjectId {
    let mut store = connect_to(&params());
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
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution_of(CONTRIBUTION, &[1, 2], &[1, 2]),
        )
        .expect("contribution");
    store
        .commit_ehr_status(
            &ehr_id,
            &conformance::in_contribution(
                &conformance::sample_ehr_status_version(1, None, 1, true),
                CONTRIBUTION,
            ),
            CONTRIBUTION,
        )
        .expect("status 1");
    store
        .commit_composition(
            &ehr_id,
            &conformance::in_contribution(&conformance::sample_version(1, None, 1), CONTRIBUTION),
            CONTRIBUTION,
        )
        .expect("composition 1");
    ehr_id
}

fn head(store: &PostgresqlStore, container: &HierObjectId) -> i64 {
    store.latest_version(container).expect("head").trunk_version
}

#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn an_amendment_cut_anywhere_is_an_engine_error_and_writes_nothing() {
    let ehr_id = seeded();
    let composition =
        conformance::in_contribution(&conformance::sample_version(2, Some(1), 2), CONTRIBUTION);
    let record = HierObjectId::from_uid_str(conformance::RECORD).expect("literal");
    at_every_point(
        "commit_composition",
        |store| store.commit_composition(&ehr_id, &composition, CONTRIBUTION),
        |reader| {
            // `db:R4.4`: neither the version nor its index row.
            let found = reader.find_compositions_by_archetype(&ehr_id, ARCHETYPE);
            head(reader, &record) == 1 && found.expect("search").len() == 1
        },
    );

    let status = conformance::in_contribution(
        &conformance::sample_ehr_status_version(2, Some(1), 2, true),
        CONTRIBUTION,
    );
    let container = HierObjectId::new(status.uid().object_id().clone(), None).expect("uid");
    at_every_point(
        "commit_ehr_status",
        |store| store.commit_ehr_status(&ehr_id, &status, CONTRIBUTION),
        |reader| head(reader, &container) == 1,
    );

    // The successful runs did what they said, and the chain survived the rest.
    let store = connect_to(&params());
    for container in [&record, &container] {
        assert_eq!(head(&store, container), 2);
        assert_eq!(store.all_versions(container).expect("versions").len(), 2);
    }
}

/// A partly read answer is not a short one: "no further versions" and "the
/// connection was lost" are different statements about a patient (`db:P6.15`).
#[test]
#[ignore = "needs a real PostgreSQL server, see tests/store.rs's own module doc"]
fn a_read_cut_anywhere_is_an_engine_error_never_a_shorter_answer() {
    let ehr_id = seeded();
    let record = HierObjectId::from_uid_str(conformance::RECORD).expect("literal");
    let at = DvDateTime::new("2030-01-01T00:00:00Z").expect("literal");

    let page = at_every_point(
        "versions_page_in",
        |store| store.versions_page_in(&ehr_id, &record, "COMPOSITION", 0, 10),
        |_| true,
    );
    assert_eq!((page.rows.len(), page.total), (1, 1));
    let page = at_every_point(
        "find_compositions_by_archetype_page",
        |store| store.find_compositions_by_archetype_page(&ehr_id, ARCHETYPE, 0, 10),
        |_| true,
    );
    assert_eq!((page.rows.len(), page.total), (1, 1));
    let version = at_every_point(
        "version_at_time",
        |store| store.version_at_time(&record, &at),
        |_| true,
    );
    assert_eq!(version.trunk_version, 1);
}
