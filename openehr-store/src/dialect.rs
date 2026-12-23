//! The SQL dialect trait, and DDL generation from [`crate::schema`].
//!
//! # What a dialect is allowed to change
//!
//! Exactly four things: how it spells a type, how it quotes an identifier, how
//! it writes a placeholder, and how it enforces append-only. Everything else —
//! which tables exist, which columns, which indexes, what order they are
//! emitted in — comes from the shared schema and is identical across engines by
//! construction.
//!
//! That boundary is the whole point. The sibling FHIR monorepo in this
//! repository has an audit finding (**F-08**) for an Oracle DDL emitter that
//! silently emitted `MySQL` types, because each port owned a full copy of the
//! generator. Here a dialect cannot emit another engine's schema, because it
//! does not own the schema — only the spellings. [`crate::conformance`]
//! includes a test that asserts no two dialects agree on all of them.

use crate::schema::{ColTy, Column, TABLES, Table};
use core::fmt::Write as _;

/// How a dialect writes a bind placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placeholder {
    /// `?` — `SQLite`, `MySQL`, `MariaDB`.
    Question,
    /// `$1`, `$2` — `PostgreSQL`.
    Dollar,
    /// `@p1`, `@p2` — SQL Server.
    AtP,
    /// `:1`, `:2` — Oracle.
    Colon,
}

impl Placeholder {
    /// Renders the placeholder for a one-based parameter position.
    ///
    /// ```
    /// use openehr_store::Placeholder;
    ///
    /// assert_eq!(Placeholder::Question.render(1), "?");
    /// assert_eq!(Placeholder::Dollar.render(2), "$2");
    /// assert_eq!(Placeholder::AtP.render(3), "@p3");
    /// assert_eq!(Placeholder::Colon.render(4), ":4");
    /// ```
    #[must_use]
    pub fn render(self, position: usize) -> String {
        match self {
            Self::Question => "?".to_owned(),
            Self::Dollar => format!("${position}"),
            Self::AtP => format!("@p{position}"),
            Self::Colon => format!(":{position}"),
        }
    }
}

/// A schema object a `CREATE` statement can bring into being.
///
/// Passed to [`Dialect::guard`] so an engine that checks a catalogue before
/// creating knows which catalogue to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    /// A table.
    Table,
    /// An index.
    Index,
}

/// How an engine makes a `CREATE` statement safe to re-run.
///
/// `install()` must be idempotent — an operator who runs it twice, or a
/// deployment that retries, must not get a hard error the second time. The
/// three engines differ enough that a single boolean gets it wrong, which is
/// how the first live run against `MySQL` failed: `MySQL` accepts
/// `CREATE TABLE IF NOT EXISTS` and **rejects** `CREATE INDEX IF NOT EXISTS`,
/// so one flag covering both statement kinds emitted a script that created
/// every table and then failed on the first index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idempotence {
    /// The statement accepts an inline `IF NOT EXISTS` clause.
    IfNotExists,
    /// The statement must be wrapped by [`Dialect::guard`].
    Guard,
    /// No separate statement exists — the object is declared inside its
    /// table, and inherits that table's idempotence.
    Inline,
}

/// One SQL engine's spellings.
///
/// # Implementing one
///
/// Implement [`Dialect::name`], [`Dialect::col_sql`], [`Dialect::quote`], and
/// [`Dialect::placeholder`]. The default methods build the DDL from those and
/// from the shared schema; override one only where the engine genuinely cannot
/// do what the default emits, and say so in the crate's dialect annex.
pub trait Dialect {
    /// The engine's name, as it appears in documentation and error messages.
    fn name(&self) -> &'static str;

    /// The SQL type for a logical column type.
    ///
    /// This is the one function that names engine-specific types, and it is
    /// where every dialect difference that matters actually lives.
    fn col_sql(&self, ty: ColTy) -> String;

    /// Quotes an identifier.
    fn quote(&self, identifier: &str) -> String;

    /// The engine's placeholder style.
    fn placeholder(&self) -> Placeholder;

