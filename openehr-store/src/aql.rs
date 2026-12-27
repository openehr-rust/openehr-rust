//! Executes the bounded AQL subset `db:P6.20`–`P6.24` define.
//!
//! This is the reversal `db:S1.6` records: not general AQL execution — that
//! still needs an archetype engine this tree does not have (`lib:A-40`) — but
//! one `EHR`, one archetype-predicated containment level, `WHERE`/`SELECT`/
//! `ORDER BY` over scalar leaves. It parses nothing itself:
//! [`openehr::aql::AqlQuery`] is the only parser, [`AqlQuery::check`] the only
//! alias check, and everything here either recognises a query as inside the
//! bounded subset or refuses it by name (`db:P6.24`) before this module issues
//! a single call to [`Store`].
//!
//! # Why the executor lives here and not in an engine crate
//!
//! [`Store::find_compositions_by_archetype`] and [`Store::latest_version`]
//! are all this module calls, and both are already engine-agnostic trait
//! methods. Nothing here is SQL, so nothing here needs a driver — nothing
//! here needs to be written six times, and [`crate::conformance::run_aql`]
//! runs it against every engine that has a [`Store`]: `SQLite` and
//! `PostgreSQL` today.
//!
//! `latest_version`, not `get_version` on the index row's own version uid:
//! `openehr_composition_index` keeps one row per version ever committed with
//! content, never rewritten or removed by a later amendment or a deletion
//! (`db:H5.2`), so a candidate's indexed version can be stale. Reading a
//! container's *current* version is what "the composition in this record"
//! has to mean.

use crate::error::{Result, StoreError};
use crate::store::Store;
use openehr::aql::{
    AqlQuery, ClassExpr, CompareOp, Direction, Expr, From as AqlFrom, IdentifiedPath, Literal,
    Operand, Predicate,
};
use openehr::base::iso8601::{Date, DateTime, Duration, Time};
use openehr::base::{HierObjectId, ObjectVersionId};
use openehr::path::{Node, Pathable as _, Scalar};
use openehr::rm::common::Locatable as _;
use openehr::rm::data_types::DataValue;
use openehr::rm::ehr::Composition;
use std::cmp::Ordering;
use std::collections::HashMap;

/// One value in a result row: an owned copy of a [`Scalar`], or the absence
/// of a match (`db:P6.22`).
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// A string.
    Str(String),
    /// A number.
    Number(f64),
    /// An integer.
    Integer(i64),
    /// A boolean.
    Boolean(bool),
    /// The path this column or `ORDER BY` term names matched nothing on
    /// this composition.
    Null,
}

/// Converts a resolved [`Scalar`] into an owned [`Cell`].
///
/// `Scalar` is `#[non_exhaustive]`: a wildcard is required, and it refuses
/// rather than guesses. A future scalar kind this executor has never heard
/// of is exactly the shape of gap `db:P6.22` already refuses for a
/// non-`Scalar` `Node` — silently mapping it to some existing `Cell` variant
/// would be the same wrong answer as skipping the check entirely.
fn scalar_to_cell(value: Scalar<'_>, version_uid: &str) -> Result<Cell> {
    match value {
        Scalar::Str(s) => Ok(Cell::Str(s.to_owned())),
        Scalar::Number(n) => Ok(Cell::Number(n)),
        Scalar::Integer(i) => Ok(Cell::Integer(i)),
        Scalar::Boolean(b) => Ok(Cell::Boolean(b)),
        _ => Err(unsupported(format!(
            "a path on version {version_uid} matched a scalar kind this executor \
             does not recognise"
        ))),
    }
}

/// A date, time, date-time or duration a path ended at, kept beside its text so
/// that it is compared as what it means and not as characters (`db:P6.27`).
///
/// Decided by the class of the value the path names, never by whether the text
/// looks like a date: a `DV_TEXT` of `2024` stays text.
#[derive(Debug, Clone, PartialEq)]
enum Temporal {
    Date(Date),
    Time(Time),
    DateTime(DateTime),
    Duration(Duration),
}

impl Temporal {
    /// The temporal value a node is, if it is one.
    fn of(node: &Node<'_>) -> Option<Self> {
        match *node {
            Node::DateTime(t) | Node::DataValue(DataValue::DateTime(t)) => {
                Some(Self::DateTime(t.value().clone()))
            }
            Node::Duration(d) | Node::DataValue(DataValue::Duration(d)) => {
                Some(Self::Duration(d.value().clone()))
            }
            Node::DataValue(DataValue::Date(d)) => Some(Self::Date(d.value().clone())),
            Node::DataValue(DataValue::Time(t)) => Some(Self::Time(t.value().clone())),
            _ => None,
        }
    }

    /// Reads a caller's text as the same kind of value as `self`.
    fn read_alike(&self, text: &str) -> Option<Self> {
        match self {
            Self::Date(_) => text.parse().ok().map(Self::Date),
            Self::Time(_) => text.parse().ok().map(Self::Time),
            Self::DateTime(_) => text.parse().ok().map(Self::DateTime),
            Self::Duration(_) => text.parse().ok().map(Self::Duration),
        }
    }

    /// The library's own partial order (`lib:D3.14`): `None` where none is
    /// established, values of two different classes included.
    fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Date(a), Self::Date(b)) => a.semantic_cmp(b),
            (Self::Time(a), Self::Time(b)) => a.semantic_cmp(b),
            (Self::DateTime(a), Self::DateTime(b)) => a.semantic_cmp(b),
            (Self::Duration(a), Self::Duration(b)) => a.semantic_cmp(b),
            _ => None,
        }
    }

    /// Where a class sorts among the others in `ORDER BY`.
    fn rank(&self) -> u8 {
        match self {
            Self::Date(_) => 0,
            Self::Time(_) => 1,
            Self::DateTime(_) => 2,
            Self::Duration(_) => 3,
        }
    }

    /// The order `ORDER BY` uses, which must also hold across three values and
    /// more. A date with no time of day has no offset, so ordering it by its
    /// calendar day among values ordered by UTC instant can run in a circle;
    /// that pair is refused.
    fn sort_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::DateTime(a), Self::DateTime(b)) if a.time().is_some() != b.time().is_some() => {
                None
            }
            _ if self.rank() == other.rank() => self.semantic_cmp(other),
            _ => Some(self.rank().cmp(&other.rank())),
        }
    }
}

/// A value to compare or sort by: what a column would show, and what it means
/// when that is a date or time.
#[derive(Debug, Clone, PartialEq)]
struct Operated {
    cell: Cell,
    temporal: Option<Temporal>,
}

impl From<Cell> for Operated {
    fn from(cell: Cell) -> Self {
        Self {
            cell,
            temporal: None,
        }
    }
}

/// Two dates or times that have no established order (`lib:D3.14`).
#[derive(Debug, PartialEq)]
struct Unordered;

/// The result of executing a query.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueryResult {
    /// Column headers, in `SELECT` order: the `AS` alias, or the path text
    /// verbatim when none was given.
    pub columns: Vec<String>,
    /// One row per matched composition, `WHERE`-filtered and
    /// `ORDER BY`-sorted, `OFFSET`-skipped and `LIMIT`-truncated.
    pub rows: Vec<Vec<Cell>>,
}

/// A refusal naming the construct, built for [`StoreError::AqlUnsupported`].
fn unsupported(detail: String) -> StoreError {
    StoreError::AqlUnsupported(detail)
}

/// An identifier the caller wrote, as a refusal may name it (`lib:X11.7a`):
/// truncated by the library's own rule, so there is one limit and not two.
fn echo(identifier: &str) -> String {
    openehr::ParseError::new("AQL", "identifier", identifier).input
}

/// A path as a refusal may name it (`lib:X11.7`, `db:D-50`): everything up to
/// its first predicate. A predicate can compare against any literal the caller
/// wrote, a patient's name included, and the message reaches a response and a
/// log. Cutting at the first `[`, rather than editing each predicate out,
/// needs no knowledge of how a quoted `]` inside one would nest.
fn named(path: &IdentifiedPath) -> String {
    let text = path.to_string();
    match text.split_once('[') {
        Some((before, _)) => format!("{}[…]", echo(before)),
        None => echo(&text),
    }
}

/// A `LIMIT` or `OFFSET` as a row count, or the refusal naming which clause
/// did not fit. Generic over the source type so that a test can hand it a
/// value that does not fit on *this* platform: on a 64-bit target no `u64`
/// the parser produces ever fails, which left the refusal unrun
/// (`W0.41`: a platform-specific path is still in the denominator).
fn row_count<N>(n: N, clause: &str) -> Result<usize>
where
    N: Copy + std::fmt::Display + TryInto<usize>,
{
    n.try_into().map_err(|_| {
        unsupported(format!(
            "{clause} {n} does not fit a row count on this platform"
        ))
    })
}

/// The EHR a query is scoped to, resolved from its `EHR e[ehr_id/value=…]`
/// predicate and the supplied parameters, without touching a store.
///
/// A caller that must account for a read (`db:PR12.5`) needs to name the record
/// it read, and the only place that EHR is stated is inside the query. Making
/// each caller re-derive it from the parsed text would put a second copy of
/// this module's own scoping rule outside it, where the two would drift.
///
/// # Errors
///
/// [`StoreError::AqlUnsupported`] when the query has no single-`EHR`
/// containment or its `EHR` predicate is not `ehr_id/value = <string>`, which
/// are the same refusals [`execute`] makes first.
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
///
/// use openehr::aql::{AqlQuery, Literal};
/// use openehr_store::aql::scoped_ehr;
///
/// let query: AqlQuery = "SELECT c/name/value FROM EHR e[ehr_id/value = $ehr] \
///      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10"
///     .parse()?;
/// let params = HashMap::from([(
///     "ehr".to_owned(),
///     Literal::String("7d44b88c-4199-4bad-97dc-d78268e01398".to_owned()),
/// )]);
/// assert_eq!(scoped_ehr(&query, &params)?, "7d44b88c-4199-4bad-97dc-d78268e01398");
///
/// // A query over every EHR names no record, and is refused before any read.
/// let unscoped: AqlQuery = "SELECT c/name/value FROM EHR e \
///      CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10"
///     .parse()?;
/// assert!(scoped_ehr(&unscoped, &params).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
// Same reason as `execute` below: a caller's own map.
#[allow(clippy::implicit_hasher)]
pub fn scoped_ehr(query: &AqlQuery, params: &HashMap<String, Literal>) -> Result<String> {
    let (ehr_class, _) = single_containment(&query.from)?;
    ehr_id_from_predicate(ehr_class, params)
}

/// Executes `query` against `store`, binding `$name` parameters from `params`.
///
/// # Errors
///
/// Returns [`StoreError::AqlUnsupported`] if `query` uses anything outside
/// the bounded subset `db:P6.20`–`P6.24` state, naming the construct — or,
/// for the two outcomes that depend on stored content rather than the query
/// text (an ambiguous or non-scalar path match, `db:P6.22`), naming the path
/// and the container once a candidate composition is actually read. Returns
/// the store's own error if a lookup fails, or [`StoreError::Json`] if a
/// candidate's canonical JSON does not parse as a `COMPOSITION`.
///
/// With the default work budget, [`DEFAULT_CANDIDATE_BUDGET`]; see
/// [`execute_with_budget`].
// Same reason as `execute_with_budget` below: a caller's own map.
#[allow(clippy::implicit_hasher)]
pub fn execute(
    store: &dyn Store,
    query: &AqlQuery,
    params: &HashMap<String, Literal>,
) -> Result<QueryResult> {
    execute_with_budget(store, query, params, DEFAULT_CANDIDATE_BUDGET)
}

