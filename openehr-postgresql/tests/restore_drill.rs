//! PostgreSQL restore drill (`db:O10.6`, `db:O10.19`, `db:O10.20`).
//! Keep a checkpoint per composition outside the database and compare it
//! with the restored history through a read-only connection.
//!
//! Compare a logical dump at version 3 with recovery from a physical
//! base backup at version 1 and archived WAL up to a named restore point.
//! Drop the source after version 4. Both restored databases must contain
//! exactly versions 1–3. The last two must have come from WAL in the second
//! cluster, and version 4 must be absent even though it was archived.
//!
//! See <https://www.postgresql.org/docs/18/continuous-archiving.html>.
//! Timings cover this fixture only (`W0.35`).

use openehr::base::HierObjectId;
use openehr::rm::common::OriginalVersion;
use openehr::rm::data_types::DvDateTime;
use openehr::terminology::version_lifecycle_state;
use openehr_postgresql::PostgresqlStore;
use openehr_store::{Store as _, conformance, integrity};
use std::process::Command;
use std::time::Instant;

const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";
const SOURCE: &str = "openehr_drill_source";
const RESTORED: &str = "openehr_drill_restored";
const PRIMARY: &str = "OPENEHR_POSTGRESQL_URL";
const RECOVERY: &str = "OPENEHR_POSTGRESQL_RECOVERY_URL";
const READ_ONLY: &str = "options='-c default_transaction_read_only=on'";
const DUMP: &str = "/tmp/openehr-drill.dump";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} or run scripts/verify-store.sh"))
}

/// The connection string for `database`, from the one `verify-store.sh` sets,
/// with `extra` appended.
fn params(endpoint: &str, database: &str, extra: &str) -> String {
    let base = env(endpoint);
    let replaced = base.replace("dbname=openehr", &format!("dbname={database}"));
    assert_ne!(replaced, base, "the URL names dbname=openehr");
    format!("{replaced} {extra}")
}

fn connect(endpoint: &str, database: &str, extra: &str) -> PostgresqlStore {
    let ca = std::fs::read(env("OPENEHR_POSTGRESQL_CA")).expect("read test CA");
    PostgresqlStore::connect_with_ca(&params(endpoint, database, extra), &ca)
        .expect("verified TLS connect")
}

