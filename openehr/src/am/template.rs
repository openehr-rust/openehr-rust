//! Operational Templates (OPT2) and template expansion (`K15.14`, `K15.15`,
//! `K15.17`, `K15.51`).
//!
//! [`expand_template`] turns a template [`Archetype`] and an
//! [`ArchetypeRepository`] into a self-contained [`OperationalTemplate`]:
//!
//! 1. Flattens the template with its full specialisation lineage via
//!    [`flatten_with_repository`], enforcing narrowing conformance (`K15.17`).
//! 2. Expands internal `use_node` (`C_COMPLEX_OBJECT_PROXY`) references inline.
//! 3. Empties what is prohibited — attributes with `existence matches {0}` and
//!    objects with `occurrences matches {0}` — and removes `sibling_order`
//!    markers. See below for why the prohibition itself stays.
//! 4. Resolves every `C_ARCHETYPE_ROOT` slot filler through the repository,
//!    flattening and expanding each filler recursively, embedding its constraint
//!    tree under the `C_ARCHETYPE_ROOT`, and gathering its flattened
//!    [`ArchetypeTerminology`] into `component_terminologies`.
//!
//! # A departure from OPT2: what is prohibited stays
//!
//! OPT2 §3.3 removes deleted nodes and closed slots. Validation reads an
//! attribute no constraint mentions as unconstrained, and one with no children
//! as open to any value (`A-176`), so a template with its prohibitions removed
//! passes the records they were written to refuse (`A-190`). They are kept, with
//! nothing beneath them. A tool that writes OPT2 for others to read has to remove
//! them, and to say what that loses.
//!
//! The resulting [`OperationalTemplate`] serialises losslessly as JSON
//! (`K15.15`) and validates records offline via
//! [`crate::am::validate_against_opt`] (`K15.23`).

use crate::am::archetype::Archetype;
use crate::am::constraint::{CAttribute, CComplexObject, CComplexObjectProxy, CObject};
use crate::am::expansion::Expansion;
use crate::am::flatten::proxy_target;
use crate::am::lineage::{LineageError, flatten_with_repository, retrieve};
use crate::am::multiplicity::MultiplicityInterval;
use crate::am::repository::ArchetypeRepository;
use crate::am::rm_classes::rm_class_conforms_to;
use crate::am::terminology::ArchetypeTerminology;
use crate::am::validate::RepositoryOptions;
use core::fmt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A flattened, self-contained operational template (OPT2, `K15.15`, `K15.51`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationalTemplate {
    archetype: Archetype,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    component_terminologies: BTreeMap<String, ArchetypeTerminology>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unverified_provenance: Vec<String>,
}

impl OperationalTemplate {
    /// Builds an operational template from an already-flat archetype and its
    /// component terminologies.
    #[must_use]
    pub const fn new(
        archetype: Archetype,
        component_terminologies: BTreeMap<String, ArchetypeTerminology>,
    ) -> Self {
        Self {
            archetype,
            component_terminologies,
            unverified_provenance: Vec::new(),
        }
    }

    /// The flattened operational template archetype.
    #[must_use]
    pub const fn archetype(&self) -> &Archetype {
        &self.archetype
    }

    /// The flattened terminologies of every embedded `C_ARCHETYPE_ROOT` filler,
    /// keyed by full archetype identifier.
    #[must_use]
    pub const fn component_terminologies(&self) -> &BTreeMap<String, ArchetypeTerminology> {
        &self.component_terminologies
    }

    /// Looks up the embedded terminology for a single component archetype.
    #[must_use]
    pub fn component_terminology(&self, archetype_id: &str) -> Option<&ArchetypeTerminology> {
        self.component_terminologies.get(archetype_id)
    }

    /// Identifiers of ancestors or fillers used whose provenance was not
    /// established, because the caller opted in (`K15.26`).
    #[must_use]
    pub fn unverified_provenance(&self) -> &[String] {
        &self.unverified_provenance
    }
}

/// Why template expansion failed (`K15.14`, `K15.17`, `K15.51`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TemplateError {
    /// Flattening the template or a filler failed, or retrieval failed.
    Lineage(LineageError),
    /// A `C_ARCHETYPE_ROOT` filler cycle was encountered.
    Cycle {
        /// The archetype identifier that forms the cycle.
        archetype_id: String,
        /// The archetype path where the cycle was detected.
        path: String,
    },
    /// A resolved filler's RM class does not conform to the slot root's class.
    TypeMismatch {
        /// The RM class required by the `C_ARCHETYPE_ROOT`.
        expected: String,
        /// The RM class declared by the resolved filler.
        found: String,
        /// The archetype path to the `C_ARCHETYPE_ROOT`.
        path: String,
    },
    /// A valid or unimplemented construct that cannot be faithfully embedded
    /// without losing constraints.
    Unsupported {
        /// Why expansion refused this construct.
        reason: &'static str,
        /// The archetype path where it occurred.
        path: String,
    },
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lineage(error) => write!(f, "{error}"),
            Self::Cycle { archetype_id, path } => {
                write!(f, "cyclic slot filler `{archetype_id}` at {path}")
            }
            Self::TypeMismatch {
                expected,
                found,
                path,
            } => write!(
                f,
                "filler RM type `{found}` does not conform to `{expected}` at {path}"
            ),
            Self::Unsupported { reason, path } => {
                write!(f, "not supported in OPT2 expansion: {reason} at {path}")
            }
        }
    }
}

