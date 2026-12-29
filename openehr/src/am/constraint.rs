//! The constraint tree: `C_OBJECT`, `C_ATTRIBUTE`, and the primitive
//! constraints beneath them.
//!
//! An archetype's `definition` is a tree that alternates between objects and
//! attributes: a `C_COMPLEX_OBJECT` constrains an RM class, its `C_ATTRIBUTE`s
//! constrain that class's attributes, and each attribute's children constrain
//! what may appear there. This module is that tree and nothing else — building
//! it from a complete ADL file is `K15.5`. [`crate::am::validate_against_archetype`]
//! checks a record against the tree without expanding a template (`K15.18`).
//!
//! # Node identifiers, and the two syntaxes
//!
//! ADL 2 identifies nodes with `id`-codes (`id1`, `id1.1`), and ADL 1.4 uses
//! `at`-codes (`at0000`, `at0001`). Both appear in the published corpus, and a
//! 1.4 archetype converted to AOM2 keeps codes that a reader will recognise, so
//! this module accepts either spelling and records which one it saw. It does
//! **not** rewrite one into the other: a code is how a clinician's tooling,
//! their queries, and the stored data all refer to the node, and silently
//! renumbering it would change the meaning of records already written
//! (`K15.8`).

use crate::base::{Date, DateTime, Duration, Interval, Real, Time};
use crate::error::ParseError;
use crate::{am::Cardinality, am::MultiplicityInterval};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Whether a node identifier is well formed, and which syntax it is written in.
///
/// ```
/// use openehr::am::NodeIdSyntax;
///
/// assert_eq!(NodeIdSyntax::of("id1.1"), Some(NodeIdSyntax::Adl2));
/// assert_eq!(NodeIdSyntax::of("at0004"), Some(NodeIdSyntax::Adl14));
/// assert_eq!(NodeIdSyntax::of("ac0001"), Some(NodeIdSyntax::Adl14));
/// assert_eq!(NodeIdSyntax::of("banana"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeIdSyntax {
    /// `id`-, `at`- or `ac`-codes as ADL 2 spells them: `id1`, `id1.1`, `at2`.
    Adl2,
    /// The zero-padded `at0000` / `ac0001` forms of ADL 1.4.
    Adl14,
}

impl NodeIdSyntax {
    /// Classifies a node identifier, or reports that it is not one.
    ///
    /// The distinction is by zero padding, which is how the two corpora
    /// actually differ in practice: ADL 1.4 writes four padded digits, ADL 2
    /// writes an unpadded number with optional specialisation segments.
    #[must_use]
    pub fn of(code: &str) -> Option<Self> {
        let digits = code
            .strip_prefix("id")
            .or_else(|| code.strip_prefix("at"))
            .or_else(|| code.strip_prefix("ac"))?;
        if digits.is_empty() {
            return None;
        }
        let mut segments = digits.split('.');
        let first = segments.next()?;
        if !first.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        for segment in segments {
            if segment.is_empty() || !segment.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
        }
        // `at0004` — four digits, leading zero — is 1.4's spelling. `id1` and
        // `at2` are ADL 2's. `at0` alone is ambiguous and read as ADL 2, which
        // is the syntax that would have written it deliberately.
        if first.len() > 1 && first.starts_with('0') {
            Some(Self::Adl14)
        } else {
            Some(Self::Adl2)
        }
    }

    /// How deep in a specialisation hierarchy the code sits: `id1` is 0,
    /// `id1.1` is 1.
    ///
    /// AOM2's `VATCD` requires a code's specialisation depth not to exceed the
    /// archetype's own, which is a check that needs this number.
    #[must_use]
    pub fn specialisation_depth(code: &str) -> usize {
        code.matches('.').count()
    }

    /// The code `code` redefines, or `None` where it redefines none: a code of an
    /// archetype that specialises nothing, or one a specialised archetype adds.
    ///
    /// A redefinition may skip levels, which it writes as `0`: `id2.0.1`
    /// redefines `id2`, two levels down.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::NodeIdSyntax;
    ///
    /// assert_eq!(NodeIdSyntax::redefined("id4.1"), Some("id4"));
    /// assert_eq!(NodeIdSyntax::redefined("id4.1.2"), Some("id4.1"));
    /// assert_eq!(NodeIdSyntax::redefined("id4.0.2"), Some("id4"));
    /// // Added at the first level, and at the second.
    /// assert_eq!(NodeIdSyntax::redefined("id0.7"), None);
    /// assert_eq!(NodeIdSyntax::redefined("id0.0.7"), None);
    /// ```
    #[must_use]
    pub fn redefined(code: &str) -> Option<&str> {
        let (mut parent, _) = code.rsplit_once('.')?;
        while let Some(shorter) = parent.strip_suffix(".0") {
            parent = shorter;
        }
        (!matches!(parent, "id0" | "at0" | "ac0")).then_some(parent)
    }

    /// Whether `code` is `ancestor`, or redefines it at any distance.
    pub(super) fn is_or_redefines(code: &str, ancestor: &str) -> bool {
        std::iter::successors(Some(code), |id| Self::redefined(id)).any(|id| id == ancestor)
    }
}

/// Where a node goes among those its parent archetype defines: `SIBLING_ORDER`.
///
/// A specialised archetype lists only what it adds or redefines, so its own order
/// cannot say where a new node goes. `before [id3]` and `after [id3]` do.
///
/// It places nodes in the flattened archetype. It says nothing about the order of
/// members in a record, so `am::validate` does not read it (`K15.40`).
///
/// ```
/// use openehr::am::SiblingOrder;
///
/// let order = SiblingOrder::after("id26")?;
/// assert_eq!(order.sibling_node_id(), "id26");
/// assert!(order.is_after() && !order.is_before());
/// assert!(SiblingOrder::before("Severity").is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiblingOrder {
    is_before: bool,
    sibling_node_id: String,
}

impl SiblingOrder {
    fn new(is_before: bool, sibling_node_id: String) -> Result<Self, ParseError> {
        if NodeIdSyntax::of(&sibling_node_id).is_none() {
            return Err(ParseError::new(
                "SIBLING_ORDER",
                "malformed node identifier",
                &sibling_node_id,
            ));
        }
        Ok(Self {
            is_before,
            sibling_node_id,
        })
    }

    /// The node goes before the sibling with this identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the text is not a node identifier.
    pub fn before(sibling_node_id: impl Into<String>) -> Result<Self, ParseError> {
        Self::new(true, sibling_node_id.into())
    }

    /// The node goes after the sibling with this identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the text is not a node identifier.
    pub fn after(sibling_node_id: impl Into<String>) -> Result<Self, ParseError> {
        Self::new(false, sibling_node_id.into())
    }

    /// Whether the node goes before the sibling.
    #[must_use]
    pub const fn is_before(&self) -> bool {
        self.is_before
    }

    /// Whether the node goes after the sibling.
    #[must_use]
    pub const fn is_after(&self) -> bool {
        !self.is_before
    }

    /// The identifier of the sibling.
    #[must_use]
    pub fn sibling_node_id(&self) -> &str {
        &self.sibling_node_id
    }
}

/// A constraint on one attribute of an RM class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CAttribute {
    rm_attribute_name: String,
    /// `None` is AOM2's `Void`: the Reference Model decides (`K15.38`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    existence: Option<MultiplicityInterval>,
    /// The stated size limit of a container. A container need not state one.
    cardinality: Option<Cardinality>,
    /// `C_ATTRIBUTE.is_multiple`, for a container that states no `cardinality`
    /// (`K15.39`). Read through [`is_multiple`](Self::is_multiple), which also
    /// answers for one that does.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    is_multiple: bool,
    pub(super) children: Vec<CObject>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) exclusive_redefinitions: BTreeSet<String>,
    /// `C_ATTRIBUTE.differential_path`: "Path to the parent object of this
    /// attribute (i.e. doesn't include the name of this attribute). Used
    /// only for attributes in differential form, specialised archetypes"
    /// (`org.openehr.am.aom2.c_attribute.adoc`). `None` for an attribute
    /// written directly under its owning object — every attribute this
    /// crate built before `A-70`. Walking to the
    /// object it names needs the parent ([`flatten`](crate::am::flatten())), so
    /// `am::validate` reports
    /// an attribute carrying one *unchecked* rather than reading
    /// `rm_attribute_name` under the wrong object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) differential_path: Option<String>,
}

impl CAttribute {
    /// The shared part of [`single`](Self::single) and
    /// [`container`](Self::container): the name check and the struct, with no
    /// cardinality and neither's own occurrences rule applied yet. Kept
    /// private and separate from `single` specifically so that `container`
    /// does not go through `single`'s `VACSO` check — a check that belongs
    /// only to single-valued attributes, and would wrongly refuse a
    /// container's own children (which legitimately may occur more than
    /// once) if `container` built on `single` directly.
    fn new_raw(
        rm_attribute_name: impl Into<String>,
        existence: Option<MultiplicityInterval>,
        children: Vec<CObject>,
    ) -> Result<Self, ParseError> {
        let rm_attribute_name = rm_attribute_name.into();
        if rm_attribute_name.is_empty() {
            return Err(ParseError::invariant("C_ATTRIBUTE", "empty attribute name"));
        }
        Ok(Self {
            rm_attribute_name,
            existence,
            cardinality: None,
            is_multiple: false,
            children,
            exclusive_redefinitions: BTreeSet::new(),
            differential_path: None,
        })
    }

    /// Builds a single-valued attribute constraint.
    ///
    /// `existence` takes a [`MultiplicityInterval`], or an `Option` of one:
    /// `None` when the archetype states none, which leaves it to the Reference
    /// Model (`K15.38`).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the attribute name is empty, or if a child's
    /// occurrences has a finite upper bound greater than `1` (`VACSO`): a
    /// single-valued attribute holds at most one object, so a child declaring
    /// it may occur more than once is a constraint this attribute shape
    /// cannot satisfy. A child with no occurrences stated at all is not
    /// checked here: for every node but a [`CComplexObjectProxy`] its
    /// effective occurrences are inferred *from this attribute*
    /// ([`CObject::effective_occurrences`], `K15.32`) — `0..1` under a
    /// single-valued one — so it conforms by construction; for a proxy the
    /// effective upper bound depends on a target this crate does not
    /// resolve, so `VACSO` cannot be decided from the artefact alone, and
    /// is not enforced rather than guessed at.
    ///
    /// # Examples
    ///
    /// Through [`crate::am::parse_definition`], which uses this constructor for an
    /// attribute that is not a container (`K15.39`):
    ///
    /// ```
    /// use openehr::am::parse_definition;
    ///
    /// let element = |occurrences: &str| {
    ///     parse_definition(&format!(
    ///         "ELEMENT[id1] matches {{ value matches {{ DV_TEXT[id2] {occurrences} }} }}"
    ///     ))
    /// };
    /// assert!(element("").is_ok());
    /// assert!(element("occurrences matches {0..1}").is_ok());
    /// // `value` holds one data value; a child allowed twice cannot fit (`VACSO`).
    /// let twice = element("occurrences matches {0..2}").unwrap_err().to_string();
    /// assert!(twice.contains("upper bound exceeds 1"), "{twice}");
    /// ```
    pub fn single(
        rm_attribute_name: impl Into<String>,
        existence: impl Into<Option<MultiplicityInterval>>,
        children: Vec<CObject>,
    ) -> Result<Self, ParseError> {
        let attribute = Self::new_raw(rm_attribute_name, existence.into(), children)?;
        if attribute.children.iter().any(|child| {
            child
                .occurrences()
                .is_some_and(|o| o.upper().is_some_and(|upper| upper > 1))
        }) {
            return Err(ParseError::invariant(
                "C_ATTRIBUTE",
                "a single-valued attribute's child occurrences upper bound exceeds 1",
            ));
        }
        Ok(attribute)
    }

