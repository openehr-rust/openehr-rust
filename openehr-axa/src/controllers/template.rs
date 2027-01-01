//! The templates this service holds, for a client to read (`db:S1.27`) and add to
//! (`db:S1.28`).
//!
//! They are definitions and not records, so any verified caller may read them,
//! with no grant on an `EHR`, and no access record is written. Adding one decides
//! which records are taken, so it needs a claim of its own (`db:PR12.28`).

use axa::{AppContext, routes::Routes};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::sync::PoisonError;
use time::format_description::well_known::Rfc3339;

use crate::auth::Principal;
use crate::authz::TEMPLATES_CLAIM;
use crate::controllers::{Refusal, record_read};
use crate::templates::{AddError, SharedTemplates};

/// Where templates are, for `Location`.
const PREFIX: &str = "/openehr/v1/definition/template/adl1.4";

/// The filters ITS-REST defines for the list, less `version`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    template_id: Option<String>,
    concept: Option<String>,
    #[serde(default)]
    offset: usize,
    fetch: Option<usize>,
}

/// ITS-REST's `TemplateMetadata`.
#[derive(Debug, Serialize)]
pub struct TemplateMetadata {
    template_id: String,
    concept: String,
    archetype_id: String,
    created_timestamp: String,
}

/// Whether `text` is `pattern`, where each `*` stands for any text. Case is not
/// compared: ITS-REST's own example finds `Vital Signs` with `vital*`.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some((_, after)) = rest.split_once(part) else {
            return false;
        };
        rest = after;
    }
    rest.ends_with(last)
}

/// `GET /openehr/v1/definition/template/adl1.4`
///
/// Empty when no template is configured. A filter this service does not have is
/// refused: ignoring it would answer with more than was asked for.
async fn list(
    State(ctx): State<AppContext>,
    _principal: Principal,
    filter: Result<Query<Filter>, QueryRejection>,
) -> Result<Json<Vec<TemplateMetadata>>, Refusal> {
    let Query(filter) = filter.map_err(|_| {
        Refusal(
            StatusCode::BAD_REQUEST,
            "the filters are template_id, concept, offset and fetch, each at most once".to_owned(),
        )
    })?;
    let Some(held) = ctx.shared_store.get::<SharedTemplates>() else {
        return Ok(Json(Vec::new()));
    };
    let held = held.read().unwrap_or_else(PoisonError::into_inner);
    let found = held.files().iter().filter_map(|(id, file)| {
        let read = held.templates().get(id)?;
        Some(TemplateMetadata {
            template_id: id.clone(),
            concept: read.concept.clone().unwrap_or_default(),
            archetype_id: read.opt.archetype().archetype_id().to_string(),
            created_timestamp: file.modified.format(&Rfc3339).unwrap_or_default(),
        })
    });
    let wanted = |pattern: &Option<String>, text: &str| {
        pattern
            .as_ref()
            .is_none_or(|pattern| matches(pattern, text))
    };
    Ok(Json(
        found
            .filter(|one| wanted(&filter.template_id, &one.template_id))
            .filter(|one| wanted(&filter.concept, &one.concept))
            .skip(filter.offset)
            .take(filter.fetch.unwrap_or(usize::MAX))
            .collect(),
    ))
}

/// Whether the caller takes XML: it says so, or says nothing.
fn takes_xml(headers: &HeaderMap) -> bool {
    let mut accepted = headers
        .get_all(header::ACCEPT)
        .iter()
        .flat_map(|value| value.to_str().unwrap_or_default().split(','))
        .map(|range| range.split(';').next().unwrap_or_default().trim())
        .peekable();
    accepted.peek().is_none()
        || accepted.any(|range| {
            ["application/xml", "text/xml", "application/*", "*/*"]
                .iter()
                .any(|xml| range.eq_ignore_ascii_case(xml))
        })
}