/// Runs a PostgreSQL client tool inside the server's container, as an
/// operator's backup job would run it beside the server.
fn tool(args: &[&str]) -> String {
    let container = env("OPENEHR_POSTGRESQL_CONTAINER");
    let runtime = std::env::var("CONTAINER").unwrap_or_else(|_| "podman".to_owned());
    let out = Command::new(runtime)
        .args([
            "exec",
            "-e",
            &format!("PGPASSWORD={}", env("OPENEHR_POSTGRESQL_PASSWORD")),
        ])
        .arg(container)
        .args(args)
        .output()
        .expect("the container runtime runs");
    assert!(
        out.status.success(),
        "{args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .expect("client output")
        .trim()
        .to_owned()
}

fn psql(sql: &str) {
    tool(&[
        "psql",
        "-h",
        "127.0.0.1",
        "-U",
        "postgres",
        "-d",
        "openehr",
        "-v",
        "ON_ERROR_STOP=1",
        "-c",
        sql,
    ]);
}

/// Keep WAL out of the backup. Only the archive can supply it on recovery.
fn base_backup() -> String {
    let base = tool(&["mktemp", "-d", "/tmp/openehr-restore.XXXXXXXX"]);
    tool(&[
        "pg_basebackup",
        "-h",
        "/run/postgresql",
        "-U",
        "postgres",
        "--checkpoint=fast",
        "--wal-method=none",
        "-D",
        &base,
    ]);
    base
}

/// A separate one-version composition and contribution for each additional
/// witness. Use the normal commit path so indexes and chain rows are present.
fn populate(
    store: &mut PostgresqlStore,
    ehr: &HierObjectId,
    range: std::ops::Range<u32>,
) -> Vec<(HierObjectId, String)> {
    range
        .map(|n| {
            let container = HierObjectId::from_uid_str(&format!("11111111-3333-4444-8555-{n:012}"))
                .expect("container id");
            let change = format!("22222222-3333-4444-8555-{n:012}");
            let uid = format!("{container}::{}::1", conformance::SYSTEM);
            let contribution =
                conformance::sample_contribution_declaring(&change, std::slice::from_ref(&uid));
            store
                .create_contribution(ehr, &contribution)
                .expect("contribution");
            let sample =
                conformance::in_contribution(&conformance::sample_version(1, None, 5), &change);
            let version = OriginalVersion::new(
                uid.parse().expect("version id"),
                None,
                version_lifecycle_state::COMPLETE,
                Some(conformance::sample_composition(&format!(
                    "Encounter record {n}"
                ))),
                sample.commit_audit().clone(),
                sample.contribution().clone(),
            )
            .expect("original version");
            store
                .commit_composition(ehr, &version.into(), &change)
                .expect("additional commit");
            let witness = store
                .chain_checkpoint(&container)
                .expect("additional checkpoint");
            (container, witness)
        })
        .collect()
}

#[test]
#[ignore = "needs the server and container scripts/verify-store.sh provisions"]
fn dump_and_wal_recover_the_same_witnessed_prefix() {
    let container = HierObjectId::from_uid_str(conformance::RECORD).expect("literal");
    psql(&format!("DROP DATABASE IF EXISTS {SOURCE} WITH (FORCE)"));
    psql(&format!("DROP DATABASE IF EXISTS {RESTORED} WITH (FORCE)"));
    psql(&format!("CREATE DATABASE {SOURCE}"));

    // A live store with three versions of one composition.
    let mut live = connect(PRIMARY, SOURCE, "");
    live.install().expect("install");
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    live.create_ehr(&ehr).expect("ehr");
    live.create_contribution(
        &ehr_id,
        &conformance::sample_contribution(CONTRIBUTION, &[1, 2, 3, 4]),
    )
    .expect("contribution");
    let commit = |live: &mut PostgresqlStore, n, preceding| {
        live.commit_composition(
            &ehr_id,
            &conformance::in_contribution(
                &conformance::sample_version(n, preceding, n * 5),
                CONTRIBUTION,
            ),
            CONTRIBUTION,
        )
        .expect("commit");
    };
    let extra: u32 = std::env::var("OPENEHR_RESTORE_COMPOSITIONS")
        .map_or(2, |n| n.parse().expect("number of additional compositions"));
    let mut witnesses = populate(&mut live, &ehr_id, 0..extra / 2);
    commit(&mut live, 1, None);
    let started = Instant::now();
    let base = base_backup();
    let base_elapsed = started.elapsed();
    witnesses.extend(populate(&mut live, &ehr_id, extra / 2..extra));
    commit(&mut live, 2, Some(1));
    commit(&mut live, 3, Some(2));

    // The witness, kept outside the database (`db:M3.16c`).
    let witness = live.chain_checkpoint(&container).expect("checkpoint");

    psql("SELECT pg_create_restore_point('openehr_drill')");

    // The dump, taken while the store stays connected, then a commit after it.
    let started = Instant::now();
    tool(&[
        "pg_dump",
        "-h",
        "127.0.0.1",
        "-U",
        "postgres",
        "-Fc",
        "-d",
        SOURCE,
        "-f",
        DUMP,
    ]);
    let backup_elapsed = started.elapsed();
    commit(&mut live, 4, Some(3));
    assert_eq!(live.all_versions(&container).expect("history").len(), 4);
    drop(live);
    psql(&format!("DROP DATABASE {SOURCE} WITH (FORCE)"));

    // Restore in isolation: a new database, the dump alone, opened read-only.
    let started = Instant::now();
    psql(&format!("CREATE DATABASE {RESTORED}"));
    tool(&[
        "pg_restore",
        "-h",
        "127.0.0.1",
        "-U",
        "postgres",
        "--exit-on-error",
        "-d",
        RESTORED,
        DUMP,
    ]);
    verify(
        connect(PRIMARY, RESTORED, READ_ONLY),
        &container,
        &witness,
        &witnesses,
    );
    let restore_elapsed = started.elapsed();
    psql(&format!("DROP DATABASE {RESTORED} WITH (FORCE)"));

    let started = Instant::now();
    tool(&[
        "sh",
        "-c",
        include_str!("restore_wal.sh"),
        "restore-wal",
        &base,
    ]);
    verify(
        connect(RECOVERY, SOURCE, READ_ONLY),
        &container,
        &witness,
        &witnesses,
    );
    let recovery_elapsed = started.elapsed();
    tool(&["pg_ctl", "-D", &base, "-m", "fast", "-w", "stop"]);
    tool(&["rm", "-r", "--", &base]);
    eprintln!(
        "restore drill (PostgreSQL, {extra} additional compositions): pg_dump {backup_elapsed:?}, restore and verify \
         {restore_elapsed:?}, base backup {base_elapsed:?}, WAL recovery and verify \
         {recovery_elapsed:?}, last recoverable commit {}",
        witness.rsplit(' ').next().unwrap_or_default()
    );
}

fn verify(
    mut restored: PostgresqlStore,
    container: &HierObjectId,
    witness: &str,
    additional: &[(HierObjectId, String)],
) {
    for (id, expected) in additional {
        let rows = restored.all_versions(id).expect("additional history");
        assert_eq!(rows.len(), 1, "{id}");
        let verdict = integrity::verify_versions(&rows, &[]);
        assert!(verdict.is_intact(), "{id}: {verdict:?}");
        assert_eq!(
            &restored.chain_checkpoint(id).expect("checkpoint"),
            expected
        );
    }
    let total: i64 = restored
        .client()
        .query_one("SELECT count(*) FROM openehr_version", &[])
        .expect("total version count")
        .get(0);
    assert_eq!(total, i64::try_from(additional.len()).unwrap() + 3);
    let rows = restored.all_versions(container).expect("history");
    let verdict = integrity::verify_versions(&rows, &[]);
    let checkpoint = restored.chain_checkpoint(container).expect("checkpoint");
    let at_twelve = restored
        .version_at_time(
            container,
            &DvDateTime::new("2026-08-01T09:12:00Z").expect("literal"),
        )
        .expect("historical read");
    let recorded: i64 = restored
        .client()
        .query_one(
            "SELECT max(version)::bigint FROM openehr_schema_version",
            &[],
        )
        .expect("schema version")
        .get(0);
    // The session really is read-only: a write is refused by the server.
    let write = restored
        .client()
        .batch_execute("CREATE TABLE drill_probe (x int)");

    assert_eq!(rows.len(), 3, "the post-backup commit must be absent");
    assert!(verdict.is_intact(), "{verdict:?}");
    assert_eq!(
        checkpoint, witness,
        "the restored chain must match the witness byte for byte"
    );
    assert!(
        witness.ends_with(&format!(
            "{}::{}::3",
            conformance::RECORD,
            conformance::SYSTEM
        )),
        "last recoverable commit: {witness}"
    );
    // 09:12 lies between version 2 (09:10) and version 3 (09:15).
    assert!(at_twelve.uid.ends_with("::2"), "{}", at_twelve.uid);
    assert!(
        at_twelve
            .data_json
            .as_deref()
            .is_some_and(|j| j.contains("Encounter 2")),
        "the historical version carries its content"
    );
    assert_eq!(
        recorded,
        openehr_store::schema::SCHEMA_VERSION,
        "the restored database records this build's schema version"
    );
    let error = write.expect_err("the restored session must be read-only");
    assert_eq!(
        error.code(),
        Some(&postgres::error::SqlState::READ_ONLY_SQL_TRANSACTION)
    );
}