/// The most archetype-index rows [`execute`] examines for one query
/// (`db:P6.26`).
///
/// One row per content-bearing version, so a composition amended ten times
/// counts eleven. Each costs a version read and a JSON decode. Set so that an
/// ordinary chart (hundreds of encounters, each amended a few times) is well
/// inside it. The number was chosen, not measured.
pub const DEFAULT_CANDIDATE_BUDGET: usize = 10_000;

/// [`execute`] with an explicit work budget (`db:P6.26`).
///
/// # Errors
///
/// As [`execute`], and [`StoreError::AqlBudgetExceeded`] when the query
/// has more than `budget` candidates. That is checked before any content is
/// read.
/// # Panics
///
/// Never: once an `OBJECT_VERSION_ID` parses, its object component is already
/// a `UID`; wrapping that UID as a bare `HIER_OBJECT_ID` adds no extension that
/// could fail validation.
// Long on purpose, the same reason `SqliteStore::commit_composition` gives:
// this is the whole planning pass — one gate per clause, in the order a
// query is written — and splitting it into a dozen helpers would hide the
// order, which is itself part of what `db:P6.24` requires callers be able
// to see reasoned about.
#[allow(clippy::too_many_lines)]
// A caller's own parameter map, built however it likes; requiring the
// default hasher's generic parameter here for one function's sake is
// friction `openehr-axa`'s own eventual caller would have to carry too.
#[allow(clippy::implicit_hasher)]
pub fn execute_with_budget(
    store: &dyn Store,
    query: &AqlQuery,
    params: &HashMap<String, Literal>,
    budget: usize,
) -> Result<QueryResult> {
    // The library's own alias check, first: every path in `columns`,
    // `order_by`, and `where_clause` must root at a bound alias before this
    // module asks any narrower question of it.
    query.check().map_err(|e| unsupported(e.to_string()))?;

    if query.distinct {
        return Err(unsupported("DISTINCT".to_owned()));
    }
    if query.top.is_some() {
        return Err(unsupported("TOP".to_owned()));
    }
    let Some(limit) = query.limit else {
        return Err(unsupported(
            "a query with no LIMIT (db:P6.15, db:P6.7: no unbounded result set)".to_owned(),
        ));
    };

    let (ehr_class, composition_class) = single_containment(&query.from)?;
    if !ehr_class.rm_type.eq_ignore_ascii_case("EHR") {
        return Err(unsupported(format!(
            "FROM must start from EHR, not {}",
            echo(&ehr_class.rm_type)
        )));
    }
    if !composition_class
        .rm_type
        .eq_ignore_ascii_case("COMPOSITION")
    {
        return Err(unsupported(format!(
            "the contained class must be COMPOSITION, not {}",
            echo(&composition_class.rm_type)
        )));
    }
    let Some(composition_alias) = composition_class.alias.as_deref() else {
        return Err(unsupported("COMPOSITION must be aliased".to_owned()));
    };
    let Some(Predicate::Archetype(archetype_id)) = &composition_class.predicate else {
        return Err(unsupported(
            "COMPOSITION must be predicated by a bare archetype id, such as [openEHR-EHR-COMPOSITION.encounter.v1]".to_owned(),
        ));
    };

    let ehr_id_text = ehr_id_from_predicate(ehr_class, params)?;
    let ehr_id = ehr_id_text
        .parse()
        .map_err(|_| unsupported("malformed ehr_id".to_owned()))?;

    // SELECT: every column a bare path rooted at the COMPOSITION alias.
    let mut headers = Vec::with_capacity(query.columns.len());
    let mut select_paths = Vec::with_capacity(query.columns.len());
    for (index, column) in query.columns.iter().enumerate() {
        let Operand::Path(p) = &column.expr else {
            // By position: the expression may itself be the literal.
            return Err(unsupported(format!(
                "SELECT column {} is not a bare path — this executor projects paths only, \
                 no literals, parameters, or function calls",
                index + 1
            )));
        };
        require_root(p, composition_alias)?;
        headers.push(column.alias.clone().unwrap_or_else(|| p.to_string()));
        select_paths.push(p);
    }

    // ORDER BY: every term a bare path rooted at the same alias.
    for term in &query.order_by {
        require_root(&term.path, composition_alias)?;
    }

    // Check both sides of every WHERE expression before the index lookup.
    // An empty chart or a short-circuit must not hide a missing binding.
    if let Some(w) = &query.where_clause {
        check_expr(w, composition_alias, params)?;
    }

    // `db:P6.26`: count before reading any content, and refuse above the
    // budget rather than examine a subset (`db:P6.15`). A zero-row page checks
    // `total` without materialising `budget + 1` index rows when the query is
    // already over budget; a second bounded read fetches the rows only when
    // the count fits (and re-checks `page.total` in case the index grew).
    let mut page = store.find_compositions_by_archetype_page(&ehr_id, archetype_id, 0, 0)?;
    if page.total <= budget {
        page = store.find_compositions_by_archetype_page(&ehr_id, archetype_id, 0, budget)?;
    }
    if page.total > budget {
        return Err(StoreError::AqlBudgetExceeded {
            candidates: page.total,
            budget,
        });
    }
    let candidates = page.rows;

    let mut matched: Vec<(Vec<Cell>, Vec<Operated>)> = Vec::new();
    // Containers already answered. The index has one row per content-bearing
    // *version* (its primary key is `version_uid`), so an amended container
    // appears once per version it has had; each row resolves, below, to the
    // same current version, and without this a composition amended twice came
    // back three times (`db:D-20`). Keyed by container, **not** by anything
    // read from the content: two real encounters that happen to share a
    // display name are two rows, and deduplicating on the value would merge
    // them.
    let mut answered: std::collections::HashSet<String> = std::collections::HashSet::new();
    for candidate in &candidates {
        // The index row names the version it was *built from* — not
        // necessarily the container's current one. A container amended, or
        // logically deleted (`db:H5.2`), since the row was written still has
        // a row for every version it has had (`openehr_composition_index`'s
        // own primary key is `version_uid`, and nothing here rewrites or
        // removes an older row when a newer version is committed). Reading
        // `candidate.version_uid` directly would answer with stale or
        // withdrawn content; `latest_version` on its *container* is what
        // AQL means by "the composition in this record" — its current
        // state, never a snapshot from whenever it happened to be indexed.
        let indexed: ObjectVersionId =
            candidate
                .version_uid
                .parse()
                .map_err(|_| StoreError::Engine {
                    engine: "aql",
                    message: format!(
                        "the archetype index named a malformed version uid: {}",
                        candidate.version_uid
                    ),
                })?;
        // Parsing the OBJECT_VERSION_ID above already proved its object part is
        // a UID. A bare HIER_OBJECT_ID adds no fallible extension of its own.
        let container = HierObjectId::new(indexed.object_id().clone(), None)
            .expect("a bare UID is always a valid HIER_OBJECT_ID");
        if !answered.insert(container.to_string()) {
            continue;
        }
        let version = store.latest_version_in(&ehr_id, &container, "COMPOSITION")?;
        // A logical deletion (`db:H5.2`) is not a row any query can match, the
        // same as if it had never been committed. The flag is asked as well as
        // the content: a row written before `db:D-37` was fixed can say deleted
        // and still hold a document, and an append-only table keeps it.
        let Some(json) = version.data_json.as_deref().filter(|_| !version.is_deleted) else {
            continue;
        };
        let composition: Composition = serde_json::from_str(json)?;

        // The index row said this container *was* of the requested archetype
        // when that version was written. What AQL answers about is the current
        // content, and an amendment can change the archetype, so ask it of the
        // content (`db:D-20`). Compared as text, the same way the index
        // column was filled (`CompositionIndexRow::project`).
        if composition
            .archetype_details()
            .map(|d| d.archetype_id().to_string())
            .as_deref()
            != Some(archetype_id.as_str())
        {
            continue;
        }

        if let Some(w) = &query.where_clause
            && !eval_expr(w, &composition, params, &version.uid)?
        {
            continue;
        }

        let mut row = Vec::with_capacity(select_paths.len());
        for p in &select_paths {
            row.push(resolve_scalar(&composition, p, &version.uid)?);
        }
        let mut key = Vec::with_capacity(query.order_by.len());
        for term in &query.order_by {
            key.push(resolve(&composition, &term.path, &version.uid)?);
        }
        matched.push((row, key));
    }

    // Sort the least significant term first. Each stable pass preserves
    // the preceding order among rows tied on the current term.
    for (i, term) in query.order_by.iter().enumerate().rev() {
        matched = sort_established(matched, &|a, b| {
            let ord = sort_order(&a.1[i], &b.1[i])?;
            Some(if term.direction == Direction::Descending {
                ord.reverse()
            } else {
                ord
            })
        })
        .ok_or_else(|| {
            unsupported(format!(
                "ORDER BY `{}` meets two dates or times with no established order: they \
                 differ in precision, or only one has a UTC offset (db:P6.27)",
                named(&term.path)
            ))
        })?;
    }

    // RCA-IN-2: an OFFSET or LIMIT that does not fit `usize` is refused, not
    // replaced by a stand-in. An absent OFFSET is `0` (AQL: no skip).
    let offset = match query.offset {
        None => 0, // RCA-IN-3: absent only, AQL: no OFFSET means no skip
        Some(n) => row_count(n, "OFFSET")?,
    };
    let limit = row_count(limit, "LIMIT")?;
    let rows = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(row, _)| row)
        .collect();

    Ok(QueryResult {
        columns: headers,
        rows,
    })
}

/// Destructures `from` into `(EHR class, COMPOSITION class)`, refusing
/// anything but one `CONTAINS` between two bare classes (`db:P6.21`).
fn single_containment(from: &AqlFrom) -> Result<(&ClassExpr, &ClassExpr)> {
    let AqlFrom::Contains {
        left,
        negated: false,
        right,
    } = from
    else {
        return Err(unsupported(
            "FROM must be exactly EHR CONTAINS COMPOSITION".to_owned(),
        ));
    };
    let AqlFrom::Class(left) = left.as_ref() else {
        return Err(unsupported(
            "FROM's containing side must be a bare EHR class".to_owned(),
        ));
    };
    let AqlFrom::Class(right) = right.as_ref() else {
        return Err(unsupported(
            "FROM's contained side must be a bare COMPOSITION class".to_owned(),
        ));
    };
    Ok((left, right))
}

