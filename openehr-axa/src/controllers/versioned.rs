//! Versioned objects and their versions, as the Reference Model's own classes
//! (`db:S1.29`).
//!
//! A `VERSION` is rebuilt from the columns a store holds. Its content is the text
//! stored, and everything else is put through the library's constructors, so a row
//! that no longer makes a `VERSION` is `500` and not a document that says less.

use axa::{AppContext, routes::Routes};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
use openehr::rm::common::{OriginalVersion, Version, VersionedObject};
use openehr::rm::data_types::DvDateTime;
use openehr_store::{Store as _, record::VersionRow};
use serde::de::DeserializeOwned;

use crate::auth::Principal;
use crate::authz::{Action, authorize};
use crate::controllers::composition::{lock, parse_id, resource_headers};
use crate::controllers::ehr_status::{
    AtTime, commit_audit, history_of, status_container, unreadable,
};
use crate::controllers::{Refusal, internal_error, recorded, store, store_error};

type Reply = Result<(StatusCode, HeaderMap, Json<serde_json::Value>), Refusal>;

const COMPOSITION: &str = "COMPOSITION";
const EHR_STATUS: &str = "EHR_STATUS";

/// One stored version as an `ORIGINAL_VERSION`.
fn original(row: &VersionRow) -> Result<Version<serde_json::Value>, (StatusCode, String)> {
    let data = row
        .data_json
        .as_deref()
        .map(|json| read(row, json, "content"))
        .transpose()?;
    let preceding = row
        .preceding_version_uid
        .as_deref()
        .map(str::parse)
        .transpose()
        .map_err(|_| unreadable(row, "preceding version id"))?;
    let contribution = row
        .contribution_uid
        .parse::<HierObjectId>()
        .ok()
        .and_then(|id| ObjectRef::new("local", "CONTRIBUTION", ObjectId::HierObjectId(id)).ok())
        .ok_or_else(|| unreadable(row, "contribution id"))?;
    let mut version = OriginalVersion::new(
        row.uid.parse().map_err(|_| unreadable(row, "version id"))?,
        preceding,
        &row.lifecycle_state_code,
        data,
        commit_audit(row)?,
        contribution,
    )
    .map_err(|_| unreadable(row, "version"))?;
    if let Some(signature) = &row.signature {
        version = version.with_signature(signature.clone());
    }
    if let Some(json) = &row.attestations_json {
        for attestation in read::<Vec<_>>(row, json, "attestations")? {
            version = version.with_attestation(attestation);
        }
    }
    if let Some(json) = &row.other_input_version_uids_json {
        for uid in read::<Vec<ObjectVersionId>>(row, json, "merged version ids")? {
            version = version.with_other_input_version_uid(uid);
        }
    }
    Ok(version.into())
}

/// Decodes one stored column.
fn read<T: DeserializeOwned>(
    row: &VersionRow,
    json: &str,
    what: &str,
) -> Result<T, (StatusCode, String)> {
    serde_json::from_str(json).map_err(|_| unreadable(row, what))
}

/// The `EHR`, and the container a request is about: the one its path names, or
/// the one the record names for its status.
fn container(
    ctx: &AppContext,
    ehr_id: &str,
    uid: Option<&str>,
) -> Result<(HierObjectId, HierObjectId), (StatusCode, String)> {
    let ehr = parse_id(ehr_id)?;
    let container = if let Some(uid) = uid {
        parse_id(uid)?
    } else {
        let handle = store(ctx)?;
        let record = lock(&handle)?.get_ehr(&ehr).map_err(store_error)?;
        status_container(&record, ehr_id)?
    };
    Ok((ehr, container))
}

/// Every version of a container the `EHR` owns, oldest first.
fn history(
    ctx: &AppContext,
    ehr: &HierObjectId,
    container: &HierObjectId,
    rm_type: &str,
) -> Result<Vec<VersionRow>, (StatusCode, String)> {
    let handle = store(ctx)?;
    let rows = lock(&handle)?
        .all_versions_in(ehr, container, rm_type)
        .map_err(store_error)?;
    Ok(rows)
}

fn body(value: &impl serde::Serialize) -> Result<serde_json::Value, (StatusCode, String)> {
    serde_json::to_value(value).map_err(internal_error)
}

