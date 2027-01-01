//! `AQL` endpoints.
//!
//! One endpoint, `POST /openehr/v1/query/aql`, over the bounded executor
//! `openehr_store::execute_aql` implements (`db:P6.20`–`P6.24`): one `EHR`,
//! one archetype-predicated containment level, `WHERE`/`SELECT`/`ORDER BY`
//! over scalar leaves. A query outside that is refused with `400`, naming
//! the construct — never partially executed, and never the `501` this
//! service uses for a capability it does not have anywhere
//! ([`StoreError::Unsupported`](openehr_store::StoreError::Unsupported)):
//! the capability exists, and this specific query does not fit it.

use axa::{AppContext, routes::Routes};
use axum::{Json, extract::State, http::StatusCode, routing::post};
use openehr::aql::{AqlQuery, Literal};
use openehr_store::Cell;
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::auth::Principal;
use crate::authz::{Action, authorize};
use crate::body::JsonBody;
use crate::controllers::composition::lock;
use crate::controllers::{Refusal, outcome_of, record_read, store, store_error};

/// The request body ITS-REST's own `POST /query/aql` specifies: `q` is the
/// query text, `query_parameters` binds its `$name` references, and `offset`
/// and `fetch` ask for a page of the result (`db:S1.31`).
#[derive(Debug, Deserialize)]
pub struct AqlRequest {
    q: String,
    #[serde(default, deserialize_with = "unique_parameters")]
    query_parameters: HashMap<String, serde_json::Value>,
    offset: Option<u64>,
    fetch: Option<u64>,
}

/// Puts the request's page on the query, as its `OFFSET` and `LIMIT`
/// (`db:S1.31`). A query that states its own is refused: whether the request's
/// page is then inside the query's or replaces it, ITS-REST does not say, and
/// either guess hands a paging caller rows it did not ask for.
fn paged(
    query: &mut AqlQuery,
    offset: Option<u64>,
    fetch: Option<u64>,
) -> Result<(), &'static str> {
    if offset.is_none() && fetch.is_none() {
        return Ok(());
    }
    if query.limit.is_some() || query.offset.is_some() {
        return Err("`offset` and `fetch` cannot be combined with LIMIT or OFFSET in the query");
    }
    query.limit = fetch;
    query.offset = offset;
    Ok(())
}

/// Refuses a parameter named twice (`db:PR12.26`). A `HashMap` keeps the last,
/// so a caller, or a gateway reading the same bytes, could believe the query ran
/// against the other patient.
fn unique_parameters<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, serde_json::Value>, D::Error> {
    struct Parameters;

    impl<'de> Visitor<'de> for Parameters {
        type Value = HashMap<String, serde_json::Value>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object of query parameters")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut parameters = HashMap::new();
            while let Some((name, value)) = map.next_entry::<String, serde_json::Value>()? {
                if parameters.insert(name, value).is_some() {
                    return Err(A::Error::custom("a query parameter is named twice"));
                }
            }
            Ok(parameters)
        }
    }

    d.deserialize_map(Parameters)
}

/// One column header in the response.
#[derive(Debug, Serialize)]
pub struct AqlColumn {
    name: String,
}

/// The response body, matching ITS-REST's own shape for the fields this
/// executor fills in.
#[derive(Debug, Serialize)]
pub struct AqlResponse {
    q: String,
    columns: Vec<AqlColumn>,
    rows: Vec<Vec<serde_json::Value>>,
}

/// Converts one `query_parameters` value into the `Literal` `AqlQuery`
/// operands compare against.
///
/// `400`, not `422`: this is a malformed request, the same footing
/// `AqlUnsupported` already stands on for the query text itself, not a
/// well-formed openEHR document this service cannot persist.
fn json_to_literal(name: &str, value: &serde_json::Value) -> Result<Literal, (StatusCode, String)> {
    // A key the caller chose: named in a refusal, but truncated
    // (`lib:X11.7a`).
    let named = || openehr::ParseError::new("AQL", "parameter", name).input;
    match value {
        serde_json::Value::String(s) => Ok(Literal::String(s.clone())),
        serde_json::Value::Bool(b) => Ok(Literal::Boolean(*b)),
        // Preserve the JSON number's lexical kind (db:P6.22). Retrying an
        // overflowing integer as f64 can make adjacent integers compare equal.
        serde_json::Value::Number(n) if n.as_str().contains(['.', 'e', 'E']) => {
            n.as_f64().map(Literal::Number).ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    format!("query_parameters.{} is not a representable number", named()),
                )
            })
        }
        serde_json::Value::Number(n) => n.as_i64().map(Literal::Integer).ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                format!(
                    "query_parameters.{} is outside the signed 64-bit integer range",
                    named()
                ),
            )
        }),
        other => Err((
            StatusCode::BAD_REQUEST,
            format!(
                "query_parameters.{} must be a string, number, or boolean, not {}",
                named(),
                match other {
                    serde_json::Value::Null => "null",
                    serde_json::Value::Array(_) => "an array",
                    _ => "an object",
                }
            ),
        )),
    }
}

