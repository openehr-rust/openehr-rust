//! The claims this crate makes, served over HTTP.
//!
//! # Why these exist
//!
//! Until now every statement in this crate's README was true of code that had
//! never answered a request. The `410`-versus-`404` distinction is the reason
//! the crate exists, and it was asserted in three places and demonstrated in
//! none — which is the failure mode `W0.3` names and that this repository's
//! audit register is almost entirely made of.
//!
//! # How the router is built
//!
//! Through [`AppRoutes::into_app`](axa::routes::AppRoutes::into_app), the same call [`openehr_axa::app::router`] builds on, rather
//! than a hand-assembled router. Axa normalises a route's prefix and path when
//! it collects them — `"/composition"` plus `"/"` becomes `/composition`, not
//! `/composition/` — so a test that concatenated them itself would exercise
//! paths the server never serves and pass while production `404`s.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, HeaderName, HeaderValue, Request, StatusCode, header},
};
use openehr::{
    base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId},
    rm::{
        common::{AuditDetails, OriginalVersion, PartyIdentified, Version},
        data_types::{DvDateTime, DvIdentifier},
        ehr::Composition,
    },
    terminology::{audit_change_type, version_lifecycle_state},
};
use openehr_axa::{
    access::{AccessLog, SharedAccessLog},
    app::SharedOpenehrStore,
    auth::{PasetoVerifier, SharedVerifier},
};
use openehr_sqlite::SqliteStore;
use openehr_store::{Store as _, conformance};
use pasetors::{
    claims::Claims,
    keys::{AsymmetricKeyPair, Generate as _},
    paserk::FormatAsPaserk as _,
    version4::{PublicToken, V4},
};
use std::sync::{Arc, Mutex};
use tower::ServiceExt as _;

/// A composition that is still current.
const LIVE: &str = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B";
/// A composition whose latest version deleted it.
const GONE: &str = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427";
/// A composition that was never committed at all.
const ABSENT: &str = "6BA7B810-9DAD-11D1-80B4-00C04FD430C8";
const SYSTEM: &str = "ehr1.example.org";
const CONTRIBUTION: &str = "9E107D9D-3722-4EA4-A8DB-0F79A9B4E5D2";

/// A committer carrying an identifier, which `db:PR12.19` requires of anything
/// written through this service.
fn committer(subject: &str) -> openehr::rm::common::PartyProxy {
    PartyIdentified::new(
        Some("Dr A Nurse".to_owned()),
        vec![DvIdentifier::new(subject).expect("literal")],
        None,
    )
    .expect("literal")
    .into()
}

/// Builds one version of a composition in a named container.
fn version(container: &str, n: u32, preceding: Option<u32>, deleted: bool) -> Version<Composition> {
    version_by(
        container,
        n,
        preceding,
        deleted,
        committer("clinician-4417"),
    )
}

/// The same, committed by a named party.
fn version_by(
    container: &str,
    n: u32,
    preceding: Option<u32>,
    deleted: bool,
    by: openehr::rm::common::PartyProxy,
) -> Version<Composition> {
    let id = |v: u32| -> ObjectVersionId {
        format!("{container}::{SYSTEM}::{v}")
            .parse()
            .expect("literal")
    };
    // Names the contribution the suite commits into (`db:H5.22`); a test that
    // uses another takes the version through `in_contribution`.
    let owner = ObjectRef::new(
        "local",
        "CONTRIBUTION",
        ObjectId::HierObjectId(HierObjectId::from_uid_str(CONTRIBUTION).expect("literal")),
    )
    .expect("literal");
    let audit = AuditDetails::new(
        SYSTEM,
        DvDateTime::new(&format!("2026-08-01T09:{n:02}:00Z")).expect("literal"),
        if deleted {
            audit_change_type::DELETED
        } else if preceding.is_none() {
            audit_change_type::CREATION
        } else {
            audit_change_type::AMENDMENT
        },
        by,
    )
    .expect("literal");
    OriginalVersion::new(
        id(n),
        preceding.map(id),
        if deleted {
            version_lifecycle_state::DELETED
        } else {
            version_lifecycle_state::COMPLETE
        },
        // A deleted version carries no content. That is the whole point: the
        // record of the deletion survives and the clinical data does not.
        (!deleted).then(|| conformance::sample_composition(&format!("Encounter {n}"))),
        audit,
        owner,
    )
    .expect("literal")
    .into()
}

/// A token for `clinician-4417` carrying `grants` as its `openehr_grants`
/// claim, or none at all for `Value::Null`.
fn sign_with_grants(pair: &AsymmetricKeyPair<V4>, grants: &serde_json::Value) -> String {
    let mut claims = Claims::new().expect("claims");
    claims.subject("clinician-4417").expect("subject");
    if !grants.is_null() {
        claims
            .add_additional(openehr_axa::authz::GRANTS_CLAIM, grants.clone())
            .expect("claim");
    }
    PublicToken::sign(
        &pair.secret,
        &claims.to_string().expect("claims JSON"),
        None,
        None,
    )
    .expect("signs")
}

/// Every version the tests below commit through `CONTRIBUTION`, declared up
/// front (`db:H5.22`): versions 1 to 3 of each fixture container, and the
/// status versions. A few are declared and never committed, which `H5.22`
/// allows.
fn declared() -> Vec<String> {
    [LIVE, GONE, FRESH]
        .iter()
        .flat_map(|c| (1..=3).map(move |v| format!("{c}::{SYSTEM}::{v}")))
        .chain((1..=2).map(conformance::status_version_uid))
        .collect()
}

/// A service with one live composition, one deleted one, and nothing else.
struct Served {
    ctx: axa::AppContext,
    pair: AsymmetricKeyPair<V4>,
    router: Router,
    authorization: String,
    ehr_id: String,
    paserk: String,
}

impl Served {
    /// A service with read auditing **off**, which is the default and what most
    /// of these tests are about.
    fn new() -> Self {
        Self::build(AccessLog::off(), None)
    }

    fn with_log(access_log: AccessLog) -> Self {
        Self::build(access_log, None)
    }

    /// The same fixture, with one `EHR_STATUS` version already committed
    /// directly through the [`Store`](openehr_store::Store) trait —
    /// exactly the way [`crate::controllers::ehr_status`]'s own module doc
    /// says a caller must reach it today, since `POST /ehr` mints none.
    fn with_ehr_status(is_modifiable: bool) -> Self {
        Self::build(AccessLog::off(), Some(is_modifiable))
    }

    fn build(access_log: AccessLog, ehr_status: Option<bool>) -> Self {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let mut paserk = String::new();
        pair.public.fmt(&mut paserk).expect("PASERK");

        // Every record, both actions: this fixture tests what the routes do with
        // a permitted request. What the grants permit is tested by tokens from
        // `Served::token_granting` (`db:PR12.18`).
        let token = sign_with_grants(
            &pair,
            &serde_json::json!([{"ehr": "*", "actions": ["read", "write"]}]),
        );

        let mut store = SqliteStore::in_memory().expect("store");
        store.install().expect("install");
        let ehr = conformance::sample_ehr();
        store.create_ehr(&ehr).expect("ehr");
        let ehr_id = ehr.ehr_id().clone();
        store
            .create_contribution(
                &ehr_id,
                &conformance::sample_contribution_declaring(CONTRIBUTION, &declared()),
            )
            .expect("contribution");

        store
            .commit_composition(
                &ehr_id,
                &openehr_store::conformance::in_contribution(
                    &version(LIVE, 1, None, false),
                    CONTRIBUTION,
                ),
                CONTRIBUTION,
            )
            .expect("live v1");
        store
            .commit_composition(
                &ehr_id,
                &openehr_store::conformance::in_contribution(
                    &version(GONE, 1, None, false),
                    CONTRIBUTION,
                ),
                CONTRIBUTION,
            )
            .expect("gone v1");
        // The deletion is a *commit*, not a removal. Version 1 stays readable.
        store
            .commit_composition(
                &ehr_id,
                &openehr_store::conformance::in_contribution(
                    &version(GONE, 2, Some(1), true),
                    CONTRIBUTION,
                ),
                CONTRIBUTION,
            )
            .expect("gone v2");

        if let Some(is_modifiable) = ehr_status {
            store
                .commit_ehr_status(
                    &ehr_id,
                    &openehr_store::conformance::in_contribution(
                        &conformance::sample_ehr_status_version(1, None, 30, is_modifiable),
                        CONTRIBUTION,
                    ),
                    CONTRIBUTION,
                )
                .expect("ehr_status v1");
        }

        let ctx = axa::AppContext::for_test(()).expect("test context");
        ctx.shared_store.insert::<SharedVerifier>(Arc::new(
            PasetoVerifier::new(&paserk, None, None, None).expect("verifier"),
        ));
        ctx.shared_store
            .insert::<SharedOpenehrStore>(Arc::new(Mutex::new(store)));
        ctx.shared_store
            .insert::<SharedAccessLog>(Arc::new(access_log));

        Self {
            pair,
            ctx: ctx.clone(),
            router: openehr_axa::app::routes()
                .into_app(ctx.clone())
                .expect("router"),
            authorization: format!("Bearer {token}"),
            ehr_id: ehr_id.to_string(),
            paserk,
        }
    }

    fn ehr_id(&self) -> &str {
        &self.ehr_id
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, String, Option<String>) {
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("infallible");
        let status = response.status();
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let body = to_bytes(response.into_body(), 1 << 20).await.expect("body");
        (status, String::from_utf8_lossy(&body).into_owned(), etag)
    }

    /// A request carrying the valid token.
    async fn get(&self, path: &str) -> (StatusCode, String, Option<String>) {
        self.send(
            Request::builder()
                .uri(path)
                .header(header::AUTHORIZATION, &self.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
    }

    /// A request carrying nothing.
    async fn get_anonymous(&self, path: &str) -> (StatusCode, String, Option<String>) {
        self.send(
            Request::builder()
                .uri(path)
                .body(Body::empty())
                .expect("request"),
        )
        .await
    }

    fn composition(&self, uid: &str) -> String {
        format!("/openehr/v1/ehr/{}/composition/{uid}", self.ehr_id)
    }

    fn ehr_status(&self) -> String {
        format!("/openehr/v1/ehr/{}/ehr_status", self.ehr_id)
    }
}

// --- the distinction the crate exists for ---------------------------------

#[tokio::test]
async fn a_deleted_composition_answers_410_and_one_that_never_existed_answers_404() {
    let served = Served::new();

    let (live, _, _) = served.get(&served.composition(LIVE)).await;
    assert_eq!(live, StatusCode::OK, "the live composition should be read");

    let (gone, body, _) = served.get(&served.composition(GONE)).await;
    assert_eq!(
        gone,
        StatusCode::GONE,
        "a deleted composition answered {gone}, not 410; a caller told 404 concludes \
         the record never existed and stops looking (S1.20)"
    );
    // The body has to say where the history is, or `410` is only a nicer 404.
    assert!(body.contains("_history"), "{body}");

    let (absent, _, _) = served.get(&served.composition(ABSENT)).await;
    assert_eq!(
        absent,
        StatusCode::NOT_FOUND,
        "a composition that was never committed answered {absent}, not 404"
    );
}

#[tokio::test]
async fn a_deleted_composition_still_has_its_history() {
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!("{}/_history", served.composition(GONE)))
        .await;

    assert_eq!(status, StatusCode::OK, "history was refused: {body}");
    let page: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(page["total"], 2, "{body}");
    // Oldest first, because that is the order REVISION_HISTORY requires
    // (H5.12). Reversing it is the kind of change that looks like a display
    // preference and is not.
    assert_eq!(page["items"][0]["uid"], format!("{GONE}::{SYSTEM}::1"));
    assert_eq!(page["items"][1]["is_deleted"], true);
    // The content is gone; the record that it existed is not.
    assert!(page["items"][0]["data"].is_object(), "{body}");
    assert!(page["items"][1]["data"].is_null(), "{body}");
}

#[tokio::test]
async fn a_deleted_version_read_by_identity_is_returned_rather_than_refused() {
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "{}/version/{GONE}::{SYSTEM}::2",
            served.composition(GONE)
        ))
        .await;

    // Deliberately not 410. Asking for a version *by identity* is asking what
    // that version was, and "this one recorded a deletion" is the answer. Only
    // the container read reports 410.
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).expect("json")["is_deleted"],
        true
    );
}

// --- verification ---------------------------------------------------------

#[tokio::test]
async fn every_clinical_route_refuses_an_unauthenticated_request() {
    let served = Served::new();
    let ehr = served.ehr_id();

    for path in [
        format!("/openehr/v1/ehr/{ehr}"),
        served.composition(LIVE),
        served.composition(GONE),
        format!("{}/_history", served.composition(LIVE)),
        format!("{}/version/{LIVE}::{SYSTEM}::1", served.composition(LIVE)),
        format!("/openehr/v1/ehr/{ehr}/composition?archetype_id=x"),
        served.ehr_status(),
    ] {
        let (status, _, _) = served.get_anonymous(&path).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} was served openly");
    }
}

#[tokio::test]
async fn a_401_never_reveals_whether_the_record_exists() {
    let served = Served::new();

    // The live, the deleted, and the never-committed must be indistinguishable
    // without a token. Otherwise an anonymous caller can enumerate which
    // patients a system holds, which is a disclosure on its own.
    let mut seen = Vec::new();
    for uid in [LIVE, GONE, ABSENT] {
        let (status, body, _) = served.get_anonymous(&served.composition(uid)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        seen.push(body);
    }
    assert!(
        seen.windows(2).all(|pair| pair[0] == pair[1]),
        "anonymous responses differ between an existing and a missing record: {seen:?}"
    );
}

#[tokio::test]
async fn no_header_can_stand_in_for_a_token() {
    // PASETO replaces the trusted header (PR12.21). A trusted header is
    // believed because of where it arrived from, so the check lives in the
    // network diagram — and a header that is safe behind one ingress is
    // attacker-controlled the day a second route exists, with nothing in the
    // code changing to mark it.
    let served = Served::new();
    let mut headers = HeaderMap::new();
    for name in [
        "x-principal",
        "x-forwarded-user",
        "x-on-behalf-of",
        "x-provenance",
        "remote-user",
        "x-authenticated-user",
    ] {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static("chief-medical-officer"),
        );
    }

    let mut request = Request::builder()
        .uri(served.composition(LIVE))
        .body(Body::empty())
        .expect("request");
    *request.headers_mut() = headers;

    let (status, _, _) = served.send(request).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "an identity header was accepted in place of a signed token"
    );
}

#[tokio::test]
async fn metadata_is_the_one_route_served_without_a_token() {
    let served = Served::new();
    let (status, body, _) = served.get_anonymous("/openehr/v1/metadata").await;

    assert_eq!(status, StatusCode::OK);
    let metadata: serde_json::Value = serde_json::from_str(&body).expect("json");
    // A caller must be able to learn the scheme by reading rather than by
    // collecting a 401.
    assert!(
        metadata["token_scheme"]
            .as_str()
            .expect("token_scheme")
            .contains("v4.public"),
        "{body}"
    );
    // And the absences must be named. Requiring a token is routinely read as
    // covering authorization too, so both are listed.
    let absences = serde_json::to_string(&metadata["not_implemented"]).expect("json");
    for expected in ["care-relationship policy", "read auditing", "GDPR"] {
        assert!(
            absences.contains(expected),
            "{expected} unnamed in {absences}"
        );
    }
}

// --- what the service tells a caller about a response ---------------------

#[tokio::test]
async fn a_read_carries_a_weak_etag_naming_the_version() {
    let served = Served::new();
    let (status, _, etag) = served.get(&served.composition(LIVE)).await;

    assert_eq!(status, StatusCode::OK);
    // Weak, and deliberately: this asserts the version is the same version,
    // not that the bytes are identical. Two serialisations of one version are
    // the same clinical fact.
    assert_eq!(
        etag.as_deref(),
        Some(format!("W/\"{LIVE}::{SYSTEM}::1\"").as_str())
    );
}

#[tokio::test]
async fn a_page_reports_the_total_before_paging() {
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "{}/_history?_count=1&_offset=1",
            served.composition(GONE)
        ))
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let page: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    assert_eq!(page["offset"], 1);
    // Two exist; one was returned. Without `total` a short page is
    // indistinguishable from the end of the results.
    assert_eq!(page["total"], 2, "{body}");
    assert_eq!(page["items"][0]["uid"], format!("{GONE}::{SYSTEM}::2"));
}

#[tokio::test]
async fn a_count_outside_its_bound_is_refused_not_clamped() {
    let served = Served::new();
    // RCA-IN-2, RCA-TEST-8: valid `_count` is 1 ..= 100. 0, 101 and `abc` are
    // client errors, never 1, 100 or the default 20.
    for bad in ["0", "101", "100000", "abc", "-1", ""] {
        let (status, body, _) = served
            .get(&format!(
                "{}/_history?_count={bad}",
                served.composition(GONE)
            ))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "_count={bad:?}: {body}");
    }
    // Boundaries accepted; absent takes the declared default of 20.
    for ok in ["1", "100"] {
        let (status, body, _) = served
            .get(&format!(
                "{}/_history?_count={ok}",
                served.composition(GONE)
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "_count={ok}: {body}");
    }
    let (status, body, _) = served
        .get(&format!("{}/_history", served.composition(GONE)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).expect("json")["count"],
        20
    );
}