/// Extracts the `ehr_id` an `EHR` class's own predicate names.
///
/// The predicate's path is *not* rooted at the class's own alias in the
/// parsed tree — `e[ehr_id/value=$ehrUid]` parses `ehr_id/value` as its own
/// `IdentifiedPath{root: "ehr_id", path: Some("value")}`, since a class
/// predicate has no alias of its own to root against
/// ([`openehr::aql::AqlQuery::check`] does not examine it for exactly this
/// reason). So this recognises the one shape `db:P6.21` allows by its exact
/// rendered text, `ehr_id/value`, rather than by resolving it as a path.
fn ehr_id_from_predicate(
    ehr_class: &ClassExpr,
    params: &HashMap<String, Literal>,
) -> Result<String> {
    let Some(Predicate::Standard(expr)) = &ehr_class.predicate else {
        return Err(unsupported(
            "EHR must be scoped by a predicate naming a literal or parameter \
             compared against ehr_id/value — this executor has no cross-EHR index"
                .to_owned(),
        ));
    };
    let Expr::Compare {
        lhs: Operand::Path(path),
        op: CompareOp::Equal,
        rhs,
    } = expr.as_ref()
    else {
        return Err(unsupported(
            "EHR's predicate must be `ehr_id/value = <literal or parameter>`".to_owned(),
        ));
    };
    if path.to_string() != "ehr_id/value" {
        return Err(unsupported(format!(
            "EHR's predicate must name ehr_id/value, not `{}`",
            named(path)
        )));
    }
    match rhs {
        Operand::Literal(Literal::String(s)) => Ok(s.clone()),
        Operand::Parameter(name) => match bound_parameter(params, name)? {
            Literal::String(s) => Ok(s.clone()),
            other => Err(unsupported(format!(
                "parameter ${} must be a string ehr_id, not {}",
                echo(name),
                match other {
                    Literal::Integer(_) => "an integer",
                    Literal::Number(_) => "a number",
                    _ => "a boolean",
                }
            ))),
        },
        _ => Err(unsupported(
            "ehr_id/value must be compared to a string literal or a parameter".to_owned(),
        )),
    }
}

/// Refuses a path rooted anywhere but `alias` (`db:P6.24`).
///
/// [`AqlQuery::check`] already proved every path roots at *some* bound
/// alias; this narrows further, to the one alias this executor can resolve
/// against — it has a [`Composition`] in hand, never the `EHR` the other
/// bound alias names.
fn require_root(path: &IdentifiedPath, alias: &str) -> Result<()> {
    // A predicate on the alias itself (`c[openEHR-…]/uid`, `lib:Q12.9h`)
    // narrows which COMPOSITION the path reads. This executor resolves a
    // path against the one COMPOSITION in hand and has no way to apply such
    // a predicate, so it refuses rather than read the path as if the
    // predicate were not there.
    if path.predicate.is_some() {
        return Err(unsupported(format!(
            "path `{}` has a predicate on its root alias — this executor does not apply one",
            named(path)
        )));
    }
    if path.root == alias {
        Ok(())
    } else {
        Err(unsupported(format!(
            "path `{}` is rooted at `{}`, not the COMPOSITION alias `{}` — \
             this executor cannot resolve a path against the EHR alias",
            named(path),
            echo(&path.root),
            echo(alias)
        )))
    }
}

/// Refuses any `WHERE` shape outside `Compare`/`And`/`Or`/`Not`
/// (`db:P6.22`), checked once, before any store is queried.
fn check_expr(expr: &Expr, alias: &str, params: &HashMap<String, Literal>) -> Result<()> {
    match expr {
        Expr::Compare { lhs, op, rhs } => {
            if matches!(op, CompareOp::Like | CompareOp::Matches) {
                return Err(unsupported(format!("WHERE ... {op} ...")));
            }
            check_operand(lhs, alias, params)?;
            check_operand(rhs, alias, params)
        }
        Expr::And(a, b) | Expr::Or(a, b) => {
            check_expr(a, alias, params)?;
            check_expr(b, alias, params)
        }
        Expr::Not(a) => check_expr(a, alias, params),
        Expr::MatchesSet { .. } => Err(unsupported("WHERE ... MATCHES { ... }".to_owned())),
        Expr::Exists(_) => Err(unsupported("WHERE EXISTS ...".to_owned())),
    }
}

fn check_operand(operand: &Operand, alias: &str, params: &HashMap<String, Literal>) -> Result<()> {
    match operand {
        Operand::Path(p) => require_root(p, alias),
        Operand::Literal(_) => Ok(()),
        Operand::Parameter(name) => bound_parameter(params, name).map(|_| ()),
        Operand::Function { name, .. } => Err(unsupported(format!(
            "function call in WHERE: {}(...)",
            echo(name)
        ))),
    }
}

fn bound_parameter<'a>(params: &'a HashMap<String, Literal>, name: &str) -> Result<&'a Literal> {
    params
        .get(name)
        .ok_or_else(|| unsupported(format!("missing parameter: ${}", echo(name))))
}

/// Evaluates a `WHERE` expression against one composition.
///
/// # Errors
///
/// Returns [`StoreError::AqlUnsupported`] if a path matches more than once
/// or matches something that is not a [`Scalar`] — an outcome `db:P6.22`
/// says depends on the composition actually read, not on the query text, so
/// it cannot be caught any earlier than this.
fn eval_expr(
    expr: &Expr,
    composition: &Composition,
    params: &HashMap<String, Literal>,
    version_uid: &str,
) -> Result<bool> {
    match expr {
        Expr::Compare { lhs, op, rhs } => {
            let l = eval_operand(lhs, composition, params, version_uid)?;
            let r = eval_operand(rhs, composition, params, version_uid)?;
            compare_operands(&l, *op, &r)?.map_err(|Unordered| {
                // By path, never by value: either side may be clinical content.
                let path = [lhs, rhs].into_iter().find_map(|operand| match operand {
                    Operand::Path(p) => Some(named(p)),
                    _ => None,
                });
                unsupported(format!(
                    "WHERE compares `{}` on version {version_uid} with a value it has no \
                     established order against: give both in the same form, to the same \
                     precision, and both with a UTC offset or both without (db:P6.27)",
                    path.unwrap_or_default()
                ))
            })
        }
        Expr::And(a, b) => Ok(eval_expr(a, composition, params, version_uid)?
            && eval_expr(b, composition, params, version_uid)?),
        Expr::Or(a, b) => Ok(eval_expr(a, composition, params, version_uid)?
            || eval_expr(b, composition, params, version_uid)?),
        Expr::Not(a) => Ok(!eval_expr(a, composition, params, version_uid)?),
        Expr::MatchesSet { .. } | Expr::Exists(_) => {
            unreachable!("refused by check_expr before any composition was read")
        }
    }
}

fn eval_operand(
    operand: &Operand,
    composition: &Composition,
    params: &HashMap<String, Literal>,
    version_uid: &str,
) -> Result<Operated> {
    match operand {
        Operand::Path(p) => resolve(composition, p, version_uid),
        Operand::Literal(l) => Ok(literal_to_cell(l).into()),
        Operand::Parameter(name) => {
            bound_parameter(params, name).map(|literal| literal_to_cell(literal).into())
        }
        Operand::Function { .. } => {
            unreachable!("refused by check_operand before any composition was read")
        }
    }
}

fn literal_to_cell(literal: &Literal) -> Cell {
    match literal {
        Literal::String(s) => Cell::Str(s.clone()),
        Literal::Integer(i) => Cell::Integer(*i),
        Literal::Number(n) => Cell::Number(*n),
        Literal::Boolean(b) => Cell::Boolean(*b),
    }
}

/// Count the remaining matches for the diagnostic without collecting them.
fn one_match<T>(
    mut matches: impl Iterator<Item = T>,
    path: &IdentifiedPath,
    version_uid: &str,
) -> Result<Option<T>> {
    let first = matches.next();
    let extra = matches.count();
    if extra == 0 {
        return Ok(first);
    }
    Err(unsupported(format!(
        "path `{}` matched {} nodes on version {version_uid} — \
         this executor refuses to guess which one was meant",
        named(path),
        extra + 1
    )))
}

/// Project only the scalar. Filtering and sorting also need the temporal owner.
fn resolve_scalar(
    composition: &Composition,
    path: &IdentifiedPath,
    version_uid: &str,
) -> Result<Cell> {
    resolve(composition, path, version_uid).map(|value| value.cell)
}

/// Resolve a path once (db:P6.22, db:P6.27). For a final /value, traverse
/// its parents once and keep each leaf paired with the parent that produced
/// it. An unrelated parent without that attribute must not supply its type.
fn resolve(
    composition: &Composition,
    path: &IdentifiedPath,
    version_uid: &str,
) -> Result<Operated> {
    let text = path.path.as_deref().unwrap_or("");
    let parent = text.strip_suffix("/value").filter(|p| !p.ends_with('/'));
    let matches = composition
        .items_at_path(parent.unwrap_or(text))
        // The path error is dropped, not forwarded: it quotes the text it
        // could not read, predicates and all.
        .map_err(|_| {
            unsupported(format!(
                "path `{}` on version {version_uid} could not be read",
                named(path)
            ))
        })?;
    let pair = if parent.is_some() {
        one_match(
            matches.into_iter().flat_map(|owner| {
                owner
                    .children("value")
                    .into_iter()
                    .map(move |leaf| (leaf, owner))
            }),
            path,
            version_uid,
        )?
    } else {
        one_match(
            matches.into_iter().map(|node| (node, node)),
            path,
            version_uid,
        )?
    };
    let Some((leaf, owner)) = pair else {
        return Ok(Cell::Null.into());
    };
    let cell = match leaf {
        Node::Scalar(s) => scalar_to_cell(s, version_uid),
        // A path ending at a `CODE_PHRASE` (`…/defining_code`) reads as its
        // code string, as it did when paths yielded the code itself
        // (before `lib:A-136`). openEHR's own spelling,
        // `…/defining_code/code_string`, reaches the same scalar.
        openehr::path::Node::CodePhrase(code) => {
            scalar_to_cell(openehr::path::Scalar::Str(code.code_string()), version_uid)
        }
        // Likewise a typed date-time (`…/time`) reads as its text, as it
        // did before `lib:A-137`; `…/time/value` reaches the same scalar.
        openehr::path::Node::DateTime(time) => {
            scalar_to_cell(openehr::path::Scalar::Str(time.as_str()), version_uid)
        }
        // And a typed duration (`…/width`, `lib:A-140`).
        openehr::path::Node::Duration(width) => {
            scalar_to_cell(openehr::path::Scalar::Str(width.as_str()), version_uid)
        }
        _ => Err(unsupported(format!(
            "path `{}` on version {version_uid} names a whole structure, \
                 not a scalar — this executor compares and projects scalar leaves only",
            named(path)
        ))),
    }?;
    Ok(Operated {
        cell,
        temporal: Temporal::of(&owner),
    })
}

/// Compares two operand values for `WHERE`.
///
/// [`Cell::Null`] on either side makes every comparison `false` — the
/// tri-valued-logic simplification `db:P6.22` states: a path matching
/// nothing is not an error, and nothing it could be compared against
/// makes it suddenly true.
///
/// # Errors
///
/// Returns [`StoreError::AqlUnsupported`] for `LIKE`/`MATCHES` or any future
/// [`CompareOp`] this executor does not recognise. `check_expr`
/// already refuses both before any store is queried; this arm exists so
/// that a caller reaching this function by any other path is refused
/// rather than given a silently wrong answer — a panicking `unreachable!()`
/// here would trust a guarantee this function has no way to enforce itself,
/// the exact shape of defect `lib:A-36` already found once in this tree.
fn compare(lhs: &Cell, op: CompareOp, rhs: &Cell) -> Result<bool> {
    if matches!(lhs, Cell::Null) || matches!(rhs, Cell::Null) {
        return Ok(false);
    }
    holds(op, scalar_order(lhs, rhs))
}

