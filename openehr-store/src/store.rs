//! The store trait.
//!
//! # Every engine enforces the same commit rules
//!
//! [`Store::commit_composition`] is specified to refuse exactly what
//! `VersionedObject::commit` refuses — a version belonging to another container,
//! a duplicate, a missing or stale predecessor. Those are not database
//! constraints that happen to be convenient; they are the difference between a
//! history that connects and one that reads back and does not
//! (`V8.1`–`V8.5`).
//!
//! An engine is free to enforce them with a unique index instead of a query, and
//! [`crate::conformance`] does not care how — only that the refusal happens and
//! is distinguishable.
//!
//! [`check_commit_rules`] is the check itself, factored out so a second
//! versioned class — [`Store::commit_ehr_status`], today — calls the same
//! function rather than re-deriving the same three-way match beside it. Two
//! copies of one rule are exactly the shape that let `openehr-mariadb`
//! diverge from `openehr-mysql` unnoticed (`W-01`), one level down from DDL
//! to logic.

use crate::error::{Result, StoreError};
use crate::record::{CompositionIndexRow, VersionRow};
use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
use openehr::rm::common::{CommitError, Contribution, Version};
use openehr::rm::data_types::DvDateTime;
use openehr::rm::ehr::{Composition, Ehr, EhrStatus};

/// `Ok` only when `ehr` owns the container and it holds `rm_type`; otherwise
/// the **same** `NotFound` an absent container gets, carrying `kind` and `id`
/// (`db:H5.18`). A different `EHR`, a different `rm_type` and no such
/// container are deliberately one outcome.
///
/// See “Checking ownership and modifiability” in the `openehr-sqlite`
/// crate documentation for a runnable example.
///
/// # Errors
///
/// `NotFound` as above, or any engine failure from the owner lookup.
pub fn require_owned<S: Store + ?Sized>(
    store: &S,
    ehr: &HierObjectId,
    container: &HierObjectId,
    rm_type: &str,
    kind: &'static str,
    id: &str,
) -> Result<()> {
    match store.versioned_object_owner(container) {
        Ok((owner, actual)) if owner.to_string() == ehr.to_string() && actual == rm_type => Ok(()),
        Ok(_) | Err(StoreError::NotFound { .. }) => Err(StoreError::NotFound {
            kind,
            id: id.to_owned(),
        }),
        Err(other) => Err(other),
    }
}

/// One page of an ordered result, with the size of the whole (`db:P6.15`,
/// `db:P6.25`): a caller can always tell a short page from a short result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPage<T> {
    /// The rows on this page, in the result's order.
    pub rows: Vec<T>,
    /// How many rows the whole result has, before `offset` and `count`.
    pub total: usize,
}

impl<T> RowPage<T> {
    /// The page `offset..offset + count` of a result already read in full.
    ///
    /// What the default paged lookups use. Correct for any engine, and
    /// **unbounded**: the whole result is read to produce one page
    /// (`db:P6.25`).
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_store::store::RowPage;
    ///
    /// // The last page of five rows, two at a time: one row, out of five.
    /// let page = RowPage::of(vec!["a", "b", "c", "d", "e"], 4, 2);
    /// assert_eq!(page.rows, ["e"]);
    /// assert_eq!(page.total, 5);
    ///
    /// // Past the end: no rows, and the total still says why.
    /// let past = RowPage::of(vec![1, 2], 10, 2);
    /// assert!(past.rows.is_empty());
    /// assert_eq!(past.total, 2);
    /// ```
    #[must_use]
    pub fn of(all: Vec<T>, offset: usize, count: usize) -> Self {
        let total = all.len();
        Self {
            rows: all.into_iter().skip(offset).take(count).collect(),
            total,
        }
    }
}

/// The `EHR_STATUS` container `ehr.ehr_status()` *names*, when it names one
/// at all (`None` when the reference holds no [`HierObjectId`]:
/// [`Ehr::new`] checks the reference's declared type, not the identifier kind
/// inside it — `lib:A-21`'s residual).
///
/// Naming is not owning (`db:H5.20`). The reference is whatever the caller
/// submitted when the `EHR` was created, so a read through it must still be
/// scoped ([`Store::latest_version_in`], [`Store::version_at_time_in`]) and
/// the write gate must go through [`ehr_is_modifiable`].
#[must_use]
pub fn ehr_status_container(ehr: &Ehr) -> Option<HierObjectId> {
    match ehr.ehr_status().id() {
        ObjectId::HierObjectId(uid) => Some(uid.clone()),
        _ => None,
    }
}

