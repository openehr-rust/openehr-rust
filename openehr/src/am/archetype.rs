//! `ARCHETYPE`: the artefact itself.
//!
//! An archetype is an identifier, a constraint tree, and the terminology that
//! says what the tree's codes mean. This type holds those three and checks the
//! AOM2 validity conditions that can be decided from them alone.
//!
//! # What is checked here, and what needs something this crate does not have
//!
//! | AOM2 rule | Checked | Why |
//! | --- | --- | --- |
//! | `VARDT` — definition type matches the identifier | yes | both are in hand |
//! | `VARCN` — the root node's code is `id1` or `at0000`, one `.1` per level of specialisation, and is defined | yes | both are in hand |
//! | `VATID` — a node's code is defined, where AOM2 requires it | partly | AOM2 requires it under a container and nowhere else. A container is known here by its cardinality, so one whose cardinality the author omitted is not recognised (`K15.36`) |
//! | `VATDF` — every `at`-code a term constraint names is defined | partly | a code only a parent archetype can define is not looked up |
//! | `VACDF` — every `ac`-code a term constraint names is defined | yes | whether it has a value set here is a different question, and it need not |
//! | `VTLC`, `VTVSID`, `VTVSMD` — the terminology agrees with itself | yes | [`ArchetypeTerminology`]'s own rules, re-run for one that arrived as JSON |
//! | `VATCD` — code specialisation depth within the archetype's own | yes | derived from the root node's code (`A-171`) |
//! | `Inv_valid_assumed_value` — a `C_PRIMITIVE_OBJECT`'s `assumed_value` conforms to its own `constraint` | yes | needs the terminology, for a `C_TERMINOLOGY_CODE` naming an `ac`-code — `A-48`'s own residual, closed here rather than at `CPrimitiveObject::with_assumed_value`, which builds a node in isolation |
//! | `VSSM` — an ordering marker names a sibling the parent archetype has | partly | the marker needs a specialised archetype, and a sibling redefined here must be beside it; whether the parent has any other is not looked up (`K15.40`) |
//! | `VASID` — the `specialise` clause names the immediate parent | **no** | needs the parent artefact, which needs retrieval (`K15.24`) |
//! | `VACSD` — concept depth is one greater than the parent's | **no** | as above |
//!
//! The unchecked rules are stated rather than omitted, because an unenforced
//! rule that nobody wrote down reads as an enforced one (`C0.9`). For the ones
//! checked in part, [`Archetype::undefined_codes`] lists every code that was
//! let through undefined.

use crate::am::pattern;
use crate::am::{
    ArchetypeHrid, ArchetypeTerminology, CComplexObject, CObject, CPrimitive, CPrimitiveObject,
    MultiplicityInterval, NodeIdSyntax, PrimitiveValue, RmOverlay, RuleStatement,
};
use crate::base::{ArchetypeId, Date, DateTime, Duration, Time};
use crate::error::ParseError;
use core::cmp::Ordering;
use core::str::FromStr;
use serde::{Deserialize, Serialize};

/// A parsed, in-memory archetype.
///
/// ```
/// use openehr::am::{
///     Archetype, ArchetypeTerminology, CAttribute, CComplexObject, CObject,
///     MultiplicityInterval, TermDefinition,
/// };
/// use std::collections::BTreeMap;
///
/// let mut terms = BTreeMap::new();
/// terms.insert("id1".to_owned(), TermDefinition::new("Blood pressure", None).unwrap());
/// terms.insert("at0004".to_owned(), TermDefinition::new("Systolic", None).unwrap());
///
/// let systolic = CObject::Complex(
///     CComplexObject::new("ELEMENT", Some("at0004".to_owned()),
///         Some(MultiplicityInterval::MANDATORY), Vec::new()).unwrap(),
/// );
/// let definition = CComplexObject::new(
///     "OBSERVATION",
///     Some("id1".to_owned()),
///     Some(MultiplicityInterval::MANDATORY),
///     vec![CAttribute::single("data", MultiplicityInterval::MANDATORY, vec![systolic]).unwrap()],
/// ).unwrap();
///
/// let archetype = Archetype::new(
///     "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
///     definition,
///     ArchetypeTerminology::new("en", terms).unwrap(),
/// ).unwrap();
///
/// assert_eq!(archetype.rm_type_name(), "OBSERVATION");
/// assert_eq!(archetype.specialisation_depth(), 0);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// `archetype_id` and `parent_archetype_id` repeat the struct's name because
// AOM2 calls the attributes exactly that, and the serialised form has to match
// what an artefact carries. Renaming them to read better in Rust would break
// the correspondence with the class definition, which is the same trade
// `LINK.link_type` and `OBJECT_ID` already make here.
#[allow(clippy::struct_field_names)]
pub struct Archetype {
    archetype_id: ArchetypeHrid,
    parent_archetype_id: Option<ArchetypeId>,
    /// The AM release the artefact declares. Carried, not enforced (`K15.2`),
    /// on the same terms `S1.16` sets for `ARCHETYPED.rm_version`.
    adl_version: Option<String>,
    rm_release: Option<String>,
    is_template: bool,
    /// Set by [`Self::as_flat`]; left out when it is not, so what was written
    /// before the field existed reads and writes as it did.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    flattened: bool,
    definition: CComplexObject,
    terminology: ArchetypeTerminology,
    /// Authoring-tool visibility/aliasing statements for RM attributes
    /// outside the constrained structure. Not read by [`crate::am::validate`]
    /// — see [`RmOverlay`]'s own module documentation for why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rm_overlay: Option<RmOverlay>,
    /// Parsed `rules` statements (`K15.10`, `K15.50`). Carried losslessly;
    /// [`crate::am::validate`] reports any archetype with rules as unchecked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rules: Vec<RuleStatement>,
}

