//! OPT 1.4 XML ingestion into [`OperationalTemplate`] with SHA-256 provenance
//! (`K15.8`, `K15.9`, `K15.16`, `K15.53`).
//!
//! [`parse_opt14_xml`] reads an openEHR Operational Template 1.4 XML document
//! (`<template>`) using a minimal, bounded XML reader (zero external XML crate
//! dependencies, nesting capped at 64 elements per `K15.34`) and converts its
//! constraint tree and embedded `<term_definitions>` into an
//! [`OperationalTemplate`] that [`crate::am::validate_against_opt`] can
//! validate offline (`K15.23`).
//!
//! Unsupported OPT 1.4 XML constructs — such as domain-type nodes
//! (`C_DV_QUANTITY`, `C_DV_ORDINAL`, `C_CODE_PHRASE`), temporal primitive
//! constraints, or `<rules>`/`<assertions>` — are refused by name at their
//! byte offsets (`K15.9`, `K15.16`) rather than silently dropped.

use crate::am::adl14_convert::{ConversionProvenance, sha256_hex};
use crate::am::archetype::Archetype;
use crate::am::archetype_hrid::ArchetypeHrid;
use crate::am::constraint::{
    ArchetypeSlot, CArchetypeRoot, CAttribute, CComplexObject, CObject, CPrimitive,
    CPrimitiveObject,
};
use crate::am::multiplicity::{Cardinality, MultiplicityInterval};
use crate::am::template::OperationalTemplate;
use crate::am::terminology::{ArchetypeTerminology, TermDefinition};
use crate::base::{Interval, Real};
use crate::error::ParseError;
use std::collections::BTreeMap;

const MAX_XML_DEPTH: usize = 64;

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
    fn at(offset: usize, reason: impl Into<String>) -> Self {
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
    /// Source syntax (`"OPT 1.4 XML"`), SHA-256 digest, and conversion steps.
    pub provenance: ConversionProvenance,
}

/// Parses an OPT 1.4 XML `<template>` document and converts it into an
/// [`OperationalTemplate`] (`K15.8`, `K15.9`, `K15.16`, `K15.53`).
///
/// # Errors
///
/// Returns [`Opt14Error`] at the offending byte offset if the XML is
/// malformed or nests deeper than 64 elements, if required OPT 1.4 elements
/// (`<template>`, `<template_id>`, `<language>`, `<definition>`,
/// `<archetype_id>`, `<term_definitions>`) are missing, if an unsupported
/// `xsi:type` or `<rules>` element is encountered (`K15.9`), or if the
/// converted archetype fails AOM2 construction checks.
pub fn parse_opt14_xml(source: &str) -> Result<IngestedOpt14, Opt14Error> {
    let source_digest = sha256_hex(source);
    let root = XmlParser::new(source).parse_document()?;
    if root.name != "template" {
        return Err(Opt14Error::at(
            root.offset,
            format!("expected root `<template>`, found `<{}>`", root.name),
        ));
    }

    let template_id_node = require_child(&root, "template_id")?;
    let template_id = require_text(require_child(template_id_node, "value")?)?;

    let lang_node = require_child(&root, "language")?;
    let original_language = require_text(require_child(lang_node, "code_string")?)?;

    let def_node = require_child(&root, "definition")?;
    if let Some(rules) = def_node.child("rules") {
        return Err(Opt14Error::at(
            rules.offset,
            "OPT 1.4 `<rules>` are not converted (K15.9, K15.10)",
        ));
    }

    let arch_id_node = require_child(def_node, "archetype_id")?;
    let arch_id_text = require_text(require_child(arch_id_node, "value")?)?;
    let archetype_id: ArchetypeHrid = arch_id_text.parse().map_err(|_| {
        Opt14Error::at(
            arch_id_node.offset,
            format!("`{arch_id_text}` is not a valid ARCHETYPE_HRID"),
        )
    })?;

    let terminology = parse_term_definitions(def_node, &original_language)?;
    let mut component_terminologies = BTreeMap::new();
    let mut conversions =
        vec!["converted OPT 1.4 XML <template> into OPT2 OperationalTemplate".to_owned()];

    let definition = parse_complex_object(
        def_node,
        &original_language,
        &mut component_terminologies,
        &mut conversions,
    )?;

    // Validate root RM class, concept code, and root terminology before
    // attaching embedded C_ARCHETYPE_ROOT component subtrees.
    let shell = CComplexObject {
        attributes: Vec::new(),
        attribute_tuples: Vec::new(),
        ..definition.clone()
    };

    let archetype = Archetype::new(archetype_id, shell, terminology)
        .map_err(at_err(def_node.offset))?
        .as_template()
        .into_operational_form(definition);

    Ok(IngestedOpt14 {
        template_id,
        opt: OperationalTemplate::new(archetype, component_terminologies),
        provenance: ConversionProvenance {
            source_syntax: "OPT 1.4 XML".to_owned(),
            source_digest,
            conversions,
        },
    })
}

