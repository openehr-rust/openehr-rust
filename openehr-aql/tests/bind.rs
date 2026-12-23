//! Binding in the tree (`FC4a`), and JSON scalars as literals.

use std::collections::BTreeMap;

use openehr_aql::{AqlQuery, BindError, Literal, LiteralError, Operand, bind, literal_from_json};
use serde_json::json;

fn query(text: &str) -> AqlQuery {
    text.parse().unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

fn values(pairs: &[(&str, Literal)]) -> BTreeMap<String, Literal> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn every_position_a_parameter_can_stand_in_is_bound() {
    let q = query(
        "SELECT $col, F($arg) FROM EHR e[ehr_id/value = $ehr] \
         CONTAINS COMPOSITION c[at0001, $name] OR EHR x NOT CONTAINS OBSERVATION o \
         AND ELEMENT el[openEHR-EHR-ELEMENT.x.v1] \
         WHERE c/a = $a AND (c/b MATCHES {$m, 1} OR NOT EXISTS c/d) AND F(c/e) > $f",
    );
    let bound = bind(
        &q,
        &values(&[
            ("col", Literal::Integer(1)),
            ("arg", Literal::Boolean(true)),
            ("ehr", Literal::String("e1".into())),
            ("name", Literal::String("Systolic".into())),
            ("a", Literal::Number(2.5)),
            ("m", Literal::Integer(-3)),
            ("f", Literal::Integer(4)),
        ]),
    )
    .unwrap();
    assert!(bound.parameters().is_empty(), "{bound}");
    let expected = query(
        "SELECT 1, F(true) FROM EHR e[ehr_id/value = 'e1'] \
         CONTAINS COMPOSITION c[at0001, 'Systolic'] OR EHR x NOT CONTAINS OBSERVATION o \
         AND ELEMENT el[openEHR-EHR-ELEMENT.x.v1] \
         WHERE c/a = 2.5 AND (c/b MATCHES {-3, 1} OR NOT EXISTS c/d) AND F(c/e) > 4",
    );
    assert_eq!(bound, expected);
    // The bound tree renders to text that parses back to it.
    assert_eq!(query(&bound.to_string()), bound);
}

/// `Q12.9h`: a parameter in a predicate on a path's root alias is a use like
/// any other — in a column, in `WHERE`, under `EXISTS`, and in `ORDER BY`.
#[test]
fn a_parameter_in_a_root_predicate_is_bound_wherever_the_path_stands() {
    let q = query(
        "SELECT c[name/value = $col]/uid FROM COMPOSITION c \
         WHERE c[at0001, $node]/x = 1 AND EXISTS c[y = $exists]/z \
         ORDER BY c[name/value = $order]/uid",
    );
    let bound = bind(
        &q,
        &values(&[
            ("col", Literal::String("a".into())),
            ("node", Literal::String("b".into())),
            ("exists", Literal::Integer(2)),
            ("order", Literal::String("d".into())),
        ]),
    )
    .unwrap();
    assert!(bound.parameters().is_empty(), "{bound}");
    assert_eq!(
        bound,
        query(
            "SELECT c[name/value = 'a']/uid FROM COMPOSITION c \
             WHERE c[at0001, 'b']/x = 1 AND EXISTS c[y = 2]/z \
             ORDER BY c[name/value = 'd']/uid",
        )
    );
}

#[test]
fn a_parameter_used_twice_is_bound_twice() {
    let q = query("SELECT c FROM COMPOSITION c WHERE c/x = $p AND c/y = $p");
    let bound = bind(&q, &values(&[("p", Literal::Integer(5))])).unwrap();
    assert_eq!(
        bound,
        query("SELECT c FROM COMPOSITION c WHERE c/x = 5 AND c/y = 5")
    );
}

#[test]
fn binding_does_not_change_the_original() {
    let q = query("SELECT c FROM COMPOSITION c WHERE c/x = $p");
    let before = q.clone();
    let _ = bind(&q, &values(&[("p", Literal::Integer(5))])).unwrap();
    assert_eq!(q, before);
}

#[test]
fn a_query_with_no_parameters_binds_to_itself() {
    let q = query("SELECT c FROM COMPOSITION c");
    assert_eq!(bind(&q, &BTreeMap::new()).unwrap(), q);
}

/// The point of binding in the tree: an injection attempt is one string.
#[test]
fn a_quote_in_a_value_cannot_change_the_querys_shape() {
    let q = query("SELECT c FROM COMPOSITION c WHERE c/name/value = $n");
    for hostile in [
        "x' OR '1'='1",
        r"x\' OR \'1\'=\'1",
        "x\\",
        "'; DROP TABLE ehr; --",
        "x\" OR c/a = 1 OR \"",
        "] OR [",
    ] {
        let bound = bind(&q, &values(&[("n", Literal::String(hostile.to_owned()))])).unwrap();
        let rendered = bound.to_string();
        let reparsed = query(&rendered);
        assert_eq!(reparsed, bound, "{hostile:?} rendered as {rendered:?}");
        let Some(openehr::aql::Expr::Compare { rhs, .. }) = &reparsed.where_clause else {
            panic!("{hostile:?} changed the condition's shape: {rendered:?}");
        };
        assert_eq!(*rhs, Operand::Literal(Literal::String(hostile.to_owned())));
    }
}

#[test]
fn a_hostile_value_in_a_from_predicate_stays_one_string() {
    let q = query("SELECT c FROM EHR e[ehr_id/value = $ehr] CONTAINS COMPOSITION c");
    let bound = bind(
        &q,
        &values(&[("ehr", Literal::String("x'] CONTAINS EHR y[a = 'b".into()))]),
    )
    .unwrap();
    let reparsed = query(&bound.to_string());
    assert_eq!(reparsed, bound);
    assert_eq!(reparsed.from.classes().len(), 2);
}

#[test]
fn unbound_and_unused_are_refused_together_by_name() {
    let q = query("SELECT c FROM COMPOSITION c WHERE c/a = $b AND c/x = $a");
    let error = bind(
        &q,
        &values(&[("aa", Literal::Integer(1)), ("z", Literal::Integer(2))]),
    )
    .unwrap_err();
    assert_eq!(
        error,
        BindError {
            // First-use order, as the query uses them.
            unbound: vec!["b".into(), "a".into()],
            unused: vec!["aa".into(), "z".into()],
            not_finite: vec![],
        }
    );
    assert_eq!(
        error.to_string(),
        "cannot bind: unbound parameter(s): $b, $a; binding(s) the query does not use: $aa, $z"
    );
}

#[test]
fn a_binding_the_query_does_not_use_is_refused_alone() {
    let q = query("SELECT c FROM COMPOSITION c");
    let error = bind(&q, &values(&[("p", Literal::Integer(1))])).unwrap_err();
    assert_eq!(error.unused, ["p"]);
    assert!(error.unbound.is_empty());
}

#[test]
fn a_non_finite_number_is_refused_because_it_would_render_as_a_path() {
    // Why the refusal exists: `openehr::aql` renders NaN as `NaN.0`, and that
    // reparses as a path, not a number.
    let q = query("SELECT c FROM COMPOSITION c WHERE c/a = 1.0");
    let mut nan = q.clone();
    if let Some(openehr::aql::Expr::Compare { rhs, .. }) = &mut nan.where_clause {
        *rhs = Operand::Literal(Literal::Number(f64::NAN));
    }
    let reparsed = query(&nan.to_string());
    let Some(openehr::aql::Expr::Compare { rhs, .. }) = &reparsed.where_clause else {
        panic!("{reparsed}");
    };
    assert!(matches!(rhs, Operand::Path(_)), "{rhs:?}");

    let q = query("SELECT c FROM COMPOSITION c WHERE c/a = $x AND c/b = $y AND c/c = $z");
    let error = bind(
        &q,
        &values(&[
            ("x", Literal::Number(f64::NAN)),
            ("y", Literal::Number(f64::INFINITY)),
            ("z", Literal::Number(1.5)),
        ]),
    )
    .unwrap_err();
    assert_eq!(error.not_finite, ["x", "y"]);
    assert!(error.unbound.is_empty() && error.unused.is_empty());
}

#[test]
fn json_scalars_become_literals() {
    assert_eq!(
        literal_from_json(&json!("a'b")),
        Ok(Literal::String("a'b".into()))
    );
    assert_eq!(literal_from_json(&json!(true)), Ok(Literal::Boolean(true)));
    assert_eq!(
        literal_from_json(&json!(false)),
        Ok(Literal::Boolean(false))
    );
    assert_eq!(literal_from_json(&json!(-7)), Ok(Literal::Integer(-7)));
    assert_eq!(literal_from_json(&json!(2.5)), Ok(Literal::Number(2.5)));
    // Written with a fraction, read as a number even when it is whole: the
    // split `openehr::aql`'s lexer makes between `5` and `5.0`.
    let parse = |t: &str| literal_from_json(&serde_json::from_str(t).unwrap());
    assert_eq!(parse("5.0"), Ok(Literal::Number(5.0)));
    assert_eq!(parse("5e2"), Ok(Literal::Number(500.0)));
    assert_eq!(parse("5E-1"), Ok(Literal::Number(0.5)));
    assert_eq!(parse("9223372036854775807"), Ok(Literal::Integer(i64::MAX)));
    assert_eq!(
        parse("-9223372036854775808"),
        Ok(Literal::Integer(i64::MIN))
    );
}

#[test]
fn json_that_is_not_a_scalar_or_does_not_fit_is_refused_by_name() {
    assert_eq!(literal_from_json(&json!(null)), Err(LiteralError::Null));
    assert_eq!(literal_from_json(&json!([1])), Err(LiteralError::Array));
    assert_eq!(
        literal_from_json(&json!({"a": 1})),
        Err(LiteralError::Object)
    );
    let parse = |t: &str| literal_from_json(&serde_json::from_str(t).unwrap());
    assert_eq!(
        parse("9223372036854775808"),
        Err(LiteralError::IntegerOutOfRange(
            "9223372036854775808".into()
        ))
    );
    // Wider than any integer type: refused, not read as a float.
    assert_eq!(
        parse("100000000000000000000000000000"),
        Err(LiteralError::IntegerOutOfRange(
            "100000000000000000000000000000".into()
        ))
    );
    // Past the f64 range: refused, never an infinity. The text is
    // `serde_json`'s, which writes an exponent with its sign (`SJ3`). `literal_from_json`
    // relies on `serde_json` answering `None` here; this pins it.
    assert_eq!(
        parse("1e400"),
        Err(LiteralError::NotFinite("1e+400".into()))
    );
    assert_eq!(
        parse("-1e400"),
        Err(LiteralError::NotFinite("-1e+400".into()))
    );
    assert_eq!(
        parse("1.0e400"),
        Err(LiteralError::NotFinite("1.0e+400".into()))
    );
    assert_eq!(LiteralError::Null.to_string(), "null is not an AQL literal");
    assert_eq!(
        LiteralError::Array.to_string(),
        "an array is not an AQL literal"
    );
    assert_eq!(
        LiteralError::Object.to_string(),
        "an object is not an AQL literal"
    );
    assert_eq!(
        LiteralError::IntegerOutOfRange("1".into()).to_string(),
        "integer 1 does not fit in i64"
    );
    assert_eq!(
        LiteralError::NotFinite("1e400".into()).to_string(),
        "number 1e400 is not a finite f64"
    );
}
