//! Flattening: a specialised archetype merged with its parent
//! (`K15.11`, `K15.13`).
//!
//! A specialised archetype states only what it changes. [`flatten()`] lays those
//! changes over the parent and answers with an archetype that states everything,
//! which is the form a record can be checked against.
//!
//! The rules are ADL 2 §9 and the validity rules of AOM2 §4. A child that breaks
//! one is refused with that rule's code, and never merged: a flat archetype wider
//! than its parent would pass records the parent refuses. What this does not
//! merge yet is refused too, with the reason, and [`FlattenError`] keeps the two
//! apart.
//!
//! This takes the parent, and merges one level.
//! [`flatten_with_repository`](crate::am::flatten_with_repository) finds every
//! parent and merges them all.
//!
//! # What is refused as not supported
//!
//! - A slot whose assertions change, since which of the two allows less is not
//!   worked out (`K15.10`).
//! - A change inside an archetype the parent names, or to another archetype.
//! - Two constraints neither of which can be shown to be the narrower, such as
//!   two regular expressions.
//! - A set of nodes that replaces one node, where the count the parent asks
//!   can no longer be stated.
//! - A `use_node` whose target the child has replaced by several nodes, or
//!   which the child redirects to a different target. A locally counted
//!   reference to an excluded object that was already excluded in the parent or
//!   forms a reference cycle is also refused.

use crate::am::archetype::{Archetype, terminology_constraints};
use crate::am::archetype_hrid::names;
use crate::am::constraint::{
    ArchetypeSlot, CAttribute, CAttributeTuple, CComplexObject, CComplexObjectProxy, CObject,
    CPrimitiveObject, NodeIdSyntax, SiblingOrder,
};
use crate::am::expansion::Expansion;
use crate::am::multiplicity::MultiplicityInterval;
use crate::am::narrowing::{self, Fit};
use crate::am::rm_classes::{is_known, rm_class_conforms_to};
use crate::am::slot;
use crate::error::ParseError;
use core::fmt;
use core::mem::discriminant;
use std::collections::BTreeMap;

/// Why a specialised archetype was not merged with its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FlattenError {
    /// The two are not a specialised archetype and its flat parent.
    NotItsParent {
        /// What is wrong.
        reason: &'static str,
    },
    /// The specialised archetype breaks a rule: it widens its parent, or changes
    /// something the parent does not have (`K15.13`).
    Invalid {
        /// The AOM2 validity code, such as `VSONCO`.
        rule: &'static str,
        /// Where, as a path in the merged archetype.
        path: String,
    },
    /// The archetype may be valid. This crate cannot merge it.
    Unsupported {
        /// What is not supported.
        reason: &'static str,
        /// Where, as a path in the merged archetype.
        path: String,
    },
    /// The merged archetype breaks a rule neither of the two breaks alone.
    Merged(ParseError),
}

impl fmt::Display for FlattenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotItsParent { reason } => f.write_str(reason),
            Self::Invalid { rule, path } => write!(f, "{rule} at {path}"),
            Self::Unsupported { reason, path } => write!(f, "not supported: {reason}, at {path}"),
            Self::Merged(error) => write!(f, "the merged archetype is not valid: {error}"),
        }
    }
}

impl core::error::Error for FlattenError {}

impl From<ParseError> for FlattenError {
    fn from(error: ParseError) -> Self {
        Self::Merged(error)
    }
}

fn invalid<T>(rule: &'static str, path: &str) -> Result<T, FlattenError> {
    Err(FlattenError::Invalid {
        rule,
        path: if path.is_empty() { "/" } else { path }.to_owned(),
    })
}

fn unsupported<T>(reason: &'static str, path: &str) -> Result<T, FlattenError> {
    Err(FlattenError::Unsupported {
        reason,
        path: if path.is_empty() { "/" } else { path }.to_owned(),
    })
}