impl Archetype {
    /// Builds an archetype, checking the validity conditions listed in the
    /// module header.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] naming the AOM2 validity code that failed:
    ///
    /// - `VARDT` — the definition's RM type name is not the class the
    ///   identifier says the archetype constrains.
    /// - `VARCN` — the root node's code is not a concept code, or is not
    ///   defined.
    /// - `VATID` — a node under a container has a code that is not defined.
    /// - `VATDF`, `VACDF` — a `C_TERMINOLOGY_CODE` names an `at`- or `ac`-code
    ///   that is not defined.
    /// - `VATCD` — a code is specialised more deeply than the archetype is.
    /// - `VSSM` — an ordering marker (`after [id3]`) is in an archetype that is
    ///   not specialised, or names a node this one shows cannot be meant.
    /// - `VTLC`, `VTVSID`, `VTVSMD` — the terminology disagrees with itself.
    ///
    /// A code an ancestor could define is not refused for being undefined
    /// here. [`Self::undefined_codes`] lists those.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use openehr::am::{Archetype, ArchetypeTerminology, TermDefinition, parse_definition};
    ///
    /// let build = |id: &str, definition: &str| -> Result<_, Box<dyn std::error::Error>> {
    ///     let mut terms = BTreeMap::new();
    ///     for (code, text) in [("id1", "Device"), ("id2", "Serial number")] {
    ///         terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
    ///     }
    ///     let terminology = ArchetypeTerminology::new("en", terms)?;
    ///     Ok(Archetype::new(id.parse()?, parse_definition(definition)?, terminology))
    /// };
    /// let cluster = "CLUSTER[id1] matches { items cardinality matches {0..*} matches { ELEMENT[id2] } }";
    ///
    /// assert!(build("openEHR-EHR-CLUSTER.device.v1", cluster)?.is_ok());
    /// // The identifier says OBSERVATION; the definition constrains a CLUSTER.
    /// let vardt = build("openEHR-EHR-OBSERVATION.device.v1", cluster)?.unwrap_err();
    /// assert!(vardt.to_string().contains("VARDT"), "{vardt}");
    /// // id3 is used and never defined.
    /// let undefined = "CLUSTER[id1] matches { items cardinality matches {0..*} matches { ELEMENT[id3] } }";
    /// let vatid = build("openEHR-EHR-CLUSTER.device.v1", undefined)?.unwrap_err();
    /// assert!(vatid.to_string().contains("VATID"), "{vatid}");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        archetype_id: ArchetypeHrid,
        definition: CComplexObject,
        terminology: ArchetypeTerminology,
    ) -> Result<Self, ParseError> {
        let archetype = Self {
            archetype_id,
            parent_archetype_id: None,
            adl_version: None,
            rm_release: None,
            is_template: false,
            flattened: false,
            definition,
            terminology,
            rm_overlay: None,
            rules: Vec::new(),
        };
        archetype.check()?;
        Ok(archetype)
    }

    /// Records the parent this archetype specialises.
    ///
    /// **`VASID` and `VACSD` are not checked**: both compare this artefact with
    /// the parent artefact, and retrieving it is `K15.24`, which does not
    /// exist. [`flatten`](crate::am::flatten()) checks both, given the parent.
    #[must_use]
    pub fn specialising(mut self, parent: ArchetypeId) -> Self {
        self.parent_archetype_id = Some(parent);
        self
    }

    /// Records the ADL and RM versions the artefact declared.
    #[must_use]
    pub fn with_versions(
        mut self,
        adl_version: Option<String>,
        rm_release: Option<String>,
    ) -> Self {
        self.adl_version = adl_version;
        self.rm_release = rm_release;
        self
    }

    /// Marks this artefact as a template rather than a plain archetype.
    ///
    /// The flag is carried; **expanding** a template is `K15.14` and is not
    /// implemented, so nothing here treats a template differently from the
    /// archetype it is.
    #[must_use]
    pub const fn as_template(mut self) -> Self {
        self.is_template = true;
        self
    }

    /// States that this specialised archetype already holds everything its
    /// ancestors ask, not only what it changes.
    ///
    /// For one merged elsewhere: [`flatten`](crate::am::flatten()) says it of its own
    /// result. Nothing here checks the claim. An archetype read from a source file
    /// is not flat, and saying it is lets
    /// [`crate::am::validate_against_archetype`] pass a record its parent refuses.
    #[must_use]
    pub const fn as_flat(mut self) -> Self {
        self.flattened = true;
        self
    }

    /// This archetype with `definition` and `terminology` as its flat form.
    pub(super) fn with_flat_form(
        &self,
        definition: CComplexObject,
        terminology: ArchetypeTerminology,
    ) -> Result<Self, ParseError> {
        let flat = Self {
            flattened: true,
            definition,
            terminology,
            ..self.clone()
        };
        flat.check()?;
        Ok(flat)
    }

    /// Replaces the definition with an operational-template form whose
    /// `C_ARCHETYPE_ROOT` fillers carry already-validated component subtrees.
    pub(super) fn into_operational_form(mut self, definition: CComplexObject) -> Self {
        self.flattened = true;
        self.definition = definition;
        self
    }

    /// Builds a flat component archetype from an expanded `C_ARCHETYPE_ROOT`
    /// and its embedded `ArchetypeTerminology` for offline OPT2 validation.
    pub(super) fn from_component_root(
        archetype_id: ArchetypeHrid,
        root: &crate::am::CArchetypeRoot,
        terminology: ArchetypeTerminology,
    ) -> Self {
        Self {
            archetype_id,
            parent_archetype_id: None,
            adl_version: None,
            rm_release: None,
            is_template: false,
            flattened: true,
            definition: CComplexObject {
                rm_type_name: root.rm_type_name().to_owned(),
                node_id: root.node_id().map(ToOwned::to_owned),
                occurrences: root.occurrences().cloned(),
                attributes: root.attributes.clone(),
                attribute_tuples: Vec::new(),
                sibling_order: None,
            },
            terminology,
            rm_overlay: None,
            rules: Vec::new(),
        }
    }

    /// Attaches authoring-tool visibility/aliasing statements
    /// (`org.openehr.am.aom2.archetype.adoc`'s `rm_overlay`). See
    /// [`RmOverlay`]'s own module documentation for what reads it — nothing
    /// in this crate's own validation does.
    #[must_use]
    pub fn with_rm_overlay(mut self, rm_overlay: RmOverlay) -> Self {
        self.rm_overlay = Some(rm_overlay);
        self
    }

    /// Attaches parsed `rules` statements (`K15.50`). Validation reports any
    /// archetype carrying non-empty rules as unchecked (`K15.10`).
    #[must_use]
    pub fn with_rules(mut self, rules: Vec<RuleStatement>) -> Self {
        self.rules = rules;
        self
    }

    /// The archetype's parsed `rules` statements, if any (`K15.50`).
    #[must_use]
    pub fn rules(&self) -> &[RuleStatement] {
        &self.rules
    }

    /// The archetype identifier — `ARCHETYPE.archetype_id: ARCHETYPE_HRID`
    /// (`org.openehr.am.aom2.archetype.adoc`), the archetype's own declared
    /// identity, distinct from [`crate::base::ArchetypeId`], the narrower
    /// runtime form `ARCHETYPED.archetype_id` carries on Reference Model
    /// data (see [`ArchetypeHrid`]'s own module documentation for exactly
    /// what separates the two).
    #[must_use]
    pub const fn archetype_id(&self) -> &ArchetypeHrid {
        &self.archetype_id
    }

    /// The parent this archetype specialises, if it declared one.
    #[must_use]
    pub const fn parent_archetype_id(&self) -> Option<&ArchetypeId> {
        self.parent_archetype_id.as_ref()
    }

    /// The RM class this archetype constrains.
    #[must_use]
    pub fn rm_type_name(&self) -> &str {
        self.definition.rm_type_name()
    }

    /// The constraint tree.
    #[must_use]
    pub const fn definition(&self) -> &CComplexObject {
        &self.definition
    }

    /// The terminology.
    #[must_use]
    pub const fn terminology(&self) -> &ArchetypeTerminology {
        &self.terminology
    }

    /// Whether the artefact declared itself a template.
    #[must_use]
    pub const fn is_template(&self) -> bool {
        self.is_template
    }

    /// The authoring-tool visibility overlay, if [`Self::with_rm_overlay`]
    /// attached one.
    #[must_use]
    pub const fn rm_overlay(&self) -> Option<&RmOverlay> {
        self.rm_overlay.as_ref()
    }

    /// How deep in a specialisation hierarchy this archetype sits, derived from
    /// its root node's code as AOM2 defines it: `id1` is 0, `id1.1` is 1
    /// (`A-171`).
    ///
    /// Only where the root carries no code is the name counted instead, one
    /// level for each hyphen, which was how ADL 1.4 wrote the lineage.
    #[must_use]
    pub fn specialisation_depth(&self) -> usize {
        self.definition.node_id().map_or_else(
            || self.archetype_id.specialisations().count(),
            NodeIdSyntax::specialisation_depth,
        )
    }

    /// Whether the definition is complete by itself: the archetype specialises
    /// nothing, or its maker said so with [`Self::as_flat`].
    ///
    /// The opposite is AOM2's `is_differential`, for a specialised archetype. For
    /// one with no parent the two forms are the same.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.flattened || (self.parent_archetype_id.is_none() && self.specialisation_depth() == 0)
    }

    /// Every node identifier the definition uses, in document order.
    #[must_use]
    pub fn node_ids(&self) -> Vec<&str> {
        let mut out = Vec::new();
        if let Some(id) = self.definition.node_id() {
            out.push(id);
        }
        collect_from_attributes(self.definition.attributes(), &mut out);
        out
    }

    /// Every code the definition uses that this archetype's terminology does
    /// not define, in document order: node identifiers, and the `at`-codes term
    /// constraints name.
    ///
    /// [`Self::check`] refuses such a code wherever AOM2 requires the
    /// definition and this artefact alone can show it missing. What is listed
    /// here for an archetype that passed is the rest: a node whose meaning its
    /// attribute gives, or a code only a parent archetype can define.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use openehr::am::{Archetype, ArchetypeTerminology, TermDefinition, parse_definition};
    ///
    /// let terms = BTreeMap::from([("id1".to_owned(), TermDefinition::new("Weight", None)?)]);
    /// let weight = Archetype::new(
    ///     "openEHR-EHR-ELEMENT.weight.v1".parse()?,
    ///     // One `DV_QUANTITY` under a single-valued attribute needs no term.
    ///     parse_definition("ELEMENT[id1] matches { value matches { DV_QUANTITY[id2] } }")?,
    ///     ArchetypeTerminology::new("en", terms)?,
    /// )?;
    /// assert_eq!(weight.undefined_codes(), ["id2"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn undefined_codes(&self) -> Vec<&str> {
        let mut codes = self.node_ids();
        codes.extend(
            terminology_constraints(
                self.definition.attributes(),
                self.definition.attribute_tuples(),
            )
            .into_iter()
            .filter(|code| code.starts_with("at")),
        );
        codes.retain(|code| {
            *code != CPrimitiveObject::PRIMITIVE_NODE_ID && !self.terminology.defines(code)
        });
        codes
    }

    /// Re-runs the construction-time checks.
    ///
    /// # Errors
    ///
    /// As [`Archetype::new`]. This exists because `Deserialize` writes fields
    /// straight in and never calls a constructor (`L10.1a`): an archetype that
    /// arrived as JSON has passed no gate until this is called, exactly as an
    /// RM object has passed none until [`crate::validation::Validate::validate`]
    /// is.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use openehr::am::{Archetype, ArchetypeTerminology, TermDefinition, parse_definition};
    ///
    /// let mut terms = BTreeMap::new();
    /// for (code, text) in [("id1", "Device"), ("id2", "Serial number")] {
    ///     terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
    /// }
    /// let device = Archetype::new(
    ///     "openEHR-EHR-CLUSTER.device.v1".parse()?,
    ///     parse_definition("CLUSTER[id1] matches { items matches { ELEMENT[id2] } }")?,
    ///     ArchetypeTerminology::new("en", terms)?,
    /// )?;
    /// assert!(device.check().is_ok());
    ///
    /// // The same archetype as JSON, its identifier now naming another class.
    /// // Reading it runs no constructor, so it reads; `check` is the gate.
    /// let mut json = serde_json::to_value(&device)?;
    /// json["archetype_id"]["rm_class"] = "OBSERVATION".into();
    /// let read: Archetype = serde_json::from_value(json)?;
    /// let vardt = read.check().unwrap_err();
    /// assert!(vardt.to_string().contains("VARDT"), "{vardt}");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn check(&self) -> Result<(), ParseError> {
        // VARDT: the outer type name is the class the identifier names.
        if self.definition.rm_type_name() != self.archetype_id.rm_class() {
            // A class name is design-time vocabulary, so the error may say it.
            return Err(ParseError::new(
                "ARCHETYPE",
                "VARDT",
                self.definition.rm_type_name(),
            ));
        }

        self.terminology.check()?;

        // VATCD: a code may not be specialised more deeply than its archetype.
        let depth = self.specialisation_depth();
        for code in self.node_ids() {
            if NodeIdSyntax::specialisation_depth(code) > depth {
                return Err(ParseError::new("ARCHETYPE", "VATCD", code));
            }
        }

        // VSSM: AOM2 states it over the parent's flat form, which is not in hand.
        if let Some(code) = misplaced_order(self.definition.attributes(), depth) {
            return Err(ParseError::new("ARCHETYPE", "VSSM", code));
        }

        // VARCN: the root's code has the one form AOM2 allows, and is defined
        // here, whatever a parent defines.
        if let Some(root) = self.definition.node_id()
            && !(is_concept_code(root) && self.terminology.defines(root))
        {
            return Err(ParseError::new("ARCHETYPE", "VARCN", root));
        }

        // A code less specialised than the archetype was introduced by an
        // ancestor, whose terminology is not in hand. AOM2 states these two
        // rules over the flattened form, so such a code is not decided here
        // (`undefined_codes` lists it). A flat archetype has every ancestor's.
        let missing = |code: &str| {
            !self.terminology.defines(code)
                && (self.is_flat() || NodeIdSyntax::specialisation_depth(code) >= depth)
        };
        let mut required = Vec::new();
        codes_needing_a_definition(self.definition.attributes(), &mut required);
        if let Some(code) = required.into_iter().find(|code| missing(code)) {
            return Err(ParseError::new("ARCHETYPE", "VATID", code));
        }

        // VATDF, VACDF: the codes a term constraint names. AOM2 asks for an
        // ac-code in the *current* archetype's terminology, so no ancestor is
        // allowed for.
        for code in terminology_constraints(
            self.definition.attributes(),
            self.definition.attribute_tuples(),
        ) {
            if code.starts_with("ac") {
                if !self.terminology.defines(code) {
                    return Err(ParseError::new("ARCHETYPE", "VACDF", code));
                }
            } else if missing(code) {
                return Err(ParseError::new("ARCHETYPE", "VATDF", code));
            }
        }

        // Inv_valid_assumed_value: a primitive object's assumed_value, if it
        // has one, must conform to its own constraint.
        let mut mismatches = Vec::new();
        assumed_value_mismatches(
            self.definition.attributes(),
            &self.terminology,
            &mut mismatches,
        );
        if let Some(node_id) = mismatches.first() {
            return Err(ParseError::new(
                "ARCHETYPE",
                "Inv_valid_assumed_value",
                node_id,
            ));
        }

        Ok(())
    }
}