/// Refuses an `EHR` this schema could not give back as it was given
/// (`db:H5.24`, `db:D-40`). Every engine's `create_ehr` calls it before
/// writing.
///
/// The `EHR` row holds the identifier text of `ehr_status` and `ehr_access`
/// and the lexical form of `time_created`. A namespace other than `local`, an
/// identifier that is not a `HIER_OBJECT_ID`, any composition, contribution or
/// folder reference, or another attribute of `time_created` would be dropped or
/// changed, or would leave a record nothing could read.
///
/// # Errors
///
/// Returns [`StoreError::Unsupported`], naming what could not be kept.
///
/// # Examples
///
/// ```
/// use openehr_store::{StoreError, require_storable_ehr};
/// # use openehr::base::{HierObjectId, ObjectId, ObjectRef};
/// # use openehr::rm::data_types::DvDateTime;
/// # use openehr::rm::ehr::Ehr;
/// # let reference = |kind: &str, id: &str| -> Result<ObjectRef, Box<dyn std::error::Error>> {
/// #     Ok(ObjectRef::new("local", kind, ObjectId::HierObjectId(id.parse()?))?)
/// # };
/// # let ehr = Ehr::new(
/// #     "example.org".parse::<HierObjectId>()?,
/// #     "7d44b88c-4199-4bad-97dc-d78268e01398".parse()?,
/// #     reference("VERSIONED_EHR_STATUS", "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01")?,
/// #     reference("VERSIONED_EHR_ACCESS", "8849182c-82ad-4088-a07f-48ead4180515")?,
/// #     DvDateTime::new("2024-05-17T09:00:00Z")?,
/// # )?;
///
/// // A freshly created EHR, its two references in the `local` namespace.
/// require_storable_ehr("example", &ehr)?;
/// // A composition reference has no column; storing it would drop it.
/// let with_content = ehr.with_composition(reference(
///     "VERSIONED_COMPOSITION",
///     "3f1c2b4a-1d2e-4f50-8a6b-7c8d9e0f1a2b",
/// )?);
/// assert!(matches!(
///     require_storable_ehr("example", &with_content),
///     Err(StoreError::Unsupported { .. })
/// ));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn require_storable_ehr(engine: &'static str, ehr: &Ehr) -> Result<()> {
    let kept =
        |r: &ObjectRef| r.namespace() == "local" && matches!(r.id(), ObjectId::HierObjectId(_));
    let what = if !kept(ehr.ehr_status()) || !kept(ehr.ehr_access()) {
        Some("an EHR reference that is not a local HIER_OBJECT_ID")
    } else if !ehr.compositions().is_empty()
        || !ehr.contributions().is_empty()
        || !ehr.folders().is_empty()
        || ehr.directory().is_some()
    {
        Some("an EHR's composition, contribution or folder references")
    } else if DvDateTime::new(&ehr.time_created().value().to_string())
        .ok()
        .as_ref()
        != Some(ehr.time_created())
    {
        Some("an attribute of EHR.time_created other than its value")
    } else {
        None
    };
    what.map_or(Ok(()), |what| {
        Err(StoreError::Unsupported {
            engine,
            what,
            spec_ref: "db:H5.24",
        })
    })
}

/// Checks that an `EHR_STATUS` commit addresses the container `ehr.ehr_status()`
/// names (`db:H5.20`).
///
/// Without this check, a direct caller of [`Store::commit_ehr_status`] can
/// create an orphan `EHR_STATUS` container under `ehr_id` that neither
/// [`ehr_is_modifiable`] nor the status read routes ever consult.
///
/// # Errors
///
/// Returns [`StoreError::Conflict`] (`ehr_status`) when `ehr.ehr_status()`
/// does not name a `HierObjectId` matching `container_uid`.
///
/// # Examples
///
/// ```
/// use openehr_store::{StoreError, require_ehr_status_container};
/// # use openehr::base::{HierObjectId, ObjectId, ObjectRef};
/// # use openehr::rm::data_types::DvDateTime;
/// # use openehr::rm::ehr::Ehr;
/// # let reference = |kind: &str, id: &str| -> Result<ObjectRef, Box<dyn std::error::Error>> {
/// #     Ok(ObjectRef::new("local", kind, ObjectId::HierObjectId(id.parse()?))?)
/// # };
/// # let ehr = Ehr::new(
/// #     "example.org".parse::<HierObjectId>()?,
/// #     "7d44b88c-4199-4bad-97dc-d78268e01398".parse()?,
/// #     reference("VERSIONED_EHR_STATUS", "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01")?,
/// #     reference("VERSIONED_EHR_ACCESS", "8849182c-82ad-4088-a07f-48ead4180515")?,
/// #     DvDateTime::new("2024-05-17T09:00:00Z")?,
/// # )?;
///
/// // The container the EHR's own `ehr_status` reference names.
/// require_ehr_status_container(&ehr, "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01")?;
/// // Any other container would be an orphan status no read consults.
/// assert!(matches!(
///     require_ehr_status_container(&ehr, "3f1c2b4a-1d2e-4f50-8a6b-7c8d9e0f1a2b"),
///     Err(StoreError::Conflict { .. })
/// ));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn require_ehr_status_container(ehr: &Ehr, container_uid: &str) -> Result<()> {
    match ehr_status_container(ehr) {
        Some(expected) if expected.to_string() == container_uid => Ok(()),
        _ => Err(StoreError::Conflict {
            kind: "ehr_status",
            id: container_uid.to_owned(),
        }),
    }
}