/// Compares two operands for `WHERE`, as instants, dates or lengths of time
/// where either is one, and by [`compare`] otherwise.
///
/// The inner `Err` says two dates or times have no established order. The
/// caller refuses the query, naming the path (`db:P6.27`): answering `false`
/// would leave a matching record out without a word.
fn compare_operands(
    lhs: &Operated,
    op: CompareOp,
    rhs: &Operated,
) -> Result<std::result::Result<bool, Unordered>> {
    let order = match (&lhs.temporal, &rhs.temporal) {
        (Some(a), Some(b)) => a.semantic_cmp(b),
        (Some(a), None) => match &rhs.cell {
            Cell::Str(text) => a.read_alike(text).and_then(|b| a.semantic_cmp(&b)),
            // Absent, a number or a boolean: `db:P6.22` already says.
            _ => return compare(&lhs.cell, op, &rhs.cell).map(Ok),
        },
        (None, Some(b)) => match &lhs.cell {
            Cell::Str(text) => b.read_alike(text).and_then(|a| a.semantic_cmp(b)),
            _ => return compare(&lhs.cell, op, &rhs.cell).map(Ok),
        },
        (None, None) => return compare(&lhs.cell, op, &rhs.cell).map(Ok),
    };
    match order {
        Some(_) => holds(op, order).map(Ok),
        None => Ok(Err(Unordered)),
    }
}

/// Whether `op` holds for two values in this order. `None` is two values that
/// can never be equal or ordered, such as text and a number.
///
/// # Errors
///
/// As [`compare`].
fn holds(op: CompareOp, order: Option<Ordering>) -> Result<bool> {
    match op {
        CompareOp::Equal => Ok(order == Some(Ordering::Equal)),
        CompareOp::NotEqual => Ok(order != Some(Ordering::Equal)),
        CompareOp::Greater => Ok(order == Some(Ordering::Greater)),
        CompareOp::GreaterOrEqual => Ok(order.is_some_and(Ordering::is_ge)),
        CompareOp::Less => Ok(order == Some(Ordering::Less)),
        CompareOp::LessOrEqual => Ok(order.is_some_and(Ordering::is_le)),
        _ => Err(unsupported(format!("WHERE ... {op} ..."))),
    }
}

/// Compares scalar values within a family (db:P6.22). An absent ordering
/// covers NULL, NaN, and pairs from different families.
fn scalar_order(a: &Cell, b: &Cell) -> Option<Ordering> {
    match (a, b) {
        (Cell::Str(a), Cell::Str(b)) => Some(a.cmp(b)),
        (Cell::Boolean(a), Cell::Boolean(b)) => Some(a.cmp(b)),
        (Cell::Integer(a), Cell::Integer(b)) => Some(a.cmp(b)),
        (Cell::Number(a), Cell::Number(b)) => a.partial_cmp(b),
        (Cell::Integer(a), Cell::Number(b)) => compare_integer_with_number(*a, *b),
        (Cell::Number(a), Cell::Integer(b)) => {
            compare_integer_with_number(*b, *a).map(Ordering::reverse)
        }
        _ => None,
    }
}

/// Orders an integer against a float exactly, or `None` when `number` is `NaN`.
///
/// RCA-CONV-4: `i64 as f64` rounds above 2^53, so a large integer would compare
/// equal to a float it is not equal to. The comparison is made in the integer
/// domain instead, where it is exact.
fn compare_integer_with_number(integer: i64, number: f64) -> Option<Ordering> {
    // 2^63 is exactly representable as an `f64`; `i64::MAX` is not.
    const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;
    if number.is_nan() {
        return None;
    }
    if number >= TWO_POW_63 {
        return Some(Ordering::Less);
    }
    if number < -TWO_POW_63 {
        return Some(Ordering::Greater);
    }
    // Here `-2^63 <= number < 2^63`, so its floor is an integral value that fits `i64`.
    let floor = number.floor();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "RCA-CONV-3: finite, integral and within [-2^63, 2^63), checked above"
    )]
    let floor_integer = floor as i64;
    Some(match integer.cmp(&floor_integer) {
        // The integer is the floor: it is below the number only when a fraction remains.
        Ordering::Equal if number > floor => Ordering::Less,
        order => order,
    })
}

/// Total ordering for ORDER BY (db:P6.23). All numeric values share one
/// rank, except NaNs, which tie after the other numbers.
fn compare_cells(a: &Cell, b: &Cell) -> Ordering {
    fn rank(cell: &Cell) -> u8 {
        match cell {
            Cell::Null => 0,
            Cell::Boolean(_) => 1,
            Cell::Number(n) if n.is_nan() => 3,
            Cell::Integer(_) | Cell::Number(_) => 2,
            Cell::Str(_) => 4,
        }
    }

    scalar_order(a, b).unwrap_or_else(|| rank(a).cmp(&rank(b)))
}

/// The `ORDER BY` order of two values. Dates and times follow every other
/// family, in the order of [`Temporal::rank`]; `None` where two of them have no
/// established order (`db:P6.27`).
fn sort_order(a: &Operated, b: &Operated) -> Option<Ordering> {
    match (&a.temporal, &b.temporal) {
        (Some(a), Some(b)) => a.sort_cmp(b),
        (Some(_), None) => Some(Ordering::Greater),
        (None, Some(_)) => Some(Ordering::Less),
        (None, None) => Some(compare_cells(&a.cell, &b.cell)),
    }
}

