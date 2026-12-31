//! Validating a Reference Model instance against an archetype: `K15.18`–`K15.23`.
//!
//! # What this checks, and against what
//!
//! [`validate_against_archetype`] walks an RM instance against an
//! [`Archetype`]'s `definition` in parallel, attribute by attribute, and
//! reports every place the instance does not conform: an attribute missing
//! where the archetype requires it or present where it prohibits it
//! (`existence`), too many or too few of something (`cardinality`,
//! `occurrences`), a node identifier or RM class that does not match, and a
//! primitive value outside what its `C_PRIMITIVE` permits.
//!
//! **A specialised archetype is not enough by itself, and the report says so.**
//! It states only what it changes, and this function neither merges its parent in
//! nor expands a template (`K15.14`–`K15.17`). So the root
//! is reported unchecked, and so is a node its parent may define; what the
//! archetype itself states is still checked (`K15.42`). Merge the two first with
//! [`crate::am::flatten()`], or say with [`Archetype::as_flat`] that the archetype
//! is merged already. This function validates
//! against an archetype, not against an operational template (`K15.15`), because
//! this crate does not produce one (`K15.31`).
//!
//! # Which constraint a node is checked against
//!
//! The one with its code. The root of an archetype carries that archetype's
//! identifier instead, so it is matched to a filled slot that names the archetype
//! (or, with a repository, the nearest archetype it specialises), or to an open one
//! for its class. A data value carries neither, so each
//! alternative that allows its class is tried, and one it satisfies is enough
//! (`K15.41`). A constraint on a class allows the classes that inherit from it.
//!
//! A `use_node` refers to a complex object inside this same flat archetype.
//! Its class, attributes, and tuples apply at the reference's own path.
//! Its count applies unless the reference states one locally. Unresolved
//! references leave the affected checks unchecked (`K15.20`, `K15.32`).
//!
//! # `ARCHETYPE_SLOT` and `C_ARCHETYPE_ROOT`: resolved only with a repository
//!
//! [`validate_against_archetype`] never resolves either — there is nowhere
//! for it to resolve them *from* (`K15.24`). [`validate_with_repository`]
//! takes an [`crate::am::ArchetypeRepository`] and, for a `C_ARCHETYPE_ROOT`
//! (a slot a template has already filled, naming the filler archetype by
//! id), resolves it and validates the same subtree against the filler's own
//! `definition` and terminology.
//!
//! It also takes the parents of a specialised archetype from there, whether that
//! is the one given or a filler, and checks the record against them all merged
//! (`K15.44`). Where they cannot be had or merged, the root is unchecked with the
//! reason, and what the archetype states itself is still checked (`K15.42`).
//!
//! A bare `ARCHETYPE_SLOT` is different in kind: **which** archetype filled it
//! is recorded on the *instance*'s `ARCHETYPED.archetype_id`, which
//! [`crate::path::Node::archetype_details`] exposes (`A-60`). That alone
//! settles whether it may be there: not in a closed slot, nor where the slot's
//! `include` and `exclude` keep it out (`K15.46`). With a repository its content is
//! then checked against its own archetype. Without one, that is not part of the
//! verdict.
//!
//! # What the archetype does not state is the Reference Model's
//!
//! `existence`, `cardinality` and `occurrences` are written only to narrow what
//! the Reference Model already says. Where one is not written nothing is
//! reported for it here: whether the record keeps the Reference Model's own rule
//! is [`crate::validation`]'s verdict (`K15.38`, `K15.19`).
//!
//! # `K15.20`: no partial pass
//!
//! A construct this module cannot check — a regular expression, in a slot's
//! assertion or a `C_STRING`, that uses more than cADL lists (`K15.45`); a
//! `C_ARCHETYPE_ROOT` when no repository is supplied, or when retrieval
//! fails (`K15.27`), or when the caller has not opted into an
//! unestablished-provenance result (`K15.26`); a `C_UNSUPPORTED` primitive
//! constraint; a date or time pattern; a `C_ATTRIBUTE_TUPLE` co-varying
//! constraint (see [`crate::am::CAttributeTuple`]) — is recorded as
//! [`Unchecked`], never silently treated as satisfied.
//! [`ArchetypeReport::is_conformant`] is `false` whenever anything is
//! unchecked, exactly as it is when something is violated: an unchecked node
//! is not a passing node.
//!
//! # `K15.19`: a separate verdict from Reference-Model validation
//!
//! [`ArchetypeViolation`] is a different type from [`crate::error::Violation`]
//! on purpose. "This is not a valid `COMPOSITION`" ([`crate::validation`]) and
//! "this is a valid `COMPOSITION` that does not conform to this archetype"
//! (here) are different facts about a document, and this module does not
//! re-check any RM-level invariant — a caller wanting both runs both.
//!
//! # `K15.21`: no node content
//!
//! A violation carries an archetype path, the archetype identifier, and which
//! check failed — never the value that failed it (`X11.7`), on the same terms
//! [`crate::validation`] holds for Reference-Model violations.
//!
//! # `K15.22`: internal codes only
//!
//! An `at`-code is checked against the archetype's own value sets and inline
//! code lists — the terminology this crate has in hand. A binding to an
//! external terminology (SNOMED CT, LOINC) is never consulted here, so it is
//! never reported as satisfied; `S1.10` still governs external terminology
//! generally.
//!
//! # `K15.23`: deterministic and offline
//!
//! Every function here is a pure walk over two trees already in memory. There
//! is no I/O to make non-deterministic in the first place.

use crate::am::archetype::Archetype;
use crate::am::archetype_hrid::{ArchetypeHrid, names};
use crate::am::constraint::{
    ArchetypeSlot, CAttribute, CAttributeTuple, CComplexObject, CComplexObjectProxy, CObject,
    CPrimitive, CPrimitiveObject, CPrimitiveTuple, ConstraintStatus, NodeIdSyntax,
};
use crate::am::expansion::Trials;
use crate::am::flatten::proxy_target;
use crate::am::lineage::{LineageError, flatten_with_repository, retrieve, slots_for_a_parent};
use crate::am::multiplicity::MultiplicityInterval;
use crate::am::pattern;
use crate::am::repository::ArchetypeRepository;
use crate::am::rm_classes::{rm_class_conforms_to, rm_class_has_attribute};
use crate::am::slot;
use crate::am::temporal_pattern::Patterned;
use crate::am::terminology::ArchetypeTerminology;
use crate::base::{Interval, Real};
use crate::path::{Node, Scalar};
use core::cmp::Ordering;
use core::fmt;
use std::collections::BTreeMap;

/// One way an instance failed to conform to the archetype it was checked
/// against.
///
/// Carries no node content (`X11.7`, `K15.21`): only the archetype path, the
/// archetype identifier, and a stable tag for which check failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchetypeViolation {
    archetype_path: String,
    archetype_id: ArchetypeHrid,
    constraint: &'static str,
}

impl ArchetypeViolation {
    /// The archetype path to the offending node, from the root of the
    /// validated object. Empty for the root itself.
    #[must_use]
    pub fn archetype_path(&self) -> &str {
        &self.archetype_path
    }

    /// The archetype this instance was checked against.
    #[must_use]
    pub const fn archetype_id(&self) -> &ArchetypeHrid {
        &self.archetype_id
    }

    /// Which check failed: `Existence`, `Cardinality`, `Occurrences`,
    /// `Rm_type_name_matches`, `Unrecognised_node_id`,
    /// `Primitive_kind_mismatch`, or the `C_*` constraint kind that rejected
    /// the value.
    #[must_use]
    pub const fn constraint(&self) -> &'static str {
        self.constraint
    }
}

impl fmt::Display for ArchetypeViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} does not satisfy {}",
            if self.archetype_path.is_empty() {
                "/"
            } else {
                &self.archetype_path
            },
            self.archetype_id,
            self.constraint
        )
    }
}

/// A node this module could not check against its constraint, and why
/// (`K15.20`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unchecked {
    archetype_path: String,
    reason: &'static str,
    /// Design-time vocabulary safe to echo (`X11.7`) — an archetype id, a
    /// [`crate::am::RepositoryError`]'s own text — never node content.
    /// `None` when `reason` alone says everything there is to say.
    detail: Option<String>,
}

impl Unchecked {
    /// The archetype path to the unchecked node.
    #[must_use]
    pub fn archetype_path(&self) -> &str {
        &self.archetype_path
    }

    /// Why it could not be checked.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        self.reason
    }

    /// Further detail, where `reason` alone does not say everything — an
    /// archetype identifier, a retrieval failure's own message. Design-time
    /// vocabulary only, never node content (`X11.7`).
    #[must_use]
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

/// The outcome of validating one instance against one archetype.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchetypeReport {
    violations: Vec<ArchetypeViolation>,
    unchecked: Vec<Unchecked>,
    unverified_provenance: Vec<String>,
}

impl ArchetypeReport {
    /// Every place the instance did not conform, in document order.
    #[must_use]
    pub fn violations(&self) -> &[ArchetypeViolation] {
        &self.violations
    }

    /// Every node this module could not check, in document order.
    #[must_use]
    pub fn unchecked(&self) -> &[Unchecked] {
        &self.unchecked
    }

    /// Archetype paths validated using an archetype, a filler or a parent, whose
    /// provenance could not be established, because the caller opted in
    /// (`RepositoryOptions::allow_unestablished_provenance`, `K15.26`).
    /// Recorded, not hidden, even though the caller allowed it.
    ///
    /// From [`validate_against_opt`] these are archetype identifiers instead, as
    /// [`crate::am::OperationalTemplate::unverified_provenance`] lists them: the
    /// template was expanded before there was a record to have paths.
    #[must_use]
    pub fn unverified_provenance(&self) -> &[String] {
        &self.unverified_provenance
    }

    /// Whether the instance conforms.
    ///
    /// `K15.20`: **no partial pass.** `false` if anything violated a
    /// constraint, and equally `false` if anything was left unchecked — a
    /// node this module could not evaluate is not a node it can vouch for.
    #[must_use]
    pub fn is_conformant(&self) -> bool {
        self.violations.is_empty() && self.unchecked.is_empty()
    }
}

/// Whether to use a resolved archetype whose provenance could not be
/// established (`K15.26`). Off by default: retrieval that cannot verify what
/// it retrieved does not get to validate against it silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RepositoryOptions {
    allow_unestablished_provenance: bool,
}

impl RepositoryOptions {
    /// Allows validation to proceed using a [`crate::am::Resolved`] archetype
    /// with no [`crate::am::Provenance`]. Every path where this happens is
    /// recorded in [`ArchetypeReport::unverified_provenance`] regardless.
    #[must_use]
    pub const fn allow_unestablished_provenance(mut self) -> Self {
        self.allow_unestablished_provenance = true;
        self
    }

    pub(super) const fn allows_unestablished_provenance(self) -> bool {
        self.allow_unestablished_provenance
    }
}

/// Accumulates violations and unchecked nodes while walking the two trees.
///
/// Pass the current archetype separately. A filler retrieved during the
/// walk has its own definition and terminology, and a shorter lifetime.
struct Ctx<'a> {
    repository: Option<&'a dyn ArchetypeRepository>,
    component_terminologies: Option<&'a BTreeMap<String, ArchetypeTerminology>>,
    options: RepositoryOptions,
    violations: Vec<ArchetypeViolation>,
    unchecked: Vec<Unchecked>,
    unverified_provenance: Vec<String>,
    /// While the walk is in a specialised archetype whose parent is not merged
    /// in: its depth. A node with a code less deep than that may be one the
    /// parent defines. `0` in a flat archetype.
    unmerged_depth: usize,
    trials: Trials,
}

impl Ctx<'_> {
    /// Whether `node`, which the archetype in hand does not account for, may be
    /// one its parent does.
    fn may_be_inherited(&self, node: Node<'_>) -> bool {
        self.unmerged_depth > 0
            && (filler_of(node).is_some()
                || node
                    .archetype_node_id()
                    .is_none_or(|id| NodeIdSyntax::specialisation_depth(id) < self.unmerged_depth))
    }

    fn violation(&mut self, archetype_id: &ArchetypeHrid, path: &str, constraint: &'static str) {
        self.violations.push(ArchetypeViolation {
            archetype_path: path.to_owned(),
            archetype_id: archetype_id.clone(),
            constraint,
        });
    }

    fn unchecked(&mut self, path: &str, reason: &'static str) {
        self.unchecked.push(Unchecked {
            archetype_path: path.to_owned(),
            reason,
            detail: None,
        });
    }

    fn unchecked_detail(&mut self, path: &str, reason: &'static str, detail: impl Into<String>) {
        self.unchecked.push(Unchecked {
            archetype_path: path.to_owned(),
            reason,
            detail: Some(detail.into()),
        });
    }

    /// Records that what is at `path` was checked with an archetype whose
    /// provenance is not established (`K15.26`).
    fn on_trust(&mut self, path: &str) {
        // A filler and its parent can both be on trust.
        if !self.unverified_provenance.iter().any(|known| known == path) {
            self.unverified_provenance.push(path.to_owned());
        }
    }

    fn finish(self) -> ArchetypeReport {
        ArchetypeReport {
            violations: self.violations,
            unchecked: self.unchecked,
            unverified_provenance: self.unverified_provenance,
        }
    }
}

/// Validates `root` against `archetype`'s definition (`K15.18`).
///
/// See the module documentation for what "against" means here. A specialised
/// `archetype` is never enough for a conformant report unless
/// [`Archetype::as_flat`] says it is complete.
///
/// **Whether `archetype` is the right archetype for `root` is the caller's
/// question, not this function's.** The definition's own root node id
/// (`id1`, conventionally) is an ADL-internal label, not what an instance
/// carries: openEHR's own convention gives the *root* of an archetyped
/// substructure an `archetype_node_id` equal to the archetype identifier
/// itself, recorded on `ARCHETYPED.archetype_id` rather than mirrored onto
/// `archetype_node_id` in every RM class this crate's [`crate::path::Node`]
/// walks — [`crate::validation`] already checks that identifier against the
/// RM class it annotates (`Archetype_id_rm_entity_matches`). Comparing the
/// root's own id here would be comparing two different things that happen to
/// look alike, so this function checks the RM class the archetype declares
/// and starts walking from there.
///
/// # Examples
///
/// A cluster archetype that requires one element, and a cluster that has
/// none. The Reference Model accepts the cluster; the archetype does not.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use openehr::am::{
///     Archetype, ArchetypeTerminology, TermDefinition, parse_definition,
///     validate_against_archetype,
/// };
/// use openehr::path::Pathable;
/// use openehr::rm::data_structures::Cluster;
///
/// let definition = parse_definition(
///     "CLUSTER[id1] matches {
///         items cardinality matches {1..*; unordered} matches {
///             ELEMENT[id2] occurrences matches {1}
///         }
///     }",
/// )?;
/// let mut terms = BTreeMap::new();
/// for (code, text) in [("id1", "Device"), ("id2", "Serial number")] {
///     terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
/// }
/// let archetype = Archetype::new(
///     "openEHR-EHR-CLUSTER.device.v1".parse()?,
///     definition,
///     ArchetypeTerminology::new("en", terms)?,
/// )?;
///
/// let empty: Cluster = serde_json::from_str(
///     r#"{"name": {"value": "Device"},
///         "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1",
///         "items": []}"#,
/// )?;
/// let report = validate_against_archetype(&archetype, empty.as_node());
/// assert!(!report.is_conformant());
/// // Each violation names an archetype path and the constraint broken.
/// assert!(!report.violations().is_empty());
///
/// let with_one: Cluster = serde_json::from_str(
///     r#"{"name": {"value": "Device"},
///         "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1",
///         "items": [{"_type": "ELEMENT",
///                    "name": {"value": "Serial number"},
///                    "archetype_node_id": "id2",
///                    "value": {"_type": "DV_TEXT", "value": "SN-1"}}]}"#,
/// )?;
/// assert!(validate_against_archetype(&archetype, with_one.as_node()).is_conformant());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn validate_against_archetype(archetype: &Archetype, root: Node<'_>) -> ArchetypeReport {
    let mut ctx = Ctx {
        repository: None,
        component_terminologies: None,
        options: RepositoryOptions::default(),
        violations: Vec::new(),
        unchecked: Vec::new(),
        unverified_provenance: Vec::new(),
        unmerged_depth: 0,
        trials: Trials::default(),
    };
    run(archetype, root, &mut ctx);
    ctx.finish()
}