/// Whether `ehr` currently accepts new content (`EHR_STATUS.is_modifiable`,
/// `db:H5.17`), read fresh from the store, never from a cached value.
///
/// The three states of `db:H5.20`:
///
/// - **No such container** (or a reference naming no `HierObjectId`): no
///   status has ever been committed, and a freshly created record is
///   modifiable by default.
/// - **This `EHR`'s own `EHR_STATUS` container**: its latest version
///   decides. A logically deleted status (`data_json` absent) is **not**
///   modifiable — not a shape openEHR gives a status version any reason to
///   take, and not evidence that the record is open.
/// - **Another `EHR`'s container, or one holding other content**: an
///   inconsistent reference, refused as [`StoreError::Conflict`]. Reading it
///   as "never committed" would let any record escape its own deactivation —
///   or be locked by another chart's — just by naming a container (`db:D-23`).
///
/// One function for every engine. `openehr-sqlite` and `openehr-postgresql`
/// each carried an identical private copy that read the reference unscoped.
///
/// See “Checking ownership and modifiability” in the `openehr-sqlite`
/// crate documentation for a runnable example.
///
/// # Errors
///
/// [`StoreError::Conflict`] for an inconsistent reference; an engine or JSON
/// error from reading the status.
pub fn ehr_is_modifiable<S: Store + ?Sized>(store: &S, ehr: &Ehr) -> Result<bool> {
    let Some(container) = ehr_status_container(ehr) else {
        return Ok(true);
    };
    match store.versioned_object_owner(&container) {
        Err(StoreError::NotFound { .. }) => Ok(true),
        Err(other) => Err(other),
        Ok((owner, rm_type))
            if owner.to_string() == ehr.ehr_id().to_string() && rm_type == "EHR_STATUS" =>
        {
            let row = store.latest_version(&container)?;
            let Some(json) = row.data_json else {
                return Ok(false);
            };
            let status: EhrStatus = serde_json::from_str(&json)?;
            Ok(status.is_modifiable())
        }
        Ok(_) => Err(StoreError::Conflict {
            kind: "ehr_status",
            id: container.to_string(),
        }),
    }
}

/// Selects the metadata needed to resolve a historical read (`db:H5.13`).
///
/// Bind five values, in this order: the container UID; the query's whole UTC
/// second; [`settled_by`] that second; the container UID again; and
/// [`settled_by`] that second again.
///
/// A row's derived second is the earliest its text can mean. A commit time
/// written to the hour can therefore look eligible for up to an hour before it
/// is, so every row in that hour is a candidate, and with them the latest
/// occupied second before it, whose rows are certainly eligible
/// (`lib:A-166`). [`version_uid_at_time`] then decides from the text.
#[must_use]
pub fn version_at_time_candidates_sql(placeholder: crate::Placeholder) -> String {
    format!(
        "SELECT uid, audit_time_committed_text, trunk_version FROM openehr_version \
         WHERE versioned_object_uid = {} AND audit_time_committed_utc <= {} \
           AND (audit_time_committed_utc > {} OR audit_time_committed_utc = \
             (SELECT MAX(audit_time_committed_utc) FROM openehr_version \
              WHERE versioned_object_uid = {} AND audit_time_committed_utc <= {}))",
        placeholder.render(1),
        placeholder.render(2),
        placeholder.render(3),
        placeholder.render(4),
        placeholder.render(5)
    )
}

/// The UTC second by which a commit time must have begun to be certainly over at
/// `at_seconds`: an hour before, the longest a time of day can leave open.
///
/// ```
/// // `09Z` is any second from 09:00:00 to 09:59:59, so it is over at 10:00:00.
/// assert_eq!(openehr_store::store::settled_by(36_000), 32_400);
/// ```
#[must_use]
pub const fn settled_by(at_seconds: i64) -> i64 {
    at_seconds.saturating_sub(3_600)
}

/// Resolves an inclusive cutoff over candidate (UID, commit time, trunk version)
/// rows from [`version_at_time_candidates_sql`]. Only the winning immutable
/// version needs to be fetched with its content.
///
/// # Errors
///
/// Returns a driver error or a parsing error for malformed stored metadata.
///
/// # Examples
///
/// ```
/// use openehr::rm::data_types::DvDateTime;
/// use openehr_store::store::version_uid_at_time;
///
/// let uid = |n: u32| format!("87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::{n}");
/// let candidates = || {
///     [
///         Ok((uid(1), "2024-05-17T09:00:00Z".to_owned(), 1)),
///         Ok((uid(2), "2024-05-17T10:00:00Z".to_owned(), 2)),
///     ]
/// };
/// let at = |t: &str| DvDateTime::new(t);
/// // The cutoff is inclusive, and a time before every commit finds nothing.
/// assert_eq!(version_uid_at_time(&at("2024-05-17T09:30:00Z")?, candidates())?.map(|v| v.to_string()), Some(uid(1)));
/// assert_eq!(version_uid_at_time(&at("2024-05-17T10:00:00Z")?, candidates())?.map(|v| v.to_string()), Some(uid(2)));
/// assert_eq!(version_uid_at_time(&at("2024-05-17T08:00:00Z")?, candidates())?, None);
/// // A stored uid that is not a version id is refused, not skipped.
/// let broken = [Ok(("not-a-version".to_owned(), "2024-05-17T09:00:00Z".to_owned(), 1))];
/// assert!(version_uid_at_time(&at("2024-05-17T09:30:00Z")?, broken).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn version_uid_at_time(
    at: &DvDateTime,
    candidates: impl IntoIterator<Item = Result<(String, String, i64)>>,
) -> Result<Option<ObjectVersionId>> {
    let mut candidates = candidates.into_iter();
    version_uid_at_time_iter(at, &mut candidates)
}