/// Merges a specialised archetype with its parent (`K15.11`).
///
/// `parent` must be flat: an archetype that specialises nothing, or the result of
/// an earlier call. So a longer lineage is merged from the top down, one call for
/// each level.
///
/// # Errors
///
/// Returns [`FlattenError`] if `parent` is not the flat parent of `child`, if
/// `child` breaks a rule, or if this crate cannot merge the two. Nothing is
/// merged in part.
///
/// # Examples
///
/// ```
/// use openehr::am::{Archetype, FlattenError, flatten, parse_definition, parse_terminology};
///
/// let build = |id: &str, codes: &[&str], definition: &str| -> Result<_, Box<dyn std::error::Error>> {
///     let terms: Vec<_> = codes
///         .iter()
///         .map(|code| format!(r#"["{code}"] = <text = <"A term">>"#))
///         .collect();
///     let terms = format!(r#"term_definitions = <["en"] = <{}>>"#, terms.concat());
///     Ok(Archetype::new(
///         id.parse()?,
///         parse_definition(definition)?,
///         parse_terminology(&terms, "en")?,
///     )?)
/// };
/// let weight = build(
///     "openEHR-EHR-CLUSTER.weight.v1.0.0",
///     &["id1", "id2", "id3"],
///     "CLUSTER[id1] matches { items matches {
///          ELEMENT[id2] occurrences matches {0..1}
///          ELEMENT[id3] occurrences matches {0..1}
///      } }",
/// )?;
/// let birth_weight = |occurrences: &str| {
///     build(
///         "openEHR-EHR-CLUSTER.weight-birth.v1.0.0",
///         &["id1.1"],
///         &format!("CLUSTER[id1.1] matches {{ /items matches {{
///                       ELEMENT[id2] occurrences matches {{{occurrences}}}
///                   }} }}"),
///     )
///     .map(|child| child.specialising("openEHR-EHR-CLUSTER.weight.v1".parse().unwrap()))
/// };
///
/// let flat = flatten(&birth_weight("1")?, &weight)?;
/// assert!(flat.is_flat());
/// // The comment is inherited.
/// assert_eq!(flat.node_ids(), ["id1.1", "id2", "id3"]);
///
/// // The parent allows one weight at most.
/// let error = flatten(&birth_weight("1..2")?, &weight).unwrap_err();
/// assert!(matches!(error, FlattenError::Invalid { rule: "VSONCO", .. }));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn flatten(child: &Archetype, parent: &Archetype) -> Result<Archetype, FlattenError> {
    let not_its_parent = |reason| Err(FlattenError::NotItsParent { reason });
    let Some(declared) = child.parent_archetype_id() else {
        return not_its_parent("the archetype does not say which one it specialises");
    };
    if child.is_flat() {
        return not_its_parent("the archetype is flat already");
    }
    if !parent.is_flat() {
        return not_its_parent("the parent is not flat, and must be merged with its own first");
    }
    if !names(&declared.to_string(), parent.archetype_id()) {
        return not_its_parent("the archetype specialises another one");
    }
    let (root, parent_root) = (child.definition(), parent.definition());
    let depth = child.specialisation_depth();
    if depth != parent.specialisation_depth() + 1
        || root.node_id().and_then(NodeIdSyntax::redefined) != parent_root.node_id()
    {
        return invalid("VACSD", "");
    }
    // A code this archetype defines is one it adds or redefines.
    let deeper = |code: &&str| NodeIdSyntax::specialisation_depth(code) != depth;
    if let Some(code) = child.terminology().codes().find(deeper) {
        return invalid("VTSD", code);
    }
    if parent.rm_overlay().is_some() {
        return unsupported("the parent has an RM overlay", "");
    }

    let merge = Merge {
        child,
        parent,
        depth,
    };
    class_conforms(root.rm_type_name(), parent_root.rm_type_name(), "")?;
    let mut definition = merge.object(parent_root, Some(root), Vec::new(), "")?;
    definition.node_id.clone_from(&root.node_id);
    root.rm_type_name.clone_into(&mut definition.rm_type_name);

    update_references(parent_root, &mut definition)?;
    let named = terminology_constraints(definition.attributes(), definition.attribute_tuples());
    let terminology = child
        .terminology()
        .merged_onto(parent.terminology(), &|code| named.contains(&code));
    let Some(terminology) = terminology else {
        return invalid("VTLC", "");
    };
    Ok(child.with_flat_form(definition, terminology)?)
}

/// One attribute the child changes, and the steps to it that are still to take.
#[derive(Clone)]
struct Edit<'a> {
    steps: Vec<Step<'a>>,
    attribute: &'a CAttribute,
}

type Step<'a> = (&'a str, Option<&'a str>);

/// The steps of `/data[id2]/events[id3]`, or `None` where it is not a path of
/// attribute names and codes.
fn steps(path: &str) -> Option<Vec<Step<'_>>> {
    path.split('/')
        .filter(|step| !step.is_empty())
        .map(|step| match step.split_once('[') {
            Some((name, code)) => {
                let code = code.strip_suffix(']')?;
                (!name.is_empty() && NodeIdSyntax::of(code).is_some()).then_some((name, Some(code)))
            }
            None => Some((step, None)),
        })
        .collect()
}

/// What the child says of one object: the object itself, or only paths that go
/// through it, or both.
struct Change<'a> {
    id: &'a str,
    stated: Option<&'a CObject>,
    /// The marker in force where it is written (`K15.40`).
    order: Option<&'a SiblingOrder>,
    deeper: Vec<Edit<'a>>,
}

impl Change<'_> {
    fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.stated.and_then(CObject::occurrences)
    }

    fn is_exclusion(&self) -> bool {
        self.stated.is_some_and(CObject::is_excluded)
    }
}

/// The code a node is known by among its siblings. An inline primitive has the one
/// code AOM2 gives them all.
fn code(node: &CObject) -> Option<&str> {
    match node {
        CObject::Primitive(primitive) => Some(
            primitive
                .node_id()
                .unwrap_or(CPrimitiveObject::PRIMITIVE_NODE_ID),
        ),
        other => other.node_id(),
    }
}

/// A reference must resolve to one complex object of the declared class
/// or a subclass (VUNP, VUNT). Keep its owner for deferred occurrences.
pub(super) fn proxy_target<'a>(
    root: &'a CComplexObject,
    proxy: &CComplexObjectProxy,
) -> Result<(&'a CAttribute, &'a CComplexObject), FlattenError> {
    resolve_target(root, proxy, None)
}

fn resolve_target<'a>(
    root: &'a CComplexObject,
    proxy: &CComplexObjectProxy,
    rewritten: Option<&mut String>,
) -> Result<(&'a CAttribute, &'a CComplexObject), FlattenError> {
    let path = proxy.target_path();
    let Some((owner, target)) = find(root, path, rewritten) else {
        return unsupported(
            "a use_node target missing or ambiguous in the flat tree",
            path,
        );
    };
    let target = match target {
        CObject::Complex(object) => object,
        CObject::Proxy(_) => return invalid("VUNP", path),
        _ => return unsupported("a use_node whose target is not a complex object", path),
    };
    match conforms(target.rm_type_name(), proxy.rm_type_name()) {
        Some(true) => Ok((owner, target)),
        Some(false) => invalid("VUNT", path),
        None => unsupported("a use_node class of an unknown model", path),
    }
}