    /// Builds a constraint on a container whose `cardinality` the archetype does
    /// not state. The Reference Model makes it a container (`K15.39`), and nothing
    /// limits how many members it holds. `existence` is as in [`Self::single`].
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the attribute name is empty.
    ///
    /// # Examples
    ///
    /// [`crate::am::parse_definition`] uses it for an attribute openEHR's model
    /// makes a container:
    ///
    /// ```
    /// use openehr::am::parse_definition;
    ///
    /// let cluster = parse_definition(
    ///     "CLUSTER[id1] matches { items matches { ELEMENT[id2] occurrences matches {0..3} } }",
    /// )?;
    /// let items = &cluster.attributes()[0];
    /// assert!(items.is_multiple());
    /// assert!(items.cardinality().is_none());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn multiple(
        rm_attribute_name: impl Into<String>,
        existence: impl Into<Option<MultiplicityInterval>>,
        children: Vec<CObject>,
    ) -> Result<Self, ParseError> {
        let mut attribute = Self::new_raw(rm_attribute_name, existence.into(), children)?;
        attribute.is_multiple = true;
        Ok(attribute)
    }

    /// Builds a container attribute constraint. `existence` is as in
    /// [`Self::single`].
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the attribute name is empty, if the
    /// cardinality cannot hold the occurrences its children require — a
    /// cardinality of `0..1` under which two children are each `1..1` is a
    /// constraint nothing satisfies, and AOM2 states that agreement as a
    /// validity condition rather than leaving it to a runtime to discover —
    /// or if a child's occurrences has a finite upper bound greater than the
    /// cardinality's own finite upper bound (`VACMCU`): a cardinality of
    /// `0..2` cannot hold a single child declared `0..10`, independent of
    /// how many children there are or what their lower bounds sum to. A
    /// child with no occurrences stated at all contributes AOM2's own
    /// stated default for that case to `required`'s sum: "If local
    /// `occurrences` not set, always assume 0 as the lower bound"
    /// (`org.openehr.am.aom2.c_object.adoc`'s `effective_occurrences()`),
    /// and is excluded from the `VACMCU` check: its inferred upper bound
    /// *is* this cardinality's upper bound ([`CObject::effective_occurrences`],
    /// `K15.32`), so it conforms by construction — or, for a
    /// [`CComplexObjectProxy`], depends on a target this crate does not
    /// resolve, the same reason [`Self::single`] gives.
    ///
    /// # Examples
    ///
    /// Each refusal through [`crate::am::parse_definition`], which builds
    /// container attributes with this constructor:
    ///
    /// ```
    /// use openehr::am::parse_definition;
    ///
    /// let cluster = |items: &str| {
    ///     parse_definition(&format!(
    ///         "CLUSTER[id1] matches {{ items cardinality matches {{{items}}} }}"
    ///     ))
    /// };
    ///
    /// // Room for two children that are each required once.
    /// assert!(cluster(
    ///     "0..2; unordered} matches {
    ///         ELEMENT[id2] occurrences matches {1}
    ///         ELEMENT[id3] occurrences matches {1}"
    /// )
    /// .is_ok());
    /// // Room for one: nothing satisfies it.
    /// assert!(cluster(
    ///     "0..1; unordered} matches {
    ///         ELEMENT[id2] occurrences matches {1}
    ///         ELEMENT[id3] occurrences matches {1}"
    /// )
    /// .is_err_and(|e| e.to_string().contains("more occurrences than the cardinality permits")));
    /// // A child allowed ten times under a cardinality of two (`VACMCU`).
    /// assert!(
    ///     cluster("0..2; unordered} matches { ELEMENT[id2] occurrences matches {0..10}")
    ///         .is_err_and(|e| e.to_string().contains("exceeds the cardinality upper bound"))
    /// );
    /// ```
    pub fn container(
        rm_attribute_name: impl Into<String>,
        existence: impl Into<Option<MultiplicityInterval>>,
        cardinality: Cardinality,
        children: Vec<CObject>,
    ) -> Result<Self, ParseError> {
        let mut attribute = Self::new_raw(rm_attribute_name, existence.into(), children)?;
        // RCA-AGG-1: the lower bounds come from an archetype, so they are summed
        // with a checked add. A total that does not fit `u32` is invalid data
        // (RCA-DECL-5), refused rather than saturated or wrapped.
        let required: Option<u32> = attribute.children.iter().try_fold(0_u32, |total, child| {
            // Fallback: 0 — a child with no stated occurrences adds nothing to the
            // required total; its bound is inferred separately (`K15.32`).
            let lower = child.occurrences().map_or(0, MultiplicityInterval::lower);
            total.checked_add(lower)
        });
        let Some(required) = required else {
            return Err(ParseError::invariant(
                "C_ATTRIBUTE",
                "the children's required occurrences do not fit a 32-bit count",
            ));
        };
        if let Some(upper) = cardinality.interval().upper() {
            if required > upper {
                return Err(ParseError::invariant(
                    "C_ATTRIBUTE",
                    "children require more occurrences than the cardinality permits",
                ));
            }
            if attribute.children.iter().any(|child| {
                child
                    .occurrences()
                    .is_some_and(|o| o.upper().is_some_and(|u| u > upper))
            }) {
                return Err(ParseError::invariant(
                    "C_ATTRIBUTE",
                    "a child's occurrences upper bound exceeds the cardinality upper bound",
                ));
            }
        }
        attribute.cardinality = Some(cardinality);
        Ok(attribute)
    }

    /// Codes replaced by mutually exclusive alternatives during flattening.
    /// Each code limits all of its redefinitions together to one occurrence
    /// (`K15.43`). This library's flat JSON omits the extension when empty.
    #[must_use]
    pub const fn exclusive_redefinitions(&self) -> &BTreeSet<String> {
        &self.exclusive_redefinitions
    }

    /// The RM attribute this constrains.
    #[must_use]
    pub fn rm_attribute_name(&self) -> &str {
        &self.rm_attribute_name
    }

    /// Whether the attribute must be present, may be, or must not be, where the
    /// archetype says. `None` when it does not: AOM2 sets `existence` "only if
    /// it overrides the underlying reference model or parent archetype", so
    /// `None` is the Reference Model's own rule and not a requirement
    /// (`K15.38`, `A-173`).
    #[must_use]
    pub const fn existence(&self) -> Option<&MultiplicityInterval> {
        self.existence.as_ref()
    }

    /// Whether this constrains a container: AOM2's `is_multiple`. One that states
    /// a `cardinality` is; one that does not may be, which
    /// [`crate::am::parse_definition`] reads from the Reference Model (`K15.39`).
    #[must_use]
    pub const fn is_multiple(&self) -> bool {
        self.is_multiple || self.cardinality.is_some()
    }

    /// The container's size limit, where the archetype states one. `None` does
    /// not mean a single value: ask [`is_multiple`](Self::is_multiple).
    #[must_use]
    pub const fn cardinality(&self) -> Option<&Cardinality> {
        self.cardinality.as_ref()
    }

    /// What may appear under this attribute.
    #[must_use]
    pub fn children(&self) -> &[CObject] {
        &self.children
    }

    /// Records the differential path — the path to this attribute's parent
    /// object, without the attribute's own name — for an attribute written
    /// in differential form inside a specialised archetype (`A-70`).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the path is empty or ends in `/`: a
    /// differential path names a parent object, and `/data/events/` names
    /// none. `/` alone is accepted — it names the root object.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{CAttribute, MultiplicityInterval};
    ///
    /// let attribute = || CAttribute::single("value", MultiplicityInterval::new(1, Some(1))?, vec![]);
    /// let at = attribute()?.with_differential_path("/data[id2]/events[id3]")?;
    /// assert_eq!(at.differential_path(), Some("/data[id2]/events[id3]"));
    /// assert!(attribute()?.with_differential_path("/").is_ok());
    /// // Neither names a parent object.
    /// assert!(attribute()?.with_differential_path("").is_err());
    /// assert!(attribute()?.with_differential_path("/data[id2]/").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_differential_path(mut self, path: impl Into<String>) -> Result<Self, ParseError> {
        let path = path.into();
        if path.is_empty() || (path != "/" && path.ends_with('/')) {
            return Err(ParseError::new(
                "C_ATTRIBUTE",
                "differential_path must name a parent object",
                &path,
            ));
        }
        self.differential_path = Some(path);
        Ok(self)
    }

    /// The path to this attribute's parent object, present only when the
    /// attribute was written in differential form. See the field's own
    /// documentation for why nothing here resolves it.
    #[must_use]
    pub fn differential_path(&self) -> Option<&str> {
        self.differential_path.as_deref()
    }
}

/// A node in the constraint tree.
///
/// `#[non_exhaustive]` is deliberate here and deliberately absent from
/// `ColTy` in the persistence crates, for opposite reasons: a new SQL type
/// *should* break every dialect at compile time, and a new AOM2 node kind
/// should not break a caller that already handles the ones it can. What a
/// caller must never do is treat an unrecognised node as unconstrained —
/// `K15.20` requires an unchecked node to be reported, never passed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_type")]
#[non_exhaustive]
pub enum CObject {
    /// A constrained RM object with attributes beneath it.
    #[serde(rename = "C_COMPLEX_OBJECT")]
    Complex(CComplexObject),
    /// A constrained leaf value.
    #[serde(rename = "C_PRIMITIVE_OBJECT")]
    Primitive(CPrimitiveObject),
    /// A point at which another archetype may be used.
    #[serde(rename = "ARCHETYPE_SLOT")]
    Slot(ArchetypeSlot),
    /// A slot already filled by a named archetype, as a template does.
    #[serde(rename = "C_ARCHETYPE_ROOT")]
    ArchetypeRoot(CArchetypeRoot),
    /// A constraint defined by reference to another node in the same
    /// archetype, rather than repeated inline.
    #[serde(rename = "C_COMPLEX_OBJECT_PROXY")]
    Proxy(CComplexObjectProxy),
}

impl CObject {
    /// The RM class this node constrains.
    #[must_use]
    pub fn rm_type_name(&self) -> &str {
        match self {
            Self::Complex(o) => &o.rm_type_name,
            Self::Primitive(o) => &o.rm_type_name,
            Self::Slot(o) => &o.rm_type_name,
            Self::ArchetypeRoot(o) => &o.rm_type_name,
            Self::Proxy(o) => &o.rm_type_name,
        }
    }

    /// The node identifier, where the node has one.
    #[must_use]
    pub fn node_id(&self) -> Option<&str> {
        match self {
            Self::Complex(o) => o.node_id.as_deref(),
            Self::Primitive(o) => o.node_id.as_deref(),
            Self::Slot(o) => Some(&o.node_id),
            Self::ArchetypeRoot(o) => o.node_id.as_deref(),
            Self::Proxy(o) => o.node_id.as_deref(),
        }
    }

    /// How many times this node may occur under its parent attribute, if
    /// stated locally.
    ///
    /// `None` means the archetype did not state it: AOM2's `Void`, which
    /// every kind of node may carry (`lib:A-71`, `K15.32`). It is not a
    /// default to fill in. Ask [`Self::effective_occurrences`] for the value
    /// that applies; on a [`CComplexObjectProxy`], `None` instead means
    /// `use_target_occurrences()`
    /// (`org.openehr.am.aom2.c_complex_object_proxy.adoc`), a target this
    /// crate does not resolve. *Corrected 2026-12-12 (`lib:A-114`): this
    /// text still said only a proxy could answer `None`, which was true
    /// before `A-71` made `occurrences` optional on every constructor.*
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        match self {
            Self::Complex(o) => o.occurrences.as_ref(),
            Self::Primitive(o) => o.occurrences.as_ref(),
            Self::Slot(o) => o.occurrences.as_ref(),
            Self::ArchetypeRoot(o) => o.occurrences.as_ref(),
            Self::Proxy(o) => o.occurrences.as_ref(),
        }
    }

    /// Where this node goes among its siblings, if the archetype says
    /// (`K15.40`).
    ///
    /// ADL writes `after [id3]` once, for every node up to the next marker. Only
    /// the first of them carries it here, as written.
    #[must_use]
    pub const fn sibling_order(&self) -> Option<&SiblingOrder> {
        match self {
            Self::Complex(o) => o.sibling_order.as_ref(),
            Self::Primitive(o) => o.sibling_order.as_ref(),
            Self::Slot(o) => o.sibling_order.as_ref(),
            Self::ArchetypeRoot(o) => o.sibling_order.as_ref(),
            Self::Proxy(o) => o.sibling_order.as_ref(),
        }
    }

    /// Records where this node goes among its siblings. Whether an archetype may
    /// say so is `VSSM`, which [`crate::am::Archetype::check`] checks.
    #[must_use]
    pub fn with_sibling_order(mut self, order: SiblingOrder) -> Self {
        let slot = match &mut self {
            Self::Complex(o) => &mut o.sibling_order,
            Self::Primitive(o) => &mut o.sibling_order,
            Self::Slot(o) => &mut o.sibling_order,
            Self::ArchetypeRoot(o) => &mut o.sibling_order,
            Self::Proxy(o) => &mut o.sibling_order,
        };
        *slot = Some(order);
        self
    }

    /// AOM2's `C_OBJECT.effective_occurrences()`: the stated occurrences
    /// if there are any, else "0 as the lower bound" and, for the upper,
    /// "if the owning `C_ATTRIBUTE.cardinality` is set, use its upper
    /// value, else use RM multiplicity of the owning attribute"
    /// (`org.openehr.am.aom2.c_object.adoc`). `owner` is the attribute this
    /// node sits under (`K15.32`).
    ///
    /// The Reference Model multiplicity is the one part this crate has no
    /// table for. It uses the same rule [`CAttribute::single`] and
    /// [`CAttribute::container`] already commit to: an attribute built
    /// without a cardinality is single-valued, so its RM multiplicity is
    /// `1`. Where that assumption is wrong the attribute was already built
    /// wrong, before this function was asked.
    ///
    /// `None` only for a [`CComplexObjectProxy`] with no stated
    /// occurrences: AOM2's `use_target_occurrences()` defers to a target
    /// node this crate does not resolve, so the effective value is unknown
    /// there, not inferred.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::parse_definition;
    ///
    /// let root = parse_definition(
    ///     "CLUSTER[id1] matches {
    ///         items cardinality matches {0..3; unordered} matches {
    ///             ELEMENT[id2]
    ///         }
    ///     }",
    /// )?;
    /// let items = &root.attributes()[0];
    /// let element = &items.children()[0];
    ///
    /// // The author stated no occurrences, and parsing does not invent one.
    /// assert!(element.occurrences().is_none());
    /// // What applies: 0, and the owning attribute's cardinality upper bound.
    /// let effective = element.effective_occurrences(items).expect("not a proxy");
    /// assert_eq!(effective.to_string(), "0..3");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn effective_occurrences(&self, owner: &CAttribute) -> Option<MultiplicityInterval> {
        if let Some(stated) = self.occurrences() {
            return Some(stated.clone());
        }
        if matches!(self, Self::Proxy(_)) {
            return None;
        }
        let upper = match owner.cardinality() {
            Some(cardinality) => cardinality.interval().upper(),
            None if owner.is_multiple() => None,
            None => Some(1),
        };
        Some(MultiplicityInterval::from_zero_to(upper))
    }

    /// Whether `occurrences` is `{0}`: the node may not be there.
    pub(super) fn is_excluded(&self) -> bool {
        self.occurrences()
            .is_some_and(MultiplicityInterval::is_prohibited)
    }

    /// The attributes beneath this node, empty for a leaf.
    #[must_use]
    pub fn attributes(&self) -> &[CAttribute] {
        match self {
            Self::Complex(o) => &o.attributes,
            Self::ArchetypeRoot(o) => &o.attributes,
            Self::Primitive(_) | Self::Slot(_) | Self::Proxy(_) => &[],
        }
    }

    /// The co-varying (tuple) constraints beneath this node, empty for every
    /// kind but `Complex` — `C_ARCHETYPE_ROOT` inherits `attribute_tuples`
    /// from `C_COMPLEX_OBJECT` in AOM2, but this crate's [`CArchetypeRoot`]
    /// has no way to carry one, the same asymmetry it already has for
    /// `attributes` (`CArchetypeRoot::new` leaves that empty and
    /// unsettable too, matching "In all uses within source archetypes and
    /// templates, the `_children_` attribute is `Void`",
    /// `org.openehr.am.aom2.c_archetype_root.adoc`).
    #[must_use]
    pub fn attribute_tuples(&self) -> &[CAttributeTuple] {
        match self {
            Self::Complex(o) => &o.attribute_tuples,
            Self::ArchetypeRoot(_) | Self::Primitive(_) | Self::Slot(_) | Self::Proxy(_) => &[],
        }
    }
}