/// Non-generic implementation, so closure coverage reflects one source body
/// rather than one independently instrumented copy per driver iterator.
fn version_uid_at_time_iter(
    at: &DvDateTime,
    candidates: &mut dyn Iterator<Item = Result<(String, String, i64)>>,
) -> Result<Option<ObjectVersionId>> {
    use openehr::base::iso8601::DateTime;
    use std::cmp::Ordering;

    let mut latest: Option<(DateTime, (u32, u32, u32), ObjectVersionId)> = None;
    for candidate in candidates {
        // The trunk number alone cannot order a branch against its trunk
        // version, so the tie is broken on the whole tree position.
        let (uid, text, _trunk) = candidate?;
        let uid: ObjectVersionId = uid.parse().map_err(|_| {
            openehr::ParseError::invariant("OBJECT_VERSION_ID", "invalid stored version uid")
        })?;
        let position = tree_position(&uid);
        let time: DateTime = text.parse().map_err(|_| {
            openehr::ParseError::invariant("DV_DATE_TIME", "invalid stored commit time")
        })?;
        if !time.semantic_cmp(at.value()).is_some_and(Ordering::is_le) {
            continue;
        }
        let replaces = latest.as_ref().is_none_or(|(best_time, best_position, _)| {
            // Both qualify, so one must be chosen even where their own order is
            // open (`lib:V8.6`, `lib:A-166`).
            time.earliest_cmp(best_time)
                .unwrap_or(Ordering::Equal)
                .then_with(|| position.cmp(best_position))
                .is_gt()
        });
        if replaces {
            latest = Some((time, position, uid));
        }
    }
    Ok(latest.map(|(_, _, uid)| uid))
}

/// What a successful commit produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOutcome {
    /// The version identifier now at the head of the container.
    pub version_uid: ObjectVersionId,
    /// Whether the container was created by this commit.
    pub created_container: bool,
}

/// The commit rules every engine enforces, for every versioned class: refuse
/// a duplicate, a version belonging to another container, one that does not
/// name the current head (`V8.1`–`V8.5`, see the module header), or one that
/// would not become the head (`db:H5.8`, `db:D-38`).
///
/// Pure and connection-agnostic — `head` is the container's current head, if
/// any, as `(uid, trunk_version)`; `already_exists` is whether a version
/// with this exact uid is already stored; `uid` is the identifier of the
/// version being committed and `preceding_version_uid` what it claims to
/// follow.
///
/// The head is the greatest tree position, trunk then branch, so a successor
/// must be greater than it. Otherwise a store would accept a version that is
/// never the latest, and its history would read back in an order the digest
/// chain was not built in. An engine resolves these
/// however it stores versions and then asks this one question.
///
/// # Errors
///
/// Returns [`StoreError::Commit`] naming which rule was broken.
///
/// # Examples
///
/// ```
/// use openehr::base::ObjectVersionId;
/// use openehr::rm::common::CommitError;
/// use openehr_store::{StoreError, check_commit_rules};
///
/// let v = |n: &str| -> Result<ObjectVersionId, Box<dyn std::error::Error>> {
///     Ok(format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::example.org::{n}").parse()?)
/// };
/// let rule = |r: openehr_store::Result<()>| match r {
///     Err(StoreError::Commit(e)) => Some(e),
///     _ => None,
/// };
/// let head = (v("2")?.to_string(), 2);
///
/// // An empty container takes a version that names no predecessor.
/// check_commit_rules(None, false, &v("1")?, None)?;
/// // The next version names the head and comes after it.
/// check_commit_rules(Some(&head), false, &v("3")?, Some(&v("2")?))?;
///
/// assert_eq!(
///     rule(check_commit_rules(Some(&head), true, &v("3")?, Some(&v("2")?))),
///     Some(CommitError::DuplicateVersion)
/// );
/// // Written against version 1 after someone else committed version 2.
/// assert_eq!(
///     rule(check_commit_rules(Some(&head), false, &v("2.1.1")?, Some(&v("1")?))),
///     Some(CommitError::NotLatest)
/// );
/// // A successor that would not become the head.
/// assert_eq!(
///     rule(check_commit_rules(Some(&head), false, &v("1.1.1")?, Some(&v("2")?))),
///     Some(CommitError::NotAfterLatest)
/// );
/// // A container with a head takes no version that claims none.
/// assert_eq!(
///     rule(check_commit_rules(Some(&head), false, &v("3")?, None)),
///     Some(CommitError::PrecedingVersionMismatch)
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn check_commit_rules(
    head: Option<&(String, i64)>,
    already_exists: bool,
    uid: &ObjectVersionId,
    preceding_version_uid: Option<&ObjectVersionId>,
) -> Result<()> {
    if already_exists {
        return Err(StoreError::Commit(CommitError::DuplicateVersion));
    }
    match (head, preceding_version_uid) {
        (None, None) => Ok(()),
        (None, Some(_)) | (Some(_), None) => {
            Err(StoreError::Commit(CommitError::PrecedingVersionMismatch))
        }
        (Some((latest, _)), Some(preceding)) => {
            if latest != &preceding.to_string() {
                return Err(StoreError::Commit(CommitError::NotLatest));
            }
            // `preceding` names the head, so it is the head's tree position.
            if tree_position(uid) > tree_position(preceding) {
                Ok(())
            } else {
                Err(StoreError::Commit(CommitError::NotAfterLatest))
            }
        }
    }
}

/// A version's place in the tree, ordered as every engine finds its head: a
/// trunk version has zero for both branch numbers (`db:H5.6`).
fn tree_position(uid: &ObjectVersionId) -> (u32, u32, u32) {
    let tree = uid.version_tree_id();
    (
        tree.trunk_version(),
        tree.branch_number().unwrap_or(0),
        tree.branch_version().unwrap_or(0),
    )
}

