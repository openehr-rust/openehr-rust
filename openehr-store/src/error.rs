//! Errors.
//!
//! The rule from the `openehr` crate applies here unchanged and matters more:
//! **an error must not echo stored content** (`X11.7`). A store error is the
//! one that reaches a connection-pool log, an APM trace, and a paging alert at
//! once, so these messages name identifiers, tables, and rules — never a
//! patient's data.

/// What went wrong.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// The commit would produce a history that reads back and does not connect.
    ///
    /// Wraps the `openehr` crate's own rules rather than restating them, so the
    /// database and the library cannot disagree about what a valid history is.
    #[error("commit refused: {0}")]
    Commit(#[from] openehr::rm::common::CommitError),

    /// The record, container, or version named does not exist.
    #[error("no such {kind}: {id}")]
    NotFound {
        /// What was looked for — `ehr`, `versioned_object`, `version`.
        kind: &'static str,
        /// Its identifier. Identifiers are design-time or system-minted, not
        /// clinical content, so naming one is safe and is the only way a caller
        /// can act (`X11.7a`).
        id: String,
    },

    /// The record already exists.
    #[error("{kind} already exists: {id}")]
    Conflict {
        /// What was being created.
        kind: &'static str,
        /// Its identifier.
        id: String,
    },

    /// A stored document failed Reference Model validation on the way in.
    ///
    /// The store validates before it writes. A store that accepted an invalid
    /// composition would make every later reader's `validate()` fail on data it
    /// cannot fix.
    #[error("{0}")]
    Invalid(#[from] openehr::ValidationReport),

    /// A composition is not one the deployment's templates admit (`db:H5.26`).
    #[error("the composition was refused: {reason}")]
    NotAdmitted {
        /// Each rule broken and its archetype path, and nothing of the record.
        reason: String,
    },

    /// A value could not be parsed or built.
    #[error(transparent)]
    Parse(#[from] openehr::ParseError),

    /// Canonical JSON could not be written or read.
    ///
    /// The message says what kind of failure and where, never `serde_json`'s
    /// own text, and the error is not exposed as `source()` (`db:M3.38`,
    /// `db:D-54`). `serde_json` quotes the value it could not read --
    /// `invalid type: string "…", expected a boolean` -- and this variant
    /// carries failures reading **stored** rows back, so its text would be a
    /// record's clinical content in a log or an HTTP response. The value
    /// itself is still here for a caller that matches on it deliberately.
    #[error("canonical JSON: {}", redacted_json(.0))]
    Json(serde_json::Error),

    /// The engine reported an error.
    ///
    /// A string, because the five drivers have five unrelated error types and
    /// this crate does not depend on any of them. The engine crate is expected
    /// to have logged the typed error already.
    #[error("{engine}: {message}")]
    Engine {
        /// Which engine.
        engine: &'static str,
        /// What it said. The engine crate MUST NOT put row data in here.
        message: String,
    },

    /// The database was installed under a different schema version.
    ///
    /// Refusing is the whole point. `install()` is `CREATE TABLE IF NOT EXISTS`,
    /// so against an older database every statement no-ops and the *first
    /// commit* fails on a column that is not there. A store that returned `Ok`
    /// here would report success and then fail inexplicably later, which is
    /// worse than not starting.
    ///
    /// There is no migration mechanism (`O10.14`); a deployment holding data
    /// under `found` must export, recreate, and reload.
    #[error(
        "database is at schema version {found}, this build writes {expected}; \
         there is no migration path (see spec/databases/10-operations.md O10.14)"
    )]
    SchemaVersionMismatch {
        /// The version recorded in the database.
        found: i64,
        /// The version this build writes.
        expected: i64,
    },

    /// The operation is defined by this crate and not implemented by this
    /// engine.
    ///
    /// Never a silent no-op. An engine crate at a conformance level below
    /// `Store` returns this rather than pretending.
    #[error("unsupported by {engine}: {what} (see {spec_ref})")]
    Unsupported {
        /// Which engine.
        engine: &'static str,
        /// What was asked for.
        what: &'static str,
        /// Where the exclusion is recorded.
        spec_ref: &'static str,
    },

    /// A content commit was refused because the `EHR` is deactivated.
    ///
    /// `EHR_STATUS.is_modifiable = false` (`db:H5.17`). Refused rather than
    /// silently accepted or silently dropped — a store that accepted new
    /// content against a deactivated record would make the flag decorative.
    /// An `EHR_STATUS` version is not itself subject to this: reactivating
    /// a record is exactly what this refusal must not block.
    #[error("EHR {ehr_id} is not modifiable")]
    NotModifiable {
        /// The record.
        ehr_id: String,
    },

    /// An `AQL` query names a construct outside the bounded subset
    /// [`crate::aql`] executes (`db:P6.20`–`P6.24`).
    ///
    /// Refused before any store is queried — never partially executed and
    /// never silently ignored (`db:P6.24`) — except for the two outcomes
    /// `db:P6.22` names as inherently data-dependent (an ambiguous or
    /// non-scalar match), which this same variant also carries, since
    /// neither can be known from the query text alone.
    #[error("AQL: {0}")]
    AqlUnsupported(String),

    /// A version commit naming a contribution it does not belong to
    /// (`db:H5.22`, `db:D-26`): the contribution does not exist or is another
    /// record's (both reported as "no such contribution", `db:H5.18`), or it
    /// did not declare this version. Nothing is written.
    #[error("version {version} is not part of contribution {contribution}: {reason}")]
    NotInContribution {
        /// The version being committed.
        version: String,
        /// The contribution it named.
        contribution: String,
        /// Which of the three conditions failed.
        reason: &'static str,
    },

    /// An AQL query whose candidate set is larger than the executor's work
    /// budget (`db:P6.26`). Refused before any content is read, and never
    /// answered from a subset (`db:P6.15`): a result built from the first
    /// `budget` candidates would read as complete and might not be.
    #[error(
        "AQL: {candidates} candidate compositions exceed this executor's budget of {budget}; \
         narrow the query (a more specific archetype, or a record with fewer versions)"
    )]
    AqlBudgetExceeded {
        /// How many archetype-index rows the query would have examined.
        candidates: usize,
        /// The most it may examine.
        budget: usize,
    },
}