/// Validates `root` against an operational template offline (`K15.15`, `K15.23`,
/// `K15.51`).
///
/// Embedded `C_ARCHETYPE_ROOT` fillers are validated against their inlined
/// constraint trees and `component_terminologies` without consulting any
/// external repository. Any filler whose terminology is absent from the
/// operational template is reported *unchecked* (`K15.20`).
#[must_use]
pub fn validate_against_opt(
    opt: &crate::am::OperationalTemplate,
    root: Node<'_>,
) -> ArchetypeReport {
    let mut ctx = Ctx {
        repository: None,
        component_terminologies: Some(opt.component_terminologies()),
        options: RepositoryOptions::default(),
        violations: Vec::new(),
        unchecked: Vec::new(),
        unverified_provenance: opt.unverified_provenance().to_vec(),
        unmerged_depth: 0,
        trials: Trials::default(),
    };
    run(opt.archetype(), root, &mut ctx);
    ctx.finish()
}

/// Validates `root` against `archetype`'s definition, resolving any
/// `C_ARCHETYPE_ROOT` filler, and every parent of a specialised archetype, through
/// `repository` (`K15.18`, `K15.24`, `K15.44`).
///
/// A specialised archetype is merged again on each call. To check many records
/// against one, merge it once with
/// [`flatten_with_repository`] and give the
/// result.
///
/// See the module documentation for exactly what is and is not resolved: a
/// filled slot (`C_ARCHETYPE_ROOT`) is; a bare `ARCHETYPE_SLOT` is not, even
/// here, because nothing in this crate can name which archetype fills it.
#[must_use]
pub fn validate_with_repository(
    archetype: &Archetype,
    root: Node<'_>,
    repository: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> ArchetypeReport {
    let mut ctx = Ctx {
        repository: Some(repository),
        component_terminologies: None,
        options,
        violations: Vec::new(),
        unchecked: Vec::new(),
        unverified_provenance: Vec::new(),
        unmerged_depth: 0,
        trials: Trials::default(),
    };
    run(archetype, root, &mut ctx);
    ctx.finish()
}

fn run(archetype: &Archetype, root: Node<'_>, ctx: &mut Ctx<'_>) {
    if !rm_class_conforms_to(root.type_name(), archetype.rm_type_name()) {
        // A root of the wrong RM class invalidates everything beneath it too
        // — walking further would only produce a cascade of "attribute not
        // found" noise from a class the archetype never described.
        ctx.violation(archetype.archetype_id(), "", "Rm_type_name_matches");
        return;
    }
    walk_definition(archetype, root, "", ctx);
}

/// Checks `node` against the whole of `archetype`, whose root it is.
///
/// A specialised one is merged with its parents first, where there is a repository
/// to have them from (`K15.44`). Where that fails the root is unchecked, and what
/// the archetype states itself is still checked (`K15.42`).
fn walk_definition(archetype: &Archetype, node: Node<'_>, path: &str, ctx: &mut Ctx<'_>) {
    let merged = ctx
        .repository
        .filter(|_| !archetype.is_flat())
        .map(|repository| flatten_with_repository(archetype, repository, ctx.options));
    let archetype = match &merged {
        Some(Ok(flattened)) => {
            if !flattened.unverified_provenance().is_empty() {
                ctx.on_trust(path);
            }
            flattened.archetype()
        }
        Some(Err(error)) => {
            ctx.unchecked_detail(
                path,
                "a specialised archetype could not be merged with its parents",
                error.to_string(),
            );
            archetype
        }
        None => {
            if !archetype.is_flat() {
                ctx.unchecked_detail(
                    path,
                    "a specialised archetype states only what it changes, and its parent's \
                     constraints are not merged in (flatten, or validate_with_repository)",
                    archetype.archetype_id().to_string(),
                );
            }
            archetype
        }
    };
    if !archetype.rules().is_empty() {
        ctx.unchecked_detail(
            path,
            "rules are not evaluated (K15.10)",
            archetype.archetype_id().to_string(),
        );
    }
    let unmerged_depth = if archetype.is_flat() {
        0
    } else {
        archetype.specialisation_depth().max(1)
    };
    let outer = core::mem::replace(&mut ctx.unmerged_depth, unmerged_depth);
    walk_complex(archetype, archetype.definition(), node, path, ctx);
    ctx.unmerged_depth = outer;
}

/// Checks every attribute constraint against the data reachable through it.
fn walk_complex(
    archetype: &Archetype,
    constraint: &CComplexObject,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    for attribute in constraint.attributes() {
        walk_attribute(archetype, attribute, node, path, ctx);
    }
    for tuple in constraint.attribute_tuples() {
        walk_attribute_tuple(
            archetype.archetype_id(),
            archetype.terminology(),
            tuple,
            node,
            path,
            ctx,
        );
    }
}

/// Three-valued outcome for one `C_PRIMITIVE_OBJECT` (a tuple row's one
/// column) or, aggregated, for a whole row or the whole tuple —
/// `walk_primitive`'s own binary violation-or-not is not enough here,
/// because an *unchecked* column (a date pattern, `C_UNSUPPORTED`, …)
/// must keep a row's fate open rather than being folded into either
/// "matches" or "does not match".
#[derive(Clone, Copy, PartialEq, Eq)]
enum TupleVerdict {
    Conforms,
    Violates,
    Unchecked,
}

/// A `C_ATTRIBUTE_TUPLE`: whether the instance's actual values across every
/// co-varying attribute, taken together, match one of the permitted rows.
///
/// Delegates each column's own comparison to [`walk_primitive`] itself —
/// against a scratch [`Ctx`] whose result is inspected and discarded —
/// rather than re-implementing the six primitive kinds' comparison rules a
/// second time (`lib:A-33` is the standing reason this crate keeps a rule in
/// exactly one place). The three-valued combination above it is the only
/// logic this function adds.
fn walk_attribute_tuple(
    archetype_id: &ArchetypeHrid,
    terminology: &ArchetypeTerminology,
    tuple: &CAttributeTuple,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    // Resolve each co-varying attribute to exactly one instance value.
    // AOM2's own tuple examples are always single-valued attributes
    // (`units`, `magnitude`, `value`, `symbol`) — a container attribute, or
    // one absent entirely, is not a shape this check can resolve to a
    // single value to compare, so it is reported unchecked rather than
    // guessed at.
    let mut values: Vec<Node<'_>> = Vec::with_capacity(tuple.members().len());
    for attribute in tuple.members() {
        let attr_path = format!("{path}/{}", attribute.rm_attribute_name());
        match node.children(attribute.rm_attribute_name()).as_slice() {
            [only] => values.push(*only),
            other => {
                ctx.unchecked_detail(
                    &attr_path,
                    "C_ATTRIBUTE_TUPLE column does not resolve to exactly one value",
                    format!("{} value(s)", other.len()),
                );
                return;
            }
        }
    }

    let column_verdict = |primitive: &CPrimitiveObject, value: Node<'_>| -> TupleVerdict {
        let mut scratch = Ctx {
            repository: ctx.repository,
            component_terminologies: ctx.component_terminologies,
            options: ctx.options,
            violations: Vec::new(),
            unchecked: Vec::new(),
            unverified_provenance: Vec::new(),
            unmerged_depth: ctx.unmerged_depth,
            trials: Trials::default(),
        };
        walk_primitive(
            archetype_id,
            terminology,
            primitive.constraint(),
            value,
            "",
            &mut scratch,
        );
        if !scratch.violations.is_empty() {
            TupleVerdict::Violates
        } else if !scratch.unchecked.is_empty() {
            TupleVerdict::Unchecked
        } else {
            TupleVerdict::Conforms
        }
    };

    // A row conforms only if every column does (`Violates` anywhere wins);
    // an `Unchecked` column keeps the row open unless a later column
    // outright violates.
    let row_verdict = |row: &CPrimitiveTuple| -> TupleVerdict {
        row.members()
            .iter()
            .zip(&values)
            .map(|(primitive, &value)| column_verdict(primitive, value))
            .fold(TupleVerdict::Conforms, |acc, v| match (acc, v) {
                (TupleVerdict::Violates, _) | (_, TupleVerdict::Violates) => TupleVerdict::Violates,
                (TupleVerdict::Unchecked, _) | (_, TupleVerdict::Unchecked) => {
                    TupleVerdict::Unchecked
                }
                (TupleVerdict::Conforms, TupleVerdict::Conforms) => TupleVerdict::Conforms,
            })
    };

    // The tuple as a whole conforms if any row does (`Conforms` anywhere
    // wins); an `Unchecked` row keeps the whole tuple open unless a
    // `Conforms` row is found. Only when every row definitely violates is
    // the tuple itself a violation — the instance's values do not match any
    // permitted combination. An empty `tuples` list (AOM2 allows it, `0..1`)
    // has no combination to compare against at all, so `reduce` returning
    // `None` becomes `Unchecked` rather than `Violates` — this crate has no
    // stated reading of what an attribute tuple naming no rows means for
    // conformance, and is not inventing one here.
    let verdict = tuple
        .tuples()
        .iter()
        .map(row_verdict)
        .reduce(|acc, v| match (acc, v) {
            (TupleVerdict::Conforms, _) | (_, TupleVerdict::Conforms) => TupleVerdict::Conforms,
            (TupleVerdict::Unchecked, _) | (_, TupleVerdict::Unchecked) => TupleVerdict::Unchecked,
            (TupleVerdict::Violates, TupleVerdict::Violates) => TupleVerdict::Violates,
        })
        .unwrap_or(TupleVerdict::Unchecked);

    match verdict {
        TupleVerdict::Conforms => {}
        TupleVerdict::Violates => ctx.violation(archetype_id, path, "C_ATTRIBUTE_TUPLE"),
        TupleVerdict::Unchecked => {
            let names = tuple
                .members()
                .iter()
                .map(CAttribute::rm_attribute_name)
                .collect::<Vec<_>>()
                .join(", ");
            ctx.unchecked_detail(
                path,
                "C_ATTRIBUTE_TUPLE: no row could be confirmed or ruled out for every column",
                names,
            );
        }
    }
}

/// Whether `attribute` asks something of an attribute that the class of `node` does
/// not have.
///
/// No record holds one, so its absence says nothing about this one. Reading it as an
/// attribute left out refused valid records where the archetype requires it, and hid
/// the constraint where it does not (`A-196`).
fn asks_what_no_record_has(attribute: &CAttribute, node: Node<'_>) -> bool {
    let asks = !attribute.children().is_empty()
        || attribute
            .existence()
            .is_some_and(|existence| !permits(existence, 0));
    asks && rm_class_has_attribute(node.type_name(), attribute.rm_attribute_name()) == Some(false)
}

/// One `C_ATTRIBUTE`: existence, cardinality, and each alternative beneath it.
fn walk_attribute(
    archetype: &Archetype,
    attribute: &CAttribute,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    let archetype_id = archetype.archetype_id();
    let attr_path = format!("{path}/{}", attribute.rm_attribute_name());
    if let Some(parent) = attribute.differential_path() {
        // Differential form (`A-70`): the attribute belongs to the object
        // `parent` names. Only flattening can resolve this path (`K15.43`).
        // Reading it under `node` would check the wrong object.
        ctx.unchecked_detail(
            &attr_path,
            "C_ATTRIBUTE differential_path is not resolved (flattening, K15.11)",
            parent,
        );
        return;
    }
    let children = node.children(attribute.rm_attribute_name());

    if children.is_empty() && asks_what_no_record_has(attribute, node) {
        ctx.unchecked_detail(
            &attr_path,
            "the Reference Model stores no such attribute, so what is asked of it is not checked",
            node.type_name(),
        );
        return;
    }

    // Only what the archetype states is checked here. An unstated `existence`
    // is the Reference Model's, and whether the record satisfies that is
    // `crate::validation`'s verdict, not this one (`K15.19`, `K15.38`).
    let present = usize::from(!children.is_empty());
    if attribute
        .existence()
        .is_some_and(|existence| !permits(existence, present))
    {
        ctx.violation(archetype_id, &attr_path, "Existence");
        return;
    }

    // An unstated `cardinality` limits nothing either: `Node::children` answers
    // more than one node only for an attribute the Reference Model makes a
    // container. One that is stated applies to a container that is there. The
    // types here do not keep an empty container apart from an absent one, so an
    // empty one counts as there only where the Reference Model requires it.
    let is_there = !children.is_empty()
        || (node.type_name() == "CLUSTER" && attribute.rm_attribute_name() == "items");
    if is_there
        && attribute
            .cardinality()
            .is_some_and(|cardinality| !permits(cardinality.interval(), children.len()))
    {
        ctx.violation(archetype_id, &attr_path, "Cardinality");
    }

    // AOM2's `any_allowed`: no child constraints means any value will do, not
    // that none is recognised (`A-176`).
    if attribute.children().is_empty() {
        return;
    }

    // AOM2 lets several `C_OBJECT`s sit under one attribute as alternatives,
    // each usually distinguished by its own node id, and each with its own
    // `occurrences`. Every data child is matched to the one alternative it
    // corresponds to before any of them is checked, so that an alternative's
    // `occurrences` can be verified against how many data children actually
    // matched it — not against the attribute's total count.
    let alternatives = attribute.children();
    let assignments: Vec<_> = children
        .into_iter()
        .map(|child| walk_child(archetype, alternatives, child, &attr_path, ctx))
        .collect();

    // VSONCO counts record members, even when a member fits several
    // redefinitions. Summing the alternatives' counts would count it twice.
    let including_redefinitions = |id: &str| {
        Count::of(&assignments, |&at| {
            alternatives[at]
                .node_id()
                .is_some_and(|code| NodeIdSyntax::is_or_redefines(code, id))
        })
    };
    // A replaced optional node has no alternative of its own left to carry
    // its upper bound.
    for id in attribute.exclusive_redefinitions() {
        let count = including_redefinitions(id);
        check_occurrences(
            ctx,
            archetype_id,
            &format!("{attr_path}[{id}]"),
            count,
            &MultiplicityInterval::OPTIONAL,
        );
    }
    for (index, alternative) in alternatives.iter().enumerate() {
        // Siblings that share a code each have their own count (`A-194`).
        let shares_its_code = |id: &str| {
            let same = alternatives.iter().filter(|a| a.node_id() == Some(id));
            same.count() > 1
        };
        let count = match alternative.node_id() {
            Some(id) if !alternative.is_excluded() && !shares_its_code(id) => {
                including_redefinitions(id)
            }
            _ => Count::of(&assignments, |&at| at == index),
        };
        let node_path = match alternative.node_id() {
            Some(id) => format!("{attr_path}[{id}]"),
            None => attr_path.clone(),
        };
        // K15.32: a proxy inherits from the target's owner. With neither
        // a stated count nor a cardinality the RM alone applies (K15.38).
        let (owner, stated) = match alternative {
            CObject::Proxy(proxy) if proxy.use_target_occurrences() => {
                let Some((owner, target)) = resolve(archetype, proxy) else {
                    ctx.unchecked(
                        &node_path,
                        "cannot resolve the referenced object's count (use_target_occurrences)",
                    );
                    continue;
                };
                (owner, target.occurrences())
            }
            _ => (attribute, alternative.occurrences()),
        };
        if stated.is_some() || owner.cardinality().is_some() {
            check_occurrences(
                ctx,
                archetype_id,
                &node_path,
                count,
                &owner.effective_occurrences(stated),
            );
        }
    }
}

/// A differential definition may omit the target or constraints on it.
fn resolve<'a>(
    archetype: &'a Archetype,
    proxy: &CComplexObjectProxy,
) -> Option<(&'a CAttribute, &'a CComplexObject)> {
    archetype
        .is_flat()
        .then(|| proxy_target(archetype.definition(), proxy).ok())
        .flatten()
}

fn check_occurrences(
    ctx: &mut Ctx<'_>,
    archetype_id: &ArchetypeHrid,
    path: &str,
    count: Count,
    interval: &MultiplicityInterval,
) {
    match count.keeps(interval) {
        Some(true) => {}
        Some(false) => ctx.violation(archetype_id, path, "Occurrences"),
        None => ctx.unchecked(
            path,
            "whether occurrences is kept depends on which of several alternatives a \
             node is, and the record does not say",
        ),
    }
}

