//! The inventory of a query (`FC4`), and its canonical text.

use openehr::aql::{AqlError, AqlQuery, Expr, IdentifiedPath, Operand, Predicate};
use serde::Serialize;

/// What a query touches, read from its tree after it has parsed and passed
/// [`AqlQuery::check`] (`FC4`).
///
/// Every field is read from `openehr::aql`'s tree or computed by one of its
/// functions; nothing here is a judgement of this crate's own (`FC1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Analysis {
    /// The canonical text: the tree rendered by `openehr::aql`'s `Display`.
    pub canonical: String,
    /// Whether `SELECT DISTINCT` was written.
    pub distinct: bool,
    /// The `TOP n` count, if any.
    pub top: Option<u64>,
    /// The `LIMIT` count, if any.
    pub limit: Option<u64>,
    /// The `OFFSET` count, if any.
    pub offset: Option<u64>,
    /// Each class of the `FROM` containment tree, in the order written.
    pub from: Vec<FromClass>,
    /// Every archetype id the query names, as [`AqlQuery::archetype_ids`]
    /// returns them: each class's archetype predicate, then those on a path's
    /// root alias (`c[openEHR-…]/uid`, `Q12.9h`). An authorisation check
    /// reads this list (`Q12.13`).
    pub archetype_ids: Vec<String>,
    /// Every `$parameter`, deduplicated, in first-use order
    /// ([`AqlQuery::parameters`]).
    pub parameters: Vec<String>,
    /// Every identified path of `SELECT`, `WHERE` and `ORDER BY`, grouped by
    /// the alias it is rooted at.
    pub paths: Vec<AliasPaths>,
}

/// One class of the `FROM` containment tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FromClass {
    /// The RM class name as written, such as `COMPOSITION`.
    pub rm_type: String,
    /// The alias bound to it, if any.
    pub alias: Option<String>,
    /// The archetype id of an archetype predicate (`[openEHR-EHR-…]`), if
    /// any. This is the list [`AqlQuery::archetype_ids`] returns, kept beside
    /// the class it narrows.
    pub archetype_id: Option<String>,
    /// A standard predicate (`[ehr_id/value = $ehrUid]`), rendered, if any.
    /// A node-id shorthand (`[at0001]`) is one of these: `openehr::aql`
    /// reads it as the condition it abbreviates, never as an archetype id.
    pub condition: Option<String>,
    /// The paths the standard predicate reads. They are relative to this
    /// class, not rooted at an alias, so they are listed here rather than in
    /// [`Analysis::paths`].
    pub condition_paths: Vec<String>,
    /// `LATEST_VERSION` or `ALL_VERSIONS`, for a `VERSION` class with one of
    /// those predicates (`Q12.9g`).
    pub versions: Option<String>,
}

/// The identified paths rooted at one alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AliasPaths {
    /// The `FROM` alias.
    pub alias: String,
    /// Each path, as rendered, deduplicated, in first-use order. A bare alias
    /// (`SELECT c`) is listed as itself. Empty when `FROM` binds an alias
    /// nothing reads: that is information, not a finding.
    pub paths: Vec<String>,
}

/// Parses `text`, checks it, and returns its inventory (`FC4`).
///
/// # Errors
///
/// Returns `openehr::aql`'s [`AqlError`] when the text does not parse, or
/// when [`AqlQuery::check`] refuses it (a path rooted at an alias `FROM`
/// does not bind). This function adds no refusal of its own (`FC1`).
///
/// ```
/// let analysis = openehr_aql::analyse(
///     "SELECT c/uid/value FROM EHR e[ehr_id/value = $ehrUid] \
///      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 5",
/// ).unwrap();
/// assert_eq!(analysis.parameters, ["ehrUid"]);
/// assert_eq!(analysis.from[1].archetype_id.as_deref(), Some("openEHR-EHR-COMPOSITION.encounter.v1"));
/// assert_eq!(analysis.limit, Some(5));
/// ```
pub fn analyse(text: &str) -> Result<Analysis, AqlError> {
    let query: AqlQuery = text.parse()?;
    query.check()?;
    Ok(inventory(&query))
}