/// A `VERSIONED_COMPOSITION` or `VERSIONED_EHR_STATUS`, without its versions.
fn versioned_object(ctx: &AppContext, ehr_id: &str, uid: Option<&str>, rm_type: &str) -> Reply {
    let (ehr, container) = container(ctx, ehr_id, uid)?;
    let rows = history(ctx, &ehr, &container, rm_type)?;
    // A store refuses a container with no version before this is reached.
    let first = rows.first().ok_or((StatusCode::NOT_FOUND, String::new()))?;
    let created = commit_audit(first)?.time_committed().clone();
    let owner =
        ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr)).map_err(internal_error)?;
    let mut object = body(&VersionedObject::<serde_json::Value>::new(
        container, owner, created,
    ))?;
    object["_type"] = format!("VERSIONED_{rm_type}").into();
    Ok((StatusCode::OK, HeaderMap::new(), Json(object)))
}

/// The `VERSION` named by `version_uid`, or else the one current at `at`.
#[derive(Clone, Copy)]
enum Which<'a> {
    Named(&'a str),
    At(Option<&'a str>),
}

fn version_of(
    ctx: &AppContext,
    ehr_id: &str,
    uid: Option<&str>,
    rm_type: &str,
    which: Which<'_>,
) -> Reply {
    let (ehr, container) = container(ctx, ehr_id, uid)?;
    let handle = store(ctx)?;
    let bad = |what: &str| (StatusCode::BAD_REQUEST, format!("malformed {what}"));
    let row = {
        let guard = lock(&handle)?;
        match which {
            Which::Named(text) => {
                let id: ObjectVersionId = text.parse().map_err(|_| bad("version uid"))?;
                // The path names a container, and the version must be one of its.
                if id.object_id().to_string() != container.to_string() {
                    return Err(Refusal(
                        StatusCode::NOT_FOUND,
                        format!("{container} has no version {id}"),
                    ));
                }
                guard.get_version_in(&ehr, &id, rm_type)
            }
            Which::At(Some(text)) => {
                let time = DvDateTime::new(text).map_err(|_| bad("version_at_time"))?;
                guard.version_at_time_in(&ehr, &container, rm_type, &time)
            }
            Which::At(None) => guard.latest_version_in(&ehr, &container, rm_type),
        }
        .map_err(store_error)?
    };
    let resource = if rm_type == EHR_STATUS {
        "ehr_status"
    } else {
        "composition"
    };
    let location = format!("/openehr/v1/ehr/{ehr_id}/{resource}/{}", row.uid);
    Ok((
        StatusCode::OK,
        resource_headers(&row.uid, &location),
        Json(body(&original(&row)?)?),
    ))
}

async fn composition(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, uid)): Path<(String, String)>,
) -> Reply {
    // `db:PR12.18`: the token's grants, before the store is asked anything.
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| versioned_object(&ctx, &ehr_id, Some(&uid), COMPOSITION));
    recorded(
        &ctx,
        &principal,
        "versioned_composition",
        &ehr_id,
        &uid,
        reply,
    )
}

async fn composition_history(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, uid)): Path<(String, String)>,
) -> Reply {
    let reply = (|| -> Reply {
        authorize(&principal, &ehr_id, Action::Read)?;
        let (ehr, container) = container(&ctx, &ehr_id, Some(&uid))?;
        let rows = history(&ctx, &ehr, &container, COMPOSITION)?;
        let history = history_of(&rows, &format!("EHR {ehr_id} has no version of {uid}"))?;
        Ok((StatusCode::OK, HeaderMap::new(), Json(body(&history)?)))
    })();
    let action = "versioned_composition_history";
    recorded(&ctx, &principal, action, &ehr_id, &uid, reply)
}

async fn composition_at_time(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, uid)): Path<(String, String)>,
    Query(at): Query<AtTime>,
) -> Reply {
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| {
            let which = Which::At(at.version_at_time.as_deref());
            version_of(&ctx, &ehr_id, Some(&uid), COMPOSITION, which)
        });
    let action = "versioned_composition_version_at_time";
    recorded(&ctx, &principal, action, &ehr_id, &uid, reply)
}

async fn composition_by_id(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, uid, version_uid)): Path<(String, String, String)>,
) -> Reply {
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| {
            let which = Which::Named(&version_uid);
            version_of(&ctx, &ehr_id, Some(&uid), COMPOSITION, which)
        });
    let action = "versioned_composition_version";
    recorded(&ctx, &principal, action, &ehr_id, &version_uid, reply)
}

async fn ehr_status(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path(ehr_id): Path<String>,
) -> Reply {
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| versioned_object(&ctx, &ehr_id, None, EHR_STATUS));
    let action = "versioned_ehr_status";
    recorded(&ctx, &principal, action, &ehr_id, "ehr_status", reply)
}