/// Whether `interval` permits `count` objects.
///
/// AOM2's `MULTIPLICITY_INTERVAL` is a `u32` interval, so a count that does not
/// fit one is permitted by none: no fallback count is invented for it.
fn permits(interval: &MultiplicityInterval, count: usize) -> bool {
    u32::try_from(count).is_ok_and(|count| interval.contains(count))
}

/// The alternatives one member satisfies, and any others for which
/// the evidence is incomplete (for instance, a missing filler archetype).
struct Assignment {
    satisfied: Vec<usize>,
    possible: Vec<usize>,
}

/// How many members of a record one constraint accounts for.
#[derive(Debug, Clone, Copy, Default)]
struct Count {
    /// Those that can be nothing else.
    sure: usize,
    /// Those that may be this one or another.
    possible: usize,
}

impl Count {
    /// If every satisfactory choice belongs to this group, the member
    /// contributes one even when no individual choice is certain.
    fn of(assignments: &[Assignment], belongs: impl Fn(&usize) -> bool) -> Self {
        let mut count = Self::default();
        for member in assignments {
            if !member.satisfied.is_empty() && member.satisfied.iter().all(&belongs) {
                count.sure += 1;
            } else if member
                .satisfied
                .iter()
                .chain(&member.possible)
                .any(&belongs)
            {
                count.possible += 1;
            }
        }
        count
    }

    /// Whether `interval` is kept, or `None` where that depends on what the
    /// undecided members turn out to be.
    fn keeps(self, interval: &MultiplicityInterval) -> Option<bool> {
        let mut readings =
            (self.sure..=self.sure + self.possible).map(|count| permits(interval, count));
        let first = readings.next()?;
        readings.all(|kept| kept == first).then_some(first)
    }
}

/// Of the alternatives that allow a value's class, those it is meant for. One for
/// a subclass comes before one for its parent, which is for every *other*
/// subclass (ADL 2 §9, *Reference Model Type Refinement*). And one that excludes
/// a class says nothing of a value another, for the same class, allows.
fn most_specific(alternatives: &[CObject], allowed: &[usize]) -> Vec<usize> {
    let class = |at: usize| {
        let name = alternatives[at].rm_type_name();
        name.split_once('<').map_or(name, |(class, _)| class)
    };
    let meant = |&at: &usize| {
        !allowed.iter().any(|&other| {
            rm_class_conforms_to(class(other), class(at))
                && (class(other) != class(at)
                    || alternatives[at].is_excluded() && !alternatives[other].is_excluded())
        })
    };
    allowed.iter().copied().filter(meant).collect()
}

/// Which of the alternatives under one attribute a member of a record can be,
/// before any of them is checked.
#[derive(Default)]
struct Candidates {
    matched: Vec<usize>,
    /// Slots filled with another archetype than the member names. It may
    /// specialise the one they name, and only its own text could say.
    perhaps: Vec<usize>,
    /// Why that text was not to be had.
    unknown: Option<LineageError>,
}

/// Finds them by the member's code, by the archetype it names where it is the
/// root of one, or by its class where it carries neither (`K15.41`).
fn candidates(alternatives: &[CObject], node: Node<'_>) -> Candidates {
    let those = |wanted: &dyn Fn(&CObject) -> bool| -> Vec<usize> {
        (0..alternatives.len())
            .filter(|&at| wanted(&alternatives[at]))
            .collect()
    };
    let Some(id) = node.archetype_node_id() else {
        return Candidates {
            matched: if alternatives.len() == 1 {
                vec![0]
            } else {
                most_specific(
                    alternatives,
                    &those(&|alternative| {
                        matches!(alternative, CObject::Primitive(_))
                            || allows_class(alternative.rm_type_name(), node)
                    }),
                )
            },
            ..Candidates::default()
        };
    };
    // AOM2 gives siblings different codes. An OPT 1.4 need not: a node renamed
    // twice is two siblings with one code, told apart by their names (`A-194`).
    let coded = those(&|alternative| alternative.node_id() == Some(id));
    if !coded.is_empty() {
        return Candidates {
            matched: coded,
            ..Candidates::default()
        };
    }
    // The root of an archetype carries that archetype's identifier, not the code
    // of the slot it fills.
    let Ok(filler) = id.parse::<ArchetypeHrid>() else {
        return Candidates::default();
    };
    let named = slots_naming(alternatives, &filler);
    if !named.is_empty() {
        return Candidates {
            matched: named,
            ..Candidates::default()
        };
    }
    Candidates {
        matched: those(&|a| matches!(a, CObject::Slot(_)) && allows_class(a.rm_type_name(), node)),
        perhaps: those(&|a| {
            matches!(a, CObject::ArchetypeRoot(_)) && allows_class(a.rm_type_name(), node)
        }),
        unknown: None,
    }
}

/// The archetype `node` is the root of, if it is the root of one.
///
/// `archetype_details` says so. Real records leave it out where `archetype_node_id`
/// names the archetype too, and a slot such a root fills went unchecked (`A-195`).
fn filler_of(node: Node<'_>) -> Option<String> {
    node.archetype_details().map_or_else(
        || {
            node.archetype_node_id()
                .filter(|id| id.parse::<ArchetypeHrid>().is_ok())
                .map(str::to_owned)
        },
        |details| Some(details.archetype_id().to_string()),
    )
}

/// The slots filled with the archetype `filler` names.
fn slots_naming(alternatives: &[CObject], filler: &ArchetypeHrid) -> Vec<usize> {
    (0..alternatives.len())
        .filter(|&at| {
            matches!(&alternatives[at], CObject::ArchetypeRoot(root)
                if names(root.archetype_ref(), filler))
        })
        .collect()
}

/// Asks the repository, where there is one, whether the archetype `node` names
/// specialises one that a slot in `found.perhaps` does (`K15.41`). If so that is the
/// slot it fills, and not an open one beside it. If not, it fills none of them.
fn settle(
    found: Candidates,
    alternatives: &[CObject],
    node: Node<'_>,
    attr_path: &str,
    ctx: &mut Ctx<'_>,
) -> Candidates {
    let (Some(repository), Some(id), false) = (
        ctx.repository,
        node.archetype_node_id(),
        found.perhaps.is_empty(),
    ) else {
        return found;
    };
    let slots = |parent: &ArchetypeHrid| slots_naming(alternatives, parent);
    let (named, on_trust) = match slots_for_a_parent(id, &slots, repository, ctx.options) {
        Ok(answer) => answer,
        Err(error) => {
            return Candidates {
                unknown: Some(error),
                ..found
            };
        }
    };
    if on_trust {
        ctx.on_trust(attr_path);
    }
    Candidates {
        matched: if named.is_empty() {
            found.matched
        } else {
            named
        },
        ..Candidates::default()
    }
}

/// Whether `node` is of the named class, or of one that inherits from it
/// (`K15.41`), and holds what the name's parameter says (`K15.56`).
///
/// `DV_INTERVAL<DV_COUNT>` is not stated in a record. Its bounds show it, and an
/// interval with none has nothing that contradicts the parameter. `None` where
/// this crate does not know which attributes a parameter is about.
fn is_of_type(named: &str, node: Node<'_>) -> Option<bool> {
    let Some((class, parameter)) = named.split_once('<') else {
        return Some(rm_class_conforms_to(node.type_name(), named));
    };
    if !rm_class_conforms_to(node.type_name(), class) {
        return Some(false);
    }
    let parameter = parameter.strip_suffix('>')?;
    if parameter.contains(',') {
        return None;
    }
    let (attributes, held): (&[&str], _) = match class {
        "DV_INTERVAL" => (&["lower", "upper"], parameter.to_owned()),
        "REFERENCE_RANGE" => (&["range"], format!("DV_INTERVAL<{parameter}>")),
        "HISTORY" => (&["events"], format!("EVENT<{parameter}>")),
        "EVENT" | "POINT_EVENT" | "INTERVAL_EVENT" => (&["data"], parameter.to_owned()),
        _ => return None,
    };
    let answers: Vec<_> = attributes
        .iter()
        .flat_map(|attribute| node.children(attribute))
        .map(|child| is_of_type(&held, child))
        .collect();
    if answers.contains(&Some(false)) {
        return Some(false);
    }
    (!answers.contains(&None)).then_some(true)
}

/// Whether `node` may be of the named type: it is not shown to be of another.
fn allows_class(named: &str, node: Node<'_>) -> bool {
    is_of_type(named, node) != Some(false)
}

/// Decides which alternative one member of a record is, and checks it.
///
/// Where several could be meant, each is tried. One that the member satisfies
/// is what it is. Only when it breaks them all is that a violation.
fn walk_child(
    archetype: &Archetype,
    alternatives: &[CObject],
    child: Node<'_>,
    attr_path: &str,
    ctx: &mut Ctx<'_>,
) -> Assignment {
    const INHERITED: &str = "no alternative here accepts this node, and the parent archetype, \
                             which is not merged in, may have one that does (K15.11)";

    let archetype_id = archetype.archetype_id();
    let found = settle(
        candidates(alternatives, child),
        alternatives,
        child,
        attr_path,
        ctx,
    );
    let Candidates {
        matched, perhaps, ..
    } = found;
    let mut assignment = Assignment {
        satisfied: Vec::new(),
        possible: perhaps,
    };
    let coded = child.archetype_node_id().is_some();
    if matched.is_empty() {
        if !assignment.possible.is_empty() {
            ctx.unchecked.push(Unchecked {
                archetype_path: attr_path.to_owned(),
                reason: "this node is the root of an archetype other than the one named here, \
                         and whether it specialises that one is not known",
                detail: found.unknown.map(|error| error.to_string()),
            });
        } else if ctx.may_be_inherited(child) {
            ctx.unchecked(attr_path, INHERITED);
        } else if coded {
            ctx.violation(archetype_id, attr_path, "Unrecognised_node_id");
        } else {
            ctx.violation(archetype_id, attr_path, "Rm_type_name_matches");
        }
        return assignment;
    }

    // A value carries no code, so in a specialised archetype it may be meant for
    // an alternative only the parent states. A primitive constraint replaces
    // the parent's, so that one decides.
    let inheritable = !coded
        && ctx.unmerged_depth > 0
        && !matches!(alternatives[matched[0]], CObject::Primitive(_));
    if matched.len() == 1 && !inheritable {
        let only = &alternatives[matched[0]];
        walk_object(archetype, only, child, attr_path, ctx);
        assignment.satisfied = matched;
        return assignment;
    }

    let trial = try_each(archetype, alternatives, &matched, child, attr_path, ctx);
    if !trial.satisfied.is_empty() {
        assignment.satisfied = trial.satisfied;
        // It may be one of these as well, so none of them is certainly missing.
        assignment.possible.extend(trial.undecided);
    } else if !trial.undecided.is_empty() {
        ctx.unchecked(
            attr_path,
            "none of the alternatives this node could be was checked in full",
        );
        assignment.possible.extend(trial.undecided);
    } else {
        if inheritable {
            ctx.unchecked(attr_path, INHERITED);
        } else {
            ctx.violation(archetype_id, attr_path, "Alternatives");
        }
        assignment.possible.extend(matched);
    }
    assignment
}

/// What came of checking one node against several alternatives.
#[derive(Default)]
struct Trial {
    satisfied: Vec<usize>,
    /// Those with nothing against them and something left unchecked.
    undecided: Vec<usize>,
}

/// Checks `child` against each of the alternatives `matched` lists, and leaves
/// nothing of it in the report.
fn try_each(
    archetype: &Archetype,
    alternatives: &[CObject],
    matched: &[usize],
    child: Node<'_>,
    attr_path: &str,
    ctx: &mut Ctx<'_>,
) -> Trial {
    let mut trial = Trial::default();
    ctx.trials.enter();
    for &at in matched {
        let before = (
            ctx.violations.len(),
            ctx.unchecked.len(),
            ctx.unverified_provenance.len(),
        );
        let tried = &alternatives[at];
        walk_object(archetype, tried, child, attr_path, ctx);
        let violated = ctx.violations.len() > before.0;
        let unchecked = ctx.unchecked.len() > before.1;
        ctx.violations.truncate(before.0);
        ctx.unchecked.truncate(before.1);
        match (violated, unchecked) {
            // What it took on trust is still reported.
            (false, false) => trial.satisfied.push(at),
            (false, true) => trial.undecided.push(at),
            (true, _) => ctx.unverified_provenance.truncate(before.2),
        }
    }
    ctx.trials.leave();
    trial
}

/// One matched `C_OBJECT`: RM class, then its own kind of constraint.
fn walk_object(
    archetype: &Archetype,
    constraint: &CObject,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    let archetype_id = archetype.archetype_id();
    let path = match constraint.node_id() {
        Some(id) => format!("{path}[{id}]"),
        None => path.to_owned(),
    };
    if !ctx.trials.admit() {
        ctx.unchecked(
            &path,
            "too many combinations of alternatives to try (K15.34)",
        );
        return;
    }

    match constraint {
        // A `C_PRIMITIVE_OBJECT`'s `rm_type_name` names an openEHR primitive
        // (`Integer`, `String`, …), which is not recoverable once the walk
        // has reached a [`crate::path::Scalar`] — that type exists to answer
        // AQL and path queries generically and collapses every primitive
        // kind to one opaque `"primitive"` [`Node::type_name`]. Comparing
        // against it here would reject every value regardless of the
        // constraint. `walk_primitive` checks the actual `Scalar` variant
        // against the constraint kind instead, which is the check that can
        // fail honestly. So this arm comes before the class check below.
        CObject::Primitive(p) => {
            walk_primitive(
                archetype_id,
                archetype.terminology(),
                p.constraint(),
                node,
                &path,
                ctx,
            );
        }
        // Reported by `class_matches`; a node of another class has nothing
        // further to check.
        _ if !class_matches(archetype_id, constraint.rm_type_name(), node, &path, ctx) => {}
        CObject::Complex(c) => walk_complex(archetype, c, node, &path, ctx),
        CObject::Slot(slot) => walk_slot(slot, node, archetype_id, &path, ctx),
        CObject::ArchetypeRoot(filled) => walk_archetype_root(filled, node, &path, ctx),
        CObject::Proxy(proxy) => {
            let Some((_, target)) = resolve(archetype, proxy) else {
                ctx.unchecked_detail(
                    &path,
                    "C_COMPLEX_OBJECT_PROXY: cannot resolve the target in the flat archetype",
                    proxy.target_path(),
                );
                return;
            };
            // VUNT allows the reference to name a superclass. The target
            // still constrains the member, at the reference's own path.
            if class_matches(archetype_id, target.rm_type_name(), node, &path, ctx) {
                walk_complex(archetype, target, node, &path, ctx);
            }
        }
    }
}

/// Whether `node` is of the named RM class, reporting it if not.
fn class_matches(
    archetype_id: &ArchetypeHrid,
    class: &str,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) -> bool {
    match is_of_type(class, node) {
        Some(true) => {}
        Some(false) => ctx.violation(archetype_id, path, "Rm_type_name_matches"),
        // A-150: the class is right, and what its parameters are about is not known.
        None => ctx.unchecked_detail(
            path,
            "what this type's parameters say of the data is not known",
            class,
        ),
    }
    allows_class(class, node)
}

/// An `ARCHETYPE_SLOT`: whether the archetype the record puts here may fill it
/// (`K15.46`), and, where there is a repository, whether the content is what that
/// archetype asks for.
///
/// Without one the content is not checked: it is the other archetype's to
/// constrain, and this verdict is about the one in hand.
fn walk_slot(
    slot: &ArchetypeSlot,
    node: Node<'_>,
    archetype_id: &ArchetypeHrid,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    let Some(filler) = filler_of(node) else {
        // No archetype root at this position: the slot was left open.
        // `is_closed`, `includes`, and `excludes` all restrict what may fill
        // a slot; none of them restricts leaving it unfilled — that is
        // occurrences' own job, checked separately by the attribute this
        // slot sits under. Nothing here to violate or leave unchecked.
        return;
    };

    if slot.is_closed() {
        // "closed to further filling either in further specialisations or
        // at runtime" (AOM2's own words for `is_closed`) — no filler was
        // ever permitted here, so one being present at all is the
        // violation, whatever it is and whatever `includes`/`excludes`
        // might otherwise have allowed.
        ctx.violation(archetype_id, path, "ARCHETYPE_SLOT.is_closed");
        return;
    }

    match slot::refusal(slot, &filler) {
        Ok(None) => {}
        Ok(Some(rule)) => {
            ctx.violation(archetype_id, path, rule);
            return;
        }
        Err(why) => ctx.unchecked_detail(
            path,
            "whether this slot's include and exclude let the archetype fill it is not known",
            format!("{filler}: {why}"),
        ),
    }
    if let Some(repository) = ctx.repository {
        walk_filler(&filler, repository, node, path, ctx);
    }
}