impl core::error::Error for TemplateError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Lineage(error) => Some(error),
            _ => None,
        }
    }
}

impl From<LineageError> for TemplateError {
    fn from(error: LineageError) -> Self {
        Self::Lineage(error)
    }
}

/// Expands `template` against `repository` into a self-contained
/// [`OperationalTemplate`] (`K15.14`, `K15.15`, `K15.17`, `K15.51`).
///
/// # Errors
///
/// Returns [`TemplateError`] if:
/// - the template or any filler fails lineage flattening (including narrowing
///   violations under `K15.17`, missing ancestors under `K15.12`, or
///   unestablished provenance under `K15.26`);
/// - a `use_node` proxy cannot be resolved or forms a cycle;
/// - a `C_ARCHETYPE_ROOT` filler forms a cycle, has a non-conforming RM class,
///   or carries rules, root `attribute_tuples`, or inline overlays that would
///   otherwise be lost.
pub fn expand_template(
    template: &Archetype,
    repository: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> Result<OperationalTemplate, TemplateError> {
    let mut ctx = ExpandCtx {
        repository,
        options,
        component_terminologies: BTreeMap::new(),
        unverified_provenance: Vec::new(),
        active_fillers: vec![template.archetype_id().to_string()],
        size: Expansion::default(),
    };
    let flattened = flatten_with_repository(template, repository, options)?;
    for id in flattened.unverified_provenance() {
        ctx.record_unverified(id);
    }
    let flat_archetype = flattened.into_archetype();
    let definition = expand_definition(flat_archetype.definition(), "", 1, &mut ctx)?;
    Ok(OperationalTemplate {
        archetype: flat_archetype.into_operational_form(definition),
        component_terminologies: ctx.component_terminologies,
        unverified_provenance: ctx.unverified_provenance,
    })
}

struct ExpandCtx<'a> {
    repository: &'a dyn ArchetypeRepository,
    options: RepositoryOptions,
    component_terminologies: BTreeMap<String, ArchetypeTerminology>,
    unverified_provenance: Vec<String>,
    active_fillers: Vec<String>,
    size: Expansion,
}

impl ExpandCtx<'_> {
    fn record_unverified(&mut self, id: &str) {
        if !self.unverified_provenance.iter().any(|seen| seen == id) {
            self.unverified_provenance.push(id.to_owned());
        }
    }
}