/// A constrained RM object: `C_COMPLEX_OBJECT`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CComplexObject {
    pub(super) rm_type_name: String,
    pub(super) node_id: Option<String>,
    /// `C_OBJECT.occurrences`, `0..1` in AOM2: "only set if it overrides
    /// the parent archetype in the case of specialised archetypes, or else
    /// the occurrences inferred from the underlying reference model
    /// existence and/or cardinality of the containing attribute"
    /// (`org.openehr.am.aom2.c_object.adoc`). `None` is that inference —
    /// [`CObject::effective_occurrences`] computes it — and is kept
    /// distinct from a stated value (`A-71`, `K15.32`): a round trip must
    /// not invent what an author omitted (`K15.3`), and specialisation
    /// conformance reads "set" as "overrides" (`K15.13`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) occurrences: Option<MultiplicityInterval>,
    pub(super) attributes: Vec<CAttribute>,
    /// `0..1`, like `attributes` — absent is `Vec::new()`, not a distinct
    /// state. See [`Self::with_attribute_tuples`].
    #[serde(default)]
    pub(super) attribute_tuples: Vec<CAttributeTuple>,
    /// `C_OBJECT.sibling_order`. See [`CObject::sibling_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sibling_order: Option<SiblingOrder>,
}

impl CComplexObject {
    /// Builds a complex object constraint.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the RM type name is empty, if the node
    /// identifier is present and malformed, or if two attributes constrain the
    /// same RM attribute — AOM2's `VOKU`, keys unique among siblings. Two
    /// constraints on one attribute are not a conjunction; they are an artefact
    /// whose author meant one of them and a reader cannot tell which.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{CAttribute, CComplexObject, MultiplicityInterval};
    ///
    /// let value = || CAttribute::single("value", MultiplicityInterval::new(1, Some(1))?, vec![]);
    /// let element =
    ///     |attributes| CComplexObject::new("ELEMENT", Some("id2".to_owned()), None, attributes);
    ///
    /// assert!(element(vec![value()?]).is_ok());
    /// // `value` constrained twice: which did the author mean?
    /// let twice = element(vec![value()?, value()?]).unwrap_err();
    /// assert!(twice.to_string().contains("VOKU"), "{twice}");
    /// // Not a node identifier at all.
    /// assert!(CComplexObject::new("ELEMENT", Some("value".to_owned()), None, vec![]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        rm_type_name: impl Into<String>,
        node_id: Option<String>,
        occurrences: Option<MultiplicityInterval>,
        attributes: Vec<CAttribute>,
    ) -> Result<Self, ParseError> {
        let rm_type_name = rm_type_name.into();
        if rm_type_name.is_empty() {
            return Err(ParseError::invariant(
                "C_COMPLEX_OBJECT",
                "empty rm_type_name",
            ));
        }
        if let Some(code) = node_id.as_deref()
            && NodeIdSyntax::of(code).is_none()
        {
            return Err(ParseError::new(
                "C_COMPLEX_OBJECT",
                "node_id is not an id-, at- or ac-code",
                code,
            ));
        }
        // Keyed on (parent, name): in differential form `/data[id2]/events`
        // and `/data[id3]/events` are attributes of two objects (`A-70`).
        let mut seen: Vec<(Option<&str>, &str)> = Vec::with_capacity(attributes.len());
        for attribute in &attributes {
            let key = (attribute.differential_path(), attribute.rm_attribute_name());
            if seen.contains(&key) {
                return Err(ParseError::invariant("C_COMPLEX_OBJECT", "VOKU"));
            }
            seen.push(key);
        }
        Ok(Self {
            rm_type_name,
            node_id,
            occurrences,
            attributes,
            attribute_tuples: Vec::new(),
            sibling_order: None,
        })
    }

    /// The RM class constrained.
    #[must_use]
    pub fn rm_type_name(&self) -> &str {
        &self.rm_type_name
    }

    /// The node identifier, if this node carries one.
    #[must_use]
    pub fn node_id(&self) -> Option<&str> {
        self.node_id.as_deref()
    }

    /// How many times this node may occur, if stated. `None` is AOM2's
    /// own `Void`, meaning inferred — see [`CObject::effective_occurrences`].
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.occurrences.as_ref()
    }

    /// The attribute constraints beneath this node.
    #[must_use]
    pub fn attributes(&self) -> &[CAttribute] {
        &self.attributes
    }

    /// Attaches co-varying (tuple) constraints
    /// (`org.openehr.am.aom2.c_complex_object.adoc`'s `attribute_tuples`).
    ///
    /// A builder, not a `new` parameter, for the same reason
    /// [`CPrimitiveObject::with_assumed_value`] is one: most callers never use
    /// this attribute, and `attribute_tuples` reached this crate later than
    /// `attributes` did.
    #[must_use]
    pub fn with_attribute_tuples(mut self, attribute_tuples: Vec<CAttributeTuple>) -> Self {
        self.attribute_tuples = attribute_tuples;
        self
    }

    /// The co-varying constraints beneath this node, if any were attached
    /// with [`Self::with_attribute_tuples`].
    ///
    /// **Carried, not evaluated.** `crate::am::validate::validate_against_archetype`
    /// reports a node with any here as [`crate::am::Unchecked`] rather than
    /// walking it — see that module's own documentation for why.
    #[must_use]
    pub fn attribute_tuples(&self) -> &[CAttributeTuple] {
        &self.attribute_tuples
    }
}

/// One co-varying value combination in a tuple constraint:
/// `C_PRIMITIVE_TUPLE`.
///
/// One row of a [`CAttributeTuple`]'s [`tuples`](CAttributeTuple::tuples): a
/// vector of primitive-object constraints, positionally aligned with the
/// owning `C_ATTRIBUTE_TUPLE`'s own [`members`](CAttributeTuple::members).
/// AOM2's own words for the correspondence: "Each such instance is a vector
/// of object constraints, where each member (each `C_PRIMITIVE_OBJECT`)
/// corresponds to one of the `C_ATTRIBUTEs` referred to by the owning
/// `C_ATTRIBUTE_TUPLE`" (`openEHR/specifications-AM`,
/// `docs/UML/classes/org.openehr.am.aom2.c_primitive_tuple.adoc`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CPrimitiveTuple {
    members: Vec<CPrimitiveObject>,
}

impl CPrimitiveTuple {
    /// Builds one tuple row.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if `members` is empty. `C_PRIMITIVE_TUPLE
    /// .members` is `1..1` in AOM2 — mandatory — unlike `C_ATTRIBUTE_TUPLE
    /// .members` and `.tuples`, both `0..1`; a Rust `Vec` has no `Void` to
    /// distinguish "empty" from "absent" the way Eiffel does, so the
    /// mandatory case is translated the same way `ArchetypeTerminology::new`
    /// already translates one: an empty vector is refused rather than
    /// silently standing in for "unset".
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{CPrimitive, CPrimitiveObject, CPrimitiveTuple};
    ///
    /// let yes = CPrimitiveObject::new(
    ///     "BOOLEAN",
    ///     None,
    ///     CPrimitive::Boolean { allow_true: true, allow_false: false },
    /// );
    /// assert_eq!(CPrimitiveTuple::new(vec![yes])?.members().len(), 1);
    /// assert!(CPrimitiveTuple::new(vec![]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(members: Vec<CPrimitiveObject>) -> Result<Self, ParseError> {
        if members.is_empty() {
            return Err(ParseError::invariant("C_PRIMITIVE_TUPLE", "empty members"));
        }
        Ok(Self { members })
    }

    /// The row's own values, one per co-varying attribute, positionally
    /// aligned with the owning [`CAttributeTuple::members`].
    #[must_use]
    pub fn members(&self) -> &[CPrimitiveObject] {
        &self.members
    }
}

/// A co-varying constraint on more than one attribute at once:
/// `C_ATTRIBUTE_TUPLE`.
///
/// AOM2's answer to a `DV_QUANTITY`'s `{units, magnitude}`, or a
/// `DV_ORDINAL`'s `{value, symbol}`: constraining each attribute separately
/// would allow any combination of the two lists — `"deg F"` paired with a
/// range meant for Centigrade — and a tuple constraint pairs them instead, so
/// only the combinations actually listed in [`Self::tuples`] are permitted
/// (`openEHR/specifications-AM`,
/// `docs/ADL2/master04.4-cadl_second_order.adoc`). It "replaces all
/// domain-specific constraint types defined in ADL/AOM 1.4, including
/// `C_DV_QUANTITY` and `C_DV_ORDINAL`"
/// (`docs/AOM2/master04.3-constraint_model-second_order.adoc`) — without it,
/// this crate could not represent either pattern at all, not even as
/// [`CPrimitive::Unsupported`], because [`CComplexObject`] had nowhere to put
/// one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CAttributeTuple {
    members: Vec<CAttribute>,
    tuples: Vec<CPrimitiveTuple>,
}

impl CAttributeTuple {
    /// Builds a tuple constraint.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if any row in `tuples` has a different number of
    /// values than `members` has attributes. See [`CPrimitiveTuple`]'s own
    /// documentation for the AOM2 text this positional correspondence comes
    /// from — a row naming three values for a two-attribute tuple has a value
    /// with nothing to correspond to.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{
    ///     CAttribute, CAttributeTuple, CPrimitive, CPrimitiveObject, CPrimitiveTuple,
    ///     MultiplicityInterval,
    /// };
    ///
    /// let one = || MultiplicityInterval::new(1, Some(1));
    /// let members = || -> Result<_, Box<dyn std::error::Error>> {
    ///     Ok(vec![CAttribute::single("magnitude", one()?, vec![])?, CAttribute::single("units", one()?, vec![])?])
    /// };
    /// let any = || CPrimitiveObject::new("BOOLEAN", None, CPrimitive::Boolean { allow_true: true, allow_false: true });
    /// // One value per co-varying attribute.
    /// assert!(CAttributeTuple::new(members()?, vec![CPrimitiveTuple::new(vec![any(), any()])?]).is_ok());
    /// // A row with a value that corresponds to no attribute.
    /// assert!(CAttributeTuple::new(members()?, vec![CPrimitiveTuple::new(vec![any(), any(), any()])?]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(members: Vec<CAttribute>, tuples: Vec<CPrimitiveTuple>) -> Result<Self, ParseError> {
        if tuples
            .iter()
            .any(|row| row.members().len() != members.len())
        {
            return Err(ParseError::invariant(
                "C_ATTRIBUTE_TUPLE",
                "a tuple row's arity does not match the number of co-varying attributes",
            ));
        }
        Ok(Self { members, tuples })
    }

    /// The attributes this tuple co-constrains, in the order every row in
    /// [`Self::tuples`] is aligned against.
    #[must_use]
    pub fn members(&self) -> &[CAttribute] {
        &self.members
    }

    /// The permitted value combinations.
    #[must_use]
    pub fn tuples(&self) -> &[CPrimitiveTuple] {
        &self.tuples
    }
}

