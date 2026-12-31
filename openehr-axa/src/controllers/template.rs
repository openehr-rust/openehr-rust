//! The templates this service holds, for a client to read (`db:S1.27`).
//!
//! They are definitions and not records, so any verified caller may read them,
//! with no grant on an `EHR`, and no access record is written.

use axa::{AppContext, routes::Routes};
use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;

use crate::auth::Principal;
use crate::controllers::Refusal;
use crate::templates::SharedTemplates;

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

/// The routes this controller owns.
#[must_use]
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/definition/template/adl1.4")
        .add("/", get(list))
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