fn expand_definition(
    root: &CComplexObject,
    base_path: &str,
    depth: usize,
    ctx: &mut ExpandCtx<'_>,
) -> Result<CComplexObject, TemplateError> {
    let mut out = root.clone();
    out.sibling_order = None;
    let mut proxies = Proxies {
        root,
        active: Vec::new(),
        size: &mut ctx.size,
    };
    proxies.expand(&mut out.attributes, base_path, depth)?;
    expand_fillers(&mut out.attributes, base_path, depth, ctx)?;
    Ok(out)
}

/// Writes each `use_node` of one definition out as what it refers to.
struct Proxies<'a> {
    root: &'a CComplexObject,
    /// The targets being written, to refuse a cycle.
    active: Vec<*const CComplexObject>,
    size: &'a mut Expansion,
}

impl Proxies<'_> {
    fn expand(
        &mut self,
        attributes: &mut [CAttribute],
        path: &str,
        depth: usize,
    ) -> Result<(), TemplateError> {
        for attribute in attributes {
            if attribute
                .existence()
                .is_some_and(MultiplicityInterval::is_prohibited)
            {
                attribute.children.clear();
                continue;
            }
            let attr_path = format!("{path}/{}", attribute.rm_attribute_name());
            for child in &mut attribute.children {
                self.size
                    .admit(depth)
                    .map_err(|reason| TemplateError::Unsupported {
                        reason,
                        path: attr_path.clone(),
                    })?;
                clear_sibling_order(child);
                if child.is_excluded() {
                    empty_excluded(child);
                    continue;
                }
                match child {
                    CObject::Complex(object) => {
                        let child_path = node_path(&attr_path, object.node_id());
                        self.expand(&mut object.attributes, &child_path, depth + 1)?;
                    }
                    CObject::Proxy(proxy) => {
                        let child_path = node_path(&attr_path, proxy.node_id());
                        let expanded = self.write_out(proxy, &child_path, depth)?;
                        *child = CObject::Complex(expanded);
                        // The target's own count may be the one that excludes it.
                        if child.is_excluded() {
                            empty_excluded(child);
                        }
                    }
                    CObject::Primitive(_) | CObject::Slot(_) | CObject::ArchetypeRoot(_) => {}
                }
            }
        }
        Ok(())
    }

    fn write_out(
        &mut self,
        proxy: &CComplexObjectProxy,
        path: &str,
        depth: usize,
    ) -> Result<CComplexObject, TemplateError> {
        let (owner, target) =
            proxy_target(self.root, proxy).map_err(|_| TemplateError::Unsupported {
                reason: "unresolvable use_node proxy target",
                path: path.to_owned(),
            })?;
        let key = core::ptr::from_ref(target);
        if self.active.contains(&key) {
            return Err(TemplateError::Unsupported {
                reason: "cyclic use_node proxy reference",
                path: path.to_owned(),
            });
        }
        self.active.push(key);
        let mut copy = target.clone();
        copy.node_id.clone_from(&proxy.node_id);
        // With no count of its own the reference has its target's, and that depends
        // on the container the target is in, which the copy is no longer under
        // (`K15.32`).
        if proxy.occurrences.is_some() {
            copy.occurrences.clone_from(&proxy.occurrences);
        } else if target.occurrences.is_some() || owner.cardinality().is_some() {
            copy.occurrences = Some(owner.effective_occurrences(target.occurrences()));
        }
        copy.sibling_order = None;
        self.expand(&mut copy.attributes, path, depth + 1)?;
        self.active.pop();
        Ok(copy)
    }
}

/// Leaves of an excluded node only that it is excluded. What it would have held,
/// or referred to, constrains nothing.
fn empty_excluded(child: &mut CObject) {
    match child {
        CObject::Complex(object) => {
            object.attributes.clear();
            object.attribute_tuples.clear();
        }
        CObject::Proxy(proxy) => {
            *child = CObject::Complex(CComplexObject {
                rm_type_name: proxy.rm_type_name().to_owned(),
                node_id: proxy.node_id.clone(),
                occurrences: proxy.occurrences.clone(),
                attributes: Vec::new(),
                attribute_tuples: Vec::new(),
                sibling_order: None,
            });
        }
        CObject::ArchetypeRoot(root) => root.attributes.clear(),
        CObject::Primitive(_) | CObject::Slot(_) => {}
    }
}