/// A persistent openEHR repository.
///
/// # What this trait is not
///
/// It is not an `AQL` engine, though this crate now has one:
/// [`crate::aql::execute`], one `EHR`, one archetype-predicated containment
/// level, over exactly the trait methods below (`db:S1.6`, amended
/// 2026-09-13, `P6.20`–`P6.24`). General AQL execution — an
/// archetype-authored `WHERE` clause over arbitrary nested structure —
/// still needs an archetype engine neither this crate nor `openehr`
/// implements (`lib:A-40`). What the schema offers a query beyond that
/// bounded subset is only an index over the attributes the Reference Model
/// fixes, which is what an `AQL` `FROM` clause filters on before it reaches
/// into content.
pub trait Store {
    /// Which engine backs this store, for error messages.
    fn engine(&self) -> &'static str;

    /// Installs the schema.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Engine`] if the engine rejects the DDL.
    fn install(&mut self) -> Result<()>;

    /// Creates an EHR.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Conflict`] if the record already exists.
    fn create_ehr(&mut self, ehr: &Ehr) -> Result<()>;

    /// Reads an EHR.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::NotFound`] if there is no such record.
    fn get_ehr(&self, ehr_id: &HierObjectId) -> Result<Ehr>;

    /// Records a contribution.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Conflict`] if it already exists.
    fn create_contribution(
        &mut self,
        ehr_id: &HierObjectId,
        contribution: &Contribution,
    ) -> Result<()>;

    /// Commits one version of a composition.
    ///
    /// Validates before writing: a store that accepted an invalid composition
    /// would make every later reader's `validate()` fail on data it cannot fix.
    ///
    /// # Errors
    ///
    /// - [`crate::StoreError::Invalid`] if the composition breaks a Reference
    ///   Model invariant.
    /// - [`crate::StoreError::Commit`] if the version does not belong at the
    ///   head of its container — see the module header.
    /// - [`crate::StoreError::NotFound`] if the EHR does not exist.
    fn commit_composition(
        &mut self,
        ehr_id: &HierObjectId,
        version: &Version<Composition>,
        contribution_uid: &str,
    ) -> Result<CommitOutcome>;

    /// Commits one version of an `EHR_STATUS`.
    ///
    /// The same commit rules as [`Store::commit_composition`]
    /// ([`check_commit_rules`]), against the same `openehr_version` table —
    /// openEHR versions every class the same way (module header). The
    /// version's container (`version.uid().object_id()`) MUST match the
    /// `HierObjectId` named by `ehr.ehr_status()`
    /// ([`require_ehr_status_container`], `db:H5.20`), so a caller cannot
    /// commit an orphan status container that [`ehr_is_modifiable`] would
    /// ignore. There is no per-`EHR_STATUS` index row to project —
    /// `openehr_composition_index` exists for archetype search, and an
    /// `EHR_STATUS` is not archetyped content (`M3.32`).
    ///
    /// # Errors
    ///
    /// - [`crate::StoreError::Invalid`] if the status breaks a Reference
    ///   Model invariant.
    /// - [`crate::StoreError::Conflict`] if the version's container does not
    ///   match `ehr.ehr_status()`.
    /// - [`crate::StoreError::Commit`] if the version does not belong at the
    ///   head of its container — see the module header.
    /// - [`crate::StoreError::NotFound`] if the EHR does not exist.
    fn commit_ehr_status(
        &mut self,
        ehr_id: &HierObjectId,
        version: &Version<EhrStatus>,
        contribution_uid: &str,
    ) -> Result<CommitOutcome>;

    /// Creates an `EHR`, the contribution that declares its first
    /// `EHR_STATUS`, and that status version, as **one change**
    /// (`db:H5.23`): all three are written, or none is.
    ///
    /// Each step refuses exactly as its own method does
    /// ([`Store::create_ehr`], [`Store::create_contribution`],
    /// [`Store::commit_ehr_status`] under `contribution.uid()`), and a
    /// refusal or an engine failure at any step leaves no row from any of them.
    /// Three separate calls are not equivalent: an engine failure after the
    /// first leaves a record with no status, which nothing can then repair
    /// (`db:D-33`).
    ///
    /// No default body, on purpose. The only body every engine could share is
    /// the three calls in sequence, which is the defect.
    ///
    /// # Errors
    ///
    /// The first error of the three steps, after the earlier steps' rows are
    /// removed: [`crate::StoreError::Conflict`] for an existing `EHR` or
    /// contribution, [`crate::StoreError::Invalid`],
    /// [`crate::StoreError::Commit`] or
    /// [`crate::StoreError::NotInContribution`] for the status, or
    /// [`crate::StoreError::Engine`].
    fn create_ehr_with_status(
        &mut self,
        ehr: &Ehr,
        contribution: &Contribution,
        status: &Version<EhrStatus>,
    ) -> Result<CommitOutcome>;