/// A concrete value of one of the kinds `CPrimitive` constrains, carried as
/// [`CPrimitiveObject::assumed_value`] (AOM2's `C_PRIMITIVE_OBJECT
/// .assumed_value: Any`).
///
/// One `Text` variant stands in for `C_STRING`, `C_DATE`, `C_TIME`,
/// `C_DATE_TIME`, `C_DURATION`, and `C_TERMINOLOGY_CODE` alike, each as its
/// own lexical text — the same collapsing `crate::path::Scalar::Str` already
/// makes for the corresponding `DataValue`s. Which of the six a given `Text`
/// means is decided by which `CPrimitive` variant it is attached to via
/// [`CPrimitiveObject::with_assumed_value`], not by this type itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PrimitiveValue {
    /// `C_BOOLEAN`'s assumed value.
    Boolean(bool),
    /// `C_STRING`, `C_DATE`, `C_TIME`, `C_DATE_TIME`, `C_DURATION`, or
    /// `C_TERMINOLOGY_CODE`'s assumed value, as lexical text.
    Text(String),
    /// `C_INTEGER`'s assumed value.
    Integer(i64),
    /// `C_REAL`'s assumed value, tried only once `Integer` has failed to
    /// parse the same JSON number — so `5` still reads as `Integer(5)`, not
    /// `Real`.
    Real(Real),
}

/// A constrained leaf value: `C_PRIMITIVE_OBJECT`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CPrimitiveObject {
    rm_type_name: String,
    pub(super) node_id: Option<String>,
    /// See [`CComplexObject`]'s field of the same name: `None` is inferred,
    /// not absent (`A-71`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) occurrences: Option<MultiplicityInterval>,
    constraint: CPrimitive,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    assumed_value: Option<PrimitiveValue>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    is_enumerated_type_constraint: Option<bool>,
    /// `C_OBJECT.sibling_order`. See [`CObject::sibling_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sibling_order: Option<SiblingOrder>,
}

impl CPrimitiveObject {
    /// Builds a primitive constraint node.
    #[must_use]
    pub fn new(
        rm_type_name: impl Into<String>,
        occurrences: Option<MultiplicityInterval>,
        constraint: CPrimitive,
    ) -> Self {
        Self {
            rm_type_name: rm_type_name.into(),
            node_id: None,
            occurrences,
            constraint,
            assumed_value: None,
            is_enumerated_type_constraint: None,
            sibling_order: None,
        }
    }

    /// The constraint itself.
    #[must_use]
    pub const fn constraint(&self) -> &CPrimitive {
        &self.constraint
    }

    /// The RM class constrained.
    #[must_use]
    pub fn rm_type_name(&self) -> &str {
        &self.rm_type_name
    }

    /// The AOM2 sentinel `_node_id_` value for a `C_PRIMITIVE_OBJECT`
    /// written inline in ADL, with no node id of its own
    /// (`openEHR/specifications-AM`,
    /// `docs/UML/classes/org.openehr.am.aom2.c_primitive_object.adoc`:
    /// "the `_node_id_` attribute will have the special value
    /// `Primitive_node_id`; otherwise it will have the node id read during
    /// parsing").
    pub const PRIMITIVE_NODE_ID: &'static str = "Primitive_node_id";

    /// Records this node's own identifier — either a real id-, at-, or
    /// ac-code, when this primitive constraint was written with one in the
    /// source, or [`Self::PRIMITIVE_NODE_ID`], AOM2's own sentinel for the
    /// inline form that has none.
    ///
    /// Every `C_OBJECT` has a `node_id` (`org.openehr.am.aom2.c_object.adoc`:
    /// `1..1`); this crate had no way to give a `C_PRIMITIVE_OBJECT` one at
    /// all before this existed — [`CObject::node_id`] already read the
    /// field, which stayed `None` because nothing could set it.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if `node_id` is neither a valid id-, at-, or
    /// ac-code nor the [`Self::PRIMITIVE_NODE_ID`] sentinel — a bare
    /// [`NodeIdSyntax::of`] check would reject the sentinel, since it is not
    /// coded-identifier syntax at all.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{CPrimitive, CPrimitiveObject};
    ///
    /// let flag = || CPrimitiveObject::new("BOOLEAN", None, CPrimitive::Boolean { allow_true: true, allow_false: true });
    /// assert_eq!(flag().with_node_id("id4")?.node_id(), Some("id4"));
    /// // AOM2's sentinel for the inline form is accepted, though it is not a code.
    /// assert!(flag().with_node_id(CPrimitiveObject::PRIMITIVE_NODE_ID).is_ok());
    /// assert!(flag().with_node_id("four").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_node_id(mut self, node_id: impl Into<String>) -> Result<Self, ParseError> {
        let node_id = node_id.into();
        if node_id != Self::PRIMITIVE_NODE_ID && NodeIdSyntax::of(&node_id).is_none() {
            return Err(ParseError::new(
                "C_PRIMITIVE_OBJECT",
                "node_id is neither an id-, at-, or ac-code nor the Primitive_node_id sentinel",
                &node_id,
            ));
        }
        self.node_id = Some(node_id);
        Ok(self)
    }

    /// This node's own identifier, if [`Self::with_node_id`] recorded one.
    /// [`CObject::node_id`] is what most callers want: it reaches this
    /// through every `C_OBJECT` variant uniformly, rather than requiring a
    /// caller to already know it holds a `C_PRIMITIVE_OBJECT`.
    #[must_use]
    pub fn node_id(&self) -> Option<&str> {
        self.node_id.as_deref()
    }

    /// Attaches the value to be assumed when data supplies none
    /// (`org.openehr.am.aom2.c_primitive_object.adoc`'s `assumed_value`).
    ///
    /// **`Inv_valid_assumed_value` is not checked.** AOM2 requires
    /// `valid_value(assumed_value)` — that the value conforms to
    /// [`Self::constraint`] — and this crate does not evaluate it, the same
    /// choice already made for `C_STRING`'s `pattern` and carried here for
    /// the same reason: nothing calls this before a template author or a
    /// form generator would, and neither exists in this crate. A value of
    /// the wrong [`PrimitiveValue`] shape for the attached `CPrimitive` —
    /// `Boolean` on a `C_INTEGER`, say — is accepted and carried exactly as
    /// given.
    #[must_use]
    pub fn with_assumed_value(mut self, value: PrimitiveValue) -> Self {
        self.assumed_value = Some(value);
        self
    }

    /// The value to be assumed when data supplies none, if
    /// [`Self::with_assumed_value`] recorded one. See its own documentation
    /// for what is and is not checked about it.
    #[must_use]
    pub fn assumed_value(&self) -> Option<&PrimitiveValue> {
        self.assumed_value.as_ref()
    }

    /// Records whether this node constrains a Reference Model enumerated
    /// type (`org.openehr.am.aom2.c_primitive_object.adoc`'s own
    /// `is_enumerated_type_constraint`: "True if this object represents a
    /// constraint on an enumerated type from the reference model, where the
    /// latter is assumed to be based on a primitive type, generally
    /// Integer or String"). `0..1` in AOM2 itself — `None` here is that
    /// attribute's own `Void`, not `false`; this crate has no RM
    /// enumeration table to derive the answer from on its own, so a caller
    /// states it or leaves it unstated, the same choice already made for
    /// [`Self::with_assumed_value`].
    #[must_use]
    pub const fn with_is_enumerated_type_constraint(mut self, value: bool) -> Self {
        self.is_enumerated_type_constraint = Some(value);
        self
    }

    /// Whether this node constrains a Reference Model enumerated type, if
    /// [`Self::with_is_enumerated_type_constraint`] recorded an answer.
    /// Carried, not derived: nothing in this crate checks it against
    /// anything.
    #[must_use]
    pub const fn is_enumerated_type_constraint(&self) -> Option<bool> {
        self.is_enumerated_type_constraint
    }

    /// How many times this leaf may occur, if stated. `None` is inferred
    /// from the owning attribute — [`CObject::effective_occurrences`].
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.occurrences.as_ref()
    }
}

/// Whether a terminology constraint is strictly binding, or a preference or
/// example: `CONSTRAINT_STATUS`.
///
/// AOM2's own words for the three non-`Required` values (`openEHR/specifications-AM`,
/// `docs/ADL2/master04.5-cadl_primitive_types.adoc`): *extensible* — the
/// instance must conform to the value set only if the intended concept is
/// available in it, otherwise any other code is conformant; *preferred* — the
/// instance should conform, but any other code is equally conformant;
/// *example* — the constraint is illustrative only. All three, formally, mean
/// the same thing at archetype-conformance level: "validity of the data
/// instance is achieved by supplying *any* terminology code" — narrower
/// semantic checking is left to tooling this crate does not implement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConstraintStatus {
    /// An instance must supply one of the codes the constraint names.
    /// AOM2's default when `constraint_status` is `Void` at the top level of
    /// an archetype.
    Required,
    /// A code from the constraint is used if it covers the intended meaning;
    /// otherwise any other code, including from another terminology, is
    /// conformant.
    Extensible,
    /// A code from the constraint is preferred, but any other code is
    /// equally conformant.
    Preferred,
    /// The constraint is provided as an illustrative example only; any
    /// terminology code is conformant.
    Example,
}

impl ConstraintStatus {
    /// Whether an instance must actually satisfy the coded constraint to
    /// conform. AOM2's own `constraint_required()`: "True if
    /// `constraint_status` is defined and equals `required`" — the `Void`
    /// half of that function ("OR if Void") is not this method's concern,
    /// since a caller already had to unwrap `Option<ConstraintStatus>` to
    /// reach a value to call this on; see [`CPrimitive::TerminologyCode`]'s
    /// own documentation for where `None` is read as `Required` instead.
    #[must_use]
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }
}

/// The primitive constraint kinds AOM2 defines.
///
/// `#[non_exhaustive]`, and `Unsupported` is a variant rather than an absence:
/// a primitive constraint this crate cannot represent must survive a
/// round trip (`K15.3`) and must make any node it governs *unchecked* rather
/// than passing (`K15.20`). Dropping it on read is exactly the silent widening
/// that the withdrawn `S1.4` predicted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_type")]
#[non_exhaustive]
pub enum CPrimitive {
    /// `C_BOOLEAN`.
    #[serde(rename = "C_BOOLEAN")]
    Boolean {
        /// Whether `true` is permitted.
        allow_true: bool,
        /// Whether `false` is permitted.
        allow_false: bool,
    },
    /// `C_STRING`: a list of literal strings and/or regular expressions,
    /// never a separate field for the two — AOM2's `constraint` attribute
    /// is one `List<String>` where a regex is simply an element delimited
    /// by `/…/` or `^…^` (`org.openehr.am.aom2.c_string.adoc`, and
    /// `CONTAINED_REGEXP` in `openEHR/adl-antlr`'s `base_lexer.g4`), the
    /// same lexical convention `is_c_string_pattern` recognises.
    ///
    /// **Corrected, the same shape `A-51`'s second pass fixed for
    /// `TerminologyCode`.** This variant used to carry a distinct
    /// `pattern: Option<String>` field alongside `list`, with no
    /// counterpart in AOM2's own single-`List<String>` `constraint` — see
    /// `A-63` in `spec/audit.md` for the finding. A regex element is matched
    /// against the whole of a value where it keeps to what cADL lists, and
    /// otherwise leaves the value unchecked (`K15.45`).
    #[serde(rename = "C_STRING")]
    String {
        /// Literal values and/or `/…/`- or `^…^`-delimited regular
        /// expressions, in AOM2's own order — an empty list is
        /// unconstrained (`any_allowed()`).
        list: Vec<String>,
    },
    /// `C_INTEGER`.
    #[serde(rename = "C_INTEGER")]
    Integer {
        /// Permitted values.
        list: Vec<i64>,
        /// A permitted range.
        range: Option<Interval<i64>>,
    },
    /// `C_REAL`. Bounded with [`Real`], not `f64`, for the reason `D3.18d`
    /// gives: a constraint written `1.50` is not the constraint `1.5`.
    #[serde(rename = "C_REAL")]
    Real {
        /// Permitted values.
        list: Vec<Real>,
        /// A permitted range.
        range: Option<Interval<Real>>,
    },
    /// `C_TERMINOLOGY_CODE`: a single `at`-code, or a single `ac`-code
    /// naming a value set.
    ///
    /// **Corrected in `A-51`'s second pass.** This variant used to also
    /// carry `code_list: Vec<String>`, a list of inline `at`-codes with no
    /// counterpart in AOM2's own `constraint` attribute
    /// (`openEHR/specifications-AM`,
    /// `docs/UML/classes/org.openehr.am.aom2.c_terminology_code.adoc`),
    /// which is a single `String` — never a list. ADL's own way of offering
    /// several alternative codes is several sibling `C_OBJECT`s under one
    /// attribute, each with its own single-code `C_TERMINOLOGY_CODE`, the
    /// same alternative-matching shape [`CAttribute::children`] already
    /// gives every other node kind — `code_list: ["at1", "at2"]` on one node
    /// is now two `CObject::Primitive` alternatives, each with `constraint:
    /// Some("at1".into())` and `Some("at2".into())`. `spec/audit.md`'s
    /// **A-51** records why this was left for a second pass rather than
    /// fixed in the same one that added `constraint_status`: this is a
    /// breaking change to a type shipped in a published version (`openehr`
    /// 0.7.0), made here as an ordinary source change per this crate's own
    /// practice for breaking fixes within `0.x` — the version bump and
    /// `CHANGELOG.md` entry are `agents/publishing.md`'s concern at the next
    /// actual release, not this commit's.
    #[serde(rename = "C_TERMINOLOGY_CODE")]
    TerminologyCode {
        /// A single `at`-code (an exact required value) or `ac`-code (a
        /// value set), distinguished by AOM2's own leader convention —
        /// `is_value_set_code`'s `starts_with("ac")`
        /// (`org.openehr.am.aom2.adl_code_definitions.adoc`) — not by which
        /// of two fields it was written into. `None`, or `Some("")`, is
        /// AOM2's own "no constraint" (its class documentation: "Use an
        /// empty string for no constraint"); both are accepted as
        /// equivalent since `Deserialize` does not run this crate's own
        /// constructors and a foreign or hand-written payload may use
        /// either.
        constraint: Option<String>,
        /// Whether the constraint is strictly binding, or a preference or
        /// example (`org.openehr.am.aom2.c_terminology_code.adoc`'s
        /// `constraint_status`). `None` reads as [`ConstraintStatus::Required`]
        /// — AOM2's own default for a top-level archetype. For a specialised one
        /// AOM2 gives two meanings (`spec/ambiguities.md`), so
        /// [`flatten`](crate::am::flatten()) refuses one left unstated over a
        /// constraint that is not required.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        constraint_status: Option<ConstraintStatus>,
    },
    /// `C_DATE`. AOM2's own shape for the four temporal primitives below is
    /// a *list* of ranges rather than `C_INTEGER`/`C_REAL`'s discrete list
    /// plus one optional range — dates are not usually enumerated the way
    /// integers are — so `range` alone, empty meaning unconstrained, is
    /// `C_DATE`'s own `constraint` attribute
    /// (`List<Interval<Iso8601_date>>`, `openEHR/specifications-AM`,
    /// `docs/UML/classes/org.openehr.am.aom2.c_date.adoc`), not an
    /// approximation of [`CPrimitive::Integer`]'s shape.
    #[serde(rename = "C_DATE")]
    Date {
        /// Permitted ranges; a value in any one of them satisfies the
        /// constraint. Empty means unconstrained by range (a `pattern` may
        /// still apply).
        range: Vec<Interval<Date>>,
        /// An ISO 8601 constraint pattern (e.g. `"YYYY-??-??"`), carried as
        /// written. **Not compiled and not applied** — a node governed by
        /// one is unchecked (`ctx.unchecked`), not silently passed, until a
        /// real pattern-matching implementation exists. Unlike
        /// [`CPrimitive::String`]'s own regex form, this genuinely is a
        /// separate AOM2 attribute — `C_TEMPORAL.pattern_constraint`,
        /// distinct from `constraint` — not a second field invented for a
        /// single-list shape.
        pattern: Option<String>,
    },
    /// `C_TIME`. See [`CPrimitive::Date`] for why this is a list of ranges
    /// rather than a discrete list plus one range.
    #[serde(rename = "C_TIME")]
    Time {
        /// Permitted ranges.
        range: Vec<Interval<Time>>,
        /// Carried, not applied — see [`CPrimitive::Date::pattern`].
        pattern: Option<String>,
    },
    /// `C_DATE_TIME`. See [`CPrimitive::Date`] for why this is a list of
    /// ranges rather than a discrete list plus one range.
    #[serde(rename = "C_DATE_TIME")]
    DateTime {
        /// Permitted ranges.
        range: Vec<Interval<DateTime>>,
        /// Carried, not applied — see [`CPrimitive::Date::pattern`].
        pattern: Option<String>,
    },
    /// `C_DURATION`. See [`CPrimitive::Date`] for why this is a list of
    /// ranges rather than a discrete list plus one range.
    #[serde(rename = "C_DURATION")]
    Duration {
        /// Permitted ranges.
        range: Vec<Interval<Duration>>,
        /// Carried, not applied — see [`CPrimitive::Date::pattern`].
        pattern: Option<String>,
    },
    /// A constraint kind this crate models by carrying it and nothing else.
    #[serde(rename = "C_UNSUPPORTED")]
    Unsupported {
        /// The AOM2 type name as it was read.
        rm_type_name: String,
        /// The constraint's own serialised form, preserved verbatim.
        source: String,
    },
}