fn parse_complex_object(
    node: &XmlNode,
    original_language: &str,
    components: &mut BTreeMap<String, ArchetypeTerminology>,
    conversions: &mut Vec<String>,
) -> Result<CComplexObject, Opt14Error> {
    let rm_type_name = require_text(require_child(node, "rm_type_name")?)?;
    let node_id = node
        .child("node_id")
        .map(|n| n.text.trim())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let occurrences = node
        .child("occurrences")
        .map(parse_multiplicity)
        .transpose()?;
    let mut attributes = Vec::new();
    for attr_node in node.children_named("attributes") {
        attributes.push(parse_attribute(
            attr_node,
            original_language,
            components,
            conversions,
        )?);
    }
    CComplexObject::new(rm_type_name, node_id, occurrences, attributes).map_err(at_err(node.offset))
}

fn parse_attribute(
    node: &XmlNode,
    original_language: &str,
    components: &mut BTreeMap<String, ArchetypeTerminology>,
    conversions: &mut Vec<String>,
) -> Result<CAttribute, Opt14Error> {
    let xsi_type = node.xsi_type().unwrap_or("C_SINGLE_ATTRIBUTE");
    let rm_attr_name = require_text(require_child(node, "rm_attribute_name")?)?;
    let existence = node
        .child("existence")
        .map(parse_multiplicity)
        .transpose()?;
    let mut children = Vec::new();
    for child in node.children_named("children") {
        children.push(parse_c_object(
            child,
            original_language,
            components,
            conversions,
        )?);
    }
    match xsi_type {
        "C_SINGLE_ATTRIBUTE" => {
            CAttribute::single(rm_attr_name, existence, children).map_err(at_err(node.offset))
        }
        "C_MULTIPLE_ATTRIBUTE" => {
            if let Some(card_node) = node.child("cardinality") {
                let cardinality = parse_cardinality(card_node)?;
                CAttribute::container(rm_attr_name, existence, cardinality, children)
                    .map_err(at_err(node.offset))
            } else {
                CAttribute::multiple(rm_attr_name, existence, children).map_err(at_err(node.offset))
            }
        }
        other => Err(Opt14Error::at(
            node.offset,
            format!("unsupported OPT 1.4 attribute xsi:type `{other}` (K15.9)"),
        )),
    }
}

