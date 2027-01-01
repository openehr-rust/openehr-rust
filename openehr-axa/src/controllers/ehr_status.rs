//! `EHR_STATUS` endpoints: read, amend and revision history.
//!
//! `POST /openehr/v1/ehr` and `PUT /openehr/v1/ehr/{ehr_id}`
//! ([`crate::controllers::ehr`]) atomically create each record together with
//! its initial `EHR_STATUS` (`db:S1.22`, `db:H5.23`, `db:D-33`). This module
//! serves `GET` (latest or `?version_at_time=…`), versioned `GET` by
//! `version_uid`, and `versioned_ehr_status/revision_history` (`db:S1.24`).
//! `PUT /ehr_status` commits an amendment (`db:S1.25`). One committed directly
//! through [`openehr_store::Store::commit_ehr_status`] is served by the read
//! endpoints in the same way.

use axa::{AppContext, routes::Routes};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
use openehr::rm::common::{
    AuditDetails, Contribution, OriginalVersion, RevisionHistory, RevisionHistoryItem, Version,
};
use openehr::rm::data_types::DvDateTime;
use openehr::rm::data_types::Text;
use openehr::rm::ehr::{Ehr, EhrStatus};
use openehr::terminology::{audit_change_type, version_lifecycle_state};
use openehr_store::Store as _;
use openehr_store::record::VersionRow;
use serde::Deserialize;

use crate::auth::Principal;
use crate::authz::{Action, authorize};
use crate::body::unread;
use crate::controllers::composition::{if_match, lock, parse_id, resource, resource_headers};
use crate::controllers::ehr::{caller_party, mint, system_id};
use crate::controllers::{
    NoItemTags, Refusal, internal_error, recorded, store, store_error, stored_committer,
};

type Reply<T> = Result<(StatusCode, HeaderMap, Json<T>), Refusal>;

/// `?version_at_time=<ISO 8601>`, the one query parameter ITS-REST defines
/// for this resource.
#[derive(Debug, Deserialize)]
pub struct AtTime {
    pub(crate) version_at_time: Option<String>,
}

/// Resolves the `HIER_OBJECT_ID` container an `EHR` names for its `EHR_STATUS`.
pub(crate) fn status_container(
    ehr: &Ehr,
    ehr_id: &str,
) -> Result<HierObjectId, (StatusCode, String)> {
    openehr_store::ehr_status_container(ehr).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            format!("EHR {ehr_id} names no EHR_STATUS container"),
        )
    })
}

/// `GET /openehr/v1/ehr/{ehr_id}/ehr_status`
///
/// `?version_at_time=…` reads the version current at that instant
/// (`db:H5.13` skips any commit whose time is not an established instant);
/// without it, the latest.
///
/// `404` when the `EHR` itself does not exist, and `404` again — never a
/// synthesised default — when a record created directly in the store has had
/// no `EHR_STATUS` committed for it: answering with a fabricated
/// `is_modifiable: true` object here would assert a committed fact that does
/// not exist.
async fn read(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path(ehr_id): Path<String>,
    Query(at): Query<AtTime>,
) -> Reply<serde_json::Value> {
    let handle = store(&ctx)?;
    // Every refusal below is recorded, a missing parent `EHR` included: it used
    // to return before the record was written (`db:D-29`). The store lock stays
    // inside the closure so unauthorised requests never contend on it and it is
    // released before `recorded` flushes to disk.
    let reply = (|| -> Reply<serde_json::Value> {
        // `db:PR12.18`: the token's grants, before the store is asked anything.
        authorize(&principal, &ehr_id, Action::Read)?;
        let id = parse_id(&ehr_id)?;
        let guard = lock(&handle)?;
        let ehr = guard.get_ehr(&id).map_err(store_error)?;
        // The container the record *names* (`openehr_store::ehr_status_container`);
        // whether it owns it is the scoped read's question below (`db:H5.20`).
        let container = status_container(&ehr, &ehr_id)?;
        let row = if let Some(text) = &at.version_at_time {
            let time = DvDateTime::new(text).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "malformed version_at_time".to_owned(),
                )
            })?;
            guard.version_at_time_in(&id, &container, "EHR_STATUS", &time)
        } else {
            // Scoped, never `latest_version`: the reference was submitted with
            // the EHR, so an unscoped read served another chart's status to
            // anyone whose record named its container (`db:D-23`).
            guard.latest_version_in(&id, &container, "EHR_STATUS")
        }
        .map_err(store_error)?;
        // The EHR_STATUS itself, the version in headers (`db:S1.23`).
        let location = format!("/openehr/v1/ehr/{ehr_id}/ehr_status/{}", row.uid);
        Ok((
            StatusCode::OK,
            resource_headers(&row.uid, &location),
            Json(resource(&row)?),
        ))
    })();
    // The target is the status the path asks for. The container id is not
    // used: a refused read must not record a container the caller could not
    // see.
    recorded(
        &ctx,
        &principal,
        "read_ehr_status",
        &ehr_id,
        "ehr_status",
        reply,
    )
}

