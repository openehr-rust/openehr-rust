//! The `SQLite` store.

use crate::dialect::SqliteDialect;
use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
use openehr::rm::common::{CommitError, Contribution, Version};
use openehr::rm::data_types::DvDateTime;
use openehr::rm::ehr::{Composition, Ehr, EhrStatus};
use openehr::validation::Validate as _;
use openehr_store::record::{CompositionIndexRow, StoredInstant, VersionRow};
use openehr_store::store::{settled_by, version_at_time_candidates_sql, version_uid_at_time};
use openehr_store::{
    CommitOutcome, Placeholder, Result, RowPage, Store, StoreError, check_commit_rules, ddl_script,
    require_storable_ehr,
};
use rusqlite::{Connection, OptionalExtension as _, params};

/// The engine name used in errors.
const ENGINE: &str = "SQLite";

/// An openEHR repository in a `SQLite` database.
///
/// # Foreign keys are switched on explicitly
///
/// `SQLite` disables foreign-key enforcement by default, per connection, for
/// backward compatibility. A store that did not enable it would accept a
/// version pointing at a container that does not exist — and would do so
/// silently, which is worse than not having the constraint, because the schema
/// says it is there.
pub struct SqliteStore {
    connection: Connection,
    /// Set while [`Store::create_ehr_with_status`] holds a `BEGIN IMMEDIATE`
    /// transaction open, so [`Store::commit_ehr_status`] writes inside it
    /// rather than opening a second transaction (`db:H5.23`).
    creating: bool,
}