/// A `C_ARCHETYPE_ROOT`: a slot a template already filled, naming the filler
/// by archetype id. Resolved through the repository if one was supplied
/// (`K15.24`); otherwise unchecked, the same as a bare `ARCHETYPE_SLOT`.
fn walk_archetype_root(
    filled: &crate::am::CArchetypeRoot,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    if let Some(terminology) = ctx
        .component_terminologies
        .and_then(|map| map.get(filled.archetype_ref()))
        && let Ok(filler_id) = filled.archetype_ref().parse::<ArchetypeHrid>()
    {
        let component = Archetype::from_component_root(filler_id, filled, terminology.clone());
        walk_complex(&component, component.definition(), node, path, ctx);
        return;
    }

    let Some(repository) = ctx.repository else {
        ctx.unchecked(
            path,
            "C_ARCHETYPE_ROOT: no repository was supplied (validate_with_repository); \
             the filler archetype is not resolved",
        );
        return;
    };

    // The root of another archetype is here because that one specialises the one
    // named (`settle`), and its own text asks for all this one does and more.
    let own = node.archetype_node_id().filter(|id| {
        id.parse::<ArchetypeHrid>()
            .is_ok_and(|id| !names(filled.archetype_ref(), &id))
    });
    let reference = own.unwrap_or(filled.archetype_ref());
    walk_filler(reference, repository, node, path, ctx);
}

/// Checks `node`, the root of the archetype `reference` names, against that one.
///
/// `K15.27`: one that cannot be had, or is not the one asked for, is a refusal,
/// never a pass.
fn walk_filler(
    reference: &str,
    repository: &dyn ArchetypeRepository,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    let resolved = match retrieve(reference, repository, ctx.options) {
        Ok(resolved) => resolved,
        Err(error) => {
            let reason = match &error {
                LineageError::Reference { .. } => {
                    "the archetype reference is not a well-formed archetype id"
                }
                LineageError::NotTheOneRequested { .. } => {
                    "the repository returned a different archetype than the one requested"
                }
                LineageError::UnestablishedProvenance { .. } => {
                    "the filler archetype's provenance is not established, and the caller did \
                     not opt in (RepositoryOptions::allow_unestablished_provenance)"
                }
                _ => "the filler archetype could not be retrieved",
            };
            ctx.unchecked_detail(path, reason, error.to_string());
            return;
        }
    };
    if resolved.provenance().is_none() {
        ctx.on_trust(path);
    }

    if !rm_class_conforms_to(node.type_name(), resolved.archetype().rm_type_name()) {
        ctx.violation(
            resolved.archetype().archetype_id(),
            path,
            "Rm_type_name_matches",
        );
        return;
    }
    walk_definition(resolved.archetype(), node, path, ctx);
}

/// `C_DATE`/`C_TIME`/`C_DATE_TIME`/`C_DURATION` against the scalar's text
/// form — shared across the four because AOM2 gives all of them the same
/// shape (`range: List<Interval<...>>` plus a `pattern`), and only the underlying temporal type differs.
///
/// The scalar arrives as text (`Scalar::Str`) because that is what
/// [`crate::path`]'s walk already exposes for `DV_DATE`/`DV_TIME`/
/// `DV_DATE_TIME`/`DV_DURATION`'s `value` attribute — their ISO 8601 lexical
/// form, the same one [`crate::base::Date`] and its siblings round-trip
/// exactly (`D3.18d`'s reasoning, one type family over). No change to
/// `crate::path` was needed for this.
fn check_temporal<T>(
    value: &str,
    range: &[Interval<T>],
    pattern: Option<&String>,
    class: &'static str,
    archetype_id: &ArchetypeHrid,
    path: &str,
    ctx: &mut Ctx<'_>,
) where
    T: core::str::FromStr + crate::base::SemanticOrd + Patterned,
{
    match value.parse::<T>() {
        Ok(parsed) => {
            let in_range = range.is_empty() || range.iter().any(|r| r.contains(&parsed));
            let followed = pattern.map_or(Some(true), |pattern| parsed.follows(pattern));
            if !in_range || followed == Some(false) {
                ctx.violation(archetype_id, path, class);
            }
            if followed.is_none() {
                ctx.unchecked_detail(
                    path,
                    "the constraint pattern is not one ADL 2 allows",
                    class,
                );
            }
        }
        // The value did not even parse as the type its own constraint kind
        // governs — a `C_DATE` node whose data is not a valid ISO 8601 date.
        // This crate's own RM validation (`crate::validation`) is what
        // normally catches this before archetype validation ever runs; this
        // still reports rather than panics if it is reached anyway (`K15.20`
        // never a silent pass, and never a silent crash either).
        Err(_) => ctx.violation(archetype_id, path, class),
    }
}

/// `C_TERMINOLOGY_CODE` with a required constraint, against the scalar's code.
fn check_terminology_code(
    value: &str,
    constraint: Option<&str>,
    archetype_id: &ArchetypeHrid,
    terminology: &ArchetypeTerminology,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    match constraint {
        // AOM2's own "no constraint" spelling, plus `None` for
        // the same reason — see this variant's own field
        // documentation.
        None | Some("") => {
            ctx.unchecked(path, "C_TERMINOLOGY_CODE names no constraint");
        }
        // `is_value_set_code`: `a_code.starts_with (Value_set_code_leader)`,
        // `Value_set_code_leader = "ac"`
        // (`org.openehr.am.aom2.adl_code_definitions.adoc`) — an
        // `ac`-code names a value set to check membership
        // against, not a value to compare equal to.
        Some(ac_code) if ac_code.starts_with("ac") => {
            match terminology.value_set(ac_code) {
                Some(set) if set.contains(value) => {}
                Some(_) => ctx.violation(archetype_id, path, "C_TERMINOLOGY_CODE"),
                // The code is defined and its members are elsewhere: in an
                // external terminology it is bound to, or in a parent
                // archetype. Not a pass, and not a violation (`K15.20`).
                None => ctx.unchecked_detail(
                    path,
                    "the value set's members are not in this archetype",
                    ac_code,
                ),
            }
        }
        // An `at`-code names one specific value; conformance is
        // exact equality with the code itself, not a lookup.
        Some(at_code) => {
            if value != at_code {
                ctx.violation(archetype_id, path, "C_TERMINOLOGY_CODE");
            }
        }
    }
}