/// The inverse of [`json_to_literal`], for a result row's own cells.
fn cell_to_json(cell: &Cell) -> serde_json::Value {
    match cell {
        Cell::Str(s) => serde_json::Value::String(s.clone()),
        Cell::Integer(i) => serde_json::Value::from(*i),
        Cell::Number(n) => serde_json::Number::from_f64(*n)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Cell::Boolean(b) => serde_json::Value::Bool(*b),
        Cell::Null => serde_json::Value::Null,
    }
}

/// `POST /openehr/v1/query/aql`
///
/// Records the read **before** the rows are released (`db:PR12.5`, `PR12.6`),
/// like every other route that returns clinical content. The first version of
/// this handler discarded its principal on the reasoning that the query text is
/// not content; that is true of the text and beside the point, because it is
/// the *result* that is content (`db:D-21`). What is recorded is the resolved
/// EHR, the actor, the action and the outcome — never the query text, its
/// parameters, or any value in a row.
async fn query(
    State(ctx): State<AppContext>,
    principal: Principal,
    JsonBody(body): JsonBody<AqlRequest>,
) -> Result<(StatusCode, Json<AqlResponse>), Refusal> {
    let mut parsed: AqlQuery = match body.q.parse() {
        Ok(parsed) => parsed,
        Err(error) => {
            if let Err(denied) = authorize(&principal, "(unscoped)", Action::Read) {
                record_read(&ctx, &principal, "query", "(unscoped)", "aql", "denied")?;
                return Err(denied.into());
            }
            record_read(&ctx, &principal, "query", "(unscoped)", "aql", "refused")?;
            return Err((StatusCode::BAD_REQUEST, error.to_string()).into());
        }
    };

    let mut params = HashMap::with_capacity(body.query_parameters.len());
    let mut invalid_parameter = None;
    for (name, value) in body.query_parameters {
        // Keep the scope binding even if another parameter fails, so the
        // access record names the EHR regardless of map iteration order.
        match json_to_literal(&name, &value) {
            Ok(literal) => {
                params.insert(name, literal);
            }
            Err(error) => {
                invalid_parameter.get_or_insert(error);
            }
        }
    }

    // A query that names no resolvable EHR returns nothing, so there is no
    // record to name; it is still accounted for, under a placeholder that no
    // real EHR id can equal.
    let ehr =
        openehr_store::aql_scoped_ehr(&parsed, &params).unwrap_or_else(|_| "(unscoped)".to_owned());

    // `db:PR12.18`: a query reads the record it resolves to, so it needs `read`
    // there. Checked before the store, and recorded as `denied`. A query that
    // resolves to no record matches no grant but `"*"`, and the executor
    // refuses it anyway.
    if let Err(denied) = authorize(&principal, &ehr, Action::Read) {
        record_read(&ctx, &principal, "query", &ehr, "aql", "denied")?;
        return Err(denied.into());
    }
    let page = paged(&mut parsed, body.offset, body.fetch);
    let refused = invalid_parameter.or_else(|| {
        page.err()
            .map(|reason| (StatusCode::BAD_REQUEST, reason.to_owned()))
    });
    if let Some(error) = refused {
        record_read(&ctx, &principal, "query", &ehr, "aql", "refused")?;
        return Err(error.into());
    }

    let handle = store(&ctx)?;
    let executed = openehr_store::execute_aql(&*lock(&handle)?, &parsed, &params);
    // The store lock drops before the synchronous access-log flush. Before the
    // rows leave this function, a log that cannot be written turns the answer
    // into a 503 and the rows are dropped, as for every other read.
    record_read(
        &ctx,
        &principal,
        "query",
        &ehr,
        "aql",
        outcome_of(&executed),
    )?;
    let result = executed.map_err(store_error)?;

    Ok((
        StatusCode::OK,
        Json(AqlResponse {
            q: body.q,
            columns: result
                .columns
                .into_iter()
                .map(|name| AqlColumn { name })
                .collect(),
            rows: result
                .rows
                .iter()
                .map(|row| row.iter().map(cell_to_json).collect())
                .collect(),
        }),
    ))
}

