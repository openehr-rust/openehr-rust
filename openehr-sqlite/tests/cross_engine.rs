//! `SQLite` against `PostgreSQL` (`db:X15.10`, `db:X15.11`).
//!
//! `#[ignore]`d: it needs a real server, which
//! `openehr-postgresql/scripts/verify-store.sh` provisions. It **drops the
//! openEHR tables** of whatever `OPENEHR_POSTGRESQL_URL` names.
//!
//! ```sh
//! sh openehr-postgresql/scripts/verify-store.sh \
//!   cargo test --manifest-path openehr-sqlite/Cargo.toml --test main cross_engine -- --ignored
//! ```
//!
//! It lives here, beside the dialect comparison, because this crate already
//! depends on `openehr-postgresql` for its tests.

use std::fmt::Write as _;

use openehr::base::HierObjectId;
use openehr::rm::common::{OriginalVersion, Version};
use openehr::rm::ehr::Composition;
use openehr::terminology::version_lifecycle_state;
use openehr_postgresql::PostgresqlStore;
use openehr_sqlite::SqliteStore;
use openehr_store::{ColTy, SCHEMA_VERSION_TABLE, Store, TABLES, Table, conformance, integrity};
use rusqlite::types::Value;

const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";

/// One stored value, with each engine's binding taken off.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cell {
    Null,
    Int(i64),
    Text(String),
    Bytes(Vec<u8>),
}

/// Every table but the version marker, whose one row records when it was
/// installed and so differs by design.
fn content_tables() -> impl Iterator<Item = &'static Table> {
    TABLES
        .iter()
        .filter(|table| table.name != SCHEMA_VERSION_TABLE.name)
}

fn column_list(table: &Table) -> String {
    let names: Vec<&str> = table.columns.iter().map(|c| c.name).collect();
    names.join(", ")
}

fn sqlite_rows(store: &SqliteStore, table: &Table) -> Vec<Vec<Cell>> {
    let sql = format!("SELECT {} FROM {}", column_list(table), table.name);
    let mut statement = store.connection().prepare(&sql).expect("prepare");
    let mut rows: Vec<Vec<Cell>> = statement
        .query_map([], |row| {
            (0..table.columns.len())
                .map(|i| {
                    Ok(match row.get::<_, Value>(i)? {
                        Value::Null => Cell::Null,
                        Value::Integer(n) => Cell::Int(n),
                        Value::Text(s) => Cell::Text(s),
                        Value::Blob(b) => Cell::Bytes(b),
                        Value::Real(r) => panic!("no column here is a real: {r}"),
                    })
                })
                .collect()
        })
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows");
    rows.sort();
    rows
}

fn postgresql_rows(store: &mut PostgresqlStore, table: &Table) -> Vec<Vec<Cell>> {
    let columns: Vec<String> = table
        .columns
        .iter()
        .map(|c| match c.ty {
            ColTy::Id(_)
            | ColTy::Text(_)
            | ColTy::LongText
            | ColTy::Json
            | ColTy::Instant
            | ColTy::Digest => c.name.to_owned(),
            ColTy::InstantUtc => format!("extract(epoch FROM {})::bigint", c.name),
            ColTy::Int => format!("{}::bigint", c.name),
            ColTy::Bool => format!("{}::int::bigint", c.name),
        })
        .collect();
    let sql = format!("SELECT {} FROM {}", columns.join(", "), table.name);
    let mut rows: Vec<Vec<Cell>> = store
        .client()
        .query(&sql, &[])
        .expect("query")
        .iter()
        .map(|row| {
            table
                .columns
                .iter()
                .enumerate()
                .map(|(i, c)| match c.ty {
                    ColTy::Id(_)
                    | ColTy::Text(_)
                    | ColTy::LongText
                    | ColTy::Json
                    | ColTy::Instant => row.get::<_, Option<String>>(i).map(Cell::Text),
                    ColTy::InstantUtc | ColTy::Int | ColTy::Bool => {
                        row.get::<_, Option<i64>>(i).map(Cell::Int)
                    }
                    ColTy::Digest => row.get::<_, Option<Vec<u8>>>(i).map(Cell::Bytes),
                })
                .map(|cell| cell.unwrap_or(Cell::Null))
                .collect()
        })
        .collect();
    rows.sort();
    rows
}

/// A `PostgreSQL` literal for `cell` in a column of type `ty`.
fn literal(ty: ColTy, cell: &Cell) -> String {
    match (ty, cell) {
        (_, Cell::Null) => "NULL".to_owned(),
        (ColTy::InstantUtc, Cell::Int(n)) => format!("to_timestamp({n})"),
        (ColTy::Bool, Cell::Int(n)) => (*n != 0).to_string(),
        (_, Cell::Int(n)) => n.to_string(),
        (_, Cell::Text(s)) => format!("'{}'", s.replace('\'', "''")),
        (_, Cell::Bytes(bytes)) => {
            let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
                write!(hex, "{byte:02x}").expect("writing to a string");
                hex
            });
            format!("decode('{hex}', 'hex')")
        }
    }
}

/// An installed, empty `PostgreSQL` store.
fn postgresql() -> PostgresqlStore {
    let params = std::env::var("OPENEHR_POSTGRESQL_URL").expect("run under verify-store.sh");
    let ca =
        std::fs::read(std::env::var("OPENEHR_POSTGRESQL_CA").expect("run under verify-store.sh"))
            .expect("read test CA");
    let mut store = PostgresqlStore::connect_with_ca(&params, &ca).expect("verified TLS connect");
    let tables: Vec<&str> = TABLES.iter().map(|t| t.name).collect();
    store
        .client()
        .batch_execute(&format!(
            "DROP TABLE IF EXISTS {} CASCADE",
            tables.join(", ")
        ))
        .expect("reset");
    store.install().expect("install");
    store
}