/// Whether one [`CPrimitive::String`] `list` element is a regular
/// expression rather than a literal — `CONTAINED_REGEXP`'s own delimiters
/// (`openEHR/adl-antlr`, `base_lexer.g4`): `/…/` or `^…^`, with at least
/// one character between them (`SLASH_REGEXP_CHAR+`/`CARET_REGEXP_CHAR+`
/// both require one or more). This is the one place that recognises the
/// convention — `am::validate::walk_primitive` and
/// `am::archetype::assumed_value_conforms` both call it rather than
/// re-deriving it (`lib:A-33`).
#[must_use]
pub(crate) fn is_c_string_pattern(item: &str) -> bool {
    let delimited = |d: char| item.len() >= 3 && item.starts_with(d) && item.ends_with(d);
    delimited('/') || delimited('^')
}

/// A point at which another archetype may be used: `ARCHETYPE_SLOT`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchetypeSlot {
    rm_type_name: String,
    pub(super) node_id: String,
    /// See [`CComplexObject`]'s field of the same name: `None` is inferred,
    /// not absent (`A-71`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) occurrences: Option<MultiplicityInterval>,
    /// Assertions carried as written, and read when an archetype fills the slot
    /// (`K15.46`).
    pub(super) includes: Vec<String>,
    pub(super) excludes: Vec<String>,
    /// `ARCHETYPE_SLOT.is_closed`: "True if this slot specification in this
    /// artefact is closed to further filling either in further
    /// specialisations or at runtime" (`org.openehr.am.aom2.archetype_slot`).
    /// Defaults `false`, per the same source — a slot is open unless an
    /// author explicitly closes it. `#[serde(default)]` keeps JSON written
    /// before this field existed readable, the same choice `A-46`/`A-48`
    /// made for `C_PRIMITIVE_OBJECT`'s own late-added fields.
    ///
    /// Enforced since `A-60`: `crate::am::validate`'s slot walk reads which
    /// archetype, if any, filled the slot from the instance's own
    /// `ARCHETYPED.archetype_id` through
    /// [`crate::path::Node::archetype_details`], so a closed slot that was
    /// filled anyway is a real violation, not a carried flag. What
    /// `is_closed` cannot say is *which* fillers an open slot admits — that
    /// is `includes`/`excludes` (`K15.46`).
    #[serde(default)]
    pub(super) is_closed: bool,
    /// `C_OBJECT.sibling_order`. See [`CObject::sibling_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sibling_order: Option<SiblingOrder>,
}

impl ArchetypeSlot {
    /// Builds a slot.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the node identifier is malformed. A slot
    /// without a usable identifier cannot be filled by a template, because the
    /// filler names the slot it fills.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::{ArchetypeSlot, MultiplicityInterval};
    ///
    /// let slot = ArchetypeSlot::new("CLUSTER", "id5", Some(MultiplicityInterval::new(0, None)?))?;
    /// assert_eq!(slot.node_id(), "id5");
    /// // A filler names the slot it fills, so a slot must have a usable id.
    /// assert!(ArchetypeSlot::new("CLUSTER", "device", None).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        rm_type_name: impl Into<String>,
        node_id: impl Into<String>,
        occurrences: Option<MultiplicityInterval>,
    ) -> Result<Self, ParseError> {
        let node_id = node_id.into();
        if NodeIdSyntax::of(&node_id).is_none() {
            return Err(ParseError::new(
                "ARCHETYPE_SLOT",
                "node_id is not an id-, at- or ac-code",
                &node_id,
            ));
        }
        Ok(Self {
            rm_type_name: rm_type_name.into(),
            node_id,
            occurrences,
            includes: Vec::new(),
            excludes: Vec::new(),
            is_closed: false,
            sibling_order: None,
        })
    }

    /// Adds an inclusion assertion, carried as written.
    #[must_use]
    pub fn including(mut self, assertion: impl Into<String>) -> Self {
        self.includes.push(assertion.into());
        self
    }

    /// Adds an exclusion assertion, carried as written.
    #[must_use]
    pub fn excluding(mut self, assertion: impl Into<String>) -> Self {
        self.excludes.push(assertion.into());
        self
    }

    /// Closes the slot to further filling, in this artefact, any further
    /// specialisation, and at runtime. There is no builder for the opposite:
    /// `false` is the default AOM2 itself states, so a slot left alone is
    /// already open.
    #[must_use]
    pub const fn closed(mut self) -> Self {
        self.is_closed = true;
        self
    }

    /// The slot's node identifier.
    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// How many times this slot may be filled, if stated. `None` is
    /// inferred from the owning attribute — [`CObject::effective_occurrences`].
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.occurrences.as_ref()
    }

    /// The inclusion assertions, unparsed.
    #[must_use]
    pub fn includes(&self) -> &[String] {
        &self.includes
    }

    /// The exclusion assertions, unparsed.
    #[must_use]
    pub fn excludes(&self) -> &[String] {
        &self.excludes
    }

    /// Whether this slot specification is closed to further filling.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// `ARCHETYPE_SLOT.any_allowed()`: "True if no constraints stated, and
    /// slot is not closed." — an unrestricted, open slot that any archetype
    /// matching `rm_type_name` may fill.
    #[must_use]
    pub fn any_allowed(&self) -> bool {
        self.includes.is_empty() && self.excludes.is_empty() && !self.is_closed
    }
}

/// A slot filled by a named archetype: `C_ARCHETYPE_ROOT`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CArchetypeRoot {
    rm_type_name: String,
    pub(super) node_id: Option<String>,
    /// The archetype used here, as an identifier. Resolving it to an artefact
    /// is retrieval (`K15.24`) — `crate::am::validate::validate_with_repository`
    /// does it, given an `ArchetypeRepository`; this type only carries the
    /// reference, since building one does not require reaching a repository.
    archetype_ref: String,
    /// See [`CComplexObject`]'s field of the same name: `None` is inferred,
    /// not absent (`A-71`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) occurrences: Option<MultiplicityInterval>,
    attributes: Vec<CAttribute>,
    /// `C_OBJECT.sibling_order`. See [`CObject::sibling_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sibling_order: Option<SiblingOrder>,
}

impl CArchetypeRoot {
    /// Builds a filled slot.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the archetype reference is empty. It is not
    /// checked against a repository: nothing here can reach one, and a
    /// reference that cannot be resolved must be reported at validation time as
    /// unresolved rather than assumed absent (`K15.27`).
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::CArchetypeRoot;
    ///
    /// let device = CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.device.v1", None)?;
    /// assert_eq!(device.archetype_ref(), "openEHR-EHR-CLUSTER.device.v1");
    /// // Not checked against any repository, only for being present.
    /// assert!(CArchetypeRoot::new("CLUSTER", "", None).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        rm_type_name: impl Into<String>,
        archetype_ref: impl Into<String>,
        occurrences: Option<MultiplicityInterval>,
    ) -> Result<Self, ParseError> {
        let archetype_ref = archetype_ref.into();
        if archetype_ref.is_empty() {
            return Err(ParseError::invariant(
                "C_ARCHETYPE_ROOT",
                "empty archetype reference",
            ));
        }
        Ok(Self {
            rm_type_name: rm_type_name.into(),
            node_id: None,
            archetype_ref,
            occurrences,
            attributes: Vec::new(),
            sibling_order: None,
        })
    }

    /// Records this node's identifier.
    ///
    /// Optional at construction because a `C_ARCHETYPE_ROOT` standing alone as
    /// an archetype's whole definition needs none, but one filling a slot
    /// among siblings does: matching an instance node against the right
    /// alternative under its attribute is by `archetype_node_id` (`K15.18`),
    /// and a filled slot with no id of its own can never be matched.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the identifier is not an id-, at- or
    /// ac-code.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::CArchetypeRoot;
    ///
    /// let filled = CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.device.v1", None)?
    ///     .with_node_id("id5")?;
    /// assert_eq!(filled.node_id(), Some("id5"));
    /// let unnamed = CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.device.v1", None)?;
    /// assert!(unnamed.with_node_id("device").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_node_id(mut self, node_id: impl Into<String>) -> Result<Self, ParseError> {
        let node_id = node_id.into();
        if NodeIdSyntax::of(&node_id).is_none() {
            return Err(ParseError::new(
                "C_ARCHETYPE_ROOT",
                "node_id is not an id-, at- or ac-code",
                &node_id,
            ));
        }
        self.node_id = Some(node_id);
        Ok(self)
    }

    /// How many times this filled slot may occur, if stated. `None` is
    /// inferred from the owning attribute — [`CObject::effective_occurrences`].
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.occurrences.as_ref()
    }

    /// The archetype used at this point.
    #[must_use]
    pub fn archetype_ref(&self) -> &str {
        &self.archetype_ref
    }

    /// This node's identifier, if it has one.
    #[must_use]
    pub fn node_id(&self) -> Option<&str> {
        self.node_id.as_deref()
    }
}

