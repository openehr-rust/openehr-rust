//! OPT 1.4 XML ingestion into [`OperationalTemplate`] with SHA-256 provenance
//! (`K15.8`, `K15.9`, `K15.16`, `K15.53`).
//!
//! [`parse_opt14_xml`] reads an openEHR Operational Template 1.4 document
//! (`<template>`) and converts its constraint tree and terminologies into an
//! [`OperationalTemplate`] that [`crate::am::validate_against_opt`] can
//! validate offline (`K15.23`). The shape read is that of `Template.xsd`,
//! `OpenehrProfile.xsd` and `Archetype.xsd` in openEHR's ITS-XML.
//!
//! What a document states goes one of three ways, and never a fourth:
//!
//! - **converted**, where AOM2 can say exactly the same;
//! - **carried and unchecked**, where whether a record keeps it depends on
//!   something outside the template, such as a `C_CODE_REFERENCE`;
//! - **refused** by name at its byte offset (`K15.9`). An element this reader does
//!   not know is refused too: it may be a constraint.
//!
//! What constrains nothing, such as the description, is left out, and
//! [`ConversionProvenance::conversions`] says so.
//!
//! # What ADL 1.4 means otherwise than ADL 2
//!
//! - `occurrences` under a single-valued attribute says nothing: "this is already
//!   defined by the attribute `existence`" (ADL 1.4 §5.3.4.2). Real templates
//!   write `1..1` there under an optional attribute, which in AOM2 would make
//!   it required. Only `0..0`, a prohibition, is kept.
//! - Every assertion of a slot "must be met" (§5.3.8). In ADL 2 `include` alone
//!   recommends, and it binds beside an `exclude` of everything (`K15.46`), so that
//!   is added.
//! - Siblings may share a node code, told apart by their names.

use crate::am::adl14_convert::{ConversionProvenance, sha256_hex};
use crate::am::archetype::Archetype;
use crate::am::archetype_hrid::ArchetypeHrid;
use crate::am::constraint::{
    ArchetypeSlot, CArchetypeRoot, CAttribute, CComplexObject, CObject, CPrimitive,
    CPrimitiveObject, PrimitiveValue, is_c_string_pattern,
};
use crate::am::multiplicity::{Cardinality, MultiplicityInterval};
use crate::am::pattern::is_any;
use crate::am::template::OperationalTemplate;
use crate::am::terminology::{ArchetypeTerminology, TermDefinition};
use crate::am::xml::{self, XmlNode};
use crate::base::{Interval, Real, SemanticOrd};
use crate::error::ParseError;
use core::str::FromStr;
use std::collections::BTreeMap;

/// A failure to read or convert an OPT 1.4 XML document (`K15.16`, `K15.53`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("OPT 1.4 XML error at offset {offset}: {reason}")]
pub struct Opt14Error {
    /// Byte offset into the XML source where reading stopped.
    pub offset: usize,
    /// What was malformed, missing, or refused as unsupported.
    pub reason: String,
}