    /// Commits an `EHR_STATUS` version together with the contribution that
    /// declares it, as **one change** (`db:H5.25`): both are written, or
    /// neither is.
    ///
    /// Each part refuses exactly as its own method does
    /// ([`Store::create_contribution`], [`Store::commit_ehr_status`] under
    /// `contribution.uid()`). Two separate calls are not equivalent: a refused
    /// or failed status commit would leave a contribution declaring a version
    /// that does not exist.
    ///
    /// No default body, for the reason [`Store::create_ehr_with_status`] has
    /// none.
    ///
    /// # Errors
    ///
    /// [`crate::StoreError::NotFound`] if the EHR does not exist, otherwise the
    /// first error of the two steps, with nothing written.
    fn commit_ehr_status_with_contribution(
        &mut self,
        ehr_id: &HierObjectId,
        contribution: &Contribution,
        status: &Version<EhrStatus>,
    ) -> Result<CommitOutcome>;

    /// Reads one version by identifier.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::NotFound`] if there is no such version.
    fn get_version(&self, uid: &ObjectVersionId) -> Result<VersionRow>;

    /// The latest version of a container.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::NotFound`] if the container has no
    /// versions.
    fn latest_version(&self, versioned_object_uid: &HierObjectId) -> Result<VersionRow>;

    /// The `EHR` that owns a container, and the kind of content it holds
    /// (`COMPOSITION`, `EHR_STATUS`, …). The one primitive the scoped lookups
    /// and the commit-time ownership check are built on (`db:H5.18`,
    /// `db:H5.19`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::NotFound`] (`versioned_object`) if there is
    /// no such container, or [`crate::StoreError::Engine`] on an engine failure.
    fn versioned_object_owner(
        &self,
        versioned_object_uid: &HierObjectId,
    ) -> Result<(HierObjectId, String)>;

    /// The latest version of a container **that `ehr` owns and that holds
    /// `rm_type`** (`db:H5.18`).
    ///
    /// A container owned by another `EHR`, or holding another kind of content,
    /// is answered with the same [`crate::StoreError::NotFound`] an absent one
    /// gets, so the answer reveals nothing about records the caller did not
    /// name correctly. Use this, not [`Store::latest_version`], for anything
    /// reached through an `EHR` path.
    ///
    /// # Errors
    ///
    /// [`crate::StoreError::NotFound`] as above, or an engine failure.
    fn latest_version_in(
        &self,
        ehr: &HierObjectId,
        versioned_object_uid: &HierObjectId,
        rm_type: &str,
    ) -> Result<VersionRow> {
        require_owned(
            self,
            ehr,
            versioned_object_uid,
            rm_type,
            "versioned_object",
            &versioned_object_uid.to_string(),
        )?;
        self.latest_version(versioned_object_uid)
    }

    /// Every version of a container `ehr` owns and that holds `rm_type`,
    /// oldest first (`db:H5.18`). Same refusal shape as
    /// [`Store::latest_version_in`].
    ///
    /// # Errors
    ///
    /// [`crate::StoreError::NotFound`] when not owned or not of that type, or
    /// an engine failure.
    fn all_versions_in(
        &self,
        ehr: &HierObjectId,
        versioned_object_uid: &HierObjectId,
        rm_type: &str,
    ) -> Result<Vec<VersionRow>> {
        require_owned(
            self,
            ehr,
            versioned_object_uid,
            rm_type,
            "versioned_object",
            &versioned_object_uid.to_string(),
        )?;
        self.all_versions(versioned_object_uid)
    }

    /// One version, by identifier, **only if `ehr` owns its container and the
    /// container holds `rm_type`** (`db:H5.18`). A mismatch is
    /// [`crate::StoreError::NotFound`] of kind `version`, exactly what an
    /// absent version gets.
    ///
    /// # Errors
    ///
    /// [`crate::StoreError::NotFound`] as above, or an engine failure.
    ///
    /// # Panics
    ///
    /// Never: an `OBJECT_VERSION_ID` parses only if its object part is a `UID`,
    /// and a bare `UID` is always a valid `HIER_OBJECT_ID`.
    fn get_version_in(
        &self,
        ehr: &HierObjectId,
        uid: &ObjectVersionId,
        rm_type: &str,
    ) -> Result<VersionRow> {
        // A version identifier names its container, so the container is not
        // an extra input a caller could get wrong.
        let container = HierObjectId::new(uid.object_id().clone(), None)
            .expect("an OBJECT_VERSION_ID's object part is always a valid HIER_OBJECT_ID");
        require_owned(self, ehr, &container, rm_type, "version", &uid.to_string())?;
        self.get_version(uid)
    }

    /// The version current at a given time.
    ///
    /// Ordering uses the derived UTC column, so a version whose commit time is
    /// not an established instant is **skipped**, exactly as
    /// `VersionedObject::version_at_time` skips it (`V8.6`). A store that
    /// ordered on the lexical form would sort `2026-07-31T09:00:00+02:00` after
    /// `2026-07-31T08:30:00Z`, which is the wrong way round.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::NotFound`] if no version was current then.
    fn version_at_time(
        &self,
        versioned_object_uid: &HierObjectId,
        at: &DvDateTime,
    ) -> Result<VersionRow>;

    /// One page of [`Store::all_versions_in`], oldest first, with the total
    /// (`db:P6.25`). Same refusal shape as [`Store::latest_version_in`].
    ///
    /// The default reads every version and slices. An engine overrides it to
    /// page in the engine; `openehr-sqlite` does.
    ///
    /// # Errors
    ///
    /// As [`Store::all_versions_in`].
    fn versions_page_in(
        &self,
        ehr: &HierObjectId,
        versioned_object_uid: &HierObjectId,
        rm_type: &str,
        offset: usize,
        count: usize,
    ) -> Result<RowPage<VersionRow>> {
        Ok(RowPage::of(
            self.all_versions_in(ehr, versioned_object_uid, rm_type)?,
            offset,
            count,
        ))
    }