/// The routes this controller owns.
#[must_use]
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/openehr/v1/query")
        .add("/aql", post(query))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod conversion_tests {
    use super::{AqlRequest, Cell, Literal, cell_to_json, json_to_literal};
    use axum::http::StatusCode;
    use serde_json::json;

    #[test]
    fn query_parameters_that_are_not_an_object_say_what_was_expected() {
        let refusal = serde_json::from_str::<AqlRequest>(r#"{"q":"x","query_parameters":3}"#)
            .expect_err("a number is not a set of parameters")
            .to_string();
        assert!(
            refusal.contains("expected an object of query parameters"),
            "{refusal}"
        );
    }

    /// Every JSON scalar becomes the literal of its own kind. An integer stays
    /// an integer: `2` compared as `2.0` would be a different operand.
    #[test]
    fn a_query_parameter_keeps_its_json_kind() {
        let literal = |v: serde_json::Value| json_to_literal("p", &v).expect("converts");
        assert!(matches!(literal(json!("x")), Literal::String(s) if s == "x"));
        assert!(matches!(literal(json!(true)), Literal::Boolean(true)));
        assert!(matches!(literal(json!(7)), Literal::Integer(7)));
        assert!(
            matches!(literal(json!(2.5)), Literal::Number(n) if (n - 2.5).abs() < f64::EPSILON)
        );
        for integer in [i64::MIN, 9_007_199_254_740_993, i64::MAX] {
            assert_eq!(literal(json!(integer)), Literal::Integer(integer));
        }
        for (text, expected) in [
            ("1e2", 100.0),
            ("9223372036854775808.0", 9_223_372_036_854_775_808.0),
        ] {
            assert_eq!(
                literal(serde_json::from_str(text).unwrap()),
                Literal::Number(expected)
            );
        }
    }

    #[test]
    fn out_of_range_query_numbers_are_refused_by_name() {
        for text in [
            "-9223372036854775809",
            "9223372036854775808",
            "9223372036854775809",
            "18446744073709551616",
            "1e400",
        ] {
            let number = serde_json::from_str(text).unwrap();
            let (status, message) = json_to_literal("threshold", &number).expect_err(text);
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert!(message.contains("query_parameters.threshold"), "{message}");
            assert!(!message.contains(text), "{message}");
        }
    }

    /// An array, an object or `null` is not an operand, and the refusal names
    /// the parameter and kind without echoing caller content (`lib:X11.7a`).
    #[test]
    fn a_query_parameter_that_is_not_a_scalar_is_refused_by_name() {
        let long = "q".repeat(500);
        for value in [json!(null), json!(u64::MAX)] {
            let (_, message) = json_to_literal(&long, &value).expect_err("refused");
            assert!(message.contains("q…"), "{message}");
            assert!(!message.contains(&long), "{message}");
        }
        for (value, kind, secret) in [
            (json!(["secret-array"]), "an array", "secret-array"),
            (
                json!({"patient": "secret-object"}),
                "an object",
                "secret-object",
            ),
            (serde_json::Value::Null, "null", "never-present"),
        ] {
            let (status, message) = json_to_literal("ehrUid", &value).expect_err("refused");
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert!(message.contains("query_parameters.ehrUid"), "{message}");
            assert!(message.contains(kind), "{message}");
            assert!(!message.contains(secret), "leaked value: {message}");
        }
    }

    /// The inverse, cell by cell. A non-finite number has no JSON spelling and
    /// answers `null` rather than failing the whole response.
    #[test]
    fn a_result_cell_keeps_its_kind_in_json() {
        assert_eq!(cell_to_json(&Cell::Str("x".to_owned())), json!("x"));
        assert_eq!(cell_to_json(&Cell::Integer(-3)), json!(-3));
        assert_eq!(cell_to_json(&Cell::Number(1.5)), json!(1.5));
        assert_eq!(
            cell_to_json(&Cell::Number(f64::NAN)),
            serde_json::Value::Null
        );
        assert_eq!(cell_to_json(&Cell::Boolean(false)), json!(false));
        assert_eq!(cell_to_json(&Cell::Null), serde_json::Value::Null);
    }
}