/// Walks attributes depth-first, collecting node identifiers.
fn collect_from_attributes<'a>(attributes: &'a [crate::am::CAttribute], out: &mut Vec<&'a str>) {
    for attribute in attributes {
        for child in attribute.children() {
            if let Some(id) = child.node_id() {
                out.push(id);
            }
            collect_from_attributes(child.attributes(), out);
        }
    }
}

/// The first ordering marker that cannot be right whatever the parent holds
/// (`K15.40`). `depth` is the archetype's own.
///
/// The marker names a node of the parent, or that node redefined here. So there
/// is a parent; the code is no deeper than this archetype; and one at this
/// archetype's own depth is a redefinition beside the marker, not an addition.
fn misplaced_order(attributes: &[crate::am::CAttribute], depth: usize) -> Option<&str> {
    attributes.iter().find_map(|attribute| {
        let siblings = attribute.children();
        siblings.iter().find_map(|child| {
            let wrong = child
                .sibling_order()
                .map(crate::am::SiblingOrder::sibling_node_id)
                .filter(
                    |code| match NodeIdSyntax::specialisation_depth(code).cmp(&depth) {
                        Ordering::Less => false,
                        Ordering::Greater => true,
                        Ordering::Equal => {
                            is_added(code) || !siblings.iter().any(|s| s.node_id() == Some(code))
                        }
                    },
                );
            wrong.or_else(|| misplaced_order(child.attributes(), depth))
        })
    })
}