/// Reads a typed leaf that a path reaches as a node of its own as the scalar a
/// primitive constraint compares.
fn typed_leaf_as_scalar(node: Node<'_>) -> Node<'_> {
    // A `CODE_PHRASE` is the leaf a `C_TERMINOLOGY_CODE` constrains in AOM2.
    // Paths reach it as a node since `lib:A-136` (they yielded its code
    // string before), so it is read here as that code string, which is all
    // this check has ever compared; its terminology is not checked.
    match node {
        Node::CodePhrase(code) => Node::Scalar(crate::path::Scalar::Str(code.code_string())),
        // A typed date-time likewise reads as its text (`lib:A-137`).
        Node::DateTime(time) => Node::Scalar(crate::path::Scalar::Str(time.as_str())),
        // And a typed duration, an interval event's `width` (`lib:A-140`).
        Node::Duration(width) => Node::Scalar(crate::path::Scalar::Str(width.as_str())),
        other => other,
    }
}

/// A leaf primitive constraint against the scalar the path walk reached.
fn walk_primitive(
    archetype_id: &ArchetypeHrid,
    terminology: &ArchetypeTerminology,
    constraint: &CPrimitive,
    node: Node<'_>,
    path: &str,
    ctx: &mut Ctx<'_>,
) {
    let node = typed_leaf_as_scalar(node);
    let Node::Scalar(scalar) = node else {
        // A `C_PRIMITIVE_OBJECT` governs a scalar attribute; the RM shape
        // does not match what the archetype expects if the walk reached
        // anything else here. Reported rather than assumed unreachable,
        // because a hand-built archetype (`K15.4`) is not obliged to be
        // well formed, and this module does not trust its input any more
        // than `crate::validation` trusts a deserialized RM instance.
        ctx.violation(archetype_id, path, "Primitive_kind_mismatch");
        return;
    };

    match (constraint, scalar) {
        (
            CPrimitive::Boolean {
                allow_true,
                allow_false,
            },
            Scalar::Boolean(value),
        ) => {
            let permitted = if value { *allow_true } else { *allow_false };
            if !permitted {
                ctx.violation(archetype_id, path, "C_BOOLEAN");
            }
        }
        (CPrimitive::String { list }, Scalar::Str(value)) => {
            // A literal or an expression may allow it (`K15.45`). Both are in
            // one list, as AOM2 has it (`A-63`).
            match pattern::allows(list, value) {
                Ok(true) => {}
                Ok(false) => ctx.violation(archetype_id, path, "C_STRING"),
                Err(why) => ctx.unchecked_detail(path, "a C_STRING pattern was not read", why),
            }
        }
        (CPrimitive::Integer { list, range }, Scalar::Integer(value)) => {
            let in_list = list.is_empty() || list.contains(&value);
            let in_range = range.as_ref().is_none_or(|r| r.contains(&value));
            if !in_list || !in_range {
                ctx.violation(archetype_id, path, "C_INTEGER");
            }
        }
        (CPrimitive::Real { list, range }, Scalar::Number(value)) => {
            // `Scalar::Number` carries only the `f64` this crate's own path
            // walk exposes, never the written text `Real` otherwise
            // preserves (`D3.18d`), so membership here is by *numeric* value
            // — `Real::semantic_cmp`, not `Real`'s lexical `PartialEq` — and
            // a `C_REAL` list built from `1.50` is satisfied by a magnitude
            // that denotes `1.5`. That is a real imprecision, stated rather
            // than silently applied: the path this value arrived through
            // does not carry enough to do better.
            let Ok(candidate) = Real::from_f64(value) else {
                ctx.violation(archetype_id, path, "C_REAL");
                return;
            };
            let in_list = list.is_empty()
                || list
                    .iter()
                    .any(|item| item.semantic_cmp(&candidate) == Some(Ordering::Equal));
            let in_range = range.as_ref().is_none_or(|r| r.contains(&candidate));
            if !in_list || !in_range {
                ctx.violation(archetype_id, path, "C_REAL");
            }
        }
        (
            CPrimitive::TerminologyCode {
                constraint,
                constraint_status,
            },
            Scalar::Str(value),
        ) => {
            // AOM2's own words for any status but `Required`: "validity of
            // the data instance is achieved by supplying *any* terminology
            // code" (`docs/ADL2/master04.5-cadl_primitive_types.adoc`) — a
            // `Scalar::Str` reaching this arm at all already is one, so a
            // soft constraint is satisfied, not merely unchecked. Checking
            // the code against `constraint` below for `extensible`,
            // `preferred`, or `example` would report a violation AOM2
            // explicitly says is not one — the bug this arm existed to avoid
            // before `constraint_status` had anywhere to be attached at all.
            if constraint_status.is_none_or(ConstraintStatus::is_required) {
                let code = constraint.as_deref();
                check_terminology_code(value, code, archetype_id, terminology, path, ctx);
            }
        }
        (CPrimitive::Date { range, pattern }, Scalar::Str(value)) => {
            let pattern = pattern.as_ref();
            check_temporal(value, range, pattern, "C_DATE", archetype_id, path, ctx);
        }
        (CPrimitive::Time { range, pattern }, Scalar::Str(value)) => {
            let pattern = pattern.as_ref();
            check_temporal(value, range, pattern, "C_TIME", archetype_id, path, ctx);
        }
        (CPrimitive::DateTime { range, pattern }, Scalar::Str(value)) => {
            let pattern = pattern.as_ref();
            check_temporal(
                value,
                range,
                pattern,
                "C_DATE_TIME",
                archetype_id,
                path,
                ctx,
            );
        }
        (CPrimitive::Duration { range, pattern }, Scalar::Str(value)) => {
            let pattern = pattern.as_ref();
            check_temporal(value, range, pattern, "C_DURATION", archetype_id, path, ctx);
        }
        (CPrimitive::Unsupported { .. }, _) => {
            ctx.unchecked(
                path,
                "C_UNSUPPORTED: this crate does not model the constraint kind (K15.3 keeps it \
                 rather than dropping it, K15.20 keeps it unchecked rather than passing it)",
            );
        }
        _ => {
            // The scalar kind the path walk reached does not match what this
            // primitive constraint governs — a `C_INTEGER` reached through a
            // string-valued attribute, for instance.
            ctx.violation(archetype_id, path, "Primitive_kind_mismatch");
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::am::{
        ArchetypeRepository, ArchetypeSlot, ArchetypeTerminology, CArchetypeRoot, CAttribute,
        CAttributeTuple, CComplexObject, CComplexObjectProxy, CObject, CPrimitiveObject,
        Cardinality, ConstraintStatus, MultiplicityInterval, Provenance, RepositoryError, Resolved,
        TermDefinition,
    };
    use crate::base::{ArchetypeId, Interval};
    use crate::path::Pathable as _;
    use crate::rm::common::{Archetyped, LocatableAttrs};
    use crate::rm::data_structures::{Element, ItemList};
    use crate::rm::data_types::{
        CodePhrase, DataValue, DvBoolean, DvCodedText, DvCount, DvDate, DvDateTime, DvDuration,
        DvTime,
    };
    use crate::rm::ehr::{AdminEntry, Entry, EntryAttrs, Evaluation};
    use std::collections::{BTreeMap, BTreeSet};

    fn attrs(name: &str, node: &str) -> LocatableAttrs {
        LocatableAttrs::named(name, node).unwrap()
    }

    fn entry_attrs() -> EntryAttrs {
        EntryAttrs::about_subject(
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
        )
    }

    fn terms(codes: &[(&str, &str)]) -> BTreeMap<String, TermDefinition> {
        codes
            .iter()
            .map(|(code, text)| {
                (
                    (*code).to_owned(),
                    TermDefinition::new(*text, None).unwrap(),
                )
            })
            .collect()
    }

    fn placeholder_value() -> DataValue {
        DataValue::Boolean(DvBoolean::new(true))
    }

    /// `EVALUATION[id1]/data[id2 ITEM_LIST]/items`, with `element_alt` as the
    /// sole alternative under `items`.
    fn evaluation_archetype(element_alt: CObject) -> Archetype {
        let items_attr = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::at_least(0).unwrap()),
            vec![element_alt],
        )
        .unwrap();
        let data_object = CComplexObject::new(
            "ITEM_LIST",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items_attr],
        )
        .unwrap();
        let data_attr = CAttribute::single(
            "data",
            MultiplicityInterval::MANDATORY,
            vec![CObject::Complex(data_object)],
        )
        .unwrap();
        let definition = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![data_attr],
        )
        .unwrap();
        Archetype::new(
            "openEHR-EHR-EVALUATION.test.v1".parse().unwrap(),
            definition,
            ArchetypeTerminology::new(
                "en",
                terms(&[
                    ("id1", "Test"),
                    ("id2", "Data"),
                    ("at0004", "Systolic"),
                    ("at0010", "Exact"),
                ]),
            )
            .unwrap(),
        )
        .unwrap()
    }

    /// A count no `MULTIPLICITY_INTERVAL` can hold is permitted by none, an
    /// unbounded one included.
    #[test]
    fn a_count_beyond_the_interval_type_is_not_permitted() {
        let any = MultiplicityInterval::new(0, None).unwrap();
        assert!(permits(&any, 0));
        assert!(permits(&any, u32::MAX as usize));
        #[cfg(target_pointer_width = "64")]
        assert!(!permits(&any, u32::MAX as usize + 1));
        assert!(!permits(&MultiplicityInterval::MANDATORY, 2));
    }

    /// `lib:A-137`: a typed date-time reached as a node (an event's `time`, a
    /// context's `start_time`) is checked as its text, as it was when paths
    /// yielded the text itself.
    #[test]
    fn a_date_time_node_is_checked_as_its_text() {
        let id: ArchetypeHrid = "openEHR-EHR-OBSERVATION.test.v1".parse().unwrap();
        let terminology = ArchetypeTerminology::new("en", terms(&[("id1", "Test")])).unwrap();
        let constraint = CPrimitive::DateTime {
            range: vec![
                Interval::closed(
                    "2024-01-01T00:00:00Z".parse().unwrap(),
                    "2024-01-02T00:00:00Z".parse().unwrap(),
                )
                .unwrap(),
            ],
            pattern: None,
        };
        for (time, conformant) in [
            ("2024-01-01T12:00:00Z", true),
            ("2024-01-03T00:00:00Z", false),
        ] {
            let time = DvDateTime::new(time).unwrap();
            let mut ctx = Ctx {
                repository: None,
                component_terminologies: None,
                options: RepositoryOptions::default(),
                violations: Vec::new(),
                unchecked: Vec::new(),
                unverified_provenance: Vec::new(),
                unmerged_depth: 0,
                trials: Trials::default(),
            };
            walk_primitive(
                &id,
                &terminology,
                &constraint,
                Node::DateTime(&time),
                "/time",
                &mut ctx,
            );
            assert_eq!(ctx.violations.is_empty(), conformant, "{time:?}");
        }
        // An interval event's `width`, likewise (`lib:A-140`).
        let constraint = CPrimitive::Duration {
            range: vec![
                Interval::closed("PT0S".parse().unwrap(), "PT1H".parse().unwrap()).unwrap(),
            ],
            pattern: None,
        };
        for (width, conformant) in [("PT30M", true), ("PT2H", false)] {
            let width = DvDuration::new(width).unwrap();
            let mut ctx = Ctx {
                repository: None,
                component_terminologies: None,
                options: RepositoryOptions::default(),
                violations: Vec::new(),
                unchecked: Vec::new(),
                unverified_provenance: Vec::new(),
                unmerged_depth: 0,
                trials: Trials::default(),
            };
            walk_primitive(
                &id,
                &terminology,
                &constraint,
                Node::Duration(&width),
                "/width",
                &mut ctx,
            );
            assert_eq!(ctx.violations.is_empty(), conformant, "{width:?}");
        }
    }

    /// An `ELEMENT[node_id]` alternative with no further constraint on its
    /// value.
    fn element_alt(node_id: &str, occurrences: MultiplicityInterval) -> CObject {
        CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some(node_id.to_owned()),
                Some(occurrences),
                Vec::new(),
            )
            .unwrap(),
        )
    }

    /// An `ELEMENT[node_id]` alternative whose value is constrained one level
    /// down — `value/magnitude` for a `DV_COUNT`, `value/defining_code` for a
    /// `DV_CODED_TEXT`, and so on.
    ///
    /// `value_rm_type` comes last, after `primitive` rather than beside
    /// `inner_attribute`, deliberately: `openehr-assets` counts any adjacent
    /// pair of string literals shaped like a class and an invariant as a
    /// citation, and `("DV_COUNT", "magnitude")` sitting next to each other
    /// as two literal arguments would enter the invariant-coverage report as
    /// one (see `am::constraint::tests`'s own note on this).
    fn element_with_value_constraint(
        node_id: &str,
        inner_attribute: &str,
        primitive: CPrimitive,
        value_rm_type: &str,
    ) -> CObject {
        let inner_attr = CAttribute::single(
            inner_attribute,
            MultiplicityInterval::MANDATORY,
            vec![CObject::Primitive(CPrimitiveObject::new(
                "primitive",
                Some(MultiplicityInterval::MANDATORY),
                primitive,
            ))],
        )
        .unwrap();
        let value_object = CComplexObject::new(
            value_rm_type,
            None,
            Some(MultiplicityInterval::MANDATORY),
            vec![inner_attr],
        )
        .unwrap();
        let value_attr = CAttribute::single(
            "value",
            MultiplicityInterval::MANDATORY,
            vec![CObject::Complex(value_object)],
        )
        .unwrap();
        CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some(node_id.to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![value_attr],
            )
            .unwrap(),
        )
    }

    fn build_evaluation(elements: Vec<Element>) -> Entry {
        let data = ItemList::new(attrs("Data", "id2"), elements);
        Entry::from(Evaluation::new(
            attrs("Test", "openEHR-EHR-EVALUATION.test.v1"),
            entry_attrs(),
            data.into(),
        ))
    }

    #[test]
    fn a_matching_instance_is_conformant() {
        let archetype =
            evaluation_archetype(element_alt("at0004", MultiplicityInterval::MANDATORY));
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.is_conformant(), "{report:?}");
    }

    /// A violation renders as `path: archetype does not satisfy constraint`,
    /// naming the root as `/` when the path is empty, and a value is never part
    /// of the text.
    #[test]
    fn a_violation_renders_its_path_archetype_and_constraint() {
        let archetype =
            evaluation_archetype(element_alt("at0004", MultiplicityInterval::MANDATORY));
        let report = validate_against_archetype(&archetype, build_evaluation(Vec::new()).as_node());
        let rendered = report.violations()[0].to_string();
        assert!(rendered.starts_with("/data[id2]/items: "), "{rendered}");
        assert!(
            rendered.ends_with("does not satisfy Existence"),
            "{rendered}"
        );

        // A root-level violation has an empty path and renders it as `/`.
        let wrong_root = validate_against_archetype(
            &archetype,
            Entry::from(AdminEntry::new(
                attrs("Test", "openEHR-EHR-ADMIN_ENTRY.test.v1"),
                entry_attrs(),
                ItemList::new(attrs("Data", "id2"), Vec::new()).into(),
            ))
            .as_node(),
        );
        let root = wrong_root.violations()[0].to_string();
        assert!(root.starts_with("/: "), "{root}");
        assert!(root.contains("Rm_type_name_matches"), "{root}");
    }

    #[test]
    fn a_missing_mandatory_element_is_a_violation() {
        let archetype =
            evaluation_archetype(element_alt("at0004", MultiplicityInterval::MANDATORY));
        let entry = build_evaluation(Vec::new());
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(!report.is_conformant());
        assert_eq!(report.violations()[0].constraint(), "Existence");
        assert_eq!(report.violations()[0].archetype_path(), "/data[id2]/items");
    }

    #[test]
    fn an_unrecognised_node_id_is_a_violation() {
        let archetype =
            evaluation_archetype(element_alt("at0004", MultiplicityInterval::MANDATORY));
        let entry = build_evaluation(vec![Element::new(
            attrs("Something else", "at0009"),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert_eq!(report.violations()[0].constraint(), "Unrecognised_node_id");
    }

    #[test]
    fn an_alternative_below_its_own_mandatory_occurrences_is_a_violation() {
        // Two ELEMENTs required at `at0004`; the instance supplies one.
        let archetype = evaluation_archetype(element_alt(
            "at0004",
            MultiplicityInterval::new(2, Some(2)).unwrap(),
        ));
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert_eq!(report.violations()[0].constraint(), "Occurrences");
        assert_eq!(
            report.violations()[0].archetype_path(),
            "/data[id2]/items[at0004]"
        );
    }

    /// One filled `ELEMENT` position, its `archetype_details` naming a
    /// filler — the shape [`Node::archetype_details`] exists to expose
    /// (`lib:A-59`'s own residual, `walk_slot`'s own module documentation).
    fn filled(name: &str, node_id: &str) -> Element {
        Element::new(
            attrs(name, node_id).with_archetype_details(
                Archetyped::new("openEHR-EHR-CLUSTER.device.v1", "1.1.0").unwrap(),
            ),
            placeholder_value(),
        )
    }

    /// `node_id` goes through a binding rather than sitting beside the class
    /// name as a literal in each test below: `openehr-assets` counts any
    /// adjacent pair of string literals shaped like a class and an
    /// invariant as a citation, deliberately, and `("ELEMENT", "at0004")`
    /// would enter the invariant-coverage report as one.
    const SLOT_NODE_ID: &str = "at0004";

    /// An open slot (the default: not closed, no `includes`/`excludes`)
    /// left unfilled — no `archetype_details` on the instance node at all.
    /// Nothing in `ARCHETYPE_SLOT` restricts leaving a slot empty; that is
    /// occurrences' own job, checked elsewhere. Not a violation, and nothing
    /// left unchecked either: there is nothing here to be unsure about.
    #[test]
    fn an_open_slot_left_unfilled_is_fully_conformant() {
        let slot = CObject::Slot(
            ArchetypeSlot::new(
                "ELEMENT",
                SLOT_NODE_ID,
                Some(MultiplicityInterval::OPTIONAL),
            )
            .unwrap(),
        );
        let archetype = evaluation_archetype(slot);
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", SLOT_NODE_ID),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.is_conformant());
        assert!(report.unchecked().is_empty());
    }

    /// A closed slot (`is_closed()`) that was filled anyway — "closed to
    /// further filling either in further specialisations or at runtime"
    /// (AOM2's own words) means no filler was ever permitted here, so one
    /// being present at all is the violation, not a question of whether it
    /// happens to satisfy `includes`/`excludes`.
    #[test]
    fn a_closed_slot_that_was_filled_anyway_is_a_violation() {
        let slot = CObject::Slot(
            ArchetypeSlot::new(
                "ELEMENT",
                SLOT_NODE_ID,
                Some(MultiplicityInterval::OPTIONAL),
            )
            .unwrap()
            .closed(),
        );
        let archetype = evaluation_archetype(slot);
        let entry = build_evaluation(vec![filled("Systolic", SLOT_NODE_ID)]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.unchecked().is_empty());
        assert_eq!(report.violations().len(), 1);
        assert_eq!(
            report.violations()[0].constraint(),
            "ARCHETYPE_SLOT.is_closed"
        );
        assert_eq!(
            report.violations()[0].archetype_path(),
            "/data[id2]/items[at0004]"
        );
    }

    /// An open slot with neither `includes` nor `excludes` stated
    /// (`any_allowed()`) that was filled — any archetype may fill it, so the
    /// filler needs no further check to conform, whatever it actually is.
    #[test]
    fn an_unrestricted_open_slots_filler_is_fully_conformant() {
        let slot = CObject::Slot(
            ArchetypeSlot::new(
                "ELEMENT",
                SLOT_NODE_ID,
                Some(MultiplicityInterval::OPTIONAL),
            )
            .unwrap(),
        );
        let archetype = evaluation_archetype(slot);
        let entry = build_evaluation(vec![filled("Systolic", SLOT_NODE_ID)]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.is_conformant());
        assert!(report.unchecked().is_empty());
    }

    /// `A-70`: an attribute in differential form belongs to the object its
    /// `differential_path` names, not to the one it is written under.
    /// Resolving that is flattening (`K15.11`); until then it is reported
    /// unchecked, naming the parent path, and never read under the wrong
    /// object — where `items` under an EVALUATION would find nothing and
    /// report an `Existence` violation that is not there.
    #[test]
    fn a_differential_path_attribute_is_unchecked_not_read_under_the_wrong_object() {
        let items = CAttribute::single(
            "items",
            MultiplicityInterval::MANDATORY,
            vec![element_alt("at0004", MultiplicityInterval::MANDATORY)],
        )
        .unwrap()
        .with_differential_path("/data[id2]")
        .unwrap();
        let definition = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items],
        )
        .unwrap();
        let archetype = Archetype::new(
            "openEHR-EHR-EVALUATION.test.v1".parse().unwrap(),
            definition,
            ArchetypeTerminology::new("en", terms(&[("id1", "Test"), ("at0004", "Systolic")]))
                .unwrap(),
        )
        .unwrap();
        let entry = build_evaluation(vec![]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(!report.is_conformant());
        assert!(report.violations().is_empty(), "{:?}", report.violations());
        assert_eq!(report.unchecked().len(), 1);
        assert_eq!(report.unchecked()[0].archetype_path(), "/items");
        assert_eq!(
            report.unchecked()[0].reason(),
            "C_ATTRIBUTE differential_path is not resolved (flattening, K15.11)"
        );
        assert_eq!(report.unchecked()[0].detail(), Some("/data[id2]"));
    }

    /// `A-71`, `K15.32`: an alternative that states no `occurrences` is
    /// checked against the value AOM2 infers — `0..upper` of the owning
    /// container — not reported unchecked and not given a guessed value.
    /// Under `items cardinality 0..2`: absent is fine (lower `0`), twice is
    /// fine, three times is an `Occurrences` violation.
    #[test]
    fn an_unstated_occurrences_is_checked_against_the_value_aom2_infers() {
        let element = CObject::Complex(
            CComplexObject::new("ELEMENT", Some("at0004".to_owned()), None, Vec::new()).unwrap(),
        );
        // `existence` optional too, so an absent `items` is judged by
        // occurrences alone and not by `Existence` first.
        let items = CAttribute::container(
            "items",
            MultiplicityInterval::OPTIONAL,
            Cardinality::new(MultiplicityInterval::new(0, Some(2)).unwrap()),
            vec![element],
        )
        .unwrap();
        let data = CComplexObject::new(
            "ITEM_LIST",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items],
        )
        .unwrap();
        let definition = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![
                CAttribute::single(
                    "data",
                    MultiplicityInterval::MANDATORY,
                    vec![CObject::Complex(data)],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let archetype = Archetype::new(
            "openEHR-EHR-EVALUATION.test.v1".parse().unwrap(),
            definition,
            ArchetypeTerminology::new(
                "en",
                terms(&[("id1", "Test"), ("id2", "Data"), ("at0004", "Systolic")]),
            )
            .unwrap(),
        )
        .unwrap();
        let systolic = || Element::new(attrs("Systolic", "at0004"), placeholder_value());

        for count in [0, 2] {
            let entry = build_evaluation((0..count).map(|_| systolic()).collect());
            let report = validate_against_archetype(&archetype, entry.as_node());
            assert!(
                report.is_conformant(),
                "{count} elements: {:?}",
                report.violations()
            );
        }
        let entry = build_evaluation(vec![systolic(), systolic(), systolic()]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.unchecked().is_empty());
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Occurrences"),
            "{:?}",
            report.violations()
        );
    }

    /// A reference to a missing node remains unchecked (`K15.20`).
    #[test]
    fn a_missing_proxy_target_is_reported_unchecked_never_as_passing() {
        let proxy = CObject::Proxy(
            CComplexObjectProxy::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                "/data[id2]/items[at0099]",
            )
            .unwrap(),
        );
        let archetype = evaluation_archetype(proxy);
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(!report.is_conformant());
        assert!(report.violations().is_empty());
        assert_eq!(report.unchecked().len(), 1);
        assert_eq!(
            report.unchecked()[0].detail(),
            Some("/data[id2]/items[at0099]")
        );
    }

    /// A missing target with deferred occurrences (`use_target_occurrences()`) is
    /// unchecked twice over for one matched instance node: once from
    /// `walk_object`'s own Proxy handling (above), and once from the
    /// separate loop that checks how many times each alternative matched
    /// against its own occurrences — which cannot check a deferred value
    /// either, and says so rather than silently skipping the check.
    #[test]
    fn a_proxy_with_deferred_occurrences_is_unchecked_on_both_counts() {
        let proxy = CObject::Proxy(
            CComplexObjectProxy::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                None,
                "/data[id2]/items[at0099]",
            )
            .unwrap(),
        );
        let archetype = evaluation_archetype(proxy);
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            placeholder_value(),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.violations().is_empty());
        assert_eq!(report.unchecked().len(), 2);
        assert!(
            report
                .unchecked()
                .iter()
                .any(|u| u.reason().contains("C_COMPLEX_OBJECT_PROXY"))
        );
        assert!(
            report
                .unchecked()
                .iter()
                .any(|u| u.reason().contains("use_target_occurrences"))
        );
    }

    #[test]
    fn a_c_integer_range_rejects_a_value_outside_it() {
        let constraint = element_with_value_constraint(
            "at0004",
            "magnitude",
            CPrimitive::Integer {
                list: Vec::new(),
                range: Some(Interval::closed(60, 100).unwrap()),
            },
            "DV_COUNT",
        );
        let archetype = evaluation_archetype(constraint);

        let in_range = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            DataValue::Count(DvCount::new(72)),
        )]);
        assert!(validate_against_archetype(&archetype, in_range.as_node()).is_conformant());

        let out_of_range = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            DataValue::Count(DvCount::new(200)),
        )]);
        let report = validate_against_archetype(&archetype, out_of_range.as_node());
        assert_eq!(report.violations()[0].constraint(), "C_INTEGER");
        // No node content in the violation (X11.7, K15.21).
        assert!(!format!("{:?}", report.violations()[0]).contains("200"));
    }

    /// A primitive constraint of one kind reached through an attribute that
    /// holds another is a violation, not a pass.
    ///
    /// A `C_INTEGER` on `DV_TEXT.value` is an archetype that cannot be
    /// satisfied by any text; treating "the kinds differ" as "nothing to
    /// check" would let every such value through.
    #[test]
    fn a_primitive_constraint_of_the_wrong_kind_is_a_violation() {
        let constraint = element_with_value_constraint(
            "at0004",
            "value",
            CPrimitive::Integer {
                list: Vec::new(),
                range: Some(Interval::closed(60, 100).unwrap()),
            },
            "DV_TEXT",
        );
        let archetype = evaluation_archetype(constraint);
        let entry = build_evaluation(vec![Element::new(
            attrs("Free text", "at0004"),
            DataValue::Text(crate::rm::data_types::DvText::new("72").unwrap()),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert_eq!(report.violations().len(), 1, "{report:?}");
        assert_eq!(
            report.violations()[0].constraint(),
            "Primitive_kind_mismatch"
        );
    }

    /// A constraint kind the crate only carries (`C_UNSUPPORTED`) is reported
    /// unchecked, never conformant: it was read and kept, not evaluated.
    #[test]
    fn an_unsupported_primitive_constraint_is_unchecked_not_passing() {
        let constraint = element_with_value_constraint(
            "at0004",
            "value",
            CPrimitive::Unsupported {
                rm_type_name: "C_SOMETHING".to_owned(),
                source: "<unparsed>".to_owned(),
            },
            "DV_TEXT",
        );
        let archetype = evaluation_archetype(constraint);
        let entry = build_evaluation(vec![Element::new(
            attrs("Free text", "at0004"),
            DataValue::Text(crate::rm::data_types::DvText::new("anything").unwrap()),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.violations().is_empty(), "{report:?}");
        assert_eq!(report.unchecked().len(), 1, "{report:?}");
        assert!(report.unchecked()[0].reason().starts_with("C_UNSUPPORTED"));
    }

    /// `K15.45`: a value is held to the literals and the expressions together.
    /// One the crate cannot read leaves it unchecked, unless another item
    /// already allows the value.
    #[test]
    fn a_c_string_is_checked_against_its_expressions_too() {
        let check = |list: &[&str], value: &str| {
            let list = list.iter().map(|&item| item.to_owned()).collect();
            let constraint = element_with_value_constraint(
                "at0004",
                "value",
                CPrimitive::String { list },
                "DV_TEXT",
            );
            let entry = build_evaluation(vec![Element::new(
                attrs("Free text", "at0004"),
                DataValue::Text(crate::rm::data_types::DvText::new(value).unwrap()),
            )]);
            let report =
                validate_against_archetype(&evaluation_archetype(constraint), entry.as_node());
            (report.violations().len(), report.unchecked().len())
        };
        assert_eq!(check(&[r"/\d+/"], "120"), (0, 0));
        assert_eq!(check(&[r"/\d+/"], "anything"), (1, 0));
        assert_eq!(check(&["Systolic", r"/\d+/"], "Systolic"), (0, 0));
        assert_eq!(check(&["Systolic", r"/\d+/"], "120"), (0, 0));
        assert_eq!(check(&["Systolic", r"/\d+/"], "Diastolic"), (1, 0));
        assert_eq!(check(&["Systolic", r"/\w+/"], "Diastolic"), (0, 1));
        assert_eq!(check(&["Systolic", r"/\w+/"], "Systolic"), (0, 0));
    }

    /// A literal-only `list` with no regex element behaves exactly as
    /// before `A-63`: an unmatched value is a definite violation, not
    /// unchecked.
    #[test]
    fn a_literal_only_c_string_list_rejects_a_value_outside_it() {
        let constraint = element_with_value_constraint(
            "at0004",
            "value",
            CPrimitive::String {
                list: vec!["Systolic".to_owned()],
            },
            "DV_TEXT",
        );
        let archetype = evaluation_archetype(constraint);
        let entry = build_evaluation(vec![Element::new(
            attrs("Free text", "at0004"),
            DataValue::Text(crate::rm::data_types::DvText::new("Diastolic").unwrap()),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.unchecked().is_empty());
        assert_eq!(report.violations().len(), 1);
        assert_eq!(report.violations()[0].constraint(), "C_STRING");
    }

    /// An `ELEMENT[at0004]/value` wrapping a `DV_QUANTITY[id14]` whose
    /// `{units, magnitude}` tuple has `tuple_rows` rows — the shared
    /// scaffolding every `C_ATTRIBUTE_TUPLE` test below builds on, so each
    /// test states only what actually varies: the rows and the instance.
    fn quantity_tuple_archetype(tuple_rows: Vec<CPrimitiveTuple>) -> Archetype {
        let tuple = CAttributeTuple::new(
            vec![
                CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
                CAttribute::single("magnitude", MultiplicityInterval::MANDATORY, Vec::new())
                    .unwrap(),
            ],
            tuple_rows,
        )
        .unwrap();
        let value_object = CComplexObject::new(
            "DV_QUANTITY",
            None,
            Some(MultiplicityInterval::MANDATORY),
            Vec::new(),
        )
        .unwrap()
        .with_attribute_tuples(vec![tuple]);
        let value_attr = CAttribute::single(
            "value",
            MultiplicityInterval::MANDATORY,
            vec![CObject::Complex(value_object)],
        )
        .unwrap();
        let element = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![value_attr],
            )
            .unwrap(),
        );
        evaluation_archetype(element)
    }

    /// One `{units, magnitude}` row: an exact unit string paired with a
    /// closed magnitude range — the same shape
    /// `am::constraint::tests::a_units_magnitude_tuple_pairs_each_unit_with_its_own_range`
    /// builds, reused here against real instance data instead of just
    /// constructed and inspected.
    fn units_magnitude_row(units: &str, low: f64, high: f64) -> CPrimitiveTuple {
        CPrimitiveTuple::new(vec![
            CPrimitiveObject::new(
                "String",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::String {
                    list: vec![units.to_owned()],
                },
            ),
            CPrimitiveObject::new(
                "Real",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Real {
                    list: Vec::new(),
                    range: Some(
                        Interval::closed(
                            Real::try_from(low).unwrap(),
                            Real::try_from(high).unwrap(),
                        )
                        .unwrap(),
                    ),
                },
            ),
        ])
        .unwrap()
    }

    fn quantity_entry(magnitude: f64, units: &str) -> Entry {
        build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            DataValue::Quantity(crate::rm::data_types::DvQuantity::new(magnitude, units).unwrap()),
        )])
    }

    /// `A-50`'s own residual, closed: naming zero rows is the one case this
    /// crate has no stated reading for (AOM2's `tuples` is `0..1`, and an
    /// attribute tuple with no permitted combinations at all is not the same
    /// question as one whose combinations the instance simply does not
    /// match), so it stays unchecked rather than becoming a guessed
    /// violation or a guessed pass.
    #[test]
    fn an_attribute_tuple_with_no_rows_is_unchecked() {
        let archetype = quantity_tuple_archetype(Vec::new());
        let entry = quantity_entry(140.0, "mm[Hg]");
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.violations().is_empty());
        assert_eq!(
            report.unchecked()[0].reason(),
            "C_ATTRIBUTE_TUPLE: no row could be confirmed or ruled out for every column"
        );
        assert_eq!(report.unchecked()[0].detail(), Some("units, magnitude"));
    }

    /// An instance whose units and magnitude both fall inside one row is
    /// conformant — no violation, nothing unchecked. This is the actual
    /// evaluation `A-50` deferred: `walk_attribute_tuple` resolves `units`
    /// and `magnitude` to the instance's real values and finds a row that
    /// accepts both together, rather than reporting unchecked regardless.
    #[test]
    fn an_attribute_tuple_matching_a_row_is_conformant() {
        let archetype = quantity_tuple_archetype(vec![
            units_magnitude_row("mm[Hg]", 0.0, 300.0),
            units_magnitude_row("kPa", 0.0, 40.0),
        ]);
        let entry = quantity_entry(140.0, "mm[Hg]");
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.violations().is_empty());
        assert!(report.unchecked().is_empty());
    }

    /// An instance whose units/magnitude combination matches no row at all
    /// is a `C_ATTRIBUTE_TUPLE` violation naming the tuple's own path — not
    /// silently passed, and not reported unchecked either, because every row
    /// was actually evaluated and every one of them definitely ruled the
    /// combination out (`120 mm[Hg]` is in neither row's unit, so both
    /// columns' string constraints outright fail).
    #[test]
    fn an_attribute_tuple_matching_no_row_is_a_violation() {
        let archetype = quantity_tuple_archetype(vec![
            units_magnitude_row("mm[Hg]", 0.0, 300.0),
            units_magnitude_row("kPa", 0.0, 40.0),
        ]);
        let entry = quantity_entry(120.0, "cm[H2O]");
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.unchecked().is_empty());
        assert_eq!(report.violations().len(), 1);
        assert_eq!(report.violations()[0].constraint(), "C_ATTRIBUTE_TUPLE");
    }

    /// A co-varying attribute that is not single-valued in the instance —
    /// here, absent entirely, since `DV_QUANTITY` carries no repeating
    /// `magnitude` — cannot be resolved to one value to compare, so the
    /// whole tuple is reported unchecked naming exactly that column's path,
    /// rather than guessed at. `walk_attribute_tuple`'s doc comment states
    /// this is deliberately not a shape this check attempts.
    #[test]
    fn an_attribute_tuple_column_that_does_not_resolve_is_unchecked() {
        let tuple = CAttributeTuple::new(
            vec![
                CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
                CAttribute::single("accuracy", MultiplicityInterval::MANDATORY, Vec::new())
                    .unwrap(),
            ],
            vec![units_magnitude_row("mm[Hg]", 0.0, 300.0)],
        )
        .unwrap();
        let value_object = CComplexObject::new(
            "DV_QUANTITY",
            None,
            Some(MultiplicityInterval::MANDATORY),
            Vec::new(),
        )
        .unwrap()
        .with_attribute_tuples(vec![tuple]);
        let value_attr = CAttribute::single(
            "value",
            MultiplicityInterval::MANDATORY,
            vec![CObject::Complex(value_object)],
        )
        .unwrap();
        let element = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![value_attr],
            )
            .unwrap(),
        );
        let archetype = evaluation_archetype(element);
        let entry = quantity_entry(140.0, "mm[Hg]");
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(report.violations().is_empty());
        assert_eq!(
            report.unchecked()[0].reason(),
            "C_ATTRIBUTE_TUPLE column does not resolve to exactly one value"
        );
        assert_eq!(report.unchecked()[0].detail(), Some("0 value(s)"));
    }

    /// `C_DATE`/`C_TIME`/`C_DATE_TIME`/`C_DURATION`: a value in range is
    /// conformant, one outside it is a violation naming the class —
    /// the same shapes `a_c_integer_range_rejects_a_value_outside_it`
    /// and `a_c_string_pattern_is_unchecked_even_when_the_list_passes` above
    /// already prove for the two other primitive kinds a range or a pattern
    /// applies to. One check per temporal type: `check_temporal` is the same
    /// function for all four, so this is confirming it dispatches correctly
    /// through the real `CPrimitive`/`Scalar` match, not re-testing the
    /// function's own logic four times over.
    #[test]
    fn c_date_time_duration_ranges_are_checked() {
        let cases: Vec<(&str, CPrimitive, DataValue, &str, DataValue)> = vec![
            (
                "DV_DATE",
                CPrimitive::Date {
                    range: vec![
                        Interval::closed(
                            "2024-01-01".parse().unwrap(),
                            "2024-12-31".parse().unwrap(),
                        )
                        .unwrap(),
                    ],
                    pattern: None,
                },
                DataValue::Date(DvDate::new("2024-06-15").unwrap()),
                "C_DATE",
                DataValue::Date(DvDate::new("2025-01-01").unwrap()),
            ),
            (
                "DV_TIME",
                CPrimitive::Time {
                    range: vec![
                        Interval::closed("08:00:00".parse().unwrap(), "17:00:00".parse().unwrap())
                            .unwrap(),
                    ],
                    pattern: None,
                },
                DataValue::Time(DvTime::new("12:00:00").unwrap()),
                "C_TIME",
                DataValue::Time(DvTime::new("18:00:00").unwrap()),
            ),
            (
                "DV_DATE_TIME",
                CPrimitive::DateTime {
                    range: vec![
                        Interval::closed(
                            "2024-01-01T00:00:00Z".parse().unwrap(),
                            "2024-01-02T00:00:00Z".parse().unwrap(),
                        )
                        .unwrap(),
                    ],
                    pattern: None,
                },
                DataValue::DateTime(DvDateTime::new("2024-01-01T12:00:00Z").unwrap()),
                "C_DATE_TIME",
                DataValue::DateTime(DvDateTime::new("2024-01-03T00:00:00Z").unwrap()),
            ),
            (
                "DV_DURATION",
                CPrimitive::Duration {
                    range: vec![
                        Interval::closed("PT0S".parse().unwrap(), "PT1H".parse().unwrap()).unwrap(),
                    ],
                    pattern: None,
                },
                DataValue::Duration(DvDuration::new("PT30M").unwrap()),
                "C_DURATION",
                DataValue::Duration(DvDuration::new("PT2H").unwrap()),
            ),
        ];

        for (rm_type, primitive, in_range_value, class, out_of_range_value) in cases {
            let constraint = element_with_value_constraint("at0004", "value", primitive, rm_type);
            let archetype = evaluation_archetype(constraint);

            let conformant =
                build_evaluation(vec![Element::new(attrs("Field", "at0004"), in_range_value)]);
            assert!(
                validate_against_archetype(&archetype, conformant.as_node()).is_conformant(),
                "{rm_type}: an in-range value should conform"
            );

            let out_of_range = build_evaluation(vec![Element::new(
                attrs("Field", "at0004"),
                out_of_range_value,
            )]);
            let report = validate_against_archetype(&archetype, out_of_range.as_node());
            assert_eq!(
                report
                    .violations()
                    .first()
                    .map(ArchetypeViolation::constraint),
                Some(class),
                "{rm_type}: an out-of-range value should violate {class}"
            );
        }
    }

    /// `K15.55`: a pattern is applied beside the range, and one that ADL 2
    /// does not allow is reported unchecked.
    #[test]
    fn a_temporal_pattern_is_applied_and_an_invalid_one_is_unchecked() {
        let report = |pattern: &str, value: &str| {
            let year =
                Interval::closed("2024-01-01".parse().unwrap(), "2024-12-31".parse().unwrap())
                    .unwrap();
            let constraint = element_with_value_constraint(
                "at0004",
                "value",
                CPrimitive::Date {
                    range: vec![year],
                    pattern: Some(pattern.to_owned()),
                },
                "DV_DATE",
            );
            let entry = build_evaluation(vec![Element::new(
                attrs("Field", "at0004"),
                DataValue::Date(DvDate::new(value).unwrap()),
            )]);
            validate_against_archetype(&evaluation_archetype(constraint), entry.as_node())
        };
        assert!(report("YYYY-MM-??", "2024-06").is_conformant());
        for (pattern, value) in [
            ("yyyy-mm-dd", "2024-06"),
            ("yyyy-mm-XX", "2024-06-15"),
            ("yyyy-mm-dd", "2023-06-15"),
            ("yyyy-??-dd", "2023-06-15"),
        ] {
            let report = report(pattern, value);
            assert_eq!(report.violations().len(), 1, "{pattern} {value}");
            assert_eq!(report.violations()[0].constraint(), "C_DATE");
        }
        let report = report("yyyy-??-dd", "2024-06-15");
        assert!(report.violations().is_empty());
        assert_eq!(
            report.unchecked()[0].reason(),
            "the constraint pattern is not one ADL 2 allows"
        );
        assert_eq!(report.unchecked()[0].detail(), Some("C_DATE"));
    }

    #[test]
    fn a_c_terminology_code_checks_against_the_archetypes_own_value_set() {
        let constraint = element_with_value_constraint(
            "at0004",
            "defining_code",
            CPrimitive::TerminologyCode {
                constraint: Some("ac0001".to_owned()),
                constraint_status: None,
            },
            "DV_CODED_TEXT",
        );
        let items_attr = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::at_least(0).unwrap()),
            vec![constraint],
        )
        .unwrap();
        let data_object = CComplexObject::new(
            "ITEM_LIST",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items_attr],
        )
        .unwrap();
        let data_attr = CAttribute::single(
            "data",
            MultiplicityInterval::MANDATORY,
            vec![CObject::Complex(data_object)],
        )
        .unwrap();
        let definition = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![data_attr],
        )
        .unwrap();
        let terminology = ArchetypeTerminology::new(
            "en",
            terms(&[
                ("id1", "Test"),
                ("id2", "Data"),
                ("at0004", "Sex"),
                ("at0010", "Male"),
                ("at0011", "Female"),
                ("ac0001", "Administrative sex"),
            ]),
        )
        .unwrap();
        // Defined, with its members elsewhere: neither a pass nor a violation.
        let external = Archetype::new(
            "openEHR-EHR-EVALUATION.test.v1".parse().unwrap(),
            definition.clone(),
            terminology.clone(),
        )
        .unwrap();
        let terminology = terminology
            .with_value_set(
                "ac0001",
                BTreeSet::from(["at0010".to_owned(), "at0011".to_owned()]),
            )
            .unwrap();
        let archetype = Archetype::new(
            "openEHR-EHR-EVALUATION.test.v1".parse().unwrap(),
            definition,
            terminology,
        )
        .unwrap();

        let coded = |code: &str| {
            DataValue::CodedText(
                DvCodedText::new("value", CodePhrase::new("local", code).unwrap()).unwrap(),
            )
        };

        let permitted =
            build_evaluation(vec![Element::new(attrs("Sex", "at0004"), coded("at0010"))]);
        assert!(validate_against_archetype(&archetype, permitted.as_node()).is_conformant());

        let refused = build_evaluation(vec![Element::new(attrs("Sex", "at0004"), coded("at0099"))]);
        let report = validate_against_archetype(&archetype, refused.as_node());
        assert_eq!(report.violations()[0].constraint(), "C_TERMINOLOGY_CODE");

        let report = validate_against_archetype(&external, refused.as_node());
        assert!(report.violations().is_empty() && !report.is_conformant());
        let unchecked = &report.unchecked()[0];
        assert_eq!(
            (unchecked.reason(), unchecked.detail()),
            (
                "the value set's members are not in this archetype",
                Some("ac0001")
            )
        );
    }

    /// A `constraint` naming a single `at`-code (AOM2's leader convention,
    /// not a separate field) checks exact equality with the code itself, not
    /// a value-set lookup — `code_list`'s replacement, `A-51`'s second pass.
    #[test]
    fn a_c_terminology_code_at_code_constraint_checks_exact_equality() {
        let constraint = element_with_value_constraint(
            "at0004",
            "defining_code",
            CPrimitive::TerminologyCode {
                constraint: Some("at0010".to_owned()),
                constraint_status: None,
            },
            "DV_CODED_TEXT",
        );
        let archetype = evaluation_archetype(constraint);
        let coded = |code: &str| {
            DataValue::CodedText(
                DvCodedText::new("value", CodePhrase::new("local", code).unwrap()).unwrap(),
            )
        };

        let exact = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            coded("at0010"),
        )]);
        assert!(validate_against_archetype(&archetype, exact.as_node()).is_conformant());

        let other = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            coded("at0011"),
        )]);
        let report = validate_against_archetype(&archetype, other.as_node());
        assert_eq!(report.violations()[0].constraint(), "C_TERMINOLOGY_CODE");
    }

    /// `constraint: None`, and AOM2's own empty-string spelling of the same
    /// thing, are both "no constraint" — unchecked, not a violation and not
    /// silently satisfied.
    #[test]
    fn a_c_terminology_code_with_no_constraint_is_unchecked_either_spelling() {
        for constraint in [None, Some(String::new())] {
            let element = element_with_value_constraint(
                "at0004",
                "defining_code",
                CPrimitive::TerminologyCode {
                    constraint,
                    constraint_status: None,
                },
                "DV_CODED_TEXT",
            );
            let archetype = evaluation_archetype(element);
            let entry = build_evaluation(vec![Element::new(
                attrs("Systolic", "at0004"),
                DataValue::CodedText(
                    DvCodedText::new("value", CodePhrase::new("local", "at0010").unwrap()).unwrap(),
                ),
            )]);
            let report = validate_against_archetype(&archetype, entry.as_node());
            assert!(report.violations().is_empty());
            assert_eq!(
                report.unchecked()[0].reason(),
                "C_TERMINOLOGY_CODE names no constraint"
            );
        }
    }

    /// `constraint_status`: AOM2's own words for anything but `Required` are
    /// "validity of the data instance is achieved by supplying *any*
    /// terminology code" — a code other than the one named must still be
    /// conformant once the constraint is `extensible`, `preferred`, or
    /// `example`. Before `constraint_status` existed anywhere in this crate,
    /// this exact case reported a `C_TERMINOLOGY_CODE` violation for
    /// conformant data, because nothing distinguished a soft constraint from
    /// a required one (`A-51`).
    #[test]
    fn a_soft_terminology_constraint_accepts_a_code_other_than_the_one_named() {
        let constraint = element_with_value_constraint(
            "at0004",
            "defining_code",
            CPrimitive::TerminologyCode {
                constraint: Some("at0010".to_owned()),
                constraint_status: Some(ConstraintStatus::Extensible),
            },
            "DV_CODED_TEXT",
        );
        let archetype = evaluation_archetype(constraint);
        let coded = |code: &str| {
            DataValue::CodedText(
                DvCodedText::new("value", CodePhrase::new("local", code).unwrap()).unwrap(),
            )
        };
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            coded("at9999"),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(
            report.violations().is_empty(),
            "an extensible constraint refused a code it does not name, contradicting its \
             own AOM2 semantics"
        );
        assert!(report.unchecked().is_empty());
    }

    /// `K15.56`: what a record holds shows what a generic type's parameter is.
    #[test]
    fn a_generic_types_parameter_is_checked_against_what_the_record_holds() {
        fn read<T: serde::de::DeserializeOwned>(json: &str) -> T {
            serde_json::from_str(json).unwrap()
        }
        const NAMED: &str = r#""name": {"value": "x"}, "archetype_node_id": "id9""#;
        const COUNT: &str = r#"{"_type": "DV_COUNT", "magnitude": 1}"#;
        let interval = |bounds: &str| read(&format!(r#"{{"_type": "DV_INTERVAL", {bounds}}}"#));
        let from: DataValue = interval(&format!(
            r#""lower": {COUNT}, "lower_included": true, "lower_unbounded": false, "upper_unbounded": true"#
        ));
        let upto: DataValue = interval(&format!(
            r#""upper": {COUNT}, "upper_included": true, "lower_unbounded": true, "upper_unbounded": false"#
        ));
        let open: DataValue = interval(r#""lower_unbounded": true, "upper_unbounded": true"#);
        let count: DataValue = read(COUNT);
        let range: crate::rm::data_types::ReferenceRange = read(&format!(
            r#"{{"meaning": {{"value": "normal"}}, "range": {}}}"#,
            serde_json::to_string(&from).unwrap()
        ));
        let time = r#"{"value": "2024-06-15T10:00:00"}"#;
        let event = format!(
            r#"{{"_type": "POINT_EVENT", {NAMED}, "time": {time},
                "data": {{"_type": "ITEM_LIST", {NAMED}}}}}"#
        );
        let history: crate::rm::data_structures::History = read(&format!(
            r#"{{"_type": "HISTORY", {NAMED}, "origin": {time}, "events": [{event}]}}"#
        ));
        let event = &history.events()[0];
        for (named, node, expected) in [
            ("DV_INTERVAL", Node::DataValue(&from), Some(true)),
            ("DV_INTERVAL<DV_COUNT>", Node::DataValue(&from), Some(true)),
            ("DV_INTERVAL<DV_COUNT>", Node::DataValue(&upto), Some(true)),
            (
                "DV_INTERVAL<DV_ORDERED>",
                Node::DataValue(&from),
                Some(true),
            ),
            (
                "DV_INTERVAL<DV_QUANTITY>",
                Node::DataValue(&from),
                Some(false),
            ),
            (
                "DV_INTERVAL<DV_QUANTITY>",
                Node::DataValue(&upto),
                Some(false),
            ),
            (
                "DV_INTERVAL<DV_QUANTITY>",
                Node::DataValue(&open),
                Some(true),
            ),
            (
                "DV_INTERVAL<DV_COUNT>",
                Node::DataValue(&count),
                Some(false),
            ),
            (
                "DV_INTERVAL<DV_COUNT, DV_DATE>",
                Node::DataValue(&from),
                None,
            ),
            (
                "DV_INTERVAL<DV_COUNT<DV_DATE>>",
                Node::DataValue(&from),
                None,
            ),
            ("DV_INTERVAL<DV_COUNT", Node::DataValue(&from), None),
            ("DV_COUNT<DV_DATE>", Node::DataValue(&count), None),
            (
                "REFERENCE_RANGE<DV_COUNT>",
                Node::ReferenceRange(&range),
                Some(true),
            ),
            (
                "REFERENCE_RANGE<DV_DATE>",
                Node::ReferenceRange(&range),
                Some(false),
            ),
            ("HISTORY<ITEM_LIST>", Node::History(&history), Some(true)),
            (
                "HISTORY<ITEM_STRUCTURE>",
                Node::History(&history),
                Some(true),
            ),
            ("HISTORY<ITEM_TREE>", Node::History(&history), Some(false)),
            ("EVENT<ITEM_LIST>", Node::Event(event), Some(true)),
            ("POINT_EVENT<ITEM_TREE>", Node::Event(event), Some(false)),
            ("INTERVAL_EVENT<ITEM_LIST>", Node::Event(event), Some(false)),
        ] {
            assert_eq!(is_of_type(named, node), expected, "{named}");
        }
    }

    /// `A-150`: a generic constraint type is matched on its class, and parameters
    /// that mean nothing here are reported unchecked, never passed silently. The class
    /// itself is still checked: another class with the same parameters is a
    /// violation.
    #[test]
    fn a_generic_type_with_unknown_parameters_is_unchecked() {
        let generic = |rm_type: &str| {
            CObject::Complex(
                CComplexObject::new(
                    rm_type,
                    Some("at0004".to_owned()),
                    Some(MultiplicityInterval::MANDATORY),
                    Vec::new(),
                )
                .unwrap(),
            )
        };
        let entry = build_evaluation(vec![Element::new(
            attrs("Systolic", "at0004"),
            placeholder_value(),
        )]);

        let report = validate_against_archetype(
            &evaluation_archetype(generic("ELEMENT<DV_COUNT>")),
            entry.as_node(),
        );
        assert!(report.violations().is_empty(), "{report:?}");
        assert_eq!(report.unchecked().len(), 1, "{report:?}");
        assert!(
            !report.is_conformant(),
            "carried parameters are not a full pass"
        );

        let report = validate_against_archetype(
            &evaluation_archetype(generic("CLUSTER<DV_COUNT>")),
            entry.as_node(),
        );
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Rm_type_name_matches"),
            "{report:?}"
        );
    }

    #[test]
    fn the_wrong_root_rm_class_is_a_single_violation_not_a_cascade() {
        let archetype =
            evaluation_archetype(element_alt("at0004", MultiplicityInterval::MANDATORY));
        // An ADMIN_ENTRY where the archetype expects an EVALUATION.
        let data = ItemList::new(attrs("Data", "id2"), Vec::new());
        let admin = Entry::from(AdminEntry::new(
            attrs("Wrong class", "openEHR-EHR-ADMIN_ENTRY.test.v1"),
            entry_attrs(),
            data.into(),
        ));
        let report = validate_against_archetype(&archetype, admin.as_node());
        assert_eq!(report.violations().len(), 1);
        assert_eq!(report.violations()[0].constraint(), "Rm_type_name_matches");
    }

    // -- `C_ARCHETYPE_ROOT` resolution through a repository (`K15.24`-`K15.27`) --

    /// A repository that always answers the same fixed result, whatever
    /// identifier is asked for -- enough to test the caller's side of the
    /// trait without a real retrieval implementation, which `openehr` never
    /// has (`K15.25`).
    struct FixedRepository(Result<Resolved, RepositoryError>);

    impl ArchetypeRepository for FixedRepository {
        fn resolve(&self, _id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
            self.0.clone()
        }
    }

    /// `ELEMENT[id1]` whose `value` must be a `DV_BOOLEAN` of `true` —
    /// nested the way a real primitive constraint is: `value` holds the
    /// `DV_BOOLEAN` complex object, whose own `value` attribute is the
    /// actual `C_BOOLEAN` (see `element_with_value_constraint` above).
    fn filler_archetype(id: &str) -> Archetype {
        let mut terms = BTreeMap::new();
        terms.insert(
            "id1".to_owned(),
            TermDefinition::new("Filler", None).unwrap(),
        );
        let definition = CComplexObject::new(
            "ELEMENT",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![
                CAttribute::single(
                    "value",
                    MultiplicityInterval::MANDATORY,
                    vec![CObject::Complex(
                        CComplexObject::new(
                            "DV_BOOLEAN",
                            None,
                            Some(MultiplicityInterval::MANDATORY),
                            vec![
                                CAttribute::single(
                                    "value",
                                    MultiplicityInterval::MANDATORY,
                                    vec![CObject::Primitive(CPrimitiveObject::new(
                                        "Boolean",
                                        Some(MultiplicityInterval::MANDATORY),
                                        CPrimitive::Boolean {
                                            allow_true: true,
                                            allow_false: false,
                                        },
                                    ))],
                                )
                                .unwrap(),
                            ],
                        )
                        .unwrap(),
                    )],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        Archetype::new(
            id.parse().unwrap(),
            definition,
            ArchetypeTerminology::new("en", terms).unwrap(),
        )
        .unwrap()
    }

    /// An `EVALUATION[id1]/data[id2 ITEM_LIST]/items` archetype whose sole
    /// alternative is a `C_ARCHETYPE_ROOT[at0004]` naming `filler_id`.
    fn evaluation_archetype_with_filled_slot(filler_id: &str) -> Archetype {
        let root = CArchetypeRoot::new("ELEMENT", filler_id, Some(MultiplicityInterval::MANDATORY))
            .unwrap()
            .with_node_id("at0004")
            .unwrap();
        evaluation_archetype(CObject::ArchetypeRoot(root))
    }

    fn provenance() -> Provenance {
        Provenance::new("ckm.openehr.org", "1.0.0", "2026-08-30T00:00:00Z", "digest")
    }

    #[test]
    fn without_a_repository_a_filled_slot_is_unchecked() {
        let archetype = evaluation_archetype_with_filled_slot("openEHR-EHR-ELEMENT.filler.v1");
        let entry = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(true)),
        )]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(!report.is_conformant());
        assert!(report.violations().is_empty());
        assert_eq!(report.unchecked().len(), 1);
        assert!(
            report.unchecked()[0]
                .reason()
                .contains("no repository was supplied")
        );
    }

    #[test]
    fn a_repository_resolved_filler_validates_the_same_subtree() {
        let filler_id = "openEHR-EHR-ELEMENT.filler.v1";
        let archetype = evaluation_archetype_with_filled_slot(filler_id);
        let repo = FixedRepository(Ok(Resolved::new(filler_archetype(filler_id), provenance())));

        let conforming = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(true)),
        )]);
        let report = validate_with_repository(
            &archetype,
            conforming.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert!(report.is_conformant(), "{report:?}");

        // The filler's own constraint (value must be `true`) is what fires,
        // attributed to the *filler's* archetype id, not the outer one.
        let violating = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(false)),
        )]);
        let report = validate_with_repository(
            &archetype,
            violating.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert_eq!(report.violations()[0].constraint(), "C_BOOLEAN");
        assert_eq!(report.violations()[0].archetype_id().to_string(), filler_id);
    }

    #[test]
    fn a_retrieval_failure_is_unchecked_and_names_what_happened() {
        let filler_id = "openEHR-EHR-ELEMENT.filler.v1";
        let archetype = evaluation_archetype_with_filled_slot(filler_id);
        let repo = FixedRepository(Err(RepositoryError::NotFound {
            id: filler_id.parse().unwrap(),
        }));
        let entry = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(true)),
        )]);
        let report = validate_with_repository(
            &archetype,
            entry.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert!(!report.is_conformant());
        assert!(report.violations().is_empty());
        let unchecked = &report.unchecked()[0];
        assert!(unchecked.reason().contains("could not be retrieved"));
        assert!(unchecked.detail().unwrap().contains("no archetype found"));
    }

    #[test]
    fn a_repository_returning_a_different_archetype_is_unchecked_not_used() {
        let filler_id = "openEHR-EHR-ELEMENT.filler.v1";
        let archetype = evaluation_archetype_with_filled_slot(filler_id);
        // Answers every request with an archetype under a *different* id.
        let repo = FixedRepository(Ok(Resolved::new(
            filler_archetype("openEHR-EHR-ELEMENT.wrong.v1"),
            provenance(),
        )));
        let entry = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(true)),
        )]);
        let report = validate_with_repository(
            &archetype,
            entry.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert!(!report.is_conformant());
        assert!(report.violations().is_empty());
        assert!(
            report.unchecked()[0]
                .reason()
                .contains("a different archetype than the one requested")
        );
    }

    #[test]
    fn unestablished_provenance_is_unchecked_unless_the_caller_opts_in() {
        let filler_id = "openEHR-EHR-ELEMENT.filler.v1";
        let archetype = evaluation_archetype_with_filled_slot(filler_id);
        let repo = FixedRepository(Ok(Resolved::without_provenance(filler_archetype(
            filler_id,
        ))));
        let entry = build_evaluation(vec![Element::new(
            attrs("Filled", "at0004"),
            DataValue::Boolean(DvBoolean::new(true)),
        )]);

        let refused = validate_with_repository(
            &archetype,
            entry.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert!(!refused.is_conformant());
        assert!(
            refused.unchecked()[0]
                .reason()
                .contains("provenance is not established")
        );

        let opted_in = validate_with_repository(
            &archetype,
            entry.as_node(),
            &repo,
            RepositoryOptions::default().allow_unestablished_provenance(),
        );
        assert!(opted_in.is_conformant(), "{opted_in:?}");
        assert_eq!(
            opted_in.unverified_provenance(),
            ["/data[id2]/items[at0004]"]
        );
    }

    #[test]
    fn c_real_list_constraint_accepts_listed_value_and_rejects_unlisted_value() {
        let row = CPrimitiveTuple::new(vec![
            CPrimitiveObject::new(
                "String",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::String {
                    list: vec!["mg".to_owned()],
                },
            ),
            CPrimitiveObject::new(
                "Real",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Real {
                    list: vec![Real::try_from(1.5).unwrap(), Real::try_from(2.5).unwrap()],
                    range: None,
                },
            ),
        ])
        .unwrap();
        let archetype = quantity_tuple_archetype(vec![row]);

        let ok = quantity_entry(1.5, "mg");
        assert!(validate_against_archetype(&archetype, ok.as_node()).is_conformant());

        let bad = quantity_entry(3.0, "mg");
        let report = validate_against_archetype(&archetype, bad.as_node());
        assert!(!report.is_conformant());
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.constraint() == "C_ATTRIBUTE_TUPLE"),
            "{report:?}"
        );
    }

    #[test]
    fn an_attribute_with_no_cardinality_is_not_limited_to_one_child() {
        // `items` written with no cardinality. The Reference Model makes it a
        // list, and the archetype has not narrowed that (`A-175`).
        let items_attr = CAttribute::single(
            "items",
            MultiplicityInterval::MANDATORY,
            vec![element_alt(
                "at0004",
                MultiplicityInterval::at_least(0).unwrap(),
            )],
        )
        .unwrap();
        let data_obj = CComplexObject::new(
            "ITEM_LIST",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items_attr],
        )
        .unwrap();
        let root = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![
                CAttribute::single(
                    "data",
                    MultiplicityInterval::MANDATORY,
                    vec![CObject::Complex(data_obj)],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let archetype = Archetype::new(
            "openEHR-EHR-EVALUATION.single.v1".parse().unwrap(),
            root,
            ArchetypeTerminology::new(
                "en",
                terms(&[("id1", "Eval"), ("id2", "Data"), ("at0004", "Item")]),
            )
            .unwrap(),
        )
        .unwrap();
        let cardinality_reported = |count: usize| {
            let items = (0..count)
                .map(|_| Element::new(attrs("Item", "at0004"), placeholder_value()))
                .collect();
            let evaluation = build_evaluation(items);
            validate_against_archetype(&archetype, evaluation.as_node())
                .violations()
                .iter()
                .any(|v| v.constraint() == "Cardinality")
        };
        assert!(!cardinality_reported(1), "one child");
        assert!(!cardinality_reported(2), "two children");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn cardinality_rm_type_mismatch_malformed_filler_and_primitive_mismatch_are_reported() {
        // 1. Cardinality violation on container attribute `items` (requires 2..*, gets 1).
        let items_attr = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::new(2, None).unwrap()),
            vec![element_alt(
                "at0004",
                MultiplicityInterval::at_least(0).unwrap(),
            )],
        )
        .unwrap();
        let data_obj = CComplexObject::new(
            "ITEM_LIST",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![items_attr],
        )
        .unwrap();
        let eval_root = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![
                CAttribute::single(
                    "data",
                    MultiplicityInterval::MANDATORY,
                    vec![CObject::Complex(data_obj)],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let card_arch = Archetype::new(
            "openEHR-EHR-EVALUATION.card.v1".parse().unwrap(),
            eval_root,
            ArchetypeTerminology::new(
                "en",
                terms(&[("id1", "Eval"), ("id2", "Data"), ("at0004", "Item")]),
            )
            .unwrap(),
        )
        .unwrap();
        let one_elem = build_evaluation(vec![Element::new(
            attrs("Item", "at0004"),
            placeholder_value(),
        )]);
        let card_report = validate_against_archetype(&card_arch, one_elem.as_node());
        assert!(
            card_report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Cardinality"),
            "{card_report:?}"
        );

        // 2. Child RM type mismatch (`CLUSTER[at0004]` expected, `ELEMENT[at0004]` supplied).
        let cluster_alt = CObject::Complex(
            CComplexObject::new(
                "CLUSTER",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                Vec::new(),
            )
            .unwrap(),
        );
        let rm_arch = evaluation_archetype(cluster_alt);
        let rm_report = validate_against_archetype(&rm_arch, one_elem.as_node());
        assert!(
            rm_report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Rm_type_name_matches"),
            "{rm_report:?}"
        );

        // 3. Primitive kind mismatch (`CPrimitive::Integer` against a `DV_TEXT` value).
        let int_elem = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![
                    CAttribute::single(
                        "value",
                        MultiplicityInterval::MANDATORY,
                        vec![CObject::Primitive(CPrimitiveObject::new(
                            "Integer",
                            Some(MultiplicityInterval::MANDATORY),
                            CPrimitive::Integer {
                                list: vec![1, 2],
                                range: None,
                            },
                        ))],
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        );
        let prim_arch = evaluation_archetype(int_elem);
        let text_elem = build_evaluation(vec![Element::new(
            attrs("Item", "at0004"),
            DataValue::Text(crate::rm::data_types::DvText::new("not-an-int").unwrap()),
        )]);
        let prim_report = validate_against_archetype(&prim_arch, text_elem.as_node());
        assert!(
            prim_report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Primitive_kind_mismatch"),
            "{prim_report:?}"
        );

        // 4. `C_ARCHETYPE_ROOT` naming a malformed archetype reference is reported unchecked.
        let malformed_arch = evaluation_archetype_with_filled_slot("not-an-archetype-id");
        let repo = FixedRepository(Err(RepositoryError::NotFound {
            id: "openEHR-EHR-ELEMENT.unused.v1".parse().unwrap(),
        }));
        let malformed_report = validate_with_repository(
            &malformed_arch,
            one_elem.as_node(),
            &repo,
            RepositoryOptions::default(),
        );
        assert!(
            malformed_report
                .unchecked()
                .iter()
                .any(|u| u.reason().contains("not a well-formed archetype id")),
            "{malformed_report:?}"
        );

        // 5. `C_ARCHETYPE_ROOT` filler whose root RM type differs from the instance node.
        let wrong_type_id = "openEHR-EHR-CLUSTER.filler.v1";
        let filled_arch = evaluation_archetype_with_filled_slot(wrong_type_id);
        let wrong_type_filler = Archetype::new(
            wrong_type_id.parse().unwrap(),
            CComplexObject::new(
                "CLUSTER",
                Some("id1".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                Vec::new(),
            )
            .unwrap(),
            ArchetypeTerminology::new("en", terms(&[("id1", "Cluster")])).unwrap(),
        )
        .unwrap();
        let wrong_type_repo = FixedRepository(Ok(Resolved::new(wrong_type_filler, provenance())));
        let filler_rm_report = validate_with_repository(
            &filled_arch,
            one_elem.as_node(),
            &wrong_type_repo,
            RepositoryOptions::default(),
        );
        assert!(
            filler_rm_report
                .violations()
                .iter()
                .any(|v| v.constraint() == "Rm_type_name_matches"),
            "{filler_rm_report:?}"
        );

        // 6. CAttributeTuple with an Unsupported column produces TupleVerdict::Unchecked
        // across column, row, and multi-row reduce paths.
        let tuple_rows = vec![
            CPrimitiveTuple::new(vec![
                CPrimitiveObject::new(
                    "String",
                    Some(MultiplicityInterval::MANDATORY),
                    CPrimitive::String {
                        list: vec!["kPa".to_owned()],
                    },
                ),
                CPrimitiveObject::new(
                    "Real",
                    Some(MultiplicityInterval::MANDATORY),
                    CPrimitive::Real {
                        list: vec![Real::try_from(1.0).unwrap()],
                        range: None,
                    },
                ),
            ])
            .unwrap(),
            CPrimitiveTuple::new(vec![
                CPrimitiveObject::new(
                    "String",
                    Some(MultiplicityInterval::MANDATORY),
                    CPrimitive::String {
                        list: vec!["mm[Hg]".to_owned()],
                    },
                ),
                CPrimitiveObject::new(
                    "Real",
                    Some(MultiplicityInterval::MANDATORY),
                    CPrimitive::Unsupported {
                        rm_type_name: "C_CUSTOM".to_owned(),
                        source: "custom".to_owned(),
                    },
                ),
            ])
            .unwrap(),
        ];
        let unchecked_tuple_arch = quantity_tuple_archetype(tuple_rows);
        let unchecked_tuple_report = validate_against_archetype(
            &unchecked_tuple_arch,
            quantity_entry(120.0, "mm[Hg]").as_node(),
        );
        assert!(
            unchecked_tuple_report.violations().is_empty()
                && !unchecked_tuple_report.unchecked().is_empty(),
            "{unchecked_tuple_report:?}"
        );

        // 7. Two complex alternatives under `value`, where a DataValue has no node
        //    id: its class says which one it is (`K15.41`).
        let ambiguous_elem = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![
                    CAttribute::single(
                        "value",
                        MultiplicityInterval::MANDATORY,
                        vec![
                            CObject::Complex(
                                CComplexObject::new(
                                    "DV_TEXT",
                                    Some("id3".to_owned()),
                                    Some(MultiplicityInterval::OPTIONAL),
                                    Vec::new(),
                                )
                                .unwrap(),
                            ),
                            CObject::Complex(
                                CComplexObject::new(
                                    "DV_QUANTITY",
                                    Some("id4".to_owned()),
                                    Some(MultiplicityInterval::OPTIONAL),
                                    Vec::new(),
                                )
                                .unwrap(),
                            ),
                        ],
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        );
        let ambig_arch = Archetype::new(
            "openEHR-EHR-EVALUATION.ambig.v1".parse().unwrap(),
            CComplexObject::new(
                "EVALUATION",
                Some("id1".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![
                    CAttribute::single(
                        "data",
                        MultiplicityInterval::MANDATORY,
                        vec![CObject::Complex(
                            CComplexObject::new(
                                "ITEM_LIST",
                                Some("id2".to_owned()),
                                Some(MultiplicityInterval::MANDATORY),
                                vec![
                                    CAttribute::container(
                                        "items",
                                        MultiplicityInterval::MANDATORY,
                                        Cardinality::new(
                                            MultiplicityInterval::at_least(0).unwrap(),
                                        ),
                                        vec![ambiguous_elem],
                                    )
                                    .unwrap(),
                                ],
                            )
                            .unwrap(),
                        )],
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
            ArchetypeTerminology::new(
                "en",
                terms(&[
                    ("id1", "Eval"),
                    ("id2", "Data"),
                    ("at0004", "Item"),
                    ("id3", "Text"),
                    ("id4", "Qty"),
                ]),
            )
            .unwrap(),
        )
        .unwrap();
        let ambig_report = validate_against_archetype(&ambig_arch, text_elem.as_node());
        assert!(ambig_report.is_conformant(), "{ambig_report:?}");

        // 8. C_DATE validating a non-ISO-8601 string reports a C_DATE violation.
        let date_elem = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("at0004".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![
                    CAttribute::single(
                        "value",
                        MultiplicityInterval::MANDATORY,
                        vec![CObject::Complex(
                            CComplexObject::new(
                                "DV_TEXT",
                                Some("id3".to_owned()),
                                Some(MultiplicityInterval::MANDATORY),
                                vec![
                                    CAttribute::single(
                                        "value",
                                        MultiplicityInterval::MANDATORY,
                                        vec![CObject::Primitive(CPrimitiveObject::new(
                                            "Date",
                                            Some(MultiplicityInterval::MANDATORY),
                                            CPrimitive::Date {
                                                range: Vec::new(),
                                                pattern: None,
                                            },
                                        ))],
                                    )
                                    .unwrap(),
                                ],
                            )
                            .unwrap(),
                        )],
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        );
        let date_arch = Archetype::new(
            "openEHR-EHR-EVALUATION.bad_date.v1".parse().unwrap(),
            CComplexObject::new(
                "EVALUATION",
                Some("id1".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![
                    CAttribute::single(
                        "data",
                        MultiplicityInterval::MANDATORY,
                        vec![CObject::Complex(
                            CComplexObject::new(
                                "ITEM_LIST",
                                Some("id2".to_owned()),
                                Some(MultiplicityInterval::MANDATORY),
                                vec![
                                    CAttribute::container(
                                        "items",
                                        MultiplicityInterval::MANDATORY,
                                        Cardinality::new(
                                            MultiplicityInterval::at_least(0).unwrap(),
                                        ),
                                        vec![date_elem],
                                    )
                                    .unwrap(),
                                ],
                            )
                            .unwrap(),
                        )],
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
            ArchetypeTerminology::new(
                "en",
                terms(&[
                    ("id1", "Eval"),
                    ("id2", "Data"),
                    ("at0004", "Item"),
                    ("id3", "Text"),
                ]),
            )
            .unwrap(),
        )
        .unwrap();
        let bad_date_report = validate_against_archetype(&date_arch, text_elem.as_node());
        assert!(
            bad_date_report
                .violations()
                .iter()
                .any(|v| v.constraint() == "C_DATE"),
            "{bad_date_report:?}"
        );
    }

    /// A magnitude beyond `f64` arrives from JSON as infinity, which no
    /// `C_REAL` can be compared with. It is a violation, not a pass.
    #[test]
    fn a_magnitude_beyond_f64_does_not_satisfy_a_c_real() {
        let constraint = element_with_value_constraint(
            "at0004",
            "magnitude",
            CPrimitive::Real {
                list: Vec::new(),
                range: None,
            },
            "DV_QUANTITY",
        );
        let archetype = evaluation_archetype(constraint);
        let value: DataValue =
            serde_json::from_str(r#"{"_type":"DV_QUANTITY","magnitude":1e999,"units":"mg"}"#)
                .unwrap();
        let entry = build_evaluation(vec![Element::new(attrs("Dose", "at0004"), value)]);
        let report = validate_against_archetype(&archetype, entry.as_node());
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.constraint() == "C_REAL"),
            "{report:?}"
        );
    }
}