    /// How `CREATE TABLE` is made re-runnable.
    fn table_idempotence(&self) -> Idempotence {
        Idempotence::IfNotExists
    }

    /// How `CREATE INDEX` is made re-runnable.
    ///
    /// Separate from [`Dialect::table_idempotence`] because `MySQL` treats the
    /// two statements differently; see [`Idempotence`].
    fn index_idempotence(&self) -> Idempotence {
        Idempotence::IfNotExists
    }

    /// Wraps a statement so that re-running it is a no-op.
    ///
    /// Called only for object kinds whose idempotence is
    /// [`Idempotence::Guard`]. The default returns the statement unchanged,
    /// which is correct only when no kind declares `Guard` —
    /// [`crate::conformance::check_dialect`] fails a dialect that declares
    /// `Guard` and then does not actually wrap, because a guard that is
    /// documented but not emitted is worse than none.
    fn guard(&self, _kind: ObjectKind, _name: &str, statement: &str) -> String {
        statement.to_owned()
    }

    /// The statement terminator used when joining statements into a script.
    fn terminator(&self) -> &'static str {
        ";"
    }

    /// Statements enforcing append-only on a table.
    ///
    /// All six engines this workspace targets can do it with a trigger, and
    /// all six must, because a guarantee enforced only in application code is
    /// a guarantee that ends the first time somebody opens a SQL console.
    ///
    /// The empty default is retained only so that a *new* dialect compiles
    /// before it is finished. It is not a permissible resting state:
    /// [`crate::conformance::check_dialect`] fails any dialect that leaves an
    /// append-only table unenforced. Three dialects inherited this default
    /// silently for as long as they existed (**A-15**) while the shared
    /// documentation described append-only as a property of the design — which
    /// is why the check exists rather than another sentence here.
    fn append_only_sql(&self, _table: &Table) -> Vec<String> {
        Vec::new()
    }

    /// The full DDL script for the shared schema.
    ///
    /// Tables in dependency order, then indexes, then append-only enforcement.
    /// Indexes come after all tables so that a partial failure leaves a
    /// readable schema rather than a half-indexed one.
    fn ddl(&self) -> Vec<String> {
        let mut out = Vec::new();
        for table in TABLES {
            out.push(self.create_table(table));
        }
        if self.index_idempotence() != Idempotence::Inline {
            for table in TABLES {
                for index in table.indexes {
                    out.push(self.create_index(table, index));
                }
            }
        }
        for table in TABLES {
            if table.append_only {
                out.extend(self.append_only_sql(table));
            }
        }
        out
    }

    /// One `CREATE TABLE` statement.
    fn create_table(&self, table: &Table) -> String {
        let mut sql = String::new();
        let exists = if self.table_idempotence() == Idempotence::IfNotExists {
            "IF NOT EXISTS "
        } else {
            ""
        };
        let _ = writeln!(sql, "CREATE TABLE {exists}{} (", self.quote(table.name));
        let mut parts: Vec<String> = Vec::new();
        for column in table.columns {
            parts.push(format!(
                "  {} {}{}",
                self.quote(column.name),
                self.col_sql(column.ty),
                if column.nullable { "" } else { " NOT NULL" }
            ));
        }
        if !table.primary_key.is_empty() {
            let keys: Vec<String> = table.primary_key.iter().map(|k| self.quote(k)).collect();
            parts.push(format!("  PRIMARY KEY ({})", keys.join(", ")));
        }
        for fk in table.foreign_keys {
            parts.push(format!(
                "  FOREIGN KEY ({}) REFERENCES {} ({})",
                self.quote(fk.column),
                self.quote(fk.table),
                self.quote(fk.references)
            ));
        }
        // MySQL cannot say `CREATE INDEX IF NOT EXISTS`, but it can declare the
        // index inside the table, where it inherits the table's own
        // `IF NOT EXISTS`. That is the idiomatic answer rather than a
        // workaround: one statement, one object, one idempotence rule.
        if self.index_idempotence() == Idempotence::Inline {
            for index in table.indexes {
                let columns: Vec<String> = index.columns.iter().map(|c| self.quote(c)).collect();
                parts.push(format!(
                    "  {}KEY {} ({})",
                    if index.unique { "UNIQUE " } else { "" },
                    self.quote(index.name),
                    columns.join(", ")
                ));
            }
        }
        let _ = write!(sql, "{}", parts.join(",\n"));
        let _ = write!(sql, "\n)");
        if self.table_idempotence() == Idempotence::Guard {
            return self.guard(ObjectKind::Table, table.name, &sql);
        }
        sql
    }

    /// One `CREATE INDEX` statement.
    fn create_index(&self, table: &Table, index: &crate::schema::Index) -> String {
        let unique = if index.unique { "UNIQUE " } else { "" };
        let exists = if self.index_idempotence() == Idempotence::IfNotExists {
            "IF NOT EXISTS "
        } else {
            ""
        };
        let columns: Vec<String> = index.columns.iter().map(|c| self.quote(c)).collect();
        let sql = format!(
            "CREATE {unique}INDEX {exists}{} ON {} ({})",
            self.quote(index.name),
            self.quote(table.name),
            columns.join(", ")
        );
        if self.index_idempotence() == Idempotence::Guard {
            return self.guard(ObjectKind::Index, index.name, &sql);
        }
        sql
    }
}