impl SqliteStore {
    /// Opens an in-memory database.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Engine`] if `SQLite` cannot be opened or configured.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_sqlite::SqliteStore;
    /// use openehr_store::Store;
    ///
    /// let mut store = SqliteStore::in_memory()?;
    /// store.install()?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory().map_err(engine)?)
    }

    /// Opens a database file, creating it if absent.
    ///
    /// Sets a five-second busy timeout so concurrent connections serialize
    /// cleanly at `BEGIN IMMEDIATE` instead of failing immediately with
    /// `SQLITE_BUSY` (`db:H5.4`).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Engine`] if the file cannot be opened.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_sqlite::SqliteStore;
    ///
    /// let dir = std::env::temp_dir().join(format!("openehr-sqlite-open-{}", std::process::id()));
    /// std::fs::create_dir_all(&dir)?;
    /// assert!(SqliteStore::open(&dir.join("records.sqlite")).is_ok());
    /// // A directory that does not exist holds no file to open or create.
    /// assert!(SqliteStore::open(&dir.join("no-such-directory").join("records.sqlite")).is_err());
    /// std::fs::remove_dir_all(&dir)?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let connection = Connection::open(path).map_err(engine)?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(engine)?;
        Self::from_connection(connection)
    }

    /// Opens an **existing** database read-only, for inspection (`db:O10.20`).
    ///
    /// Never creates the file and never installs or migrates the schema: a
    /// path that names no database is an error, not a new empty store, and a
    /// database whose recorded schema version is not this build's — or that
    /// records none at all — is refused. Every write through the returned
    /// store fails as an engine error, since the connection itself is
    /// read-only.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Engine`] if the file does not exist or cannot be
    /// opened, and [`StoreError::SchemaVersionMismatch`] if it holds no
    /// installed schema of this version (`found: 0` when none is recorded).
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_sqlite::SqliteStore;
    /// use openehr_store::{Store, conformance};
    ///
    /// let dir = std::env::temp_dir().join(format!("openehr-ro-{}", std::process::id()));
    /// std::fs::create_dir_all(&dir)?;
    /// let path = dir.join("backup.sqlite");
    ///
    /// // A path naming no database is an error, and no file is left behind.
    /// assert!(SqliteStore::open_read_only(&path).is_err());
    /// assert!(!path.exists());
    ///
    /// let ehr = conformance::sample_ehr();
    /// {
    ///     let mut store = SqliteStore::open(&path)?;
    ///     store.install()?;
    ///     store.create_ehr(&ehr)?;
    /// }
    ///
    /// let mut backup = SqliteStore::open_read_only(&path)?;
    /// assert_eq!(backup.get_ehr(ehr.ehr_id())?.ehr_id(), ehr.ehr_id());
    /// // Inspection cannot change what it inspects: even a new record is refused.
    /// let refused = backup.create_ehr(&conformance::second_ehr()).unwrap_err();
    /// assert!(refused.to_string().contains("readonly"), "{refused}");
    ///
    /// drop(backup);
    /// std::fs::remove_dir_all(&dir)?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn open_read_only(path: &std::path::Path) -> Result<Self> {
        use rusqlite::OpenFlags;
        // READ_ONLY without CREATE: SQLite refuses a missing file instead of
        // making one, which is the whole difference from `open`.
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY.union(OpenFlags::SQLITE_OPEN_NO_MUTEX),
        )
        .map_err(engine)?;
        let store = Self::from_connection(connection)?;
        store.check_schema_version()?;
        // `check_schema_version` accepts a database recording no version as
        // *fresh*, because `install` is about to make it one. An inspector
        // installs nothing, so here "no version" is "not a store".
        let recorded: Option<i64> = store
            .connection
            .query_row(
                "SELECT MAX(version) FROM openehr_schema_version",
                [],
                |row| row.get(0),
            )
            .or_else(absent_if_no_such_table)?;
        if recorded.is_none() {
            return Err(StoreError::SchemaVersionMismatch {
                found: 0,
                expected: openehr_store::SCHEMA_VERSION,
            });
        }
        Ok(store)
    }

    /// Wraps an existing connection.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Engine`] if the connection cannot be configured.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_sqlite::{SqliteStore, rusqlite::Connection};
    ///
    /// let store = SqliteStore::from_connection(Connection::open_in_memory()?)?;
    /// // Foreign keys are switched on, which SQLite leaves off per connection.
    /// let enforced: i64 = store.connection().query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    /// assert_eq!(enforced, 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_connection(connection: Connection) -> Result<Self> {
        connection
            .execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(engine)?;
        Ok(Self {
            connection,
            creating: false,
        })
    }

    /// The underlying connection, for callers that need a query this trait does
    /// not offer.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// One composition-index row, as both the search and its paged form read
    /// it.
    fn read_index_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CompositionIndexRow> {
        let instant = |text: Option<String>, utc: Option<i64>| {
            text.map(|text| StoredInstant {
                text,
                utc_seconds: utc,
            })
        };
        Ok(CompositionIndexRow {
            version_uid: row.get("version_uid")?,
            ehr_id: row.get("ehr_id")?,
            archetype_id: row.get("archetype_id")?,
            template_id: row.get("template_id")?,
            category_code: row.get("category_code")?,
            composer_name: row.get("composer_name")?,
            language_code: row.get("language_code")?,
            territory_code: row.get("territory_code")?,
            setting_code: row.get("setting_code")?,
            context_start: instant(
                row.get("context_start_text")?,
                row.get("context_start_utc")?,
            ),
            context_end: instant(row.get("context_end_text")?, row.get("context_end_utc")?),
        })
    }

    /// Keep the COUNT cursor active until the page has been collected. Both
    /// statements then share SQLite's read transaction, including when the
    /// caller already has a transaction open on this connection (db:P6.25).
    fn read_page<T>(
        &self,
        count_sql: &str,
        count_params: impl rusqlite::Params,
        page_sql: &str,
        page_params: impl rusqlite::Params,
        decode: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<RowPage<T>> {
        self.connection
            .query_row(count_sql, count_params, |row| {
                let total: i64 = row.get(0)?;
                let rows = self
                    .connection
                    .prepare(page_sql)?
                    .query_map(page_params, decode)?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(RowPage {
                    rows,
                    total: usize::try_from(total).unwrap_or(usize::MAX),
                })
            })
            .map_err(engine)
    }

    /// Reads a 32-byte digest column.
    ///
    /// A wrong length is a conversion failure rather than a silent truncation:
    /// a digest that is not 32 bytes did not come from SHA-256, and padding or
    /// clipping it would produce a value that compares cleanly against nothing.
    fn digest_column(row: &rusqlite::Row<'_>, name: &str) -> rusqlite::Result<[u8; 32]> {
        let raw: Vec<u8> = row.get(name)?;
        <[u8; 32]>::try_from(raw.as_slice()).map_err(|_| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Blob,
                format!("{name} is not 32 bytes").into(),
            )
        })
    }

    /// Reads a version row from a query row.
    fn read_version(row: &rusqlite::Row<'_>) -> rusqlite::Result<VersionRow> {
        Ok(VersionRow {
            uid: row.get("uid")?,
            versioned_object_uid: row.get("versioned_object_uid")?,
            creating_system_id: row.get("creating_system_id")?,
            trunk_version: row.get("trunk_version")?,
            // Read once and compare, rather than read to test and read again:
            // the second read could not fail where the first had not, so its
            // error arm was dead code that no test could reach.
            branch_number: Some(row.get::<_, i64>("branch_number")?).filter(|n| *n != 0),
            branch_version: Some(row.get::<_, i64>("branch_version")?).filter(|n| *n != 0),
            preceding_version_uid: row.get("preceding_version_uid")?,
            lifecycle_state_code: row.get("lifecycle_state_code")?,
            is_deleted: row.get::<_, i64>("is_deleted")? != 0,
            contribution_uid: row.get("contribution_uid")?,
            audit_system_id: row.get("audit_system_id")?,
            audit_change_type_code: row.get("audit_change_type_code")?,
            audit_committer_name: row.get("audit_committer_name")?,
            audit_committer_json: row.get("audit_committer_json")?,
            audit_time_committed: StoredInstant {
                text: row.get("audit_time_committed_text")?,
                utc_seconds: row.get("audit_time_committed_utc")?,
            },
            data_json: row.get("data_json")?,
            audit_description: row.get("audit_description")?,
            signature: row.get("signature")?,
            attestations_json: row.get("attestations_json")?,
            other_input_version_uids_json: row.get("other_input_version_uids_json")?,
            chain: openehr_store::record::ChainColumns {
                previous: Self::digest_column(row, "chain_previous")?,
                content: Self::digest_column(row, "chain_content")?,
                digest: Self::digest_column(row, "chain_digest")?,
                tag_key_id: row.get("chain_tag_key_id")?,
                tag_mac: row
                    .get::<_, Option<Vec<u8>>>("chain_tag_mac")?
                    .map(|v| <[u8; 32]>::try_from(v.as_slice()))
                    .transpose()
                    .map_err(|_| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Blob,
                            "chain_tag_mac is not 32 bytes".into(),
                        )
                    })?,
            },
        })
    }

    /// Every column of `openehr_version`, in one place so the two read paths
    /// cannot select different sets.
    const VERSION_COLUMNS: &'static str = "uid, versioned_object_uid, creating_system_id, \
        trunk_version, branch_number, branch_version, preceding_version_uid, \
        lifecycle_state_code, is_deleted, contribution_uid, audit_system_id, \
        audit_change_type_code, audit_committer_name, audit_committer_json, \
        audit_time_committed_text, audit_time_committed_utc, data_json, audit_description, signature, \
        attestations_json, other_input_version_uids_json, chain_previous, \
        chain_content, chain_digest, chain_tag_key_id, chain_tag_mac";

    /// Refuses a database installed under a different schema version.
    ///
    /// Three states, and the third is the one that matters:
    ///
    /// - **No version table** and **no data** — a fresh database. Proceed.
    /// - **No version table** but `openehr_ehr` has rows — a database from
    ///   before versioning existed. Refuse: its shape is unknown and its columns
    ///   are certainly not these.
    /// - **A version that is not ours** — refuse, naming both.
    fn check_schema_version(&self) -> Result<()> {
        let recorded: Option<i64> = self
            .connection
            .query_row(
                "SELECT MAX(version) FROM openehr_schema_version",
                [],
                |row| row.get(0),
            )
            .or_else(absent_if_no_such_table)?;

        if let Some(found) = recorded {
            if found != openehr_store::SCHEMA_VERSION {
                return Err(StoreError::SchemaVersionMismatch {
                    found,
                    expected: openehr_store::SCHEMA_VERSION,
                });
            }
            return Ok(());
        }

        // No version recorded. Either fresh, or older than versioning itself.
        let legacy: Option<i64> = self
            .connection
            .query_row("SELECT count(*) FROM openehr_ehr", [], |row| row.get(0))
            .optional()
            .or_else(absent_if_no_such_table)?;
        if legacy.is_some_and(|n| n > 0) {
            return Err(StoreError::SchemaVersionMismatch {
                found: 0,
                expected: openehr_store::SCHEMA_VERSION,
            });
        }
        Ok(())
    }

    /// Records the schema version, once.
    fn record_schema_version(&self) -> Result<()> {
        let now = StoredInstant::from_date_time(&"1970-01-01T00:00:00Z".parse().expect("literal"));
        self.connection
            .execute(
                "INSERT OR IGNORE INTO openehr_schema_version (version, applied_text, applied_utc) \
                 VALUES (?1, ?2, ?3)",
                params![openehr_store::SCHEMA_VERSION, now.text, now.utc_seconds],
            )
            .map(|_| ())
            .map_err(engine)
    }

    /// The chain digest of one version, for linking the next.
    fn chain_digest_of(&self, uid: &str) -> Result<[u8; 32]> {
        let raw: Vec<u8> = self
            .connection
            .query_row(
                "SELECT chain_digest FROM openehr_version WHERE uid = ?1",
                params![uid],
                |row| row.get(0),
            )
            .map_err(engine)?;
        <[u8; 32]>::try_from(raw.as_slice()).map_err(|_| StoreError::Engine {
            engine: ENGINE,
            message: "chain_digest is not 32 bytes".to_owned(),
        })
    }

    /// Runs `steps` inside one `BEGIN IMMEDIATE` transaction: a refusal or an
    /// engine failure at any of them, or at the commit itself, rolls all back,
    /// and no rival writer can interleave (`db:H5.23`, `db:H5.25`). `creating` tells the status commit
    /// to join this transaction rather than open its own.
    fn as_one_change<T>(&mut self, steps: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(engine)?;
        self.creating = true;
        let outcome = steps(self);
        self.creating = false;
        let end = if outcome.is_ok() {
            "COMMIT"
        } else {
            "ROLLBACK"
        };
        let ended = self.connection.execute_batch(end).map_err(engine);
        // SQLite keeps the transaction open when `COMMIT` fails because another
        // connection is still reading. Left there, this store would answer with
        // rows it never saved and refuse every later write (`db:D-56`).
        if !self.connection.is_autocommit() {
            // The caller is already being told the change failed, and there is
            // nothing further to do if this fails as well.
            let _ = self.connection.execute_batch("ROLLBACK");
        }
        // The step's own refusal outranks a failure to roll it back.
        let outcome = outcome?;
        ended?;
        Ok(outcome)
    }
}