    /// One page of [`Store::find_compositions_by_archetype`], in its order,
    /// with the total (`db:P6.25`). The default reads every match and slices.
    ///
    /// # Errors
    ///
    /// As [`Store::find_compositions_by_archetype`].
    fn find_compositions_by_archetype_page(
        &self,
        ehr_id: &HierObjectId,
        archetype_id: &str,
        offset: usize,
        count: usize,
    ) -> Result<RowPage<CompositionIndexRow>> {
        Ok(RowPage::of(
            self.find_compositions_by_archetype(ehr_id, archetype_id)?,
            offset,
            count,
        ))
    }

    /// The version current at `at` of a container **that `ehr` owns and that
    /// holds `rm_type`** (`db:H5.18`, `db:H5.20`). Same refusal shape as
    /// [`Store::latest_version_in`].
    ///
    /// # Errors
    ///
    /// [`crate::StoreError::NotFound`] as above, or as
    /// [`Store::version_at_time`].
    fn version_at_time_in(
        &self,
        ehr: &HierObjectId,
        versioned_object_uid: &HierObjectId,
        rm_type: &str,
        at: &DvDateTime,
    ) -> Result<VersionRow> {
        require_owned(
            self,
            ehr,
            versioned_object_uid,
            rm_type,
            "versioned_object",
            &versioned_object_uid.to_string(),
        )?;
        self.version_at_time(versioned_object_uid, at)
    }

    /// Every version of a container, **oldest first**.
    ///
    /// Oldest-first because that is the order `REVISION_HISTORY` requires
    /// (`V8.7a`) — openEHR contradicts itself about this in prose, and the
    /// `most_recent_version` postcondition settles it.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Engine`] on an engine failure.
    fn all_versions(&self, versioned_object_uid: &HierObjectId) -> Result<Vec<VersionRow>>;

    /// A checkpoint over a container's chain, for an external witness.
    ///
    /// The chain of `M3.16` links each version to its predecessor, so altering
    /// or removing a version in the *middle* invalidates everything after it.
    /// It cannot detect **truncation**: delete the newest version and what
    /// remains is a shorter chain that verifies perfectly.
    ///
    /// That is the gap this closes, and only if the checkpoint is published
    /// somewhere the database administrator does not control (`M3.16c`). A
    /// checkpoint stored beside the data it attests to is worth nothing — an
    /// attacker who can truncate the history can rewrite the checkpoint too.
    ///
    /// Carries a count, a head digest, and the last version's identifier, and
    /// **no clinical content**, so it is safe to ship to a log or a witness that
    /// must never hold patient data.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Engine`] on an engine failure.
    fn chain_checkpoint(&self, versioned_object_uid: &HierObjectId) -> Result<String>;

    /// Compositions in a record whose archetype matches.
    ///
    /// The one query the index exists for: `AQL`'s
    /// `CONTAINS COMPOSITION c[`openEHR-EHR-COMPOSITION.encounter.v1`]`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::StoreError::Engine`] on an engine failure.
    fn find_compositions_by_archetype(
        &self,
        ehr_id: &HierObjectId,
        archetype_id: &str,
    ) -> Result<Vec<CompositionIndexRow>>;
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{check_commit_rules, version_at_time_candidates_sql, version_uid_at_time};
    use crate::StoreError;
    use openehr::base::ObjectVersionId;
    use openehr::rm::common::CommitError;

    fn uid(v: u32) -> ObjectVersionId {
        format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{v}")
            .parse()
            .expect("literal")
    }

    /// `09Z` may be as late as 09:59:59, so it is over at 10:00 (`lib:A-166`).
    #[test]
    fn an_hour_settles_any_partial_time() {
        assert_eq!(super::settled_by(36_000), 32_400);
        assert_eq!(super::settled_by(i64::MIN), i64::MIN);
    }

    #[test]
    fn each_unkept_ehr_reference_is_refused_on_its_own() {
        // `db:H5.24`: the builders set `folders` and `directory` together, so
        // only a decoded `EHR` shows that either alone is refused.
        let base = serde_json::to_value(crate::conformance::sample_ehr()).expect("serializes");
        let reference = serde_json::to_value(crate::conformance::sample_ehr().ehr_status())
            .expect("serializes");
        for (field, value) in [
            ("compositions", serde_json::json!([reference.clone()])),
            ("contributions", serde_json::json!([reference.clone()])),
            ("folders", serde_json::json!([reference.clone()])),
            ("directory", reference.clone()),
        ] {
            let mut json = base.clone();
            json[field] = value;
            let ehr = serde_json::from_value(json).expect("decodes");
            assert!(
                matches!(
                    crate::require_storable_ehr("test", &ehr),
                    Err(StoreError::Unsupported { .. })
                ),
                "{field} alone was not refused"
            );
        }
    }

    #[test]
    fn historical_candidates_bind_the_container_and_cutoff_for_both_index_lookups() {
        let pg = version_at_time_candidates_sql(crate::Placeholder::Dollar);
        assert!(pg.contains("versioned_object_uid = $1 AND audit_time_committed_utc <= $2 "));
        assert!(pg.contains("(audit_time_committed_utc > $3 OR "));
        assert!(pg.contains("versioned_object_uid = $4 AND audit_time_committed_utc <= $5"));
        let sqlite = version_at_time_candidates_sql(crate::Placeholder::Question);
        assert_eq!(sqlite.matches('?').count(), 5);
    }