/// Whether `code` names a node its own archetype added, not one it redefined:
/// every level above its own is zero (`id0.32`). A code of an archetype that is
/// not specialised is always an addition.
fn is_added(code: &str) -> bool {
    let inherited = code.rsplit_once('.').map_or("", |(above, _)| above);
    inherited
        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .split('.')
        .all(|level| level.trim_start_matches('0').is_empty())
}

/// Whether `code` can be an archetype's concept code: `id1` or `at0000`, then
/// one `.1` for each level of specialisation (`VARCN`).
fn is_concept_code(code: &str) -> bool {
    ["id1", "at0000"].iter().any(|root| {
        code.strip_prefix(root)
            .is_some_and(|levels| levels.replace(".1", "").is_empty())
    })
}

/// Every node identifier AOM2 requires a term definition for, below the root
/// (`K15.36`): those under a container attribute. ADL 2 §4.3 asks for one on
/// alternatives under a single-valued attribute too, and AOM2 §4.2 says those
/// are optional. The two disagree, and AOM2 owns the validity rules
/// (`spec/ambiguities.md`).
///
/// A container is one that states a cardinality or that the Reference Model makes
/// one (`K15.39`).
fn codes_needing_a_definition<'a>(attributes: &'a [crate::am::CAttribute], out: &mut Vec<&'a str>) {
    for attribute in attributes {
        let needed = attribute.is_multiple();
        for child in attribute.children() {
            if needed && let Some(id) = child.node_id() {
                // AOM2 gives every inline primitive this one code, and no term.
                if id != CPrimitiveObject::PRIMITIVE_NODE_ID {
                    out.push(id);
                }
            }
            codes_needing_a_definition(child.attributes(), out);
        }
    }
}

/// Every `at`- or `ac`-code a terminology constraint in the tree names, those
/// in a tuple's rows included: an ordinal's codes are written there. Any other
/// text is not one of the archetype's own codes and is left to the caller of
/// `validate`.
pub(super) fn terminology_constraints<'a>(
    attributes: &'a [crate::am::CAttribute],
    tuples: &'a [crate::am::CAttributeTuple],
) -> Vec<&'a str> {
    let named = |primitive: &'a CPrimitiveObject| match primitive.constraint() {
        CPrimitive::TerminologyCode {
            constraint: Some(code),
            ..
        } if code.starts_with("ac") || code.starts_with("at") => Some(code.as_str()),
        _ => None,
    };
    let mut out = Vec::new();
    for tuple in tuples {
        for row in tuple.tuples() {
            out.extend(row.members().iter().filter_map(named));
        }
    }
    for attribute in attributes {
        for child in attribute.children() {
            if let CObject::Primitive(primitive) = child {
                out.extend(named(primitive));
            }
            out.extend(terminology_constraints(
                child.attributes(),
                child.attribute_tuples(),
            ));
        }
    }
    out
}

/// The node identifier of every primitive object in the tree whose
/// `assumed_value` does not conform to its own `constraint` —
/// `Inv_valid_assumed_value`. `"<unidentified>"` stands in for a node with
/// no `node_id` of its own (a hand-built object with no `with_node_id` call;
/// AOM2 requires one, `A-46`'s own residual, so this only happens with a
/// deliberately malformed in-memory tree).
fn assumed_value_mismatches<'a>(
    attributes: &'a [crate::am::CAttribute],
    terminology: &ArchetypeTerminology,
    out: &mut Vec<&'a str>,
) {
    for attribute in attributes {
        for child in attribute.children() {
            if let CObject::Primitive(primitive) = child
                && let Some(value) = primitive.assumed_value()
                && !assumed_value_conforms(primitive.constraint(), value, terminology)
            {
                out.push(primitive.node_id().unwrap_or("<unidentified>"));
            }
            assumed_value_mismatches(child.attributes(), terminology, out);
        }
    }
}

/// Whether `value` satisfies `constraint` — AOM2's own `C_PRIMITIVE_OBJECT
/// .valid_value`, the function `Inv_valid_assumed_value` calls
/// (`org.openehr.am.aom2.c_primitive_object.adoc`). `terminology` matters
/// only for a `C_TERMINOLOGY_CODE` naming an `ac`-code; every other kind
/// decides on its own.
///
/// A kind mismatch — a `Boolean` value against a `C_INTEGER` constraint,
/// say — does not conform. `PrimitiveValue::Text` stands in for `C_STRING`,
/// `C_DATE`, `C_TIME`, `C_DATE_TIME`, `C_DURATION`, and `C_TERMINOLOGY_CODE`
/// alike ([`PrimitiveValue`]'s own module documentation), so which of those
/// five a given `Text` means is decided here by which `CPrimitive` variant
/// it is paired with, the same way [`crate::am::validate`] decides for RM
/// data. `CPrimitive::Unsupported` is excluded rather than treated as a pass
/// or a failure — this crate cannot interpret it, so neither claim is
/// verified, the same reasoning that leaves `VASID`/`VACSD` unchecked above
/// rather than guessed.
fn assumed_value_conforms(
    constraint: &CPrimitive,
    value: &PrimitiveValue,
    terminology: &ArchetypeTerminology,
) -> bool {
    match (constraint, value) {
        (
            CPrimitive::Boolean {
                allow_true,
                allow_false,
            },
            PrimitiveValue::Boolean(b),
        ) => {
            if *b {
                *allow_true
            } else {
                *allow_false
            }
        }
        (CPrimitive::String { list }, PrimitiveValue::Text(s)) => {
            // Only a value shown to be wrong is refused: an expression this
            // crate cannot read may allow it.
            pattern::allows(list, s).unwrap_or(true)
        }
        (CPrimitive::Integer { list, range }, PrimitiveValue::Integer(n)) => {
            (list.is_empty() || list.contains(n)) && range.as_ref().is_none_or(|r| r.contains(n))
        }
        (CPrimitive::Real { list, range }, PrimitiveValue::Real(r)) => {
            (list.is_empty()
                || list
                    .iter()
                    .any(|item| item.semantic_cmp(r) == Some(Ordering::Equal)))
                && range.as_ref().is_none_or(|iv| iv.contains(r))
        }
        (CPrimitive::TerminologyCode { constraint, .. }, PrimitiveValue::Text(code)) => {
            match constraint.as_deref() {
                None | Some("") => true,
                // With no value set here the set is external, or a parent's:
                // nothing in hand can show the assumed value to be outside it.
                Some(c) if c.starts_with("ac") => terminology
                    .value_set(c)
                    .is_none_or(|set| set.contains(code)),
                Some(c) => code == c,
            }
        }
        (CPrimitive::Date { range, .. }, PrimitiveValue::Text(s)) => Date::from_str(s)
            .is_ok_and(|d| range.is_empty() || range.iter().any(|r| r.contains(&d))),
        (CPrimitive::Time { range, .. }, PrimitiveValue::Text(s)) => Time::from_str(s)
            .is_ok_and(|t| range.is_empty() || range.iter().any(|r| r.contains(&t))),
        (CPrimitive::DateTime { range, .. }, PrimitiveValue::Text(s)) => DateTime::from_str(s)
            .is_ok_and(|dt| range.is_empty() || range.iter().any(|r| r.contains(&dt))),
        (CPrimitive::Duration { range, .. }, PrimitiveValue::Text(s)) => Duration::from_str(s)
            .is_ok_and(|d| range.is_empty() || range.iter().any(|r| r.contains(&d))),
        (CPrimitive::Unsupported { .. }, _) => true,
        _ => false,
    }
}