fn sqlite() -> SqliteStore {
    let mut store = SqliteStore::in_memory().expect("open");
    store.install().expect("install");
    store
}

/// The next version after `previous`, with this lifecycle state and content.
fn successor(
    previous: &Version<Composition>,
    minute: u32,
    state: &str,
    data: Option<Composition>,
) -> Version<Composition> {
    let n = previous.uid().version_tree_id().trunk_version();
    let template = conformance::sample_version(n + 1, Some(n), minute);
    OriginalVersion::new(
        template.uid().clone(),
        Some(previous.uid().clone()),
        state,
        data,
        template.commit_audit().clone(),
        template.contribution().clone(),
    )
    .expect("a well-formed successor")
    .into()
}

/// One record's life: created, amended with text that needs escaping, then
/// deleted, beside its `EHR_STATUS`.
fn write_history<S: Store>(store: &mut S) {
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution_of(CONTRIBUTION, &[1, 2, 3], &[1]),
        )
        .expect("contribution");

    let first = conformance::sample_version(1, None, 5);
    let second = successor(
        &first,
        10,
        version_lifecycle_state::COMPLETE,
        Some(conformance::sample_composition(
            "Follow-up: O'Brien \\ 5 µg",
        )),
    );
    let third = successor(&second, 15, version_lifecycle_state::DELETED, None);
    for version in [&first, &second, &third] {
        store
            .commit_composition(
                &ehr_id,
                &conformance::in_contribution(version, CONTRIBUTION),
                CONTRIBUTION,
            )
            .expect("composition");
    }
    store
        .commit_ehr_status(
            &ehr_id,
            &conformance::in_contribution(
                &conformance::sample_ehr_status_version(1, None, 20, true),
                CONTRIBUTION,
            ),
            CONTRIBUTION,
        )
        .expect("status");
}

/// What `reader` makes of rows `writer` wrote: the same objects, and chains
/// that verify. No store signs an entry, so there is no key material to share
/// and the verdict is `Unkeyed`.
fn assert_reads_agree<W: Store, R: Store>(writer: &W, reader: &R) {
    let ehr_id = conformance::sample_ehr().ehr_id().clone();
    assert_eq!(
        reader.get_ehr(&ehr_id).expect("read ehr"),
        writer.get_ehr(&ehr_id).expect("own ehr")
    );

    let status = conformance::status_version_uid(1);
    let composition = conformance::composition_version_uid(1);
    for (uid, versions) in [(composition, 3), (status, 1)] {
        let (container, _) = uid.split_once("::").expect("a version uid");
        let container = HierObjectId::from_uid_str(container).expect("container");
        let written = writer.all_versions(&container).expect("own versions");
        let read = reader.all_versions(&container).expect("read versions");
        assert_eq!(written.len(), versions);
        assert_eq!(read, written);
        assert_eq!(
            integrity::verify_versions(&read, &[]),
            integrity::Integrity::Unkeyed
        );
        assert_eq!(
            reader
                .chain_checkpoint(&container)
                .expect("read checkpoint"),
            writer.chain_checkpoint(&container).expect("own checkpoint")
        );
    }

    let archetype = "openEHR-EHR-COMPOSITION.encounter.v1";
    let written = writer
        .find_compositions_by_archetype(&ehr_id, archetype)
        .expect("own index");
    assert!(!written.is_empty(), "the index comparison needs rows");
    assert_eq!(
        reader
            .find_compositions_by_archetype(&ehr_id, archetype)
            .expect("read index"),
        written
    );
}

#[test]
#[ignore = "needs a real PostgreSQL server, see this file's own module doc"]
fn sqlite_and_postgresql_store_the_same_rows_and_read_each_others() {
    let mut from_sqlite = sqlite();
    write_history(&mut from_sqlite);
    let mut from_postgresql = postgresql();
    write_history(&mut from_postgresql);

    // `X15.10`: the same commits give the same logical rows.
    for table in content_tables() {
        let rows = sqlite_rows(&from_sqlite, table);
        assert!(!rows.is_empty(), "{}: nothing to compare", table.name);
        assert_eq!(
            postgresql_rows(&mut from_postgresql, table),
            rows,
            "{}: the two engines stored different rows",
            table.name
        );
    }

    // `PostgreSQL`'s rows, read by `SQLite`.
    let copy = sqlite();
    for table in content_tables() {
        let marks = vec!["?"; table.columns.len()].join(", ");
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({marks})",
            table.name,
            column_list(table)
        );
        for row in postgresql_rows(&mut from_postgresql, table) {
            let values = row.into_iter().map(|cell| match cell {
                Cell::Null => Value::Null,
                Cell::Int(n) => Value::Integer(n),
                Cell::Text(s) => Value::Text(s),
                Cell::Bytes(b) => Value::Blob(b),
            });
            copy.connection()
                .execute(&sql, rusqlite::params_from_iter(values))
                .expect("copy into SQLite");
        }
    }
    assert_reads_agree(&from_postgresql, &copy);

    // `SQLite`'s rows, read by `PostgreSQL`. The one server is reused, so the
    // history it wrote itself is dropped first.
    drop(from_postgresql);
    let mut copy = postgresql();
    for table in content_tables() {
        for row in sqlite_rows(&from_sqlite, table) {
            let values: Vec<String> = table
                .columns
                .iter()
                .zip(&row)
                .map(|(column, cell)| literal(column.ty, cell))
                .collect();
            copy.client()
                .batch_execute(&format!(
                    "INSERT INTO {} ({}) VALUES ({})",
                    table.name,
                    column_list(table),
                    values.join(", ")
                ))
                .expect("copy into PostgreSQL");
        }
    }
    assert_reads_agree(&from_sqlite, &copy);
}