/// Translates a uniqueness violation on the version table into the commit
/// refusal it actually is.
///
/// The single-threaded path checks the commit rules before inserting, so this
/// only fires under **concurrency**: two writers both read the same head, both
/// pass the check, and the database refuses the second. That is the unique
/// index of `db:H5.10` doing its job — the rule holds in the database and not
/// only in the library.
///
/// Reporting it as `Engine` would satisfy the guarantee and fail the caller.
/// `db:H5.9` requires refusals to be **distinguishable**: a caller told
/// `Commit` knows another writer won and can re-read the head and retry, while
/// a caller told "UNIQUE constraint failed" knows only that something went
/// wrong — and a version tree is precisely where guessing is not allowed.
///
/// The two indexes mean different things and map differently:
///
/// - `openehr_version.uid` — the same version identity was committed twice.
/// - `ix_version_container_trunk` — a *different* identity took that position
///   in the tree, which is a concurrent modification rather than a duplicate.
fn commit_conflict(error: &rusqlite::Error) -> Option<StoreError> {
    use rusqlite::ErrorCode::ConstraintViolation;
    let rusqlite::Error::SqliteFailure(code, Some(message)) = error else {
        return None;
    };
    if code.code != ConstraintViolation {
        return None;
    }
    if message.contains("openehr_version.uid") {
        Some(StoreError::Commit(CommitError::DuplicateVersion))
    } else if message.contains(
        "openehr_version.versioned_object_uid, openehr_version.trunk_version, \
         openehr_version.branch_number, openehr_version.branch_version",
    ) {
        Some(StoreError::Commit(CommitError::NotLatest))
    } else {
        None
    }
}