impl Opt14Error {
    pub(super) fn at(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

fn at_err(offset: usize) -> impl FnOnce(ParseError) -> Opt14Error {
    move |e| Opt14Error::at(offset, e.to_string())
}

/// An OPT 1.4 XML template ingested into an [`OperationalTemplate`] with
/// provenance (`K15.8`, `K15.16`, `K15.53`).
#[derive(Debug, Clone, PartialEq)]
pub struct IngestedOpt14 {
    /// The template's `<template_id><value>`.
    pub template_id: String,
    /// The converted operational template, ready for offline validation.
    pub opt: OperationalTemplate,
    /// Source syntax (`"OPT 1.4 XML"`), SHA-256 digest, and what was changed or
    /// left out.
    pub provenance: ConversionProvenance,
}

/// The parts of a `<template>` that constrain no record.
const NOT_CARRIED: [&str; 10] = [
    "is_controlled",
    "description",
    "revision_history",
    "uid",
    "concept",
    "ontology",
    "component_ontologies",
    "annotations",
    "constraints",
    "view",
];

/// Parses an OPT 1.4 XML `<template>` document and converts it into an
/// [`OperationalTemplate`] (`K15.8`, `K15.9`, `K15.16`, `K15.53`).
///
/// # Errors
///
/// Returns [`Opt14Error`] at the offending byte offset if the XML is
/// malformed or nests deeper than 64 elements, if an element the OPT 1.4 schema
/// requires is missing, if an element, `xsi:type` or value is met that this
/// reader does not convert (`K15.9`), or if the converted archetype fails AOM2
/// construction checks.
pub fn parse_opt14_xml(source: &str) -> Result<IngestedOpt14, Opt14Error> {
    let source_digest = sha256_hex(source);
    let root = xml::parse(source)?;
    if root.name != "template" {
        return Err(Opt14Error::at(
            root.offset,
            format!("expected root `<template>`, found `<{}>`", root.name),
        ));
    }
    let mut once = vec!["language", "template_id", "definition"];
    once.extend(NOT_CARRIED);
    shape(&root, &once, &["component_ontologies", "annotations"])?;

    let template_id = value_of(required(&root, "template_id")?)?;
    let language = text_of(required(required(&root, "language")?, "code_string")?)?;
    let mut reader = Reader {
        language,
        components: BTreeMap::new(),
        conversions: vec![
            "converted OPT 1.4 XML <template> into OPT2 OperationalTemplate".to_owned(),
        ],
    };
    for name in NOT_CARRIED {
        let Some(part) = root.child(name) else {
            continue;
        };
        if name == "constraints" {
            only_defaults(part)?;
        }
        reader.note(format!("left out `<{name}>`, which constrains no record"));
    }

    let node = required(&root, "definition")?;
    let id_node = required(node, "archetype_id")?;
    let id_text = value_of(id_node)?;
    let archetype_id: ArchetypeHrid = id_text.parse().map_err(|_| {
        Opt14Error::at(
            id_node.offset,
            format!("`{id_text}` is not a valid ARCHETYPE_HRID"),
        )
    })?;
    shape(node, &ROOT_ONCE, &ROOT_MANY)?;
    let mut terms = Terms::default();
    reader.read_terms(node, &id_text, &mut terms)?;
    let terminology = terms.build(&reader.language, node)?;
    let occurrences = Some(multiplicity(required(node, "occurrences")?)?);
    let rm_type_name = text_of(required(node, "rm_type_name")?)?;
    let root_with = |attributes| {
        CComplexObject::new(
            rm_type_name.clone(),
            node_id(node),
            occurrences.clone(),
            attributes,
        )
        .map_err(at_err(node.offset))
    };

    // The RM class, the concept code and the root's own terminology are checked
    // before what is embedded is attached: that has terminologies of its own.
    let archetype = Archetype::new(archetype_id, root_with(Vec::new())?, terminology)
        .map_err(at_err(node.offset))?;
    let definition = root_with(reader.attributes(node)?)?;

    let mut component_terminologies = BTreeMap::new();
    for (id, terms) in core::mem::take(&mut reader.components) {
        component_terminologies.insert(id, terms.build(&reader.language, node)?);
    }
    Ok(IngestedOpt14 {
        template_id,
        opt: OperationalTemplate::new(
            archetype.as_template().into_operational_form(definition),
            component_terminologies,
        ),
        provenance: ConversionProvenance {
            source_syntax: "OPT 1.4 XML".to_owned(),
            source_digest,
            conversions: reader.conversions,
        },
    })
}

/// `T_CONSTRAINT` gives default values, which a form fills in and a record need
/// not have. Its schema would let it hold constraints too.
fn only_defaults(node: &XmlNode) -> Result<(), Opt14Error> {
    shape(node, &[], &["attributes"])?;
    for attribute in &node.children {
        let once = ["rm_attribute_name", "differential_path"];
        shape(attribute, &once, &["children"])?;
        for child in attribute.children_named("children") {
            let once = ["rm_type_name", "occurrences", "node_id", "default_value"];
            shape(child, &once, &[])?;
        }
    }
    Ok(())
}

/// What `C_OBJECT` has.
const OBJECT: [&str; 3] = ["rm_type_name", "occurrences", "node_id"];
const ROOT_ONCE: [&str; 5] = [
    "rm_type_name",
    "occurrences",
    "node_id",
    "archetype_id",
    "template_id",
];
const ROOT_MANY: [&str; 3] = ["attributes", "term_definitions", "term_bindings"];

/// The terms of one archetype, gathered from every place it is embedded.
#[derive(Default)]
struct Terms {
    definitions: BTreeMap<String, TermDefinition>,
    /// Terminology and code to what it is bound to.
    bindings: BTreeMap<(String, String), String>,
}

impl Terms {
    fn build(self, language: &str, node: &XmlNode) -> Result<ArchetypeTerminology, Opt14Error> {
        let terminology =
            ArchetypeTerminology::new(language, self.definitions).map_err(at_err(node.offset))?;
        Ok(self
            .bindings
            .into_iter()
            .fold(terminology, |all, ((terminology, code), target)| {
                all.with_binding(terminology, code, target)
            }))
    }
}

/// What every object node states.
struct Common {
    rm_type_name: String,
    node_id: Option<String>,
    occurrences: Option<MultiplicityInterval>,
}

impl Common {
    fn complex(&self, node: &XmlNode, attributes: Vec<CAttribute>) -> Result<CObject, Opt14Error> {
        CComplexObject::new(
            self.rm_type_name.clone(),
            self.node_id.clone(),
            self.occurrences.clone(),
            attributes,
        )
        .map(CObject::Complex)
        .map_err(at_err(node.offset))
    }

    fn primitive(
        self,
        node: &XmlNode,
        constraint: CPrimitive,
    ) -> Result<CPrimitiveObject, Opt14Error> {
        let object = CPrimitiveObject::new(self.rm_type_name, self.occurrences, constraint);
        match self.node_id {
            Some(id) => object.with_node_id(id).map_err(at_err(node.offset)),
            None => Ok(object),
        }
    }
}

/// The conversion of one document.
struct Reader {
    language: String,
    components: BTreeMap<String, Terms>,
    conversions: Vec<String>,
}

impl Reader {
    /// Records a change once, however often it was made.
    fn note(&mut self, change: String) {
        if !self.conversions.contains(&change) {
            self.conversions.push(change);
        }
    }

    fn attributes(&mut self, node: &XmlNode) -> Result<Vec<CAttribute>, Opt14Error> {
        node.children_named("attributes")
            .map(|attribute| self.attribute(attribute))
            .collect()
    }

    fn attribute(&mut self, node: &XmlNode) -> Result<CAttribute, Opt14Error> {
        let mut once = vec!["rm_attribute_name", "existence", "match_negated"];
        let single = match type_of(node)? {
            "C_SINGLE_ATTRIBUTE" => true,
            "C_MULTIPLE_ATTRIBUTE" => {
                once.push("cardinality");
                false
            }
            other => {
                return Err(Opt14Error::at(
                    node.offset,
                    format!("unsupported OPT 1.4 attribute xsi:type `{other}` (K15.9)"),
                ));
            }
        };
        shape(node, &once, &["children"])?;
        let name = text_of(required(node, "rm_attribute_name")?)?;
        let existence = multiplicity(required(node, "existence")?)?;
        if let Some(negated) = node.child("match_negated")
            && boolean(negated)?
        {
            return Err(Opt14Error::at(
                negated.offset,
                "a negated match has no AOM2 equivalent (K15.9)",
            ));
        }
        let mut children = Vec::new();
        for child in node.children_named("children") {
            let alternatives = self.object(child, single)?;
            // Alternatives share one count, which only a single-valued attribute
            // keeps for them.
            if !single && alternatives.len() > 1 {
                return Err(Opt14Error::at(
                    child.offset,
                    "a list of values under a container attribute is not converted (K15.9)",
                ));
            }
            children.extend(alternatives);
        }
        if single {
            CAttribute::single(name, existence, children)
        } else {
            let cardinality = cardinality(required(node, "cardinality")?)?;
            CAttribute::container(name, existence, cardinality, children)
        }
        .map_err(at_err(node.offset))
    }

    /// One `C_OBJECT`, as the alternatives that together say the same.
    fn object(&mut self, node: &XmlNode, single: bool) -> Result<Vec<CObject>, Opt14Error> {
        let kind = type_of(node)?;
        let common = Common {
            rm_type_name: text_of(required(node, "rm_type_name")?)?,
            node_id: node_id(node),
            occurrences: occurrences(node, single)?,
        };
        let knows = |once: &[&str], many: &[&str]| {
            let all: Vec<&str> = OBJECT.iter().chain(once).copied().collect();
            shape(node, &all, many)
        };
        let one = match kind {
            "C_COMPLEX_OBJECT" => {
                knows(&[], &["attributes"])?;
                common.complex(node, self.attributes(node)?)?
            }
            "C_ARCHETYPE_ROOT" => {
                shape(node, &ROOT_ONCE, &ROOT_MANY)?;
                CObject::ArchetypeRoot(self.embedded(node, common)?)
            }
            "ARCHETYPE_SLOT" => {
                knows(&[], &["includes", "excludes"])?;
                CObject::Slot(self.slot(node, common)?)
            }
            "C_PRIMITIVE_OBJECT" => {
                knows(&["item"], &[])?;
                CObject::Primitive(self.primitive(node, common)?)
            }
            "CONSTRAINT_REF" => {
                knows(&["reference"], &[])?;
                let reference = required(node, "reference")?;
                let code = text_of(reference)?;
                if !code.starts_with("ac") {
                    return Err(Opt14Error::at(
                        reference.offset,
                        format!("`{code}` is not the code of a constraint"),
                    ));
                }
                let constraint = CPrimitive::TerminologyCode {
                    constraint: Some(code),
                    constraint_status: None,
                };
                CObject::Primitive(common.primitive(node, constraint)?)
            }
            "C_CODE_REFERENCE" => {
                knows(&["referenceSetUri"], &[])?;
                let constraint = CPrimitive::Unsupported {
                    rm_type_name: kind.to_owned(),
                    source: text_of(required(node, "referenceSetUri")?)?,
                };
                CObject::Primitive(common.primitive(node, constraint)?)
            }
            "C_CODE_PHRASE" => {
                knows(&["assumed_value", "terminology_id"], &["code_list"])?;
                self.leaves_out_assumed(node);
                let terminology = match node.child("terminology_id") {
                    Some(id) if !is_blank(id) => Some(value_of(id)?),
                    _ => None,
                };
                let codes = node.children_named("code_list").map(literal);
                let codes = codes.collect::<Result<Vec<_>, _>>()?;
                common.complex(node, code_phrase(node, terminology, codes)?)?
            }
            "C_DV_QUANTITY" => {
                knows(&["assumed_value", "property"], &["list"])?;
                self.leaves_out_assumed(node);
                return self.quantity(node, &common);
            }
            "C_DV_ORDINAL" | "C_DV_SCALE" => {
                knows(&["assumed_value"], &["list"])?;
                self.leaves_out_assumed(node);
                return per_item(node, &common, |item| ordinal(item, kind == "C_DV_SCALE"));
            }
            other => {
                return Err(Opt14Error::at(
                    node.offset,
                    format!("unsupported OPT 1.4 object xsi:type `{other}` (K15.9, K15.16)"),
                ));
            }
        };
        Ok(vec![one])
    }

    fn leaves_out_assumed(&mut self, node: &XmlNode) {
        if node.child("assumed_value").is_some() {
            self.note(
                "left out the `<assumed_value>` of a domain type, which constrains no record"
                    .to_owned(),
            );
        }
    }

    fn embedded(&mut self, node: &XmlNode, common: Common) -> Result<CArchetypeRoot, Opt14Error> {
        let id = value_of(required(node, "archetype_id")?)?;
        let mut root = CArchetypeRoot::new(common.rm_type_name, id.clone(), common.occurrences)
            .map_err(at_err(node.offset))?;
        if let Some(code) = common.node_id {
            root = root.with_node_id(code).map_err(at_err(node.offset))?;
        }
        root.attributes = self.attributes(node)?;
        let mut terms = self.components.remove(&id).unwrap_or_default();
        self.read_terms(node, &id, &mut terms)?;
        self.components.insert(id.clone(), terms);
        self.note(format!(
            "embedded C_ARCHETYPE_ROOT `{id}` and its component terminology"
        ));
        Ok(root)
    }

    /// Adds what `node` defines and binds to `terms`. A template may give one code
    /// different words in different places, and `OperationalTemplate` has one
    /// terminology for each archetype, so the first words are kept and the rest
    /// is noted.
    fn read_terms(
        &mut self,
        node: &XmlNode,
        id: &str,
        terms: &mut Terms,
    ) -> Result<(), Opt14Error> {
        for definition in node.children_named("term_definitions") {
            let code = attribute_of(definition, "code")?;
            let term = term(definition, code)?;
            let first = terms
                .definitions
                .entry(code.to_owned())
                .or_insert_with(|| term.clone());
            if *first != term {
                self.note(format!(
                    "kept the first of several definitions of `{code}` in `{id}`"
                ));
            }
        }
        for set in node.children_named("term_bindings") {
            shape(set, &[], &["items"])?;
            let terminology = attribute_of(set, "terminology")?;
            for item in &set.children {
                shape(item, &["value"], &[])?;
                let code = attribute_of(item, "code")?;
                let (bound_in, bound_to) = code_of(required(item, "value")?)?;
                let target = format!("[{bound_in}::{bound_to}]");
                let first = terms
                    .bindings
                    .entry((terminology.to_owned(), code.to_owned()))
                    .or_insert_with(|| target.clone());
                if *first != target {
                    self.note(format!(
                        "kept the first of several `{terminology}` bindings of `{code}` in `{id}`"
                    ));
                }
            }
        }
        Ok(())
    }

    fn slot(&mut self, node: &XmlNode, common: Common) -> Result<ArchetypeSlot, Opt14Error> {
        const ANY: &str = "/.*/";
        let read = |name| {
            node.children_named(name)
                .map(identifier_pattern)
                .collect::<Result<Vec<_>, _>>()
        };
        let (mut includes, mut excludes) = (read("includes")?, read("excludes")?);
        let has_any = |all: &[String]| all.iter().any(|one| is_any(one));
        let id = text_of(required(node, "node_id")?)?;
        let mut slot = ArchetypeSlot::new(common.rm_type_name, id, common.occurrences)
            .map_err(at_err(node.offset))?;
        if excludes.is_empty() && !includes.is_empty() && !has_any(&includes) {
            excludes.push(ANY.to_owned());
            self.note("a slot that only includes excludes everything else (ADL 1.4)".to_owned());
        } else if includes.is_empty() && has_any(&excludes) {
            slot = slot.closed();
            self.note("closed a slot that excludes every archetype".to_owned());
        } else if includes.is_empty() && !excludes.is_empty() {
            includes.push(ANY.to_owned());
            self.note("a slot that only excludes includes everything else (ADL 1.4)".to_owned());
        }
        let about = |pattern: String| format!("archetype_id/value matches {{{pattern}}}");
        slot.includes = includes.into_iter().map(about).collect();
        slot.excludes = excludes.into_iter().map(about).collect();
        Ok(slot)
    }

    fn quantity(&mut self, node: &XmlNode, common: &Common) -> Result<Vec<CObject>, Opt14Error> {
        if let Some(property) = node.child("property") {
            let (terminology, code) = code_of(property)?;
            if node.child("list").is_none() {
                // Which units measure a property is openEHR's terminology to say.
                let constraint = CPrimitive::Unsupported {
                    rm_type_name: "C_DV_QUANTITY.property".to_owned(),
                    source: format!("[{terminology}::{code}]"),
                };
                let units = leaf(property, "units", constraint)?;
                return Ok(vec![common.complex(node, vec![units])?]);
            }
            self.note("left out the `<property>` of units that are listed".to_owned());
        }
        per_item(node, common, |item| {
            shape(item, &["magnitude", "precision", "units"], &[])?;
            let mut attributes = Vec::new();
            if let Some(magnitude) = item.child("magnitude")
                && let Some(range) = interval::<Real>(magnitude)?
            {
                let constraint = CPrimitive::Real {
                    list: Vec::new(),
                    range: Some(range),
                };
                attributes.push(leaf(magnitude, "magnitude", constraint)?);
            }
            if let Some(precision) = item.child("precision")
                && let Some(range) = interval::<i64>(precision)?
            {
                let constraint = CPrimitive::Integer {
                    list: Vec::new(),
                    range: Some(range),
                };
                attributes.push(leaf(precision, "precision", constraint)?);
            }
            let units = required(item, "units")?;
            let list = vec![literal(units)?];
            attributes.push(leaf(units, "units", CPrimitive::String { list })?);
            Ok(attributes)
        })
    }

    fn primitive(
        &mut self,
        node: &XmlNode,
        common: Common,
    ) -> Result<CPrimitiveObject, Opt14Error> {
        let item = required(node, "item")?;
        let kind = type_of(item)?;
        let once: &[&str] = match kind {
            "C_STRING" => &["pattern", "list_open", "assumed_value"],
            "C_BOOLEAN" => &["true_valid", "false_valid", "assumed_value"],
            "C_INTEGER" | "C_REAL" => &["range", "assumed_value"],
            _ => &["pattern", "range", "assumed_value"],
        };
        let many: &[&str] = match kind {
            "C_STRING" | "C_INTEGER" | "C_REAL" => &["list"],
            _ => &[],
        };
        let constraint = match kind {
            "C_STRING" => self.string(item)?,
            "C_BOOLEAN" => CPrimitive::Boolean {
                allow_true: boolean(required(item, "true_valid")?)?,
                allow_false: boolean(required(item, "false_valid")?)?,
            },
            "C_INTEGER" => CPrimitive::Integer {
                list: item
                    .children_named("list")
                    .map(parsed)
                    .collect::<Result<_, _>>()?,
                range: range(item)?,
            },
            "C_REAL" => CPrimitive::Real {
                list: item
                    .children_named("list")
                    .map(parsed)
                    .collect::<Result<_, _>>()?,
                range: range(item)?,
            },
            "C_DATE" => CPrimitive::Date {
                range: range(item)?.into_iter().collect(),
                pattern: pattern_of(item)?,
            },
            "C_TIME" => CPrimitive::Time {
                range: range(item)?.into_iter().collect(),
                pattern: pattern_of(item)?,
            },
            "C_DATE_TIME" => CPrimitive::DateTime {
                range: range(item)?.into_iter().collect(),
                pattern: pattern_of(item)?,
            },
            "C_DURATION" => CPrimitive::Duration {
                range: range(item)?.into_iter().collect(),
                pattern: pattern_of(item)?,
            },
            other => {
                return Err(Opt14Error::at(
                    item.offset,
                    format!("unsupported OPT 1.4 primitive xsi:type `{other}` (K15.9, K15.16)"),
                ));
            }
        };
        shape(item, once, many)?;
        let object = common.primitive(node, constraint)?;
        let Some(assumed) = item.child("assumed_value") else {
            return Ok(object);
        };
        Ok(object.with_assumed_value(match kind {
            "C_BOOLEAN" => PrimitiveValue::Boolean(boolean(assumed)?),
            "C_INTEGER" => PrimitiveValue::Integer(parsed(assumed)?),
            "C_REAL" => PrimitiveValue::Real(parsed(assumed)?),
            _ => PrimitiveValue::Text(assumed.text.clone()),
        }))
    }

    fn string(&mut self, item: &XmlNode) -> Result<CPrimitive, Opt14Error> {
        let mut list = Vec::new();
        for entry in item.children_named("list") {
            list.push(not_a_pattern(entry, entry.text.clone())?);
        }
        if let Some(pattern) = item.child("pattern") {
            // AOM 1.4 has one or the other. AOM2 would read both as either.
            if !list.is_empty() {
                return Err(Opt14Error::at(
                    pattern.offset,
                    "a C_STRING with both a `<list>` and a `<pattern>` is not converted (K15.9)",
                ));
            }
            list.push(format!("/{}/", text_of(pattern)?));
        } else if let Some(open) = item.child("list_open")
            && boolean(open)?
        {
            // "not considered exhaustive" (AOM 1.4): any other value will do.
            self.note(format!(
                "an open list of strings allows any, and its suggestions are left out: {list:?}"
            ));
            list.clear();
        }
        Ok(CPrimitive::String { list })
    }
}

/// One alternative for each `<list>` entry, or one that allows any value where
/// there is none.
fn per_item(
    node: &XmlNode,
    common: &Common,
    attributes: impl Fn(&XmlNode) -> Result<Vec<CAttribute>, Opt14Error>,
) -> Result<Vec<CObject>, Opt14Error> {
    if node.child("list").is_none() {
        return Ok(vec![common.complex(node, Vec::new())?]);
    }
    node.children_named("list")
        .map(|item| common.complex(item, attributes(item)?))
        .collect()
}

/// An `ORDINAL` or a `SCALE`: its value and the code of its symbol. The words of
/// the symbol mean nothing in a constraint (`OpenehrProfile.xsd`).
fn ordinal(item: &XmlNode, scale: bool) -> Result<Vec<CAttribute>, Opt14Error> {
    shape(item, &["value", "symbol"], &[])?;
    let value = required(item, "value")?;
    let constraint = if scale {
        CPrimitive::Real {
            list: vec![parsed(value)?],
            range: None,
        }
    } else {
        CPrimitive::Integer {
            list: vec![parsed(value)?],
            range: None,
        }
    };
    let symbol = required(item, "symbol")?;
    let coded = if symbol.child("defining_code").is_some() {
        shape(symbol, &["value", "defining_code"], &[])?;
        required(symbol, "defining_code")?
    } else {
        symbol
    };
    let (terminology, code) = code_of(coded)?;
    let code = not_a_pattern(coded, code)?;
    let phrase = code_phrase(coded, Some(terminology), vec![code])?;
    let phrase = object("CODE_PHRASE", phrase, coded)?;
    let defining = single("defining_code", phrase, coded)?;
    let text = object("DV_CODED_TEXT", vec![defining], symbol)?;
    Ok(vec![
        leaf(value, "value", constraint)?,
        single("symbol", text, symbol)?,
    ])
}

/// What holds a `CODE_PHRASE` to a terminology and to codes in it.
fn code_phrase(
    node: &XmlNode,
    terminology: Option<String>,
    codes: Vec<String>,
) -> Result<Vec<CAttribute>, Opt14Error> {
    let mut attributes = Vec::new();
    if let Some(terminology) = terminology {
        let mut list = vec![not_a_pattern(node, terminology.clone())?];
        // `name(version)` is a version of the terminology a bare name means.
        if !terminology.contains('(') {
            let mut any_version = String::from("/");
            for c in terminology.chars() {
                if c.is_ascii_punctuation() {
                    any_version.push('\\');
                }
                any_version.push(c);
            }
            any_version.push_str(r"\(.*\)/");
            list.push(any_version);
        }
        let value = leaf(node, "value", CPrimitive::String { list })?;
        let id = object("TERMINOLOGY_ID", vec![value], node)?;
        attributes.push(single("terminology_id", id, node)?);
    }
    if !codes.is_empty() {
        attributes.push(leaf(
            node,
            "code_string",
            CPrimitive::String { list: codes },
        )?);
    }
    Ok(attributes)
}

fn object(class: &str, attributes: Vec<CAttribute>, node: &XmlNode) -> Result<CObject, Opt14Error> {
    CComplexObject::new(class, None, None, attributes)
        .map(CObject::Complex)
        .map_err(at_err(node.offset))
}

fn single(name: &str, child: CObject, node: &XmlNode) -> Result<CAttribute, Opt14Error> {
    CAttribute::single(name, None, vec![child]).map_err(at_err(node.offset))
}

/// An attribute that holds one primitive value.
fn leaf(node: &XmlNode, name: &str, constraint: CPrimitive) -> Result<CAttribute, Opt14Error> {
    let class = match constraint {
        CPrimitive::Integer { .. } => "Integer",
        CPrimitive::Real { .. } => "Real",
        _ => "String",
    };
    let value = CObject::Primitive(CPrimitiveObject::new(class, None, constraint));
    single(name, value, node)
}

/// The expression a slot assertion holds an archetype identifier to. The only
/// assertion read is `archetype_id/value matches {/…/}`.
fn identifier_pattern(assertion: &XmlNode) -> Result<String, Opt14Error> {
    shape(assertion, &["tag", "string_expression", "expression"], &[])?;
    let other = |node: &XmlNode| {
        Opt14Error::at(
            node.offset,
            "a slot assertion other than `archetype_id/value matches {/…/}` is not converted \
             (K15.9, K15.10)",
        )
    };
    let expression = required(assertion, "expression")?;
    if type_of(expression)? != "EXPR_BINARY_OPERATOR" {
        return Err(other(expression));
    }
    let operator = required(expression, "operator")?;
    let left = required(required(expression, "left_operand")?, "item")?;
    let right = required(required(expression, "right_operand")?, "item")?;
    // `OPERATOR_KIND` 2007 is `matches`.
    if text_of(operator)? != "2007"
        || text_of(left)? != "archetype_id/value"
        || type_of(right)? != "C_STRING"
    {
        return Err(other(expression));
    }
    shape(right, &["pattern"], &[])?;
    Ok(format!("/{}/", text_of(required(right, "pattern")?)?))
}

fn term(node: &XmlNode, code: &str) -> Result<TermDefinition, Opt14Error> {
    shape(node, &[], &["items"])?;
    let mut items = BTreeMap::new();
    for item in &node.children {
        let id = attribute_of(item, "id")?;
        if items.insert(id.to_owned(), item.text.clone()).is_some() {
            return Err(Opt14Error::at(
                item.offset,
                format!("term `{code}` has two `{id}` items"),
            ));
        }
    }
    let text = items
        .remove("text")
        .ok_or_else(|| Opt14Error::at(node.offset, format!("term `{code}` has no `text` item")))?;
    let description = items.remove("description");
    let term = TermDefinition::new(text, description).map_err(at_err(node.offset))?;
    Ok(items
        .into_iter()
        .fold(term, |term, (key, value)| term.with_other_item(key, value)))
}

/// `occurrences`, or `None` where ADL 1.4 gives it no meaning (see the module
/// documentation).
fn occurrences(node: &XmlNode, single: bool) -> Result<Option<MultiplicityInterval>, Opt14Error> {
    let stated = required(node, "occurrences")?;
    let count = multiplicity(stated)?;
    match count.upper() {
        _ if !single => Ok(Some(count)),
        Some(0) => Ok(Some(count)),
        Some(1) => Ok(None),
        _ => Err(Opt14Error::at(
            stated.offset,
            "a single-valued attribute holds at most one object (VACSO)",
        )),
    }
}

fn multiplicity(node: &XmlNode) -> Result<MultiplicityInterval, Opt14Error> {
    let bounds = bounds::<u32>(node)?;
    let Some(lower) = bounds.lower else {
        return Err(Opt14Error::at(node.offset, "a count has no lower bound"));
    };
    if !bounds.lower_included || !bounds.upper_included {
        return Err(Opt14Error::at(
            node.offset,
            "a count that leaves out its own bound is not converted (K15.9)",
        ));
    }
    MultiplicityInterval::new(lower, bounds.upper).map_err(at_err(node.offset))
}

fn cardinality(node: &XmlNode) -> Result<Cardinality, Opt14Error> {
    shape(node, &["is_ordered", "is_unique", "interval"], &[])?;
    let mut cardinality = Cardinality::new(multiplicity(required(node, "interval")?)?);
    if boolean(required(node, "is_ordered")?)? {
        cardinality = cardinality.ordered();
    }
    if boolean(required(node, "is_unique")?)? {
        cardinality = cardinality.unique();
    }
    Ok(cardinality)
}

struct Bounds<T> {
    lower: Option<T>,
    upper: Option<T>,
    /// `true` where there is no bound to leave out.
    lower_included: bool,
    upper_included: bool,
}

/// The `INTERVAL` of the schema. A bound that is neither given nor said to be
/// missing is refused: taking it for unbounded would widen the constraint.
fn bounds<T: FromStr>(node: &XmlNode) -> Result<Bounds<T>, Opt14Error> {
    let once = [
        "lower",
        "upper",
        "lower_included",
        "upper_included",
        "lower_unbounded",
        "upper_unbounded",
    ];
    shape(node, &once, &[])?;
    let flag = |name: &str| node.child(name).map(boolean).transpose();
    let bound = |name: &str, unbounded: &str| {
        let value = node.child(name).map(parsed::<T>).transpose()?;
        if value.is_some() == (flag(unbounded)? == Some(true)) {
            return Err(Opt14Error::at(
                node.offset,
                format!(
                    "`<{}>` must have either `<{name}>` or `<{unbounded}>`",
                    node.name
                ),
            ));
        }
        Ok(value)
    };
    let lower = bound("lower", "lower_unbounded")?;
    let upper = bound("upper", "upper_unbounded")?;
    Ok(Bounds {
        lower_included: lower.is_none() || flag("lower_included")? != Some(false),
        upper_included: upper.is_none() || flag("upper_included")? != Some(false),
        lower,
        upper,
    })
}

/// An interval of values, or `None` where it has no bound at all.
fn interval<T: FromStr + SemanticOrd>(node: &XmlNode) -> Result<Option<Interval<T>>, Opt14Error> {
    let bounds = bounds::<T>(node)?;
    if bounds.lower.is_none() && bounds.upper.is_none() {
        return Ok(None);
    }
    let lower_included = bounds.lower.is_some().then_some(bounds.lower_included);
    let upper_included = bounds.upper.is_some().then_some(bounds.upper_included);
    Interval::new(bounds.lower, bounds.upper, lower_included, upper_included)
        .map(Some)
        .map_err(at_err(node.offset))
}

fn range<T: FromStr + SemanticOrd>(item: &XmlNode) -> Result<Option<Interval<T>>, Opt14Error> {
    match item.child("range") {
        Some(range) => interval(range),
        None => Ok(None),
    }
}

fn pattern_of(item: &XmlNode) -> Result<Option<String>, Opt14Error> {
    item.child("pattern").map(text_of).transpose()
}

/// Refuses what this reader does not know: a child that is in neither list, one of
/// `once` that is given twice, or text between elements. Leaving such a thing out
/// without a word could widen a constraint (`K15.9`).
fn shape(node: &XmlNode, once: &[&str], many: &[&str]) -> Result<(), Opt14Error> {
    for (at, child) in node.children.iter().enumerate() {
        let name = child.name.as_str();
        if many.contains(&name) {
            continue;
        }
        if !once.contains(&name) {
            return Err(Opt14Error::at(
                child.offset,
                format!(
                    "`<{name}>` under `<{}>` is not converted (K15.9)",
                    node.name
                ),
            ));
        }
        if node.children[..at].iter().any(|before| before.name == name) {
            return Err(Opt14Error::at(
                child.offset,
                format!("`<{}>` has two `<{name}>`", node.name),
            ));
        }
    }
    if node.text.trim().is_empty() {
        Ok(())
    } else {
        Err(Opt14Error::at(
            node.offset,
            format!("text in `<{}>`, which holds elements", node.name),
        ))
    }
}

fn required<'a>(node: &'a XmlNode, name: &str) -> Result<&'a XmlNode, Opt14Error> {
    node.child(name).ok_or_else(|| {
        Opt14Error::at(
            node.offset,
            format!("missing required `<{name}>` under `<{}>`", node.name),
        )
    })
}