fn parse_c_object(
    node: &XmlNode,
    original_language: &str,
    components: &mut BTreeMap<String, ArchetypeTerminology>,
    conversions: &mut Vec<String>,
) -> Result<CObject, Opt14Error> {
    let xsi_type = node.xsi_type().ok_or_else(|| {
        Opt14Error::at(
            node.offset,
            "missing `xsi:type` on OPT 1.4 `<children>` element",
        )
    })?;
    match xsi_type {
        "C_COMPLEX_OBJECT" => Ok(CObject::Complex(parse_complex_object(
            node,
            original_language,
            components,
            conversions,
        )?)),
        "C_ARCHETYPE_ROOT" => {
            let rm_type_name = require_text(require_child(node, "rm_type_name")?)?;
            let arch_id_node = require_child(node, "archetype_id")?;
            let arch_ref = require_text(require_child(arch_id_node, "value")?)?;
            let occurrences = node
                .child("occurrences")
                .map(parse_multiplicity)
                .transpose()?;
            let mut root = CArchetypeRoot::new(rm_type_name, arch_ref.clone(), occurrences)
                .map_err(at_err(node.offset))?;
            if let Some(id) = node
                .child("node_id")
                .map(|n| n.text.trim())
                .filter(|s| !s.is_empty())
            {
                root = root.with_node_id(id).map_err(at_err(node.offset))?;
            }
            for attr_node in node.children_named("attributes") {
                root.attributes.push(parse_attribute(
                    attr_node,
                    original_language,
                    components,
                    conversions,
                )?);
            }
            let comp_terms = parse_term_definitions(node, original_language)?;
            components.insert(arch_ref.clone(), comp_terms);
            conversions.push(format!(
                "embedded C_ARCHETYPE_ROOT `{arch_ref}` and its component terminology"
            ));
            Ok(CObject::ArchetypeRoot(root))
        }
        "ARCHETYPE_SLOT" => {
            let rm_type_name = require_text(require_child(node, "rm_type_name")?)?;
            let node_id = require_text(require_child(node, "node_id")?)?;
            let occurrences = node
                .child("occurrences")
                .map(parse_multiplicity)
                .transpose()?;
            let mut slot = ArchetypeSlot::new(rm_type_name, node_id, occurrences)
                .map_err(at_err(node.offset))?;
            if node
                .child("is_closed")
                .is_some_and(|n| n.text.trim() == "true")
            {
                slot = slot.closed();
            }
            Ok(CObject::Slot(slot))
        }
        "C_PRIMITIVE_OBJECT" => parse_primitive_object(node),
        other => Err(Opt14Error::at(
            node.offset,
            format!("unsupported OPT 1.4 object xsi:type `{other}` (K15.9, K15.16)"),
        )),
    }
}

fn parse_primitive_object(node: &XmlNode) -> Result<CObject, Opt14Error> {
    let rm_type_name = require_text(require_child(node, "rm_type_name")?)?;
    let occurrences = node
        .child("occurrences")
        .map(parse_multiplicity)
        .transpose()?;
    let item = require_child(node, "item")?;
    let xsi_type = item.xsi_type().ok_or_else(|| {
        Opt14Error::at(
            item.offset,
            "missing `xsi:type` on OPT 1.4 `<item>` element",
        )
    })?;
    let constraint = match xsi_type {
        "C_STRING" => {
            let mut list: Vec<String> = item
                .children_named("list")
                .map(|n| n.text.clone())
                .collect();
            if let Some(pat) = item.child("pattern") {
                list.push(format!("/{}/", pat.text));
            }
            CPrimitive::String { list }
        }
        "C_INTEGER" => {
            let mut list = Vec::new();
            for entry in item.children_named("list") {
                let value: i64 = entry.text.trim().parse().map_err(|_| {
                    Opt14Error::at(entry.offset, format!("invalid integer `{}`", entry.text))
                })?;
                list.push(value);
            }
            let range = item.child("range").map(parse_i64_interval).transpose()?;
            CPrimitive::Integer { list, range }
        }
        "C_REAL" => {
            let mut list = Vec::new();
            for entry in item.children_named("list") {
                let value: Real = entry.text.trim().parse().map_err(|_| {
                    Opt14Error::at(entry.offset, format!("invalid real `{}`", entry.text))
                })?;
                list.push(value);
            }
            let range = item.child("range").map(parse_real_interval).transpose()?;
            CPrimitive::Real { list, range }
        }
        "C_BOOLEAN" => {
            let allow_true = item
                .child("true_valid")
                .is_none_or(|n| n.text.trim() != "false");
            let allow_false = item
                .child("false_valid")
                .is_none_or(|n| n.text.trim() != "false");
            CPrimitive::Boolean {
                allow_true,
                allow_false,
            }
        }
        other => {
            return Err(Opt14Error::at(
                item.offset,
                format!("unsupported OPT 1.4 primitive xsi:type `{other}` (K15.9, K15.16)"),
            ));
        }
    };
    Ok(CObject::Primitive(CPrimitiveObject::new(
        rm_type_name,
        occurrences,
        constraint,
    )))
}