/// Lower-case hex for a digest, matching `Digest256`'s own rendering.
///
/// Hex is correct here and wrong in a column: this is a value for a human and a
/// log, not a value to compare in SQL (`M3.40`).
fn hex32(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Wraps a driver error without letting row data into the message.
/// Maps `SQLite`'s "no such table" error to "absent" (`Ok(None)`) and
/// propagates every other error (RCA-IN-6: a failed read is an error, never
/// silently a missing value). `SQLite` reports a missing table as the generic
/// `SQLITE_ERROR` code, so the message is the only discriminator.
fn absent_if_no_such_table<T>(error: rusqlite::Error) -> Result<Option<T>> {
    match &error {
        rusqlite::Error::SqliteFailure(_, Some(message))
            if message.starts_with("no such table") =>
        {
            Ok(None)
        }
        _ => Err(engine(error)),
    }
}

// By value, so every call site is `.map_err(engine)` rather than its own
// `|e| engine(&e)` closure: thirty-four identical adapters, each a separate
// function to the compiler and to coverage, where one named function is the
// whole of the logic.
#[expect(
    clippy::needless_pass_by_value,
    reason = "taken by value to be the `map_err` adapter itself"
)]
fn engine(error: rusqlite::Error) -> StoreError {
    if let Some(conflict) = commit_conflict(&error) {
        return conflict;
    }
    StoreError::Engine {
        engine: ENGINE,
        // `to_string` on a rusqlite error gives the SQLite message, which names
        // constraints and columns and not values. The one exception SQLite
        // makes is a `CHECK` message, which is why this schema's constraints
        // carry no interpolated values.
        message: error.to_string(),
    }
}