#[tokio::test]
async fn a_malformed_identifier_is_the_callers_fault_and_not_a_missing_record() {
    let served = Served::new();

    // 400, not 404. "That is not an identifier" and "no such record" are
    // different answers, and only one of them means the request is worth
    // sending again unchanged.
    //
    // A space is used because it is genuinely outside all three UID grammars.
    // This test first asserted 400 for `not-a-uuid` and was wrong: openEHR
    // UIDs are `UUID | ISO_OID | INTERNET_ID`, and hyphens are legal in a
    // domain label, so `not-a-uuid` is a perfectly valid HIER_OBJECT_ID that
    // simply names nothing — and 404 was the correct answer. Worth recording,
    // because "identifier" and "UUID" are used interchangeably in a lot of
    // openEHR tooling and here they are not the same thing.
    let (malformed, _, _) = served.get(&served.composition("not%20a%20uid")).await;
    assert_eq!(malformed, StatusCode::BAD_REQUEST);

    let (unused_but_valid, _, _) = served.get(&served.composition("not-a-uuid")).await;
    assert_eq!(unused_but_valid, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn deletion_by_http_verb_is_refused_and_says_what_to_send_instead() {
    let served = Served::new();
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("DELETE")
                .uri(served.composition(LIVE))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await;

    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    // The refusal has to be actionable, or it is just a wall.
    assert!(body.contains("PUT"), "{body}");
    assert!(body.contains("If-Match"), "{body}");
    assert!(body.contains("AUDIT_DETAILS"), "{body}");
    assert!(body.contains("preceding_version_uid"), "{body}");

    // And the composition is still there afterwards. A 501 that had already
    // half-applied would be worse than a 200.
    let (after, _, _) = served.get(&served.composition(LIVE)).await;
    assert_eq!(after, StatusCode::OK);
}

#[tokio::test]
async fn a_composition_can_be_deleted_via_put_with_if_match_and_then_answers_410() {
    let served = Served::new();
    let delete_uid = format!("{LIVE}::{SYSTEM}::2");
    let contribution_uid = "A1B2C3D4-0000-4000-8000-000000000001";
    let audit = AuditDetails::new(
        SYSTEM,
        DvDateTime::new("2026-08-01T09:05:00Z").expect("literal"),
        audit_change_type::DELETED,
        committer("clinician-4417"),
    )
    .expect("audit");
    let contribution = openehr::rm::common::Contribution::from_version_ids(
        HierObjectId::from_uid_str(contribution_uid).expect("literal"),
        vec![delete_uid.parse().expect("version uid")],
        audit,
    )
    .expect("contribution");
    let (contrib_status, contrib_body, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri(format!("/openehr/v1/ehr/{}/contribution", served.ehr_id))
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&contribution).expect("json")))
                .expect("request"),
        )
        .await;
    assert_eq!(contrib_status, StatusCode::CREATED, "{contrib_body}");

    let response = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!(
                    "{}?contribution={contribution_uid}",
                    served.composition(LIVE)
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::IF_MATCH, format!("W/\"{LIVE}::{SYSTEM}::1\""))
                .body(Body::from(
                    serde_json::to_vec(&openehr_store::conformance::in_contribution(
                        &version(LIVE, 2, Some(1), true),
                        contribution_uid,
                    ))
                    .expect("json"),
                ))
                .expect("request"),
        )
        .await
        .expect("infallible");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let body = String::from_utf8_lossy(&bytes);
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(body.is_empty(), "{body}");
    assert_eq!(
        headers.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some(format!("W/\"{delete_uid}\"").as_str())
    );
    assert_eq!(
        headers.get(header::LOCATION).and_then(|v| v.to_str().ok()),
        Some(format!("/openehr/v1/ehr/{}/composition/{delete_uid}", served.ehr_id).as_str())
    );

    let (after_read, _, _) = served.get(&served.composition(LIVE)).await;
    assert_eq!(after_read, StatusCode::GONE);

    let (history_status, history_body, _) = served
        .get(&format!("{}/_history", served.composition(LIVE)))
        .await;
    assert_eq!(history_status, StatusCode::OK, "{history_body}");
    let page: serde_json::Value = serde_json::from_str(&history_body).expect("json");
    assert_eq!(page["total"], 2);
    assert_eq!(page["items"][1]["is_deleted"], true);
    assert!(page["items"][1]["data"].is_null());
}

// --- readiness ------------------------------------------------------------

#[tokio::test]
async fn a_service_without_its_store_reports_503_and_not_404() {
    // `before_run` failed or has not finished. The distinction matters to a
    // load balancer: 503 is "not me, not yet", and 404 is "this will never
    // work", and only one of them gets retried.
    let ctx = axa::AppContext::for_test(()).expect("test context");
    let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
    let mut paserk = String::new();
    pair.public.fmt(&mut paserk).expect("PASERK");
    ctx.shared_store.insert::<SharedVerifier>(Arc::new(
        PasetoVerifier::new(&paserk, None, None, None).expect("verifier"),
    ));

    let router = openehr_axa::app::routes()
        .into_app(ctx.clone())
        .expect("router");
    let mut claims = Claims::new().expect("claims");
    claims.subject("clinician-4417").expect("subject");
    let token = PublicToken::sign(
        &pair.secret,
        &claims.to_string().expect("claims JSON"),
        None,
        None,
    )
    .expect("signs");

    let response = router
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{}/composition/{LIVE}",
                    conformance::sample_ehr().ehr_id()
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

// --- writing, and who is allowed to say they wrote it ---------------------

/// A container nothing has been committed to yet.
const FRESH: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

impl Served {
    async fn send_json(
        &self,
        method: &str,
        path: &str,
        body: &Version<Composition>,
        extra: Option<(&str, &str)>,
    ) -> (StatusCode, String, Option<String>) {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, &self.authorization)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some((name, value)) = extra {
            builder = builder.header(name, value);
        }
        self.send(
            builder
                .body(Body::from(serde_json::to_vec(body).expect("json")))
                .expect("request"),
        )
        .await
    }

    fn compositions_path(&self) -> String {
        format!("/openehr/v1/ehr/{}/composition", self.ehr_id)
    }

    fn compositions(&self) -> String {
        format!(
            "/openehr/v1/ehr/{}/composition?contribution={CONTRIBUTION}",
            self.ehr_id
        )
    }
}

#[tokio::test]
async fn a_composition_can_be_committed_and_read_back() {
    let served = Served::new();
    let (status, body, etag) = served
        .send_json(
            "POST",
            &served.compositions(),
            &version(FRESH, 1, None, false),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        etag.as_deref(),
        Some(format!("W/\"{FRESH}::{SYSTEM}::1\"").as_str())
    );

    let (read, _, _) = served.get(&served.composition(FRESH)).await;
    assert_eq!(
        read,
        StatusCode::OK,
        "the commit must be readable immediately"
    );
}

#[tokio::test]
async fn committing_under_another_clinicians_name_is_refused() {
    let served = Served::new();
    // Everything else about this request is valid, and the caller is exactly
    // who they say they are. They are just not this person.
    let impostor = version_by(FRESH, 1, None, false, committer("clinician-9999"));

    let (status, body, _) = served
        .send_json("POST", &served.compositions(), &impostor, None)
        .await;

    // 403, not 401: authentication succeeded. What failed is the claim about
    // who did the work (PR12.19).
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("PR12.19"), "{body}");

    // And nothing was written.
    let (after, _, _) = served.get(&served.composition(FRESH)).await;
    assert_eq!(after, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unattributable_committer_is_refused_differently() {
    let served = Served::new();
    // A name and nothing else. Legitimate openEHR, and unattributable.
    let anonymous = version_by(
        FRESH,
        1,
        None,
        false,
        PartyIdentified::named("Dr A Nurse")
            .expect("literal")
            .into(),
    );

    let (status, body, _) = served
        .send_json("POST", &served.compositions(), &anonymous, None)
        .await;

    // 422, not 403. The caller has not tried to impersonate anyone; they have
    // sent valid openEHR this service cannot attribute, and the message has to
    // say what would fix it.
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("DV_IDENTIFIER"), "{body}");
}

#[tokio::test]
async fn an_update_without_if_match_is_refused() {
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!(
                "/openehr/v1/ehr/{}/composition/{LIVE}?contribution={CONTRIBUTION}",
                served.ehr_id
            ),
            &version(LIVE, 2, Some(1), false),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED, "{body}");
    assert!(body.contains("If-Match"), "{body}");
}

#[tokio::test]
async fn an_update_naming_a_stale_version_is_refused() {
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!(
                "/openehr/v1/ehr/{}/composition/{GONE}?contribution={CONTRIBUTION}",
                served.ehr_id
            ),
            &version(GONE, 3, Some(2), false),
            // The GONE container is at version 2. Naming version 1 is what a
            // second clinician sends after opening the record before the first
            // one saved.
            Some(("if-match", &format!("W/\"{GONE}::{SYSTEM}::1\""))),
        )
        .await;

    // 412, not 409: the precondition the caller stated is false. A 409 would
    // say the store refused the commit, and the caller would retry the wrong
    // thing.
    assert_eq!(status, StatusCode::PRECONDITION_FAILED, "{body}");
}

#[tokio::test]
async fn an_update_naming_the_current_version_succeeds_in_either_spelling() {
    // `W/"uid"` is what this service emits; the bare uid is what the openEHR
    // REST API specifies. Both are accepted, or a client written against
    // openEHR could not talk to this service (`db:H5.15`).
    for (n, if_match) in [
        (2u32, format!("W/\"{LIVE}::{SYSTEM}::1\"")),
        (3, format!("{LIVE}::{SYSTEM}::2")),
    ] {
        let served = Served::new();
        // Rebuild the history up to n-1 on a fresh service for the second case.
        for step in 2..n {
            let (status, body, _) = served
                .send_json(
                    "PUT",
                    &format!(
                        "/openehr/v1/ehr/{}/composition/{LIVE}?contribution={CONTRIBUTION}",
                        served.ehr_id
                    ),
                    &version(LIVE, step, Some(step - 1), false),
                    Some(("if-match", &format!("W/\"{LIVE}::{SYSTEM}::{}\"", step - 1))),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }

        let (status, body, etag) = served
            .send_json(
                "PUT",
                &format!(
                    "/openehr/v1/ehr/{}/composition/{LIVE}?contribution={CONTRIBUTION}",
                    served.ehr_id
                ),
                &version(LIVE, n, Some(n - 1), false),
                Some(("if-match", &if_match)),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{if_match}: {body}");
        assert_eq!(
            etag.as_deref(),
            Some(format!("W/\"{LIVE}::{SYSTEM}::{n}\"").as_str())
        );
    }
}

#[tokio::test]
async fn if_match_star_is_refused_because_it_names_nothing() {
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!(
                "/openehr/v1/ehr/{}/composition/{LIVE}?contribution={CONTRIBUTION}",
                served.ehr_id
            ),
            &version(LIVE, 2, Some(1), false),
            Some(("if-match", "*")),
        )
        .await;

    // `*` is satisfied by any current representation, which would let a caller
    // overwrite a version they have never seen.
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED, "{body}");
}

// --- who read what --------------------------------------------------------

fn temp_log(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_nanos();
    // Two test processes can read the clock in the same microsecond.
    let process = std::process::id();
    std::env::temp_dir().join(format!("openehr-access-{tag}-{process}-{nanos}.jsonl"))
}

fn lines(path: &std::path::Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is one JSON record"))
        .collect()
}

#[tokio::test]
async fn every_read_route_records_who_read_what() {
    let path = temp_log("all");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let ehr = served.ehr_id().to_owned();

    // If a read route is ever added without a record_read call, this list and
    // the recorded actions stop matching. That is the guard against the
    // omission being reintroduced one handler at a time.
    let expected = [
        (format!("/openehr/v1/ehr/{ehr}"), "read_ehr"),
        (served.composition(LIVE), "read"),
        (format!("{}/_history", served.composition(LIVE)), "history"),
        (
            format!("{}/version/{LIVE}::{SYSTEM}::1", served.composition(LIVE)),
            "vread",
        ),
        (
            format!(
                "/openehr/v1/ehr/{ehr}/composition?archetype_id=openEHR-EHR-COMPOSITION.encounter.v1"
            ),
            "search",
        ),
    ];
    for (route, _) in &expected {
        let (status, body, _) = served.get(route).await;
        assert_eq!(status, StatusCode::OK, "{route}: {body}");
    }

    let recorded = lines(&path);
    assert_eq!(recorded.len(), expected.len(), "{recorded:?}");
    for (record, (_, action)) in recorded.iter().zip(expected.iter()) {
        assert_eq!(record["action"], *action);
        assert_eq!(record["subject"], "clinician-4417");
        assert_eq!(record["outcome"], "ok");
        assert!(record["at"].as_str().expect("at").contains('T'), "{record}");
    }

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn an_access_record_names_the_record_and_never_quotes_it() {
    let path = temp_log("content");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let (status, body, _) = served.get(&served.composition(LIVE)).await;
    assert_eq!(status, StatusCode::OK);
    // The response carries the composition; the log must not.
    assert!(body.contains("Encounter 1"), "the body should have content");

    let text = std::fs::read_to_string(&path).expect("log");
    assert!(text.contains(LIVE), "the record read must be named: {text}");
    assert!(
        !text.contains("Encounter"),
        "an access log must not be a second copy of the data (M3.38): {text}"
    );
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_failed_lookup_is_recorded_too() {
    let path = temp_log("probe");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));

    let (absent, _, _) = served.get(&served.composition(ABSENT)).await;
    assert_eq!(absent, StatusCode::NOT_FOUND);
    let (gone, _, _) = served.get(&served.composition(GONE)).await;
    assert_eq!(gone, StatusCode::GONE);

    let recorded = lines(&path);
    // Someone probing for records they cannot see is exactly what an
    // investigation looks for, and a log of successes only would omit it.
    assert_eq!(recorded[0]["outcome"], "not_found");
    // `gone` rather than `ok`: who looked at a withdrawn record is a sharper
    // question than who looked at a live one.
    assert_eq!(recorded[1]["outcome"], "gone");

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_read_that_cannot_be_recorded_is_not_served() {
    // The guarantee, stated as a test: no clinical content leaves this service
    // for an access that was not recorded (PR12.6). Simulated by an app whose
    // access log was never installed, which is what a failed `before_run`
    // leaves behind.
    let served = Served::new();
    let ctx = axa::AppContext::for_test(()).expect("test context");
    ctx.shared_store.insert::<SharedVerifier>(Arc::new(
        PasetoVerifier::new(&served.paserk, None, None, None).expect("verifier"),
    ));
    ctx.shared_store
        .insert::<SharedOpenehrStore>(Arc::new(Mutex::new({
            let mut store = SqliteStore::in_memory().expect("store");
            store.install().expect("install");
            store
        })));

    let router = openehr_axa::app::routes()
        .into_app(ctx.clone())
        .expect("router");
    let response = router
        .oneshot(
            Request::builder()
                .uri(served.composition(LIVE))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn metadata_stops_calling_read_auditing_absent_once_it_is_on() {
    let path = temp_log("metadata");

    let off: serde_json::Value =
        serde_json::from_str(&Served::new().get_anonymous("/openehr/v1/metadata").await.1)
            .expect("json");
    assert_eq!(off["records_reads"], false);
    assert!(
        serde_json::to_string(&off["not_implemented"])
            .expect("json")
            .contains("read auditing")
    );

    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let on: serde_json::Value =
        serde_json::from_str(&served.get_anonymous("/openehr/v1/metadata").await.1).expect("json");
    assert_eq!(on["records_reads"], true);
    // A fixed list would keep saying "not implemented" after a deployment
    // turned it on, which is the stale claim this endpoint exists to avoid.
    assert!(
        !serde_json::to_string(&on["not_implemented"])
            .expect("json")
            .contains("read auditing")
    );

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_version_that_never_went_through_the_constructor_is_still_checked() {
    // `lib:A-23`. `OriginalVersion::new` checked the version's invariants and
    // deserialization checked none of them, so a body arriving here bypassed
    // every one. Nothing else validated the envelope: the store validated the
    // composition inside it.
    let served = Served::new();

    // Valid JSON, valid composition, impossible version: it claims `complete`
    // and carries no data.
    let mut value = serde_json::to_value(version(FRESH, 1, None, false)).expect("json");
    value.as_object_mut().expect("object").remove("data");
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri(served.compositions())
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&value).expect("json")))
                .expect("request"),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("Data_valid"), "{body}");

    // And a successor with its predecessor removed — the shape the constructor
    // now refuses and the wire still carries.
    let mut value = serde_json::to_value(version(LIVE, 2, Some(1), false)).expect("json");
    value
        .as_object_mut()
        .expect("object")
        .remove("preceding_version_uid");
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri(served.compositions())
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&value).expect("json")))
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("Preceding_version_uid_validity"), "{body}");
}

// --- the status-code mapping, and the endpoint nothing exercised ------------

#[tokio::test]
async fn a_contribution_can_be_declared_and_is_required_before_a_commit() {
    // `contribution::routes` could return no routes at all and every test
    // passed: the endpoint was added and never called. Found by mutation
    // testing (`lib:A-09`).
    let served = Served::new();
    let declared = "5B8C3A21-9E4D-4F70-B2C1-7A6E5D4C3B2A";
    let body = contribution_body(declared, committer("clinician-4417"));

    let (status, text, _) = served.post_contribution(body.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{text}");

    // Declaring it twice conflicts rather than overwriting: a change set is a
    // record of one act, and a second act is a second contribution.
    let (again, _, _) = served.post_contribution(body).await;
    assert_eq!(again, StatusCode::CONFLICT);
}

/// A contribution declaring `LIVE` version 2, committed by `party`.
fn contribution_body(uid: &str, party: openehr::rm::common::PartyProxy) -> Vec<u8> {
    let contribution = openehr::rm::common::Contribution::from_version_ids(
        HierObjectId::from_uid_str(uid).expect("literal"),
        vec![format!("{LIVE}::{SYSTEM}::2").parse().expect("literal")],
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new("2026-08-01T09:05:00Z").expect("literal"),
            audit_change_type::CREATION,
            party,
        )
        .expect("literal"),
    )
    .expect("literal");
    serde_json::to_vec(&contribution).expect("json")
}