fn parse_multiplicity(node: &XmlNode) -> Result<MultiplicityInterval, Opt14Error> {
    let lower: u32 = match node.child("lower") {
        Some(n) => n.text.trim().parse().map_err(|_| {
            Opt14Error::at(n.offset, format!("invalid multiplicity lower `{}`", n.text))
        })?,
        None => 0,
    };
    let upper_unbounded = node
        .child("upper_unbounded")
        .is_some_and(|n| n.text.trim() == "true");
    let upper = if upper_unbounded {
        None
    } else if let Some(n) = node.child("upper") {
        Some(n.text.trim().parse::<u32>().map_err(|_| {
            Opt14Error::at(n.offset, format!("invalid multiplicity upper `{}`", n.text))
        })?)
    } else {
        None
    };
    MultiplicityInterval::new(lower, upper).map_err(at_err(node.offset))
}

fn parse_cardinality(node: &XmlNode) -> Result<Cardinality, Opt14Error> {
    let interval = parse_multiplicity(require_child(node, "interval")?)?;
    let mut cardinality = Cardinality::new(interval);
    if node
        .child("is_ordered")
        .is_some_and(|n| n.text.trim() == "true")
    {
        cardinality = cardinality.ordered();
    }
    if node
        .child("is_unique")
        .is_some_and(|n| n.text.trim() == "true")
    {
        cardinality = cardinality.unique();
    }
    Ok(cardinality)
}

fn parse_i64_interval(node: &XmlNode) -> Result<Interval<i64>, Opt14Error> {
    let lower = node
        .child("lower")
        .map(|n| {
            n.text.trim().parse::<i64>().map_err(|_| {
                Opt14Error::at(n.offset, format!("invalid integer lower `{}`", n.text))
            })
        })
        .transpose()?;
    let upper = node
        .child("upper")
        .map(|n| {
            n.text.trim().parse::<i64>().map_err(|_| {
                Opt14Error::at(n.offset, format!("invalid integer upper `{}`", n.text))
            })
        })
        .transpose()?;
    let lower_included = node
        .child("lower_included")
        .is_none_or(|n| n.text.trim() != "false");
    let upper_included = node
        .child("upper_included")
        .is_none_or(|n| n.text.trim() != "false");
    let has_lower = lower.is_some();
    let has_upper = upper.is_some();
    Interval::new(
        lower,
        upper,
        has_lower.then_some(lower_included),
        has_upper.then_some(upper_included),
    )
    .map_err(at_err(node.offset))
}

fn parse_real_interval(node: &XmlNode) -> Result<Interval<Real>, Opt14Error> {
    let lower =
        node.child("lower")
            .map(|n| {
                n.text.trim().parse::<Real>().map_err(|_| {
                    Opt14Error::at(n.offset, format!("invalid real lower `{}`", n.text))
                })
            })
            .transpose()?;
    let upper =
        node.child("upper")
            .map(|n| {
                n.text.trim().parse::<Real>().map_err(|_| {
                    Opt14Error::at(n.offset, format!("invalid real upper `{}`", n.text))
                })
            })
            .transpose()?;
    let lower_included = node
        .child("lower_included")
        .is_none_or(|n| n.text.trim() != "false");
    let upper_included = node
        .child("upper_included")
        .is_none_or(|n| n.text.trim() != "false");
    let has_lower = lower.is_some();
    let has_upper = upper.is_some();
    Interval::new(
        lower,
        upper,
        has_lower.then_some(lower_included),
        has_upper.then_some(upper_included),
    )
    .map_err(at_err(node.offset))
}