impl Store for SqliteStore {
    fn engine(&self) -> &'static str {
        ENGINE
    }

    fn install(&mut self) -> Result<()> {
        // Check *before* creating anything. Running the DDL first would create
        // the version table on an old database and make the mismatch look like
        // a fresh install.
        self.check_schema_version()?;
        self.connection
            .execute_batch(&ddl_script(&SqliteDialect))
            .map_err(engine)?;
        self.record_schema_version()
    }

    fn create_ehr(&mut self, ehr: &Ehr) -> Result<()> {
        // As for a version (`lib:A-23`): `Ehr::new` checks two of these six
        // reference types and deserialization checks none, so an EHR read from
        // JSON reached no check at all. A record whose `compositions` list
        // names a CONTRIBUTION is one every later reader has to cope with.
        ehr.validate_ok()?;
        // `db:H5.24`: only what `get_ehr` can give back.
        require_storable_ehr(self.engine(), ehr)?;
        let id = ehr.ehr_id().to_string();
        let existing: Option<String> = self
            .connection
            .query_row(
                "SELECT ehr_id FROM openehr_ehr WHERE ehr_id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(engine)?;
        if existing.is_some() {
            return Err(StoreError::Conflict { kind: "ehr", id });
        }
        let created = StoredInstant::from_date_time(ehr.time_created().value());
        self.connection
            .execute(
                "INSERT INTO openehr_ehr \
                 (ehr_id, system_id, time_created_text, time_created_utc, ehr_status_uid, ehr_access_uid) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    ehr.system_id().to_string(),
                    created.text,
                    created.utc_seconds,
                    ehr.ehr_status().id().to_string(),
                    ehr.ehr_access().id().to_string(),
                ],
            )
            .map_err(engine)?;
        Ok(())
    }

    fn get_ehr(&self, ehr_id: &HierObjectId) -> Result<Ehr> {
        let id = ehr_id.to_string();
        let row: Option<(String, String, String, String)> = self
            .connection
            .query_row(
                "SELECT system_id, time_created_text, ehr_status_uid, ehr_access_uid \
                 FROM openehr_ehr WHERE ehr_id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(engine)?;
        let Some((system_id, created, status_uid, access_uid)) = row else {
            return Err(StoreError::NotFound { kind: "ehr", id });
        };
        let reference = |uid: &str, ty: &'static str| -> Result<ObjectRef> {
            Ok(ObjectRef::new(
                "local",
                ty,
                ObjectId::HierObjectId(uid.parse()?),
            )?)
        };
        Ok(Ehr::new(
            system_id.parse()?,
            ehr_id.clone(),
            reference(&status_uid, "VERSIONED_EHR_STATUS")?,
            reference(&access_uid, "VERSIONED_EHR_ACCESS")?,
            DvDateTime::new(&created)?,
        )?)
    }

    fn create_contribution(
        &mut self,
        ehr_id: &HierObjectId,
        contribution: &Contribution,
    ) -> Result<()> {
        // One projection for every engine: the committer whole (`db:PR12.25`) and
        // the declared versions (`db:H5.22`).
        let row = openehr_store::ContributionRow::project(&ehr_id.to_string(), contribution)?;
        let uid = row.uid.clone();
        self.connection
            .execute(
                "INSERT INTO openehr_contribution \
                 (uid, ehr_id, audit_change_type_code, audit_system_id, audit_committer_name, \
                  audit_committer_json, audit_time_committed_text, audit_time_committed_utc, \
                  versions_json) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    row.uid,
                    row.ehr_id,
                    row.audit_change_type_code,
                    row.audit_system_id,
                    row.audit_committer_name,
                    row.audit_committer_json,
                    row.audit_time_committed.text,
                    row.audit_time_committed.utc_seconds,
                    row.versions_json,
                ],
            )
            .map_err(|e| match e {
                // Only a key collision is "already exists" (the contribution's
                // one uniqueness constraint is its primary key). Every constraint
                // shares `ConstraintViolation`, a trigger's `RAISE(ABORT)`
                // included, and naming that a conflict told the caller to look
                // for a duplicate that was not there (`db:D-33`).
                rusqlite::Error::SqliteFailure(f, _)
                    if f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY =>
                {
                    StoreError::Conflict {
                        kind: "contribution",
                        id: uid.clone(),
                    }
                }
                other => engine(other),
            })?;
        Ok(())
    }

    // Long because it is the whole commit path: two gates, the head lookup, the
    // container, the version, and the index — in one transaction. The order is
    // the safety property, so it stays visible in one place.
    #[allow(clippy::too_many_lines)]
    fn commit_composition(
        &mut self,
        ehr_id: &HierObjectId,
        version: &Version<Composition>,
        contribution_uid: &str,
    ) -> Result<CommitOutcome> {
        // Gate one: the content must satisfy the Reference Model. A store that
        // accepted an invalid composition would make every later reader's
        // `validate()` fail on data it cannot fix.
        // The **version**, not just the composition inside it. This validated
        // `version.data()` alone, which meant the envelope was never checked
        // anywhere: `OriginalVersion::new` checks it and deserialization does
        // not, so a version arriving as JSON could name a lifecycle state
        // openEHR does not define, or claim `complete` and carry no content
        // (`A-23`). Validating the version covers its data too.
        version.validate_ok()?;

        // Acquire the write lock BEFORE reading `ehr_is_modifiable`, `head`,
        // or `chain_digest_of`: checking outside the transaction let two
        // concurrent writers with non-colliding tree positions both link to
        // the same predecessor digest and corrupt the append-only hash chain,
        // and let a commit race past an `EHR_STATUS` deactivation (`db:H5.4`,
        // `db:H5.17`).
        let transaction = rusqlite::Transaction::new_unchecked(
            &self.connection,
            rusqlite::TransactionBehavior::Immediate,
        )
        .map_err(engine)?;

        // The EHR must exist. Without this the foreign key would fire on the
        // container insert with a message about a constraint rather than about
        // a missing record.
        let ehr = self.get_ehr(ehr_id)?;

        // Gate: a deactivated EHR refuses new content (`db:H5.17`). Read
        // fresh, every call — never cached across a request or a
        // contribution — so a reactivation committed earlier in the same
        // contribution is seen by the very next content commit, whichever
        // order a caller made the two calls in. This is the sequencing bug
        // an implementation that checks once, up front, reproduces.
        // `db:H5.20`: one gate for every engine, scoped to the owner.
        if !openehr_store::ehr_is_modifiable(self, &ehr)? {
            return Err(StoreError::NotModifiable {
                ehr_id: ehr_id.to_string(),
            });
        }

        let container_uid = version.uid().object_id().to_string();
        let head: Option<(String, i64)> = self
            .connection
            .query_row(
                "SELECT uid, trunk_version FROM openehr_version \
                 WHERE versioned_object_uid = ?1 \
                 ORDER BY trunk_version DESC, branch_number DESC, branch_version DESC LIMIT 1",
                params![container_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(engine)?;

        // `db:H5.19`: the `EHR` named here must own the container this version
        // joins. Until this check the argument was consulted only when the
        // container was *created* (the `INSERT` below), so a commit addressed
        // to the wrong `EHR` was appended to the right container (`db:D-19`).
        // Refused as an absent container is, and before anything is written.
        if head.is_some() {
            let container = HierObjectId::new(version.uid().object_id().clone(), None)?;
            openehr_store::require_owned(
                self,
                ehr_id,
                &container,
                "COMPOSITION",
                "versioned_object",
                &container_uid,
            )?;
        }

        // Gate two: the same commit rules the library enforces, in the same
        // order, so a caller sees the same refusal whether the history is in
        // memory or in a database (V8.1–V8.5). Shared with `commit_ehr_status`
        // rather than re-derived beside it (`check_commit_rules`'s own doc).
        let uid = version.uid().to_string();
        let already: Option<String> = self
            .connection
            .query_row(
                "SELECT uid FROM openehr_version WHERE uid = ?1",
                params![uid],
                |row| row.get(0),
            )
            .optional()
            .map_err(engine)?;
        check_commit_rules(
            head.as_ref(),
            already.is_some(),
            version.uid(),
            version.preceding_version_uid(),
        )?;
        // `db:H5.22`: the named contribution exists, is this EHR's, and declared
        // this version. After the commit rules, so a duplicate or stale commit
        // is still reported as one.
        let declared: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT ehr_id, versions_json FROM openehr_contribution WHERE uid = ?1",
                params![contribution_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(engine)?;
        openehr_store::check_membership(declared, &ehr_id.to_string(), contribution_uid, &uid)?;

        // The chain links to the previous version *in this container*, which is
        // the head we already resolved for the commit rules. Reading it here
        // rather than re-querying keeps the two from disagreeing about which
        // version this one follows.
        let previous_digest = head
            .as_ref()
            .map(|(uid, _)| self.chain_digest_of(uid))
            .transpose()?;
        let row = VersionRow::project(version, contribution_uid, previous_digest, None)?;
        let created_container = head.is_none();

        if created_container {
            let created =
                StoredInstant::from_date_time(version.commit_audit().time_committed().value());
            transaction
                .execute(
                    "INSERT INTO openehr_versioned_object \
                     (uid, ehr_id, rm_type, time_created_text, time_created_utc) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        container_uid,
                        ehr_id.to_string(),
                        "COMPOSITION",
                        created.text,
                        created.utc_seconds
                    ],
                )
                .map_err(engine)?;
        }

        transaction
            .execute(
                "INSERT INTO openehr_version \
                 (uid, versioned_object_uid, creating_system_id, trunk_version, branch_number, \
                  branch_version, preceding_version_uid, lifecycle_state_code, is_deleted, \
                  contribution_uid, audit_system_id, audit_change_type_code, \
                  audit_committer_name, audit_committer_json, audit_time_committed_text, \
                  audit_time_committed_utc, data_json, audit_description, signature, attestations_json, \
                  other_input_version_uids_json, chain_previous, chain_content, chain_digest, \
                  chain_tag_key_id, chain_tag_mac) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                         ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
                params![
                    row.uid,
                    row.versioned_object_uid,
                    row.creating_system_id,
                    row.trunk_version,
                    // Fallback: 0 — `db:H5.6` stores an absent trunk branch component as zero.
                    row.branch_number.unwrap_or(0),
                    row.branch_version.unwrap_or(0),
                    row.preceding_version_uid,
                    row.lifecycle_state_code,
                    i64::from(row.is_deleted),
                    row.contribution_uid,
                    row.audit_system_id,
                    row.audit_change_type_code,
                    row.audit_committer_name,
                    row.audit_committer_json,
                    row.audit_time_committed.text,
                    row.audit_time_committed.utc_seconds,
                    row.data_json,
                    row.audit_description,
                    row.signature,
                    row.attestations_json,
                    row.other_input_version_uids_json,
                    row.chain.previous.as_slice(),
                    row.chain.content.as_slice(),
                    row.chain.digest.as_slice(),
                    row.chain.tag_key_id,
                    row.chain.tag_mac,
                ],
            )
            .map_err(engine)?;

        if let Some(composition) = version.data() {
            let index = CompositionIndexRow::project(&row.uid, &ehr_id.to_string(), composition)?;
            transaction
                .execute(
                    "INSERT INTO openehr_composition_index \
                     (version_uid, ehr_id, archetype_id, template_id, category_code, \
                      composer_name, language_code, territory_code, setting_code, \
                      context_start_text, context_start_utc, context_end_text, context_end_utc) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        index.version_uid,
                        index.ehr_id,
                        index.archetype_id,
                        index.template_id,
                        index.category_code,
                        index.composer_name,
                        index.language_code,
                        index.territory_code,
                        index.setting_code,
                        index.context_start.as_ref().map(|i| i.text.clone()),
                        index.context_start.as_ref().and_then(|i| i.utc_seconds),
                        index.context_end.as_ref().map(|i| i.text.clone()),
                        index.context_end.as_ref().and_then(|i| i.utc_seconds),
                    ],
                )
                .map_err(engine)?;
        }

        transaction.commit().map_err(engine)?;
        Ok(CommitOutcome {
            version_uid: version.uid().clone(),
            created_container,
        })
    }

    // Mirrors `commit_composition` above deliberately rather than sharing its
    // transaction: the two gates, the head lookup, and the version insert are
    // identical in shape (both go through `check_commit_rules` and
    // `VersionRow::project`, so the *logic* is not duplicated, only the SQL
    // that drives it), and the one real difference is what `commit_composition`
    // does after — no `openehr_composition_index` row exists for an
    // `EHR_STATUS`, because it is not archetyped content for AQL to search
    // (`M3.32`). Factoring the transaction itself into one function shared by
    // both would need it to return a still-open `Transaction` for the caller
    // to extend, which is a real option for a future third versioned class,
    // not attempted here for a second one.
    #[allow(clippy::too_many_lines)]
    fn commit_ehr_status(
        &mut self,
        ehr_id: &HierObjectId,
        version: &Version<EhrStatus>,
        contribution_uid: &str,
    ) -> Result<CommitOutcome> {
        // Gate one, as `commit_composition`: the version, not just the status
        // inside it (`A-23`).
        version.validate_ok()?;

        // Acquire `BEGIN IMMEDIATE` before reading `head` or `chain_digest_of`
        // when standing alone; inside `create_ehr_with_status`, that caller
        // already holds `BEGIN IMMEDIATE` (`db:H5.4`, `db:H5.23`).
        let transaction = if self.creating {
            None
        } else {
            Some(
                rusqlite::Transaction::new_unchecked(
                    &self.connection,
                    rusqlite::TransactionBehavior::Immediate,
                )
                .map_err(engine)?,
            )
        };

        // The EHR must exist and its `ehr_status` reference must name this
        // container (`db:H5.20`).
        let ehr = self.get_ehr(ehr_id)?;

        let container_uid = version.uid().object_id().to_string();
        openehr_store::require_ehr_status_container(&ehr, &container_uid)?;
        let head: Option<(String, i64)> = self
            .connection
            .query_row(
                "SELECT uid, trunk_version FROM openehr_version \
                 WHERE versioned_object_uid = ?1 \
                 ORDER BY trunk_version DESC, branch_number DESC, branch_version DESC LIMIT 1",
                params![container_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(engine)?;

        // `db:H5.19`: the `EHR` named here must own the container this version
        // joins. Until this check the argument was consulted only when the
        // container was *created* (the `INSERT` below), so a commit addressed
        // to the wrong `EHR` was appended to the right container (`db:D-19`).
        // Refused as an absent container is, and before anything is written.
        if head.is_some() {
            let container = HierObjectId::new(version.uid().object_id().clone(), None)?;
            openehr_store::require_owned(
                self,
                ehr_id,
                &container,
                "EHR_STATUS",
                "versioned_object",
                &container_uid,
            )?;
        }

        // Gate two: the same shared rule `commit_composition` calls.
        let uid = version.uid().to_string();
        let already: Option<String> = self
            .connection
            .query_row(
                "SELECT uid FROM openehr_version WHERE uid = ?1",
                params![uid],
                |row| row.get(0),
            )
            .optional()
            .map_err(engine)?;
        check_commit_rules(
            head.as_ref(),
            already.is_some(),
            version.uid(),
            version.preceding_version_uid(),
        )?;
        // `db:H5.22`: the named contribution exists, is this EHR's, and declared
        // this version. After the commit rules, so a duplicate or stale commit
        // is still reported as one.
        let declared: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT ehr_id, versions_json FROM openehr_contribution WHERE uid = ?1",
                params![contribution_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(engine)?;
        openehr_store::check_membership(declared, &ehr_id.to_string(), contribution_uid, &uid)?;

        let previous_digest = head
            .as_ref()
            .map(|(uid, _)| self.chain_digest_of(uid))
            .transpose()?;
        let row = VersionRow::project(version, contribution_uid, previous_digest, None)?;
        let created_container = head.is_none();

        if created_container {
            let created =
                StoredInstant::from_date_time(version.commit_audit().time_committed().value());
            self.connection
                .execute(
                    "INSERT INTO openehr_versioned_object \
                     (uid, ehr_id, rm_type, time_created_text, time_created_utc) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        container_uid,
                        ehr_id.to_string(),
                        "EHR_STATUS",
                        created.text,
                        created.utc_seconds
                    ],
                )
                .map_err(engine)?;
        }

        self.connection
            .execute(
                "INSERT INTO openehr_version \
                 (uid, versioned_object_uid, creating_system_id, trunk_version, branch_number, \
                  branch_version, preceding_version_uid, lifecycle_state_code, is_deleted, \
                  contribution_uid, audit_system_id, audit_change_type_code, \
                  audit_committer_name, audit_committer_json, audit_time_committed_text, \
                  audit_time_committed_utc, data_json, audit_description, signature, attestations_json, \
                  other_input_version_uids_json, chain_previous, chain_content, chain_digest, \
                  chain_tag_key_id, chain_tag_mac) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                         ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
                params![
                    row.uid,
                    row.versioned_object_uid,
                    row.creating_system_id,
                    row.trunk_version,
                    // Fallback: 0 — `db:H5.6` stores an absent trunk branch component as zero.
                    row.branch_number.unwrap_or(0),
                    row.branch_version.unwrap_or(0),
                    row.preceding_version_uid,
                    row.lifecycle_state_code,
                    i64::from(row.is_deleted),
                    row.contribution_uid,
                    row.audit_system_id,
                    row.audit_change_type_code,
                    row.audit_committer_name,
                    row.audit_committer_json,
                    row.audit_time_committed.text,
                    row.audit_time_committed.utc_seconds,
                    row.data_json,
                    row.audit_description,
                    row.signature,
                    row.attestations_json,
                    row.other_input_version_uids_json,
                    row.chain.previous.as_slice(),
                    row.chain.content.as_slice(),
                    row.chain.digest.as_slice(),
                    row.chain.tag_key_id,
                    row.chain.tag_mac,
                ],
            )
            .map_err(engine)?;

        if let Some(transaction) = transaction {
            transaction.commit().map_err(engine)?;
        }
        Ok(CommitOutcome {
            version_uid: version.uid().clone(),
            created_container,
        })
    }

    // `db:H5.23`: the three steps inside one `BEGIN IMMEDIATE` transaction, so
    // a refusal or engine failure at any of them rolls back all three and no
    // rival writer can interleave mid-creation.
    fn create_ehr_with_status(
        &mut self,
        ehr: &Ehr,
        contribution: &Contribution,
        status: &Version<EhrStatus>,
    ) -> Result<CommitOutcome> {
        let ehr_id = ehr.ehr_id().clone();
        self.as_one_change(|store| {
            store.create_ehr(ehr)?;
            store.create_contribution(&ehr_id, contribution)?;
            store.commit_ehr_status(&ehr_id, status, &contribution.uid().to_string())
        })
    }

    // `db:H5.25`: the contribution and the status version, or neither.
    fn commit_ehr_status_with_contribution(
        &mut self,
        ehr_id: &HierObjectId,
        contribution: &Contribution,
        status: &Version<EhrStatus>,
    ) -> Result<CommitOutcome> {
        self.as_one_change(|store| {
            // Asked first, so an absent record is `NotFound` and not the
            // contribution insert's foreign-key failure.
            store.get_ehr(ehr_id)?;
            store.create_contribution(ehr_id, contribution)?;
            store.commit_ehr_status(ehr_id, status, &contribution.uid().to_string())
        })
    }

    fn get_version(&self, uid: &ObjectVersionId) -> Result<VersionRow> {
        let id = uid.to_string();
        self.connection
            .query_row(
                &format!(
                    "SELECT {} FROM openehr_version WHERE uid = ?1",
                    Self::VERSION_COLUMNS
                ),
                params![id],
                Self::read_version,
            )
            .optional()
            .map_err(engine)?
            .ok_or(StoreError::NotFound {
                kind: "version",
                id,
            })
    }

    fn latest_version(&self, versioned_object_uid: &HierObjectId) -> Result<VersionRow> {
        let id = versioned_object_uid.to_string();
        self.connection
            .query_row(
                &format!(
                    "SELECT {} FROM openehr_version WHERE versioned_object_uid = ?1 \
                     ORDER BY trunk_version DESC, branch_number DESC, branch_version DESC LIMIT 1",
                    Self::VERSION_COLUMNS
                ),
                params![id],
                Self::read_version,
            )
            .optional()
            .map_err(engine)?
            .ok_or(StoreError::NotFound {
                kind: "versioned_object",
                id,
            })
    }

    fn versioned_object_owner(
        &self,
        versioned_object_uid: &HierObjectId,
    ) -> Result<(HierObjectId, String)> {
        let id = versioned_object_uid.to_string();
        let (ehr, rm_type): (String, String) = self
            .connection
            .query_row(
                "SELECT ehr_id, rm_type FROM openehr_versioned_object WHERE uid = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(engine)?
            .ok_or(StoreError::NotFound {
                kind: "versioned_object",
                id,
            })?;
        Ok((ehr.parse()?, rm_type))
    }

    fn version_at_time(
        &self,
        versioned_object_uid: &HierObjectId,
        at: &DvDateTime,
    ) -> Result<VersionRow> {
        let id = versioned_object_uid.to_string();
        let Some(at_seconds) = StoredInstant::from_date_time(at.value()).utc_seconds else {
            // The query instant is not established — a local time with no
            // offset. Answering with *some* version would be a guess about the
            // zone, so this refuses, exactly as
            // `VersionedObject::version_at_time` returns `None` (V8.6).
            return Err(StoreError::NotFound {
                kind: "version",
                id,
            });
        };
        let settled = settled_by(at_seconds);
        let sql = version_at_time_candidates_sql(Placeholder::Question);
        let mut statement = self.connection.prepare(&sql).map_err(engine)?;
        let candidates = statement
            .query_map(params![id, at_seconds, settled, id, settled], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(engine)?;
        let uid = version_uid_at_time(at, candidates.map(|row| row.map_err(engine)))?;
        self.get_version(&uid.ok_or(StoreError::NotFound {
            kind: "version",
            id,
        })?)
    }

    fn all_versions(&self, versioned_object_uid: &HierObjectId) -> Result<Vec<VersionRow>> {
        let mut statement = self
            .connection
            .prepare(&format!(
                "SELECT {} FROM openehr_version WHERE versioned_object_uid = ?1 \
                 ORDER BY trunk_version ASC, branch_number ASC, branch_version ASC",
                Self::VERSION_COLUMNS
            ))
            .map_err(engine)?;
        let rows = statement
            .query_map(
                params![versioned_object_uid.to_string()],
                Self::read_version,
            )
            .map_err(engine)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(engine)
    }

    fn chain_checkpoint(&self, versioned_object_uid: &HierObjectId) -> Result<String> {
        // Computed from the stored rows in the same order `all_versions` reads
        // them, and formatted exactly as `Chain::checkpoint` formats one, so a
        // checkpoint taken from the database and one recomputed from a rebuilt
        // chain are the same string. If they were merely equivalent, comparing
        // them would need a parser, and a witness that needs a parser is a
        // witness nobody runs.
        let versions = self.all_versions(versioned_object_uid)?;
        let head = versions
            .last()
            .map_or_else(|| "0".repeat(64), |v| hex32(&v.chain.digest));
        Ok(format!(
            "entries={} head={} last_version={}",
            versions.len(),
            head,
            versions.last().map_or("-", |v| v.uid.as_str())
        ))
    }

    fn find_compositions_by_archetype(
        &self,
        ehr_id: &HierObjectId,
        archetype_id: &str,
    ) -> Result<Vec<CompositionIndexRow>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT version_uid, ehr_id, archetype_id, template_id, category_code, \
                        composer_name, language_code, territory_code, setting_code, \
                        context_start_text, context_start_utc, context_end_text, context_end_utc \
                 FROM openehr_composition_index \
                 WHERE ehr_id = ?1 AND archetype_id = ?2 \
                 ORDER BY version_uid",
            )
            .map_err(engine)?;
        let rows = statement
            .query_map(
                params![ehr_id.to_string(), archetype_id],
                Self::read_index_row,
            )
            .map_err(engine)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(engine)
    }

    fn versions_page_in(
        &self,
        ehr: &HierObjectId,
        versioned_object_uid: &HierObjectId,
        rm_type: &str,
        offset: usize,
        count: usize,
    ) -> Result<RowPage<VersionRow>> {
        openehr_store::require_owned(
            self,
            ehr,
            versioned_object_uid,
            rm_type,
            "versioned_object",
            &versioned_object_uid.to_string(),
        )?;
        let id = versioned_object_uid.to_string();
        self.read_page(
            "SELECT count(*) FROM openehr_version WHERE versioned_object_uid = ?1",
            params![id],
            &format!(
                "SELECT {} FROM openehr_version WHERE versioned_object_uid = ?1 \
                 ORDER BY trunk_version ASC, branch_number ASC, branch_version ASC \
                 LIMIT ?2 OFFSET ?3",
                Self::VERSION_COLUMNS
            ),
            params![id, sql_count(count), sql_count(offset)],
            Self::read_version,
        )
    }

    fn find_compositions_by_archetype_page(
        &self,
        ehr_id: &HierObjectId,
        archetype_id: &str,
        offset: usize,
        count: usize,
    ) -> Result<RowPage<CompositionIndexRow>> {
        let id = ehr_id.to_string();
        self.read_page(
            "SELECT count(*) FROM openehr_composition_index \
             WHERE ehr_id = ?1 AND archetype_id = ?2",
            params![id, archetype_id],
            "SELECT version_uid, ehr_id, archetype_id, template_id, category_code, \
                    composer_name, language_code, territory_code, setting_code, \
                    context_start_text, context_start_utc, context_end_text, context_end_utc \
             FROM openehr_composition_index \
             WHERE ehr_id = ?1 AND archetype_id = ?2 \
             ORDER BY version_uid LIMIT ?3 OFFSET ?4",
            params![id, archetype_id, sql_count(count), sql_count(offset)],
            Self::read_index_row,
        )
    }
}

/// A `LIMIT` or `OFFSET` for SQLite, which takes an `i64`. A value past
/// `i64::MAX` saturates: as a limit it means "all of them", and as an offset
/// "past the end". Both are what the caller asked for, and neither can wrap
/// into a negative, which SQLite would read as "no limit".
fn sql_count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}