/// `PUT /openehr/v1/ehr/{ehr_id}/ehr_status` (`db:S1.25`).
///
/// The body is an `EHR_STATUS`; the server mints the version and the
/// contribution and names the verified caller. `If-Match` names the version
/// being replaced, for the reason a composition update requires it
/// (`db:H5.15`). Not gated by `is_modifiable`: this is how a deactivated
/// record is reactivated (`db:H5.17`).
async fn update(
    State(ctx): State<AppContext>,
    principal: Principal,
    _: NoItemTags,
    Path(ehr_id): Path<String>,
    request_headers: HeaderMap,
    body: Bytes,
) -> Reply<serde_json::Value> {
    authorize(&principal, &ehr_id, Action::Write)?;
    let expected = if_match(&request_headers)?;
    let owner = parse_id(&ehr_id)?;
    let status: EhrStatus = serde_json::from_slice(&body).map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            format!("the body is not an EHR_STATUS: {}", unread(error)),
        )
    })?;

    let handle = store(&ctx)?;
    let mut guard = lock(&handle)?;
    let ehr = guard.get_ehr(&owner).map_err(store_error)?;
    let container = status_container(&ehr, &ehr_id)?;
    // Scoped, as the read is (`db:H5.20`): the precondition is compared with a
    // status this record owns, so a `412` cannot name another chart's version.
    let current = guard
        .latest_version_in(&owner, &container, "EHR_STATUS")
        .map_err(store_error)?;
    if current.uid != expected {
        return Err(Refusal::from((
            StatusCode::PRECONDITION_FAILED,
            format!(
                "If-Match named {expected}, and the current version is {}",
                current.uid
            ),
        )));
    }

    let system = system_id(&ctx);
    let now = DvDateTime::new(&crate::access::now_rfc3339()).map_err(internal_error)?;
    let audit_of = |change_type| -> Result<AuditDetails, (StatusCode, String)> {
        AuditDetails::new(&system, now.clone(), change_type, caller_party(&principal)?)
            .map_err(internal_error)
    };
    let audit = audit_of(audit_change_type::MODIFICATION)?;
    let next = current.trunk_version.saturating_add(1);
    let version_uid: ObjectVersionId = format!("{container}::{system}::{next}")
        .parse()
        .map_err(internal_error)?;
    let contribution_uid = mint()?;
    let version: Version<EhrStatus> = OriginalVersion::new(
        version_uid.clone(),
        Some(current.uid.parse().map_err(internal_error)?),
        version_lifecycle_state::COMPLETE,
        Some(status),
        audit,
        ObjectRef::new(
            "local",
            "CONTRIBUTION",
            ObjectId::HierObjectId(contribution_uid.clone()),
        )
        .map_err(internal_error)?,
    )
    .map_err(internal_error)?
    .into();
    // A contribution's own change type is restricted to three codes
    // (`Audit_change_type_valid`), and `modification` is not one of them.
    let contribution = Contribution::from_version_ids(
        contribution_uid,
        vec![version_uid.clone()],
        audit_of(audit_change_type::AMENDMENT)?,
    )
    .map_err(internal_error)?;

    // One change (`db:H5.25`). The store validates the version before writing,
    // so an invalid status is `422` and leaves no contribution behind.
    guard
        .commit_ehr_status_with_contribution(&owner, &contribution, &version)
        .map_err(store_error)?;
    let row = guard.get_version(&version_uid).map_err(store_error)?;
    let location = format!("/openehr/v1/ehr/{ehr_id}/ehr_status/{}", row.uid);
    Ok((
        StatusCode::OK,
        resource_headers(&row.uid, &location),
        Json(resource(&row)?),
    ))
}