fn parse_term_definitions(
    node: &XmlNode,
    original_language: &str,
) -> Result<ArchetypeTerminology, Opt14Error> {
    let mut terms = BTreeMap::new();
    for td in node.children_named("term_definitions") {
        let code = td.attrs.get("code").ok_or_else(|| {
            Opt14Error::at(
                td.offset,
                "missing `code` attribute on `<term_definitions>`",
            )
        })?;
        let (mut text, mut description, mut others) = (None, None, Vec::new());
        for item in td.children_named("items") {
            let id = item.attrs.get("id").ok_or_else(|| {
                Opt14Error::at(item.offset, "missing `id` attribute on `<items>`")
            })?;
            match id.as_str() {
                "text" => text = Some(item.text.clone()),
                "description" => description = Some(item.text.clone()),
                other => others.push((other.to_owned(), item.text.clone())),
            }
        }
        let text = text.ok_or_else(|| {
            Opt14Error::at(td.offset, format!("term `{code}` has no `text` item"))
        })?;
        let mut def = TermDefinition::new(text, description).map_err(at_err(td.offset))?;
        for (k, v) in others {
            def = def.with_other_item(k, v);
        }
        terms.insert(code.clone(), def);
    }
    ArchetypeTerminology::new(original_language, terms).map_err(at_err(node.offset))
}

fn require_child<'a>(node: &'a XmlNode, name: &str) -> Result<&'a XmlNode, Opt14Error> {
    node.child(name).ok_or_else(|| {
        Opt14Error::at(
            node.offset,
            format!("missing required `<{name}>` under `<{}>`", node.name),
        )
    })
}

fn require_text(node: &XmlNode) -> Result<String, Opt14Error> {
    let trimmed = node.text.trim();
    if trimmed.is_empty() {
        return Err(Opt14Error::at(
            node.offset,
            format!("empty `<{}>` element", node.name),
        ));
    }
    Ok(trimmed.to_owned())
}

// ---------------------------------------------------------------------------
// Minimal bounded XML reader (zero external dependencies, depth <= 64).
// ---------------------------------------------------------------------------

struct XmlNode {
    name: String,
    offset: usize,
    attrs: BTreeMap<String, String>,
    children: Vec<Self>,
    text: String,
}

impl XmlNode {
    fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |c| c.name == name)
    }

    fn xsi_type(&self) -> Option<&str> {
        self.attrs
            .get("xsi:type")
            .or_else(|| self.attrs.get("type"))
            .map(String::as_str)
    }
}