/// The occurrences of the definition root, which AOM2 fixes at exactly one.
///
/// Exposed as a constant rather than written inline at the two places that need
/// it, because "the root occurs once" is a rule and a literal `1..1` in two
/// files is a rule stated twice (`W0.1`).
pub const ROOT_OCCURRENCES: MultiplicityInterval = MultiplicityInterval::MANDATORY;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::am::{
        CAttribute, CAttributeTuple, CPrimitive, CPrimitiveObject, CPrimitiveTuple, Cardinality,
        RmAttributeVisibility, RmOverlay, TermDefinition, VersionStatus, VisibilityType,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn terms(codes: &[&str]) -> BTreeMap<String, TermDefinition> {
        codes
            .iter()
            .map(|code| {
                (
                    (*code).to_owned(),
                    TermDefinition::new(format!("term {code}"), None).unwrap(),
                )
            })
            .collect()
    }

    fn observation(node_ids: &[&str], children: Vec<CObject>) -> CComplexObject {
        let _ = node_ids;
        CComplexObject::new(
            "OBSERVATION",
            Some("id1".to_owned()),
            Some(ROOT_OCCURRENCES),
            vec![CAttribute::single("data", MultiplicityInterval::MANDATORY, children).unwrap()],
        )
        .unwrap()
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
    fn a_definition_constraining_the_wrong_rm_class_is_refused() {
        let definition = CComplexObject::new(
            "EVALUATION",
            Some("id1".to_owned()),
            Some(ROOT_OCCURRENCES),
            Vec::new(),
        )
        .unwrap();
        let err = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            definition,
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VARDT", "EVALUATION"));
    }

    /// An `OBSERVATION` whose root is `root` and whose `data` attribute is a
    /// container, so that its children need terms.
    fn contained(root: &str, children: Vec<CObject>) -> CComplexObject {
        let data = CAttribute::container(
            "data",
            MultiplicityInterval::MANDATORY,
            Cardinality::new(MultiplicityInterval::at_least(0).unwrap()),
            children,
        )
        .unwrap();
        CComplexObject::new(
            "OBSERVATION",
            Some(root.to_owned()),
            Some(ROOT_OCCURRENCES),
            vec![data],
        )
        .unwrap()
    }

    fn build(definition: CComplexObject, codes: &[&str]) -> Result<Archetype, ParseError> {
        Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            definition,
            ArchetypeTerminology::new("en", terms(codes)).unwrap(),
        )
    }

    fn coded(constraint: &str) -> CPrimitiveObject {
        CPrimitiveObject::new(
            "DV_CODED_TEXT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::TerminologyCode {
                constraint: Some(constraint.to_owned()),
                constraint_status: None,
            },
        )
    }

    /// `K15.36`, `A-170`: AOM2 requires a term for a node under a container
    /// and not for one under a single-valued attribute, whose meaning the
    /// attribute gives. Every such node used to be refused, as `VATDF`.
    #[test]
    fn a_node_needs_a_term_under_a_container_and_nowhere_else() {
        let err = build(contained("id1", vec![element("id4")]), &["id1"]).unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VATID", "id4"));
        let defined = build(contained("id1", vec![element("id4")]), &["id1", "id4"]).unwrap();
        assert!(defined.undefined_codes().is_empty());

        // One child, then two alternatives, of a single-valued attribute.
        let one = build(observation(&[], vec![element("id4")]), &["id1"]).unwrap();
        assert_eq!(one.undefined_codes(), ["id4"]);
        let two = observation(&[], vec![element("id4"), element("id5")]);
        assert_eq!(
            build(two, &["id1"]).unwrap().undefined_codes(),
            ["id4", "id5"]
        );
    }

    /// The rule reaches a container below a single-valued attribute.
    #[test]
    fn a_nested_container_node_needs_a_term_too() {
        let inner = contained("id2", vec![element("id4")]);
        let outer = |inner| observation(&[], vec![CObject::Complex(inner)]);
        let err = build(outer(inner.clone()), &["id1"]).unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VATID", "id4"));
        assert!(build(outer(inner), &["id1", "id4"]).is_ok());
    }

    /// AOM2 gives every inline primitive one code, which has no term.
    #[test]
    fn a_primitives_fixed_code_needs_no_term() {
        let flag = CPrimitiveObject::new(
            "DV_BOOLEAN",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Boolean {
                allow_true: true,
                allow_false: true,
            },
        )
        .with_node_id(CPrimitiveObject::PRIMITIVE_NODE_ID)
        .unwrap();
        let archetype = build(contained("id1", vec![CObject::Primitive(flag)]), &["id1"]).unwrap();
        assert!(archetype.undefined_codes().is_empty());
    }

    /// `VARCN`: the root's code is `id1` or `at0000` and one `.1` a level, and
    /// is defined here.
    #[test]
    fn the_root_carries_a_defined_concept_code() {
        for root in ["id1", "at0000", "id1.1", "id1.1.1", "at0000.1"] {
            assert!(
                build(contained(root, Vec::new()), &[root]).is_ok(),
                "{root}"
            );
            let err = build(contained(root, Vec::new()), &["id9"]).unwrap_err();
            assert_eq!((err.reason, err.input.as_str()), ("VARCN", root));
        }
        for root in ["id2", "at0004", "id1.2", "id11", "ac1", "id1.1.0"] {
            let err = build(contained(root, Vec::new()), &[root]).unwrap_err();
            assert_eq!(err.reason, "VARCN", "{root}");
        }
    }

    /// A specialised archetype holds only what it changes, so a code from an
    /// earlier level is its ancestor's to define. It is listed, not refused; a
    /// code of the archetype's own level has nobody else to define it.
    #[test]
    fn a_code_an_ancestor_could_define_is_listed_and_not_refused() {
        let inherited = contained(
            "id1.1",
            vec![element("id4"), CObject::Primitive(coded("at7"))],
        );
        let archetype = build(inherited, &["id1.1"]).unwrap();
        assert_eq!(archetype.undefined_codes(), ["id4", "at7"]);

        let own_node = contained("id1.1", vec![element("id0.4")]);
        assert_eq!(build(own_node, &["id1.1"]).unwrap_err().reason, "VATID");
        let own_value = contained("id1.1", vec![CObject::Primitive(coded("at0.7"))]);
        assert_eq!(build(own_value, &["id1.1"]).unwrap_err().reason, "VATDF");
    }

    /// `VATDF` is about the value codes a term constraint names, which nothing
    /// checked (`A-170`): in an attribute, and in a tuple's row, where an
    /// ordinal's codes are.
    #[test]
    fn a_value_code_a_constraint_names_is_defined() {
        let direct = |code| observation(&[], vec![CObject::Primitive(coded(code))]);
        let err = build(direct("at7"), &["id1"]).unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VATDF", "at7"));
        assert!(build(direct("at7"), &["id1", "at7"]).is_ok());

        let symbol = CAttribute::single("symbol", MultiplicityInterval::MANDATORY, Vec::new());
        let row = CPrimitiveTuple::new(vec![coded("at8")]).unwrap();
        let tuple = CAttributeTuple::new(vec![symbol.unwrap()], vec![row]).unwrap();
        let ordinal = |tuples| {
            let object = CComplexObject::new("DV_ORDINAL", None, None, Vec::new()).unwrap();
            observation(
                &[],
                vec![CObject::Complex(object.with_attribute_tuples(tuples))],
            )
        };
        let err = build(ordinal(vec![tuple.clone()]), &["id1"]).unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VATDF", "at8"));
        assert!(build(ordinal(vec![tuple]), &["id1", "at8"]).is_ok());

        // Not one of the archetype's own codes, so no rule here is about it.
        assert!(build(direct("271649006"), &["id1"]).is_ok());
    }

    #[test]
    fn node_ids_does_not_invent_an_identifier_for_an_uncoded_root() {
        let archetype = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            CComplexObject::new("OBSERVATION", None, Some(ROOT_OCCURRENCES), Vec::new()).unwrap(),
            // A terminology must define at least one term even though this
            // uncoded constraint tree refers to none of them.
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap();
        assert!(archetype.node_ids().is_empty());
    }

    /// `A-69`: `Archetype.archetype_id` is `ArchetypeHrid`
    /// (`ARCHETYPE.archetype_id: ARCHETYPE_HRID`), not `base::ArchetypeId`
    /// — so a namespaced or prerelease-suffixed identifier, which
    /// `ArchetypeId::from_str` refuses (`A-49`'s own finding), is now
    /// something `Archetype::new` can actually hold, not merely something
    /// this crate's other readers can lex and then have nowhere to put.
    #[test]
    fn a_namespaced_and_a_prerelease_archetype_id_are_held_not_just_lexed() {
        let namespaced = Archetype::new(
            "acme.health::openEHR-EHR-OBSERVATION.blood_pressure.v1"
                .parse()
                .unwrap(),
            observation(&[], Vec::new()),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap();
        assert_eq!(namespaced.archetype_id().namespace(), Some("acme.health"));

        let prerelease = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v1.8.2-rc.4"
                .parse()
                .unwrap(),
            observation(&[], Vec::new()),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap();
        assert_eq!(
            prerelease.archetype_id().version_status(),
            VersionStatus::ReleaseCandidate
        );
    }

    /// `A-171`: the depth is the concept code's, as AOM2 defines it. ADL 2 does
    /// not write the lineage into the name, so a hyphen there says nothing.
    /// Only a root with no code at all leaves the name to go by.
    #[test]
    fn specialisation_depth_is_the_concept_codes() {
        let depth = |name: &str, root: Option<&str>| {
            let definition = CComplexObject::new(
                "OBSERVATION",
                root.map(str::to_owned),
                Some(ROOT_OCCURRENCES),
                Vec::new(),
            );
            Archetype::new(
                format!("openEHR-EHR-OBSERVATION.{name}.v2")
                    .parse()
                    .unwrap(),
                definition.unwrap(),
                ArchetypeTerminology::new("en", terms(&[root.unwrap_or("id1")])).unwrap(),
            )
            .unwrap()
            .specialisation_depth()
        };
        assert_eq!(depth("blood_pressure", Some("id1")), 0);
        assert_eq!(depth("ambulatory", Some("id1.1")), 1);
        assert_eq!(depth("ambulatory", Some("at0000.1.1")), 2);
        assert_eq!(depth("blood_pressure-ambulatory", Some("id1")), 0);
        assert_eq!(depth("blood_pressure", None), 0);
        assert_eq!(depth("blood_pressure-ambulatory", None), 1);
    }

    #[test]
    fn a_code_specialised_deeper_than_its_archetype_is_refused() {
        let err = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], vec![element("id2.1")]),
            ArchetypeTerminology::new("en", terms(&["id1", "id2.1"])).unwrap(),
        )
        .unwrap_err();
        assert_eq!(err.reason, "VATCD");

        // The same code is legitimate one specialisation level down.
        assert!(
            build(
                contained("id1.1", vec![element("id2.1")]),
                &["id1.1", "id2.1"]
            )
            .is_ok()
        );
    }

    #[test]
    fn a_terminology_constraint_naming_an_undefined_ac_code_is_refused() {
        let named = |root| {
            CComplexObject::new(
                "OBSERVATION",
                Some(String::from(root)),
                Some(ROOT_OCCURRENCES),
                vec![
                    CAttribute::single(
                        "data",
                        MultiplicityInterval::MANDATORY,
                        vec![CObject::Primitive(coded("ac0001"))],
                    )
                    .unwrap(),
                ],
            )
            .unwrap()
        };
        let err = build(named("id1"), &["id1"]).unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VACDF", "ac0001"));
        // The rule names the *current* archetype's terminology, so being
        // specialised is no excuse.
        assert_eq!(
            build(named("id1.1"), &["id1.1"]).unwrap_err().reason,
            "VACDF"
        );

        // Defined, with no value set: its members are in an external
        // terminology or a parent. That is allowed (`K15.36`).
        assert!(build(named("id1"), &["id1", "ac0001"]).is_ok());
    }

    #[test]
    fn an_assumed_value_of_the_matching_kind_and_in_range_is_accepted() {
        let leaf = CObject::Primitive(
            CPrimitiveObject::new(
                "DV_COUNT",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Integer {
                    list: Vec::new(),
                    range: Some(crate::base::Interval::closed(0, 10).unwrap()),
                },
            )
            .with_assumed_value(crate::am::PrimitiveValue::Integer(5)),
        );
        assert!(
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![leaf]),
                ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
            )
            .is_ok()
        );
    }

    #[test]
    fn an_assumed_value_outside_its_own_range_is_refused() {
        let leaf = CObject::Primitive(
            CPrimitiveObject::new(
                "DV_COUNT",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Integer {
                    list: Vec::new(),
                    range: Some(crate::base::Interval::closed(0, 10).unwrap()),
                },
            )
            .with_assumed_value(crate::am::PrimitiveValue::Integer(50)),
        );
        let err = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], vec![leaf]),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap_err();
        assert_eq!(err.reason, "Inv_valid_assumed_value");
    }

    /// `assumed_value_conforms`'s `Boolean` arm, both ways. The
    /// mutation-testing job (CI run 33775455452) found this arm and the
    /// `String` arm below reachable by no test: only `Integer` and
    /// `TerminologyCode` assumed values were ever built.
    #[test]
    fn a_boolean_assumed_value_is_checked_against_its_allowed_values() {
        let build = |allow_true: bool, allow_false: bool, assumed: bool| {
            let leaf = CPrimitiveObject::new(
                "DV_BOOLEAN",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Boolean {
                    allow_true,
                    allow_false,
                },
            )
            .with_assumed_value(crate::am::PrimitiveValue::Boolean(assumed));
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![CObject::Primitive(leaf)]),
                ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
            )
        };
        assert!(build(true, false, true).is_ok());
        assert!(build(false, true, false).is_ok());
        assert_eq!(
            build(true, false, false).unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert_eq!(
            build(false, true, true).unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
    }

    /// The `String` arm: a literal or an expression in the list has to allow
    /// it, and an expression this crate cannot read refuses nothing.
    #[test]
    fn a_string_assumed_value_is_one_the_list_allows() {
        let build = |list: &[&str], assumed: &str| {
            let leaf = CPrimitiveObject::new(
                "DV_TEXT",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::String {
                    list: list.iter().map(|s| (*s).to_owned()).collect(),
                },
            )
            .with_assumed_value(crate::am::PrimitiveValue::Text(assumed.to_owned()));
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![CObject::Primitive(leaf)]),
                ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
            )
        };
        assert!(build(&["a"], "a").is_ok());
        assert_eq!(
            build(&["a"], "c").unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert_eq!(
            build(&["a", "b"], "c").unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert!(build(&["/x.*/", "a"], "a").is_ok());
        assert_eq!(
            build(&["/x.*/", "a"], "c").unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert!(build(&["/x.*/", "a"], "xy").is_ok());
        assert_eq!(
            build(&["/x.*/"], "/x.*/").unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert_eq!(
            build(&["/x.*/"], "anything").unwrap_err().reason,
            "Inv_valid_assumed_value"
        );
        assert!(build(&[r"/\w/"], "anything").is_ok());
    }

    /// One leaf with the given constraint and assumed value, under the
    /// usual root, for the per-kind tests below.
    fn with_assumed(
        constraint: CPrimitive,
        assumed: crate::am::PrimitiveValue,
    ) -> Result<Archetype, ParseError> {
        let leaf =
            CPrimitiveObject::new("DV_ANY", Some(MultiplicityInterval::MANDATORY), constraint)
                .with_assumed_value(assumed);
        Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], vec![CObject::Primitive(leaf)]),
            ArchetypeTerminology::new("en", terms(&["id1", "at0010"])).unwrap(),
        )
    }

    /// `assumed_value_conforms`'s `Real` arm: list and range each apply,
    /// and the list compares by `semantic_cmp`, so `1.50` is in a list
    /// naming `1.5`. Running cargo-mutants over the whole function (not
    /// only CI's changed lines) found this arm and the five temporal ones
    /// below reachable by no test.
    #[test]
    fn a_real_assumed_value_is_checked_against_list_and_range() {
        use crate::am::PrimitiveValue;
        let real = |s: &str| PrimitiveValue::Real(s.parse().unwrap());
        let constraint = |list: &[&str], range: Option<(&str, &str)>| CPrimitive::Real {
            list: list.iter().map(|s| s.parse().unwrap()).collect(),
            range: range.map(|(lo, hi)| {
                crate::base::Interval::closed(
                    lo.parse::<crate::base::Real>().unwrap(),
                    hi.parse::<crate::base::Real>().unwrap(),
                )
                .unwrap()
            }),
        };
        assert!(with_assumed(constraint(&["1.5"], None), real("1.5")).is_ok());
        assert!(with_assumed(constraint(&["1.5"], None), real("1.50")).is_ok());
        assert!(with_assumed(constraint(&["1.5"], None), real("2.5")).is_err());
        assert!(with_assumed(constraint(&[], Some(("0.0", "10.0"))), real("5.0")).is_ok());
        assert!(with_assumed(constraint(&[], Some(("0.0", "10.0"))), real("50.0")).is_err());
        assert!(with_assumed(constraint(&["5.0"], Some(("0.0", "10.0"))), real("5.0")).is_ok());
        assert!(with_assumed(constraint(&["50.0"], Some(("0.0", "10.0"))), real("50.0")).is_err());
    }

    /// The `TerminologyCode` arm's second branch: a constraint that is an
    /// `at`-code, not an `ac`-code, admits exactly that code — no value
    /// set is consulted.
    #[test]
    fn an_at_code_constraints_assumed_value_must_be_that_code() {
        use crate::am::PrimitiveValue;
        let constraint = |c: &str| CPrimitive::TerminologyCode {
            constraint: Some(c.to_owned()),
            constraint_status: None,
        };
        assert!(
            with_assumed(
                constraint("at0010"),
                PrimitiveValue::Text("at0010".to_owned())
            )
            .is_ok()
        );
        assert!(
            with_assumed(
                constraint("at0010"),
                PrimitiveValue::Text("at0011".to_owned())
            )
            .is_err()
        );
        assert!(with_assumed(constraint(""), PrimitiveValue::Text("anything".to_owned())).is_ok());
    }

    /// The four temporal arms: the assumed text must parse as the kind,
    /// an empty range constrains nothing, and a non-empty range must
    /// contain it.
    #[test]
    fn a_temporal_assumed_value_must_parse_and_fall_in_a_stated_range() {
        use crate::am::PrimitiveValue;
        let text = |s: &str| PrimitiveValue::Text(s.to_owned());
        let date = |range: &[(&str, &str)]| CPrimitive::Date {
            range: range
                .iter()
                .map(|(lo, hi)| {
                    crate::base::Interval::closed(
                        Date::from_str(lo).unwrap(),
                        Date::from_str(hi).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            pattern: None,
        };
        assert!(with_assumed(date(&[]), text("2024-06-15")).is_ok());
        assert!(with_assumed(date(&[]), text("not-a-date")).is_err());
        assert!(with_assumed(date(&[("2024-01-01", "2024-12-31")]), text("2024-06-15")).is_ok());
        assert!(with_assumed(date(&[("2024-01-01", "2024-12-31")]), text("2025-06-15")).is_err());

        let time = |range: &[(&str, &str)]| CPrimitive::Time {
            range: range
                .iter()
                .map(|(lo, hi)| {
                    crate::base::Interval::closed(
                        Time::from_str(lo).unwrap(),
                        Time::from_str(hi).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            pattern: None,
        };
        assert!(with_assumed(time(&[]), text("12:30:00")).is_ok());
        assert!(with_assumed(time(&[]), text("not-a-time")).is_err());
        assert!(with_assumed(time(&[("09:00:00", "17:00:00")]), text("12:30:00")).is_ok());
        assert!(with_assumed(time(&[("09:00:00", "17:00:00")]), text("23:00:00")).is_err());

        let date_time = |range: &[(&str, &str)]| CPrimitive::DateTime {
            range: range
                .iter()
                .map(|(lo, hi)| {
                    crate::base::Interval::closed(
                        DateTime::from_str(lo).unwrap(),
                        DateTime::from_str(hi).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            pattern: None,
        };
        assert!(with_assumed(date_time(&[]), text("2024-06-15T12:30:00Z")).is_ok());
        assert!(with_assumed(date_time(&[]), text("not-a-date-time")).is_err());
        assert!(
            with_assumed(
                date_time(&[("2024-01-01T00:00:00Z", "2024-12-31T23:59:59Z")]),
                text("2024-06-15T12:30:00Z")
            )
            .is_ok()
        );
        assert!(
            with_assumed(
                date_time(&[("2024-01-01T00:00:00Z", "2024-12-31T23:59:59Z")]),
                text("2025-06-15T12:30:00Z")
            )
            .is_err()
        );

        let duration = |range: &[(&str, &str)]| CPrimitive::Duration {
            range: range
                .iter()
                .map(|(lo, hi)| {
                    crate::base::Interval::closed(
                        Duration::from_str(lo).unwrap(),
                        Duration::from_str(hi).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            pattern: None,
        };
        assert!(with_assumed(duration(&[]), text("PT1H")).is_ok());
        assert!(with_assumed(duration(&[]), text("not-a-duration")).is_err());
        assert!(with_assumed(duration(&[("PT0S", "PT2H")]), text("PT1H")).is_ok());
        assert!(with_assumed(duration(&[("PT0S", "PT2H")]), text("PT5H")).is_err());
    }

    /// `CPrimitiveObject::with_assumed_value`'s own documentation says a
    /// mismatched kind is "accepted exactly as given" — true of that
    /// function alone. `Archetype::new` sees the whole tree and the
    /// terminology besides, and this is where `Inv_valid_assumed_value` is
    /// actually enforced: a `Boolean` value can never conform to a
    /// `C_INTEGER` constraint, and building an archetype that claims it
    /// does is refused here rather than silently carried all the way to a
    /// caller who never suspected a mismatch.
    #[test]
    fn a_kind_mismatched_assumed_value_is_refused_at_the_archetype_not_the_leaf() {
        let leaf = CPrimitiveObject::new(
            "DV_COUNT",
            Some(MultiplicityInterval::MANDATORY),
            CPrimitive::Integer {
                list: Vec::new(),
                range: None,
            },
        )
        .with_assumed_value(crate::am::PrimitiveValue::Boolean(true));
        // The leaf alone still carries it unchecked, as documented.
        assert_eq!(
            leaf.assumed_value(),
            Some(&crate::am::PrimitiveValue::Boolean(true))
        );

        let err = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], vec![CObject::Primitive(leaf)]),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap_err();
        assert_eq!(err.reason, "Inv_valid_assumed_value");
    }

    #[test]
    fn a_terminology_code_assumed_value_is_checked_against_the_value_set() {
        let coded = coded("ac0001")
            .with_assumed_value(crate::am::PrimitiveValue::Text("at0099".to_owned()));
        let bare = ArchetypeTerminology::new("en", terms(&["id1", "ac0001", "at0010"])).unwrap();
        // With no value set here, nothing in hand can contradict the value.
        assert!(
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![CObject::Primitive(coded.clone())]),
                bare.clone(),
            )
            .is_ok()
        );
        let terminology = bare
            .with_value_set("ac0001", BTreeSet::from(["at0010".to_owned()]))
            .unwrap();
        let err = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], vec![CObject::Primitive(coded.clone())]),
            terminology.clone(),
        )
        .unwrap_err();
        assert_eq!(err.reason, "Inv_valid_assumed_value");

        let in_set = coded.with_assumed_value(crate::am::PrimitiveValue::Text("at0010".to_owned()));
        assert!(
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![CObject::Primitive(in_set)]),
                terminology,
            )
            .is_ok()
        );
    }

    /// A `C_UNSUPPORTED` constraint's assumed value is excluded from
    /// `Inv_valid_assumed_value` entirely, not passed and not failed — this
    /// crate cannot interpret the constraint, so it has no basis to claim
    /// either.
    #[test]
    fn an_unsupported_constraints_assumed_value_is_not_checked() {
        let leaf = CObject::Primitive(
            CPrimitiveObject::new(
                "DV_INTERVAL",
                Some(MultiplicityInterval::MANDATORY),
                CPrimitive::Unsupported {
                    rm_type_name: "DV_INTERVAL".to_owned(),
                    source: "<unparsed>".to_owned(),
                },
            )
            .with_assumed_value(crate::am::PrimitiveValue::Boolean(true)),
        );
        assert!(
            Archetype::new(
                "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
                observation(&[], vec![leaf]),
                ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
            )
            .is_ok()
        );
    }

    #[test]
    fn deserialization_bypasses_the_constructor_and_check_catches_it() {
        let archetype = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            contained("id1", vec![element("at0004")]),
            ArchetypeTerminology::new("en", terms(&["id1", "at0004"])).unwrap(),
        )
        .unwrap();

        // Take the valid artefact, strip one term definition from its JSON, and
        // read it back: serde writes the fields straight in.
        let mut json: serde_json::Value = serde_json::to_value(&archetype).unwrap();
        json["terminology"]["term_definitions"]["en"]
            .as_object_mut()
            .unwrap()
            .remove("at0004");
        let smuggled: Archetype = serde_json::from_value(json).unwrap();

        assert_eq!(smuggled.check().unwrap_err().reason, "VATID");
    }

    #[test]
    fn rm_overlay_is_absent_by_default_and_attached_with_the_builder() {
        let bare = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], Vec::new()),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap();
        assert!(bare.rm_overlay().is_none());

        let overlay = RmOverlay::default().with_visibility(
            "protocol",
            RmAttributeVisibility::new(Some(VisibilityType::Hide), None).unwrap(),
        );
        let with_overlay = bare.with_rm_overlay(overlay.clone());
        assert_eq!(with_overlay.rm_overlay(), Some(&overlay));
    }

    #[test]
    fn an_archetype_written_before_rm_overlay_existed_still_deserialises() {
        // `#[serde(default)]` on `rm_overlay`: JSON emitted by an earlier
        // version of this crate had no such key at all.
        let archetype = Archetype::new(
            "openEHR-EHR-OBSERVATION.blood_pressure.v2".parse().unwrap(),
            observation(&[], Vec::new()),
            ArchetypeTerminology::new("en", terms(&["id1"])).unwrap(),
        )
        .unwrap();
        let json = serde_json::to_value(&archetype).unwrap();
        assert!(
            !json.as_object().unwrap().contains_key("rm_overlay"),
            "an absent rm_overlay was written instead of omitted"
        );
        let back: Archetype = serde_json::from_value(json).unwrap();
        assert!(back.rm_overlay().is_none());
    }
}