/// A constraint defined by reference to another node in the same archetype:
/// `C_COMPLEX_OBJECT_PROXY`.
///
/// AOM2's own description: "A constraint defined by proxy, using a reference
/// to an object constraint defined elsewhere in the same archetype"
/// (`openEHR/specifications-AM`,
/// `docs/UML/classes/org.openehr.am.aom2.c_complex_object_proxy.adoc`) —
/// [`Self::target_path`] names the other node, in archetype path notation,
/// rather than repeating its constraint tree.
///
/// [`Self::occurrences`] is `Option`, unlike [`CComplexObject`],
/// [`CPrimitiveObject`], [`ArchetypeSlot`], and [`CArchetypeRoot`]: AOM2 lets
/// `occurrences` be `Void` here specifically to mean
/// [`Self::use_target_occurrences`] — "use the target node's own occurrences
/// instead of stating any locally", the defining feature of a proxy node
/// alongside `target_path` itself. [`CObject::occurrences`]'s own dispatcher
/// widened to `Option<&MultiplicityInterval>` to carry this honestly rather
/// than requiring every proxy to state a value AOM2 says it need not.
/// **Resolving `target_path` to find the target's real occurrences is not
/// implemented** — see [`crate::am::validate_against_archetype`]'s treatment
/// of [`CObject::Proxy`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CComplexObjectProxy {
    rm_type_name: String,
    pub(super) node_id: Option<String>,
    pub(super) occurrences: Option<MultiplicityInterval>,
    target_path: String,
    /// `C_OBJECT.sibling_order`. See [`CObject::sibling_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sibling_order: Option<SiblingOrder>,
}