/// `GET /openehr/v1/ehr/{ehr_id}/ehr_status/{version_uid}` — vread.
///
/// Path shape matches ITS-REST exactly: `ehr_status/{version_uid}`, not
/// `ehr_status/version/{version_uid}` the way composition's own vread is
/// `composition/{uid}/version/{version_uid}` — the two resources' own
/// specifications disagree on this, and this crate follows each one rather
/// than forcing a shared shape neither actually has.
async fn vread(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, version_uid)): Path<(String, String)>,
) -> Reply<serde_json::Value> {
    let handle = store(&ctx)?;
    let reply = (|| -> Reply<serde_json::Value> {
        // `db:PR12.18`: the token's grants, before the store is asked anything.
        authorize(&principal, &ehr_id, Action::Read)?;
        let id: ObjectVersionId = version_uid
            .parse()
            .map_err(|_| (StatusCode::BAD_REQUEST, "malformed version uid".to_owned()))?;
        let owner = parse_id(&ehr_id)?;
        // Scoped to this EHR and to `EHR_STATUS` (`db:H5.18`, `db:D-19`): it used
        // to return *any* version, composition included, under any EHR id.
        let row = lock(&handle)?
            .get_version_in(&owner, &id, "EHR_STATUS")
            .map_err(store_error)?;
        // The EHR_STATUS itself, the version in headers (`db:S1.23`).
        let location = format!("/openehr/v1/ehr/{ehr_id}/ehr_status/{}", row.uid);
        Ok((
            StatusCode::OK,
            resource_headers(&row.uid, &location),
            Json(resource(&row)?),
        ))
    })();
    recorded(
        &ctx,
        &principal,
        "vread_ehr_status",
        &ehr_id,
        &version_uid,
        reply,
    )
}

/// `GET /openehr/v1/ehr/{ehr_id}/versioned_ehr_status/revision_history`
/// (`db:S1.24`): every status version, oldest first, each with its commit
/// `AUDIT_DETAILS`, the committer included (`db:PR12.25`).
async fn revision_history(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path(ehr_id): Path<String>,
) -> Reply<serde_json::Value> {
    let handle = store(&ctx)?;
    let reply = (|| -> Reply<serde_json::Value> {
        // `db:PR12.18`: the token's grants, before the store is asked anything.
        authorize(&principal, &ehr_id, Action::Read)?;
        let id = parse_id(&ehr_id)?;
        let rows = {
            let guard = lock(&handle)?;
            let ehr = guard.get_ehr(&id).map_err(store_error)?;
            let container = status_container(&ehr, &ehr_id)?;
            // Scoped as every status read is (`db:H5.20`).
            guard
                .all_versions_in(&id, &container, "EHR_STATUS")
                .map_err(store_error)?
        };
        let history = history_of(&rows, &format!("EHR {ehr_id} has no EHR_STATUS version"))?;
        let body = serde_json::to_value(history).map_err(internal_error)?;
        Ok((StatusCode::OK, HeaderMap::new(), Json(body)))
    })();
    recorded(
        &ctx,
        &principal,
        "ehr_status_history",
        &ehr_id,
        "ehr_status",
        reply,
    )
}

/// Stored versions, oldest first, as a `REVISION_HISTORY`. None is `404`, with
/// `absent` as the reason.
pub(crate) fn history_of(
    rows: &[VersionRow],
    absent: &str,
) -> Result<RevisionHistory, (StatusCode, String)> {
    let items = rows
        .iter()
        .map(revision_item)
        .collect::<Result<Vec<_>, _>>()?;
    RevisionHistory::new(items).map_err(|_| (StatusCode::NOT_FOUND, absent.to_owned()))
}

/// One stored status version as a `REVISION_HISTORY_ITEM` (`db:S1.24`).
///
/// Every field is rebuilt from what the store holds, and one that does not
/// decode is `500`, naming the version and quoting nothing (`db:D-28`). The
/// description comes back as plain text: the store keeps a description's
/// text, not a coded description's code.
fn revision_item(row: &VersionRow) -> Result<RevisionHistoryItem, (StatusCode, String)> {
    let audit = commit_audit(row)?;
    let version = row.uid.parse().map_err(|_| unreadable(row, "version id"))?;
    // It refuses only an item with no audit.
    RevisionHistoryItem::new(version, vec![audit]).map_err(internal_error)
}

/// A stored attribute that does not decode: `500`, naming the version and quoting
/// nothing (`db:D-28`).
pub(crate) fn unreadable(row: &VersionRow, what: &str) -> (StatusCode, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("the stored {what} of version {} could not be read", row.uid),
    )
}