/// Each step must identify one node. Omitted codes work only for a sole child.
/// Only flattening can request a rewritten path. Validation always requires
/// an exact match in the flat form.
fn find<'a>(
    root: &'a CComplexObject,
    path: &str,
    mut rewritten: Option<&mut String>,
) -> Option<(&'a CAttribute, &'a CObject)> {
    let path = path.strip_prefix('/')?;
    if path.split('/').any(str::is_empty) {
        return None;
    }
    let mut attributes = root.attributes();
    let mut found = None;
    for (name, id) in steps(path)? {
        let mut owners = attributes.iter().filter(|a| a.rm_attribute_name() == name);
        let owner = owners.next()?;
        let mut matches = owner
            .children()
            .iter()
            .filter(|node| id.is_none() || code(node) == id);
        let node = if let Some(node) = matches.next() {
            node
        } else {
            rewritten.as_ref()?;
            let id = id?;
            let mut replacements = owner
                .children()
                .iter()
                .filter(|node| code(node).and_then(NodeIdSyntax::redefined) == Some(id));
            let only = replacements.next()?;
            if replacements.next().is_some() {
                return None;
            }
            only
        };
        if owners.next().is_some() || matches.next().is_some() {
            return None;
        }
        if let Some(out) = &mut rewritten {
            out.push('/');
            out.push_str(name);
            if id.is_some() {
                out.push('[');
                out.push_str(code(node)?);
                out.push(']');
            }
        }
        attributes = node.attributes();
        found = Some((owner, node));
    }
    found
}

/// Every `use_node` in a merged tree.
fn proxies(attributes: &[CAttribute]) -> Vec<&CComplexObjectProxy> {
    let mut out = Vec::new();
    for node in attributes.iter().flat_map(CAttribute::children) {
        if let CObject::Proxy(proxy) = node {
            out.push(proxy);
        }
        out.extend(proxies(node.attributes()));
    }
    out
}

/// ADL 2 §9.5.6. Resolve every path against the same finished tree before
/// changing any reference. Several references can share a target but only
/// those with a local count survive an exclusion.
fn update_references(
    parent: &CComplexObject,
    flat: &mut CComplexObject,
) -> Result<(), FlattenError> {
    let mut renamed = BTreeMap::new();
    let mut excluded = BTreeMap::new();
    let mut size = Expansion::default();
    for proxy in proxies(flat.attributes()) {
        let path = proxy.target_path();
        let mut new_path = String::new();
        // A newly introduced path must already identify its target.
        let rewrite = find(parent, path, None).is_some().then_some(&mut new_path);
        let (_, target) = resolve_target(flat, proxy, rewrite)?;
        if !new_path.is_empty() && new_path != path {
            renamed.insert(path.to_owned(), new_path);
        }
        if target
            .occurrences()
            .is_some_and(MultiplicityInterval::is_prohibited)
            && allows_local_occurrences(proxy)
        {
            // The excluded stub no longer holds the content constraints.
            // Expand the original object from the parent and resolve any
            // nested references inside it against the flat tree.
            let mut active = Vec::new();
            let expanded = expand_excluded(parent, flat, proxy, &mut active, &mut size, 0)?;
            excluded.insert(path.to_owned(), expanded);
        }
    }
    if !renamed.is_empty() || !excluded.is_empty() {
        apply_references(&mut flat.attributes, &renamed, &excluded);
    }
    Ok(())
}

fn expand_excluded(
    parent: &CComplexObject,
    flat: &CComplexObject,
    proxy: &CComplexObjectProxy,
    active: &mut Vec<*const CComplexObject>,
    size: &mut Expansion,
    depth: usize,
) -> Result<CComplexObject, FlattenError> {
    let path = proxy.target_path();
    let (_, original) = proxy_target(parent, proxy)?;
    if original
        .occurrences()
        .is_some_and(MultiplicityInterval::is_prohibited)
    {
        return unsupported("a use_node target already excluded in the parent", path);
    }
    let key = core::ptr::from_ref(original);
    if active.contains(&key) {
        return unsupported("a cyclic use_node target", path);
    }
    active.push(key);
    let mut copy = original.clone();
    resolve_nested_proxies(parent, flat, &mut copy.attributes, active, size, depth + 1)?;
    active.pop();
    Ok(copy)
}