/// The nodes are in their order already, and a template has no parent to place
/// them among (OPT2 §3.3).
fn clear_sibling_order(child: &mut CObject) {
    let order = match child {
        CObject::Complex(object) => &mut object.sibling_order,
        CObject::Primitive(primitive) => &mut primitive.sibling_order,
        CObject::Slot(slot) => &mut slot.sibling_order,
        CObject::ArchetypeRoot(root) => &mut root.sibling_order,
        CObject::Proxy(proxy) => &mut proxy.sibling_order,
    };
    *order = None;
}

fn expand_fillers(
    attributes: &mut [CAttribute],
    path: &str,
    depth: usize,
    ctx: &mut ExpandCtx<'_>,
) -> Result<(), TemplateError> {
    for attribute in attributes {
        let attr_path = format!("{path}/{}", attribute.rm_attribute_name());
        for child in &mut attribute.children {
            match child {
                CObject::Complex(object) => {
                    let child_path = node_path(&attr_path, object.node_id());
                    expand_fillers(&mut object.attributes, &child_path, depth + 1, ctx)?;
                }
                // Nothing may fill it, so what would have filled it is not needed.
                CObject::ArchetypeRoot(root)
                    if root
                        .occurrences()
                        .is_some_and(MultiplicityInterval::is_prohibited) => {}
                CObject::ArchetypeRoot(root) => {
                    let child_path = node_path(&attr_path, root.node_id());
                    if !root.attributes.is_empty() {
                        return Err(TemplateError::Unsupported {
                            reason: "inline attribute overlays on C_ARCHETYPE_ROOT",
                            path: child_path,
                        });
                    }
                    let resolved = retrieve(root.archetype_ref(), ctx.repository, ctx.options)?;
                    if resolved.provenance().is_none() {
                        ctx.record_unverified(&resolved.archetype().archetype_id().to_string());
                    }
                    let flattened =
                        flatten_with_repository(resolved.archetype(), ctx.repository, ctx.options)?;
                    for id in flattened.unverified_provenance() {
                        ctx.record_unverified(id);
                    }
                    let filler = flattened.into_archetype();
                    let filler_id = filler.archetype_id().to_string();
                    if ctx.active_fillers.iter().any(|seen| seen == &filler_id) {
                        return Err(TemplateError::Cycle {
                            archetype_id: filler_id,
                            path: child_path,
                        });
                    }
                    if !rm_class_conforms_to(filler.rm_type_name(), root.rm_type_name()) {
                        return Err(TemplateError::TypeMismatch {
                            expected: root.rm_type_name().to_owned(),
                            found: filler.rm_type_name().to_owned(),
                            path: child_path,
                        });
                    }
                    if !filler.rules().is_empty() {
                        return Err(TemplateError::Unsupported {
                            reason: "filler archetype carries rules",
                            path: child_path,
                        });
                    }
                    if !filler.definition().attribute_tuples().is_empty() {
                        return Err(TemplateError::Unsupported {
                            reason: "filler archetype carries root attribute_tuples",
                            path: child_path,
                        });
                    }
                    ctx.active_fillers.push(filler_id.clone());
                    let expanded =
                        expand_definition(filler.definition(), &child_path, depth + 1, ctx)?;
                    ctx.active_fillers.pop();
                    root.archetype_ref.clone_from(&filler_id);
                    // The slot may name a parent of the filler's class. What is
                    // written out here is the filler, so its class is.
                    filler.rm_type_name().clone_into(&mut root.rm_type_name);
                    root.attributes = expanded.attributes;
                    ctx.component_terminologies
                        .insert(filler_id, filler.terminology().clone());
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn node_path(attr_path: &str, node_id: Option<&str>) -> String {
    match node_id {
        Some(id) => format!("{attr_path}[{id}]"),
        None => attr_path.to_owned(),
    }
}