async fn ehr_status_at_time(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path(ehr_id): Path<String>,
    Query(at): Query<AtTime>,
) -> Reply {
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| {
            let which = Which::At(at.version_at_time.as_deref());
            version_of(&ctx, &ehr_id, None, EHR_STATUS, which)
        });
    let action = "versioned_ehr_status_version_at_time";
    recorded(&ctx, &principal, action, &ehr_id, "ehr_status", reply)
}

async fn ehr_status_by_id(
    State(ctx): State<AppContext>,
    principal: Principal,
    Path((ehr_id, version_uid)): Path<(String, String)>,
) -> Reply {
    let reply = authorize(&principal, &ehr_id, Action::Read)
        .map_err(Refusal::from)
        .and_then(|()| {
            let which = Which::Named(&version_uid);
            version_of(&ctx, &ehr_id, None, EHR_STATUS, which)
        });
    let action = "versioned_ehr_status_version";
    recorded(&ctx, &principal, action, &ehr_id, &version_uid, reply)
}

/// The `versioned_composition` routes (`db:S1.29`).
#[must_use]
pub fn composition_routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/ehr/{ehr_id}/versioned_composition")
        .add("/{uid}", get(composition))
        .add("/{uid}/revision_history", get(composition_history))
        .add("/{uid}/version", get(composition_at_time))
        .add("/{uid}/version/{version_uid}", get(composition_by_id))
}

/// The `versioned_ehr_status` routes (`db:S1.29`) beside
/// [`crate::controllers::ehr_status::versioned_routes`].
#[must_use]
pub fn ehr_status_routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/ehr/{ehr_id}/versioned_ehr_status")
        .add("/", get(ehr_status))
        .add("/version", get(ehr_status_at_time))
        .add("/version/{version_uid}", get(ehr_status_by_id))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::original;
    use axum::http::StatusCode;
    use openehr::base::ObjectVersionId;
    use openehr::rm::common::{Attestation, AuditDetails, OriginalVersion, Version};
    use openehr::rm::data_types::{DvDateTime, Text};
    use openehr_store::{conformance, record::VersionRow};

    type Spoil = fn(&mut VersionRow);

    /// A merge with an attestation and a signature: every optional attribute.
    fn whole() -> Version<serde_json::Value> {
        let sample = conformance::sample_version(2, Some(1), 0);
        let merged: ObjectVersionId = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427::other.example::1"
            .parse()
            .expect("uid");
        let committer = sample.commit_audit().committer().clone();
        let time = DvDateTime::new("2026-08-01T10:00:00Z").expect("time");
        let audit = AuditDetails::new("ehr1.example.org", time, "666", committer).expect("audit");
        let proof = Attestation::new(audit, Text::plain("witnessed").expect("text"), false);
        OriginalVersion::new(
            sample.uid().clone(),
            sample.preceding_version_uid().cloned(),
            sample.lifecycle_state_code(),
            sample
                .data()
                .map(|data| serde_json::to_value(data).expect("json")),
            sample.commit_audit().clone(),
            sample.contribution().clone(),
        )
        .expect("version")
        .with_signature("signed")
        .with_attestation(proof)
        .with_other_input_version_uid(merged)
        .into()
    }

    fn row(version: &Version<serde_json::Value>) -> VersionRow {
        VersionRow::project(version, conformance::CONTRIBUTION, None, None).expect("row")
    }

    #[test]
    fn every_stored_attribute_comes_back() {
        let version = conformance::in_contribution(&whole(), conformance::CONTRIBUTION);
        assert_eq!(original(&row(&version)).expect("rebuilt"), version);
    }

    #[test]
    fn a_column_that_does_not_decode_is_500_and_named() {
        let version = conformance::in_contribution(&whole(), conformance::CONTRIBUTION);
        let broken: [(Spoil, &str); 8] = [
            (|r| r.data_json = Some("{".into()), "content"),
            (|r| r.data_json = None, "version"),
            (
                |r| r.preceding_version_uid = Some("x".into()),
                "preceding version id",
            ),
            (
                |r| r.contribution_uid = "not an id".into(),
                "contribution id",
            ),
            (|r| r.uid = "x".into(), "version id"),
            (|r| r.attestations_json = Some("[1]".into()), "attestations"),
            (
                |r| r.other_input_version_uids_json = Some("[1]".into()),
                "merged version ids",
            ),
            (
                |r| r.audit_time_committed.text = "noon".into(),
                "commit time",
            ),
        ];
        for (spoil, what) in broken {
            let mut row = row(&version);
            spoil(&mut row);
            let (status, message) = original(&row).expect_err(what);
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{what}");
            assert!(
                message.starts_with(&format!("the stored {what} of")),
                "{message}"
            );
        }
    }
}