impl Served {
    async fn post_contribution(&self, body: Vec<u8>) -> (StatusCode, String, Option<String>) {
        self.send(
            Request::builder()
                .method("POST")
                .uri(format!("/openehr/v1/ehr/{}/contribution", self.ehr_id()))
                .header(header::AUTHORIZATION, &self.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .expect("request"),
        )
        .await
    }
}

#[tokio::test]
async fn a_contribution_is_declared_only_by_the_verified_caller() {
    // `db:D-25`, `db:PR12.19`: the contribution's own committer, checked by the
    // same rule as a version's, before anything is written. This route used to
    // discard the principal.
    let served = Served::new();
    let uid = "6C9D4B32-0F5E-4081-C3D2-8B7F6E5D4C3B";
    let (other, text, _) = served
        .post_contribution(contribution_body(uid, committer("clinician-9999")))
        .await;
    assert_eq!(other, StatusCode::FORBIDDEN, "{text}");
    let anonymous: openehr::rm::common::PartyProxy = PartyIdentified::named("Dr A Nurse")
        .expect("literal")
        .into();
    let (unidentified, text, _) = served
        .post_contribution(contribution_body(uid, anonymous))
        .await;
    assert_eq!(unidentified, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    // Neither refusal wrote anything: the same uid is still free.
    let (created, text, _) = served
        .post_contribution(contribution_body(uid, committer("clinician-4417")))
        .await;
    assert_eq!(created, StatusCode::CREATED, "{text}");
}

#[tokio::test]
async fn a_version_is_committed_only_into_a_contribution_that_declared_it() {
    // `db:D-26`, `db:H5.22`. The declared contribution names `LIVE` version 2.
    let served = Served::new();
    let uid = "7DAE5C43-1A6F-4192-D4E3-9C8A7F6E5D4C";
    let (created, text, _) = served
        .post_contribution(contribution_body(uid, committer("clinician-4417")))
        .await;
    assert_eq!(created, StatusCode::CREATED, "{text}");
    let (_, _, before) = served.get(&served.composition(LIVE)).await;

    // A version the contribution did not declare (`FRESH` version 1), and a
    // contribution that does not exist: both refused, nothing written.
    for (path, version) in [
        (
            format!("{}?contribution={uid}", served.compositions_path()),
            version(FRESH, 1, None, false),
        ),
        (
            format!(
                "{}?contribution=8EBF6D54-2B70-42A3-E5F4-AD9B8A7F6E5D",
                served.compositions_path()
            ),
            version(FRESH, 1, None, false),
        ),
    ] {
        let (status, body, _) = served.send_json("POST", &path, &version, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}: {body}");
        assert!(body.contains("not part of contribution"), "{body}");
    }
    let (absent, _, _) = served.get(&served.composition(FRESH)).await;
    assert_eq!(
        absent,
        StatusCode::NOT_FOUND,
        "a refused commit wrote a version"
    );

    // The declared one commits.
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={uid}", served.composition(LIVE)),
            &openehr_store::conformance::in_contribution(&version(LIVE, 2, Some(1), false), uid),
            Some(("if-match", before.as_deref().expect("etag"))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}
#[tokio::test]
async fn a_version_view_carries_a_full_chain_digest() {
    // `hex` could render every digest as an empty string and nothing noticed.
    // A response claiming a chain digest of "" is the same failure as a
    // checkpoint printing none: a reader compares it against a witness and
    // finds them equal.
    // The version view, this crate's own route (`db:S1.23`): the ITS-REST read
    // answers with the COMPOSITION itself, which carries no chain.
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "{}/version/{LIVE}::{SYSTEM}::1",
            served.composition(LIVE)
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    let digest = serde_json::from_str::<serde_json::Value>(&body).expect("json")["chain_digest"]
        .as_str()
        .expect("a chain digest")
        .to_owned();
    assert_eq!(digest.len(), 64, "not a SHA-256: {digest}");
    assert!(digest.chars().all(|c| c.is_ascii_hexdigit()), "{digest}");
    assert_ne!(
        digest,
        "0".repeat(64),
        "the genesis digest is not an entry's"
    );
}

// --- EHR_STATUS ------------------------------------------------------------

#[tokio::test]
async fn ehr_status_answers_404_when_nothing_has_ever_been_committed() {
    // The ordinary case today: `POST /ehr` mints no `EHR_STATUS`
    // (`openehr_axa::controllers::ehr_status`'s own module doc). A `200`
    // with a fabricated `is_modifiable: true` body would assert a committed
    // fact that does not exist; `404` says exactly what is true.
    let served = Served::new();
    let (status, _, _) = served.get(&served.ehr_status()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn ehr_status_can_be_read_back_after_a_direct_store_commit() {
    let served = Served::with_ehr_status(true);
    let (status, body, etag) = served.get(&served.ehr_status()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(etag.is_some(), "an EHR_STATUS read carried no ETag");

    // The EHR_STATUS itself, not a wrapper (`db:S1.23`, `db:D-31`).
    let status = serde_json::from_str::<serde_json::Value>(&body).expect("json");
    assert_eq!(status["_type"], "EHR_STATUS");
    assert_eq!(status["is_modifiable"], serde_json::json!(true));
    assert!(status.get("data").is_none(), "{status}");
}

#[tokio::test]
async fn ehr_status_vread_reads_the_version_the_etag_named() {
    let served = Served::with_ehr_status(false);
    let (_, _, etag) = served.get(&served.ehr_status()).await;
    let uid = etag
        .expect("an ETag")
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned();

    let (status, body, read_etag) = served.get(&format!("{}/{uid}", served.ehr_status())).await;
    assert_eq!(status, StatusCode::OK);
    // The resource, and the version it is in the headers (`db:S1.23`).
    let resource = serde_json::from_str::<serde_json::Value>(&body).expect("json");
    assert_eq!(resource["_type"], "EHR_STATUS");
    assert_eq!(resource["is_modifiable"], serde_json::json!(false));
    let read_uid = read_etag
        .expect("an ETag")
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned();
    assert_eq!(
        read_uid, uid,
        "vread returned a different version than its own ETag named"
    );
}

#[tokio::test]
async fn ehr_status_version_at_time_reads_the_version_current_then() {
    let served = Served::with_ehr_status(true);

    // Before the one committed version existed at all.
    let (status, _, _) = served
        .get(&format!(
            "{}?version_at_time=2020-01-01T00:00:00Z",
            served.ehr_status()
        ))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a time before any commit must not return the latest anyway"
    );

    // At or after it, the same version `GET` without the parameter finds.
    let (latest_status, latest_body, _) = served.get(&served.ehr_status()).await;
    assert_eq!(latest_status, StatusCode::OK);
    let (at_time_status, at_time_body, _) = served
        .get(&format!(
            "{}?version_at_time=2026-08-01T09:30:00Z",
            served.ehr_status()
        ))
        .await;
    assert_eq!(at_time_status, StatusCode::OK);
    assert_eq!(
        at_time_body, latest_body,
        "the one committed version should be current at and after its own commit time"
    );
}

#[tokio::test]
async fn ehr_status_malformed_version_at_time_is_the_callers_fault() {
    let served = Served::with_ehr_status(true);
    let (status, _, _) = served
        .get(&format!(
            "{}?version_at_time=not-a-time",
            served.ehr_status()
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// `db:S1.30`, `db:D-64`: a composition read at a time answers with what the
/// record said then, not with what it says now.
#[tokio::test]
async fn a_composition_read_at_a_time_answers_with_the_version_current_then() {
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
            &version(LIVE, 2, Some(1), false),
            Some(("If-Match", &format!("\"{LIVE}::{SYSTEM}::1\""))),
        )
        .await;
    assert!(status.is_success(), "{status}: {body}");

    for (query, expected) in [
        ("", Some("::2")),
        ("?version_at_time=2026-08-01T09:01:30Z", Some("::1")),
        ("?version_at_time=2026-08-01T09:02:00Z", Some("::2")),
        ("?version_at_time=2020-01-01T00:00:00Z", None),
    ] {
        let (status, body, etag) = served
            .get(&format!("{}{query}", served.composition(LIVE)))
            .await;
        match expected {
            Some(version) => {
                assert_eq!(status, StatusCode::OK, "{query}: {body}");
                let etag = etag.expect("an ETag");
                assert!(
                    etag.trim_end_matches('"').ends_with(version),
                    "{query}: {etag}"
                );
            }
            None => assert_eq!(status, StatusCode::NOT_FOUND, "{query}: {body}"),
        }
    }

    let (status, _, _) = served
        .get(&format!(
            "{}?version_at_time=not-a-time",
            served.composition(LIVE)
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A version id names its version, whatever time is given with it.
    let (status, _, etag) = served
        .get(&format!(
            "{}?version_at_time=2020-01-01T00:00:00Z",
            served.composition(&format!("{LIVE}::{SYSTEM}::1"))
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        etag.expect("an ETag")
            .trim_end_matches('"')
            .ends_with("::1")
    );

    // Deleted now, and not before it was deleted.
    let (status, body, _) = served
        .get(&format!(
            "{}?version_at_time=2026-08-01T09:01:30Z",
            served.composition(GONE)
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// `db:S1.31`, `db:D-65`: `offset` and `fetch` cut the result, and are never
/// ignored.
#[tokio::test]
async fn a_query_is_paged_as_the_request_asks_or_refused() {
    let served = Served::new();
    let from = "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]";
    let ask = |q: String, page: serde_json::Value| {
        let mut request = page;
        request["q"] = q.into();
        request["query_parameters"] = serde_json::json!({ "ehrUid": served.ehr_id() });
        request
    };
    for (page, rows) in [
        (serde_json::json!({ "fetch": 10 }), 1),
        (serde_json::json!({ "fetch": 10, "offset": 0 }), 1),
        (serde_json::json!({ "fetch": 10, "offset": 1 }), 0),
        (serde_json::json!({ "fetch": 0 }), 0),
    ] {
        let request = ask(from.to_owned(), page);
        let (status, body, _) = post_json(&served, "/openehr/v1/query/aql", &request).await;
        assert_eq!(status, StatusCode::OK, "{request}: {body}");
        let response: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(
            response["rows"].as_array().expect("rows").len(),
            rows,
            "{request}"
        );
    }

    for (q, page) in [
        (
            format!("{from} LIMIT 10"),
            serde_json::json!({ "fetch": 1 }),
        ),
        (
            format!("{from} LIMIT 10"),
            serde_json::json!({ "offset": 1 }),
        ),
        // No bound at all is still refused (`db:P6.15`).
        (from.to_owned(), serde_json::json!({ "offset": 1 })),
    ] {
        let request = ask(q, page);
        let (status, body, _) = post_json(&served, "/openehr/v1/query/aql", &request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{request}: {body}");
    }

    for page in [
        serde_json::json!({ "fetch": -1 }),
        serde_json::json!({ "offset": "1" }),
    ] {
        let request = ask(from.to_owned(), page);
        let (status, body, _) = post_json(&served, "/openehr/v1/query/aql", &request).await;
        assert!(status.is_client_error(), "{request}: {body}");
    }
}

/// `db:S1.32`, `db:D-66`: tags cannot be kept, so a commit that asks for them is
/// refused rather than accepted without them.
#[tokio::test]
async fn a_commit_that_asks_for_item_tags_is_refused_and_writes_nothing() {
    let served = Served::with_ehr_status(true);
    let successor = serde_json::to_vec(&version(LIVE, 2, Some(1), false)).expect("json");
    let writes = [
        ("POST", served.compositions()),
        (
            "PUT",
            format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
        ),
        ("PUT", served.ehr_status()),
    ];
    let commit = |method: &str, path: &str, name: &str, value: &str| {
        served.send(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::IF_MATCH, format!("\"{LIVE}::{SYSTEM}::1\""))
                .header(name, value)
                .body(Body::from(successor.clone()))
                .expect("request"),
        )
    };
    for (method, path) in &writes {
        for name in ["openehr-item-tag", "openehr-version-item-tag"] {
            let (status, body, _) = commit(method, path, name, "key=\"seen\"").await;
            assert_eq!(
                status,
                StatusCode::NOT_IMPLEMENTED,
                "{method} {path}: {body}"
            );
            assert!(body.contains("nothing was written"), "{body}");
        }
    }
    let (_, body, etag) = served.get(&served.composition(LIVE)).await;
    assert!(etag.expect("an ETag").contains("::1"), "{body}");

    // Asking for none is what happens anyway.
    let (status, body, _) = commit("PUT", &writes[1].1, "openehr-item-tag", " ").await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

// --- AQL ---------------------------------------------------------------

/// A request carrying the valid token, with a JSON body of any shape —
/// `send_json` is fixed to `Version<Composition>`, and `/query/aql`'s own
/// body is a different shape entirely.
async fn post_json(
    served: &Served,
    path: &str,
    body: &serde_json::Value,
) -> (StatusCode, String, Option<String>) {
    served
        .send(
            Request::builder()
                .method("POST")
                .uri(path)
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(body).expect("json")))
                .expect("request"),
        )
        .await
}

/// `db:PR12.26`. Raw text, because a `Value` cannot hold the repetition.
#[tokio::test]
async fn a_query_parameter_named_twice_is_refused() {
    let served = Served::new();
    let post = |parameters: String| {
        let body = format!(
            r#"{{"q":"SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1","query_parameters":{parameters}}}"#
        );
        served.send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .expect("request"),
        )
    };
    let ehr = served.ehr_id();
    let (status, body, _) = post(format!(r#"{{"ehrUid":"{ehr}"}}"#)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body, _) = post(format!(r#"{{"ehrUid":"someone-else","ehrUid":"{ehr}"}}"#)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(!body.contains("someone-else"), "{body}");
}

#[tokio::test]
async fn an_aql_query_returns_the_composition_it_names() {
    let served = Served::new();
    let (status, body, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({
            "q": "SELECT c/name/value AS name \
                  FROM EHR e[ehr_id/value=$ehrUid] \
                      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
                  LIMIT 10",
            "query_parameters": { "ehrUid": served.ehr_id() },
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(parsed["columns"], serde_json::json!([{"name": "name"}]));
    assert_eq!(parsed["rows"], serde_json::json!([["Encounter 1"]]));
    // The request's own `q` is echoed back, matching ITS-REST's own shape.
    assert!(parsed["q"].as_str().expect("q").contains("SELECT"));
}

#[tokio::test]
async fn an_aql_query_outside_the_bounded_subset_is_refused_with_400() {
    let served = Served::new();
    let (status, body, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({
            "q": "SELECT c/name/value \
                  FROM EHR e[ehr_id/value=$ehrUid] \
                      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
                  ORDER BY c/name/value \
                  LIMIT 10 OFFSET 0",
            "query_parameters": { "ehrUid": served.ehr_id() },
        }),
    )
    .await;
    // This one is inside the bounded subset (ORDER BY is supported) and
    // exists to prove the *next* test's refusal is about DISTINCT
    // specifically, not about something else in the same query shape.
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({
            "q": "SELECT DISTINCT c/name/value \
                  FROM EHR e[ehr_id/value=$ehrUid] \
                      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
                  LIMIT 10",
            "query_parameters": { "ehrUid": served.ehr_id() },
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("DISTINCT"), "{body}");
}

#[tokio::test]
async fn a_minimum_integer_literal_matches_only_its_exact_parameter() {
    let served = Served::new();
    for (threshold, rows) in [
        (i64::MIN, serde_json::json!([["Encounter 1"]])),
        (i64::MIN + 1, serde_json::json!([])),
    ] {
        let (status, body, _) = post_json(
            &served,
            "/openehr/v1/query/aql",
            &serde_json::json!({
                "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
                      WHERE $threshold = -9223372036854775808 LIMIT 1",
                "query_parameters": { "ehrUid": served.ehr_id(), "threshold": threshold }
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let response: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(response["rows"], rows);
    }
}

#[tokio::test]
async fn a_large_integer_query_parameter_cannot_match_its_rounded_neighbor() {
    let path = temp_log("aql-integer-overflow");
    let mut served = Served::with_log(AccessLog::at(&path).expect("log"));
    let request = serde_json::json!({
        "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                  CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
                  WHERE $threshold = 9223372036854775808.0 LIMIT 1",
        "query_parameters": { "ehrUid": served.ehr_id(), "threshold": 9_223_372_036_854_775_809_u64 }
    });
    let (status, body, _) = post_json(&served, "/openehr/v1/query/aql", &request).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("query_parameters.threshold"), "{body}");

    served.authorization = served.token_granting(&serde_json::Value::Null);
    let (status, body, _) = post_json(&served, "/openehr/v1/query/aql", &request).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let records = lines(&path);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["outcome"], "refused");
    assert_eq!(records[1]["outcome"], "denied");
    for record in records {
        assert_eq!(record["action"], "query");
        assert_eq!(record["ehr"], served.ehr_id());
        assert!(!record.to_string().contains("9223372036854775809"));
    }
    std::fs::remove_file(path).expect("remove test log");
}

#[tokio::test]
async fn a_missing_where_parameter_is_a_bad_request_even_on_an_empty_result() {
    let served = Served::new();
    let (status, body, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({
            "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                  CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.absent.v1] \
                  WHERE c/name/value = $wanted LIMIT 1",
            "query_parameters": { "ehrUid": served.ehr_id() }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("missing parameter: $wanted"), "{body}");
}

#[tokio::test]
async fn malformed_aql_text_is_the_callers_fault() {
    let served = Served::new();
    let (status, body, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({ "q": "SELECT FROM WHERE" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn the_aql_endpoint_requires_authentication() {
    let served = Served::new();
    let request = Request::builder()
        .method("POST")
        .uri("/openehr/v1/query/aql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({ "q": "SELECT 1" })).expect("json"),
        ))
        .expect("request");
    let (status, _, _) = served.send(request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[test]
fn every_store_error_maps_to_a_distinct_status() {
    // The mapping is what this crate is *for* (`db:S1.19`), and three of its
    // arms could be deleted with every test still passing — a duplicate commit
    // answering `500` instead of `409` tells a caller to retry when it should
    // re-read.
    use openehr_axa::controllers::status_for;
    use openehr_store::StoreError;

    let cases = [
        (
            StoreError::NotFound {
                kind: "version",
                id: "x".to_owned(),
            },
            StatusCode::NOT_FOUND,
        ),
        (
            StoreError::Conflict {
                kind: "ehr",
                id: "x".to_owned(),
            },
            StatusCode::CONFLICT,
        ),
        (
            StoreError::Unsupported {
                engine: "e",
                what: "w",
                spec_ref: "db:S1.11",
            },
            StatusCode::NOT_IMPLEMENTED,
        ),
        (
            StoreError::SchemaVersionMismatch {
                found: 3,
                expected: 4,
            },
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            StoreError::Engine {
                engine: "e",
                message: "m".to_owned(),
            },
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            StoreError::AqlUnsupported("DISTINCT".to_owned()),
            StatusCode::BAD_REQUEST,
        ),
        (
            StoreError::AqlBudgetExceeded {
                candidates: 20_000,
                budget: 10_000,
            },
            StatusCode::BAD_REQUEST,
        ),
        (
            StoreError::NotInContribution {
                version: "v".to_owned(),
                contribution: "c".to_owned(),
                reason: "the contribution does not declare this version",
            },
            StatusCode::CONFLICT,
        ),
    ];
    for (error, expected) in cases {
        let (status, message) = status_for(&error);
        assert_eq!(status, expected, "{error:?}");
        assert!(!message.is_empty(), "a caller needs to be told why");
    }
}

// --- AQL is a read, and is accounted for like one (`db:D-21`) --------------

impl Served {
    async fn post_aql(&self, ehr: &str) -> (StatusCode, String, Option<String>) {
        let body = serde_json::json!({
            "q": "SELECT c/name/value AS name \
                  FROM EHR e[ehr_id/value=$ehrUid] \
                  CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
            "query_parameters": { "ehrUid": ehr }
        });
        self.send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &self.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .expect("request"),
        )
        .await
    }
}

#[tokio::test]
async fn an_aql_result_is_recorded_before_it_is_served_and_never_quoted() {
    let path = temp_log("aql");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));

    let (status, body, _) = served.post_aql(served.ehr_id()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("Encounter 1"),
        "the query must return rows: {body}"
    );

    let recorded = lines(&path);
    assert_eq!(recorded.len(), 1, "one read, one record: {recorded:?}");
    let record = &recorded[0];
    assert_eq!(record["action"], "query");
    assert_eq!(record["subject"], "clinician-4417");
    assert_eq!(record["outcome"], "ok");
    // The record names the EHR that was read, taken from the query itself.
    assert!(
        record.to_string().contains(served.ehr_id()),
        "the record must name the EHR: {record}"
    );
    // And never quotes the query or a row.
    let text = record.to_string();
    assert!(!text.contains("SELECT"), "{text}");
    assert!(!text.contains("Encounter 1"), "{text}");

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_refused_aql_query_is_recorded_as_refused() {
    let path = temp_log("aqlrefused");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));

    // No LIMIT: the executor refuses it by name, and it is still an access
    // attempt that somebody should be able to find afterwards.
    let (status, _, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                              CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]",
                        "query_parameters": { "ehrUid": served.ehr_id() }
                    })
                    .to_string(),
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0]["action"], "query");
    assert_eq!(recorded[0]["outcome"], "refused");

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn an_aql_result_is_not_served_when_it_cannot_be_recorded() {
    // Same shape as `a_read_that_cannot_be_recorded_is_not_served`: an app
    // whose access log was never installed.
    let served = Served::new();
    let ctx = axa::AppContext::for_test(()).expect("test context");
    ctx.shared_store.insert::<SharedVerifier>(Arc::new(
        PasetoVerifier::new(&served.paserk, None, None, None).expect("verifier"),
    ));
    ctx.shared_store
        .insert::<SharedOpenehrStore>(Arc::new(Mutex::new({
            let mut store = SqliteStore::in_memory().expect("store");
            store.install().expect("install");
            store
        })));
    let router = openehr_axa::app::routes().into_app(ctx).expect("router");
    let body = serde_json::json!({
        "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
              CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1",
        "query_parameters": { "ehrUid": served.ehr_id() }
    });
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn metadata_does_not_call_a_served_aql_executor_absent() {
    let served = Served::new();
    let (_, body, _) = served.get_anonymous("/openehr/v1/metadata").await;
    let meta: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(
        !serde_json::to_string(&meta["not_implemented"])
            .expect("json")
            .contains("AQL"),
        "AQL answers at /query/aql, so it is not a missing capability: {body}"
    );
}

// --- the guard is derived from the router, not from a list (`db:D-21`) -----

enum Kind {
    /// GET, returns clinical content: path template -> action recorded.
    Records(&'static str),
    /// Does not return clinical content to a reader.
    Exempt(&'static str),
}

// A table, one entry for each route.
#[allow(clippy::too_many_lines)]
fn route_classification() -> Vec<(&'static str, &'static str, Kind)> {
    use Kind::{Exempt, Records};
    vec![
        (
            "GET",
            "/openehr/v1/metadata",
            Exempt("capability statement; no clinical content"),
        ),
        (
            "GET",
            "/openehr/v1/definition/template/adl1.4",
            Exempt("a definition; no clinical content (S1.27)"),
        ),
        (
            "GET",
            "/openehr/v1/definition/template/adl1.4/{template_id}",
            Exempt("a definition; no clinical content (S1.27)"),
        ),
        (
            "POST",
            "/openehr/v1/ehr",
            Exempt("a write: the commit is its own record, and it returns what the caller sent"),
        ),
        (
            "PUT",
            "/openehr/v1/ehr/{ehr_id}",
            Exempt("a write: creates the record and commits its first status (S1.22)"),
        ),
        ("GET", "/openehr/v1/ehr/{ehr_id}", Records("read_ehr")),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/ehr_status",
            Records("read_ehr_status"),
        ),
        (
            "PUT",
            "/openehr/v1/ehr/{ehr_id}/ehr_status",
            Exempt("a write: the commit is its own record (S1.25)"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/ehr_status/{version_uid}",
            Records("vread_ehr_status"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_ehr_status/revision_history",
            Records("ehr_status_history"),
        ),
        (
            "POST",
            "/openehr/v1/ehr/{ehr_id}/contribution",
            Exempt("a write: the commit is its own record"),
        ),
        (
            "POST",
            "/openehr/v1/definition/template/adl1.4",
            Exempt("adds a definition, not a record of care; recorded as add_template"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/composition",
            Records("search"),
        ),
        (
            "POST",
            "/openehr/v1/ehr/{ehr_id}/composition",
            Exempt("a write: the commit is its own record"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}",
            Records("read"),
        ),
        (
            "PUT",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}",
            Exempt("a write: the commit is its own record"),
        ),
        (
            "DELETE",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}",
            Exempt("always refused 501; nothing is read"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}/_history",
            Records("history"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}/version/{version_uid}",
            Records("vread"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_composition/{uid}",
            Records("versioned_composition"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_composition/{uid}/revision_history",
            Records("versioned_composition_history"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_composition/{uid}/version",
            Records("versioned_composition_version_at_time"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_composition/{uid}/version/{version_uid}",
            Records("versioned_composition_version"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_ehr_status",
            Records("versioned_ehr_status"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_ehr_status/version",
            Records("versioned_ehr_status_version_at_time"),
        ),
        (
            "GET",
            "/openehr/v1/ehr/{ehr_id}/versioned_ehr_status/version/{version_uid}",
            Records("versioned_ehr_status_version"),
        ),
        ("POST", "/openehr/v1/query/aql", Records("query")),
    ]
}

/// Every route this service mounts, classified. `every_read_route_records_who_
/// read_what` used to iterate a hand-written list of five routes, so a route
/// added with no `record_read` -- the AQL query was exactly that -- was never
/// in it. This table is checked **against the router**: a route mounted but
/// not listed here fails, with a message saying which and what to decide.
///
/// Each entry is either a route that returns clinical content and must record
/// the read (with the concrete request that exercises it and the action it
/// records), or one that is exempt, **with the reason**. The reason is the part
/// a reviewer reads; an unexplained exemption is the failure this prevents.
#[tokio::test]
async fn every_mounted_route_is_either_a_recorded_read_or_exempt_with_a_reason() {
    use Kind::{Exempt, Records};
    let classified = route_classification();

    // 1. The table and the router must be the same set.
    for (method, template, kind) in &classified {
        if let Exempt(reason) = kind {
            assert!(
                !reason.is_empty(),
                "{method} {template}: an exemption needs a reason"
            );
        }
    }
    let mut mounted: Vec<String> = openehr_axa::app::routes()
        .mounted()
        .into_iter()
        .map(|(m, p)| format!("{m} {p}"))
        .collect();
    let mut listed: Vec<String> = classified
        .iter()
        .map(|(m, p, _)| format!("{m} {p}"))
        .collect();
    mounted.sort();
    listed.sort();
    let unlisted: Vec<_> = mounted.iter().filter(|r| !listed.contains(r)).collect();
    let stale: Vec<_> = listed.iter().filter(|r| !mounted.contains(r)).collect();
    assert!(
        unlisted.is_empty(),
        "mounted but not classified -- decide whether it returns clinical content \
         (then it must call record_read and be listed as Records) or why it is \
         exempt: {unlisted:?}"
    );
    assert!(
        stale.is_empty(),
        "classified but no longer mounted: {stale:?}"
    );

    // 2. Every Records route really records, with the action named.
    let path = temp_log("router");
    let served = Served::build(AccessLog::at(&path).expect("log"), Some(true));
    let ehr = served.ehr_id().to_owned();
    let (_, _, etag) = served.get(&served.ehr_status()).await;
    let status_version = etag
        .expect("a status ETag")
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned();
    // The setup read above is itself a recorded read; start counting after it.
    let baseline = lines(&path).len();

    let mut expected = 0;
    for (method, template, kind) in &classified {
        let Records(action) = kind else { continue };
        let concrete = template
            .replace("{ehr_id}", &ehr)
            .replace("{uid}", LIVE)
            .replace(
                "{version_uid}",
                if template.contains("ehr_status") {
                    &status_version
                } else {
                    "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1"
                },
            );
        let concrete = if *template == "/openehr/v1/ehr/{ehr_id}/composition" {
            format!("{concrete}?archetype_id=openEHR-EHR-COMPOSITION.encounter.v1")
        } else {
            concrete
        };
        let (status, body, _) = if *method == "POST" {
            served.post_aql(&ehr).await
        } else {
            served.get(&concrete).await
        };
        assert_eq!(status, StatusCode::OK, "{method} {concrete}: {body}");
        expected += 1;
        let recorded = lines(&path);
        assert_eq!(
            recorded.len(),
            baseline + expected,
            "{method} {template} returned clinical content and left no access record"
        );
        assert_eq!(
            recorded.last().expect("a record")["action"],
            *action,
            "{method} {template}"
        );
    }
    assert!(
        expected >= 8,
        "the table lost its Records entries: {expected}"
    );

    let _ = std::fs::remove_file(&path);
}

// --- a chart serves only its own containers (`db:H5.18`, `db:D-19`) --------

/// An EHR id that exists nowhere. `db:D-19` was reproduced with exactly this:
/// all three composition read routes answered 200 with the composition.
const NO_SUCH_EHR: &str = "/openehr/v1/ehr/6BA7B810-9DAD-11D1-80B4-00C04FD430C8";

#[tokio::test]
async fn a_composition_is_not_served_under_an_ehr_that_does_not_own_it() {
    let served = Served::new();
    let version = format!("{LIVE}::{SYSTEM}::1");
    for tail in [
        format!("/composition/{LIVE}"),
        format!("/composition/{LIVE}/_history"),
        format!("/composition/{LIVE}/version/{version}"),
    ] {
        let (status, body, _) = served.get(&format!("{NO_SUCH_EHR}{tail}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{tail}: {body}");
        assert!(
            !body.contains("Encounter"),
            "{tail}: a refusal must carry no clinical content: {body}"
        );
        // And the right EHR still gets it, so this is not a route that refuses
        // everything.
        let (ok, _, _) = served
            .get(&format!("/openehr/v1/ehr/{}{tail}", served.ehr_id()))
            .await;
        assert_eq!(ok, StatusCode::OK, "{tail} under the owning EHR");
    }
}

#[tokio::test]
async fn a_refused_cross_chart_read_looks_like_an_absent_record() {
    // The two answers must be the same, or the difference is an oracle for
    // which container ids exist in some other chart.
    let served = Served::new();
    let (wrong_ehr, wrong_body, _) = served
        .get(&format!("{NO_SUCH_EHR}/composition/{LIVE}"))
        .await;
    let (absent, absent_body, _) = served.get(&served.composition(ABSENT)).await;
    assert_eq!(wrong_ehr, absent);
    // Same shape: only the identifier named differs.
    let shape = |body: &str| {
        let v: serde_json::Value = serde_json::from_str(body).expect("json");
        (v["status"].clone(), v["title"].clone())
    };
    assert_eq!(shape(&wrong_body), shape(&absent_body));
}

#[tokio::test]
async fn the_ehr_status_vread_serves_only_an_ehr_status() {
    // It used to return *any* version by id -- a composition included --
    // under any EHR id. Ask the real EHR's `ehr_status` route for a
    // composition's version.
    let served = Served::with_ehr_status(true);
    let composition_version = format!("{LIVE}::{SYSTEM}::1");
    let (status, body, _) = served
        .get(&format!("{}/{composition_version}", served.ehr_status()))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.contains("Encounter"), "{body}");

    // And the status's own version is still readable there.
    let (_, _, etag) = served.get(&served.ehr_status()).await;
    let uid = etag
        .expect("an ETag")
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned();
    let (ok, _, _) = served.get(&format!("{}/{uid}", served.ehr_status())).await;
    assert_eq!(ok, StatusCode::OK);
}

#[tokio::test]
async fn a_version_read_must_belong_to_the_container_the_path_names() {
    // `/composition/GONE/version/<a version of LIVE>` is not a read of GONE.
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "{}/version/{LIVE}::{SYSTEM}::1",
            served.composition(GONE)
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn an_update_names_the_current_version_of_its_own_chart_only() {
    // The `If-Match` precheck read the container unscoped, so a `412` named
    // another chart's current version.
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{NO_SUCH_EHR}/composition/{LIVE}?contribution={CONTRIBUTION}"),
            &version(LIVE, 2, Some(1), false),
            Some(("if-match", "W/\"stale\"")),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.contains(SYSTEM), "{body}");
}

// --- db:D-23, db:D-24: the record operated on is the one the path names ----

/// An EHR id no fixture uses.
const SECOND_EHR: &str = "99999999-3333-4444-5555-666666666666";
const THIRD_EHR: &str = "88888888-3333-4444-5555-666666666666";

impl Served {
    /// Creates another EHR whose `ehr_status` reference names `container`.
    ///
    /// `POST /ehr` and `Store::create_ehr` both accept the reference as
    /// submitted, so a record can name a container it does not own: another
    /// chart's status, or a composition.
    fn add_ehr_naming_status(&self, ehr_id: &str, container: &str) {
        let json = serde_json::to_string(&conformance::sample_ehr())
            .expect("serialise")
            .replace(conformance::RECORD, ehr_id)
            .replace(conformance::EHR_STATUS_RECORD, container);
        let ehr: openehr::rm::ehr::Ehr = serde_json::from_str(&json).expect("deserialise");
        let store = self
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("store");
        store.lock().expect("lock").create_ehr(&ehr).expect("ehr");
    }
}

#[tokio::test]
async fn an_ehr_status_is_not_served_under_an_ehr_that_does_not_own_it() {
    let served = Served::with_ehr_status(true);
    // One record naming the first chart's status container, one naming a
    // composition container of the first chart.
    served.add_ehr_naming_status(SECOND_EHR, conformance::EHR_STATUS_RECORD);
    served.add_ehr_naming_status(THIRD_EHR, LIVE);
    for ehr in [SECOND_EHR, THIRD_EHR] {
        for query in ["", "?version_at_time=2026-08-01T10:00:00Z"] {
            let path = format!("/openehr/v1/ehr/{ehr}/ehr_status{query}");
            let (status, body, _) = served.get(&path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
            assert!(!body.contains("Encounter"), "{path}: {body}");
            assert!(!body.contains(SYSTEM), "{path} names a version: {body}");
        }
    }
    // The owner still reads it, so this is not a route that refuses everything.
    let (ok, _, _) = served.get(&served.ehr_status()).await;
    assert_eq!(ok, StatusCode::OK);
}

/// `db:D-19` was reproduced, and first tested, with an EHR id that exists
/// nowhere. The case that matters is a second real chart, where every check
/// that only asks whether the EHR exists passes.
#[tokio::test]
async fn a_second_real_chart_cannot_read_or_amend_the_first_charts_composition() {
    let served = Served::new();
    served.add_ehr_naming_status(SECOND_EHR, "77777777-3333-4444-5555-666666666666");
    let second = format!("/openehr/v1/ehr/{SECOND_EHR}");
    // It is a real record: without this the test repeats the one above.
    let (status, body, _) = served.get(&second).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let history = format!("{}/_history", served.composition(LIVE));
    let (_, before, _) = served.get(&history).await;
    for tail in [
        format!("/composition/{LIVE}"),
        format!("/composition/{LIVE}/_history"),
        format!("/composition/{LIVE}/version/{LIVE}::{SYSTEM}::1"),
    ] {
        let (status, body, _) = served.get(&format!("{second}{tail}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{tail}: {body}");
        assert!(!body.contains("Encounter"), "{tail}: {body}");
    }
    // A well-formed amendment with the right precondition, to the wrong chart.
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{second}/composition/{LIVE}?contribution={CONTRIBUTION}"),
            &version(LIVE, 2, Some(1), false),
            Some(("if-match", &format!("{LIVE}::{SYSTEM}::1"))),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (_, after, _) = served.get(&history).await;
    assert_eq!(before, after, "the owning chart's history changed");
}

#[tokio::test]
async fn an_update_cannot_commit_to_a_container_other_than_the_one_its_path_names() {
    // Both containers are in the same chart, so ownership checks alone pass.
    // The precondition is checked against LIVE; the body is a version of GONE.
    let served = Served::new();
    let (_, before_gone, _) = served
        .get(&format!("{}/_history", served.composition(GONE)))
        .await;
    let (_, _, before_live) = served.get(&served.composition(LIVE)).await;

    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
            &version(GONE, 3, Some(2), false),
            Some(("if-match", &format!("{LIVE}::{SYSTEM}::1"))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (_, after_gone, _) = served
        .get(&format!("{}/_history", served.composition(GONE)))
        .await;
    let (_, _, after_live) = served.get(&served.composition(LIVE)).await;
    assert_eq!(before_gone, after_gone, "GONE's history changed");
    assert_eq!(before_live, after_live, "LIVE's head changed");
}

#[tokio::test]
async fn an_update_naming_another_container_is_refused_even_with_the_right_predecessor() {
    // The twin above is also caught by the predecessor check. Here the body
    // names LIVE's head as what it replaces but is itself a version of GONE,
    // so only the container check stands between it and the store.
    let served = Served::new();
    let body = serde_json::to_string(&version(GONE, 2, Some(1), false))
        .expect("serialise")
        .replace(
            &format!("{GONE}::{SYSTEM}::1"),
            &format!("{LIVE}::{SYSTEM}::1"),
        );
    let body: Version<Composition> = serde_json::from_str(&body).expect("deserialise");
    let (status, answer, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
            &body,
            Some(("if-match", &format!("{LIVE}::{SYSTEM}::1"))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert!(answer.contains("this request names"), "{answer}");
}

#[tokio::test]
async fn an_update_must_replace_the_version_its_precondition_names() {
    // Right container, current If-Match (version 1), but the body replaces
    // version 2: the two statements disagree (`db:H5.21`). Refused as the
    // caller's error before the store is asked, not as the store's `409`.
    let served = Served::new();
    let (_, _, before) = served.get(&served.composition(LIVE)).await;
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
            &version(LIVE, 3, Some(2), false),
            Some(("if-match", &format!("{LIVE}::{SYSTEM}::1"))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("preceding_version_uid"), "{body}");
    let (_, _, after) = served.get(&served.composition(LIVE)).await;
    assert_eq!(before, after, "LIVE's head changed");
}

#[tokio::test]
async fn a_refused_cross_chart_status_read_is_recorded_as_not_found() {
    // `db:D-23`'s acceptance: the access record as well as the response. A
    // probe through a borrowed status reference is what an investigation
    // looks for, so it is recorded, and recorded as what the caller got.
    let path = temp_log("status-probe");
    let served = Served::build(AccessLog::at(&path).expect("log"), Some(true));
    served.add_ehr_naming_status(SECOND_EHR, conformance::EHR_STATUS_RECORD);
    let (status, _, _) = served
        .get(&format!("/openehr/v1/ehr/{SECOND_EHR}/ehr_status"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0]["action"], "read_ehr_status");
    assert_eq!(recorded[0]["outcome"], "not_found");
    let _ = std::fs::remove_file(&path);
}

// --- db:D-28, db:D-29: an answer, and its record, say what happened ---------

impl Served {
    /// Runs SQL on the store's own connection: a fault, as `openehr-sqlite`'s
    /// `faults.rs` injects one, under a running service.
    fn on_database(&self, sql: &str) {
        let store = self
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("store");
        store
            .lock()
            .expect("lock")
            .connection()
            .execute_batch(sql)
            .expect("fault");
    }
}

/// A stored document that is not JSON, in a content-bearing row. Models file
/// access, as the tamper tests do: the append-only trigger goes first.
const UNREADABLE_LIVE: &str = "DROP TRIGGER IF EXISTS trg_openehr_version_no_update;
    UPDATE openehr_version SET data_json = '{not json' WHERE uid LIKE '87284370-%::1';";

#[tokio::test]
async fn an_unreadable_document_is_a_server_error_on_every_read_route_and_never_null() {
    let path = temp_log("unreadable");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    served.on_database(UNREADABLE_LIVE);
    for route in [
        served.composition(LIVE),
        format!("{}/version/{LIVE}::{SYSTEM}::1", served.composition(LIVE)),
        // One unreadable row fails the whole page; it is not a version with
        // no content.
        format!("{}/_history", served.composition(LIVE)),
    ] {
        let (status, body, _) = served.get(&route).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{route}: {body}");
        assert!(
            !body.contains("not json"),
            "{route} quoted the stored bytes: {body}"
        );
        assert!(
            !body.contains("\"data\""),
            "{route} answered with a view: {body}"
        );
    }
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 3, "{recorded:?}");
    for record in &recorded {
        assert_eq!(record["outcome"], "error", "{record}");
    }
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_tombstone_is_still_served_as_a_version_with_no_content() {
    // The other half of `db:D-28`: `data: null` remains the answer for a
    // deletion, and only for one.
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!("{}/_history", served.composition(GONE)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let page: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(page["items"][0]["is_deleted"], false);
    assert!(page["items"][0]["data"].is_object(), "{page}");
    assert_eq!(page["items"][1]["is_deleted"], true);
    assert!(page["items"][1]["data"].is_null(), "{page}");
}

#[tokio::test]
async fn a_commit_whose_readback_fails_says_the_commit_succeeded() {
    // Corrupts each version as it is inserted, so the write commits and the
    // readback that follows cannot decode it. A caller told only "500" would
    // retry, and be refused as a duplicate of what it already wrote.
    let served = Served::new();
    served.on_database(
        "DROP TRIGGER IF EXISTS trg_openehr_version_no_update;
         CREATE TEMP TRIGGER fault_corrupt AFTER INSERT ON main.openehr_version
         BEGIN UPDATE openehr_version SET data_json = '{' WHERE uid = NEW.uid; END;",
    );
    let (status, body, _) = served
        .send_json(
            "POST",
            &served.compositions(),
            &version(FRESH, 1, None, false),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(body.contains("the commit itself succeeded"), "{body}");
    assert!(body.contains(&format!("{FRESH}::{SYSTEM}::1")), "{body}");
}

#[tokio::test]
async fn a_refused_page_is_recorded_as_refused_not_as_a_read() {
    // `db:D-29`: the lookup succeeded and the page did not. It was recorded `ok`.
    let path = temp_log("refused-page");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    for route in [
        format!("{}/_history?_count=0", served.composition(LIVE)),
        format!(
            "/openehr/v1/ehr/{}/composition?archetype_id=openEHR-EHR-COMPOSITION.encounter.v1&_count=101",
            served.ehr_id()
        ),
    ] {
        let (status, body, _) = served.get(&route).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{route}: {body}");
    }
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 2, "{recorded:?}");
    assert_eq!(recorded[0]["action"], "history");
    assert_eq!(recorded[1]["action"], "search");
    for record in &recorded {
        assert_eq!(record["outcome"], "refused", "{record}");
    }
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn malformed_page_and_filter_requests_are_recorded_once() {
    let path = temp_log("malformed-query");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let search = format!("/openehr/v1/ehr/{}/composition", served.ehr_id());
    for (i, (route, action)) in [
        (
            format!("{search}?archetype_id=demo&_count=MARKER"),
            "search",
        ),
        (search.clone(), "search"),
        (format!("{search}?archetype_id=x&archetype_id=y"), "search"),
        (
            format!("{}/_history?_offset=MARKER", served.composition(LIVE)),
            "history",
        ),
    ]
    .iter()
    .enumerate()
    {
        let (status, body, _) = served.get(route).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        let rows = lines(&path);
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i]["action"], *action);
        assert_eq!(rows[i]["outcome"], "refused");
        assert!(!format!("{body} {}", rows[i]).contains("MARKER"));
    }
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn a_status_lookup_under_a_missing_ehr_is_recorded() {
    // `db:D-29`: it returned `404` before the record was written, so an
    // authenticated probe for a record that does not exist left no trace.
    let path = temp_log("missing-parent");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let (status, _, _) = served.get(&format!("{NO_SUCH_EHR}/ehr_status")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0]["action"], "read_ehr_status");
    assert_eq!(recorded[0]["outcome"], "not_found");
    let _ = std::fs::remove_file(&path);
}

// --- db:S1.25: amending the status -------------------------------------------

impl Served {
    async fn put_status(
        &self,
        path: &str,
        if_match: Option<&str>,
        body: &serde_json::Value,
    ) -> (StatusCode, String, Option<String>) {
        let mut builder = Request::builder()
            .method("PUT")
            .uri(path)
            .header(header::AUTHORIZATION, &self.authorization)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(tag) = if_match {
            builder = builder.header("if-match", tag);
        }
        self.send(builder.body(Body::from(body.to_string())).expect("request"))
            .await
    }

    /// The current status and the `ETag` naming its version.
    async fn current_status(&self) -> (serde_json::Value, String) {
        let (status, body, etag) = self.get(&self.ehr_status()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        (
            serde_json::from_str(&body).expect("json"),
            etag.expect("an ETag"),
        )
    }

    async fn status_history(&self) -> Vec<serde_json::Value> {
        let (status, body, _) = self
            .get(&format!(
                "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
                self.ehr_id
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let history: serde_json::Value = serde_json::from_str(&body).expect("json");
        history["items"].as_array().expect("items").clone()
    }
}

#[tokio::test]
async fn a_status_amendment_is_the_callers_next_version_and_gates_content() {
    let served = Served::with_ehr_status(true);
    let (mut status_body, first) = served.current_status().await;
    status_body["is_modifiable"] = false.into();

    let (code, body, second) = served
        .put_status(&served.ehr_status(), Some(&first), &status_body)
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let second = second.expect("an ETag");
    assert!(second.contains("::openehr-axa.local::2"), "{second}");
    let answered: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(answered["is_modifiable"], false, "{body}");
    assert_eq!(served.current_status().await.1, second);

    // Committed by the verified caller, as a modification.
    let history = served.status_history().await;
    assert_eq!(history.len(), 2);
    let audit = history[1]["audits"][0].to_string();
    assert!(audit.contains("clinician-4417"), "{audit}");
    assert!(audit.contains("251"), "{audit}");

    // The record is deactivated (`db:H5.17`) and can still be reactivated.
    let writer = served.authorization.clone();
    let (code, body) = served
        .call("POST", "/openehr/v1/ehr/{ehr_id}/composition", &writer)
        .await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    status_body["is_modifiable"] = true.into();
    let (code, body, _) = served
        .put_status(&served.ehr_status(), Some(&second), &status_body)
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (code, body) = served
        .call("POST", "/openehr/v1/ehr/{ehr_id}/composition", &writer)
        .await;
    assert_eq!(code, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn a_refused_status_amendment_writes_nothing() {
    let served = Served::with_ehr_status(true);
    let (good, current) = served.current_status().await;
    let path = served.ehr_status();

    let stale = format!("{LIVE}::{SYSTEM}::9");
    let mut invalid = good.clone();
    invalid
        .as_object_mut()
        .expect("object")
        .remove("archetype_details");
    for (label, if_match, body, expected) in [
        (
            "no precondition",
            None,
            &good,
            StatusCode::PRECONDITION_REQUIRED,
        ),
        (
            "a stale precondition",
            Some(stale.as_str()),
            &good,
            StatusCode::PRECONDITION_FAILED,
        ),
        (
            "not an EHR_STATUS",
            Some(current.as_str()),
            &serde_json::json!({"name": 1}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "an invalid EHR_STATUS",
            Some(current.as_str()),
            &invalid,
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (code, text, _) = served.put_status(&path, if_match, body).await;
        assert_eq!(code, expected, "{label}: {text}");
    }
    assert_eq!(served.status_history().await.len(), 1);
    assert_eq!(served.current_status().await.1, current);

    let (code, text, _) = served
        .put_status(&format!("{NO_SUCH_EHR}/ehr_status"), Some(&current), &good)
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND, "{text}");

    // A record with no status: this route does not create the first one.
    let bare = Served::new();
    let (code, text, _) = bare
        .put_status(&bare.ehr_status(), Some(&current), &good)
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND, "{text}");
}

// --- db:PR12.18 (amended): access is what the issuer granted -----------------

impl Served {
    /// A token whose `openehr_grants` claim is `grants` (`Value::Null`: none).
    fn token_granting(&self, grants: &serde_json::Value) -> String {
        format!("Bearer {}", sign_with_grants(&self.pair, grants))
    }

    /// One request to `route` (a `route_classification` template), made
    /// concrete against this fixture, with a body the route accepts. The JSON
    /// extractor answers before the handler, so an empty body would test the
    /// extractor and not the grant check.
    async fn call(
        &self,
        method: &str,
        template: &str,
        authorization: &str,
    ) -> (StatusCode, String) {
        let ehr = self.ehr_id().to_owned();
        let path = template
            .replace("{ehr_id}", &ehr)
            .replace("{uid}", LIVE)
            .replace("{version_uid}", &format!("{LIVE}::{SYSTEM}::1"));
        let (uri, body, if_match): (String, Option<Vec<u8>>, Option<String>) =
            match (method, template) {
                ("POST", "/openehr/v1/ehr/{ehr_id}/contribution") => (
                    path,
                    Some(contribution_body(
                        "9F00A1B2-C3D4-4E5F-8091-A2B3C4D5E6F7",
                        committer("clinician-4417"),
                    )),
                    None,
                ),
                ("POST", "/openehr/v1/ehr/{ehr_id}/composition") => (
                    format!("{path}?contribution={CONTRIBUTION}"),
                    Some(serde_json::to_vec(&version(FRESH, 1, None, false)).expect("json")),
                    None,
                ),
                ("PUT", "/openehr/v1/ehr/{ehr_id}/composition/{uid}") => (
                    format!("{path}?contribution={CONTRIBUTION}"),
                    Some(serde_json::to_vec(&version(LIVE, 2, Some(1), false)).expect("json")),
                    Some(format!("{LIVE}::{SYSTEM}::1")),
                ),
                ("GET", "/openehr/v1/ehr/{ehr_id}/composition") => (
                    format!("{path}?archetype_id=openEHR-EHR-COMPOSITION.encounter.v1"),
                    None,
                    None,
                ),
                ("POST", "/openehr/v1/query/aql") => (
                    path,
                    Some(
                        serde_json::to_vec(&serde_json::json!({
                            "q": "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
                                  CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                            "query_parameters": {"ehrUid": ehr},
                        }))
                        .expect("json"),
                    ),
                    None,
                ),
                // Everything else takes no body. For `POST /ehr` that means the
                // server commits the default EHR_STATUS (S1.22).
                _ => (path, None, None),
            };
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, authorization);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(tag) = if_match {
            builder = builder.header("if-match", tag);
        }
        let (status, text, _) = self
            .send(
                builder
                    .body(Body::from(body.unwrap_or_default()))
                    .expect("request"),
            )
            .await;
        (status, text)
    }
}

/// Which action each route needs. Derived from `route_classification`, the
/// mounted-route list, so a route added there and not here fails this test
/// rather than going unchecked.
fn required_action(method: &str, template: &str) -> Option<&'static str> {
    match (method, template) {
        // Metadata carries no clinical content; DELETE is always 501 and reads
        // and writes nothing.
        ("GET", "/openehr/v1/metadata") | ("DELETE", _) => None,
        // A template is no record: a verified caller, and no grant (S1.27).
        ("GET", path) if path.contains("/definition/") => None,
        // Adding one needs a claim of its own and no grant (PR12.28), which
        // `a_template_is_added_only_as_the_claim_permits_and_only_once` tests.
        ("POST", path) if path.contains("/definition/") => None,
        ("GET", _) | ("POST", "/openehr/v1/query/aql") => Some("read"),
        // Mints an id no per-record grant can name (S1.22): "*" only.
        ("POST", "/openehr/v1/ehr") => Some("write-any"),
        ("POST" | "PUT", _) => Some("write"),
        other => panic!("no action decided for {other:?}"),
    }
}

#[tokio::test]
async fn every_clinical_route_refuses_what_the_grants_do_not_cover() {
    let served = Served::new();
    let ehr = served.ehr_id().to_owned();
    let none = served.token_granting(&serde_json::Value::Null);
    let elsewhere = served.token_granting(
        &serde_json::json!([{"ehr": "6BA7B810-9DAD-11D1-80B4-00C04FD430C8", "actions": ["read", "write"]}]),
    );
    let read_only = served.token_granting(&serde_json::json!([{"ehr": ehr, "actions": ["read"]}]));
    let write_only =
        served.token_granting(&serde_json::json!([{"ehr": ehr, "actions": ["write"]}]));
    let both =
        served.token_granting(&serde_json::json!([{"ehr": ehr, "actions": ["read", "write"]}]));

    let mut checked = 0;
    for (method, template, _) in route_classification() {
        let Some(action) = required_action(method, template) else {
            continue;
        };
        checked += 1;
        let any_writer =
            served.token_granting(&serde_json::json!([{"ehr": "*", "actions": ["write"]}]));
        let (wrong, other) = match action {
            "read" => (&write_only, &read_only),
            "write" => (&read_only, &write_only),
            // A per-record write grant, even on this record, does not cover
            // creating one whose id does not exist yet.
            _ => (&both, &any_writer),
        };
        for (label, token) in [
            ("no grants", &none),
            ("another EHR", &elsewhere),
            ("the other action", wrong),
        ] {
            let (status, body) = served.call(method, template, token).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{method} {template} with {label}: {body}"
            );
            assert!(!body.contains("Encounter"), "{method} {template}: {body}");
            // The refusal names the action that was missing.
            if matches!(action, "read" | "write") {
                assert!(
                    body.contains(&format!("grants no {action} on EHR")),
                    "{method} {template}: {body}"
                );
            }
        }
        // The right grant gets past the check: whatever the route then says,
        // it is not the grant refusal.
        let passing: Vec<&String> = if action == "write-any" {
            vec![other]
        } else {
            vec![other, &both]
        };
        for token in passing {
            let (status, body) = served.call(method, template, token).await;
            if token == other {
                continue;
            }
            assert_ne!(
                status,
                StatusCode::FORBIDDEN,
                "{method} {template} with its grant: {body}"
            );
        }
    }
    assert_eq!(
        checked, 22,
        "every clinical route in route_classification is checked"
    );
}

#[tokio::test]
async fn a_denial_is_the_same_for_a_record_that_exists_and_one_that_does_not() {
    // Checked before the store, so a 403 is not an oracle for which records
    // exist (`db:PR12.18`, the same concern as `db:H5.18`'s 404).
    let served = Served::new();
    let granted_elsewhere = served.token_granting(
        &serde_json::json!([{"ehr": "6BA7B810-9DAD-11D1-80B4-00C04FD430C8", "actions": ["read"]}]),
    );
    let existing = served
        .call(
            "GET",
            "/openehr/v1/ehr/{ehr_id}/composition/{uid}",
            &granted_elsewhere,
        )
        .await;
    let shape = |body: &str| {
        let v: serde_json::Value = serde_json::from_str(body).expect("problem json");
        (v["status"].clone(), v["title"].clone())
    };
    let (absent_status, absent_body, _) = served
        .send(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{}/composition/{ABSENT}",
                    served.ehr_id()
                ))
                .header(header::AUTHORIZATION, &granted_elsewhere)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(existing.0, StatusCode::FORBIDDEN);
    assert_eq!(absent_status, StatusCode::FORBIDDEN);
    assert_eq!(shape(&existing.1), shape(&absent_body));
}

#[tokio::test]
async fn a_denied_read_is_recorded_as_denied() {
    let path = temp_log("denied");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let none = served.token_granting(&serde_json::Value::Null);
    for (method, template) in [
        ("GET", "/openehr/v1/ehr/{ehr_id}"),
        ("GET", "/openehr/v1/ehr/{ehr_id}/composition/{uid}"),
        ("POST", "/openehr/v1/query/aql"),
    ] {
        let (status, _) = served.call(method, template, &none).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{template}");
    }
    let recorded = lines(&path);
    assert_eq!(recorded.len(), 3, "{recorded:?}");
    for record in &recorded {
        assert_eq!(record["outcome"], "denied", "{record}");
    }
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_malformed_grants_claim_invalidates_the_token() {
    // Not "no grants": a grant the service cannot read is not one it may
    // guess at, in either direction.
    let served = Served::new();
    let bad = served.token_granting(&serde_json::json!([{"ehr": "*", "actions": ["admin"]}]));
    let (status, body) = served.call("GET", "/openehr/v1/ehr/{ehr_id}", &bad).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

#[tokio::test]
async fn nothing_is_inferred_from_other_claims() {
    // A `roles` claim and a matching subject grant nothing (`db:PR12.18`).
    let served = Served::new();
    let mut claims = Claims::new().expect("claims");
    claims.subject(served.ehr_id()).expect("subject");
    claims
        .add_additional("roles", serde_json::json!(["admin", "clinician"]))
        .expect("claim");
    let token = format!(
        "Bearer {}",
        PublicToken::sign(
            &served.pair.secret,
            &claims.to_string().expect("claims JSON"),
            None,
            None
        )
        .expect("signs")
    );
    let (status, body) = served.call("GET", "/openehr/v1/ehr/{ehr_id}", &token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

// --- db:S1.22: the server creates the EHR and commits its first status -----

#[tokio::test]
async fn post_ehr_mints_the_record_and_commits_a_default_status_by_the_caller() {
    let served = Served::new();
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/ehr")
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let ehr: serde_json::Value = serde_json::from_str(&body).expect("json");
    let ehr_id = ehr["ehr_id"]["value"]
        .as_str()
        .expect("an ehr_id")
        .to_owned();

    // The status exists at once, committed by the verified caller.
    let (status, body, _) = served
        .get(&format!("/openehr/v1/ehr/{ehr_id}/ehr_status"))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let status: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(status["is_modifiable"], true);
    assert_eq!(status["is_queryable"], true);
    // The resource carries no audit (`db:S1.23`), so the committer is read
    // where it is stored (`db:PR12.25`).
    let store = served
        .ctx
        .shared_store
        .get::<SharedOpenehrStore>()
        .expect("store");
    let guard = store.lock().expect("lock");
    let ehr = guard
        .get_ehr(&ehr_id.parse().expect("id"))
        .expect("the record");
    let container = openehr_store::ehr_status_container(&ehr).expect("a status container");
    let row = guard.latest_version(&container).expect("its first version");
    assert!(
        row.audit_committer_json.contains("clinician-4417"),
        "the committer is the token subject: {}",
        row.audit_committer_json
    );
}

#[tokio::test]
async fn put_ehr_creates_the_named_record_once_with_the_status_supplied() {
    let served = Served::new();
    let id = "4B1D2C3E-5F60-4718-8293-A4B5C6D7E8F9";
    let supplied = serde_json::to_string(&conformance::sample_ehr_status(false)).expect("json");
    let put = |body: String| {
        Request::builder()
            .method("PUT")
            .uri(format!("/openehr/v1/ehr/{id}"))
            .header(header::AUTHORIZATION, &served.authorization)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .expect("request")
    };
    let response = served
        .router
        .clone()
        .oneshot(put(supplied.clone()))
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::CREATED);
    let location = response
        .headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert_eq!(location, format!("/openehr/v1/ehr/{id}"));

    let (_, body, _) = served
        .get(&format!("/openehr/v1/ehr/{id}/ehr_status"))
        .await;
    let status: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        status["is_modifiable"], false,
        "the supplied status, not the default: {status}"
    );

    // A second create of the same record conflicts.
    let (again, _, _) = served.send(put(supplied)).await;
    assert_eq!(again, StatusCode::CONFLICT);
}

#[tokio::test]
async fn an_unusable_status_is_refused_before_any_record_exists() {
    let served = Served::new();
    let id = "5C2E3D4F-6071-4829-93A4-B5C6D7E8F901";
    // Not an EHR_STATUS at all: 400. An EHR_STATUS the RM rejects: 422.
    let mut invalid = serde_json::to_value(conformance::sample_ehr_status(true)).expect("json");
    invalid["archetype_node_id"] = serde_json::json!("");
    for (body, want) in [
        ("{not json".to_owned(), StatusCode::BAD_REQUEST),
        (invalid.to_string(), StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (status, text, _) = served
            .send(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/openehr/v1/ehr/{id}"))
                    .header(header::AUTHORIZATION, &served.authorization)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body))
                    .expect("request"),
            )
            .await;
        assert_eq!(status, want, "{text}");
        let (absent, _, _) = served.get(&format!("/openehr/v1/ehr/{id}")).await;
        assert_eq!(
            absent,
            StatusCode::NOT_FOUND,
            "a refused create left a record"
        );
    }
}

// --- db:S1.23: ITS-REST routes answer with the resource -------------------

#[tokio::test]
async fn a_composition_read_answers_with_the_composition_and_names_its_version() {
    let served = Served::new();
    let response = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(served.composition(LIVE))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::OK);
    let header_of = |name| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let version = format!("{LIVE}::{SYSTEM}::1");
    assert_eq!(header_of(header::ETAG), format!("W/\"{version}\""));
    let location = header_of(header::LOCATION);
    assert_eq!(
        location,
        format!("/openehr/v1/ehr/{}/composition/{version}", served.ehr_id())
    );
    let body = to_bytes(response.into_body(), 1 << 20).await.expect("body");
    let composition: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(composition["_type"], "COMPOSITION", "{composition}");
    assert!(
        composition.get("chain_digest").is_none(),
        "no wrapper: {composition}"
    );

    // The Location it named can be read: a version id is a uid_based_id.
    let (status, again, _) = served.get(&location).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&again).expect("json"),
        composition
    );
}

#[tokio::test]
async fn a_deletion_read_by_its_version_id_is_gone() {
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "/openehr/v1/ehr/{}/composition/{GONE}::{SYSTEM}::2",
            served.ehr_id()
        ))
        .await;
    assert_eq!(status, StatusCode::GONE, "{body}");
    // The version before the deletion is still readable by its id.
    let (status, body, _) = served
        .get(&format!(
            "/openehr/v1/ehr/{}/composition/{GONE}::{SYSTEM}::1",
            served.ehr_id()
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_commit_answers_with_the_composition_it_committed() {
    let served = Served::new();
    let (status, body, etag) = served
        .send_json(
            "POST",
            &served.compositions(),
            &version(FRESH, 1, None, false),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let composition: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(composition["_type"], "COMPOSITION", "{composition}");
    assert_eq!(
        etag.as_deref(),
        Some(format!("W/\"{FRESH}::{SYSTEM}::1\"").as_str())
    );
}

// --- db:S1.24: the status's revision history carries its audit ------------

#[tokio::test]
async fn the_status_revision_history_names_who_committed_each_version() {
    let served = Served::new();
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/ehr")
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let ehr_id = serde_json::from_str::<serde_json::Value>(&body).expect("json")["ehr_id"]["value"]
        .as_str()
        .expect("an ehr_id")
        .to_owned();

    let (status, body, _) = served
        .get(&format!(
            "/openehr/v1/ehr/{ehr_id}/versioned_ehr_status/revision_history"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let history: serde_json::Value = serde_json::from_str(&body).expect("json");
    let items = history["items"].as_array().expect("items");
    assert_eq!(items.len(), 1, "{history}");
    let audit = &items[0]["audits"][0];
    assert!(
        audit["committer"].to_string().contains("clinician-4417"),
        "the verified caller committed it: {audit}"
    );
    assert_eq!(
        audit["change_type"]["defining_code"]["code_string"], "249",
        "creation: {audit}"
    );
    assert!(
        items[0]["version_id"]["value"]
            .as_str()
            .is_some_and(|v| v.ends_with("::openehr-axa.local::1")),
        "{history}"
    );
}

#[tokio::test]
async fn the_status_revision_history_is_oldest_first_and_scoped() {
    // Two versions committed directly, as `Served::with_ehr_status` does one.
    let served = Served::with_ehr_status(true);
    {
        let store = served
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("store");
        let mut guard = store.lock().expect("lock");
        let ehr = conformance::sample_ehr();
        guard
            .commit_ehr_status(
                ehr.ehr_id(),
                &openehr_store::conformance::in_contribution(
                    &conformance::sample_ehr_status_version(2, Some(1), 40, false),
                    CONTRIBUTION,
                ),
                CONTRIBUTION,
            )
            .expect("status v2");
    }
    let path = format!(
        "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
        served.ehr_id()
    );
    let (status, body, _) = served.get(&path).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let history: serde_json::Value = serde_json::from_str(&body).expect("json");
    let ids: Vec<String> = history["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| {
            i["version_id"]["value"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        ids,
        vec![
            conformance::status_version_uid(1),
            conformance::status_version_uid(2)
        ],
        "oldest first (db:H5.12)"
    );

    // A record naming another chart's status container reads none (db:H5.20).
    served.add_ehr_naming_status(SECOND_EHR, conformance::EHR_STATUS_RECORD);
    let (status, body, _) = served
        .get(&format!(
            "/openehr/v1/ehr/{SECOND_EHR}/versioned_ehr_status/revision_history"
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.contains("Dr A Nurse"), "{body}");
}

// --- refusals the other tests reach only on their success path -------------

#[tokio::test]
async fn a_status_revision_history_is_404_before_any_status_is_committed() {
    // The fixture commits compositions only. The history of a status that was
    // never committed is not an empty list: there is no status to have one.
    let served = Served::new();
    let (status, body, _) = served
        .get(&format!(
            "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
            served.ehr_id()
        ))
        .await;
    // The store refuses first (no such container), so the handler's own
    // empty-history refusal is reached only by a store that answers an empty
    // list instead; both are `404`.
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn a_version_naming_a_predecessor_is_an_update_and_cannot_be_posted() {
    let served = Served::new();
    let (status, body, _) = served
        .send_json(
            "POST",
            &served.compositions(),
            &version(LIVE, 2, Some(1), false),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body.contains("If-Match"),
        "says what to send instead: {body}"
    );
    // Nothing was committed: version 1 is still the current one.
    let (_, _, etag) = served.get(&served.composition(LIVE)).await;
    assert_eq!(
        etag.as_deref(),
        Some(format!("W/\"{LIVE}::{SYSTEM}::1\"").as_str())
    );
}

#[tokio::test]
async fn a_malformed_identifier_on_the_ehr_and_status_routes_is_400() {
    let served = Served::new();
    let (status, _, _) = served.get("/openehr/v1/ehr/two%20words").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "GET /ehr");
    let (status, _, _) = served
        .send(
            Request::builder()
                .method("PUT")
                .uri("/openehr/v1/ehr/two%20words")
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "PUT /ehr");
    let (status, _, _) = served
        .get(&format!("{}/not-a-version-uid", served.ehr_status()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "status vread");
}

#[tokio::test]
async fn an_if_match_that_is_not_visible_ascii_is_400() {
    let served = Served::new();
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("PUT")
                .uri(served.composition(LIVE) + &format!("?contribution={CONTRIBUTION}"))
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .header(
                    header::IF_MATCH,
                    HeaderValue::from_bytes(b"W/\"\xff\"").expect("a header value"),
                )
                .body(Body::from(
                    serde_json::to_vec(&version(LIVE, 2, Some(1), false)).expect("json"),
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("If-Match"), "{body}");
}

// --- a stored row that does not decode is a 500, never a guess (`db:D-28`) ---

impl Served {
    /// Rewrites stored rows behind the store's back, as damage or a bad restore
    /// would. Nothing in the service can write these values: the append-only
    /// trigger is dropped first, as `openehr-sqlite/tests/faults.rs` does,
    /// because someone with file access is not stopped by it either.
    fn damage(&self, statement: &str) {
        let store = self
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("the fixture installs a store");
        let guard = store.lock().expect("lock");
        guard
            .connection()
            .execute_batch("DROP TRIGGER IF EXISTS trg_openehr_version_no_update;")
            .expect("drops the guard");
        let changed = guard
            .connection()
            .execute(statement, [])
            .expect("the statement runs");
        assert!(changed > 0, "{statement} changed nothing");
    }

    fn revision_history(&self) -> String {
        format!(
            "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
            self.ehr_id
        )
    }
}

#[tokio::test]
async fn a_stored_committer_that_does_not_decode_is_500_and_quotes_nothing() {
    let path = temp_log("unreadable-committer");
    let served = Served::build(AccessLog::at(&path).expect("log"), Some(true));
    let composition = served.composition(LIVE);
    let routes = [
        format!("{composition}/version/{LIVE}::{SYSTEM}::1"),
        format!("{composition}/_history"),
        served.revision_history(),
    ];
    let damaged_values = [
        "{}",
        "[]",
        "null",
        r#"{"name":"secret"}"#,
        r#"{"_type":null}"#,
        r#"{"_type":"secret"}"#,
        r#"{"_type":"PARTY_RELATED","relationship":"secret"}"#,
        r#"{"_type":"PARTY_SELF","_type":"PARTY_IDENTIFIED","name":"secret"}"#,
        r#"{"secret":1"#,
    ];
    for damaged in damaged_values {
        served.damage(&format!(
            "UPDATE openehr_version SET audit_committer_json = '{damaged}'"
        ));
        for route in &routes {
            let (status, body, _) = served.get(route).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{route}: {body}");
            assert!(body.contains("committer"), "{route}: {body}");
            assert!(!body.contains("secret"), "{route}: {body}");
        }
    }
    let records = lines(&path);
    assert_eq!(records.len(), damaged_values.len() * routes.len());
    assert!(records.iter().all(|record| record["outcome"] == "error"));
    std::fs::remove_file(path).expect("remove test log");
}

#[tokio::test]
async fn a_stored_committer_keeps_its_explicit_party_class() {
    use openehr::rm::common::{PartyProxy, PartyRelated, PartySelf};
    use openehr::terminology::subject_relationship;

    let served = Served::with_ehr_status(true);
    let version = format!("{}/version/{LIVE}::{SYSTEM}::1", served.composition(LIVE));
    let related = PartyRelated::new(
        PartyIdentified::named("Parent").expect("name"),
        subject_relationship::MOTHER,
    )
    .expect("relationship");
    for party in [
        PartyProxy::from(PartySelf::anonymous()),
        committer("clinician-1"),
        related.into(),
    ] {
        let expected = serde_json::to_value(party).expect("canonical party");
        let mut stored = expected.clone();
        stored["additional_attribute"] = serde_json::json!("extension");
        served.damage(&format!(
            "UPDATE openehr_version SET audit_committer_json = '{stored}'"
        ));

        let (status, body, _) = served.get(&version).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let view: serde_json::Value = serde_json::from_str(&body).expect("version view");
        assert_eq!(view["committer"], stored);

        let (status, body, _) = served.get(&served.revision_history()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let history: serde_json::Value = serde_json::from_str(&body).expect("revision history");
        assert_eq!(history["items"][0]["audits"][0]["committer"], expected);
    }
}

#[tokio::test]
async fn a_status_revision_history_carries_a_stored_description() {
    let served = Served::with_ehr_status(true);
    served.damage(
        "UPDATE openehr_version SET audit_description = 'status set at registration' \
         WHERE versioned_object_uid IN \
           (SELECT versioned_object_uid FROM openehr_version WHERE data_json LIKE '%EHR_STATUS%')",
    );
    let (status, body, _) = served.get(&served.revision_history()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let history: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        history["items"][0]["audits"][0]["description"]["value"], "status set at registration",
        "{history}"
    );
}

#[tokio::test]
async fn a_status_revision_history_over_a_damaged_row_is_500_not_a_partial_list() {
    for (column, value) in [
        // An empty array used to attribute the change to the patient (lib:A-87).
        ("audit_committer_json", "'[]'"),
        ("audit_committer_json", "'\"x\"'"),
        ("audit_time_committed_text", "'not a time'"),
        ("audit_change_type_code", "''"),
    ] {
        let served = Served::with_ehr_status(true);
        served.damage(&format!(
            "UPDATE openehr_version SET {column} = {value} \
             WHERE data_json LIKE '%EHR_STATUS%'"
        ));
        let (status, body, _) = served.get(&served.revision_history()).await;
        assert_eq!(
            status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{column}: {body}"
        );
        assert!(body.contains("could not be read"), "{column}: {body}");
    }
}

#[tokio::test]
async fn an_ehr_whose_initial_status_cannot_be_committed_is_not_left_behind() {
    // ITS-REST creates the EHR and its first EHR_STATUS together (`db:S1.22`).
    // If the second write fails, the first must not survive it: an EHR with no
    // status is a record `GET …/ehr_status` cannot read and `PUT` cannot fix.
    let served = Served::new();
    {
        let store = served
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("store");
        store
            .lock()
            .expect("lock")
            .connection()
            .execute_batch(
                "CREATE TRIGGER fault_contribution BEFORE INSERT ON openehr_contribution \
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;",
            )
            .expect("trigger");
    }
    let path = format!("/openehr/v1/ehr/{FRESH}");
    let (status, body, _) = served
        .send(
            Request::builder()
                .method("PUT")
                .uri(&path)
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    // An engine failure, so a `5xx`: not a `409` naming a duplicate that
    // does not exist (`db:D-33`'s aside).
    assert!(status.is_server_error(), "{status}: {body}");
    let (after, body, _) = served.get(&path).await;
    assert_eq!(
        after,
        StatusCode::NOT_FOUND,
        "a partial EHR was left: {body}"
    );
}

#[tokio::test]
async fn a_status_version_with_no_stored_content_is_410_not_an_empty_status() {
    // A status is never deleted through this service, so only damage reaches
    // a status row without content. It answers as a deletion does, and never
    // as `null` or a default `EHR_STATUS` (`db:D-28`).
    let served = Served::with_ehr_status(true);
    served
        .damage("UPDATE openehr_version SET data_json = NULL WHERE data_json LIKE '%EHR_STATUS%'");
    let (status, body, _) = served.get(&served.ehr_status()).await;
    assert_eq!(status, StatusCode::GONE, "{body}");
    assert!(body.contains("carries no content"), "{body}");
}

#[tokio::test]
async fn a_malformed_composition_version_uid_is_400() {
    let served = Served::new();
    let (status, _, _) = served
        .get(&format!(
            "{}/version/not-a-version-uid",
            served.composition(LIVE)
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

// --- a request that needs no store does not wait for one that does ---------

/// `db:O10.21` (`db:D-34`). Handlers do store work synchronously under one
/// `std::sync::Mutex`. A handler that waited for it blocked its runtime
/// worker, so with every worker waiting, `/metadata` (no store) could not be
/// scheduled at all: measured at 1.7–1.9 s late under 16 clients
/// (`examples/contention.rs`). The lock is now waited for in
/// `block_in_place`.
///
/// One worker makes it deterministic. The store lock is held on another thread,
/// a store request is sent and must wait, and `/metadata` must still answer.
/// The bound is liveness, not speed (`W0.35`). Before the fix the one worker
/// was stuck in the store request and `/metadata` never ran.
#[test]
fn metadata_answers_while_a_store_request_waits_for_the_lock() {
    let served = Served::new();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let store = served
        .ctx
        .shared_store
        .get::<SharedOpenehrStore>()
        .expect("store");
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _guard = store.lock().expect("lock");
        held_tx.send(()).expect("signal");
        let _ = release_rx.recv_timeout(std::time::Duration::from_secs(15));
    });
    held_rx.recv().expect("the lock is held");

    runtime.block_on(async {
        let waiting = {
            let path = served.composition(LIVE);
            let authorization = served.authorization.clone();
            let router = served.router.clone();
            tokio::spawn(async move {
                router
                    .oneshot(
                        Request::builder()
                            .uri(path)
                            .header(header::AUTHORIZATION, authorization)
                            .body(Body::empty())
                            .expect("request"),
                    )
                    .await
                    .expect("infallible")
                    .status()
            })
        };
        // Let the store request reach the lock first.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        // On the runtime, as a server's requests are: `block_on` itself runs on
        // this thread, not the worker, and would answer regardless.
        let metadata = {
            let router = served.router.clone();
            tokio::spawn(async move {
                router
                    .oneshot(
                        Request::builder()
                            .uri("/openehr/v1/metadata")
                            .body(Body::empty())
                            .expect("request"),
                    )
                    .await
                    .expect("infallible")
                    .status()
            })
        };
        let metadata = tokio::time::timeout(std::time::Duration::from_secs(10), metadata)
            .await
            .expect("/metadata must answer while a store request waits for the lock")
            .expect("task");
        assert_eq!(metadata, StatusCode::OK);
        // `/metadata` must have answered *before* the lock was released. On
        // the old code it cannot: the one worker is blocked, and so is the
        // runtime's timer, so the timeout above never fires either. Both wait
        // for the holder's own fallback, and the store request has answered
        // by the time `/metadata` does.
        assert!(
            !waiting.is_finished(),
            "/metadata answered only after the store request: it waited for the store"
        );

        release_tx.send(()).expect("release");
        assert_eq!(waiting.await.expect("task"), StatusCode::OK);
    });
    holder.join().expect("holder");
}

#[tokio::test]
async fn an_unauthorized_read_refuses_without_waiting_for_the_store_lock() {
    let path = temp_log("unauth-no-lock");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));
    let denied_token = served.token_granting(&serde_json::json!([]));

    // Hold the store mutex on a background thread across the unauthorized
    // reads: none of them may touch or wait on the store lock.
    let store = served
        .ctx
        .shared_store
        .get::<SharedOpenehrStore>()
        .expect("store");
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _guard = store.lock().expect("lock");
        held_tx.send(()).expect("signal");
        let _ = release_rx.recv_timeout(std::time::Duration::from_secs(15));
    });
    held_rx.recv().expect("the lock is held");

    for uri in [
        served.composition(LIVE),
        "/openehr/v1/ehr/two%20words".to_owned(),
    ] {
        let response = served
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header(header::AUTHORIZATION, &denied_token)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri}");
    }

    let aql = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &denied_token)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"q":"SELECT FROM WHERE"}"#))
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(aql.status(), StatusCode::FORBIDDEN);

    // An authorised malformed `ehr_id` still answers 400 and records `refused`,
    // also without waiting on the store lock.
    let bad_id = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/openehr/v1/ehr/two%20words")
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(bad_id.status(), StatusCode::BAD_REQUEST);

    release_tx.send(()).expect("release");
    holder.join().expect("holder");

    let entries = lines(&path);
    assert_eq!(entries.len(), 4, "{entries:?}");
    assert_eq!(entries[0]["outcome"], "denied");
    assert_eq!(entries[1]["outcome"], "denied");
    assert_eq!(entries[2]["outcome"], "denied");
    assert_eq!(entries[3]["outcome"], "refused");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn outcome_of_logs_server_errors_as_error() {
    use openehr_axa::controllers::outcome_of;
    use openehr_store::StoreError;

    assert_eq!(outcome_of::<()>(&Ok(())), "ok");
    assert_eq!(
        outcome_of::<()>(&Err(StoreError::NotFound {
            kind: "ehr",
            id: "x".to_owned(),
        })),
        "not_found"
    );
    assert_eq!(
        outcome_of::<()>(&Err(StoreError::Engine {
            engine: "sqlite",
            message: "busy".to_owned(),
        })),
        "error"
    );
    assert_eq!(
        outcome_of::<()>(&Err(StoreError::SchemaVersionMismatch {
            found: 5,
            expected: 6,
        })),
        "error"
    );
    assert_eq!(
        outcome_of::<()>(&Err(StoreError::AqlUnsupported("bad".to_owned()))),
        "refused"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn composition_update_without_preceding_uid_and_ehr_status_edge_cases_answer_cleanly() {
    use openehr::rm::ehr::Ehr;

    let served = Served::new();

    // PUT with a matching If-Match but no preceding_version_uid is rejected with 400 naming "absent".
    let no_pred = version(LIVE, 1, None, false);
    let response = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!(
                    "/openehr/v1/ehr/{}/composition/{LIVE}?contribution={CONTRIBUTION}",
                    served.ehr_id
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::IF_MATCH, format!("W/\"{LIVE}::{SYSTEM}::1\""))
                .body(Body::from(serde_json::to_vec(&no_pred).expect("json")))
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = String::from_utf8(
        to_bytes(response.into_body(), 8192)
            .await
            .expect("body")
            .to_vec(),
    )
    .expect("utf8");
    assert!(body.contains("absent"), "{body}");

    // Reading a nonexistent version_uid via /composition/{version_uid} answers 404.
    let missing_v = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{}/composition/{ABSENT}::{SYSTEM}::1",
                    served.ehr_id
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(missing_v.status(), StatusCode::NOT_FOUND);

    // Revision history of a nonexistent EHR answers 404.
    let missing_ehr_hist = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{ABSENT}/versioned_ehr_status/revision_history"
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(missing_ehr_hist.status(), StatusCode::NOT_FOUND);

    // Revision history of an EHR with 0 committed EHR_STATUS versions answers 404.
    let empty_hist = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
                    served.ehr_id
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(empty_hist.status(), StatusCode::NOT_FOUND);

    // Revision history of an EHR whose EHR_STATUS container exists with 0 versions
    // answers 404 naming "has no EHR_STATUS version".
    let db_path = temp_log("empty-status-container");
    let mut file_store = SqliteStore::open(&db_path).expect("open");
    file_store.install().expect("install");
    let sample = conformance::sample_ehr();
    file_store.create_ehr(&sample).expect("create ehr");
    drop(file_store);
    {
        let conn = openehr_sqlite::rusqlite::Connection::open(&db_path).expect("conn");
        conn.execute(
            "INSERT INTO openehr_versioned_object \
             (uid, ehr_id, rm_type, time_created_text, time_created_utc) \
             VALUES (?1, ?2, 'EHR_STATUS', '2026-08-01T09:00:00Z', 1785574800)",
            openehr_sqlite::rusqlite::params![
                conformance::EHR_STATUS_RECORD,
                sample.ehr_id().to_string(),
            ],
        )
        .expect("insert empty status container");
    }
    let reopened = SqliteStore::open(&db_path).expect("reopen");
    let empty_ctx = axa::AppContext::for_test(()).expect("ctx");
    empty_ctx
        .shared_store
        .insert::<SharedOpenehrStore>(Arc::new(Mutex::new(reopened)));
    empty_ctx.shared_store.insert::<SharedVerifier>(Arc::new(
        PasetoVerifier::new(&served.paserk, None, None, None).expect("verifier"),
    ));
    empty_ctx
        .shared_store
        .insert::<SharedAccessLog>(Arc::new(AccessLog::off()));
    let empty_router = openehr_axa::app::routes()
        .into_app(empty_ctx)
        .expect("router");
    let empty_container_hist = empty_router
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/openehr/v1/ehr/{}/versioned_ehr_status/revision_history",
                    sample.ehr_id()
                ))
                .header(header::AUTHORIZATION, &served.authorization)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(empty_container_hist.status(), StatusCode::NOT_FOUND);
    let empty_body = String::from_utf8(
        to_bytes(empty_container_hist.into_body(), 8192)
            .await
            .expect("body")
            .to_vec(),
    )
    .expect("utf8");
    assert!(
        empty_body.contains("has no EHR_STATUS version"),
        "{empty_body}"
    );
    let _ = std::fs::remove_file(&db_path);

    // An EHR whose ehr_status reference names a container nothing was committed
    // to answers 404 on both ehr_status and revision_history. This seeded a
    // GenericId until `db:H5.24` refused one; it read back as this anyway.
    let generic_ehr_id =
        HierObjectId::from_uid_str("AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE").expect("uid");
    let generic_ehr = Ehr::new(
        HierObjectId::from_uid_str(SYSTEM).expect("system"),
        generic_ehr_id.clone(),
        ObjectRef::new(
            "local",
            "VERSIONED_EHR_STATUS",
            ObjectId::HierObjectId(HierObjectId::from_uid_str("legacy-status").expect("uid")),
        )
        .expect("ref"),
        ObjectRef::new(
            "local",
            "VERSIONED_EHR_ACCESS",
            ObjectId::HierObjectId(
                HierObjectId::from_uid_str("BBBBBBBB-CCCC-4DDD-8EEE-FFFFFFFFFFFF").expect("uid"),
            ),
        )
        .expect("ref"),
        DvDateTime::new("2026-08-01T09:00:00Z").expect("time"),
    )
    .expect("ehr");
    {
        let handle = served
            .ctx
            .shared_store
            .get::<SharedOpenehrStore>()
            .expect("store");
        let mut guard = handle.lock().expect("lock");
        guard.create_ehr(&generic_ehr).expect("create ehr");
    }
    for uri in [
        format!("/openehr/v1/ehr/{generic_ehr_id}/ehr_status"),
        format!("/openehr/v1/ehr/{generic_ehr_id}/versioned_ehr_status/revision_history"),
    ] {
        let resp = served
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header(header::AUTHORIZATION, &served.authorization)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("infallible");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn an_unscoped_aql_query_is_recorded_under_the_unscoped_placeholder() {
    let path = temp_log("unscoped-aql");
    let served = Served::with_log(AccessLog::at(&path).expect("log"));

    let response = served
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"q":"SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c"}"#,
                ))
                .expect("request"),
        )
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let entries = lines(&path);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0]["ehr"], "(unscoped)");
    assert_eq!(entries[0]["outcome"], "refused");
    let _ = std::fs::remove_file(&path);
}

/// `LIVE`'s second version, whose one entry is about the patient's mother.
fn family_history_amendment() -> Version<Composition> {
    use openehr::rm::common::{Archetyped, LocatableAttrs, PartyRelated};
    use openehr::rm::data_structures::{Element, ItemSingle};
    use openehr::rm::data_types::{CodePhrase, DataValue, DvText};
    use openehr::rm::ehr::{ContentItem, EntryAttrs, Evaluation};
    use openehr::terminology::subject_relationship;

    let archetype = "openEHR-EHR-EVALUATION.family_history.v1";
    let at = |name: &str, node: &str| LocatableAttrs::named(name, node).expect("attrs");
    let mother = PartyRelated::new(
        PartyIdentified::named("Mother-Canary").expect("name"),
        subject_relationship::MOTHER,
    )
    .expect("relationship");
    let evaluation = Evaluation::new(
        at("Family history", archetype)
            .with_archetype_details(Archetyped::new(archetype, "1.1.0").expect("archetyped")),
        EntryAttrs::about(
            CodePhrase::new("ISO_639-1", "en").expect("language"),
            CodePhrase::new("IANA_character-sets", "UTF-8").expect("encoding"),
            mother.into(),
        ),
        ItemSingle::new(
            at("data", "at0001"),
            Element::new(
                at("Condition", "at0002"),
                DataValue::Text(DvText::new("Breast carcinoma").expect("text")),
            ),
        )
        .into(),
    );
    let mut json = serde_json::to_value(version(LIVE, 2, Some(1), false)).expect("json");
    json["data"]["content"] =
        serde_json::to_value([ContentItem::from(evaluation)]).expect("content");
    serde_json::from_value(json).expect("deserialise")
}

/// `db:D-19`'s last acceptance case. Whose chart an entry is on and whom it is
/// about are different questions: a family-history entry names a relative as its
/// subject, and scoping must neither refuse it nor treat it as that person's.
#[tokio::test]
async fn an_entry_about_a_relative_is_read_from_the_patients_chart_and_no_other() {
    let served = Served::new();
    served.add_ehr_naming_status(SECOND_EHR, "77777777-3333-4444-5555-666666666666");
    let (status, body, _) = served
        .send_json(
            "PUT",
            &format!("{}?contribution={CONTRIBUTION}", served.composition(LIVE)),
            &family_history_amendment(),
            Some(("if-match", &format!("{LIVE}::{SYSTEM}::1"))),
        )
        .await;
    assert!(status.is_success(), "{status}: {body}");

    let tails = [
        format!("/composition/{LIVE}"),
        format!("/composition/{LIVE}/version/{LIVE}::{SYSTEM}::2"),
    ];
    for tail in &tails {
        let own = format!("/openehr/v1/ehr/{}{tail}", served.ehr_id);
        let (status, body, _) = served.get(&own).await;
        assert_eq!(status, StatusCode::OK, "{tail}: {body}");
        for expected in ["PARTY_RELATED", "Mother-Canary", "Breast carcinoma"] {
            assert!(body.contains(expected), "{tail} lacks {expected}: {body}");
        }

        let other = format!("/openehr/v1/ehr/{SECOND_EHR}{tail}");
        let (status, body, _) = served.get(&other).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{tail}: {body}");
        assert!(!body.contains("Mother-Canary"), "{tail}: {body}");
    }
}

/// `db:M3.38`, `db:D-44`: a body that does not deserialize is refused without
/// quoting it. `axum::Json`'s own rejection text is `serde_json`'s, which
/// quotes the value it could not read; the three routes taking `Json<T>`
/// answer with a fixed problem document instead. Checked by hand on
/// 2026-12-14 and pinned here, because the behaviour belongs to the
/// framework's error handling and a dependency update could change it.
#[tokio::test]
async fn a_body_that_does_not_deserialize_is_refused_without_quoting_it() {
    let served = Served::new();
    let secret = "Mrs Smith, HIV positive";
    let (contribution, text, _) = served
        .post_contribution(format!(r#"{{"uid":"{secret}"}}"#).into_bytes())
        .await;
    assert_eq!(contribution, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(!text.contains("Mrs Smith"), "{text}");
    let (query, text, _) = post_json(
        &served,
        "/openehr/v1/query/aql",
        &serde_json::json!({"q": 42, "offset": secret}),
    )
    .await;
    assert_eq!(query, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(!text.contains("Mrs Smith"), "{text}");
    let (composition, text, _) = post_json(
        &served,
        &format!("/openehr/v1/ehr/{}/composition", served.ehr_id()),
        &serde_json::json!({"_type": "ORIGINAL_VERSION", "uid": {"value": secret}}),
    )
    .await;
    assert!(composition.is_client_error(), "{composition} {text}");
    assert!(!text.contains("Mrs Smith"), "{text}");
}

// --- templates (`db:S1.26`, `db:H5.26`) -----------------------------------

/// `version(container, …)`, named as `conformance::sample_composition` names it
/// and naming `template`.
fn version_of_template(n: u32, preceding: Option<u32>, template: &str) -> Version<Composition> {
    let mut json = serde_json::to_value(version(FRESH, n, preceding, false)).expect("json");
    json["data"]["archetype_details"]["template_id"] = serde_json::json!({"value": template});
    serde_json::from_value(json).expect("version")
}

fn hold(served: &Served, sources: &[String]) {
    let mut templates = openehr_axa::templates::HeldTemplates::default();
    for source in sources {
        let file = openehr_axa::templates::TemplateFile {
            source: source.clone(),
            modified: time::OffsetDateTime::UNIX_EPOCH,
        };
        templates.add(file).expect("template");
    }
    served
        .ctx
        .shared_store
        .insert::<openehr_axa::templates::SharedTemplates>(Arc::new(std::sync::RwLock::new(
            templates,
        )));
}

#[tokio::test]
async fn a_composition_its_template_refuses_is_422_and_writes_nothing() {
    let served = Served::new();
    let metadata = served.get("/openehr/v1/metadata").await.1;
    assert!(
        metadata.contains("\"checks_templates\":false"),
        "{metadata}"
    );
    assert!(metadata.contains("\"template validation\""), "{metadata}");
    assert!(metadata.contains("\"template upload"), "{metadata}");
    hold(
        &served,
        &[
            conformance::sample_template("first", "Encounter 1"),
            conformance::sample_template("other", "Something else"),
        ],
    );
    let metadata = served.get("/openehr/v1/metadata").await.1;
    assert!(metadata.contains("\"checks_templates\":true"), "{metadata}");
    assert!(!metadata.contains("\"template validation\""), "{metadata}");
    assert!(!metadata.contains("\"template upload"), "{metadata}");
    assert!(metadata.contains("\"GDPR Art. 17 erasure\""), "{metadata}");

    let path = served.compositions();
    for (template, reason) in [
        (None, "names no template"),
        (Some("absent"), "not held here"),
        (
            Some("other"),
            "breaks template `other`: C_STRING at /name/value",
        ),
    ] {
        let body = template.map_or_else(
            || version(FRESH, 1, None, false),
            |template| version_of_template(1, None, template),
        );
        let (status, text, _) = served.send_json("POST", &path, &body, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
        assert!(text.contains(reason), "{text}");
        assert!(!text.contains("Encounter 1"), "{text}");
    }
    let (absent, _, _) = served.get(&served.composition(FRESH)).await;
    assert_eq!(absent, StatusCode::NOT_FOUND);

    let admitted = version_of_template(1, None, "first");
    let (status, text, _) = served.send_json("POST", &path, &admitted, None).await;
    assert_eq!(status, StatusCode::CREATED, "{text}");

    // An update is held to its template too, and a deletion has none.
    let put = format!("{}?contribution={CONTRIBUTION}", served.composition(FRESH));
    let current = format!("{FRESH}::{SYSTEM}::1");
    let renamed = version_of_template(2, Some(1), "first");
    let if_match = Some(("if-match", current.as_str()));
    let (status, text, _) = served.send_json("PUT", &put, &renamed, if_match).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    let deletion = version(FRESH, 2, Some(1), true);
    let (status, text, _) = served.send_json("PUT", &put, &deletion, if_match).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

/// `COMPOSITION` has no `offset`, so a constraint on it is not decided.
#[tokio::test]
async fn a_commit_says_how_many_constraints_were_not_decided() {
    let served = Served::new();
    let whole = conformance::sample_template("whole", "Encounter 1");
    let part = conformance::sample_template("part", "x").replace(">name<", ">offset<");
    hold(&served, &[whole, part]);
    let put = format!("{}?contribution={CONTRIBUTION}", served.composition(FRESH));
    let first = format!("{FRESH}::{SYSTEM}::1");
    let second = format!("{FRESH}::{SYSTEM}::2");
    for (method, path, (n, preceding, template), if_match, status, unchecked) in [
        (
            "POST",
            &served.compositions(),
            (1, None, "whole"),
            None,
            201,
            None,
        ),
        (
            "PUT",
            &put,
            (2, Some(1), "part"),
            Some(&first),
            200,
            Some("1"),
        ),
        (
            "PUT",
            &put,
            (3, Some(2), "part"),
            Some(&second),
            200,
            Some("1"),
        ),
    ] {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, &served.authorization)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(version) = if_match {
            request = request.header(header::IF_MATCH, version);
        }
        let body = version_of_template(n, preceding, template);
        let body = Body::from(serde_json::to_vec(&body).expect("json"));
        let response = served
            .router
            .clone()
            .oneshot(request.body(body).expect("request"))
            .await
            .expect("infallible");
        assert_eq!(response.status().as_u16(), status);
        let said = response.headers().get("openehr-unchecked-constraints");
        assert_eq!(said.map(|value| value.to_str().expect("ascii")), unchecked);
    }
}

// --- a body that cannot be read (`db:PR12.27`) -----------------------------

#[tokio::test]
async fn a_body_that_cannot_be_read_is_answered_with_where_and_why() {
    let served = Served::new();
    let secret = "Mrs Smith, HIV positive";
    let etag = format!("\"{FRESH}::{SYSTEM}::1\"");
    let (compositions, composition) = (served.compositions(), served.composition(FRESH));
    let update = format!("{composition}?contribution={CONTRIBUTION}");
    let contributions = format!("/openehr/v1/ehr/{}/contribution", served.ehr_id());
    let status = served.ehr_status();
    let typed = StatusCode::UNPROCESSABLE_ENTITY;
    for (method, path, misfit) in [
        ("POST", compositions.as_str(), typed),
        ("PUT", update.as_str(), typed),
        ("POST", contributions.as_str(), typed),
        ("POST", "/openehr/v1/query/aql", typed),
        ("POST", "/openehr/v1/ehr", StatusCode::BAD_REQUEST),
        ("PUT", status.as_str(), StatusCode::BAD_REQUEST),
    ] {
        for (body, expected, reason) in [
            (
                format!("{{\n\"note\":\"{secret}\"}}"),
                misfit,
                "is missing) at line 2 column",
            ),
            (
                format!("{{\"note\":\"{secret}\" 1"),
                StatusCode::BAD_REQUEST,
                "malformed JSON at line 1 column",
            ),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::IF_MATCH, &etag)
                .body(Body::from(body))
                .expect("request");
            let (status, text, _) = served.send(request).await;
            assert_eq!(status, expected, "{method} {path}: {text}");
            assert!(text.contains(reason), "{method} {path}: {text}");
            assert!(!text.contains("Mrs Smith"), "{method} {path}: {text}");
        }
    }
}

/// What `axum::Json` refuses for another reason is refused with its own words.
#[tokio::test]
async fn a_body_of_another_type_or_too_large_is_refused_as_before() {
    let served = Served::new();
    let send = |kind: &'static str, body: Vec<u8>| {
        served.send(
            Request::builder()
                .method("POST")
                .uri("/openehr/v1/query/aql")
                .header(header::AUTHORIZATION, &served.authorization)
                .header(header::CONTENT_TYPE, kind)
                .body(Body::from(body))
                .expect("request"),
        )
    };
    let (status, text, _) = send("text/plain", b"{}".to_vec()).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{text}");
    assert!(text.contains("application/json"), "{text}");
    let (status, text, _) = send("application/json", vec![b' '; 9 << 20]).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
}

// --- reading the templates (`db:S1.27`) -------------------------------------

const TEMPLATES: &str = "/openehr/v1/definition/template/adl1.4";

#[tokio::test]
async fn the_templates_held_are_listed_with_filters() {
    let served = Served::new();
    let (status, body, _) = served.get(TEMPLATES).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "[]"));

    let named = |id: &str| conformance::sample_template(id, "x");
    let unnamed = named("Discharge").replace("<concept>c</concept>", "");
    hold(
        &served,
        &[named("Vital Signs"), named("Vital Status"), unnamed],
    );
    let (status, body, _) = served.get(TEMPLATES).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let all: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        all[1],
        serde_json::json!({
            "template_id": "Vital Signs",
            "concept": "c",
            "archetype_id": "openEHR-EHR-COMPOSITION.encounter.v1",
            "created_timestamp": "1970-01-01T00:00:00Z",
        })
    );
    assert_eq!(all[0]["concept"], "");

    for (query, expected) in [
        ("", vec!["Discharge", "Vital Signs", "Vital Status"]),
        ("?template_id=vital*", vec!["Vital Signs", "Vital Status"]),
        ("?concept=c&template_id=*signs", vec!["Vital Signs"]),
        ("?concept=d*", vec![]),
        ("?offset=1&fetch=1", vec!["Vital Signs"]),
        ("?fetch=0", vec![]),
        ("?offset=9", vec![]),
    ] {
        let (status, body, _) = served.get(&format!("{TEMPLATES}{query}")).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        let list: Vec<serde_json::Value> = serde_json::from_str(&body).expect("json");
        let ids: Vec<_> = list.iter().map(|one| &one["template_id"]).collect();
        assert_eq!(ids, expected, "{query}");
    }
    for query in ["version=1.*", "fetch=-1", "fetch=1&fetch=2", "secret=1"] {
        let (status, body, _) = served.get(&format!("{TEMPLATES}?{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {body}");
        assert!(
            body.contains("template_id, concept, offset and fetch"),
            "{body}"
        );
        assert!(!body.contains("secret"), "{body}");
    }
}

#[tokio::test]
async fn a_template_is_served_as_it_was_read() {
    let served = Served::new();
    let path = format!("{TEMPLATES}/Vital%20Signs");
    assert_eq!(served.get(&path).await.0, StatusCode::NOT_FOUND);
    let source = conformance::sample_template("Vital Signs", "x");
    hold(&served, std::slice::from_ref(&source));
    let absent = format!("{TEMPLATES}/Vital");
    assert_eq!(served.get(&absent).await.0, StatusCode::NOT_FOUND);

    for (accept, expected) in [
        (None, 200),
        (Some("application/xml"), 200),
        (Some("application/json, Text/XML;q=0.5"), 200),
        (Some("*/*"), 200),
        (Some("application/json"), 406),
        (Some("application/openehr.wt+json"), 406),
    ] {
        let mut request = Request::builder()
            .uri(&path)
            .header(header::AUTHORIZATION, &served.authorization);
        if let Some(accept) = accept {
            request = request.header(header::ACCEPT, accept);
        }
        let request = request.body(Body::empty()).expect("request");
        let response = served
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("infallible");
        assert_eq!(response.status().as_u16(), expected, "{accept:?}");
        if expected != 200 {
            continue;
        }
        let headers = response.headers().clone();
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "application/xml; charset=utf-8"
        );
        // A digest: 64 hexadecimal digits, in `W/"…"`.
        assert_eq!(headers[header::ETAG].len(), 64 + 4);
        let body = to_bytes(response.into_body(), 1 << 20).await.expect("body");
        assert_eq!(body, source.as_bytes());
    }
}

#[tokio::test]
async fn a_template_is_read_with_a_token_and_no_grant() {
    let served = Served::new();
    hold(&served, &[conformance::sample_template("t", "x")]);
    let none = served.token_granting(&serde_json::Value::Null);
    for path in [TEMPLATES.to_owned(), format!("{TEMPLATES}/t")] {
        let (anonymous, _, _) = served.get_anonymous(&path).await;
        assert_eq!(anonymous, StatusCode::UNAUTHORIZED, "{path}");
        let request = Request::builder()
            .uri(&path)
            .header(header::AUTHORIZATION, &none)
            .body(Body::empty())
            .expect("request");
        assert_eq!(served.send(request).await.0, StatusCode::OK, "{path}");
    }
}

// --- adding a template (`db:S1.28`) -----------------------------------------

/// A new, empty folder.
fn folder(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("openehr-axa-add-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("folder");
    path
}

/// Holds the templates of `folder`, which starts with `seed` in it.
fn hold_folder(served: &Served, folder: &std::path::Path) {
    std::fs::write(
        folder.join("seed.opt"),
        conformance::sample_template("seed", "x"),
    )
    .expect("seed");
    let held = openehr_axa::templates::from_lookup(&|_: &str| Some(folder.into()))
        .expect("readable")
        .expect("configured");
    served
        .ctx
        .shared_store
        .insert::<openehr_axa::templates::SharedTemplates>(Arc::new(std::sync::RwLock::new(held)));
}

/// A token whose `openehr_templates` claim is `claim`.
fn token_adding(served: &Served, claim: &serde_json::Value) -> String {
    let mut claims = Claims::new().expect("claims");
    claims.subject("librarian").expect("subject");
    claims
        .add_additional(openehr_axa::authz::TEMPLATES_CLAIM, claim.clone())
        .expect("claim");
    let token = PublicToken::sign(
        &served.pair.secret,
        &claims.to_string().expect("claims JSON"),
        None,
        None,
    )
    .expect("signs");
    format!("Bearer {token}")
}

async fn add(
    served: &Served,
    authorization: &str,
    kind: &str,
    prefer: Option<&str>,
    body: impl Into<Body>,
) -> axum::response::Response {
    let mut request = Request::builder()
        .method("POST")
        .uri(TEMPLATES)
        .header(header::AUTHORIZATION, authorization)
        .header(header::CONTENT_TYPE, kind);
    if let Some(prefer) = prefer {
        request = request.header("prefer", prefer);
    }
    served
        .router
        .clone()
        .oneshot(request.body(body.into()).expect("request"))
        .await
        .expect("infallible")
}

fn names(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("name")
        })
        .collect();
    names.sort();
    names
}

async fn text(response: axum::response::Response) -> String {
    let bytes = to_bytes(response.into_body(), 16 << 20)
        .await
        .expect("body");
    String::from_utf8_lossy(&bytes).into_owned()
}

#[tokio::test]
async fn a_template_added_is_kept_read_again_and_held_to() {
    let served = Served::new();
    let folder = folder("kept");
    hold_folder(&served, &folder);
    let token = token_adding(&served, &serde_json::json!(["add"]));
    // The id is the caller's text, and names no path.
    let id = "../up & away";
    let sent = conformance::sample_template("../up &amp; away", "Encounter 1");

    let response = add(&served, &token, "application/xml", None, sent.clone()).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let location = response.headers()[header::LOCATION]
        .to_str()
        .expect("text")
        .to_owned();
    assert_eq!(location, format!("{TEMPLATES}/..%2Fup%20%26%20away"));
    let etag = response.headers()[header::ETAG].clone();
    assert_eq!(text(response).await, "");

    let (status, body, read_etag) = served.get(&location).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, sent.as_str()));
    assert_eq!(read_etag.as_deref(), etag.to_str().ok());

    let files = names(&folder);
    assert_eq!(files.len(), 2, "{files:?}");
    let kept = &files[usize::from(files[0] == "seed.opt")];
    assert_eq!(kept.len(), 68, "{kept}");
    let again = openehr_axa::templates::from_lookup(&|_: &str| Some(folder.clone().into()))
        .expect("readable")
        .expect("configured");
    assert!(again.templates().get(id).is_some());

    // The next commit can name it.
    let version = version_of_template(1, None, id);
    let path = served.compositions();
    let posted = served.send_json("POST", &path, &version, None);
    let (status, body, _) = posted.await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    std::fs::remove_dir_all(folder).expect("removed");
}

#[tokio::test]
async fn a_template_is_added_only_as_the_claim_permits_and_only_once() {
    let served = Served::new();
    let sent = conformance::sample_template("t", "x");
    let token = token_adding(&served, &serde_json::json!(["add"]));
    let none = add(&served, &token, "application/xml", None, sent.clone()).await;
    assert_eq!(none.status(), StatusCode::NOT_IMPLEMENTED);
    hold(&served, &[]);
    let built = add(&served, &token, "application/xml", None, sent.clone()).await;
    assert_eq!(built.status(), StatusCode::NOT_IMPLEMENTED);

    let folder = folder("refused");
    hold_folder(&served, &folder);
    // No grant on a record stands for the claim.
    let all =
        served.token_granting(&serde_json::json!([{"ehr": "*", "actions": ["read", "write"]}]));
    for (authorization, status) in [
        (all, StatusCode::FORBIDDEN),
        (
            token_adding(&served, &serde_json::json!([])),
            StatusCode::FORBIDDEN,
        ),
        (
            token_adding(&served, &serde_json::json!("add")),
            StatusCode::UNAUTHORIZED,
        ),
        ("Bearer nonsense".to_owned(), StatusCode::UNAUTHORIZED),
    ] {
        let response = add(
            &served,
            &authorization,
            "application/xml",
            None,
            sent.clone(),
        )
        .await;
        assert_eq!(response.status(), status, "{authorization}");
    }
    for (kind, body, status) in [
        (
            "application/json",
            sent.clone().into_bytes(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        ("application/xml", vec![0xff], StatusCode::BAD_REQUEST),
        (
            "application/xml",
            b"<template/>".to_vec(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "application/xml",
            vec![b' '; (8 << 20) + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "text/xml",
            conformance::sample_template("seed", "other").into_bytes(),
            StatusCode::CONFLICT,
        ),
    ] {
        let response = add(&served, &token, kind, None, body).await;
        assert_eq!(response.status(), status, "{kind}");
    }
    assert_eq!(names(&folder), ["seed.opt"]);

    // Asked for back.
    let prefer = Some("return=representation");
    let response = add(
        &served,
        &token,
        "text/xml; charset=utf-8",
        prefer,
        sent.clone(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/xml; charset=utf-8"
    );
    assert_eq!(text(response).await, sent);
    let response = add(&served, &token, "application/xml", None, sent).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);

    std::fs::remove_dir_all(folder).expect("removed");
}

#[tokio::test]
async fn an_id_another_process_has_added_is_not_replaced() {
    let (first, second) = (Served::new(), Served::new());
    let folder = folder("shared");
    hold_folder(&first, &folder);
    hold_folder(&second, &folder);
    let add_to = async |served: &Served, sent: String| {
        let token = token_adding(served, &serde_json::json!(["add"]));
        add(served, &token, "application/xml", None, sent)
            .await
            .status()
    };
    let kept = conformance::sample_template("t", "x");
    assert_eq!(add_to(&first, kept.clone()).await, StatusCode::CREATED);
    let other = conformance::sample_template("t", "y");
    assert_eq!(add_to(&second, other).await, StatusCode::CONFLICT);

    let files = names(&folder);
    assert_eq!(files.len(), 2, "{files:?}");
    let named = &files[usize::from(files[0] == "seed.opt")];
    assert_eq!(
        std::fs::read_to_string(folder.join(named)).expect("read"),
        kept
    );

    // A folder that has gone is a fault here, not in the template.
    std::fs::remove_dir_all(&folder).expect("removed");
    let sent = conformance::sample_template("u", "x");
    assert_eq!(
        add_to(&first, sent).await,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
async fn adding_a_template_is_recorded_before_it_is_kept() {
    let path = temp_log("add-template");
    let served = Served::build(AccessLog::at(&path).expect("log"), Some(true));
    let folder = folder("recorded");
    hold_folder(&served, &folder);
    let token = token_adding(&served, &serde_json::json!(["add"]));
    let sent = conformance::sample_template("t", "x");
    let response = add(&served, &token, "application/xml", None, sent.clone()).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let log = std::fs::read_to_string(&path).expect("log");
    assert!(
        log.contains(r#""subject":"librarian""#) && log.contains(r#""action":"add_template""#),
        "{log}"
    );

    // Where nothing can be recorded, nothing is added.
    let ctx = axa::AppContext::for_test(()).expect("test context");
    ctx.shared_store.insert::<SharedVerifier>(Arc::new(
        PasetoVerifier::new(&served.paserk, None, None, None).expect("verifier"),
    ));
    let unrecorded = Served {
        router: openehr_axa::app::routes()
            .into_app(ctx.clone())
            .expect("router"),
        ctx,
        ..served
    };
    hold_folder(&unrecorded, &folder);
    let other = conformance::sample_template("u", "x");
    let response = add(&unrecorded, &token, "application/xml", None, other).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(names(&folder).len(), 2);
    std::fs::remove_dir_all(folder).expect("removed");
    let _ = std::fs::remove_file(path);
}

// --- versioned objects (`db:S1.29`) ------------------------------------------

impl Served {
    /// A `GET` under this record that must answer `200`, as JSON.
    async fn json_of(&self, path: &str) -> serde_json::Value {
        let uri = format!("/openehr/v1/ehr/{}/{path}", self.ehr_id);
        let (status, body, _) = self.get(&uri).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        serde_json::from_str(&body).expect("json")
    }
}

fn committed(version: &Version<Composition>) -> serde_json::Value {
    serde_json::to_value(openehr_store::conformance::in_contribution(
        version,
        CONTRIBUTION,
    ))
    .expect("json")
}

#[tokio::test]
async fn a_composition_is_read_as_a_versioned_object_and_its_versions() {
    let served = Served::new();
    let object = served
        .json_of(&format!("versioned_composition/{GONE}"))
        .await;
    let first = committed(&version(GONE, 1, None, false));
    assert_eq!(
        object,
        serde_json::json!({
            "_type": "VERSIONED_COMPOSITION",
            "uid": {"_type": "HIER_OBJECT_ID", "value": GONE},
            "owner_id": {
                "id": {"_type": "HIER_OBJECT_ID", "value": served.ehr_id()},
                "namespace": "local",
                "type": "EHR",
            },
            "time_created": first["commit_audit"]["time_committed"],
        })
    );

    let history = served
        .json_of(&format!("versioned_composition/{GONE}/revision_history"))
        .await;
    let items = history["items"].as_array().expect("items");
    assert_eq!(items.len(), 2, "{history}");
    assert_eq!(
        items[0]["version_id"]["value"],
        format!("{GONE}::{SYSTEM}::1")
    );

    // A version says which it is, and where its content is served.
    let uid = format!("{LIVE}::{SYSTEM}::1");
    served
        .assert_version_headers(
            &format!("versioned_composition/{LIVE}/version/{uid}"),
            &format!("composition/{uid}"),
            &uid,
        )
        .await;

    // What was committed is what is read, attribute for attribute.
    let versions = format!("versioned_composition/{GONE}/version");
    let named = served
        .json_of(&format!("{versions}/{GONE}::{SYSTEM}::1"))
        .await;
    assert_eq!(named, first);
    // A deletion is a version, with no content. It is the latest.
    let latest = served.json_of(&versions).await;
    assert_eq!(latest, committed(&version(GONE, 2, Some(1), true)));
    assert!(latest.get("data").is_none(), "{latest}");
    let time = first["commit_audit"]["time_committed"]["value"]
        .as_str()
        .expect("time");
    let then = served
        .json_of(&format!("{versions}?version_at_time={time}"))
        .await;
    assert_eq!(then["commit_audit"]["time_committed"]["value"], time);
}

#[tokio::test]
async fn an_ehr_status_is_read_as_a_versioned_object_and_its_versions() {
    let served = Served::with_ehr_status(true);
    let object = served.json_of("versioned_ehr_status").await;
    assert_eq!(object["_type"], "VERSIONED_EHR_STATUS");

    let committed = serde_json::to_value(openehr_store::conformance::in_contribution(
        &conformance::sample_ehr_status_version(1, None, 30, true),
        CONTRIBUTION,
    ))
    .expect("json");
    assert_eq!(object["uid"]["value"], uid_container(&committed));
    let latest = served.json_of("versioned_ehr_status/version").await;
    assert_eq!(latest, committed);
    let uid = committed["uid"]["value"].as_str().expect("uid");
    let named = served
        .json_of(&format!("versioned_ehr_status/version/{uid}"))
        .await;
    assert_eq!(named, committed);
    served
        .assert_version_headers(
            "versioned_ehr_status/version",
            &format!("ehr_status/{uid}"),
            uid,
        )
        .await;
}

impl Served {
    /// The `ETag` and `Location` of a version read.
    async fn assert_version_headers(&self, path: &str, location: &str, uid: &str) {
        let ehr = self.ehr_id();
        let request = Request::builder()
            .uri(format!("/openehr/v1/ehr/{ehr}/{path}"))
            .header(header::AUTHORIZATION, &self.authorization)
            .body(Body::empty())
            .expect("request");
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("infallible");
        assert_eq!(response.headers()[header::ETAG], format!("W/\"{uid}\""));
        assert_eq!(
            response.headers()[header::LOCATION],
            format!("/openehr/v1/ehr/{ehr}/{location}")
        );
    }
}

/// The container part of a version's `uid`.
fn uid_container(version: &serde_json::Value) -> serde_json::Value {
    let uid = version["uid"]["value"].as_str().expect("uid");
    uid.split("::").next().expect("object id").into()
}

#[tokio::test]
async fn a_versioned_read_answers_only_for_what_the_path_names() {
    let served = Served::with_ehr_status(true);
    let absent = "9A0B1C2D-3E4F-4A5B-8C6D-7E8F9A0B1C2D";
    let status = served.json_of("versioned_ehr_status").await;
    let status = status["uid"]["value"].as_str().expect("uid").to_owned();
    for path in [
        format!("versioned_composition/{absent}"),
        format!("versioned_composition/{absent}/revision_history"),
        format!("versioned_composition/{absent}/version"),
        // A status is not a composition.
        format!("versioned_composition/{status}"),
        format!("versioned_composition/{status}/version"),
        // A version of another container than the path names.
        format!("versioned_composition/{LIVE}/version/{GONE}::{SYSTEM}::1"),
        format!("versioned_composition/{LIVE}/version/{LIVE}::{SYSTEM}::9"),
        format!("versioned_composition/{LIVE}/version?version_at_time=1999-01-01T00:00:00Z"),
        format!("versioned_ehr_status/version/{LIVE}::{SYSTEM}::1"),
    ] {
        let uri = format!("/openehr/v1/ehr/{}/{path}", served.ehr_id());
        let (code, body, _) = served.get(&uri).await;
        assert_eq!(code, StatusCode::NOT_FOUND, "{path}: {body}");
        assert!(!body.contains("Encounter"), "{path}: {body}");
    }
    for path in [
        "versioned_composition/not%20an%20id".to_owned(),
        format!("versioned_composition/{LIVE}/version/nonsense"),
        format!("versioned_composition/{LIVE}/version?version_at_time=noon"),
    ] {
        let uri = format!("/openehr/v1/ehr/{}/{path}", served.ehr_id());
        let (code, body, _) = served.get(&uri).await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{path}: {body}");
    }

    // A record with no status has no versioned one.
    let bare = Served::new();
    for path in ["versioned_ehr_status", "versioned_ehr_status/version"] {
        let uri = format!("/openehr/v1/ehr/{}/{path}", bare.ehr_id());
        let (code, body, _) = bare.get(&uri).await;
        assert_eq!(code, StatusCode::NOT_FOUND, "{path}: {body}");
    }
}