struct XmlParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        let pos = usize::from(src.starts_with('\u{feff}')) * 3;
        Self { src, pos }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn parse_document(mut self) -> Result<XmlNode, Opt14Error> {
        self.skip_misc()?;
        let root = self.parse_element(0)?;
        self.skip_misc()?;
        if !self.rest().is_empty() {
            return Err(Opt14Error::at(
                self.pos,
                "unexpected trailing content after root element",
            ));
        }
        Ok(root)
    }

    fn skip_misc(&mut self) -> Result<(), Opt14Error> {
        loop {
            let trimmed_len = self.rest().len() - self.rest().trim_start().len();
            self.pos += trimmed_len;
            if self.rest().starts_with("<?") {
                let Some(end) = self.rest().find("?>") else {
                    return Err(Opt14Error::at(
                        self.pos,
                        "unterminated XML processing instruction",
                    ));
                };
                self.pos += end + 2;
            } else if self.rest().starts_with("<!--") {
                let Some(end) = self.rest().find("-->") else {
                    return Err(Opt14Error::at(self.pos, "unterminated XML comment"));
                };
                self.pos += end + 3;
            } else {
                return Ok(());
            }
        }
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, Opt14Error> {
        if depth > MAX_XML_DEPTH {
            return Err(Opt14Error::at(
                self.pos,
                format!("XML nesting exceeds maximum depth of {MAX_XML_DEPTH}"),
            ));
        }
        let offset = self.pos;
        if !self.rest().starts_with('<') || self.rest().starts_with("</") {
            return Err(Opt14Error::at(self.pos, "expected opening XML tag"));
        }
        self.pos += 1;
        let raw_name = self.read_name()?;
        let name = strip_prefix(&raw_name).to_owned();
        let attrs = self.read_attrs()?;

        if self.rest().starts_with("/>") {
            self.pos += 2;
            return Ok(XmlNode {
                name,
                offset,
                attrs,
                children: Vec::new(),
                text: String::new(),
            });
        }
        if !self.rest().starts_with('>') {
            return Err(Opt14Error::at(
                self.pos,
                "expected `>` or `/>` to close tag",
            ));
        }
        self.pos += 1;

        let mut children = Vec::new();
        let mut text = String::new();
        loop {
            if self.rest().is_empty() {
                return Err(Opt14Error::at(
                    offset,
                    format!("unclosed XML element `<{name}>`"),
                ));
            }
            if self.rest().starts_with("<!--") {
                self.skip_misc()?;
            } else if self.rest().starts_with("</") {
                self.pos += 2;
                let close_raw = self.read_name()?;
                let close_name = strip_prefix(&close_raw);
                let ws = self.rest().len() - self.rest().trim_start().len();
                self.pos += ws;
                if !self.rest().starts_with('>') {
                    return Err(Opt14Error::at(self.pos, "expected `>` in closing tag"));
                }
                self.pos += 1;
                if close_name != name {
                    return Err(Opt14Error::at(
                        offset,
                        format!("mismatched closing tag `</{close_name}>` for `<{name}>`"),
                    ));
                }
                return Ok(XmlNode {
                    name,
                    offset,
                    attrs,
                    children,
                    text,
                });
            } else if self.rest().starts_with('<') {
                children.push(self.parse_element(depth + 1)?);
            } else {
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let raw = &self.rest()[..end];
                let decoded = decode_entities(raw, self.pos)?;
                text.push_str(&decoded);
                self.pos += end;
            }
        }
    }

    fn read_name(&mut self) -> Result<String, Opt14Error> {
        let start = self.pos;
        let len = self
            .rest()
            .bytes()
            .take_while(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
            .count();
        if len == 0 {
            return Err(Opt14Error::at(start, "expected XML name"));
        }
        let name = self.src[start..start + len].to_owned();
        self.pos += len;
        Ok(name)
    }

    fn read_attrs(&mut self) -> Result<BTreeMap<String, String>, Opt14Error> {
        let mut attrs = BTreeMap::new();
        loop {
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            if self.rest().is_empty()
                || self.rest().starts_with('>')
                || self.rest().starts_with("/>")
            {
                return Ok(attrs);
            }
            let key = self.read_name()?;
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            if !self.rest().starts_with('=') {
                return Err(Opt14Error::at(
                    self.pos,
                    "expected `=` after attribute name",
                ));
            }
            self.pos += 1;
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            let quote = self
                .rest()
                .bytes()
                .next()
                .filter(|&b| b == b'"' || b == b'\'')
                .ok_or_else(|| Opt14Error::at(self.pos, "expected quoted attribute value"))?;
            self.pos += 1;
            let val_start = self.pos;
            let Some(rel_end) = self.rest().find(quote as char) else {
                return Err(Opt14Error::at(val_start, "unterminated attribute value"));
            };
            let decoded = decode_entities(&self.rest()[..rel_end], val_start)?;
            self.pos += rel_end + 1;
            attrs.insert(key, decoded);
        }
    }
}

fn strip_prefix(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn decode_entities(raw: &str, base_offset: usize) -> Result<String, Opt14Error> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while let Some(rel) = raw[i..].find('&') {
        out.push_str(&raw[i..i + rel]);
        let amp = i + rel;
        let Some(semi_rel) = raw[amp..].find(';') else {
            return Err(Opt14Error::at(
                base_offset + amp,
                "unterminated XML entity reference",
            ));
        };
        let entity = &raw[amp + 1..amp + semi_rel];
        let ch = match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            other => {
                return Err(Opt14Error::at(
                    base_offset + amp,
                    format!("unsupported XML entity `&{other};`"),
                ));
            }
        };
        out.push(ch);
        i = amp + semi_rel + 1;
    }
    out.push_str(&raw[i..]);
    Ok(out)
}
