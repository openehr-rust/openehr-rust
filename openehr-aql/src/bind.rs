//! Parameter binding in the tree (`FC4a`), and JSON scalars as literals.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

use openehr::aql::{AqlQuery, Expr, From, IdentifiedPath, Literal, Operand, Predicate};

/// Why [`bind`] refused. Every problem is listed at once, not only the
/// first, so a caller fixes a binding in one attempt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BindError {
    /// Parameters the query uses and no binding supplies.
    pub unbound: Vec<String>,
    /// Bindings the query does not use. Most often a misspelt name, and a
    /// query run with the correctly spelt parameter unbound does not do what
    /// its caller believes (`FC4a`).
    pub unused: Vec<String>,
    /// Bindings to a number that is not finite. `openehr::aql` renders
    /// `f64::NAN` as `NaN.0`, which reparses as a *path*: a value that changed
    /// the query's shape is exactly what binding in the tree exists to prevent.
    pub not_finite: Vec<String>,
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if !self.unbound.is_empty() {
            parts.push(format!(
                "unbound parameter(s): {}",
                dollar_list(&self.unbound)
            ));
        }
        if !self.unused.is_empty() {
            parts.push(format!(
                "binding(s) the query does not use: {}",
                dollar_list(&self.unused)
            ));
        }
        if !self.not_finite.is_empty() {
            parts.push(format!(
                "binding(s) to a number that is not finite: {}",
                dollar_list(&self.not_finite)
            ));
        }
        write!(f, "cannot bind: {}", parts.join("; "))
    }
}

impl std::error::Error for BindError {}