/// A stable merge sort that gives up, with `None`, at the first pair that has
/// no established order.
///
/// `slice::sort_by` cannot do this: its comparison must answer, and a made-up
/// answer is both a wrong order and a licence for it to panic. Every two
/// neighbours in the result were compared with each other, so none of them is
/// a guess.
fn sort_established<T>(
    mut rows: Vec<T>,
    order: &dyn Fn(&T, &T) -> Option<Ordering>,
) -> Option<Vec<T>> {
    if rows.len() < 2 {
        return Some(rows);
    }
    let mut merged = Vec::with_capacity(rows.len());
    let right = sort_established(rows.split_off(rows.len() / 2), order)?;
    let left = sort_established(rows, order)?;
    let (mut left, mut right) = (left.into_iter().peekable(), right.into_iter().peekable());
    while let (Some(l), Some(r)) = (left.peek(), right.peek()) {
        let next = if order(l, r)? == Ordering::Greater {
            right.next()
        } else {
            left.next()
        };
        merged.extend(next);
    }
    merged.extend(left);
    merged.extend(right);
    Some(merged)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{
        Cell, Operated, Temporal, Unordered, compare, compare_cells, compare_integer_with_number,
        compare_operands, eval_expr, eval_operand, execute, literal_to_cell, resolve_scalar,
        row_count, scalar_to_cell, scoped_ehr, single_containment, sort_established, sort_order,
    };
    #[test]
    fn a_count_that_does_not_fit_usize_is_refused_naming_its_clause() {
        assert_eq!(row_count(5_u64, "LIMIT").expect("fits"), 5);
        for clause in ["LIMIT", "OFFSET"] {
            let err = row_count(u128::MAX, clause).expect_err("cannot fit");
            assert!(err.to_string().contains(clause), "{err}");
        }
    }

    use crate::conformance::{self, RECORD};
    use crate::record::{CompositionIndexRow, VersionRow};
    use crate::{CommitOutcome, Result, Store, StoreError};
    use openehr::aql::{
        AqlQuery, CompareOp, Expr, From as AqlFrom, IdentifiedPath, Literal, Operand,
    };
    use openehr::base::{HierObjectId, ObjectVersionId};
    use openehr::path::{Node, Scalar};
    use openehr::rm::common::{Contribution, Version};
    use openehr::rm::data_types::{DataValue, DvDateTime};
    use openehr::rm::ehr::{Composition, Ehr, EhrStatus};
    use std::collections::HashMap;

    /// Read-only owner-crate fixture for the executor. Engine conformance tests
    /// remain the evidence that real stores supply these rows; this fixture
    /// makes mutations in the engine-agnostic executor visible to this crate's
    /// own tests rather than only to a downstream workspace (`W0.41`).
    struct ReadStore {
        index: Vec<CompositionIndexRow>,
        version: VersionRow,
        index_reads: std::cell::Cell<usize>,
        /// How many times content was read: `db:P6.26` requires none before
        /// a budget refusal.
        reads: std::cell::Cell<usize>,
        /// The row count each index page was asked for. A real store fetches
        /// that many rows, so this is what a refusal has cost.
        pages: std::cell::RefCell<Vec<usize>>,
    }

    impl ReadStore {
        fn one() -> Self {
            let version = conformance::sample_version(1, None, 5);
            let row = VersionRow::project(
                &crate::conformance::in_contribution(&version, "contribution"),
                "contribution",
                None,
                None,
            )
            .expect("project");
            let index =
                CompositionIndexRow::project(&row.uid, RECORD, version.data().expect("content"))
                    .expect("index");
            Self {
                index: vec![index],
                version: row,
                index_reads: std::cell::Cell::new(0),
                reads: std::cell::Cell::new(0),
                pages: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl Store for ReadStore {
        fn engine(&self) -> &'static str {
            "read fixture"
        }

        fn install(&mut self) -> Result<()> {
            unreachable!("the AQL executor does not install a store")
        }

        fn create_ehr(&mut self, _: &Ehr) -> Result<()> {
            unreachable!("the AQL executor does not create an EHR")
        }

        fn get_ehr(&self, _: &HierObjectId) -> Result<Ehr> {
            unreachable!("the AQL executor does not read the EHR row")
        }

        fn create_contribution(&mut self, _: &HierObjectId, _: &Contribution) -> Result<()> {
            unreachable!("the AQL executor does not create a contribution")
        }

        fn commit_composition(
            &mut self,
            _: &HierObjectId,
            _: &Version<Composition>,
            _: &str,
        ) -> Result<CommitOutcome> {
            unreachable!("the AQL executor does not commit")
        }

        fn commit_ehr_status(
            &mut self,
            _: &HierObjectId,
            _: &Version<EhrStatus>,
            _: &str,
        ) -> Result<CommitOutcome> {
            unreachable!("the AQL executor does not commit")
        }

        fn create_ehr_with_status(
            &mut self,
            _: &Ehr,
            _: &Contribution,
            _: &Version<EhrStatus>,
        ) -> Result<CommitOutcome> {
            unreachable!("the AQL executor does not create an EHR")
        }

        fn commit_ehr_status_with_contribution(
            &mut self,
            _: &HierObjectId,
            _: &Contribution,
            _: &Version<EhrStatus>,
        ) -> Result<CommitOutcome> {
            unreachable!("the AQL executor does not commit")
        }

        fn get_version(&self, _: &ObjectVersionId) -> Result<VersionRow> {
            unreachable!("the executor resolves candidates through latest_version")
        }

        fn latest_version(&self, _: &HierObjectId) -> Result<VersionRow> {
            self.reads.set(self.reads.get() + 1);
            Ok(self.version.clone())
        }

        fn versioned_object_owner(&self, _: &HierObjectId) -> Result<(HierObjectId, String)> {
            Ok((
                HierObjectId::from_uid_str(RECORD).expect("literal"),
                "COMPOSITION".to_owned(),
            ))
        }

        fn version_at_time(&self, _: &HierObjectId, _: &DvDateTime) -> Result<VersionRow> {
            unreachable!("the AQL executor does not perform historical reads")
        }

        fn all_versions(&self, _: &HierObjectId) -> Result<Vec<VersionRow>> {
            unreachable!("the AQL executor does not enumerate history")
        }

        fn chain_checkpoint(&self, _: &HierObjectId) -> Result<String> {
            unreachable!("the AQL executor does not inspect integrity metadata")
        }

        fn find_compositions_by_archetype(
            &self,
            _: &HierObjectId,
            _: &str,
        ) -> Result<Vec<CompositionIndexRow>> {
            self.index_reads.set(self.index_reads.get() + 1);
            Ok(self.index.clone())
        }

        fn find_compositions_by_archetype_page(
            &self,
            ehr_id: &HierObjectId,
            archetype_id: &str,
            offset: usize,
            count: usize,
        ) -> Result<crate::store::RowPage<CompositionIndexRow>> {
            self.pages.borrow_mut().push(count);
            Ok(crate::store::RowPage::of(
                self.find_compositions_by_archetype(ehr_id, archetype_id)?,
                offset,
                count,
            ))
        }
    }

    fn params() -> HashMap<String, Literal> {
        HashMap::from([("ehrUid".to_owned(), Literal::String(RECORD.to_owned()))])
    }

    /// The one-row-per-version shape of the real index (`db:D-20`): `rows` are
    /// the index rows the double hands back, whatever archetype was asked for.
    fn with_index(rows: Vec<CompositionIndexRow>) -> ReadStore {
        let mut store = ReadStore::one();
        store.index = rows;
        store
    }

    fn name_query(archetype: &str) -> AqlQuery {
        format!(
            "SELECT c/name/value AS name FROM EHR e[ehr_id/value=$ehrUid] \
             CONTAINS COMPOSITION c[{archetype}] LIMIT 10"
        )
        .parse()
        .expect("query")
    }

    #[test]
    fn missing_where_parameters_are_refused_before_the_index_is_read() {
        let query: AqlQuery = "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
            WHERE c/name/value = 'Encounter 1' OR NOT ($wanted = c/name/value) LIMIT 1"
            .parse()
            .expect("query");
        for store in [with_index(vec![]), ReadStore::one()] {
            let error = execute(&store, &query, &params()).expect_err("missing binding");
            assert!(
                matches!(error, StoreError::AqlUnsupported(ref detail) if detail == "missing parameter: $wanted")
            );
            assert_eq!(store.index_reads.get(), 0);
            assert_eq!(store.reads.get(), 0);
        }
        let mut bindings = params();
        bindings.insert("wanted".to_owned(), Literal::String("other".to_owned()));
        let result = execute(&ReadStore::one(), &query, &bindings).expect("bound query");
        assert_eq!(result.rows, vec![vec![Cell::Str("Encounter 1".to_owned())]]);
    }

    #[test]
    fn a_container_amended_twice_is_one_row_not_three() {
        let first = ReadStore::one().index.remove(0);
        let versions = |n: u32| {
            let mut row = first.clone();
            row.version_uid = row.version_uid.replace("::1", &format!("::{n}"));
            row
        };
        // Three index rows, one per content-bearing version, all one container.
        let store = with_index(vec![versions(1), versions(2), versions(3)]);
        let result = execute(
            &store,
            &name_query("openEHR-EHR-COMPOSITION.encounter.v1"),
            &params(),
        )
        .expect("execute");
        assert_eq!(result.rows.len(), 1, "{:?}", result.rows);
    }

    #[test]
    fn two_containers_with_the_same_name_are_two_rows() {
        // The double resolves every container to the same current version, so
        // both rows read "the same name". They are different encounters, and
        // deduplicating on the displayed value would merge them -- which is the
        // wrong fix for `db:D-20`, and the reason it is keyed by container.
        let first = ReadStore::one().index.remove(0);
        let mut other = first.clone();
        other.version_uid = other
            .version_uid
            .replace(RECORD, "10000000-0000-0000-0000-000000000009");
        assert_ne!(
            first.version_uid, other.version_uid,
            "the fixture must differ"
        );
        let store = with_index(vec![first, other]);
        let result = execute(
            &store,
            &name_query("openEHR-EHR-COMPOSITION.encounter.v1"),
            &params(),
        )
        .expect("execute");
        assert_eq!(result.rows.len(), 2, "{:?}", result.rows);
        assert_eq!(result.rows[0], result.rows[1]);
    }

    #[test]
    fn a_stale_index_row_does_not_match_an_archetype_the_content_no_longer_has() {
        // An index row that says "other.v1", pointing at a container whose
        // *current* content is encounter.v1: the content decides.
        let mut stale = ReadStore::one().index.remove(0);
        stale.archetype_id = "openEHR-EHR-COMPOSITION.other.v1".to_owned();
        let store = with_index(vec![stale]);
        let result = execute(
            &store,
            &name_query("openEHR-EHR-COMPOSITION.other.v1"),
            &params(),
        )
        .expect("execute");
        assert!(result.rows.is_empty(), "{:?}", result.rows);
    }

    #[test]
    fn the_scoped_ehr_is_the_one_the_executor_would_read() {
        let query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            LIMIT 1
        "
        .parse()
        .expect("query");
        assert_eq!(scoped_ehr(&query, &params()).expect("scoped"), RECORD);

        // A literal says the same thing as a parameter.
        let literal: AqlQuery = format!(
            "SELECT c/name/value FROM EHR e[ehr_id/value='{RECORD}'] \
             CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1"
        )
        .parse()
        .expect("query");
        assert_eq!(
            scoped_ehr(&literal, &HashMap::new()).expect("scoped"),
            RECORD
        );

        // And an unscoped one is refused by name, as `execute` would refuse it.
        let unscoped: AqlQuery = "
            SELECT c/name/value
            FROM EHR e CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            LIMIT 1
        "
        .parse()
        .expect("query");
        assert!(matches!(
            scoped_ehr(&unscoped, &params()),
            Err(StoreError::AqlUnsupported(_))
        ));
        let flat: AqlQuery = "SELECT e/ehr_id/value FROM EHR e LIMIT 1"
            .parse()
            .expect("query");
        assert!(scoped_ehr(&flat, &params()).is_err());
    }

    #[test]
    fn the_owner_crate_executes_projection_filter_sort_and_pagination() {
        let query: AqlQuery = "
            SELECT c/name/value AS name, c/context/location AS location
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            WHERE c/name/value = 'Encounter 1'
            ORDER BY c/name/value DESC
            LIMIT 1 OFFSET 0
        "
        .parse()
        .expect("query");
        let result = execute(&ReadStore::one(), &query, &params()).expect("execute");

        assert_eq!(result.columns, ["name", "location"]);
        assert_eq!(
            result.rows,
            [vec![Cell::Str("Encounter 1".to_owned()), Cell::Null]]
        );
    }

    #[test]
    fn an_unbounded_query_is_refused_before_the_store_is_called() {
        let query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        "
        .parse()
        .expect("query");
        let error = execute(&ReadStore::one(), &query, &params()).expect_err("must refuse");
        assert!(error.to_string().contains("no LIMIT"), "{error}");
    }

    #[test]
    fn every_unsupported_query_shape_is_refused_by_name_in_the_owner_crate() {
        let cases = [
            (
                "SELECT missing/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "FROM does not bind",
            ),
            (
                "SELECT DISTINCT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "DISTINCT",
            ),
            (
                "SELECT TOP 1 c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "TOP",
            ),
            (
                "SELECT c/name/value FROM EHR_STATUS e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "FROM must start from EHR",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS OBSERVATION c[openEHR-EHR-OBSERVATION.test.v1] LIMIT 10",
                "contained class must be COMPOSITION",
            ),
            (
                "SELECT 1 FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "not a bare path",
            ),
            (
                "SELECT e/ehr_id/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "not the COMPOSITION alias",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE c/name/value LIKE 'Encounter%' LIMIT 10",
                "WHERE ... LIKE ...",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE EXISTS c/context LIMIT 10",
                "WHERE EXISTS",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE c/name/value MATCHES {'a', 'b'} LIMIT 10",
                "MATCHES",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE LENGTH(c/name/value) = 1 LIMIT 10",
                "function call in WHERE",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] ORDER BY e/ehr_id/value LIMIT 10",
                "not the COMPOSITION alias",
            ),
            (
                "SELECT o/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.test.v1] LIMIT 10",
                "bare COMPOSITION class",
            ),
            // `lib:Q12.9h`: a predicate on the root alias, in each clause that
            // reads a path. Refused, never read as if it were not there.
            (
                "SELECT c[openEHR-EHR-COMPOSITION.other.v1]/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "predicate on its root alias",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE c[at0001]/name/value = 'x' LIMIT 10",
                "predicate on its root alias",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] ORDER BY c[at0001]/name/value LIMIT 10",
                "predicate on its root alias",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id[at0001]/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "must name ehr_id/value",
            ),
            // `lib:Q12.9g`: a VERSION class parses, and this executor reads
            // only EHR CONTAINS COMPOSITION.
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS VERSION v[LATEST_VERSION] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "bare COMPOSITION class",
            ),
            (
                "SELECT c/name/value FROM VERSION v[LATEST_VERSION] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "FROM must start from EHR",
            ),
        ];

        for (text, expected) in cases {
            let query: AqlQuery = text
                .parse()
                .unwrap_or_else(|error| panic!("{text}: {error}"));
            let error = execute(&ReadStore::one(), &query, &params()).unwrap_err();
            assert!(
                error.to_string().contains(expected),
                "expected {expected:?} from {text}, got {error}"
            );
        }
    }

    #[test]
    fn required_scope_alias_archetype_and_parameter_are_each_checked() {
        let cases = [
            (
                "SELECT 1 FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "COMPOSITION must be aliased",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c LIMIT 10",
                "must be predicated by a bare archetype id",
            ),
            // A node id parses since `lib:A-30`, as a condition on
            // `archetype_node_id`. It names no archetype, so the executor must
            // still refuse it rather than run the query over every composition.
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[at0001] LIMIT 10",
                "must be predicated by a bare archetype id",
            ),
            (
                "SELECT c/name/value FROM EHR e CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "EHR must be scoped",
            ),
            (
                "SELECT c/name/value FROM EHR e[name/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "must name ehr_id/value",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value!=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "ehr_id/value =",
            ),
            (
                "SELECT c/name/value FROM EHR e[ehr_id/value=17] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 10",
                "string literal or a parameter",
            ),
        ];
        for (text, expected) in cases {
            let query: AqlQuery = text
                .parse()
                .unwrap_or_else(|error| panic!("{text}: {error}"));
            let error = execute(&ReadStore::one(), &query, &params()).unwrap_err();
            assert!(
                error.to_string().contains(expected),
                "expected {expected:?} from {text}, got {error}"
            );
        }

        let query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            LIMIT 10
        "
        .parse()
        .unwrap();
        let missing = execute(&ReadStore::one(), &query, &HashMap::new()).unwrap_err();
        assert!(missing.to_string().contains("missing parameter: $ehrUid"));

        for (literal, kind, leaked) in [
            (Literal::Integer(42), "an integer", "42"),
            (Literal::Number(3.5), "a number", "3.5"),
            (Literal::Boolean(true), "a boolean", "true"),
        ] {
            let wrong_type = HashMap::from([("ehrUid".to_owned(), literal)]);
            let error = execute(&ReadStore::one(), &query, &wrong_type).unwrap_err();
            let message = error.to_string();
            assert!(message.contains("must be a string ehr_id"), "{message}");
            assert!(message.contains(kind), "{message}");
            assert!(!message.contains(leaked), "leaked value: {message}");
        }

        let malformed = HashMap::from([("ehrUid".to_owned(), Literal::String(String::new()))]);
        let error = execute(&ReadStore::one(), &query, &malformed).unwrap_err();
        assert!(error.to_string().contains("malformed ehr_id"));
    }

    #[test]
    fn malformed_deleted_and_invalid_index_candidates_have_distinct_outcomes() {
        let query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            LIMIT 10
        "
        .parse()
        .unwrap();

        let mut malformed = ReadStore::one();
        malformed.index[0].version_uid = "not-a-version-uid".to_owned();
        let error = execute(&malformed, &query, &params()).unwrap_err();
        assert!(error.to_string().contains("malformed version uid"));

        let mut deleted = ReadStore::one();
        deleted.version.data_json = None;
        assert!(
            execute(&deleted, &query, &params())
                .unwrap()
                .rows
                .is_empty()
        );

        // The row `db:D-37` left behind: deleted, with content.
        let mut flagged = ReadStore::one();
        flagged.version.is_deleted = true;
        assert!(
            execute(&flagged, &query, &params())
                .unwrap()
                .rows
                .is_empty()
        );

        let mut invalid = ReadStore::one();
        invalid.version.data_json = Some("{".to_owned());
        assert!(execute(&invalid, &query, &params()).is_err());
    }

    #[test]
    fn every_scalar_and_literal_kind_becomes_the_matching_cell() {
        assert_eq!(
            scalar_to_cell(Scalar::Str("text"), "uid").unwrap(),
            Cell::Str("text".to_owned())
        );
        assert_eq!(
            scalar_to_cell(Scalar::Number(1.5), "uid").unwrap(),
            Cell::Number(1.5)
        );
        assert_eq!(
            scalar_to_cell(Scalar::Integer(2), "uid").unwrap(),
            Cell::Integer(2)
        );
        assert_eq!(
            scalar_to_cell(Scalar::Boolean(true), "uid").unwrap(),
            Cell::Boolean(true)
        );

        for (literal, expected) in [
            (
                Literal::String("text".to_owned()),
                Cell::Str("text".to_owned()),
            ),
            (Literal::Integer(2), Cell::Integer(2)),
            (Literal::Number(1.5), Cell::Number(1.5)),
            (Literal::Boolean(true), Cell::Boolean(true)),
        ] {
            assert_eq!(literal_to_cell(&literal), expected);
        }
    }

    #[test]
    fn comparisons_cover_every_operator_without_cross_type_false_positives() {
        for (op, expected) in [
            (CompareOp::Equal, false),
            (CompareOp::NotEqual, true),
            (CompareOp::Greater, false),
            (CompareOp::GreaterOrEqual, false),
            (CompareOp::Less, true),
            (CompareOp::LessOrEqual, true),
        ] {
            assert_eq!(
                compare(&Cell::Integer(1), op, &Cell::Number(2.0)).unwrap(),
                expected
            );
        }
        for (op, expected) in [
            (CompareOp::Equal, false),
            (CompareOp::NotEqual, true),
            (CompareOp::Greater, false),
            (CompareOp::GreaterOrEqual, false),
            (CompareOp::Less, false),
            (CompareOp::LessOrEqual, false),
        ] {
            assert_eq!(
                compare(&Cell::Str("1".to_owned()), op, &Cell::Integer(1)).unwrap(),
                expected,
                "{op}"
            );
        }
    }

    #[test]
    fn comparisons_of_like_and_mixed_numeric_cells() {
        assert!(!compare(&Cell::Null, CompareOp::NotEqual, &Cell::Integer(1)).unwrap());
        assert!(compare(&Cell::Boolean(false), CompareOp::Less, &Cell::Boolean(true)).unwrap());
        assert!(
            compare(
                &Cell::Str("a".to_owned()),
                CompareOp::Less,
                &Cell::Str("b".to_owned())
            )
            .unwrap()
        );
        assert!(compare(&Cell::Integer(2), CompareOp::Equal, &Cell::Number(2.0)).unwrap());
        assert!(compare(&Cell::Number(2.0), CompareOp::Equal, &Cell::Integer(2)).unwrap());
        assert!(compare(&Cell::Integer(2), CompareOp::Equal, &Cell::Integer(2)).unwrap());
        assert!(compare(&Cell::Number(2.0), CompareOp::Equal, &Cell::Number(2.0)).unwrap());
        assert!(compare(&Cell::Integer(1), CompareOp::Like, &Cell::Integer(1)).is_err());
    }

    #[test]
    fn compare_cells_orders_nulls_and_integers_against_numbers_exactly() {
        assert_eq!(
            compare_cells(&Cell::Null, &Cell::Null),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            compare_cells(&Cell::Null, &Cell::Integer(1)),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_cells(&Cell::Integer(1), &Cell::Null),
            std::cmp::Ordering::Greater
        );
        // RCA-CONV-4: 2^53 + 1 is the first integer an `f64` cannot hold, so
        // `as f64` would have called it equal to 2^53.
        assert_eq!(
            compare_cells(
                &Cell::Integer(9_007_199_254_740_993),
                &Cell::Number(9_007_199_254_740_992.0)
            ),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            compare_cells(
                &Cell::Number(9_007_199_254_740_992.0),
                &Cell::Integer(9_007_199_254_740_993)
            ),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_cells(
                &Cell::Integer(9_007_199_254_740_992),
                &Cell::Number(9_007_199_254_740_992.0)
            ),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn integer_number_comparison_handles_range_edges_and_unordered_values() {
        // Range edges: 2^63 is above every `i64`, and -2^63 is `i64::MIN` exactly.
        assert_eq!(
            compare_integer_with_number(i64::MAX, 9_223_372_036_854_775_808.0),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(
            compare_integer_with_number(i64::MIN, -9_223_372_036_854_775_808.0),
            Some(std::cmp::Ordering::Equal)
        );
        assert_eq!(
            compare_integer_with_number(i64::MIN, -9_223_372_036_854_777_856.0),
            Some(std::cmp::Ordering::Greater)
        );
        assert_eq!(
            compare_integer_with_number(-3, -2.5),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(
            compare_integer_with_number(-2, -2.5),
            Some(std::cmp::Ordering::Greater)
        );
        assert_eq!(
            compare_integer_with_number(2, 2.5),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(
            compare_integer_with_number(0, f64::NEG_INFINITY),
            Some(std::cmp::Ordering::Greater)
        );
        assert_eq!(
            compare_integer_with_number(0, f64::INFINITY),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(compare_integer_with_number(0, f64::NAN), None);
    }

    #[test]
    fn order_by_scalar_families_and_numeric_ties_are_consistent() {
        let ordered = [
            (0, Cell::Null),
            (1, Cell::Boolean(false)),
            (2, Cell::Boolean(true)),
            (3, Cell::Number(f64::NEG_INFINITY)),
            (4, Cell::Number(-0.0)),
            (4, Cell::Integer(0)),
            (4, Cell::Number(0.0)),
            (5, Cell::Number(0.5)),
            (6, Cell::Number(f64::INFINITY)),
            (7, Cell::Number(f64::NAN)),
            (7, Cell::Number(-f64::NAN)),
            (8, Cell::Str("pending".to_owned())),
        ];
        for (i, lhs) in &ordered {
            for (j, rhs) in &ordered {
                assert_eq!(compare_cells(lhs, rhs), i.cmp(j), "{lhs:?}, {rhs:?}");
            }
        }
    }

    fn temporal(value: Temporal, text: &str) -> Operated {
        Operated {
            cell: Cell::Str(text.to_owned()),
            temporal: Some(value),
        }
    }

    fn at(text: &str) -> Operated {
        temporal(Temporal::DateTime(text.parse().unwrap()), text)
    }

    fn date(text: &str) -> Operated {
        temporal(Temporal::Date(text.parse().unwrap()), text)
    }

    fn time(text: &str) -> Operated {
        temporal(Temporal::Time(text.parse().unwrap()), text)
    }

    fn lasting(text: &str) -> Operated {
        temporal(Temporal::Duration(text.parse().unwrap()), text)
    }

    /// The class of the value decides, and a `DV_TEXT` that looks like a date is
    /// text.
    #[test]
    fn a_temporal_value_is_known_by_its_class() {
        let is = |json: &str| {
            let value: DataValue = serde_json::from_str(json).expect(json);
            Temporal::of(&Node::DataValue(&value))
        };
        assert_eq!(
            is(r#"{"_type":"DV_DATE","value":"2024-05"}"#),
            date("2024-05").temporal
        );
        assert_eq!(
            is(r#"{"_type":"DV_TIME","value":"09:00"}"#),
            time("09:00").temporal
        );
        assert_eq!(
            is(r#"{"_type":"DV_DATE_TIME","value":"2024-05-17T09:00Z"}"#),
            at("2024-05-17T09:00Z").temporal
        );
        assert_eq!(
            is(r#"{"_type":"DV_DURATION","value":"PT1H"}"#),
            lasting("PT1H").temporal
        );
        assert_eq!(is(r#"{"_type":"DV_TEXT","value":"2024"}"#), None);
    }

    /// `db:P6.27`: each class is compared as what it means, against a path or a
    /// caller's text on either side, and every pair here is wrong as text.
    #[test]
    fn dates_and_times_compare_by_meaning_on_either_side() {
        let text = |s: &str| Operated::from(Cell::Str(s.to_owned()));
        for (earlier, later) in [
            // 07:00Z and 08:00Z.
            (at("2026-08-01T09:00:00+02:00"), at("2026-08-01T08:00:00Z")),
            (time("09:00:00+02:00"), time("08:00:00Z")),
            (lasting("PT90S"), lasting("PT2M")),
        ] {
            let (Cell::Str(e), Cell::Str(l)) = (&earlier.cell, &later.cell) else {
                panic!("both are text");
            };
            assert!(e > l, "{e} and {l} would pass as text");
            for (lhs, rhs) in [
                (earlier.clone(), later.clone()),
                (earlier.clone(), text(l)),
                (text(e), later.clone()),
            ] {
                for (op, expected) in [
                    (CompareOp::Less, true),
                    (CompareOp::LessOrEqual, true),
                    (CompareOp::NotEqual, true),
                    (CompareOp::Equal, false),
                    (CompareOp::Greater, false),
                    (CompareOp::GreaterOrEqual, false),
                ] {
                    assert_eq!(
                        compare_operands(&lhs, op, &rhs).unwrap(),
                        Ok(expected),
                        "{lhs:?} {op} {rhs:?}"
                    );
                }
            }
        }
        assert_eq!(
            compare_operands(&date("2024-05"), CompareOp::Less, &text("2024-06-01")).unwrap(),
            Ok(true)
        );
    }

    #[test]
    fn dates_and_times_with_no_established_order_are_never_answered() {
        let text = |s: &str| Operated::from(Cell::Str(s.to_owned()));
        for (lhs, rhs) in [
            (date("2024-05"), text("2024-05-17")),
            (at("2026-08-01T09:00Z"), text("2026-08-01T09:00:30Z")),
            (at("2026-08-01T09:00:00"), text("2026-08-01T09:00:00Z")),
            // Not a value of the class: text that is no date, and the ISO 8601
            // basic format, which this library refuses (`lib:D3.13a`).
            (at("2026-08-01T09:00:00Z"), text("yesterday")),
            (text("20260801T090000Z"), at("2026-08-01T09:00:00Z")),
            // Two classes.
            (date("2026-08-01"), at("2026-08-01T09:00:00Z")),
        ] {
            for op in [CompareOp::Equal, CompareOp::NotEqual, CompareOp::Less] {
                assert_eq!(
                    compare_operands(&lhs, op, &rhs).unwrap(),
                    Err(Unordered),
                    "{lhs:?} {op} {rhs:?}"
                );
            }
        }
        // Absent, and another family of scalar, keep `db:P6.22`'s answers.
        let when = at("2026-08-01T09:00:00Z");
        for (other, not_equal) in [(Cell::Null, false), (Cell::Integer(1), true)] {
            let other = Operated::from(other);
            for (lhs, rhs) in [(&when, &other), (&other, &when)] {
                assert_eq!(
                    compare_operands(lhs, CompareOp::NotEqual, rhs).unwrap(),
                    Ok(not_equal)
                );
                assert_eq!(
                    compare_operands(lhs, CompareOp::Less, rhs).unwrap(),
                    Ok(false)
                );
            }
        }
        assert!(compare_operands(&when, CompareOp::Like, &when).is_err());
    }

    #[test]
    fn sorting_dates_and_times_is_stable_total_or_refused() {
        let sort = |rows: &[(u8, Operated)]| {
            sort_established(rows.to_vec(), &|a, b| sort_order(&a.1, &b.1))
                .map(|rows| rows.into_iter().map(|(n, _)| n).collect::<Vec<_>>())
        };
        // Every family once, and two spellings of one instant, which keep the
        // order they arrived in.
        let text = Operated::from(Cell::Str("zzz".to_owned()));
        assert_eq!(
            sort(&[
                (8, lasting("PT1S")),
                (5, at("2026-08-01T09:00:00+02:00")),
                (6, at("2026-08-01T07:00:00Z")),
                (7, at("2026-08-01T07:00:01Z")),
                (3, date("2026-08-02")),
                (4, time("10:00:00")),
                (2, date("2026-08-01")),
                (1, text),
                (0, Operated::from(Cell::Null)),
            ]),
            Some(vec![0, 1, 2, 3, 4, 5, 6, 7, 8])
        );
        // And from the other side: text before a time, whichever comes first.
        let text = Operated::from(Cell::Str("zzz".to_owned()));
        assert_eq!(
            sort(&[(1, text), (2, date("2026-08-01"))]),
            Some(vec![1, 2])
        );
        for unordered in [
            [
                at("2026-08-01T09:00Z"),
                at("2026-08-01T08:00:00Z"),
                at("2026-08-01T09:00:30Z"),
            ],
            // Each neighbour decides by calendar day, and together they run in
            // a circle: the last is before the first in UTC.
            [
                at("2024-12-30T23:59:00-14:00"),
                at("2024-12-31"),
                at("2025-01-01T00:00:00+14:00"),
            ],
        ] {
            let rows: Vec<_> = (0..).zip(unordered).collect();
            assert_eq!(sort(&rows), None, "{rows:?}");
        }
    }

    #[test]
    fn nan_predicates_do_not_use_the_sort_order() {
        let nan = Cell::Number(f64::NAN);
        for other in [Cell::Integer(1), Cell::Number(1.0), nan.clone()] {
            for op in [
                CompareOp::Equal,
                CompareOp::NotEqual,
                CompareOp::Less,
                CompareOp::LessOrEqual,
                CompareOp::Greater,
                CompareOp::GreaterOrEqual,
            ] {
                assert_eq!(
                    compare(&nan, op, &other).unwrap(),
                    op == CompareOp::NotEqual
                );
                assert_eq!(
                    compare(&other, op, &nan).unwrap(),
                    op == CompareOp::NotEqual
                );
            }
        }
    }

    #[test]
    fn literal_scope_runtime_parameters_paths_and_descending_sort_are_driven() {
        let literal_scope: AqlQuery = format!(
            "SELECT c/name/value \
             FROM EHR e[ehr_id/value='{RECORD}'] \
                 CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
             LIMIT 10"
        )
        .parse()
        .expect("query");
        assert_eq!(
            execute(&ReadStore::one(), &literal_scope, &HashMap::new())
                .expect("literal scope")
                .rows
                .len(),
            1
        );

        let runtime_parameter: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            WHERE c/name/value = $wanted
            LIMIT 10
        "
        .parse()
        .expect("query");
        for (wanted, expected_rows) in [("Encounter 1", 1), ("other", 0)] {
            let mut bindings = params();
            bindings.insert("wanted".to_owned(), Literal::String(wanted.to_owned()));
            let result = execute(&ReadStore::one(), &runtime_parameter, &bindings)
                .expect("bound WHERE parameter");
            assert_eq!(result.rows.len(), expected_rows);
        }

        let composition = conformance::sample_composition("Encounter");
        let structure = IdentifiedPath {
            root: "c".to_owned(),
            predicate: None,
            path: Some("name".to_owned()),
        };
        assert!(
            resolve_scalar(&composition, &structure, "uid")
                .unwrap_err()
                .to_string()
                .contains("whole structure")
        );
        let malformed = IdentifiedPath {
            root: "c".to_owned(),
            predicate: None,
            path: Some("[".to_owned()),
        };
        assert!(resolve_scalar(&composition, &malformed, "uid").is_err());

        let repeated = composition
            .clone()
            .with_content(
                openehr::rm::ehr::Section::new(
                    openehr::rm::common::LocatableAttrs::named("One", "at0001").expect("fixture"),
                    Vec::new(),
                )
                .into(),
            )
            .with_content(
                openehr::rm::ehr::Section::new(
                    openehr::rm::common::LocatableAttrs::named("Two", "at0002").expect("fixture"),
                    Vec::new(),
                )
                .into(),
            );
        for path in ["/content/name", "/content/name/value"] {
            let many = IdentifiedPath {
                root: "c".to_owned(),
                predicate: None,
                path: Some(path.to_owned()),
            };
            let error = resolve_scalar(&repeated, &many, "uid").expect_err(path);
            assert!(error.to_string().contains("matched 2 nodes"), "{error}");
        }

        // Two *containers*. This once pushed a clone of the same row, i.e. the
        // same container twice, and asserted two result rows -- which is the
        // `db:D-20` duplicate itself, passing as a sort test.
        let mut two = ReadStore::one();
        let mut second = two.index[0].clone();
        second.version_uid = second
            .version_uid
            .replace(RECORD, "10000000-0000-0000-0000-000000000009");
        two.index.push(second);
        let descending: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            ORDER BY c/name/value DESC
            LIMIT 10
        "
        .parse()
        .expect("query");
        assert_eq!(execute(&two, &descending, &params()).unwrap().rows.len(), 2);

        let parse_error = "SELECT".parse::<AqlQuery>().unwrap_err();
        assert!(matches!(
            crate::StoreError::from(parse_error),
            crate::StoreError::AqlUnsupported(_)
        ));
    }

    /// `lib:A-137`: a composition's own attributes are reachable, and a typed
    /// date-time at the end of a path reads as its text, as it did before.
    #[test]
    fn a_compositions_context_composer_and_code_phrases_are_reachable() {
        let composition = conformance::sample_composition("Encounter");
        let started = composition
            .clone()
            .with_context(
                openehr::rm::ehr::EventContext::new(
                    openehr::rm::data_types::DvDateTime::new("2026-07-31T09:00:00Z").expect("time"),
                    openehr::terminology::setting::PRIMARY_MEDICAL_CARE,
                )
                .expect("context"),
            )
            .expect("event composition");
        for (path, want) in [
            ("composer/name", "Dr A Nurse"),
            ("language/code_string", "en"),
            ("territory/terminology_id/value", "ISO_3166-1"),
            ("context/start_time/value", "2026-07-31T09:00:00Z"),
            ("context/start_time", "2026-07-31T09:00:00Z"),
        ] {
            let at = IdentifiedPath {
                root: "c".to_owned(),
                predicate: None,
                path: Some(path.to_owned()),
            };
            assert_eq!(
                super::resolve(&started, &at, "uid").expect(path).cell,
                Cell::Str(want.to_owned()),
                "{path}"
            );
        }
        for path in [
            "context/start_time",
            "context/start_time/value",
            "context/end_time/value",
        ] {
            let operand = super::resolve(
                &started,
                &IdentifiedPath {
                    root: "c".to_owned(),
                    predicate: None,
                    path: Some(path.to_owned()),
                },
                "uid",
            )
            .unwrap();
            if path.contains("end_time") {
                assert_eq!(operand, Cell::Null.into());
            } else {
                assert_eq!(operand, at("2026-07-31T09:00:00Z"));
            }
        }
        // A path that stops at a structure other than a code phrase, a
        // date-time or a duration is refused by name, not answered with
        // nothing (the README says so).
        for path in ["composer", "context"] {
            let at = IdentifiedPath {
                root: "c".to_owned(),
                predicate: None,
                path: Some(path.to_owned()),
            };
            let refused = resolve_scalar(&started, &at, "uid").expect_err(path);
            assert!(
                refused.to_string().contains("whole structure"),
                "{path}: {refused}"
            );
        }
    }

    /// `lib:A-140`: an interval event's `width` reads as its text at the end of
    /// a path, and `…/width/value` reaches the same.
    #[test]
    fn an_interval_events_width_reads_as_its_text() {
        use openehr::rm::common::LocatableAttrs;
        use openehr::rm::data_structures::{History, IntervalEvent, ItemTree};
        use openehr::rm::data_types::{CodePhrase, DvDateTime, DvDuration};
        use openehr::rm::ehr::{EntryAttrs, Observation};

        let at = |n: &str, id: &str| LocatableAttrs::named(n, id).expect("attrs");
        let event = IntervalEvent::new(
            at("24 hour mean", "at0002"),
            DvDateTime::new("2026-07-31T08:00:00Z").expect("time"),
            ItemTree::new(at("tree", "at0003"), vec![]).into(),
            DvDuration::new("PT24H").expect("width"),
            openehr::terminology::event_math_function::MEAN,
        )
        .expect("interval event");
        let observation = Observation::new(
            at(
                "Blood pressure",
                "openEHR-EHR-OBSERVATION.blood_pressure.v2",
            ),
            EntryAttrs::about_subject(
                CodePhrase::new("ISO_639-1", "en").expect("language"),
                CodePhrase::new("IANA_character-sets", "UTF-8").expect("encoding"),
            ),
            History::new(
                at("history", "at0001"),
                DvDateTime::new("2026-07-31T08:00:00Z").expect("origin"),
                vec![event.into()],
                None,
            )
            .expect("history"),
        );
        let composition =
            conformance::sample_composition("Encounter").with_content(observation.into());
        for path in [
            "content/data/events/width",
            "content/data/events/width/value",
        ] {
            let at = IdentifiedPath {
                root: "c".to_owned(),
                predicate: None,
                path: Some(path.to_owned()),
            };
            assert_eq!(
                resolve_scalar(&composition, &at, "uid").expect(path),
                Cell::Str("PT24H".to_owned()),
                "{path}"
            );
        }
    }

    /// `lib:A-136`: a path ending at a `CODE_PHRASE` reads as its code string,
    /// and openEHR's own `…/code_string` reaches the same value.
    #[test]
    fn a_code_phrase_at_the_end_of_a_path_reads_as_its_code() {
        let composition = conformance::sample_composition("Encounter");
        for path in [
            "category/defining_code",
            "category/defining_code/code_string",
        ] {
            let at = IdentifiedPath {
                root: "c".to_owned(),
                predicate: None,
                path: Some(path.to_owned()),
            };
            assert_eq!(
                resolve_scalar(&composition, &at, "uid").expect(path),
                Cell::Str("433".to_owned()),
                "{path}"
            );
        }
    }

    #[test]
    fn internal_planning_guards_refuse_or_panic_when_called_out_of_order() {
        let bare: AqlQuery = "SELECT e/ehr_id/value FROM EHR e LIMIT 1"
            .parse()
            .expect("query");
        assert!(single_containment(&bare.from).is_err());

        let nested: AqlQuery = "
            SELECT o/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
                CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.test.v1]
            LIMIT 1
        "
        .parse()
        .expect("query");
        assert!(single_containment(&nested.from).is_err());
        let AqlFrom::Contains { left, right, .. } = &nested.from else {
            panic!("fixture did not parse containment");
        };
        let rightmost = match right.as_ref() {
            AqlFrom::Contains { right, .. } => right.clone(),
            AqlFrom::Class(_) => right.clone(),
            other => panic!("unexpected fixture tree: {other:?}"),
        };
        let left_nested = AqlFrom::Contains {
            left: Box::new(AqlFrom::Contains {
                left: left.clone(),
                negated: false,
                right: rightmost.clone(),
            }),
            negated: false,
            right: rightmost,
        };
        assert!(single_containment(&left_nested).is_err());

        let composition = conformance::sample_composition("Encounter");
        let exists_query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            WHERE EXISTS c/context
            LIMIT 1
        "
        .parse()
        .expect("query");
        let exists = exists_query.where_clause.as_ref().expect("where");
        assert!(matches!(exists, Expr::Exists(_)));
        assert!(
            std::panic::catch_unwind(|| eval_expr(exists, &composition, &params(), "uid")).is_err()
        );

        let function_query: AqlQuery = "
            SELECT c/name/value
            FROM EHR e[ehr_id/value=$ehrUid]
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            WHERE LENGTH(c/name/value) = 1
            LIMIT 1
        "
        .parse()
        .expect("query");
        let Some(Expr::Compare {
            lhs: Operand::Function { .. },
            ..
        }) = function_query.where_clause.as_ref()
        else {
            panic!("fixture did not parse a function operand");
        };
        let Expr::Compare { lhs, .. } = function_query.where_clause.as_ref().unwrap() else {
            unreachable!()
        };
        assert!(
            std::panic::catch_unwind(|| eval_operand(lhs, &composition, &params(), "uid")).is_err()
        );
    }

    /// `lib:X11.7`, `db:D-50`: a refusal names the construct, never a value
    /// the caller wrote into the query or bound to a parameter. Every shape
    /// here once rendered the offending fragment back, literal and all, and
    /// `openehr-axa` returns the message in its `400` body.
    #[test]
    fn a_refusal_never_echoes_a_value_from_the_query_or_its_parameters() {
        let store = ReadStore::one();
        let ehr = "FROM EHR e[ehr_id/value=$ehrUid]";
        let comp = "CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]";
        let secret = "name/value='Zebediah'";
        let queries = [
            format!("SELECT 'Zebediah' {ehr} {comp} LIMIT 1"),
            format!("SELECT e/items[{secret}] {ehr} {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[ehr_id/value=974531] {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[ehr_id/value!='Zebediah'] {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[other[{secret}]/value='x'] {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[{secret}] NOT {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[{secret}] {comp} {comp} LIMIT 1"),
            // Refused only once a composition has been read.
            format!("SELECT c/content[{secret}]/data, c/context {ehr} {comp} LIMIT 1"),
            format!("SELECT c/name {ehr} {comp} LIMIT 1"),
            format!("SELECT c/name[value!='Zebediah'] {ehr} {comp} LIMIT 1"),
        ];
        let params = HashMap::from([("ehrUid".to_owned(), Literal::String(RECORD.to_owned()))]);
        let mut refused = 0;
        for text in &queries {
            let Ok(query) = text.parse::<AqlQuery>() else {
                continue;
            };
            if let Err(error) = execute(&store, &query, &params) {
                let message = error.to_string();
                assert!(!message.contains("Zebediah"), "{text} => {message}");
                assert!(!message.contains("974531"), "{text} => {message}");
                refused += 1;
            }
        }
        // A parameter that is not an `ehr_id` at all is a submitted value too.
        let query: AqlQuery = format!("SELECT c/name/value {ehr} {comp} LIMIT 1")
            .parse()
            .expect("parses");
        let params = HashMap::from([(
            "ehrUid".to_owned(),
            Literal::String("Zebediah Quux, 974531".to_owned()),
        )]);
        let error = execute(&store, &query, &params).expect_err("not an ehr_id");
        assert!(matches!(error, StoreError::AqlUnsupported(_)), "{error:?}");
        assert_eq!(error.to_string(), "AQL: malformed ehr_id");
        assert!(refused > 0);
    }

    /// `lib:X11.7a`: an identifier the caller wrote may be named, so the refusal
    /// is actionable, but only truncated. A document pasted where a name
    /// belongs must not come back whole in a response or a log.
    #[test]
    fn a_refusal_truncates_every_identifier_it_names() {
        let store = ReadStore::one();
        let long = "q".repeat(500);
        let too_long = "q".repeat(openehr::ParseError::MAX_ECHO + 1);
        let ehr = "FROM EHR e[ehr_id/value=$ehrUid]";
        let comp = "CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]";
        let ok = format!("SELECT c/name/value {ehr} {comp}");
        let queries = [
            format!("SELECT {long}/x {ehr} {comp} LIMIT 1"),
            format!("SELECT c/name FROM {long} e[ehr_id/value=$ehrUid] {comp} LIMIT 1"),
            format!("SELECT c/name {ehr} CONTAINS {long} c LIMIT 1"),
            format!("SELECT e/{long} {ehr} {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[{long}/value='x'] {comp} LIMIT 1"),
            format!("SELECT c/name FROM EHR e[ehr_id/value=${long}] {comp} LIMIT 1"),
            format!("{ok} WHERE c/a = ${long} LIMIT 1"),
            format!("{ok} WHERE {long}(c/a) = 1 LIMIT 1"),
            format!(
                "SELECT {long}x/name FROM EHR {long}[ehr_id/value=$ehrUid] \
                 CONTAINS COMPOSITION {long}x[openEHR-EHR-COMPOSITION.encounter.v1] \
                 WHERE {long}/a = 1 LIMIT 1"
            ),
        ];
        let params = HashMap::from([("ehrUid".to_owned(), Literal::String(RECORD.to_owned()))]);
        for text in &queries {
            let query: AqlQuery = text.parse().expect(text);
            let message = execute(&store, &query, &params)
                .expect_err(text)
                .to_string();
            // Lowercased: the parser upper-cases a function name.
            let lower = message.to_lowercase();
            assert!(lower.contains("q…"), "{message}");
            assert!(!lower.contains(&too_long), "{message}");
        }
        // A parameter bound to the wrong kind is named by its name, too.
        let query: AqlQuery =
            format!("SELECT c/name FROM EHR e[ehr_id/value=${long}] {comp} LIMIT 1")
                .parse()
                .expect("parses");
        let wrong = HashMap::from([(long.clone(), Literal::Integer(1))]);
        let message = execute(&store, &query, &wrong)
            .expect_err("not a string")
            .to_string();
        assert!(message.contains("q…"), "{message}");
        assert!(!message.contains(&too_long), "{message}");
    }

    #[test]
    fn a_query_over_its_work_budget_is_refused_before_any_content_is_read() {
        // `db:P6.26`: three index rows (one container, three versions; the
        // index keeps a row per version), and a budget of two.
        let mut store = ReadStore::one();
        let row = store.index[0].clone();
        store.index = vec![row.clone(), row.clone(), row];
        let query: AqlQuery = "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
             CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1"
            .parse()
            .expect("parses");
        let params = HashMap::from([("ehrUid".to_owned(), Literal::String(RECORD.to_owned()))]);

        let error =
            super::execute_with_budget(&store, &query, &params, 2).expect_err("over budget");
        assert!(
            matches!(
                error,
                StoreError::AqlBudgetExceeded {
                    candidates: 3,
                    budget: 2
                }
            ),
            "{error:?}"
        );
        assert_eq!(
            store.reads.get(),
            0,
            "no content may be read before the refusal"
        );
        // `db:D-47`: nor index rows. The refusal costs a count and nothing else.
        assert_eq!(*store.pages.borrow(), [0]);
        assert!(error.to_string().contains("narrow the query"), "{error}");

        // At the budget exactly, it runs, and `LIMIT 1` does not change that the
        // work was three candidates (one container, answered once, `db:D-20`).
        let result = super::execute_with_budget(&store, &query, &params, 3).expect("at budget");
        assert_eq!(result.rows.len(), 1);
        assert_eq!(store.reads.get(), 1);
        // And the default budget is the one `execute` applies.
        assert_eq!(execute(&store, &query, &params).expect("default"), result);
        assert_eq!(super::DEFAULT_CANDIDATE_BUDGET, 10_000);
    }

    #[test]
    fn cells_of_one_numeric_kind_order_by_value() {
        // `ORDER BY` over two integers or two reals. Both arms fell through
        // to `_ => Equal` when deleted, and nothing failed (found by `cargo
        // mutants` over this file, 2026-11-26).
        use super::compare_cells;
        use std::cmp::Ordering;
        assert_eq!(
            compare_cells(&Cell::Integer(1), &Cell::Integer(2)),
            Ordering::Less
        );
        assert_eq!(
            compare_cells(&Cell::Integer(3), &Cell::Integer(2)),
            Ordering::Greater
        );
        assert_eq!(
            compare_cells(&Cell::Number(1.5), &Cell::Number(2.5)),
            Ordering::Less
        );
        assert_eq!(
            compare_cells(&Cell::Number(2.5), &Cell::Number(1.5)),
            Ordering::Greater
        );
    }
}