fn attribute_of<'a>(node: &'a XmlNode, name: &str) -> Result<&'a str, Opt14Error> {
    node.attrs.get(name).map(String::as_str).ok_or_else(|| {
        Opt14Error::at(
            node.offset,
            format!("missing `{name}` attribute on `<{}>`", node.name),
        )
    })
}

fn type_of(node: &XmlNode) -> Result<&str, Opt14Error> {
    node.xsi_type().ok_or_else(|| {
        Opt14Error::at(
            node.offset,
            format!("missing `xsi:type` on `<{}>`", node.name),
        )
    })
}

fn is_blank(node: &XmlNode) -> bool {
    node.children.is_empty() && node.text.trim().is_empty()
}

fn text_of(node: &XmlNode) -> Result<String, Opt14Error> {
    let trimmed = node.text.trim();
    if trimmed.is_empty() {
        return Err(Opt14Error::at(
            node.offset,
            format!("empty `<{}>` element", node.name),
        ));
    }
    Ok(trimmed.to_owned())
}

/// The `<value>` of an identifier.
fn value_of(node: &XmlNode) -> Result<String, Opt14Error> {
    shape(node, &["value"], &[])?;
    text_of(required(node, "value")?)
}

/// The terminology and the code of a `CODE_PHRASE`.
fn code_of(node: &XmlNode) -> Result<(String, String), Opt14Error> {
    shape(
        node,
        &["terminology_id", "code_string", "preferred_term"],
        &[],
    )?;
    Ok((
        value_of(required(node, "terminology_id")?)?,
        text_of(required(node, "code_string")?)?,
    ))
}