/// A stored version's commit `AUDIT_DETAILS`.
pub(crate) fn commit_audit(row: &VersionRow) -> Result<AuditDetails, (StatusCode, String)> {
    let (_, committer) = stored_committer(row)?;
    let time = DvDateTime::new(&row.audit_time_committed.text)
        .map_err(|_| unreadable(row, "commit time"))?;
    let mut audit = AuditDetails::new(
        &row.audit_system_id,
        time,
        &row.audit_change_type_code,
        committer,
    )
    .map_err(|_| unreadable(row, "audit"))?;
    if let Some(description) = &row.audit_description {
        audit = audit.with_description(
            Text::plain(description.clone()).map_err(|_| unreadable(row, "description"))?,
        );
    }
    Ok(audit)
}

/// The `versioned_ehr_status` routes (`db:S1.24`), under their own ITS-REST
/// prefix.
#[must_use]
pub fn versioned_routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/ehr/{ehr_id}/versioned_ehr_status")
        .add("/revision_history", get(revision_history))
}

/// The routes this controller owns.
#[must_use]
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/ehr/{ehr_id}/ehr_status")
        .add("/", get(read).put(update))
        .add("/{version_uid}", get(vread))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod revision_item_tests {
    use super::{history_of, revision_item};
    use axum::http::StatusCode;
    use openehr_sqlite::SqliteStore;
    use openehr_store::{Store as _, conformance, record::VersionRow};

    fn sample_row() -> VersionRow {
        let mut store = SqliteStore::in_memory().expect("in-memory store");
        store.install().expect("install");
        let ehr = conformance::sample_ehr();
        let contribution =
            conformance::sample_contribution_of("9E107D9D-3722-4EA4-A8DB-0F79A9B4E5D2", &[], &[1]);
        let status = conformance::sample_ehr_status_version(1, None, 5, true);
        store
            .create_ehr_with_status(
                &ehr,
                &contribution,
                &openehr_store::conformance::in_contribution(
                    &status,
                    &contribution.uid().to_string(),
                ),
            )
            .expect("create ehr");
        store
            .get_version(
                &conformance::status_version_uid(1)
                    .parse()
                    .expect("version uid"),
            )
            .expect("status row")
    }

    #[test]
    fn a_history_with_an_unreadable_version_or_none_is_refused() {
        let mut unreadable = sample_row();
        unreadable.audit_time_committed.text = "noon".into();
        for (rows, expected) in [(vec![unreadable], 500), (Vec::new(), 404)] {
            let (status, _) = history_of(&rows, "none").expect_err("no history");
            assert_eq!(status.as_u16(), expected);
        }
    }

    #[test]
    fn revision_item_rejects_empty_stored_description_and_malformed_version_uid() {
        let mut empty_desc = sample_row();
        empty_desc.audit_description = Some(String::new());
        let (status, message) = revision_item(&empty_desc).expect_err("empty description");
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(message.contains("description"), "{message}");

        let mut bad_uid = sample_row();
        bad_uid.uid = "not-a-version-uid".to_owned();
        let (status, message) = revision_item(&bad_uid).expect_err("bad uid");
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(message.contains("version id"), "{message}");
    }

    #[test]
    fn status_container_rejects_a_non_hier_object_id_reference() {
        use openehr::base::{GenericId, HierObjectId, ObjectId, ObjectRef};
        use openehr::rm::data_types::DvDateTime;
        use openehr::rm::ehr::Ehr;

        let ehr_id =
            HierObjectId::from_uid_str("AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE").expect("uid");
        let ehr = Ehr::new(
            HierObjectId::from_uid_str("ehr1.example.org").expect("sys"),
            ehr_id.clone(),
            ObjectRef::new(
                "local",
                "VERSIONED_EHR_STATUS",
                ObjectId::GenericId(GenericId::new("legacy-status", "local").expect("generic")),
            )
            .expect("ref"),
            ObjectRef::new(
                "local",
                "VERSIONED_EHR_ACCESS",
                ObjectId::HierObjectId(
                    HierObjectId::from_uid_str("BBBBBBBB-CCCC-4DDD-8EEE-FFFFFFFFFFFF")
                        .expect("uid"),
                ),
            )
            .expect("ref"),
            DvDateTime::new("2026-08-01T09:00:00Z").expect("time"),
        )
        .expect("ehr");
        let (status, message) =
            super::status_container(&ehr, &ehr_id.to_string()).expect_err("404");
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(
            message.contains("names no EHR_STATUS container"),
            "{message}"
        );
    }
}