fn resolve_nested_proxies(
    parent: &CComplexObject,
    flat: &CComplexObject,
    attributes: &mut [CAttribute],
    active: &mut Vec<*const CComplexObject>,
    size: &mut Expansion,
    depth: usize,
) -> Result<(), FlattenError> {
    for node in attributes.iter_mut().flat_map(|a| &mut a.children) {
        if let Err(reason) = size.admit(depth) {
            return unsupported(reason, code(node).unwrap_or_default());
        }
        match node {
            CObject::Complex(object) => {
                resolve_nested_proxies(
                    parent,
                    flat,
                    &mut object.attributes,
                    active,
                    size,
                    depth + 1,
                )?;
            }
            CObject::Proxy(nested) => {
                let path = nested.target_path();
                let mut new_path = String::new();
                let (_, target) = resolve_target(flat, nested, Some(&mut new_path))?;
                if target
                    .occurrences()
                    .is_some_and(MultiplicityInterval::is_prohibited)
                    && allows_local_occurrences(nested)
                {
                    let expanded = expand_excluded(parent, flat, nested, active, size, depth)?;
                    *node = CObject::Complex(inline_copy(&expanded, nested));
                } else if new_path != path {
                    nested.target_path = new_path;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn allows_local_occurrences(proxy: &CComplexObjectProxy) -> bool {
    proxy
        .occurrences()
        .is_some_and(|count| !count.is_prohibited())
}

fn inline_copy(source: &CComplexObject, proxy: &CComplexObjectProxy) -> CComplexObject {
    let mut copy = source.clone();
    copy.node_id.clone_from(&proxy.node_id);
    copy.occurrences.clone_from(&proxy.occurrences);
    copy.sibling_order = None;
    copy
}

fn apply_references(
    attributes: &mut [CAttribute],
    renamed: &BTreeMap<String, String>,
    excluded: &BTreeMap<String, CComplexObject>,
) {
    for node in attributes.iter_mut().flat_map(|a| &mut a.children) {
        match node {
            CObject::Complex(object) => apply_references(&mut object.attributes, renamed, excluded),
            CObject::Proxy(proxy) => {
                if let Some(source) = excluded.get(proxy.target_path())
                    && allows_local_occurrences(proxy)
                {
                    *node = CObject::Complex(inline_copy(source, proxy));
                } else if let Some(path) = renamed.get(proxy.target_path()) {
                    proxy.target_path.clone_from(path);
                }
            }
            _ => {}
        }
    }
}

/// The counts both allow, or `None` where there is none.
fn both(a: &MultiplicityInterval, b: &MultiplicityInterval) -> Option<MultiplicityInterval> {
    let upper = match (a.upper(), b.upper()) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    MultiplicityInterval::new(a.lower().max(b.lower()), upper).ok()
}

/// The counts of several nodes taken together.
fn sum(counts: &[MultiplicityInterval]) -> Option<MultiplicityInterval> {
    let lower = counts
        .iter()
        .try_fold(0_u32, |total, one| total.checked_add(one.lower()))?;
    let upper = counts
        .iter()
        .try_fold(0_u32, |total, one| total.checked_add(one.upper()?));
    MultiplicityInterval::new(lower, upper).ok()
}

/// Whether `class` conforms to `expected`, or `None` for a class of a model this
/// crate has no table for. `DV_INTERVAL<DV_COUNT>` conforms to `DV_INTERVAL`, and
/// to `DV_INTERVAL<DV_ORDERED>`.
fn conforms(class: &str, expected: &str) -> Option<bool> {
    let parts = |name: &str| -> (String, Option<String>) {
        match name.split_once('<') {
            Some((base, rest)) => (
                base.trim().to_owned(),
                Some(rest.trim().trim_end_matches('>').trim().to_owned()),
            ),
            None => (name.trim().to_owned(), None),
        }
    };
    if class == expected {
        return Some(true);
    }
    let ((class, of), (expected, of_expected)) = (parts(class), parts(expected));
    if class != expected && !(is_known(&class) && is_known(&expected)) {
        return None;
    }
    if !rm_class_conforms_to(&class, &expected) {
        return Some(false);
    }
    match (of, of_expected) {
        (_, None) => Some(true),
        (None, Some(_)) => Some(false),
        (Some(of), Some(of_expected)) => conforms(&of, &of_expected),
    }
}

const LOST: &str = "nodes that share a count which can no longer be stated";

/// Checks the counts of the nodes that redefine one node against its own
/// (`VSONCO`), and that the merged archetype can still state it. `stays` says that
/// the node is kept beside them, to carry its count itself.
fn shared_count(
    counts: &[MultiplicityInterval],
    allowed: &MultiplicityInterval,
    stays: bool,
    path: &str,
) -> Result<(), FlattenError> {
    let Some(together) = sum(counts) else {
        return invalid("VSONCO", path);
    };
    // Some count must satisfy both. A node that stays may add to theirs.
    let reachable = match together.upper() {
        Some(upper) if !stays => upper >= allowed.lower(),
        _ => true,
    };
    if !reachable
        || allowed
            .upper()
            .is_some_and(|upper| together.lower() > upper)
    {
        return invalid("VSONCO", path);
    }
    if stays || together.narrows(allowed) {
        Ok(())
    } else {
        unsupported(LOST, path)
    }
}

/// Where the nodes of a container go: each of the parent's nodes with what takes
/// its place, then the additions, then those an ordering marker moves.
struct Placing<'a> {
    beside: Vec<Vec<CObject>>,
    added: Vec<CObject>,
    moved: Vec<(&'a SiblingOrder, Vec<CObject>)>,
}

impl<'a> Placing<'a> {
    /// `at` is the parent's node this one comes from, if any.
    fn place(&mut self, node: CObject, at: Option<usize>, order: Option<&'a SiblingOrder>) {
        match (order, at) {
            (Some(order), _) => match self.moved.last_mut() {
                // Compared by address: two markers may say the same.
                Some((last, nodes)) if core::ptr::eq(*last, order) => nodes.push(node),
                _ => self.moved.push((order, vec![node])),
            },
            (None, Some(at)) => self.beside[at].push(node),
            (None, None) => self.added.push(node),
        }
    }

    fn finish(self, path: &str) -> Result<Vec<CObject>, FlattenError> {
        let mut nodes: Vec<CObject> = self.beside.into_iter().flatten().collect();
        nodes.extend(self.added);
        for (order, block) in self.moved {
            let anchor = order.sibling_node_id();
            let is_anchor = |node: &CObject| {
                code(node).is_some_and(|id| NodeIdSyntax::is_or_redefines(id, anchor))
            };
            let at = if order.is_before() {
                nodes.iter().position(is_anchor)
            } else {
                nodes.iter().rposition(is_anchor).map(|at| at + 1)
            };
            let Some(at) = at else {
                return invalid("VSSM", path);
            };
            nodes.splice(at..at, block);
        }
        Ok(nodes)
    }
}

fn class_conforms(class: &str, expected: &str, path: &str) -> Result<(), FlattenError> {
    match conforms(class, expected) {
        Some(true) => Ok(()),
        Some(false) => invalid("VSONCT", path),
        None => unsupported("a class of a model this crate does not know", path),
    }
}

struct Merge<'a> {
    child: &'a Archetype,
    parent: &'a Archetype,
    /// The specialisation depth of the child.
    depth: usize,
}

impl<'a> Merge<'a> {
    /// Lays what the child says over one object of the parent. The class, code and
    /// occurrences stay the parent's, for the caller to change.
    fn object(
        &self,
        parent: &'a CComplexObject,
        stated: Option<&'a CComplexObject>,
        deeper: Vec<Edit<'a>>,
        path: &str,
    ) -> Result<CComplexObject, FlattenError> {
        type Direct<'a> = Option<&'a CAttribute>;
        type Through<'a> = Vec<(Option<&'a str>, Edit<'a>)>;

        let mut edits = deeper;
        for attribute in stated.map_or(&[][..], CComplexObject::attributes) {
            let Some(steps) = steps(attribute.differential_path().unwrap_or_default()) else {
                return invalid("VDIFP", path);
            };
            edits.push(Edit { steps, attribute });
        }
        // One entry for each attribute of this object, in the order first named.
        let mut named: Vec<(&'a str, Direct<'a>, Through<'a>)> = Vec::new();
        for mut edit in edits {
            let step = (!edit.steps.is_empty()).then(|| edit.steps.remove(0));
            let name = step.map_or_else(|| edit.attribute.rm_attribute_name(), |(name, _)| name);
            let at = named.iter().position(|(known, ..)| *known == name);
            let at = at.unwrap_or_else(|| {
                named.push((name, None, Vec::new()));
                named.len() - 1
            });
            match step {
                Some((_, id)) => named[at].2.push((id, edit)),
                None if named[at].1.is_some() => {
                    return invalid("VOKU", &format!("{path}/{name}"));
                }
                None => named[at].1 = Some(edit.attribute),
            }
        }

        let mut merged = parent.clone();
        merged.sibling_order = None;
        for (name, direct, through) in named {
            let path = format!("{path}/{name}");
            let known = parent
                .attributes()
                .iter()
                .position(|attribute| attribute.rm_attribute_name() == name);
            match (known, direct) {
                (Some(at), _) => {
                    merged.attributes[at] =
                        self.attribute(&parent.attributes()[at], direct, through, &path)?;
                }
                (None, Some(direct)) if through.is_empty() => {
                    let mut added = direct.clone();
                    added.differential_path = None;
                    for node in &added.children {
                        self.addition(node, &path)?;
                    }
                    merged.attributes.push(added);
                }
                (None, _) => return invalid("VDIFP", &path),
            }
        }
        for tuple in stated.map_or(&[][..], CComplexObject::attribute_tuples) {
            self.tuple(&mut merged.attribute_tuples, tuple, path)?;
        }
        Ok(merged)
    }

    /// Checks a node the parent does not have, and all below it.
    fn addition(&self, node: &CObject, path: &str) -> Result<(), FlattenError> {
        let Some(id) = code(node) else {
            return unsupported("a node with no code", path);
        };
        let path = format!("{path}[{id}]");
        let is_new = NodeIdSyntax::redefined(id).is_none()
            && NodeIdSyntax::specialisation_depth(id) == self.depth;
        if !matches!(node, CObject::Primitive(_)) && !is_new {
            return invalid("VSONIN", &path);
        }
        if node.is_excluded() {
            return invalid("VSONPO", &path);
        }
        if node.sibling_order().is_some() {
            return invalid("VSSM", &path);
        }
        for attribute in node.attributes() {
            let path = format!("{path}/{}", attribute.rm_attribute_name());
            if attribute.differential_path().is_some() {
                return invalid("VDIFP", &path);
            }
            for child in attribute.children() {
                self.addition(child, &path)?;
            }
        }
        Ok(())
    }

    /// Lays a tuple over the one with the same members, or adds it: a further
    /// constraint can only narrow.
    fn tuple(
        &self,
        tuples: &mut Vec<CAttributeTuple>,
        tuple: &CAttributeTuple,
        path: &str,
    ) -> Result<(), FlattenError> {
        let members = |tuple: &CAttributeTuple| -> Vec<String> {
            let names = tuple.members().iter();
            names.map(|m| m.rm_attribute_name().to_owned()).collect()
        };
        let wanted = members(tuple);
        let Some(before) = tuples.iter_mut().find(|before| members(before) == wanted) else {
            tuples.push(tuple.clone());
            return Ok(());
        };
        let fit = tuple.tuples().iter().fold(Fit::Narrower, |all, row| {
            let row_fit = before.tuples().iter().fold(Fit::Wider, |any, allowed| {
                let columns = row.members().iter().zip(allowed.members());
                any.or(columns.fold(Fit::Narrower, |so_far, (new, old)| {
                    so_far.and(self.fit(new, old))
                }))
            });
            all.and(row_fit)
        });
        match fit {
            Fit::Narrower => {
                *before = tuple.clone();
                Ok(())
            }
            Fit::Wider => invalid("VTPNC", path),
            Fit::Unknown => unsupported("a tuple that cannot be compared", path),
        }
    }

    fn fit(&self, new: &CPrimitiveObject, old: &CPrimitiveObject) -> Fit {
        narrowing::primitive(
            (new.constraint(), self.child.terminology()),
            (old.constraint(), self.parent.terminology()),
        )
    }

    /// Lays what the child says over one attribute of the parent.
    fn attribute(
        &self,
        parent: &'a CAttribute,
        direct: Option<&'a CAttribute>,
        through: Vec<(Option<&'a str>, Edit<'a>)>,
        path: &str,
    ) -> Result<CAttribute, FlattenError> {
        let mut existence = parent.existence().cloned();
        let mut cardinality = parent.cardinality().cloned();
        if let Some(direct) = direct {
            if direct.is_multiple() && !parent.is_multiple() {
                return invalid("VSAM", path);
            }
            if let Some(stated) = direct.existence() {
                if existence
                    .as_ref()
                    .is_some_and(|before| !stated.narrows(before))
                {
                    return invalid("VSANCE", path);
                }
                existence = Some(stated.clone());
            }
            if let Some(stated) = direct.cardinality() {
                if cardinality
                    .as_ref()
                    .is_some_and(|before| !stated.interval().narrows(before.interval()))
                {
                    return invalid("VSANCC", path);
                }
                cardinality = Some(stated.clone());
            }
        }
        let excluded = existence
            .as_ref()
            .is_some_and(MultiplicityInterval::is_prohibited);
        let build = |children| match cardinality.clone() {
            Some(cardinality) => CAttribute::container(
                parent.rm_attribute_name(),
                existence.clone(),
                cardinality,
                children,
            ),
            None if parent.is_multiple() => {
                CAttribute::multiple(parent.rm_attribute_name(), existence.clone(), children)
            }
            None => CAttribute::single(parent.rm_attribute_name(), existence.clone(), children),
        };
        if excluded {
            return Ok(build(Vec::new())?);
        }
        let changes = changes(parent, direct, through, path)?;
        // The counts are read with the cardinality of the merged attribute.
        let mut owner = build(Vec::new())?;
        let mut merged = build(self.children(parent, &mut owner, changes, path)?)?;
        // A replacement can itself be specialised. The older limit still
        // covers every descendant of the original code.
        merged.exclusive_redefinitions = owner.exclusive_redefinitions;
        for source in [Some(parent), direct].into_iter().flatten() {
            merged
                .exclusive_redefinitions
                .extend(source.exclusive_redefinitions().iter().cloned());
        }
        Ok(merged)
    }

    /// Merges the nodes under one attribute. `owner` is that attribute as merged,
    /// still without them.
    fn children(
        &self,
        parent: &'a CAttribute,
        owner: &mut CAttribute,
        changes: Vec<Change<'a>>,
        path: &str,
    ) -> Result<Vec<CObject>, FlattenError> {
        let before = parent.children();
        let mut placing = Placing {
            beside: vec![Vec::new(); before.len()],
            added: Vec::new(),
            moved: Vec::new(),
        };
        let mut redefining: Vec<Vec<Change<'a>>> = before.iter().map(|_| Vec::new()).collect();
        for change in changes {
            let same = |id: &str| before.iter().position(|node| code(node) == Some(id));
            let node_path = format!("{path}[{}]", change.id);
            let from = same(change.id).or_else(|| {
                same(NodeIdSyntax::redefined(change.id)?)
                    .filter(|_| NodeIdSyntax::specialisation_depth(change.id) == self.depth)
            });
            if let Some(at) = from {
                redefining[at].push(change);
                continue;
            }
            let Some(stated) = change.stated.filter(|_| change.deeper.is_empty()) else {
                return invalid("VDIFP", &node_path);
            };
            if matches!(stated, CObject::Primitive(_)) && !before.is_empty() {
                return invalid("VSONT", &node_path);
            }
            let mut added = stated.clone();
            set_order(&mut added, None);
            self.addition(&added, path)?;
            // Each node under a single-valued attribute is a choice, and one more
            // choice widens unless a class already allowed covers it.
            if !owner.is_multiple() && !before.is_empty() {
                let mut allowed = before
                    .iter()
                    .filter(|node| !node.is_excluded())
                    .map(|node| conforms(stated.rm_type_name(), node.rm_type_name()));
                if !allowed.any(|fits| fits == Some(true)) {
                    return invalid("VSONCT", &node_path);
                }
            }
            placing.place(added, None, change.order);
        }
        for (at, group) in redefining.into_iter().enumerate() {
            let path = format!("{path}[{}]", code(&before[at]).unwrap_or_default());
            self.group(at, parent, owner, group, &mut placing, &path)?;
        }
        placing.finish(path)
    }

    /// Merges every change to one node of the parent, and decides whether that node
    /// stays (ADL 2 §9.5, *When does Cloning Occur?*).
    fn group(
        &self,
        at: usize,
        parent: &'a CAttribute,
        owner: &mut CAttribute,
        group: Vec<Change<'a>>,
        placing: &mut Placing<'a>,
        path: &str,
    ) -> Result<(), FlattenError> {
        let node = &parent.children()[at];
        if group.is_empty() {
            placing.place(node.clone(), Some(at), None);
            return Ok(());
        }
        let id = code(node).unwrap_or_default();
        let allowed = self.count(node, owner)?;
        // The parent's own redefinitions of this node, which its count includes.
        let shares = parent.children().iter().any(|other| {
            code(other).and_then(NodeIdSyntax::redefined) == Some(id) && !other.is_excluded()
        });
        let limits = allowed.lower() > 0 || allowed.upper().is_some();
        let is_filler = |change: &Change<'_>| {
            matches!(
                (node, change.stated),
                (CObject::Slot(_), Some(CObject::ArchetypeRoot(_)))
            )
        };
        let fills = group.iter().any(is_filler);
        let (same, new): (Vec<_>, Vec<_>) = group.into_iter().partition(|change| change.id == id);
        if new.iter().any(Change::is_exclusion) {
            return invalid("VSONPI", path);
        }
        if node.is_excluded() {
            // An ancestor removed it.
            return invalid("VSONCO", path);
        }

        // The node itself, changed or not.
        let mut same = same.into_iter();
        let same = same.next();
        let removed = same.as_ref().is_some_and(Change::is_exclusion);
        let restated = same.as_ref().and_then(Change::occurrences).cloned();
        if shares && restated.is_some() && (limits || !removed) {
            return unsupported(LOST, path);
        }
        let own_order = same.as_ref().and_then(|change| change.order);

        let single = allowed.upper() == Some(1);
        let same = match same {
            Some(change) if new.is_empty() => {
                let mut merged = self.node(node, change, path)?;
                if let Some(stated) = &restated {
                    let count =
                        both(stated, &allowed).filter(|_| !single || stated.narrows(&allowed));
                    if count.is_none() {
                        return invalid("VSONCO", path);
                    }
                    set_occurrences(&mut merged, count);
                }
                placing.place(merged, Some(at), own_order);
                return Ok(());
            }
            other => other,
        };

        let counts: Vec<_> = new
            .iter()
            .map(|change| change.occurrences().unwrap_or(&allowed).clone())
            .collect();
        if single && !counts.iter().all(|count| count.narrows(&allowed)) {
            return invalid("VSONCO", path);
        }
        let sole = same.is_none() && counts.len() == 1 && counts[0].upper() == Some(1);
        let stays = fills
            || match &same {
                Some(_) => !removed,
                None => !(single || sole),
            };
        if (stays && restated.is_some()) || (!stays && shares && limits) {
            return unsupported(LOST, path);
        }
        // Under a single-valued attribute each is a choice, not one of several.
        if owner.is_multiple() {
            if sole && both(&counts[0], &allowed).is_none() {
                return invalid("VSONCO", path);
            }
            // VSONCO: these are alternatives, even in a container. Neither
            // an individual count nor the whole container's cardinality
            // can limit just this family once the parent node is gone.
            if single
                && !stays
                && counts.len() > 1
                && counts
                    .iter()
                    .all(|count| count == &MultiplicityInterval::OPTIONAL)
            {
                owner.exclusive_redefinitions.insert(id.to_owned());
            } else if !sole {
                shared_count(&counts, &allowed, stays, path)?;
            }
        }

        for change in new {
            let (order, stated) = (change.order, change.occurrences().cloned());
            let mut merged = self.node(node, change, path)?;
            if sole && let Some(stated) = &stated {
                set_occurrences(&mut merged, both(stated, &allowed));
            }
            placing.place(merged, Some(at), order);
        }
        match same {
            // It stays, changed, or it is an exclusion, and is kept as one.
            Some(change) => {
                let merged = self.node(node, change, path)?;
                placing.place(merged, Some(at), own_order);
            }
            None if stays => placing.place(node.clone(), Some(at), None),
            None => {}
        }
        Ok(())
    }

    /// How many times a node of the parent may occur. A `use_node` that does not
    /// say takes its target's.
    fn count(
        &self,
        node: &CObject,
        owner: &CAttribute,
    ) -> Result<MultiplicityInterval, FlattenError> {
        if let CObject::Proxy(proxy) = node
            && proxy.use_target_occurrences()
        {
            let (source, target) = proxy_target(self.parent.definition(), proxy)?;
            return Ok(source.effective_occurrences(target.occurrences()));
        }
        Ok(owner.effective_occurrences(node.occurrences()))
    }

    /// Lays one change over one node of the parent: the class, the code, the
    /// occurrences as stated, and everything below.
    fn node(
        &self,
        parent: &'a CObject,
        change: Change<'a>,
        path: &str,
    ) -> Result<CObject, FlattenError> {
        if let Some(stated) = change
            .stated
            .filter(|s| !matches!(s, CObject::Primitive(_)))
        {
            class_conforms(stated.rm_type_name(), parent.rm_type_name(), path)?;
        }
        if change.is_exclusion() {
            // Kept, with nothing below it, so that what it excludes is on record.
            let stated = change
                .stated
                .filter(|s| discriminant(*s) == discriminant(parent));
            let Some(stated) = stated else {
                return invalid("VSONPT", path);
            };
            let mut stub = stated.clone();
            if let CObject::Complex(object) = &mut stub {
                object.attributes.clear();
                object.attribute_tuples.clear();
            }
            set_order(&mut stub, None);
            return Ok(stub);
        }

        let occurrences = change
            .occurrences()
            .or_else(|| parent.occurrences())
            .cloned();
        let id = change.id.to_owned();
        let mut merged = self.laid_over(parent, change, path)?;
        set_order(&mut merged, None);
        set_code(&mut merged, id);
        // A filler's count is its own, and the slot keeps the slot's. One neither
        // states is a `use_node` target's, which the target brought with it.
        let is_filler = matches!(
            (parent, &merged),
            (CObject::Slot(_), CObject::ArchetypeRoot(_))
        );
        if !is_filler && occurrences.is_some() {
            set_occurrences(&mut merged, occurrences);
        }
        Ok(merged)
    }

    /// The part of [`node`](Self::node) that depends on the kinds of the two.
    fn laid_over(
        &self,
        parent: &'a CObject,
        change: Change<'a>,
        path: &str,
    ) -> Result<CObject, FlattenError> {
        Ok(match (parent, change.stated) {
            (CObject::Complex(object), None) => {
                CObject::Complex(self.object(object, None, change.deeper, path)?)
            }
            (CObject::Complex(object), Some(CObject::Complex(stated))) => {
                let mut merged = self.object(object, Some(stated), change.deeper, path)?;
                stated.rm_type_name.clone_into(&mut merged.rm_type_name);
                CObject::Complex(merged)
            }
            // VSONT: a node that says nothing may become one of another kind.
            (CObject::Complex(object), Some(stated))
                if object.attributes().is_empty()
                    && object.attribute_tuples().is_empty()
                    && change.deeper.is_empty()
                    && !matches!(stated, CObject::Primitive(_)) =>
            {
                stated.clone()
            }
            (CObject::Proxy(proxy), Some(CObject::Proxy(stated))) => {
                // VSUNT permits a proxy to redefine a proxy. We cannot
                // prove that redirecting one preserves the old constraints.
                if proxy.target_path() != stated.target_path() {
                    return unsupported("a use_node redirected to another target", path);
                }
                if change.deeper.is_empty() {
                    return Ok(CObject::Proxy(stated.clone()));
                }
                let (owner, target) = proxy_target(self.parent.definition(), proxy)?;
                let mut merged = self.object(target, None, change.deeper, path)?;
                if conforms(target.rm_type_name(), stated.rm_type_name()) != Some(true) {
                    class_conforms(stated.rm_type_name(), target.rm_type_name(), path)?;
                    stated.rm_type_name().clone_into(&mut merged.rm_type_name);
                }
                if merged.occurrences.is_none() && owner.cardinality().is_some() {
                    merged.occurrences = Some(owner.effective_occurrences(None));
                }
                CObject::Complex(merged)
            }
            (CObject::Proxy(proxy), None | Some(CObject::Complex(_))) => {
                let (owner, target) = proxy_target(self.parent.definition(), proxy)?;
                let stated = match change.stated {
                    Some(CObject::Complex(stated)) => Some(stated),
                    _ => None,
                };
                let mut merged = self.object(target, stated, change.deeper, path)?;
                if let Some(stated) = stated {
                    class_conforms(stated.rm_type_name(), target.rm_type_name(), path)?;
                    stated.rm_type_name().clone_into(&mut merged.rm_type_name);
                }
                // Once written out, the object has a different owner. Do
                // not lose an upper bound supplied by the target's container.
                if merged.occurrences.is_none() && owner.cardinality().is_some() {
                    merged.occurrences = Some(owner.effective_occurrences(None));
                }
                CObject::Complex(merged)
            }
            (CObject::Slot(slot), Some(CObject::Slot(stated))) => {
                CObject::Slot(narrowed_slot(slot, stated, path)?)
            }
            (CObject::Slot(slot), Some(CObject::ArchetypeRoot(root))) => {
                if slot.is_closed() {
                    return invalid("VDSSP", path);
                }
                match slot::refusal(slot, root.archetype_ref()) {
                    Ok(None) => {}
                    Ok(Some(_)) => return invalid("VARXS", path),
                    Err(why) => return unsupported(why, path),
                }
                CObject::ArchetypeRoot(root.clone())
            }
            (CObject::ArchetypeRoot(root), Some(CObject::ArchetypeRoot(stated)))
                if root.archetype_ref() == stated.archetype_ref() =>
            {
                CObject::ArchetypeRoot(stated.clone())
            }
            (CObject::ArchetypeRoot(_), None | Some(CObject::ArchetypeRoot(_))) => {
                return unsupported("a change to an archetype used by name", path);
            }
            (CObject::Primitive(old), Some(CObject::Primitive(new))) => match self.fit(new, old) {
                Fit::Narrower => CObject::Primitive(new.clone()),
                Fit::Wider => return invalid("VPOV", path),
                Fit::Unknown => return unsupported("values that cannot be compared", path),
            },
            _ => {
                return invalid(
                    if change.stated.is_some() {
                        "VSONT"
                    } else {
                        "VDIFP"
                    },
                    path,
                );
            }
        })
    }
}

fn narrowed_slot(
    slot: &ArchetypeSlot,
    stated: &ArchetypeSlot,
    path: &str,
) -> Result<ArchetypeSlot, FlattenError> {
    if slot.node_id() != stated.node_id() {
        return invalid("VDSSID", path);
    }
    if slot.is_closed() {
        return invalid("VDSSP", path);
    }
    let mut merged = stated.clone();
    if stated.any_allowed() {
        merged.includes = slot.includes().to_vec();
        merged.excludes = slot.excludes().to_vec();
    } else if !slot.any_allowed()
        && (slot.includes(), slot.excludes()) != (stated.includes(), stated.excludes())
    {
        return unsupported("a slot whose assertions change", path);
    }
    Ok(merged)
}

/// Gathers what the child says of each node under one attribute, those it writes
/// there and those its paths go through.
fn changes<'a>(
    parent: &'a CAttribute,
    direct: Option<&'a CAttribute>,
    through: Vec<(Option<&'a str>, Edit<'a>)>,
    path: &str,
) -> Result<Vec<Change<'a>>, FlattenError> {
    let mut changes: Vec<Change<'a>> = Vec::new();
    let mut order = None;
    for node in direct.map_or(&[][..], CAttribute::children) {
        let Some(id) = code(node) else {
            return unsupported("a node with no code", path);
        };
        if changes.iter().any(|change| change.id == id) {
            return invalid("VCOSU", &format!("{path}[{id}]"));
        }
        order = node.sibling_order().or(order);
        changes.push(Change {
            id,
            stated: Some(node),
            order,
            deeper: Vec::new(),
        });
    }
    for (id, edit) in through {
        let at = match id {
            Some(id) => changes.iter().position(|change| change.id == id),
            // A step with no code means the only node there, as redefined if so.
            None => match parent.children() {
                [only] => {
                    let only = code(only).unwrap_or_default();
                    changes
                        .iter()
                        .position(|change| NodeIdSyntax::is_or_redefines(change.id, only))
                }
                _ => return invalid("VDIFP", path),
            },
        };
        if let Some(at) = at {
            changes[at].deeper.push(edit);
            continue;
        }
        let Some(id) = id.or_else(|| parent.children().first().and_then(code)) else {
            return invalid("VDIFP", path);
        };
        changes.push(Change {
            id,
            stated: None,
            order: None,
            deeper: vec![edit],
        });
    }
    Ok(changes)
}

fn set_order(node: &mut CObject, order: Option<SiblingOrder>) {
    match node {
        CObject::Complex(o) => o.sibling_order = order,
        CObject::Primitive(o) => o.sibling_order = order,
        CObject::Slot(o) => o.sibling_order = order,
        CObject::ArchetypeRoot(o) => o.sibling_order = order,
        CObject::Proxy(o) => o.sibling_order = order,
    }
}

fn set_code(node: &mut CObject, id: String) {
    match node {
        CObject::Complex(o) => o.node_id = Some(id),
        CObject::Primitive(o) => o.node_id = Some(id),
        CObject::Slot(o) => o.node_id = id,
        CObject::ArchetypeRoot(o) => o.node_id = Some(id),
        CObject::Proxy(o) => o.node_id = Some(id),
    }
}

fn set_occurrences(node: &mut CObject, occurrences: Option<MultiplicityInterval>) {
    match node {
        CObject::Complex(o) => o.occurrences = occurrences,
        CObject::Primitive(o) => o.occurrences = occurrences,
        CObject::Slot(o) => o.occurrences = occurrences,
        CObject::ArchetypeRoot(o) => o.occurrences = occurrences,
        CObject::Proxy(o) => o.occurrences = occurrences,
    }
}