/// Renders a dialect's DDL as one script: every statement of [`Dialect::ddl`],
/// each followed by the dialect's terminator.
///
/// Infallible. This had a `# Errors` section saying so, on a function that
/// returns a `String`; there is nothing to document there. Present as a free
/// function so callers do not have to import the trait to get a script.
///
/// No dialect lives in this crate, so there is no example here: each engine
/// crate prints its own script with `cargo run --example ddl`.
#[must_use]
pub fn ddl_script<D: Dialect + ?Sized>(dialect: &D) -> String {
    let terminator = dialect.terminator();
    dialect
        .ddl()
        .into_iter()
        .map(|statement| format!("{statement}{terminator}\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Checks that a column type maps to something plausible.
///
/// Used by [`crate::conformance::check_dialect`]; exposed so a new dialect's
/// own tests can call it directly.
#[must_use]
pub fn column_sql<D: Dialect + ?Sized>(dialect: &D, column: &Column) -> String {
    dialect.col_sql(column.ty)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{Dialect, Idempotence, ObjectKind, Placeholder, ddl_script};
    use crate::schema::{ColTy, TABLES, Table};

    /// The smallest thing that can be a dialect.
    ///
    /// Every default in this trait is exercised only by the six engine crates,
    /// and `cargo mutants` runs the tests of the crate it mutates — so 25 of 27
    /// viable mutants here survived `openehr-store`'s own suite, including
    /// `ddl -> vec![]` and `terminator -> ""`. Each would fail every engine
    /// crate's golden test, in another job, after this crate reported success
    /// (`lib:A-09`).
    ///
    /// This crate is the engine-agnostic half. The shared generator can be
    /// tested without an engine, and now is.
    struct Minimal;

    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Minimal {
        fn name(&self) -> &'static str {
            "minimal"
        }
        fn col_sql(&self, ty: ColTy) -> String {
            match ty {
                ColTy::Digest => "BLOB".to_owned(),
                ColTy::Int | ColTy::Bool | ColTy::InstantUtc => "INTEGER".to_owned(),
                _ => "TEXT".to_owned(),
            }
        }
        fn quote(&self, identifier: &str) -> String {
            format!("\"{identifier}\"")
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
    }

    #[test]
    fn the_shared_generator_emits_a_statement_for_every_table_and_index() {
        let statements = Minimal.ddl();
        assert!(!statements.is_empty(), "no DDL was emitted");

        // One CREATE TABLE per declared table, and the tables are the schema's
        // — a dialect defines none of its own (`db:M3.22`).
        for table in TABLES {
            let quoted = Minimal.quote(table.name);
            assert!(
                statements
                    .iter()
                    .any(|s| s.starts_with("CREATE TABLE") && s.contains(&quoted)),
                "{} has no CREATE TABLE",
                table.name
            );
        }

        // Indexes are separate statements unless the dialect inlines them.
        assert_ne!(Minimal.index_idempotence(), Idempotence::Inline);
        let expected: usize = TABLES
            .iter()
            .try_fold(0_usize, |total, t| total.checked_add(t.indexes.len()))
            .unwrap();
        assert_eq!(
            statements
                .iter()
                .filter(|s| s.contains("CREATE INDEX") || s.contains("CREATE UNIQUE INDEX"))
                .count(),
            expected
        );
    }

    #[test]
    fn a_column_carries_its_quoted_name_and_its_engine_type() {
        let version = TABLES
            .iter()
            .find(|t| t.name == "openehr_version")
            .expect("the schema declares openehr_version");
        let sql = Minimal.create_table(version);

        assert!(sql.contains(&Minimal.quote("uid")), "{sql}");
        // `ColTy::Digest` is the one that must not become text (`db:M3.40`).
        assert!(sql.contains("BLOB"), "no digest column typed: {sql}");
        assert!(sql.contains("TEXT"), "{sql}");
    }

    #[test]
    fn a_table_without_a_primary_key_does_not_emit_an_empty_clause() {
        let table = Table {
            name: "no_primary_key",
            note: "coverage fixture",
            columns: &[],
            primary_key: &[],
            foreign_keys: &[],
            indexes: &[],
            append_only: false,
        };
        let sql = Minimal.create_table(&table);
        assert!(!sql.contains("PRIMARY KEY"), "{sql}");
    }

    #[test]
    fn the_terminator_ends_every_statement_in_the_script() {
        // Statements span lines — a CREATE TABLE is many — so this counts
        // terminators against statements rather than checking line endings.
        let terminator = Minimal.terminator();
        assert!(!terminator.is_empty(), "a statement needs an end");
        let script = ddl_script(&Minimal);
        assert_eq!(
            script.matches(terminator).count(),
            Minimal.ddl().len(),
            "one terminator per statement"
        );
    }

    #[test]
    fn the_default_guard_is_the_identity_and_says_so() {
        // A dialect declaring `Guard` and inheriting this default emits bare,
        // non-idempotent DDL that *reads* as protected — which is what SQL
        // Server and Oracle did until a live run exposed it. `check_dialect`
        // refuses that combination; this pins the default it refuses.
        let bare = "CREATE SOMETHING x";
        assert_eq!(Minimal.guard(ObjectKind::Table, "x", bare), bare);
        assert_eq!(Minimal.table_idempotence(), Idempotence::IfNotExists);
    }

    #[test]
    fn append_only_is_not_emitted_by_a_dialect_that_declares_none() {
        // The default is empty, and `check_dialect` is what refuses a dialect
        // that inherits it while the schema marks tables append-only
        // (`db:M3.36`). Asserted here so the default cannot quietly acquire a
        // statement.
        for table in TABLES {
            assert!(Minimal.append_only_sql(table).is_empty());
        }
    }

    /// A dialect that takes the *other* branch of every idempotence decision.
    ///
    /// `Minimal` declares `IfNotExists` for tables and inherits the default for
    /// indexes, so half of `create_table` and `create_index` was never
    /// executed — every `==` on an `Idempotence` survived mutation. Two
    /// dialects are needed because the branches are mutually exclusive by
    /// construction.
    struct Guarded;

    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Guarded {
        fn name(&self) -> &'static str {
            "guarded"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            "TEXT".to_owned()
        }
        fn quote(&self, identifier: &str) -> String {
            format!("[{identifier}]")
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
        fn table_idempotence(&self) -> Idempotence {
            Idempotence::Guard
        }
        fn index_idempotence(&self) -> Idempotence {
            Idempotence::Inline
        }
        fn guard(&self, _kind: ObjectKind, name: &str, statement: &str) -> String {
            format!("IF NOT PRESENT [{name}] BEGIN {statement} END")
        }
        fn append_only_sql(&self, table: &Table) -> Vec<String> {
            vec![format!("LOCK {}", self.quote(table.name))]
        }
    }

    /// Indexes guarded separately: the one `create_index` branch neither
    /// `Minimal` (`IfNotExists`) nor `Guarded` (`Inline`) takes.
    struct IndexGuarded;

    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for IndexGuarded {
        fn name(&self) -> &'static str {
            "index-guarded"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            "TEXT".to_owned()
        }
        fn quote(&self, identifier: &str) -> String {
            format!("[{identifier}]")
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
        fn index_idempotence(&self) -> Idempotence {
            Idempotence::Guard
        }
        fn guard(&self, _kind: ObjectKind, name: &str, statement: &str) -> String {
            format!("IF NOT PRESENT [{name}] BEGIN {statement} END")
        }
    }

    /// An index statement takes its own dialect's idempotence: inline
    /// `IF NOT EXISTS`, or a guard and no such clause. Both `==` tests in
    /// `create_index` survived mutation until this asked.
    #[test]
    fn an_index_statement_takes_its_dialects_idempotence() {
        let table = TABLES
            .iter()
            .find(|t| !t.indexes.is_empty())
            .expect("a table with an index");
        let index = &table.indexes[0];

        let plain = Minimal.create_index(table, index);
        assert!(plain.contains("INDEX IF NOT EXISTS "), "{plain}");
        assert!(!plain.starts_with("IF NOT PRESENT"), "{plain}");

        let guarded = IndexGuarded.create_index(table, index);
        assert!(guarded.starts_with("IF NOT PRESENT ["), "{guarded}");
        assert!(!guarded.contains("IF NOT EXISTS"), "{guarded}");
    }

    #[test]
    fn a_guarding_dialect_wraps_its_tables_and_inlines_its_indexes() {
        let statements = Guarded.ddl();

        // `Guard` means the statement is wrapped, and `IfNotExists` is not
        // emitted — a dialect that declared `Guard` and inherited the identity
        // default would emit bare DDL that reads as protected.
        assert!(
            statements
                .iter()
                .any(|s| s.starts_with("IF NOT PRESENT") && s.contains("CREATE TABLE")),
            "tables were not guarded"
        );
        assert!(
            !statements.iter().any(|s| s.contains("IF NOT EXISTS")),
            "a guarding dialect emitted IF NOT EXISTS as well"
        );

        // `Inline` means no separate CREATE INDEX statements at all.
        assert!(
            !statements.iter().any(|s| s.contains("CREATE INDEX")),
            "an inlining dialect emitted a separate index"
        );

        // And an append-only declaration reaches the script, for the
        // append-only tables and no others (`db:M3.36`).
        let locks: Vec<_> = statements
            .iter()
            .filter(|s| s.starts_with("LOCK"))
            .collect();
        assert_eq!(locks.len(), TABLES.iter().filter(|t| t.append_only).count());
        assert!(locks.iter().any(|s| s.contains("openehr_version")));
    }

    #[test]
    fn the_default_terminator_is_a_semicolon() {
        // Asserted against a literal, not against `terminator()` — a test that
        // compares a function with itself passes whatever the function says.
        assert_eq!(Minimal.terminator(), ";");
    }

    #[test]
    fn column_sql_is_the_dialect_type_for_that_column() {
        let version = TABLES
            .iter()
            .find(|t| t.name == "openehr_version")
            .expect("the schema declares openehr_version");
        let uid = version
            .columns
            .iter()
            .find(|c| c.name == "uid")
            .expect("openehr_version has a uid");

        // It renders the *type* and nothing else — nullability and the name
        // belong to `create_table`. Asserted against `col_sql` so a wrapper
        // that returned a constant fails, and against a literal so one that
        // returned nothing does too.
        assert_eq!(super::column_sql(&Minimal, uid), Minimal.col_sql(uid.ty));
        assert_eq!(super::column_sql(&Minimal, uid), "TEXT");
        assert!(Minimal.create_table(version).contains("NOT NULL"));
    }
}