fn node_id(node: &XmlNode) -> Option<String> {
    let id = node.child("node_id")?.text.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// A value an AOM2 `C_STRING` is to hold literally. One delimited as a regular
/// expression would be read as one (`K15.45`).
fn not_a_pattern(node: &XmlNode, value: String) -> Result<String, Opt14Error> {
    if is_c_string_pattern(&value) {
        return Err(Opt14Error::at(
            node.offset,
            format!("`{value}` would read as a regular expression in AOM2 (K15.9)"),
        ));
    }
    Ok(value)
}

fn literal(node: &XmlNode) -> Result<String, Opt14Error> {
    not_a_pattern(node, text_of(node)?)
}

/// `xs:boolean`, which is also written `1` and `0`.
fn boolean(node: &XmlNode) -> Result<bool, Opt14Error> {
    match node.text.trim() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        other => Err(Opt14Error::at(
            node.offset,
            format!("`{other}` in `<{}>` is not a boolean", node.name),
        )),
    }
}

fn parsed<T: FromStr>(node: &XmlNode) -> Result<T, Opt14Error> {
    let text = node.text.trim();
    text.parse().map_err(|_| {
        Opt14Error::at(
            node.offset,
            format!("invalid value `{text}` in `<{}>`", node.name),
        )
    })
}