/// `GET /openehr/v1/definition/template/adl1.4/{template_id}`
///
/// The file, as it was read. Its `ETag` is a digest of that text.
async fn read(
    State(ctx): State<AppContext>,
    _principal: Principal,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Refusal> {
    let held = ctx.shared_store.get::<SharedTemplates>();
    let held = held
        .as_ref()
        .map(|held| held.read().unwrap_or_else(PoisonError::into_inner));
    let Some((file, read)) = held
        .as_ref()
        .and_then(|held| held.files().get(&id).zip(held.templates().get(&id)))
    else {
        return Err(Refusal(
            StatusCode::NOT_FOUND,
            "no template with this template_id is held here".to_owned(),
        ));
    };
    if !takes_xml(&headers) {
        return Err(Refusal(
            StatusCode::NOT_ACCEPTABLE,
            "a template is served as application/xml only".to_owned(),
        ));
    }
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/xml; charset=utf-8".to_owned(),
            ),
            (
                header::ETAG,
                format!("W/\"{}\"", read.provenance.source_digest),
            ),
        ],
        file.source.clone(),
    )
        .into_response())
}

/// A refusal of a template sent, as the status that says which.
struct NotAdded(Refusal);

impl From<AddError> for NotAdded {
    fn from(error: AddError) -> Self {
        let status = match &error {
            AddError::Unread(_) => StatusCode::BAD_REQUEST,
            AddError::Held => StatusCode::CONFLICT,
            AddError::NoFolder => StatusCode::NOT_IMPLEMENTED,
            AddError::Write(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(Refusal(status, error.to_string()))
    }
}

/// Whether the body is said to be XML.
fn is_xml(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|kind| {
            ["application/xml", "text/xml"]
                .iter()
                .any(|xml| kind.trim().eq_ignore_ascii_case(xml))
        })
}

/// `text` as one segment of a path.
fn segment(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// `POST /openehr/v1/definition/template/adl1.4`
///
/// Keeps an OPT 1.4 template in the configured folder. It is used from the next
/// commit on.
async fn add(
    State(ctx): State<AppContext>,
    principal: Principal,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refusal> {
    let refused = |status, why: &str| Err(Refusal(status, why.to_owned()));
    if !principal.may_add_templates {
        return refused(
            StatusCode::FORBIDDEN,
            &format!("the token's {TEMPLATES_CLAIM} claim does not permit adding a template"),
        );
    }
    let Some(held) = ctx.shared_store.get::<SharedTemplates>() else {
        return Err(NotAdded::from(AddError::NoFolder).0);
    };
    if !is_xml(&headers) {
        return refused(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "a template is sent as application/xml",
        );
    }
    let Ok(source) = String::from_utf8(body.to_vec()) else {
        return refused(StatusCode::BAD_REQUEST, "the template is not UTF-8");
    };
    // Held while the file is written, so that one id is added once.
    let mut held = held.write().unwrap_or_else(PoisonError::into_inner);
    let id = held
        .keep(source, |id| {
            record_read(&ctx, &principal, "add_template", "-", id, "ok")
                .map_err(|(status, why)| NotAdded(Refusal(status, why)))
        })
        .map_err(|NotAdded(refusal)| refusal)?;
    let created = held.files().get(&id).zip(held.templates().get(&id));
    let (digest, source) = created.map_or_else(Default::default, |(file, read)| {
        (read.provenance.source_digest.clone(), file.source.clone())
    });
    let representation = headers.get_all("prefer").iter().any(|value| {
        value
            .to_str()
            .is_ok_and(|v| v.contains("return=representation"))
    });
    let location = [
        (header::LOCATION, format!("{PREFIX}/{}", segment(&id))),
        (header::ETAG, format!("W/\"{digest}\"")),
    ];
    Ok(if representation {
        let xml = [(header::CONTENT_TYPE, "application/xml; charset=utf-8")];
        (StatusCode::CREATED, location, xml, source).into_response()
    } else {
        (StatusCode::CREATED, location).into_response()
    })
}

/// The routes this controller owns.
#[must_use]
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/definition/template/adl1.4")
        .add("/", get(list).post(add))
        .add("/{template_id}", get(read))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::matches;

    #[test]
    fn a_star_stands_for_any_text() {
        for (pattern, text, expected) in [
            ("vital*", "Vital Signs", true),
            ("*signs*", "Vital Signs", true),
            ("*", "", true),
            ("Vital Signs", "vital signs", true),
            ("vital", "Vital Signs", false),
            ("signs*", "Vital Signs", false),
            ("v*l*s", "Vital Signs", true),
            ("v*x*s", "Vital Signs", false),
            // One piece of text does not serve twice.
            ("ab*b", "ab", false),
            ("a*b*b", "ab", false),
            ("", "a", false),
        ] {
            assert_eq!(matches(pattern, text), expected, "{pattern} {text}");
        }
    }
}