    #[test]
    fn historical_selection_is_independent_of_row_order() {
        let cutoff = openehr::rm::data_types::DvDateTime::new("2026-08-01T00:00:00.5Z").unwrap();
        let candidates = [
            (1, "00:00:00.5000Z"),
            (2, "00:00:00.50000001Z"),
            (3, "00:00:00.5Z"),
            (4, "00:00:00.4Z"),
        ];
        for indices in [[0, 1, 2, 3], [3, 2, 1, 0]] {
            let rows = indices.map(|i| {
                let (n, time) = candidates[i];
                Ok((
                    uid(n).to_string(),
                    format!("2026-08-01T{time}"),
                    i64::from(n),
                ))
            });
            assert_eq!(version_uid_at_time(&cutoff, rows).unwrap(), Some(uid(3)));
        }
    }

    #[test]
    fn malformed_historical_metadata_is_refused_without_echoing_it() {
        let cutoff = openehr::rm::data_types::DvDateTime::new("2026-08-01T00:00:00Z").unwrap();
        for (id, time) in [
            (uid(1).to_string(), "private-marker"),
            ("private-marker".into(), "2026-08-01T00:00:00Z"),
        ] {
            let error = version_uid_at_time(&cutoff, [Ok((id, time.into(), 1))]).unwrap_err();
            assert!(matches!(error, StoreError::Parse(_)));
            assert!(!error.to_string().contains("private-marker"));
        }
    }

    #[test]
    fn historical_candidate_engine_errors_are_propagated() {
        let cutoff = openehr::rm::data_types::DvDateTime::new("2026-08-01T00:00:00Z").unwrap();
        let error = version_uid_at_time(
            &cutoff,
            [Err(StoreError::Engine {
                engine: "fixture",
                message: "candidate read failed".to_owned(),
            })],
        )
        .unwrap_err();
        assert!(matches!(
            error,
            StoreError::Engine {
                engine: "fixture",
                ..
            }
        ));
    }

    /// `check_commit_rules` is a pure function with no test of its own in
    /// this crate — every crate that calls it (`openehr-sqlite`, today) is
    /// what actually exercises it, which means a mutation here would go
    /// unnoticed by `cargo mutants` run against this crate alone. Every
    /// branch, directly.
    #[test]
    fn the_first_version_of_a_new_container_is_admitted() {
        assert!(check_commit_rules(None, false, &uid(1), None).is_ok());
    }

    #[test]
    fn a_first_version_naming_a_predecessor_is_refused() {
        assert!(matches!(
            check_commit_rules(None, false, &uid(2), Some(&uid(1))),
            Err(StoreError::Commit(CommitError::PrecedingVersionMismatch))
        ));
    }

    #[test]
    fn a_successor_naming_no_predecessor_is_refused() {
        let head = (uid(1).to_string(), 1);
        assert!(matches!(
            check_commit_rules(Some(&head), false, &uid(2), None),
            Err(StoreError::Commit(CommitError::PrecedingVersionMismatch))
        ));
    }

    #[test]
    fn a_successor_naming_the_current_head_is_admitted() {
        let head = (uid(1).to_string(), 1);
        assert!(check_commit_rules(Some(&head), false, &uid(3), Some(&uid(1))).is_ok());
    }

    #[test]
    fn a_successor_naming_a_stale_predecessor_is_refused() {
        let head = (uid(2).to_string(), 2);
        assert!(matches!(
            check_commit_rules(Some(&head), false, &uid(3), Some(&uid(1))),
            Err(StoreError::Commit(CommitError::NotLatest))
        ));
    }

    #[test]
    fn a_successor_that_would_not_become_the_head_is_refused() {
        // `db:D-38`: it names the head, and sorts behind or beside it.
        let head = (uid(3).to_string(), 3);
        for behind in [uid(2), uid(3)] {
            assert!(matches!(
                check_commit_rules(Some(&head), false, &behind, Some(&uid(3))),
                Err(StoreError::Commit(CommitError::NotAfterLatest))
            ));
        }
    }

    #[test]
    fn a_branch_follows_the_trunk_version_it_leaves_and_precedes_the_next() {
        let branch: ObjectVersionId = uid(3)
            .to_string()
            .replace("::3", "::3.1.1")
            .parse()
            .expect("a branch uid");
        let head = (uid(3).to_string(), 3);
        assert!(check_commit_rules(Some(&head), false, &branch, Some(&uid(3))).is_ok());
        let head = (branch.to_string(), 3);
        assert!(check_commit_rules(Some(&head), false, &uid(4), Some(&branch)).is_ok());
        assert!(matches!(
            check_commit_rules(Some(&head), false, &uid(3), Some(&branch)),
            Err(StoreError::Commit(CommitError::NotAfterLatest))
        ));
    }

    /// Checked before either match arm, and independently of both: a
    /// duplicate is refused even when it would otherwise look like the
    /// first version of a new container.
    #[test]
    fn a_duplicate_uid_is_refused_even_as_a_first_version() {
        assert!(matches!(
            check_commit_rules(None, true, &uid(1), None),
            Err(StoreError::Commit(CommitError::DuplicateVersion))
        ));
    }
}