/// Returns the canonical text of `text`: its tree, rendered by
/// `openehr::aql`'s `Display` (`FC4`).
///
/// It parses and does **not** run [`AqlQuery::check`]: formatting a query
/// says nothing about whether it is sound, and a formatter that refused an
/// unbound alias could not be used to tidy the query that has one. Use
/// [`analyse`] for the verdict.
///
/// The result parses to a tree equal to the original's. That is a property
/// of `openehr::aql`'s renderer, which `tests/format.rs` checks; a construct
/// that does not round-trip is a finding against it, not something this
/// function works around.
///
/// # Errors
///
/// Returns [`AqlError`] when the text does not parse.
///
/// ```
/// assert_eq!(
///     openehr_aql::format("select c/uid from COMPOSITION c order by c/uid asc limit 1").unwrap(),
///     "SELECT c/uid FROM COMPOSITION c ORDER BY c/uid LIMIT 1",
/// );
/// ```
pub fn format(text: &str) -> Result<String, AqlError> {
    let query: AqlQuery = text.parse()?;
    Ok(query.to_string())
}

/// Builds the inventory of an already-checked query.
fn inventory(query: &AqlQuery) -> Analysis {
    let from = query
        .from
        .classes()
        .into_iter()
        .map(|class| {
            let mut versions = None;
            let (archetype_id, condition, condition_paths) = match &class.predicate {
                Some(Predicate::Archetype(id)) => (Some(id.clone()), None, Vec::new()),
                Some(Predicate::Standard(expr)) => {
                    let mut found = Vec::new();
                    expr_paths(expr, &mut found);
                    (None, Some(expr.to_string()), rendered(&found))
                }
                Some(Predicate::LatestVersion) => {
                    versions = Some("LATEST_VERSION".to_owned());
                    (None, None, Vec::new())
                }
                Some(Predicate::AllVersions) => {
                    versions = Some("ALL_VERSIONS".to_owned());
                    (None, None, Vec::new())
                }
                None => (None, None, Vec::new()),
            };
            FromClass {
                rm_type: class.rm_type.clone(),
                alias: class.alias.clone(),
                archetype_id,
                condition,
                condition_paths,
                versions,
            }
        })
        .collect();

    let mut found = Vec::new();
    for column in &query.columns {
        operand_paths(&column.expr, &mut found);
    }
    if let Some(condition) = &query.where_clause {
        expr_paths(condition, &mut found);
    }
    for term in &query.order_by {
        found.push(&term.path);
    }
    // One group per alias `FROM` binds, in the order written, so an alias
    // nothing reads is still listed. Then any root that is not a bound
    // alias: `check` has passed, so there is none, but a path is never
    // dropped on that assumption — an inventory that silently omitted a path
    // would under-report what the query reads.
    let mut roots: Vec<String> = Vec::new();
    for alias in query.aliases() {
        push_unique(&mut roots, alias.to_owned());
    }
    for path in &found {
        push_unique(&mut roots, path.root.clone());
    }
    let groups = roots
        .into_iter()
        .map(|alias| {
            let rooted: Vec<&IdentifiedPath> = found
                .iter()
                .copied()
                .filter(|path| path.root == alias)
                .collect();
            AliasPaths {
                paths: rendered(&rooted),
                alias,
            }
        })
        .collect();

    Analysis {
        canonical: query.to_string(),
        distinct: query.distinct,
        top: query.top,
        limit: query.limit,
        offset: query.offset,
        from,
        archetype_ids: query
            .archetype_ids()
            .into_iter()
            .map(str::to_owned)
            .collect(),
        parameters: query.parameters().into_iter().map(str::to_owned).collect(),
        paths: groups,
    }
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// The paths, rendered and deduplicated in first-use order.
fn rendered(paths: &[&IdentifiedPath]) -> Vec<String> {
    let mut out = Vec::new();
    for path in paths {
        push_unique(&mut out, path.to_string());
    }
    out
}

/// Collects the identified paths of an operand, including a function's
/// arguments. Free functions, as in `openehr::aql`: the tree is recursive.
fn operand_paths<'a>(operand: &'a Operand, out: &mut Vec<&'a IdentifiedPath>) {
    match operand {
        Operand::Path(path) => out.push(path),
        Operand::Function { args, .. } => {
            for arg in args {
                operand_paths(arg, out);
            }
        }
        Operand::Literal(_) | Operand::Parameter(_) => {}
    }
}

/// Collects the identified paths of a condition.
fn expr_paths<'a>(expr: &'a Expr, out: &mut Vec<&'a IdentifiedPath>) {
    match expr {
        Expr::Compare { lhs, rhs, .. } => {
            operand_paths(lhs, out);
            operand_paths(rhs, out);
        }
        Expr::MatchesSet { lhs, values } => {
            operand_paths(lhs, out);
            for value in values {
                operand_paths(value, out);
            }
        }
        Expr::Exists(path) => out.push(path),
        Expr::And(a, b) | Expr::Or(a, b) => {
            expr_paths(a, out);
            expr_paths(b, out);
        }
        Expr::Not(a) => expr_paths(a, out),
    }
}