fn dollar_list(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("${n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns `query` with every `$parameter` replaced by the literal bound to
/// its name (`FC4a`).
///
/// The substitution is in the tree: an [`Operand::Parameter`] node becomes an
/// [`Operand::Literal`] node, wherever it stands — a `SELECT` column, a
/// function argument, a `WHERE` comparison, a `MATCHES` set, or a `FROM`
/// predicate. No text is spliced, so a value cannot change the query's shape:
/// rendering escapes a string literal, and it parses back as one string.
///
/// # Errors
///
/// Returns [`BindError`] listing, by name, every parameter the query uses
/// that `values` does not bind, every binding the query does not use, and
/// every binding to a non-finite number. Nothing is substituted unless all
/// three lists are empty.
///
/// ```
/// use std::collections::BTreeMap;
/// use openehr::aql::{AqlQuery, Literal};
///
/// let query: AqlQuery = "SELECT c FROM COMPOSITION c WHERE c/a = $a".parse().unwrap();
/// let typo = BTreeMap::from([("A".to_owned(), Literal::Integer(1))]);
/// let refused = openehr_aql::bind(&query, &typo).unwrap_err();
/// assert_eq!(refused.unbound, ["a"]);
/// assert_eq!(refused.unused, ["A"]);
/// ```
pub fn bind(query: &AqlQuery, values: &BTreeMap<String, Literal>) -> Result<AqlQuery, BindError> {
    let used: BTreeSet<&str> = query.parameters().into_iter().collect();
    let refusal = BindError {
        // In first-use order, as `parameters` gives them.
        unbound: query
            .parameters()
            .into_iter()
            .filter(|name| !values.contains_key(*name))
            .map(str::to_owned)
            .collect(),
        unused: values
            .keys()
            .filter(|name| !used.contains(name.as_str()))
            .cloned()
            .collect(),
        not_finite: values
            .iter()
            .filter(|(_, value)| matches!(value, Literal::Number(n) if !n.is_finite()))
            .map(|(name, _)| name.clone())
            .collect(),
    };
    if refusal != BindError::default() {
        return Err(refusal);
    }
    let mut bound = query.clone();
    for column in &mut bound.columns {
        bind_operand(&mut column.expr, values);
    }
    bind_from(&mut bound.from, values);
    if let Some(condition) = &mut bound.where_clause {
        bind_expr(condition, values);
    }
    for term in &mut bound.order_by {
        bind_path(&mut term.path, values);
    }
    Ok(bound)
}

fn bind_operand(operand: &mut Operand, values: &BTreeMap<String, Literal>) {
    match operand {
        Operand::Parameter(name) => {
            // Every used name was checked to be bound before any substitution,
            // so this lookup succeeds; a miss would leave the parameter in
            // place rather than invent a value.
            if let Some(value) = values.get(name.as_str()) {
                *operand = Operand::Literal(value.clone());
            }
        }
        Operand::Function { args, .. } => {
            for arg in args {
                bind_operand(arg, values);
            }
        }
        Operand::Path(path) => bind_path(path, values),
        Operand::Literal(_) => {}
    }
}

/// Binds the condition of a predicate on a path's root alias
/// (`c[name/value = $name]/uid`, `Q12.9h`), which [`AqlQuery::parameters`]
/// reports and so must be substituted like any other use.
fn bind_path(path: &mut IdentifiedPath, values: &BTreeMap<String, Literal>) {
    if let Some(Predicate::Standard(condition)) = &mut path.predicate {
        bind_expr(condition, values);
    }
}

fn bind_expr(expr: &mut Expr, values: &BTreeMap<String, Literal>) {
    match expr {
        Expr::Compare { lhs, rhs, .. } => {
            bind_operand(lhs, values);
            bind_operand(rhs, values);
        }
        Expr::MatchesSet { lhs, values: set } => {
            bind_operand(lhs, values);
            for value in set {
                bind_operand(value, values);
            }
        }
        Expr::And(a, b) | Expr::Or(a, b) => {
            bind_expr(a, values);
            bind_expr(b, values);
        }
        Expr::Not(a) => bind_expr(a, values),
        Expr::Exists(path) => bind_path(path, values),
    }
}

fn bind_from(from: &mut From, values: &BTreeMap<String, Literal>) {
    match from {
        From::Class(class) => {
            if let Some(Predicate::Standard(condition)) = &mut class.predicate {
                bind_expr(condition, values);
            }
        }
        From::Contains { left, right, .. } | From::And(left, right) | From::Or(left, right) => {
            bind_from(left, values);
            bind_from(right, values);
        }
    }
}

/// Why a JSON value is not an AQL literal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LiteralError {
    /// `null`: AQL has no null literal.
    #[error("null is not an AQL literal")]
    Null,
    /// An array: AQL has no array literal.
    #[error("an array is not an AQL literal")]
    Array,
    /// An object: AQL has no object literal.
    #[error("an object is not an AQL literal")]
    Object,
    /// A whole number outside `i64`, the range of [`Literal::Integer`]. It is
    /// refused, not turned into a float: that would change the value
    /// (`RCA-P-8`).
    #[error("integer {0} does not fit in i64")]
    IntegerOutOfRange(String),
    /// A number with a fraction or exponent that is not a finite `f64`.
    #[error("number {0} is not a finite f64")]
    NotFinite(String),
}

/// Converts a JSON scalar into the [`Literal`] to bind.
///
/// A string becomes [`Literal::String`], `true`/`false` [`Literal::Boolean`],
/// a number written without `.`, `e` or `E` [`Literal::Integer`], and any
/// other number [`Literal::Number`]. That is the split `openehr::aql`'s own
/// lexer makes between `5` and `5.0`, so `--param n=5` binds what `= 5`
/// would have meant. A fractional number is read as `f64`, as the lexer reads
/// one.
///
/// # Errors
///
/// Returns [`LiteralError`] naming `null`, an array or an object, and a
/// number that does not fit its literal type.
///
/// ```
/// use openehr::aql::Literal;
/// use openehr_aql::literal_from_json;
///
/// assert_eq!(literal_from_json(&serde_json::json!(5)), Ok(Literal::Integer(5)));
/// assert!(literal_from_json(&serde_json::json!(null)).is_err());
/// ```
pub fn literal_from_json(value: &serde_json::Value) -> Result<Literal, LiteralError> {
    use serde_json::Value;
    match value {
        Value::Null => Err(LiteralError::Null),
        Value::Array(_) => Err(LiteralError::Array),
        Value::Object(_) => Err(LiteralError::Object),
        Value::Bool(b) => Ok(Literal::Boolean(*b)),
        Value::String(s) => Ok(Literal::String(s.clone())),
        Value::Number(n) => {
            // With `arbitrary_precision` the number keeps the text it was
            // written as, which is what decides integer against fraction.
            let text = n.to_string();
            if text.contains(['.', 'e', 'E']) {
                // `as_f64` answers `None` for a value past the `f64` range
                // (`1e400`) rather than an infinity, so nothing non-finite
                // comes back. A guard here could never fire, and so could never
                // be tested; `tests/bind.rs` pins the behaviour instead, so a
                // `serde_json` that changed it would fail there (`RCA-P-9`).
                n.as_f64()
                    .map(Literal::Number)
                    .ok_or(LiteralError::NotFinite(text))
            } else {
                n.as_i64()
                    .map(Literal::Integer)
                    .ok_or(LiteralError::IntegerOutOfRange(text))
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_every_problem_in_one_message() {
        let error = BindError {
            unbound: vec!["a".into(), "b".into()],
            unused: vec!["c".into()],
            not_finite: vec!["d".into()],
        };
        assert_eq!(
            error.to_string(),
            "cannot bind: unbound parameter(s): $a, $b; binding(s) the query does not use: $c; \
             binding(s) to a number that is not finite: $d"
        );
    }

    #[test]
    fn a_refusal_lists_only_the_problems_it_has() {
        let only = |unbound: &[&str], unused: &[&str], not_finite: &[&str]| {
            let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
            BindError {
                unbound: own(unbound),
                unused: own(unused),
                not_finite: own(not_finite),
            }
            .to_string()
        };
        assert_eq!(
            only(&["a"], &[], &[]),
            "cannot bind: unbound parameter(s): $a"
        );
        assert_eq!(
            only(&[], &["b"], &[]),
            "cannot bind: binding(s) the query does not use: $b"
        );
        assert_eq!(
            only(&[], &[], &["c"]),
            "cannot bind: binding(s) to a number that is not finite: $c"
        );
    }

    #[test]
    fn a_parameter_with_no_value_is_left_in_place_rather_than_invented() {
        // Unreachable through `bind`, which refuses first; this pins the
        // fallback of the lookup itself.
        let mut operand = Operand::Parameter("p".into());
        bind_operand(&mut operand, &BTreeMap::new());
        assert_eq!(operand, Operand::Parameter("p".into()));
    }
}