/// A query that does not even parse is, from a caller's point of view, the
/// same refusal as one that parses but names a construct this crate does
/// not execute — both mean "this text is not a query I can run" — so this
/// folds into [`StoreError::AqlUnsupported`] rather than adding a second
/// variant a caller would have to match on to tell the two apart.
///
/// A manual `impl` rather than `#[from]`: this carries the error's rendered
/// text, not the `AqlError` value itself, since `AqlUnsupported` is shared
/// with refusals that never had one.
impl From<openehr::aql::AqlError> for StoreError {
    fn from(error: openehr::aql::AqlError) -> Self {
        Self::AqlUnsupported(error.to_string())
    }
}

/// `#[from]` would also make the `serde_json::Error` this variant's
/// `source()`, and a caller printing the chain would print the value
/// `redacted_json` exists to keep out (`db:D-54`).
impl From<serde_json::Error> for StoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// A `serde_json` failure as its kind and position, without the value it
/// quotes (`db:M3.38`). A missing attribute is named: `serde` begins that
/// message with the name the model gives it, and nothing of the document.
fn redacted_json(error: &serde_json::Error) -> String {
    let kind = match error.classify() {
        serde_json::error::Category::Io => "an I/O error",
        serde_json::error::Category::Syntax => "malformed JSON",
        serde_json::error::Category::Data => "JSON that does not fit the model",
        serde_json::error::Category::Eof => "truncated JSON",
    };
    let text = error.to_string();
    let missing = text
        .strip_prefix("missing field `")
        .and_then(|rest| rest.split_once('`'))
        .map_or_else(String::new, |(name, _)| format!(" (`{name}` is missing)"));
    format!(
        "{kind}{missing} at line {} column {}",
        error.line(),
        error.column()
    )
}

/// This crate's result alias.
pub type Result<T, E = StoreError> = core::result::Result<T, E>;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// `db:M3.38`, `db:D-54`: a stored row that does not read back yields an
    /// error naming the failure and its position, and neither its message nor
    /// any error in its chain carries the stored value.
    #[test]
    fn a_json_failure_never_echoes_the_stored_value() {
        use std::error::Error as _;
        let cases = [
            (
                serde_json::from_str::<std::collections::BTreeMap<String, bool>>(
                    r#"{"is_queryable":"Mrs Smith, HIV positive"}"#,
                )
                .map(|_| ())
                .unwrap_err(),
                "does not fit the model",
            ),
            (
                serde_json::from_str::<Vec<String>>(r#"["Mrs Smith, HIV positive""#)
                    .map(|_| ())
                    .unwrap_err(),
                "truncated",
            ),
            (
                serde_json::from_str::<openehr::base::ObjectRef>(
                    r#"{"namespace":"Mrs Smith, HIV positive"}"#,
                )
                .map(|_| ())
                .unwrap_err(),
                "(`type` is missing) at",
            ),
            (
                serde_json::from_str::<Vec<String>>(r#"["Mrs Smith, HIV positive" 1]"#)
                    .map(|_| ())
                    .unwrap_err(),
                "malformed",
            ),
        ];
        // And an I/O failure, which a reader over a stream could raise.
        let io = StoreError::from(serde_json::Error::io(std::io::Error::other("disk")));
        assert!(io.to_string().contains("an I/O error"), "{io}");
        for (inner, kind) in cases {
            assert!(inner.to_string().contains("Mrs Smith") || kind != "does not fit the model");
            let error = StoreError::from(inner);
            let text = error.to_string();
            assert!(!text.contains("Mrs Smith"), "{text}");
            assert!(text.contains(kind), "{text}");
            assert!(text.contains("line 1 column"), "{text}");
            assert!(
                error.source().is_none(),
                "the serde error is reachable as source()"
            );
        }
    }
}
