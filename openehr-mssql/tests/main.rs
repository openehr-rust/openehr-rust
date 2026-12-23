//! The dialect's DDL, checked without a database.
//!
//! These are golden tests: they assert the SQL this crate emits, so a change to
//! a type mapping shows up as a diff in a test rather than as a migration that
//! fails in someone's staging environment.

use openehr_mssql::MssqlDialect;
use openehr_store::{Dialect, conformance, ddl_script};

#[test]
fn the_dialect_is_self_consistent() {
    conformance::check_dialect(&MssqlDialect);
}

/// Fails if this crate starts emitting another engine's types.
///
/// This is the sibling FHIR monorepo's finding **F-08** stated as a test: that
/// port's Oracle DDL emitted `MySQL` types for as long as the fork existed,
/// because nothing ever looked.
#[test]
fn the_ddl_is_this_engine_and_not_another() {
    let sql = ddl_script(&MssqlDialect);
    assert!(sql.contains("nvarchar(max)"));
    assert!(sql.contains("datetimeoffset(7)"));
    assert!(sql.contains("bit"));
    assert!(
        !sql.contains("CREATE TABLE IF NOT EXISTS") && !sql.contains("INDEX IF NOT EXISTS"),
        "SQL Server has no such clause"
    );
    // It reaches idempotence by a catalogue guard instead, and that guard must
    // actually be emitted — declaring one and inheriting the no-op default is
    // how this crate shipped non-idempotent DDL.
    assert!(sql.contains("IF NOT EXISTS (SELECT 1 FROM sys.objects"));
    assert!(sql.contains("IF NOT EXISTS (SELECT 1 FROM sys.indexes"));
    assert!(!sql.contains("jsonb"), "that is PostgreSQL");
    assert!(!sql.contains("VARCHAR2"), "that is Oracle");
}

/// Fails if an identifier stops being quoted this engine's way — the single
/// most common source of a script that parses everywhere except its target.
#[test]
fn identifiers_are_quoted_for_this_engine() {
    assert_eq!(MssqlDialect.quote("openehr_version"), "[openehr_version]");
    let sql = ddl_script(&MssqlDialect);
    assert!(sql.contains(&MssqlDialect.quote("openehr_composition_index")));
}

/// Fails if the schema stops covering every table, which would leave a store
/// that compiles and cannot write.
#[test]
fn every_table_and_index_is_emitted() {
    let sql = ddl_script(&MssqlDialect);
    for table in openehr_store::TABLES {
        assert!(sql.contains(table.name), "missing table {}", table.name);
        for index in table.indexes {
            assert!(sql.contains(index.name), "missing index {}", index.name);
        }
    }
}

/// `CREATE TRIGGER` refuses to be anything but the first statement in its
/// batch (`Msg 111`) -- found by running this exact script against a real
/// server, not by reading the rule (`M14.6`). `GO` (a `sqlcmd` batch
/// separator, not T-SQL) must appear between every statement and the trigger
/// that follows it, or the two share a batch and the engine rejects the
/// script outright regardless of how correct either statement is on its own.
#[test]
fn the_trigger_is_the_first_statement_in_its_own_batch() {
    let sql = ddl_script(&MssqlDialect);
    let trigger_pos = sql
        .find("CREATE OR ALTER TRIGGER")
        .expect("a trigger is emitted");
    let preceding = &sql[..trigger_pos];
    let last_go = preceding.rsplit("GO").next().unwrap_or(preceding);
    // Nothing but blank lines between the last `GO` and the trigger: if this
    // fails, some statement is again sharing a batch with `CREATE TRIGGER`.
    assert!(
        last_go.trim().is_empty(),
        "CREATE TRIGGER is not first in its batch: {last_go:?}"
    );
}

/// The dialect names itself, and its append-only trigger names both the
/// mutation it refuses and the table it protects.
///
/// `name` could return `""` or a wrong constant, and `append_only_sql`
/// could return an empty or nonsense string, with nothing failing
/// (`lib:A-09`) — the generated SQL is asserted against structurally
/// elsewhere in this file, but never against its own stated purpose: that it
/// actually refuses `UPDATE` and `DELETE`. Engine detail: INSTEAD OF, so the refusal happens before anything is written.
#[test]
fn the_dialect_names_itself_and_the_trigger_refuses_both_mutations() {
    assert_eq!(MssqlDialect.name(), "SQL Server");

    let sql = MssqlDialect
        .append_only_sql(&openehr_store::schema::VERSION)
        .join("\n");
    assert!(sql.contains("INSTEAD OF UPDATE, DELETE"), "{sql}");
    assert!(sql.contains("THROW 50000"), "{sql}");
    assert!(sql.contains(openehr_store::schema::VERSION.name), "{sql}");
    assert!(sql.contains("openEHR V8.10"), "{sql}");
}

/// The README's fragment, compiled and run (`lib:A-124`); `check-docs.py`
/// fails if the two drift apart.
#[test]
fn the_readme_fragment_prints_the_ddl() {
    use openehr_mssql::MssqlDialect;
    use openehr_store::ddl_script;

    println!("{}", ddl_script(&MssqlDialect));
}

/// The parameter spelling this engine's drivers bind (`db:P6.8`). A wrong one
/// fails only when a query runs, and nothing in this crate runs one.
#[test]
fn a_parameter_is_spelled_as_the_engine_reads_it() {
    assert_eq!(MssqlDialect.placeholder().render(2), "@p2");
}