impl CComplexObjectProxy {
    /// Builds a proxy constraint.
    ///
    /// `occurrences` is `Option` here as on every `C_OBJECT` descendant
    /// (since `A-71`; before it, only here, `A-54`), but `None` means
    /// something different on a proxy: not an inference from the owning
    /// attribute but `use_target_occurrences()` — "the target occurrences
    /// should be used" (`org.openehr.am.aom2.c_complex_object_proxy.adoc`)
    /// instead of stating any locally. Resolving `target_path` to find that
    /// value is not implemented, so [`CObject::effective_occurrences`]
    /// answers `None` for exactly this case; see
    /// [`crate::am::validate_against_archetype`]'s treatment of
    /// [`CObject::Proxy`].
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the RM type name or the target path is
    /// empty, or if the node identifier is present and malformed. A proxy
    /// naming no target is not a reference to anything, and openEHR's own
    /// path grammar never produces an empty path.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::CComplexObjectProxy;
    ///
    /// let reuse = CComplexObjectProxy::new("ELEMENT", Some("id7".into()), None, "/data[id2]/items[id3]")?;
    /// assert_eq!(reuse.target_path(), "/data[id2]/items[id3]");
    /// // A proxy naming no target refers to nothing.
    /// assert!(CComplexObjectProxy::new("ELEMENT", None, None, "").is_err());
    /// assert!(CComplexObjectProxy::new("", None, None, "/data[id2]").is_err());
    /// assert!(CComplexObjectProxy::new("ELEMENT", Some("seven".into()), None, "/data[id2]").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        rm_type_name: impl Into<String>,
        node_id: Option<String>,
        occurrences: Option<MultiplicityInterval>,
        target_path: impl Into<String>,
    ) -> Result<Self, ParseError> {
        let rm_type_name = rm_type_name.into();
        if rm_type_name.is_empty() {
            return Err(ParseError::invariant(
                "C_COMPLEX_OBJECT_PROXY",
                "empty rm_type_name",
            ));
        }
        if let Some(code) = node_id.as_deref()
            && NodeIdSyntax::of(code).is_none()
        {
            return Err(ParseError::new(
                "C_COMPLEX_OBJECT_PROXY",
                "node_id is not an id-, at- or ac-code",
                code,
            ));
        }
        let target_path = target_path.into();
        if target_path.is_empty() {
            return Err(ParseError::invariant(
                "C_COMPLEX_OBJECT_PROXY",
                "empty target_path",
            ));
        }
        Ok(Self {
            rm_type_name,
            node_id,
            occurrences,
            target_path,
            sibling_order: None,
        })
    }

    /// The RM class constrained — normally the same class the target node
    /// itself constrains.
    #[must_use]
    pub fn rm_type_name(&self) -> &str {
        &self.rm_type_name
    }

    /// The node identifier, if this node carries one.
    #[must_use]
    pub fn node_id(&self) -> Option<&str> {
        self.node_id.as_deref()
    }

    /// How many times this node may occur under its parent attribute, if
    /// stated locally. `None` means [`Self::use_target_occurrences`] is
    /// `true`.
    #[must_use]
    pub const fn occurrences(&self) -> Option<&MultiplicityInterval> {
        self.occurrences.as_ref()
    }

    /// Whether the target node's own occurrences should be used instead of
    /// this node's (AOM2's `use_target_occurrences()`: "`Result = (occurrences
    /// = Void)`"). Resolving the target to find that value is not
    /// implemented here.
    #[must_use]
    pub const fn use_target_occurrences(&self) -> bool {
        self.occurrences.is_none()
    }

    /// The other node this one refers to, in archetype path notation
    /// (`org.openehr.am.aom2.c_complex_object_proxy.adoc`'s `target_path`).
    /// Carried as written; resolving it against the archetype's own
    /// constraint tree is not implemented (see
    /// [`crate::am::validate_against_archetype`]'s treatment of
    /// [`CObject::Proxy`]).
    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// An empty name is refused by every constructor that takes one: a
    /// constraint on nothing would match nothing and read as "no such node".
    #[test]
    fn constructors_refuse_empty_names_and_references() {
        assert!(CAttribute::single("", MultiplicityInterval::MANDATORY, Vec::new()).is_err());
        assert!(CComplexObject::new("", None, None, Vec::new()).is_err());
        assert!(CArchetypeRoot::new("CLUSTER", "", None).is_err());
        assert!(CComplexObjectProxy::new("", None, None, "/items[id2]").is_err());
        assert!(CComplexObjectProxy::new("CLUSTER", None, None, "").is_err());
        assert!(
            CComplexObjectProxy::new("CLUSTER", Some("not a code".into()), None, "/items[id2]")
                .is_err()
        );
        let proxy = CComplexObjectProxy::new("CLUSTER", Some("id3".into()), None, "/items[id2]")
            .expect("well formed");
        assert_eq!(proxy.rm_type_name(), "CLUSTER");
    }

    fn element(node_id: &str) -> CObject {
        CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some(node_id.to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                Vec::new(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn two_constraints_on_one_attribute_are_refused() {
        let dup = CComplexObject::new(
            "OBSERVATION",
            Some("id1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![
                CAttribute::single("data", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
                CAttribute::single("data", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
            ],
        );
        assert_eq!(dup.unwrap_err().reason, "VOKU");
    }

    /// `A-70`: `VOKU` is keyed on the parent as well as the name. In
    /// differential form `/data[id2]/events` and `/data[id3]/events` are
    /// attributes of two different objects, not one attribute twice.
    #[test]
    fn same_named_attributes_at_different_differential_paths_are_distinct() {
        let events = |parent: &str| {
            CAttribute::single("events", MultiplicityInterval::MANDATORY, Vec::new())
                .unwrap()
                .with_differential_path(parent)
                .unwrap()
        };
        assert!(
            CComplexObject::new(
                "OBSERVATION",
                Some("id1.1".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                vec![events("/data[id2]"), events("/data[id3]")],
            )
            .is_ok()
        );
        let dup = CComplexObject::new(
            "OBSERVATION",
            Some("id1.1".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            vec![events("/data[id2]"), events("/data[id2]")],
        );
        assert_eq!(dup.unwrap_err().reason, "VOKU");
    }

    #[test]
    fn a_differential_path_is_absent_by_default_round_trips_and_must_name_a_parent() {
        let plain =
            CAttribute::single("events", MultiplicityInterval::MANDATORY, Vec::new()).unwrap();
        assert_eq!(plain.differential_path(), None);
        let json = serde_json::to_value(&plain).unwrap();
        assert!(!json.as_object().unwrap().contains_key("differential_path"));
        let differential = plain.clone().with_differential_path("/data").unwrap();
        assert_eq!(differential.differential_path(), Some("/data"));
        let back: CAttribute =
            serde_json::from_value(serde_json::to_value(&differential).unwrap()).unwrap();
        assert_eq!(back, differential);
        assert!(plain.clone().with_differential_path("").is_err());
        assert!(plain.with_differential_path("/data/").is_err());
    }

    /// `is_c_string_pattern` is the one place that recognises the
    /// `CONTAINED_REGEXP` convention, so each half of its rule is checked
    /// on its own: both delimiters, a delimiter on one side only, and the
    /// two-character `//` that `SLASH_REGEXP_CHAR+` forbids. The
    /// mutation-testing job (CI run 33775455452) could turn one of its
    /// `&&`s into `||` unnoticed.
    #[test]
    fn a_c_string_pattern_needs_both_delimiters_and_something_between() {
        assert!(is_c_string_pattern("/a/"));
        assert!(is_c_string_pattern("^a^"));
        assert!(is_c_string_pattern("/.*/"));
        assert!(!is_c_string_pattern("//"));
        assert!(!is_c_string_pattern("^^"));
        assert!(!is_c_string_pattern("/abc"));
        assert!(!is_c_string_pattern("abc/"));
        assert!(!is_c_string_pattern("^abc"));
        assert!(!is_c_string_pattern("abc^"));
        assert!(!is_c_string_pattern("/a^"));
        assert!(!is_c_string_pattern("abc"));
        assert!(!is_c_string_pattern(""));
    }

    /// `A-71`, `K15.32`: AOM2's `effective_occurrences()`, arm by arm. A
    /// stated value is returned as stated; an unstated one is `0..1` under
    /// a single-valued attribute, `0..upper` under a container, `0..*`
    /// under an open one; and a proxy that states nothing answers `None`,
    /// because its value lives at a target this crate does not resolve.
    #[test]
    fn effective_occurrences_follows_aom2s_rule_and_defers_only_for_a_proxy() {
        let unstated = || {
            CObject::Complex(
                CComplexObject::new("ELEMENT", Some("id2".to_owned()), None, Vec::new()).unwrap(),
            )
        };
        let stated = CObject::Complex(
            CComplexObject::new(
                "ELEMENT",
                Some("id2".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                Vec::new(),
            )
            .unwrap(),
        );
        let single =
            CAttribute::single("value", MultiplicityInterval::MANDATORY, vec![unstated()]).unwrap();
        assert_eq!(
            unstated().effective_occurrences(&single),
            Some(MultiplicityInterval::from_zero_to(Some(1)))
        );
        assert_eq!(
            stated.effective_occurrences(&single),
            Some(MultiplicityInterval::MANDATORY)
        );

        let bounded = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::new(1, Some(4)).unwrap()),
            vec![unstated()],
        )
        .unwrap();
        assert_eq!(
            unstated().effective_occurrences(&bounded),
            Some(MultiplicityInterval::from_zero_to(Some(4)))
        );
        let open = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::at_least(0).unwrap()),
            vec![unstated()],
        )
        .unwrap();
        assert_eq!(
            unstated().effective_occurrences(&open),
            Some(MultiplicityInterval::from_zero_to(None))
        );

        let proxy = CObject::Proxy(
            CComplexObjectProxy::new("ELEMENT", Some("id3".to_owned()), None, "/items[id2]")
                .unwrap(),
        );
        assert_eq!(proxy.effective_occurrences(&open), None);
        let proxy = CObject::Proxy(
            CComplexObjectProxy::new(
                "ELEMENT",
                Some("id3".to_owned()),
                Some(MultiplicityInterval::OPTIONAL),
                "/items[id2]",
            )
            .unwrap(),
        );
        assert_eq!(
            proxy.effective_occurrences(&open),
            Some(MultiplicityInterval::OPTIONAL)
        );
    }

    /// `K15.3` with `A-71`: an unstated `occurrences` is absent on the wire,
    /// a stated one present, both ways round — and JSON written before the
    /// field was optional, with it always present, still reads.
    #[test]
    fn an_unstated_occurrences_is_absent_on_the_wire_and_a_stated_one_round_trips() {
        let unstated =
            CComplexObject::new("ELEMENT", Some("id2".to_owned()), None, Vec::new()).unwrap();
        let json = serde_json::to_value(&unstated).unwrap();
        assert!(!json.as_object().unwrap().contains_key("occurrences"));
        assert_eq!(
            serde_json::from_value::<CComplexObject>(json).unwrap(),
            unstated
        );

        let stated = CComplexObject::new(
            "ELEMENT",
            Some("id2".to_owned()),
            Some(MultiplicityInterval::OPTIONAL),
            Vec::new(),
        )
        .unwrap();
        let json = serde_json::to_value(&stated).unwrap();
        assert!(json.as_object().unwrap().contains_key("occurrences"));
        assert_eq!(
            serde_json::from_value::<CComplexObject>(json).unwrap(),
            stated
        );

        for (kind, value) in [
            (
                "primitive",
                serde_json::to_value(CPrimitiveObject::new(
                    "DV_TEXT",
                    None,
                    CPrimitive::String { list: Vec::new() },
                ))
                .unwrap(),
            ),
            (
                "slot",
                serde_json::to_value(ArchetypeSlot::new("CLUSTER", "id5", None).unwrap()).unwrap(),
            ),
            (
                "root",
                serde_json::to_value(
                    CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.x.v1", None).unwrap(),
                )
                .unwrap(),
            ),
        ] {
            assert!(
                !value.as_object().unwrap().contains_key("occurrences"),
                "{kind}"
            );
        }

        // Each type's own accessor answers a stated value as stated —
        // cargo-mutants replaced all three with `None` unnoticed until
        // this was asserted.
        let stated = Some(MultiplicityInterval::OPTIONAL);
        assert_eq!(
            CPrimitiveObject::new(
                "DV_TEXT",
                stated.clone(),
                CPrimitive::String { list: Vec::new() }
            )
            .occurrences(),
            Some(&MultiplicityInterval::OPTIONAL)
        );
        assert_eq!(
            ArchetypeSlot::new("CLUSTER", "id5", stated.clone())
                .unwrap()
                .occurrences(),
            Some(&MultiplicityInterval::OPTIONAL)
        );
        assert_eq!(
            CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.x.v1", stated)
                .unwrap()
                .occurrences(),
            Some(&MultiplicityInterval::OPTIONAL)
        );
    }

    #[test]
    fn a_cardinality_that_cannot_hold_its_children_is_refused() {
        let err = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::OPTIONAL),
            vec![element("at0001"), element("at0002")],
        )
        .unwrap_err();
        assert_eq!(
            err.reason,
            "children require more occurrences than the cardinality permits"
        );
    }

    fn element_with_occurrences(node_id: &str, occurrences: MultiplicityInterval) -> CObject {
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

    /// RCA-AGG-1 / RCA-TEST-2: the required-occurrence total is a checked sum.
    /// `u32::MAX` alone fits; one more required occurrence is the first total
    /// that does not, and it is refused with its own reason, not wrapped into a
    /// small total that would pass the cardinality check.
    #[test]
    fn required_occurrences_that_overflow_the_counter_are_refused() {
        let largest = MultiplicityInterval::new(u32::MAX, None).unwrap();
        let one = MultiplicityInterval::new(1, None).unwrap();
        let open = Cardinality::new(MultiplicityInterval::new(0, None).unwrap());
        assert!(
            CAttribute::container(
                "items",
                MultiplicityInterval::MANDATORY,
                open.clone(),
                vec![element_with_occurrences("at0001", largest.clone())],
            )
            .is_ok()
        );
        let err = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            open,
            vec![
                element_with_occurrences("at0001", largest),
                element_with_occurrences("at0002", one),
            ],
        )
        .unwrap_err();
        assert_eq!(
            err.reason,
            "the children's required occurrences do not fit a 32-bit count"
        );
    }

    /// `VACMCU`: a cardinality's finite upper bound must hold every child's
    /// own finite occurrences upper bound, independent of how the lower
    /// bounds sum — `a_cardinality_that_cannot_hold_its_children_is_refused`
    /// above covers the lower-bound sum; this is the other half.
    #[test]
    fn a_childs_occurrences_upper_bound_beyond_the_cardinality_is_refused() {
        let err = CAttribute::container(
            "items",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::new(0, Some(2)).unwrap()),
            vec![element_with_occurrences(
                "at0001",
                MultiplicityInterval::new(0, Some(10)).unwrap(),
            )],
        )
        .unwrap_err();
        assert_eq!(
            err.reason,
            "a child's occurrences upper bound exceeds the cardinality upper bound"
        );

        // The same child under a cardinality wide enough to hold it is fine.
        assert!(
            CAttribute::container(
                "items",
                MultiplicityInterval::MANDATORY,
                Cardinality::new(MultiplicityInterval::new(0, Some(10)).unwrap()),
                vec![element_with_occurrences(
                    "at0001",
                    MultiplicityInterval::new(0, Some(10)).unwrap(),
                )],
            )
            .is_ok()
        );

        // An unbounded cardinality holds any finite child upper bound.
        assert!(
            CAttribute::container(
                "items",
                MultiplicityInterval::MANDATORY,
                Cardinality::new(MultiplicityInterval::new(0, None).unwrap()),
                vec![element_with_occurrences(
                    "at0001",
                    MultiplicityInterval::new(0, Some(10)).unwrap(),
                )],
            )
            .is_ok()
        );
    }

    /// `VACSO`: a single-valued attribute holds at most one object, so a
    /// child declaring it may occur more than once is a constraint this
    /// attribute shape cannot satisfy — checked in `single`, not `container`,
    /// which legitimately holds children occurring more than once.
    #[test]
    fn a_single_valued_attributes_child_may_not_occur_more_than_once() {
        let err = CAttribute::single(
            "value",
            MultiplicityInterval::MANDATORY,
            vec![element_with_occurrences(
                "at0001",
                MultiplicityInterval::new(0, Some(2)).unwrap(),
            )],
        )
        .unwrap_err();
        assert_eq!(
            err.reason,
            "a single-valued attribute's child occurrences upper bound exceeds 1"
        );

        // Exactly 1 is fine, and so is unbounded-below-but-capped-at-1.
        assert!(
            CAttribute::single(
                "value",
                MultiplicityInterval::MANDATORY,
                vec![element_with_occurrences(
                    "at0001",
                    MultiplicityInterval::new(0, Some(1)).unwrap(),
                )],
            )
            .is_ok()
        );

        // A container attribute is not affected by VACSO at all: the same
        // child that VACSO refuses under `single` is fine under `container`.
        assert!(
            CAttribute::container(
                "items",
                MultiplicityInterval::MANDATORY,
                Cardinality::new(MultiplicityInterval::new(0, None).unwrap()),
                vec![element_with_occurrences(
                    "at0001",
                    MultiplicityInterval::new(0, Some(2)).unwrap(),
                )],
            )
            .is_ok()
        );
    }

    #[test]
    fn a_malformed_node_id_is_refused_at_construction() {
        assert!(
            CComplexObject::new(
                "ELEMENT",
                Some("node-4".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                Vec::new()
            )
            .is_err()
        );
        // The malformed code goes through a binding rather than sitting beside
        // the class name as a literal: `openehr-assets` counts **any** adjacent
        // pair of string literals shaped like a class and an invariant as a
        // citation (`lib:A-25`), deliberately, and a test that reads like
        // `SECTION.banana` would enter the invariant-coverage report as one.
        let malformed = "banana";
        assert!(
            ArchetypeSlot::new("SECTION", malformed, Some(MultiplicityInterval::OPTIONAL)).is_err()
        );
        let root = CArchetypeRoot::new(
            "SECTION",
            "openEHR-EHR-SECTION.x.v1",
            Some(MultiplicityInterval::MANDATORY),
        )
        .unwrap();
        assert!(root.with_node_id(malformed).is_err());
    }

    /// `ARCHETYPE_SLOT.is_closed` defaults `false` — a slot is open unless an
    /// author closes it — and `any_allowed()` is true exactly when nothing
    /// restricts the slot at all: no inclusion or exclusion assertion, and
    /// not closed. Each of the three ways to lose `any_allowed()` is checked
    /// on its own, since a fold over the three would hide which one actually
    /// flipped it.
    #[test]
    fn a_slot_defaults_open_and_any_allowed_tracks_all_three_restrictions() {
        let open =
            ArchetypeSlot::new("CLUSTER", "at0001", Some(MultiplicityInterval::OPTIONAL)).unwrap();
        assert!(!open.is_closed());
        assert!(open.any_allowed());

        let closed = open.clone().closed();
        assert!(closed.is_closed());
        assert!(!closed.any_allowed());

        let included = open
            .clone()
            .including("archetype_id/value matches {/.*blood_pressure.*/}");
        assert!(!included.is_closed());
        assert!(!included.any_allowed());

        let excluded = open.excluding("archetype_id/value matches {/.*experimental.*/}");
        assert!(!excluded.is_closed());
        assert!(!excluded.any_allowed());
    }

    #[test]
    fn a_slot_round_trips_through_canonical_json() {
        let slot = ArchetypeSlot::new("CLUSTER", "at0001", Some(MultiplicityInterval::OPTIONAL))
            .unwrap()
            .including("archetype_id/value matches {/openEHR-EHR-CLUSTER\\.device\\..*/}")
            .closed();
        let json = serde_json::to_value(&slot).unwrap();
        assert_eq!(json["is_closed"], serde_json::json!(true));
        let back: ArchetypeSlot = serde_json::from_value(json).unwrap();
        assert_eq!(back, slot);
    }

    #[test]
    fn a_slot_serialised_before_is_closed_existed_still_deserialises_as_open() {
        // `#[serde(default)]` on `is_closed`: JSON written by an earlier
        // version of this crate, before this field existed, carries no
        // `is_closed` key at all — it must still read, and read as the
        // AOM2-stated default of `false`, not refuse to deserialise.
        let json = serde_json::json!({
            "rm_type_name": "CLUSTER",
            "node_id": "at0001",
            "occurrences": { "lower": 0, "upper": 1 },
            "includes": [],
            "excludes": [],
        });
        let back: ArchetypeSlot = serde_json::from_value(json).unwrap();
        assert!(!back.is_closed());
        assert!(back.any_allowed());
    }

    #[test]
    fn a_filled_slot_can_carry_a_node_id_for_matching_against_its_siblings() {
        let root = CArchetypeRoot::new(
            "SECTION",
            "openEHR-EHR-SECTION.medications.v1",
            Some(MultiplicityInterval::MANDATORY),
        )
        .unwrap();
        assert!(root.node_id().is_none());
        let identified = root.with_node_id("id2").unwrap();
        assert_eq!(identified.node_id(), Some("id2"));
    }

    #[test]
    fn a_proxy_refuses_an_empty_target_path() {
        let err = CComplexObjectProxy::new(
            "ELEMENT",
            Some("at0010".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            "",
        )
        .unwrap_err();
        assert_eq!(err.reason, "empty target_path");
    }

    #[test]
    fn a_proxy_carries_its_target_path_and_is_reachable_through_cobject() {
        let proxy = CComplexObjectProxy::new(
            "ELEMENT",
            Some("at0010".to_owned()),
            Some(MultiplicityInterval::OPTIONAL),
            "/data[at0001]/events[at0002]/data[at0003]/items[at0004]",
        )
        .unwrap();
        assert_eq!(
            proxy.target_path(),
            "/data[at0001]/events[at0002]/data[at0003]/items[at0004]"
        );
        assert!(!proxy.use_target_occurrences());
        // `CObject`'s own dispatcher must see the same rm_type_name, node_id,
        // and occurrences a caller matching on `CObject::Complex`/`Primitive`
        // already relies on, or a container attribute mixing a proxy with
        // ordinary alternatives could not check it alongside them.
        let wrapped = CObject::Proxy(proxy);
        assert_eq!(wrapped.rm_type_name(), "ELEMENT");
        assert_eq!(wrapped.node_id(), Some("at0010"));
        assert_eq!(wrapped.occurrences(), Some(&MultiplicityInterval::OPTIONAL));
        assert!(wrapped.attributes().is_empty());
        assert!(wrapped.attribute_tuples().is_empty());
    }

    #[test]
    fn a_proxy_with_no_stated_occurrences_defers_to_its_target() {
        // AOM2's `use_target_occurrences()`: `Result = (occurrences = Void)`.
        let proxy = CComplexObjectProxy::new(
            "ELEMENT",
            Some("at0010".to_owned()),
            None,
            "/data[at0001]/events[at0002]",
        )
        .unwrap();
        assert!(proxy.use_target_occurrences());
        assert!(proxy.occurrences().is_none());
        assert!(CObject::Proxy(proxy).occurrences().is_none());
    }

    #[test]
    fn a_proxy_round_trips_through_canonical_json() {
        let proxy = CObject::Proxy(
            CComplexObjectProxy::new(
                "ELEMENT",
                Some("at0010".to_owned()),
                Some(MultiplicityInterval::MANDATORY),
                "/data[at0001]/events[at0002]",
            )
            .unwrap(),
        );
        let json = serde_json::to_value(&proxy).unwrap();
        assert_eq!(json["_type"], "C_COMPLEX_OBJECT_PROXY");
        let back: CObject = serde_json::from_value(json).unwrap();
        assert_eq!(back, proxy);
    }

    #[test]
    fn a_primitive_object_can_carry_a_node_id_readable_through_either_accessor() {
        let leaf = CPrimitiveObject::new(
            "DV_BOOLEAN",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Boolean {
                allow_true: true,
                allow_false: true,
            },
        );
        assert!(leaf.node_id().is_none());
        let identified = leaf.with_node_id("at0001").unwrap();
        assert_eq!(identified.node_id(), Some("at0001"));
        // `CObject::node_id` is what most callers use; it must see the same
        // value through the enum, not just through `CPrimitiveObject` itself.
        let wrapped = CObject::Primitive(identified);
        assert_eq!(wrapped.node_id(), Some("at0001"));
    }

    #[test]
    fn a_primitive_object_written_inline_carries_the_aom2_sentinel_node_id() {
        let leaf = CPrimitiveObject::new(
            "DV_BOOLEAN",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Boolean {
                allow_true: true,
                allow_false: true,
            },
        )
        .with_node_id(CPrimitiveObject::PRIMITIVE_NODE_ID)
        .unwrap();
        // `NodeIdSyntax::of` alone would reject this value — it is a literal
        // sentinel, not id-, at-, or ac-coded syntax — so accepting it here
        // is specifically what the `!=` short-circuit in `with_node_id` is
        // for, not something a bare `NodeIdSyntax::of` check would allow.
        assert!(NodeIdSyntax::of(CPrimitiveObject::PRIMITIVE_NODE_ID).is_none());
        assert_eq!(leaf.node_id(), Some("Primitive_node_id"));
    }

    #[test]
    fn a_primitive_object_refuses_a_node_id_that_is_neither_coded_nor_the_sentinel() {
        let leaf = CPrimitiveObject::new(
            "DV_BOOLEAN",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Boolean {
                allow_true: true,
                allow_false: true,
            },
        );
        // Bound rather than inlined for the same `lib:A-25` reason as the
        // malformed-node-id test above: a literal `"DV_BOOLEAN", "banana"`
        // pair would misread as a class/invariant citation.
        let malformed = "banana";
        assert!(leaf.with_node_id(malformed).is_err());
    }

    #[test]
    fn a_primitive_object_carries_an_assumed_value_of_the_matching_kind() {
        let leaf = CPrimitiveObject::new(
            "DV_COUNT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Integer {
                list: Vec::new(),
                range: None,
            },
        );
        assert!(leaf.assumed_value().is_none());
        let defaulted = leaf.with_assumed_value(PrimitiveValue::Integer(0));
        assert_eq!(defaulted.assumed_value(), Some(&PrimitiveValue::Integer(0)));
    }

    #[test]
    fn an_assumed_value_of_the_wrong_kind_is_carried_rather_than_refused() {
        // `Inv_valid_assumed_value` is deliberately not checked (see
        // `with_assumed_value`'s own doc comment) — a `Boolean` assumed value
        // attached to a `C_INTEGER` constraint is accepted exactly as given,
        // since the constructor sees no archetype to refuse it for.
        let leaf = CPrimitiveObject::new(
            "DV_COUNT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Integer {
                list: Vec::new(),
                range: None,
            },
        )
        .with_assumed_value(PrimitiveValue::Boolean(true));
        assert_eq!(leaf.assumed_value(), Some(&PrimitiveValue::Boolean(true)));
    }

    #[test]
    fn an_assumed_value_round_trips_through_canonical_json_and_omits_when_absent() {
        let with_value = CPrimitiveObject::new(
            "DV_TEXT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::String { list: Vec::new() },
        )
        .with_assumed_value(PrimitiveValue::Text("unknown".to_owned()));
        let json = serde_json::to_value(&with_value).unwrap();
        assert_eq!(json["assumed_value"], "unknown");
        let back: CPrimitiveObject = serde_json::from_value(json).unwrap();
        assert_eq!(back, with_value);

        let without_value = CPrimitiveObject::new(
            "DV_TEXT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::String { list: Vec::new() },
        );
        let json = serde_json::to_value(&without_value).unwrap();
        assert!(
            !json.as_object().unwrap().contains_key("assumed_value"),
            "an absent assumed_value was written as null instead of omitted"
        );
    }

    /// `is_enumerated_type_constraint` is absent by default (AOM2's own
    /// `Void`, not `false`), attached with the builder, and — since it is
    /// `0..1` and this crate never derives it on its own — carried exactly
    /// as given.
    #[test]
    fn is_enumerated_type_constraint_is_absent_by_default_and_carried_once_attached() {
        let bare = CPrimitiveObject::new(
            "DV_CODED_TEXT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Integer {
                list: vec![1, 2, 3],
                range: None,
            },
        );
        assert_eq!(bare.is_enumerated_type_constraint(), None);

        let marked = bare.with_is_enumerated_type_constraint(true);
        assert_eq!(marked.is_enumerated_type_constraint(), Some(true));
    }

    #[test]
    fn is_enumerated_type_constraint_round_trips_through_canonical_json_and_omits_when_absent() {
        let bare = CPrimitiveObject::new(
            "DV_CODED_TEXT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Integer {
                list: vec![1, 2, 3],
                range: None,
            },
        );
        let bare_json = serde_json::to_value(&bare).unwrap();
        assert!(
            !bare_json
                .as_object()
                .unwrap()
                .contains_key("is_enumerated_type_constraint"),
            "an absent is_enumerated_type_constraint was written as null instead of omitted"
        );
        assert_eq!(
            serde_json::from_value::<CPrimitiveObject>(bare_json).unwrap(),
            bare
        );

        let marked = bare.with_is_enumerated_type_constraint(true);
        let json = serde_json::to_value(&marked).unwrap();
        assert_eq!(json["is_enumerated_type_constraint"], true);
        assert_eq!(
            serde_json::from_value::<CPrimitiveObject>(json).unwrap(),
            marked
        );
    }

    #[test]
    fn a_primitive_object_serialised_before_is_enumerated_type_constraint_existed_still_deserialises()
     {
        // `#[serde(default)]`: a C_PRIMITIVE_OBJECT written by an earlier
        // version of this crate, before this field existed, carries no
        // such key at all — it must still read, as `None`.
        let json = serde_json::json!({
            "rm_type_name": "DV_CODED_TEXT",
            "occurrences": { "lower": 1, "upper": 1 },
            "constraint": { "_type": "C_INTEGER", "list": [1, 2, 3] },
        });
        let back: CPrimitiveObject = serde_json::from_value(json).unwrap();
        assert_eq!(back.is_enumerated_type_constraint(), None);
    }

    #[test]
    fn an_untagged_assumed_value_distinguishes_integer_from_real_by_json_shape() {
        // Order matters for `#[serde(untagged)]`: `Integer` is declared before
        // `Real`, so a whole-number JSON literal like `5` reads as
        // `PrimitiveValue::Integer`, and only a fractional one falls through
        // to `PrimitiveValue::Real`.
        let whole: PrimitiveValue = serde_json::from_str("5").unwrap();
        assert_eq!(whole, PrimitiveValue::Integer(5));
        let fractional: PrimitiveValue = serde_json::from_str("5.5").unwrap();
        assert_eq!(fractional, PrimitiveValue::Real("5.5".parse().unwrap()));
    }

    #[test]
    fn both_node_id_syntaxes_are_recognised_and_kept_apart() {
        assert_eq!(NodeIdSyntax::of("id1"), Some(NodeIdSyntax::Adl2));
        assert_eq!(NodeIdSyntax::of("at0000"), Some(NodeIdSyntax::Adl14));
        assert_eq!(NodeIdSyntax::specialisation_depth("id1.1.2"), 2);
        assert_eq!(NodeIdSyntax::specialisation_depth("at0004"), 0);
    }

    fn quantity_units_magnitude_row(units: &str, low: f64, high: f64) -> CPrimitiveTuple {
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
                            low.to_string().parse().unwrap(),
                            high.to_string().parse().unwrap(),
                        )
                        .unwrap(),
                    ),
                },
            ),
        ])
        .unwrap()
    }

    /// The `{units, magnitude}` example AOM2's own second-order-constraints
    /// section uses: `"deg F"` only with `32.0..212.0`, `"deg C"` only with
    /// `0.0..100.0`, never mixed — the reason a tuple exists at all rather
    /// than two independent `C_PRIMITIVE_OBJECT` lists.
    #[test]
    fn a_units_magnitude_tuple_pairs_each_unit_with_its_own_range() {
        let tuple = CAttributeTuple::new(
            vec![
                CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
                CAttribute::single("magnitude", MultiplicityInterval::MANDATORY, Vec::new())
                    .unwrap(),
            ],
            vec![
                quantity_units_magnitude_row("deg F", 32.0, 212.0),
                quantity_units_magnitude_row("deg C", 0.0, 100.0),
            ],
        )
        .unwrap();
        assert_eq!(tuple.members().len(), 2);
        assert_eq!(tuple.tuples().len(), 2);
    }

    #[test]
    fn a_tuple_row_with_the_wrong_arity_is_refused() {
        let two_members = vec![
            CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
            CAttribute::single("magnitude", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
        ];
        let one_value_row = CPrimitiveTuple::new(vec![CPrimitiveObject::new(
            "String",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::String {
                list: vec!["deg F".to_owned()],
            },
        )])
        .unwrap();
        let err = CAttributeTuple::new(two_members, vec![one_value_row]).unwrap_err();
        assert_eq!(
            err.reason,
            "a tuple row's arity does not match the number of co-varying attributes"
        );
    }

    #[test]
    fn a_primitive_tuple_with_no_members_is_refused() {
        // `C_PRIMITIVE_TUPLE.members` is `1..1` in AOM2 — mandatory — unlike
        // `C_ATTRIBUTE_TUPLE`'s own `members` and `tuples`, both `0..1`.
        let err = CPrimitiveTuple::new(Vec::new()).unwrap_err();
        assert_eq!(err.reason, "empty members");
    }

    #[test]
    fn an_attribute_tuple_with_no_rows_is_accepted() {
        // `tuples` is `0..1` — a tuple constraint naming its co-varying
        // attributes but no permitted combinations yet is unusual, not
        // invalid, and nothing in AOM2 requires at least one row.
        let tuple = CAttributeTuple::new(
            vec![CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap()],
            Vec::new(),
        )
        .unwrap();
        assert!(tuple.tuples().is_empty());
    }

    #[test]
    fn attribute_tuples_are_absent_by_default_and_attached_with_the_builder() {
        let bare = CComplexObject::new(
            "DV_QUANTITY",
            Some("id14".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            Vec::new(),
        )
        .unwrap();
        assert!(bare.attribute_tuples().is_empty());
        assert!(CObject::Complex(bare.clone()).attribute_tuples().is_empty());

        let tuple = CAttributeTuple::new(
            vec![
                CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new()).unwrap(),
                CAttribute::single("magnitude", MultiplicityInterval::MANDATORY, Vec::new())
                    .unwrap(),
            ],
            vec![quantity_units_magnitude_row("deg C", 0.0, 100.0)],
        )
        .unwrap();
        let with_tuple = bare.with_attribute_tuples(vec![tuple.clone()]);
        assert_eq!(with_tuple.attribute_tuples().len(), 1);
        assert_eq!(with_tuple.attribute_tuples()[0], tuple);
        // Reached the same way through `CObject`, which is what
        // `am::validate::walk_complex` actually calls.
        let wrapped = CObject::Complex(with_tuple.clone());
        assert_eq!(wrapped.attribute_tuples().len(), 1);
        assert_eq!(wrapped.attribute_tuples()[0], tuple);
    }

    #[test]
    fn an_attribute_tuple_round_trips_through_canonical_json() {
        let complex = CComplexObject::new(
            "DV_QUANTITY",
            Some("id14".to_owned()),
            Some(MultiplicityInterval::MANDATORY),
            Vec::new(),
        )
        .unwrap()
        .with_attribute_tuples(vec![
            CAttributeTuple::new(
                vec![
                    CAttribute::single("units", MultiplicityInterval::MANDATORY, Vec::new())
                        .unwrap(),
                    CAttribute::single("magnitude", MultiplicityInterval::MANDATORY, Vec::new())
                        .unwrap(),
                ],
                vec![quantity_units_magnitude_row("deg C", 0.0, 100.0)],
            )
            .unwrap(),
        ]);
        let json = serde_json::to_value(&complex).unwrap();
        let back: CComplexObject = serde_json::from_value(json).unwrap();
        assert_eq!(back, complex);
    }

    #[test]
    fn a_complex_object_serialised_before_attribute_tuples_existed_still_deserialises() {
        // `#[serde(default)]` on `attribute_tuples`: an archetype JSON written
        // by an earlier version of this crate, or by anything else emitting
        // AOM2 JSON without this field, must still read.
        let json = serde_json::json!({
            "rm_type_name": "OBSERVATION",
            "node_id": "id1",
            "occurrences": { "lower": 1, "upper": 1 },
            "attributes": [],
        });
        let back: CComplexObject = serde_json::from_value(json).unwrap();
        assert!(back.attribute_tuples().is_empty());
    }

    #[test]
    fn only_required_reports_that_the_constraint_actually_binds() {
        assert!(ConstraintStatus::Required.is_required());
        assert!(!ConstraintStatus::Extensible.is_required());
        assert!(!ConstraintStatus::Preferred.is_required());
        assert!(!ConstraintStatus::Example.is_required());
    }

    #[test]
    fn constraint_status_round_trips_through_canonical_json_and_omits_when_absent() {
        let with_status = CPrimitive::TerminologyCode {
            constraint: Some("ac0001".to_owned()),
            constraint_status: Some(ConstraintStatus::Extensible),
        };
        let json = serde_json::to_value(&with_status).unwrap();
        assert_eq!(json["constraint_status"], "Extensible");
        let back: CPrimitive = serde_json::from_value(json).unwrap();
        assert_eq!(back, with_status);

        let without_status = CPrimitive::TerminologyCode {
            constraint: Some("ac0001".to_owned()),
            constraint_status: None,
        };
        let json = serde_json::to_value(&without_status).unwrap();
        assert!(
            !json.as_object().unwrap().contains_key("constraint_status"),
            "an absent constraint_status was written as null instead of omitted"
        );
    }

    #[test]
    fn a_terminology_code_written_before_constraint_status_existed_still_deserialises() {
        // `#[serde(default)]`: JSON emitted by an earlier version of this
        // crate had no `constraint_status` key at all. It also had a
        // `code_list` key (`A-51`'s own residual, corrected in a second
        // pass) this variant no longer has a field for at all — absent any
        // `#[serde(deny_unknown_fields)]`, an unrecognised key is silently
        // ignored rather than refused, which is what lets this fixture
        // still deserialise instead of erroring.
        let json = serde_json::json!({
            "_type": "C_TERMINOLOGY_CODE",
            "constraint": "ac0001",
            "code_list": ["at0001", "at0002"],
        });
        let back: CPrimitive = serde_json::from_value(json).unwrap();
        assert_eq!(
            back,
            CPrimitive::TerminologyCode {
                constraint: Some("ac0001".to_owned()),
                constraint_status: None,
            }
        );
    }
}
