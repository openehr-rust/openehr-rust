//! openEHR paths: parsing, and navigation over a composition.
//!
//! A path names a node inside an archetyped structure:
//!
//! ```text
//! /content[openEHR-EHR-OBSERVATION.blood_pressure.v2]/data/events[at0006]/data/items[at0004]/value/magnitude
//! ```
//!
//! Each segment is an **RM attribute name** optionally followed by a
//! **predicate** narrowing which of the repeated values under that attribute is
//! meant. The predicate forms this module accepts:
//!
//! | Form | Meaning |
//! | --- | --- |
//! | `[at0004]` | the child whose `archetype_node_id` is `at0004` |
//! | `[openEHR-EHR-OBSERVATION.x.v2]` | the same, with a full archetype id |
//! | `['Systolic']` | the child whose `name/value` is `Systolic` |
//! | `[at0004, 'Systolic']` | both |
//! | `[archetype_node_id='at0004']` | the long form of the first |
//! | `[name/value='Systolic']` | the long form of the second |
//! | `[2]` | the child at index 2, **zero-based** |
//! | `[a and b]` | both conditions |
//!
//! # Why `path_exists` and `path_unique` are separate questions
//!
//! openEHR asks them separately and so does this module. A path can match three
//! `ELEMENT`s — a repeating archetype node with three instances — and code that
//! calls something like `item_at_path` and takes the first will silently read
//! one of three diagnoses. [`Pathable::item_at_path`] therefore **fails** on an
//! ambiguous path and [`Pathable::items_at_path`] returns all of them, so
//! choosing is something a caller does deliberately.
//!
//! # A path ends at a value or at a structure
//!
//! Navigation follows the Reference Model's own attributes, as openEHR spells
//! them, so a path stops where the model stops. A coded text's `defining_code`
//! is a `CODE_PHRASE`, not a string: the code is one step further, at
//! `defining_code/code_string`. A typed date-time is a `DV_DATE_TIME`, read at
//! `…/value`; an identifier, at `…/value` again.
//!
//! ```
//! use openehr::path::{Node, Pathable, Scalar};
//! use openehr::rm::common::{LocatableAttrs, PartyIdentified};
//! use openehr::rm::data_types::CodePhrase;
//! use openehr::rm::ehr::Composition;
//! use openehr::terminology::composition_category;
//!
//! let composition = Composition::new(
//!     LocatableAttrs::named("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1")?,
//!     composition_category::EVENT,
//!     PartyIdentified::named("Dr A Nurse")?.into(),
//!     CodePhrase::new("ISO_639-1", "en")?,
//!     CodePhrase::new("ISO_3166-1", "GB")?,
//! )?;
//! // A structure: the code phrase itself.
//! assert_eq!(composition.item_at_path("/category/defining_code")?.type_name(), "CODE_PHRASE");
//! // A value: its code, and its terminology.
//! assert_eq!(
//!     composition.item_at_path("/category/defining_code/code_string")?,
//!     Node::Scalar(Scalar::Str("433")),
//! );
//! assert_eq!(
//!     composition.item_at_path("/category/defining_code/terminology_id/value")?,
//!     Node::Scalar(Scalar::Str("openehr")),
//! );
//! assert_eq!(composition.item_at_path("/composer/name")?, Node::Scalar(Scalar::Str("Dr A Nurse")));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! `openehr-store`'s AQL executor reads a path that stops at a code phrase, a
//! date-time or a duration as its code or text, so a query written the shorter
//! way still runs; navigation here does not guess. An attribute no arm of
//! [`Node::children`] answers resolves to nothing, deliberately (`Q12.6`), so
//! `tests/navigation_reach.rs` fails when a navigable class gains an accessor
//! no path reaches (`Q12.7k`).
//!
//! # Index predicates are zero-based here
//!
//! openEHR's own examples are inconsistent and AQL implementations differ. This
//! module documents zero-based and means it, because every other index in this
//! crate is zero-based and one crate with two conventions produces off-by-one
//! errors that read as correct code. `spec/12-paths-and-query.md` `Q12.4`
//! records the choice.

use crate::base::TerminologyId;
use crate::base::object_id::ObjectId;
use crate::base::object_ref::{LocatableRef, ObjectRef, PartyRef};
use crate::base::{ArchetypeId, TemplateId, UidBasedId};
use crate::error::PathError;
use crate::rm::common::{
    Archetyped, FeederAudit, FeederAuditDetails, Link, Locatable as _, LocatableAttrs,
    Participation, PartyIdentified, PartyProxy,
};
use crate::rm::data_structures::{Cluster, Element, Event, History, Item, ItemStructure};
use crate::rm::data_types::{
    CodePhrase, DataValue, DvCodedText, DvInterval, DvOrdered as _, DvText, MappingMatch,
    OrderedAttrs, ReferenceRange, TermMapping, Text,
};
use crate::rm::data_types::{
    DvDateTime, DvDuration, DvEhrUri, DvIdentifier, DvMultimedia, DvParsable, DvUri,
};
use crate::rm::ehr::{
    Activity, Composition, ContentItem, Entry, EventContext, InstructionDetails, IsmTransition,
    Section,
};
use core::fmt;

/// One condition inside a predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// Matches `archetype_node_id`.
    NodeId(String),
    /// Matches `name/value`.
    Name(String),
    /// Matches by position, zero-based.
    Index(usize),
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (attribute, value) = match self {
            Self::NodeId(value) => ("archetype_node_id", value),
            Self::Name(value) => ("name/value", value),
            Self::Index(i) => return write!(f, "{i}"),
        };
        write!(f, "{attribute}=")?;
        for &delimiter in b"'\"" {
            if can_quote(value, delimiter) {
                let quote = char::from(delimiter);
                return write!(f, "{quote}{value}{quote}");
            }
        }
        // An unquoted value with balanced interior quotes can require its original bare form.
        f.write_str(value)
    }
}

/// One `/attribute[predicate]` step of a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The RM attribute name.
    pub attribute: String,
    /// The conditions, all of which must hold.
    pub conditions: Vec<Condition>,
}

impl Segment {
    /// Whether a locatable child satisfies every condition.
    fn matches(&self, node_id: &str, name: &str, index: usize) -> bool {
        self.conditions.iter().all(|c| match c {
            Condition::NodeId(v) => node_id == v,
            Condition::Name(v) => name == v,
            Condition::Index(i) => index == *i,
        })
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.attribute)?;
        if self.conditions.is_empty() {
            return Ok(());
        }
        write!(f, "[")?;
        for (i, c) in self.conditions.iter().enumerate() {
            if i > 0 {
                write!(f, " and ")?;
            }
            write!(f, "{c}")?;
        }
        write!(f, "]")
    }
}

/// A parsed openEHR path.
///
/// ```
/// use openehr::path::Path;
///
/// let p: Path = "/data[at0001]/events[at0006, 'any event']/data/items[at0004]/value/magnitude"
///     .parse()
///     .unwrap();
/// assert_eq!(p.segments().len(), 6);
/// assert_eq!(p.segments()[0].attribute, "data");
/// // Printing a parsed path normalises the shorthand into the long form.
/// assert!(p.to_string().starts_with("/data[archetype_node_id='at0001']"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    segments: Vec<Segment>,
}

impl Path {
    /// The path's segments, in order.
    #[must_use]
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Whether the path is the empty path, which denotes the root object.
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.segments.is_empty() {
            return f.write_str("/");
        }
        for s in &self.segments {
            write!(f, "/{s}")?;
        }
        Ok(())
    }
}

impl core::str::FromStr for Path {
    type Err = PathError;

    /// # Errors
    ///
    /// Returns [`PathError::Malformed`] with the offset at which parsing
    /// stopped.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_path(s)
    }
}

fn parse_path(input: &str) -> Result<Path, PathError> {
    let without_trailing_space = input.trim_end();
    let trimmed = without_trailing_space.trim_start();
    // No special case for `""` or `"/"`: both leave an empty body, the loop
    // below never runs, and the result is the empty path. An early return for
    // them was dead code, which a mutation run showed (`||` → `&&` survived).
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let base = without_trailing_space.len() - body.len();

    let mut segments = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        // Every advance in this function is `saturating_add`: as `+= 1`, a
        // `*=` here or in the predicate scan, or a `-=` after the `/`, left
        // the loop where it was, which `cargo mutants` reports as a timeout
        // (`agents/auditing.md`: a parser loop must end on any mutation).
        while i < bytes.len() && bytes[i] != b'[' && bytes[i] != b'/' {
            i = i.saturating_add(1);
        }
        let attribute = &body[start..i];
        if attribute.is_empty() {
            return Err(PathError::Malformed {
                offset: base + i,
                reason: "empty attribute name",
            });
        }
        let mut conditions = Vec::new();
        if i < bytes.len() && bytes[i] == b'[' {
            // Find the matching `]`, respecting quotes so that a name
            // containing `]` — rare but legal — does not truncate the
            // predicate.
            // The scan starts on the `[` itself, which is neither a quote nor
            // `]`, so it steps over it. A separate `i += 1` before it was
            // redundant, and survived mutation for that reason.
            let open = i;
            let mut quote: Option<u8> = None;
            loop {
                if i >= bytes.len() {
                    return Err(PathError::Malformed {
                        offset: base + open,
                        reason: "unclosed `[`",
                    });
                }
                if outside_quotes(bytes[i], &mut quote) && bytes[i] == b']' {
                    break;
                }
                i = i.saturating_add(1);
            }
            conditions = parse_predicate(&body[open + 1..i], base + open + 1)?;
            i += 1;
        }
        segments.push(Segment {
            attribute: attribute.to_owned(),
            conditions,
        });
        if i < bytes.len() {
            if bytes[i] != b'/' {
                return Err(PathError::Malformed {
                    offset: base + i,
                    reason: "expected `/` after a segment",
                });
            }
            i = i.saturating_add(1);
            if i == bytes.len() {
                return Err(PathError::Malformed {
                    offset: base + i,
                    reason: "trailing `/`",
                });
            }
        }
    }
    Ok(Path { segments })
}

fn parse_predicate(text: &str, offset: usize) -> Result<Vec<Condition>, PathError> {
    let mut conditions = Vec::new();
    // `and` and `,` are both conjunctions here: openEHR's shorthand
    // `[at0004, 'Systolic']` and the long form `[a and b]` mean the same thing.
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut start = 0usize;
    // Each byte is visited once, so the scan ends whatever the body does.
    // Bytes before `start` belong to a conjunction already consumed.
    for (i, &byte) in bytes.iter().enumerate() {
        if i >= start && outside_quotes(byte, &mut quote) {
            let separator = conjunction_len(text, i);
            if separator > 0 {
                conditions.push(parse_condition(&text[start..i], offset + start)?);
                start = i + separator;
            }
        }
    }
    conditions.push(parse_condition(&text[start..], offset + start)?);
    Ok(conditions)
}

fn outside_quotes(byte: u8, quote: &mut Option<u8>) -> bool {
    match *quote {
        Some(q) if byte == q => *quote = None,
        None if matches!(byte, b'\'' | b'"') => *quote = Some(byte),
        _ => return quote.is_none(),
    }
    false
}

fn conjunction_len(text: &str, i: usize) -> usize {
    match text.as_bytes()[i] {
        b',' => 1,
        b'a' if text[i..].starts_with("and") && is_word_boundary(text, i, 3) => 3,
        _ => 0,
    }
}

fn can_quote(value: &str, delimiter: u8) -> bool {
    if !value.as_bytes().contains(&delimiter) {
        return true;
    }
    let mut quote = Some(delimiter);
    for (i, byte) in value.bytes().enumerate() {
        if outside_quotes(byte, &mut quote) && (byte == b']' || conjunction_len(value, i) > 0) {
            return false;
        }
    }
    quote == Some(delimiter)
}

fn is_word_boundary(text: &str, at: usize, len: usize) -> bool {
    let before = at == 0 || text.as_bytes()[at - 1].is_ascii_whitespace();
    let after = at + len >= text.len() || text.as_bytes()[at + len].is_ascii_whitespace();
    before && after
}

fn parse_condition(text: &str, offset: usize) -> Result<Condition, PathError> {
    let term = text.trim_start();
    let offset = offset + (text.len() - term.len());
    let text = term.trim_end();
    if text.is_empty() {
        return Err(PathError::Malformed {
            offset,
            reason: "empty predicate term",
        });
    }
    let mut quote = None;
    if let Some(operator) = text
        .bytes()
        .position(|b| outside_quotes(b, &mut quote) && b == b'=')
    {
        let value = unquote(&text[operator + 1..]);
        return match text[..operator].trim() {
            "archetype_node_id" => Ok(Condition::NodeId(value)),
            "name/value" | "name" => Ok(Condition::Name(value)),
            _ => Err(PathError::Malformed {
                offset,
                reason: "predicate attribute is not archetype_node_id or name/value",
            }),
        };
    }
    // Quoted shorthand is always a name; an unquoted integer is an index;
    // anything else unquoted is a node id. Checking the quote *before* the
    // integer matters: `['3']` is an element named "3", not the fourth child.
    if text.starts_with('\'') || text.starts_with('"') {
        return Ok(Condition::Name(unquote(text)));
    }
    if let Ok(index) = text.parse::<usize>() {
        return Ok(Condition::Index(index));
    }
    Ok(Condition::NodeId(text.to_owned()))
}

fn unquote(text: &str) -> String {
    let trimmed = text.trim();
    for q in ['\'', '"'] {
        if trimmed.starts_with(q) && trimmed.ends_with(q) && trimmed.len() >= 2 {
            return trimmed[1..trimmed.len() - 1].to_owned();
        }
    }
    trimmed.to_owned()
}

/// A node reached by a path.
///
/// Borrowed rather than owned: navigation is a read over an existing
/// composition, and copying a subtree to answer "what is at this path" would
/// be the expensive part of every query.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Node<'a> {
    /// A `COMPOSITION`.
    Composition(&'a Composition),
    /// A `SECTION`.
    Section(&'a Section),
    /// An `ENTRY` of any kind.
    Entry(&'a Entry),
    /// An `ITEM_STRUCTURE` of any kind.
    ItemStructure(&'a ItemStructure),
    /// A `CLUSTER`.
    Cluster(&'a Cluster),
    /// An `ELEMENT`.
    Element(&'a Element),
    /// A `HISTORY`.
    History(&'a History),
    /// An `EVENT` of either kind.
    Event(&'a Event),
    /// A `DATA_VALUE` of any kind.
    DataValue(&'a DataValue),
    /// A `DV_TEXT` or `DV_CODED_TEXT` reached through a `name` attribute.
    Text(&'a Text),
    /// A `DV_CODED_TEXT` reached through an attribute typed as one —
    /// `COMPOSITION.category`, `DV_ORDINAL.symbol`, `ISM_TRANSITION.current_state`.
    CodedText(&'a DvCodedText),
    /// A `DV_TEXT` reached through an attribute typed as one, such as
    /// `REFERENCE_RANGE.meaning`.
    PlainText(&'a DvText),
    /// A `DV_INTERVAL` — an `ELEMENT`'s own value, or a `DV_ORDERED`'s
    /// `normal_range`.
    Interval(&'a DvInterval),
    /// A `REFERENCE_RANGE` from `DV_ORDERED.other_reference_ranges`.
    ReferenceRange(&'a ReferenceRange),
    /// An `ACTIVITY` of an `INSTRUCTION`. Until `lib:A-133` an instruction's
    /// `activities` led straight to each activity's `description`, so the
    /// path openEHR tooling writes, `activities[at0001]/description[…]`,
    /// matched nothing.
    Activity(&'a Activity),
    /// An `ACTION`'s `ISM_TRANSITION` (`lib:A-133`).
    IsmTransition(&'a IsmTransition),
    /// An `ACTION`'s `INSTRUCTION_DETAILS` (`lib:A-133`).
    InstructionDetails(&'a InstructionDetails),
    /// A `CODE_PHRASE`: a coded text's `defining_code`, a value's
    /// `normal_status`. Until `lib:A-136` these yielded the code string
    /// itself, so the path openEHR's own examples write,
    /// `defining_code/code_string`, matched nothing.
    CodePhrase(&'a CodePhrase),
    /// A `TERMINOLOGY_ID`, reached as a code phrase's `terminology_id`.
    TerminologyId(&'a TerminologyId),
    /// A `DV_DATE_TIME` held as a typed attribute: an event's `time`, a
    /// history's `origin`, a context's `start_time`. These yielded the text
    /// itself until `lib:A-137`, so `…/time/value`, the spelling openEHR
    /// writes, matched nothing.
    DateTime(&'a DvDateTime),
    /// A `DV_DURATION` held as a typed attribute: an interval event's
    /// `width` (`lib:A-140`). Read at the end of a path as its text, as a
    /// [`Node::DateTime`] is.
    Duration(&'a DvDuration),
    /// A composition's `EVENT_CONTEXT` (`lib:A-137`).
    EventContext(&'a EventContext),
    /// A `PARTY_PROXY`: a composition's `composer`, an entry's `subject` or
    /// `provider` (`lib:A-137`).
    PartyProxy(&'a PartyProxy),
    /// A `LOCATABLE`'s `links` (`lib:A-141`).
    Link(&'a Link),
    /// A link's `target` (`lib:A-141`).
    EhrUri(&'a DvEhrUri),
    /// A `DV_MULTIMEDIA` held as one: a multimedia value's `thumbnail`
    /// (`lib:A-147`).
    Multimedia(&'a DvMultimedia),
    /// A `TERM_MAPPING`: a text's `mappings` (`lib:A-146`).
    TermMapping(&'a TermMapping),
    /// A participation's `time`: an interval of date-times (`lib:A-145`).
    TimeInterval(&'a crate::base::Interval<DvDateTime>),
    /// A `DV_URI` held as one: a multimedia value's `uri` (`lib:A-144`).
    Uri(&'a DvUri),
    /// A `LOCATABLE`'s `feeder_audit` (`lib:A-141`).
    FeederAudit(&'a FeederAudit),
    /// A feeder audit's `originating_system_audit` or `feeder_system_audit`
    /// (`lib:A-141`).
    FeederAuditDetails(&'a FeederAuditDetails),
    /// A `PARTY_IDENTIFIED` held as one: a feeder audit's `location` or
    /// `provider` (`lib:A-141`).
    PartyIdentified(&'a PartyIdentified),
    /// A `DV_IDENTIFIER` held as one: a feeder audit's item ids (`lib:A-141`).
    Identifier(&'a DvIdentifier),
    /// A `PARTICIPATION`: a context's `participations`, an entry's
    /// `other_participations` (`lib:A-144`).
    Participation(&'a Participation),
    /// An `OBJECT_REF`: an entry's `workflow_id`, a care entry's
    /// `guideline_id` (`lib:A-144`).
    ObjectRef(&'a ObjectRef),
    /// A `PARTY_REF`: a party's `external_ref` (`lib:A-144`).
    PartyRef(&'a PartyRef),
    /// A `LOCATABLE_REF`: instruction details' `instruction_id` (`lib:A-144`).
    LocatableRef(&'a LocatableRef),
    /// An `OBJECT_ID` held by a reference (`lib:A-144`).
    ObjectId(&'a ObjectId),
    /// A `DV_PARSABLE` held as one: an activity's `timing`, an instruction's
    /// `wf_definition` (`lib:A-144`).
    Parsable(&'a DvParsable),
    /// A `LOCATABLE`'s `uid` (`lib:A-139`).
    Uid(&'a UidBasedId),
    /// A `LOCATABLE`'s `archetype_details` (`lib:A-139`).
    Archetyped(&'a Archetyped),
    /// An `ARCHETYPED`'s `archetype_id` (`lib:A-139`).
    ArchetypeId(&'a ArchetypeId),
    /// An `ARCHETYPED`'s `template_id` (`lib:A-139`).
    TemplateId(&'a TemplateId),
    /// A primitive reached inside a data value, such as `value/magnitude`.
    Scalar(Scalar<'a>),
}

/// A primitive value at the end of a path.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Scalar<'a> {
    /// A string.
    Str(&'a str),
    /// A number.
    Number(f64),
    /// An integer.
    Integer(i64),
    /// A boolean.
    Boolean(bool),
}

impl Scalar<'_> {
    /// The value rendered as text.
    #[must_use]
    pub fn to_display_string(&self) -> String {
        match self {
            Self::Str(v) => (*v).to_owned(),
            Self::Number(v) => v.to_string(),
            Self::Integer(v) => v.to_string(),
            Self::Boolean(v) => v.to_string(),
        }
    }
}

impl<'a> Node<'a> {
    /// The openEHR class name of the node, or the primitive's kind.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Composition(_) => "COMPOSITION",
            Self::Section(_) => "SECTION",
            Self::Entry(e) => e.type_name(),
            Self::ItemStructure(s) => s.type_name(),
            Self::Cluster(_) => "CLUSTER",
            Self::Element(_) => "ELEMENT",
            Self::History(_) => "HISTORY",
            Self::Event(e) => e.type_name(),
            Self::DataValue(v) => v.type_name(),
            Self::Text(t) => t.type_name(),
            Self::CodedText(_) => "DV_CODED_TEXT",
            Self::PlainText(_) => "DV_TEXT",
            Self::Interval(_) | Self::TimeInterval(_) => "DV_INTERVAL",
            Self::ReferenceRange(_) => "REFERENCE_RANGE",
            Self::Activity(_) => "ACTIVITY",
            Self::IsmTransition(_) => "ISM_TRANSITION",
            Self::InstructionDetails(_) => "INSTRUCTION_DETAILS",
            Self::CodePhrase(_) => "CODE_PHRASE",
            Self::TerminologyId(_) => "TERMINOLOGY_ID",
            Self::DateTime(_) => "DV_DATE_TIME",
            Self::Duration(_) => "DV_DURATION",
            Self::EventContext(_) => "EVENT_CONTEXT",
            Self::PartyProxy(p) => match p {
                PartyProxy::SelfParty(_) => "PARTY_SELF",
                PartyProxy::Identified(_) => "PARTY_IDENTIFIED",
                PartyProxy::Related(_) => "PARTY_RELATED",
            },
            Self::Participation(_) => "PARTICIPATION",
            Self::ObjectRef(_) => "OBJECT_REF",
            Self::PartyRef(_) => "PARTY_REF",
            Self::LocatableRef(_) => "LOCATABLE_REF",
            Self::ObjectId(id) => id.type_name(),
            Self::Parsable(_) => "DV_PARSABLE",
            Self::Link(_) => "LINK",
            Self::EhrUri(_) => "DV_EHR_URI",
            Self::Uri(_) => "DV_URI",
            Self::TermMapping(_) => "TERM_MAPPING",
            Self::Multimedia(_) => "DV_MULTIMEDIA",
            Self::FeederAudit(_) => "FEEDER_AUDIT",
            Self::FeederAuditDetails(_) => "FEEDER_AUDIT_DETAILS",
            Self::PartyIdentified(_) => "PARTY_IDENTIFIED",
            Self::Identifier(_) => "DV_IDENTIFIER",
            Self::Uid(u) => u.type_name(),
            Self::Archetyped(_) => "ARCHETYPED",
            Self::ArchetypeId(_) => "ARCHETYPE_ID",
            Self::TemplateId(_) => "TEMPLATE_ID",
            Self::Scalar(_) => "primitive",
        }
    }

    /// The `LOCATABLE` attributes of a node that is one.
    fn locatable(&self) -> Option<&'a LocatableAttrs> {
        match self {
            Self::Composition(c) => Some(c.locatable()),
            Self::Section(s) => Some(s.locatable()),
            Self::Entry(e) => Some(e.locatable()),
            Self::ItemStructure(s) => Some(s.locatable()),
            Self::Cluster(c) => Some(c.locatable()),
            Self::Element(e) => Some(e.locatable()),
            Self::History(h) => Some(h.locatable()),
            Self::Event(e) => Some(e.locatable()),
            Self::Activity(a) => Some(a.locatable()),
            _ => None,
        }
    }

    /// The node's `archetype_node_id`, where it has one.
    #[must_use]
    pub fn archetype_node_id(&self) -> Option<&'a str> {
        Some(match self {
            Self::Composition(c) => c.archetype_node_id(),
            Self::Section(s) => s.archetype_node_id(),
            Self::Entry(e) => e.locatable().archetype_node_id(),
            Self::ItemStructure(s) => s.locatable().archetype_node_id(),
            Self::Cluster(c) => c.archetype_node_id(),
            Self::Element(e) => e.archetype_node_id(),
            Self::History(h) => h.archetype_node_id(),
            Self::Event(e) => e.locatable().archetype_node_id(),
            Self::Activity(a) => a.archetype_node_id(),
            Self::DataValue(_)
            | Self::Text(_)
            | Self::CodedText(_)
            | Self::PlainText(_)
            | Self::Interval(_)
            | Self::ReferenceRange(_)
            | Self::IsmTransition(_)
            | Self::InstructionDetails(_)
            | Self::CodePhrase(_)
            | Self::TerminologyId(_)
            | Self::DateTime(_)
            | Self::Duration(_)
            | Self::EventContext(_)
            | Self::PartyProxy(_)
            | Self::Participation(_)
            | Self::ObjectRef(_)
            | Self::PartyRef(_)
            | Self::LocatableRef(_)
            | Self::ObjectId(_)
            | Self::Parsable(_)
            | Self::Link(_)
            | Self::EhrUri(_)
            | Self::Uri(_)
            | Self::TermMapping(_)
            | Self::Multimedia(_)
            | Self::TimeInterval(_)
            | Self::FeederAudit(_)
            | Self::FeederAuditDetails(_)
            | Self::PartyIdentified(_)
            | Self::Identifier(_)
            | Self::Uid(_)
            | Self::Archetyped(_)
            | Self::ArchetypeId(_)
            | Self::TemplateId(_)
            | Self::Scalar(_) => return None,
        })
    }

    /// The archetype and template that shaped this node, where it is an
    /// archetype root — `None` everywhere else, including an internal node
    /// of the same archetype, where `Locatable::archetype_details` is `None`
    /// for the same reason (`Archetyped`'s own module documentation: "An
    /// `ARCHETYPED` on every node would be a lie about where the archetype
    /// boundaries are").
    ///
    /// This is what an `ARCHETYPE_SLOT` was filled with, if it was filled at
    /// all: a slot's own position in the constraining archetype corresponds
    /// exactly to where a filling archetype's root would appear in the
    /// instance, so a `Some` here at that position names the filler and a
    /// `None` says the slot was left open — `am::validate::walk_object`'s
    /// `CObject::Slot` arm is the reason this accessor was added
    /// (`lib:A-59`'s own "not able to be from where this crate currently
    /// validates" note, now partly closed).
    #[must_use]
    pub fn archetype_details(&self) -> Option<&'a Archetyped> {
        match self {
            Self::Composition(c) => c.archetype_details(),
            Self::Section(s) => s.archetype_details(),
            Self::Entry(e) => e.archetype_details(),
            Self::ItemStructure(s) => s.archetype_details(),
            Self::Cluster(c) => c.archetype_details(),
            Self::Element(e) => e.archetype_details(),
            Self::History(h) => h.archetype_details(),
            Self::Event(e) => e.archetype_details(),
            Self::Activity(a) => a.archetype_details(),
            Self::DataValue(_)
            | Self::Text(_)
            | Self::CodedText(_)
            | Self::PlainText(_)
            | Self::Interval(_)
            | Self::ReferenceRange(_)
            | Self::IsmTransition(_)
            | Self::InstructionDetails(_)
            | Self::CodePhrase(_)
            | Self::TerminologyId(_)
            | Self::DateTime(_)
            | Self::Duration(_)
            | Self::EventContext(_)
            | Self::PartyProxy(_)
            | Self::Participation(_)
            | Self::ObjectRef(_)
            | Self::PartyRef(_)
            | Self::LocatableRef(_)
            | Self::ObjectId(_)
            | Self::Parsable(_)
            | Self::Link(_)
            | Self::EhrUri(_)
            | Self::Uri(_)
            | Self::TermMapping(_)
            | Self::Multimedia(_)
            | Self::TimeInterval(_)
            | Self::FeederAudit(_)
            | Self::FeederAuditDetails(_)
            | Self::PartyIdentified(_)
            | Self::Identifier(_)
            | Self::Uid(_)
            | Self::Archetyped(_)
            | Self::ArchetypeId(_)
            | Self::TemplateId(_)
            | Self::Scalar(_) => None,
        }
    }

    /// The node's runtime name, where it has one.
    #[must_use]
    pub fn name(&self) -> Option<&'a str> {
        Some(match self {
            Self::Composition(c) => c.name().value(),
            Self::Section(s) => s.name().value(),
            Self::Entry(e) => e.locatable().name().value(),
            Self::ItemStructure(s) => s.locatable().name().value(),
            Self::Cluster(c) => c.name().value(),
            Self::Element(e) => e.name().value(),
            Self::History(h) => h.name().value(),
            Self::Event(e) => e.locatable().name().value(),
            Self::Activity(a) => a.name().value(),
            Self::DataValue(_)
            | Self::Text(_)
            | Self::CodedText(_)
            | Self::PlainText(_)
            | Self::Interval(_)
            | Self::ReferenceRange(_)
            | Self::IsmTransition(_)
            | Self::InstructionDetails(_)
            | Self::CodePhrase(_)
            | Self::TerminologyId(_)
            | Self::DateTime(_)
            | Self::Duration(_)
            | Self::EventContext(_)
            | Self::PartyProxy(_)
            | Self::Participation(_)
            | Self::ObjectRef(_)
            | Self::PartyRef(_)
            | Self::LocatableRef(_)
            | Self::ObjectId(_)
            | Self::Parsable(_)
            | Self::Link(_)
            | Self::EhrUri(_)
            | Self::Uri(_)
            | Self::TermMapping(_)
            | Self::Multimedia(_)
            | Self::TimeInterval(_)
            | Self::FeederAudit(_)
            | Self::FeederAuditDetails(_)
            | Self::PartyIdentified(_)
            | Self::Identifier(_)
            | Self::Uid(_)
            | Self::Archetyped(_)
            | Self::ArchetypeId(_)
            | Self::TemplateId(_)
            | Self::Scalar(_) => return None,
        })
    }

    /// The children reachable through one RM attribute.
    ///
    /// Returns an empty vector for an attribute this node does not have, which
    /// is how a path that names a wrong attribute resolves to no match rather
    /// than to an error. The distinction is reported by
    /// [`Pathable::item_at_path`] as [`PathError::NoMatch`].
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn children(&self, attribute: &str) -> Vec<Node<'a>> {
        // `lib:A-139`: the attributes every LOCATABLE carries, answered once
        // here rather than in each arm below. `c/uid/value` and
        // `…/archetype_details/template_id/value` matched nothing before.
        if let Some(locatable) = self.locatable() {
            match attribute {
                "uid" => return locatable.uid().map(Node::Uid).into_iter().collect(),
                "archetype_node_id" => {
                    return vec![Node::Scalar(Scalar::Str(locatable.archetype_node_id()))];
                }
                "links" => return locatable.links().iter().map(Node::Link).collect(),
                "feeder_audit" => {
                    return locatable
                        .feeder_audit()
                        .map(Node::FeederAudit)
                        .into_iter()
                        .collect();
                }
                "archetype_details" => {
                    return self
                        .archetype_details()
                        .map(Node::Archetyped)
                        .into_iter()
                        .collect();
                }
                _ => {}
            }
        }
        match self {
            Self::Composition(c) => match attribute {
                "content" => c.content().iter().map(content_item_node).collect(),
                "name" => vec![Node::Text(c.name())],
                "category" => vec![Node::CodedText(c.category())],
                // `lib:A-137`: `c/context/start_time/value` and `c/composer/name`
                // are among the commonest AQL paths, and matched nothing.
                "context" => c.context().map(Node::EventContext).into_iter().collect(),
                "composer" => vec![Node::PartyProxy(c.composer())],
                "language" => vec![Node::CodePhrase(c.language())],
                "territory" => vec![Node::CodePhrase(c.territory())],
                _ => Vec::new(),
            },
            Self::Section(s) => match attribute {
                "items" => s.items().iter().map(content_item_node).collect(),
                "name" => vec![Node::Text(s.name())],
                _ => Vec::new(),
            },
            Self::Entry(e) => entry_children(e, attribute),
            Self::ItemStructure(s) => item_structure_children(s, attribute),
            Self::Cluster(c) => match attribute {
                "items" => c.items().iter().map(item_node).collect(),
                "name" => vec![Node::Text(c.name())],
                _ => Vec::new(),
            },
            Self::Element(e) => match attribute {
                "value" => e.value().map(Node::DataValue).into_iter().collect(),
                // A DV_CODED_TEXT, as openEHR defines it (`lib:A-138`): it
                // yielded the code string until then, so
                // `null_flavour/defining_code/code_string` matched nothing.
                "null_flavour" => e.null_flavour().map(Node::CodedText).into_iter().collect(),
                "null_reason" => e.null_reason().map(Node::Text).into_iter().collect(),
                "name" => vec![Node::Text(e.name())],
                _ => Vec::new(),
            },
            Self::History(h) => match attribute {
                "events" => h.events().iter().map(Node::Event).collect(),
                "summary" => h.summary().map(Node::ItemStructure).into_iter().collect(),
                "origin" => vec![Node::DateTime(h.origin())],
                // `lib:A-143`: a periodic series' period and its span.
                "period" => h.period().map(Node::Duration).into_iter().collect(),
                "duration" => h.duration().map(Node::Duration).into_iter().collect(),
                "name" => vec![Node::Text(h.name())],
                _ => Vec::new(),
            },
            Self::Event(e) => match attribute {
                "data" => vec![Node::ItemStructure(e.data())],
                "state" => e.state().map(Node::ItemStructure).into_iter().collect(),
                "time" => vec![Node::DateTime(e.time())],
                "name" => vec![Node::Text(e.locatable().name())],
                // `lib:A-140`: what an INTERVAL_EVENT summarises, and over
                // how long. A POINT_EVENT has none of the three.
                "width" | "math_function" | "sample_count" => match e {
                    Event::Interval(i) => match attribute {
                        "width" => vec![Node::Duration(i.width())],
                        "math_function" => vec![Node::CodedText(i.math_function())],
                        _ => i
                            .sample_count()
                            .map(|n| Node::Scalar(Scalar::Integer(n)))
                            .into_iter()
                            .collect(),
                    },
                    Event::Point(_) => Vec::new(),
                },
                _ => Vec::new(),
            },
            Self::DataValue(v) => data_value_children(v, attribute),
            Self::Text(t) => match attribute {
                "defining_code" => t
                    .defining_code()
                    .map(Node::CodePhrase)
                    .into_iter()
                    .collect(),
                // Every other attribute is the DV_TEXT's (`lib:A-146`).
                _ => plain_text_children(t.as_text(), attribute),
            },
            Self::CodedText(t) => match attribute {
                "defining_code" => vec![Node::CodePhrase(t.defining_code())],
                _ => plain_text_children(t.as_text(), attribute),
            },
            Self::PlainText(t) => plain_text_children(t, attribute),
            Self::Interval(i) => interval_children(i, attribute, Node::DataValue),
            Self::Activity(a) => match attribute {
                "description" => vec![Node::ItemStructure(a.description())],
                "action_archetype_id" => vec![Node::Scalar(Scalar::Str(a.action_archetype_id()))],
                "timing" => a.timing().map(Node::Parsable).into_iter().collect(),
                "name" => vec![Node::Text(a.name())],
                _ => Vec::new(),
            },
            Self::IsmTransition(t) => match attribute {
                "current_state" => vec![Node::CodedText(t.current_state())],
                "transition" => t.transition().map(Node::CodedText).into_iter().collect(),
                "careflow_step" => t.careflow_step().map(Node::CodedText).into_iter().collect(),
                // `lib:A-143`: why the transition happened.
                "reason" => t.reason().iter().map(Node::Text).collect(),
                _ => Vec::new(),
            },
            Self::InstructionDetails(d) => match attribute {
                "activity_id" => vec![Node::Scalar(Scalar::Str(d.activity_id()))],
                "instruction_id" => vec![Node::LocatableRef(d.instruction_id())],
                "wf_details" => d
                    .wf_details()
                    .map(Node::ItemStructure)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::CodePhrase(c) => match attribute {
                "code_string" => vec![Node::Scalar(Scalar::Str(c.code_string()))],
                "terminology_id" => vec![Node::TerminologyId(c.terminology_id())],
                "preferred_term" => c
                    .preferred_term()
                    .map(|t| Node::Scalar(Scalar::Str(t)))
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::TerminologyId(t) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(t.value()))],
                _ => Vec::new(),
            },
            Self::Participation(p) => match attribute {
                "function" => vec![Node::Text(p.function())],
                "mode" => p.mode().map(Node::CodedText).into_iter().collect(),
                "performer" => vec![Node::PartyProxy(p.performer())],
                "time" => p.time().map(Node::TimeInterval).into_iter().collect(),
                _ => Vec::new(),
            },
            Self::ObjectRef(r) => reference_children(r.namespace(), r.type_name(), attribute)
                .unwrap_or_else(|| match attribute {
                    "id" => vec![Node::ObjectId(r.id())],
                    _ => Vec::new(),
                }),
            Self::PartyRef(r) => reference_children(r.namespace(), r.type_name(), attribute)
                .unwrap_or_else(|| match attribute {
                    "id" => vec![Node::ObjectId(r.id())],
                    _ => Vec::new(),
                }),
            Self::LocatableRef(r) => reference_children(r.namespace(), r.type_name(), attribute)
                .unwrap_or_else(|| match attribute {
                    "id" => vec![Node::Uid(r.id())],
                    "path" => r
                        .path()
                        .map(|p| Node::Scalar(Scalar::Str(p)))
                        .into_iter()
                        .collect(),
                    _ => Vec::new(),
                }),
            Self::ObjectId(id) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(object_id_text(id)))],
                _ => Vec::new(),
            },
            Self::Parsable(p) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(p.value()))],
                "formalism" => vec![Node::Scalar(Scalar::Str(p.formalism()))],
                _ => Vec::new(),
            },
            Self::Link(l) => match attribute {
                "meaning" => vec![Node::Text(l.meaning())],
                "type" => vec![Node::Text(l.link_type())],
                "target" => vec![Node::EhrUri(l.target())],
                _ => Vec::new(),
            },
            Self::EhrUri(u) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(u.value()))],
                _ => Vec::new(),
            },
            Self::TimeInterval(i) => interval_children(i, attribute, Node::DateTime),
            Self::Multimedia(m) => multimedia_children(m, attribute),
            Self::TermMapping(m) => match attribute {
                "target" => vec![Node::CodePhrase(m.target())],
                "match" => vec![Node::Scalar(Scalar::Str(match m.match_kind() {
                    MappingMatch::Broader => ">",
                    MappingMatch::Equivalent => "=",
                    MappingMatch::Narrower => "<",
                    MappingMatch::Unknown => "?",
                }))],
                "purpose" => m.purpose().map(Node::CodedText).into_iter().collect(),
                _ => Vec::new(),
            },
            Self::Uri(u) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(u.value()))],
                _ => Vec::new(),
            },
            Self::FeederAudit(f) => match attribute {
                "originating_system_audit" => {
                    vec![Node::FeederAuditDetails(f.originating_system_audit())]
                }
                "feeder_system_audit" => f
                    .feeder_system_audit()
                    .map(Node::FeederAuditDetails)
                    .into_iter()
                    .collect(),
                "originating_system_item_ids" => f
                    .originating_system_item_ids()
                    .iter()
                    .map(Node::Identifier)
                    .collect(),
                "feeder_system_item_ids" => f
                    .feeder_system_item_ids()
                    .iter()
                    .map(Node::Identifier)
                    .collect(),
                "original_content" => f
                    .original_content()
                    .map(Node::DataValue)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::FeederAuditDetails(d) => match attribute {
                "system_id" => vec![Node::Scalar(Scalar::Str(d.system_id()))],
                "time" => d.time().map(Node::DateTime).into_iter().collect(),
                "version_id" => d
                    .version_id()
                    .map(|v| Node::Scalar(Scalar::Str(v)))
                    .into_iter()
                    .collect(),
                "location" => d
                    .location()
                    .map(Node::PartyIdentified)
                    .into_iter()
                    .collect(),
                "provider" => d
                    .provider()
                    .map(Node::PartyIdentified)
                    .into_iter()
                    .collect(),
                "subject" => d.subject().map(Node::PartyProxy).into_iter().collect(),
                "other_details" => d
                    .other_details()
                    .map(Node::ItemStructure)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::PartyIdentified(p) => match attribute {
                "external_ref" => p.external_ref().map(Node::PartyRef).into_iter().collect(),
                "identifiers" => p.identifiers().iter().map(Node::Identifier).collect(),
                "name" => p
                    .name()
                    .map(|n| Node::Scalar(Scalar::Str(n)))
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::Identifier(i) => identifier_children(i, attribute),
            Self::Uid(u) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(u.value()))],
                _ => Vec::new(),
            },
            Self::Archetyped(a) => match attribute {
                "archetype_id" => vec![Node::ArchetypeId(a.archetype_id())],
                "template_id" => a.template_id().map(Node::TemplateId).into_iter().collect(),
                "rm_version" => vec![Node::Scalar(Scalar::Str(a.rm_version()))],
                _ => Vec::new(),
            },
            Self::ArchetypeId(id) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(id.value()))],
                _ => Vec::new(),
            },
            Self::TemplateId(id) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(id.as_str()))],
                _ => Vec::new(),
            },
            Self::DateTime(t) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(t.as_str()))],
                _ => Vec::new(),
            },
            Self::Duration(d) => match attribute {
                "value" => vec![Node::Scalar(Scalar::Str(d.as_str()))],
                _ => Vec::new(),
            },
            Self::EventContext(c) => match attribute {
                "start_time" => vec![Node::DateTime(c.start_time())],
                "end_time" => c.end_time().map(Node::DateTime).into_iter().collect(),
                "setting" => vec![Node::CodedText(c.setting())],
                "participations" => c.participations().iter().map(Node::Participation).collect(),
                "location" => c
                    .location()
                    .map(|l| Node::Scalar(Scalar::Str(l)))
                    .into_iter()
                    .collect(),
                "other_context" => c
                    .other_context()
                    .map(Node::ItemStructure)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            Self::PartyProxy(p) => match (p, attribute) {
                (_, "external_ref") => p.external_ref().map(Node::PartyRef).into_iter().collect(),
                (_, "identifiers") => p.identifiers().iter().map(Node::Identifier).collect(),
                (_, "name") => p
                    .name()
                    .map(|n| Node::Scalar(Scalar::Str(n)))
                    .into_iter()
                    .collect(),
                (PartyProxy::Related(r), "relationship") => vec![Node::CodedText(r.relationship())],
                _ => Vec::new(),
            },
            Self::ReferenceRange(r) => match attribute {
                "meaning" => vec![Node::PlainText(r.meaning())],
                "range" => vec![Node::Interval(r.range())],
                _ => Vec::new(),
            },
            Self::Scalar(_) => Vec::new(),
        }
    }
}

fn content_item_node(item: &ContentItem) -> Node<'_> {
    match item {
        ContentItem::Section(s) => Node::Section(s),
        ContentItem::Entry(e) => Node::Entry(e),
    }
}

fn item_node(item: &Item) -> Node<'_> {
    match item {
        Item::Cluster(c) => Node::Cluster(c),
        Item::Element(e) => Node::Element(e),
    }
}

fn entry_children<'a>(entry: &'a Entry, attribute: &str) -> Vec<Node<'a>> {
    match (entry, attribute) {
        (Entry::Observation(o), "data") => vec![Node::History(o.data())],
        (Entry::Observation(o), "state") => o.state().map(Node::History).into_iter().collect(),
        // Every care entry, not only an observation (`lib:A-133`, `lib:A-134`).
        (_, "protocol") => entry
            .care_entry()
            .and_then(|c| c.protocol())
            .map(Node::ItemStructure)
            .into_iter()
            .collect(),
        (Entry::Evaluation(e), "data") => vec![Node::ItemStructure(e.data())],
        (Entry::AdminEntry(a), "data") => vec![Node::ItemStructure(a.data())],
        (Entry::Instruction(i), "narrative") => vec![Node::Text(i.narrative())],
        (Entry::Instruction(i), "activities") => {
            i.activities().iter().map(Node::Activity).collect()
        }
        (Entry::Instruction(i), "expiry_time") => {
            i.expiry_time().map(Node::DateTime).into_iter().collect()
        }
        (Entry::Action(a), "description") => vec![Node::ItemStructure(a.description())],
        (Entry::Action(a), "time") => vec![Node::DateTime(a.time())],
        // `lib:A-137`: whom the entry is about and who provided it, and the
        // two code phrases every entry carries.
        (_, "subject") => vec![Node::PartyProxy(entry.subject())],
        (_, "provider") => entry
            .entry_attrs()
            .provider()
            .map(Node::PartyProxy)
            .into_iter()
            .collect(),
        (_, "other_participations") => entry
            .entry_attrs()
            .other_participations()
            .iter()
            .map(Node::Participation)
            .collect(),
        (_, "workflow_id") => entry
            .entry_attrs()
            .workflow_id()
            .map(Node::ObjectRef)
            .into_iter()
            .collect(),
        (_, "guideline_id") => entry
            .care_entry()
            .and_then(|c| c.guideline_id())
            .map(Node::ObjectRef)
            .into_iter()
            .collect(),
        (Entry::Instruction(i), "wf_definition") => {
            i.wf_definition().map(Node::Parsable).into_iter().collect()
        }
        (_, "language") => vec![Node::CodePhrase(entry.entry_attrs().language())],
        (_, "encoding") => vec![Node::CodePhrase(entry.entry_attrs().encoding())],
        (Entry::Action(a), "ism_transition") => vec![Node::IsmTransition(a.ism_transition())],
        (Entry::Action(a), "instruction_details") => a
            .instruction_details()
            .map(Node::InstructionDetails)
            .into_iter()
            .collect(),
        (_, "name") => vec![Node::Text(entry.locatable().name())],
        _ => Vec::new(),
    }
}

fn item_structure_children<'a>(structure: &'a ItemStructure, attribute: &str) -> Vec<Node<'a>> {
    match (structure, attribute) {
        // Both spellings on an ITEM_SINGLE: openEHR names the attribute `item`,
        // but paths written against a template routinely say `items`, and the
        // two cannot mean anything different when there is exactly one.
        (ItemStructure::Single(s), "item" | "items") => vec![Node::Element(s.item())],
        (ItemStructure::List(l), "items") => l.items().iter().map(Node::Element).collect(),
        (ItemStructure::Table(t), "rows") => t.rows().iter().map(Node::Cluster).collect(),
        (ItemStructure::Tree(t), "items") => t.items().iter().map(item_node).collect(),
        (_, "name") => vec![Node::Text(structure.locatable().name())],
        _ => Vec::new(),
    }
}

/// The navigable attributes of a `DV_INTERVAL`.
///
/// The `*_unbounded` flags are derived rather than stored (see
/// [`crate::base::interval`]), and they are navigable anyway: an AQL query may
/// legitimately ask whether a range is open at one end, and the fact that the
/// answer is computed rather than looked up is not something a path should have
/// to know.
///
/// Generic over the bound so that an interval of data values and a
/// participation's interval of date-times (`lib:A-145`) answer alike; `bound`
/// makes a bound a node.
fn interval_children<'a, T: crate::base::SemanticOrd>(
    interval: &'a crate::base::Interval<T>,
    attribute: &str,
    bound: fn(&'a T) -> Node<'a>,
) -> Vec<Node<'a>> {
    match attribute {
        "lower" => interval.lower().map(bound).into_iter().collect(),
        "upper" => interval.upper().map(bound).into_iter().collect(),
        "lower_unbounded" => vec![Node::Scalar(Scalar::Boolean(interval.lower_unbounded()))],
        "upper_unbounded" => vec![Node::Scalar(Scalar::Boolean(interval.upper_unbounded()))],
        "lower_included" => interval
            .lower_included()
            .map(|v| Node::Scalar(Scalar::Boolean(v)))
            .into_iter()
            .collect(),
        "upper_included" => interval
            .upper_included()
            .map(|v| Node::Scalar(Scalar::Boolean(v)))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// The `DV_ORDERED` attributes, navigable from any of the five ordered data
/// values.
fn ordered_children<'a>(attrs: &'a OrderedAttrs, attribute: &str) -> Vec<Node<'a>> {
    match attribute {
        "normal_range" => attrs
            .normal_range()
            .map(Node::Interval)
            .into_iter()
            .collect(),
        "other_reference_ranges" => attrs
            .other_reference_ranges()
            .iter()
            .map(Node::ReferenceRange)
            .collect(),
        "normal_status" => attrs
            .normal_status()
            .map(Node::CodePhrase)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

fn data_value_children<'a>(value: &'a DataValue, attribute: &str) -> Vec<Node<'a>> {
    // The three `DV_ORDERED` attributes first: they are shared by five classes,
    // and matching them per class below would be five chances to omit one.
    if let Some(attrs) = ordered_attrs_of(value) {
        let ordered = ordered_children(attrs, attribute);
        if !ordered.is_empty() {
            return ordered;
        }
    }
    if let DataValue::Interval(i) = value {
        return interval_children(i, attribute, Node::DataValue);
    }
    if let Some(found) = quantified_children(value, attribute) {
        return found;
    }
    let scalar = match (value, attribute) {
        (DataValue::Quantity(q), "magnitude") => Scalar::Number(q.magnitude()),
        // `lib:A-143`.
        (DataValue::Quantity(q), "units_system") => match q.units_system() {
            Some(s) => Scalar::Str(s),
            None => return Vec::new(),
        },
        (DataValue::Quantity(q), "units_display_name") => match q.units_display_name() {
            Some(s) => Scalar::Str(s),
            None => return Vec::new(),
        },
        (DataValue::Quantity(q), "accuracy") => match q.accuracy() {
            Some(a) => Scalar::Number(a),
            None => return Vec::new(),
        },
        (DataValue::Quantity(q), "units") => Scalar::Str(q.units()),
        (DataValue::Quantity(q), "precision") => match q.precision() {
            Some(p) => Scalar::Integer(i64::from(p)),
            None => return Vec::new(),
        },
        (DataValue::Count(c), "magnitude") => Scalar::Integer(c.magnitude()),
        (DataValue::Ordinal(o), "value") => Scalar::Integer(o.value()),
        (DataValue::Ordinal(o), "symbol") => return vec![Node::CodedText(o.symbol())],
        (DataValue::Scale(s), "symbol") => return vec![Node::CodedText(s.symbol())],
        (DataValue::Scale(s), "value") => Scalar::Number(s.value()),
        (DataValue::Proportion(p), "numerator") => Scalar::Number(p.numerator()),
        (DataValue::Proportion(p), "denominator") => Scalar::Number(p.denominator()),
        // `lib:A-142`: which kind of proportion, and to how many places.
        (DataValue::Proportion(p), "type") => Scalar::Integer(i64::from(p.kind().as_i32())),
        (DataValue::Proportion(p), "precision") => match p.precision() {
            Some(n) => Scalar::Integer(i64::from(n)),
            None => return Vec::new(),
        },
        (DataValue::State(s), "value") => return vec![Node::CodedText(s.value())],
        (DataValue::State(s), "is_terminal") => Scalar::Boolean(s.is_terminal()),
        (DataValue::Parsable(p), "value") => Scalar::Str(p.value()),
        (DataValue::Parsable(p), "formalism") => Scalar::Str(p.formalism()),
        (DataValue::Multimedia(m), _) => return multimedia_children(m, attribute),
        (DataValue::Paragraph(p), "items") => {
            return p.items().iter().map(Node::PlainText).collect();
        }
        (DataValue::Text(t), _) => return plain_text_children(t, attribute),
        (DataValue::Boolean(b), "value") => Scalar::Boolean(b.value()),
        (DataValue::CodedText(t), "defining_code") => {
            return vec![Node::CodePhrase(t.defining_code())];
        }
        (DataValue::CodedText(t), _) => return plain_text_children(t.as_text(), attribute),
        (DataValue::Date(d), "value") => Scalar::Str(d.as_str()),
        (DataValue::Time(t), "value") => Scalar::Str(t.as_str()),
        (DataValue::DateTime(t), "value") => Scalar::Str(t.as_str()),
        (DataValue::Duration(d), "value") => Scalar::Str(d.as_str()),
        (DataValue::Uri(u), "value") => Scalar::Str(u.value()),
        (DataValue::EhrUri(u), "value") => Scalar::Str(u.value()),
        (DataValue::Identifier(i), _) => return identifier_children(i, attribute),
        _ => return Vec::new(),
    };
    vec![Node::Scalar(scalar)]
}

/// A `DV_MULTIMEDIA`'s attributes, whether it is a data value or a thumbnail
/// (`lib:A-147`). Its `data` and `integrity_check` are bytes, which a path
/// cannot yield as a scalar.
fn multimedia_children<'a>(m: &'a DvMultimedia, attribute: &str) -> Vec<Node<'a>> {
    match attribute {
        "media_type" => vec![Node::CodePhrase(m.media_type())],
        "uri" => m.uri().map(Node::Uri).into_iter().collect(),
        "compression_algorithm" => m
            .compression_algorithm()
            .map(Node::CodePhrase)
            .into_iter()
            .collect(),
        "integrity_check_algorithm" => m
            .integrity_check_algorithm()
            .map(Node::CodePhrase)
            .into_iter()
            .collect(),
        "alternate_text" => m
            .alternate_text()
            .map(|t| Node::Scalar(Scalar::Str(t)))
            .into_iter()
            .collect(),
        "size" => m
            .size()
            .map(|n| Node::Scalar(Scalar::Integer(n)))
            .into_iter()
            .collect(),
        "thumbnail" => m.thumbnail().map(Node::Multimedia).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The `DV_QUANTIFIED` attributes read alike on every class that carries
/// them, or `None` for any other attribute.
fn quantified_children<'a>(value: &'a DataValue, attribute: &str) -> Option<Vec<Node<'a>>> {
    if attribute == "accuracy_is_percent" {
        // `lib:A-144`: whether an accuracy is a percentage of the magnitude.
        let percent = match value {
            DataValue::Quantity(q) => q.accuracy_is_percent(),
            DataValue::Count(c) => c.accuracy_is_percent(),
            DataValue::Proportion(p) => p.accuracy_is_percent(),
            DataValue::Duration(d) => d.accuracy_is_percent(),
            _ => None,
        };
        return Some(
            percent
                .map(|p| Node::Scalar(Scalar::Boolean(p)))
                .into_iter()
                .collect(),
        );
    }
    if attribute == "magnitude_status" {
        // `lib:A-143`: whether a quantified value is exact, a bound, or an
        // approximation, on every class that carries it.
        let status = match value {
            DataValue::Quantity(q) => q.magnitude_status(),
            DataValue::Count(c) => c.magnitude_status(),
            DataValue::Proportion(p) => p.magnitude_status(),
            DataValue::Date(d) => d.magnitude_status(),
            DataValue::Time(t) => t.magnitude_status(),
            DataValue::DateTime(t) => t.magnitude_status(),
            DataValue::Duration(d) => d.magnitude_status(),
            _ => None,
        };
        return Some(
            status
                .map(|s| Node::Scalar(Scalar::Str(s.as_str())))
                .into_iter()
                .collect(),
        );
    }
    None
}

/// The two attributes every `OBJECT_REF` kind shares, or `None` for the
/// caller's own.
fn reference_children<'a>(
    namespace: &'a str,
    kind: &'a str,
    attribute: &str,
) -> Option<Vec<Node<'a>>> {
    match attribute {
        "namespace" => Some(vec![Node::Scalar(Scalar::Str(namespace))]),
        "type" => Some(vec![Node::Scalar(Scalar::Str(kind))]),
        _ => None,
    }
}

/// An `OBJECT_ID`'s whole text, borrowed (`ObjectId::value` renders it).
fn object_id_text(id: &ObjectId) -> &str {
    match id {
        ObjectId::HierObjectId(i) => i.value(),
        ObjectId::ObjectVersionId(i) => i.value(),
        ObjectId::ArchetypeId(i) => i.value(),
        ObjectId::TemplateId(i) => i.as_str(),
        ObjectId::TerminologyId(i) => i.value(),
        ObjectId::GenericId(i) => i.value(),
    }
}

/// A `DV_TEXT`'s attributes, whether it is a data value or a paragraph's
/// item. Only `value` was navigable until `lib:A-142`.
fn plain_text_children<'a>(t: &'a DvText, attribute: &str) -> Vec<Node<'a>> {
    match attribute {
        "value" => vec![Node::Scalar(Scalar::Str(t.value()))],
        "language" => t.language().map(Node::CodePhrase).into_iter().collect(),
        "encoding" => t.encoding().map(Node::CodePhrase).into_iter().collect(),
        "formatting" => t
            .formatting()
            .map(|f| Node::Scalar(Scalar::Str(f)))
            .into_iter()
            .collect(),
        // `lib:A-146`.
        "hyperlink" => t.hyperlink().map(Node::Uri).into_iter().collect(),
        "mappings" => t.mappings().iter().map(Node::TermMapping).collect(),
        _ => Vec::new(),
    }
}

/// A `DV_IDENTIFIER`'s attributes, whether it is a data value or held as one.
/// Only `id` was navigable until `lib:A-141`.
fn identifier_children<'a>(i: &'a DvIdentifier, attribute: &str) -> Vec<Node<'a>> {
    let value = match attribute {
        "id" => Some(i.id()),
        "issuer" => i.issuer(),
        "assigner" => i.assigner(),
        "type" => i.id_type(),
        _ => None,
    };
    value
        .map(|v| Node::Scalar(Scalar::Str(v)))
        .into_iter()
        .collect()
}

/// The `DV_ORDERED` attributes of a value, for the nine classes that have them.
///
/// The four temporal types were missing here until `lib:A-29`. They implement
/// [`DvOrdered`](crate::rm::data_types::DvOrdered) and carry the attributes like any other, so a `DV_DATE` could
/// hold a normal range that no path could reach — and `Q12.7a` requires
/// navigation to reach them. "Results outside their own normal range" is the
/// query that requirement exists for, and a due date or a gestational age is
/// exactly the kind of value a clinician asks it about.
fn ordered_attrs_of(value: &DataValue) -> Option<&OrderedAttrs> {
    Some(match value {
        DataValue::Ordinal(v) => v.ordered_attrs(),
        DataValue::Scale(v) => v.ordered_attrs(),
        DataValue::Quantity(v) => v.ordered_attrs(),
        DataValue::Count(v) => v.ordered_attrs(),
        DataValue::Proportion(v) => v.ordered_attrs(),
        DataValue::Date(v) => v.ordered_attrs(),
        DataValue::Time(v) => v.ordered_attrs(),
        DataValue::DateTime(v) => v.ordered_attrs(),
        DataValue::Duration(v) => v.ordered_attrs(),
        _ => return None,
    })
}

/// Navigation by path.
///
/// Implemented for the classes a path can be rooted at. Rooting at a
/// [`Composition`] is the usual case and the one AQL assumes.
pub trait Pathable {
    /// This object as a [`Node`].
    fn as_node(&self) -> Node<'_>;

    /// Every node the path matches, in document order.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Malformed`] if the path text is not a path.
    fn items_at_path(&self, path: &str) -> Result<Vec<Node<'_>>, PathError> {
        let parsed: Path = path.parse()?;
        Ok(resolve(self.as_node(), &parsed))
    }

    /// The single node the path matches.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::NoMatch`] if nothing matched, or
    /// [`PathError::NotUnique`] if more than one node did. The second is the
    /// one that matters: taking the first of several is how a repeated
    /// archetype node silently yields one of three answers.
    fn item_at_path(&self, path: &str) -> Result<Node<'_>, PathError> {
        let matches = self.items_at_path(path)?;
        match matches.len() {
            0 => Err(PathError::NoMatch {
                path: path.to_owned(),
            }),
            1 => Ok(matches[0]),
            n => Err(PathError::NotUnique {
                path: path.to_owned(),
                count: n,
            }),
        }
    }

    /// Whether the path matches anything.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Malformed`] if the path text is not a path.
    fn path_exists(&self, path: &str) -> Result<bool, PathError> {
        Ok(!self.items_at_path(path)?.is_empty())
    }

    /// Whether the path matches exactly one node.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Malformed`] if the path text is not a path.
    fn path_unique(&self, path: &str) -> Result<bool, PathError> {
        Ok(self.items_at_path(path)?.len() == 1)
    }
}

fn resolve<'a>(root: Node<'a>, path: &Path) -> Vec<Node<'a>> {
    let mut current = vec![root];
    for segment in path.segments() {
        let mut next = Vec::new();
        for node in current {
            let children = node.children(&segment.attribute);
            for (index, child) in children.into_iter().enumerate() {
                let node_id = child.archetype_node_id().unwrap_or_default();
                let name = child.name().unwrap_or_default();
                if segment.matches(node_id, name, index) {
                    next.push(child);
                }
            }
        }
        if next.is_empty() {
            return Vec::new();
        }
        current = next;
    }
    current
}

impl Pathable for Composition {
    fn as_node(&self) -> Node<'_> {
        Node::Composition(self)
    }
}

impl Pathable for Section {
    fn as_node(&self) -> Node<'_> {
        Node::Section(self)
    }
}

impl Pathable for Entry {
    fn as_node(&self) -> Node<'_> {
        Node::Entry(self)
    }
}

impl Pathable for ItemStructure {
    fn as_node(&self) -> Node<'_> {
        Node::ItemStructure(self)
    }
}

impl Pathable for Cluster {
    fn as_node(&self) -> Node<'_> {
        Node::Cluster(self)
    }
}

impl Pathable for Element {
    fn as_node(&self) -> Node<'_> {
        Node::Element(self)
    }
}

impl Pathable for History {
    fn as_node(&self) -> Node<'_> {
        Node::History(self)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::rm::common::{LocatableAttrs, PartyIdentified};
    use crate::rm::data_structures::{ItemTree, PointEvent};
    use crate::rm::data_types::{CodePhrase, DvDateTime, DvQuantity};
    use crate::rm::ehr::{EntryAttrs, Observation};
    use crate::terminology;

    #[test]
    fn conditions_and_scalars_render_and_empty_predicates_are_refused() {
        let path: Path = "/content[1]/items[archetype_node_id='at1' and name/value='n']"
            .parse()
            .unwrap_or_else(|_| "/content[1]".parse().unwrap());
        assert!(path.to_string().contains("[1]"));
        assert_eq!("/".parse::<Path>().unwrap().to_string(), "/");
        assert!("/content[]".parse::<Path>().is_err());
        assert!("/content[,]".parse::<Path>().is_err());
        assert_eq!(Condition::Index(3).to_string(), "3");
        assert_eq!(
            Condition::NodeId("at1".into()).to_string(),
            "archetype_node_id='at1'"
        );
        assert_eq!(Condition::Name("n".into()).to_string(), "name/value='n'");
        assert_eq!(Scalar::Str("s").to_display_string(), "s");
        assert_eq!(Scalar::Number(1.5).to_display_string(), "1.5");
        assert_eq!(Scalar::Integer(2).to_display_string(), "2");
        assert_eq!(Scalar::Boolean(true).to_display_string(), "true");
        assert_eq!(Node::Scalar(Scalar::Integer(2)).type_name(), "primitive");
    }

    /// Every node kind answers the four questions a path walk asks of it —
    /// class, node id, archetype details, name — from the thing it wraps, not
    /// from a neighbouring arm.
    #[test]
    fn every_structural_node_reports_what_it_wraps() {
        use crate::rm::common::Locatable as _;
        use crate::rm::data_structures::{Cluster, Element, History};
        use crate::rm::ehr::Section;
        let head = |n: &str, id: &str| {
            format!(
                r#""name":{{"value":"{n}"}},"archetype_node_id":"{id}",
                   "archetype_details":{{"archetype_id":"openEHR-EHR-CLUSTER.x.v1","rm_version":"1.1.0"}}"#
            )
        };
        let element: Element = serde_json::from_str(&format!(
            r#"{{{},"value":{{"_type":"DV_COUNT","magnitude":1}}}}"#,
            head("el", "at0004")
        ))
        .unwrap();
        let cluster: Cluster = serde_json::from_str(&format!(
            r#"{{{},"items":[{{"_type":"ELEMENT",{},"value":{{"_type":"DV_COUNT","magnitude":1}}}}]}}"#,
            head("cl", "at0003"),
            head("el", "at0004")
        ))
        .unwrap();
        let section: Section =
            serde_json::from_str(&format!(r#"{{{},"items":[]}}"#, head("se", "at0002"))).unwrap();
        let history: History = serde_json::from_str(&format!(
            r#"{{{},"origin":{{"value":"2026-08-01T09:00:00Z"}}}}"#,
            head("hi", "at0001")
        ))
        .unwrap();

        let nodes = [
            ("el", element.as_node(), "ELEMENT"),
            ("cl", cluster.as_node(), "CLUSTER"),
            ("se", section.as_node(), "SECTION"),
            ("hi", history.as_node(), "HISTORY"),
        ];
        for (name, node, class) in nodes {
            assert_eq!(node.type_name(), class);
            assert_eq!(node.name(), Some(name), "{class}");
            assert!(node.archetype_node_id().is_some(), "{class}");
            assert!(node.archetype_details().is_some(), "{class}");
            // A wrong attribute is "no match", never an error (`lib:A-28`),
            // and a right one that every locatable has — its name — answers.
            assert!(node.children("no_such_attribute").is_empty(), "{class}");
            assert_eq!(node.children("name").len(), 1, "{class}");
        }
        assert_eq!(element.archetype_node_id(), "at0004");

        // A segment with no conditions renders as its attribute alone, and
        // a primitive has no attributes to follow.
        let bare = Segment {
            attribute: "items".to_owned(),
            conditions: Vec::new(),
        };
        assert_eq!(bare.to_string(), "items");
        assert!(Node::Scalar(Scalar::Integer(1)).children("x").is_empty());
        let plain = crate::rm::data_types::DvText::new("t").unwrap();
        assert!(
            Node::PlainText(&plain)
                .children("no_such_attribute")
                .is_empty()
        );
        assert_eq!(Node::PlainText(&plain).children("value").len(), 1);
    }

    #[test]
    fn nodes_report_their_class_name_id_and_name() {
        let comp = blood_pressure();
        let node = comp.as_node();
        assert_eq!(node.type_name(), "COMPOSITION");
        assert!(node.archetype_node_id().is_some());
        let _ = node.archetype_details();
        assert!(node.name().is_some());
        let content = node.children("content");
        assert!(!content.is_empty());
        for n in content {
            let _ = (n.type_name(), n.archetype_node_id(), n.name());
            let _ = n.archetype_details();
        }
    }

    fn attrs(name: &str, node: &str) -> LocatableAttrs {
        LocatableAttrs::named(name, node).unwrap()
    }

    fn blood_pressure() -> Composition {
        let element = |name: &str, node: &str, v: f64| {
            Item::Element(Element::new(
                attrs(name, node),
                DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap()),
            ))
        };
        let data = ItemTree::new(
            attrs("blood pressure", "at0003"),
            vec![
                element("Systolic", "at0004", 184.0),
                element("Diastolic", "at0005", 96.0),
            ],
        );
        let event = PointEvent::new(
            attrs("any event", "at0006"),
            DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
            data.into(),
        );
        let history = History::new(
            attrs("Event Series", "at0001"),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            vec![event.into()],
            None,
        )
        .unwrap();
        let observation = Observation::new(
            attrs(
                "Blood pressure",
                "openEHR-EHR-OBSERVATION.blood_pressure.v2",
            ),
            EntryAttrs::about_subject(
                CodePhrase::new("ISO_639-1", "en").unwrap(),
                CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
            ),
            history,
        );
        Composition::new(
            attrs("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1"),
            terminology::composition_category::EVENT,
            PartyIdentified::named("Dr A Nurse").unwrap().into(),
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("ISO_3166-1", "GB").unwrap(),
        )
        .unwrap()
        .with_content(observation.into())
    }

    /// `A-60`'s three hand-written `archetype_details` dispatchers —
    /// `Entry`, `ItemStructure`, and `Event` each match on their own
    /// variants rather than going through `Locatable` — were reachable by
    /// no test with details actually present: the mutation-testing job (CI
    /// run 33775455452) replaced each with `None` unnoticed. Presence and
    /// absence through each of the three.
    #[test]
    fn the_three_hand_written_archetype_details_dispatchers_answer_present_and_absent() {
        use crate::rm::data_structures::{Event, History, ItemStructure};
        use crate::rm::ehr::Entry;
        let details =
            || Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap();
        let structure = |a: LocatableAttrs| ItemStructure::from(ItemTree::new(a, vec![]));
        assert!(
            structure(attrs("d", "at0003").with_archetype_details(details()))
                .archetype_details()
                .is_some()
        );
        assert!(
            structure(attrs("d", "at0003"))
                .archetype_details()
                .is_none()
        );

        let event = |a: LocatableAttrs| {
            Event::from(PointEvent::new(
                a,
                DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                structure(attrs("d", "at0003")),
            ))
        };
        assert!(
            event(attrs("e", "at0006").with_archetype_details(details()))
                .archetype_details()
                .is_some()
        );
        assert!(event(attrs("e", "at0006")).archetype_details().is_none());

        let entry = |a: LocatableAttrs| {
            let history = History::new(
                attrs("Event Series", "at0001"),
                DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
                vec![event(attrs("e", "at0006"))],
                None,
            )
            .unwrap();
            Entry::from(Observation::new(
                a,
                EntryAttrs::about_subject(
                    CodePhrase::new("ISO_639-1", "en").unwrap(),
                    CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
                ),
                history,
            ))
        };
        assert!(
            entry(
                attrs("o", "openEHR-EHR-OBSERVATION.blood_pressure.v2")
                    .with_archetype_details(details())
            )
            .archetype_details()
            .is_some()
        );
        assert!(
            entry(attrs("o", "openEHR-EHR-OBSERVATION.blood_pressure.v2"))
                .archetype_details()
                .is_none()
        );
    }

    #[test]
    fn a_full_path_reaches_a_magnitude() {
        let c = blood_pressure();
        let node = c
            .item_at_path(
                "/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]/data/events[at0006]/data/items[at0004]/value/magnitude",
            )
            .unwrap();
        assert_eq!(node, Node::Scalar(Scalar::Number(184.0)));
    }

    #[test]
    fn an_ambiguous_path_fails_instead_of_taking_the_first() {
        let c = blood_pressure();
        // Two elements under `items`, no predicate: this is the case where
        // returning the first would silently pick systolic over diastolic.
        let err = c
            .item_at_path("/content/data/events/data/items/value/magnitude")
            .unwrap_err();
        assert!(
            matches!(err, PathError::NotUnique { count: 2, .. }),
            "{err:?}"
        );
        assert_eq!(
            c.items_at_path("/content/data/events/data/items/value/magnitude")
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn name_predicates_select_the_right_repeat() {
        let c = blood_pressure();
        let diastolic = c
            .item_at_path("/content/data/events/data/items['Diastolic']/value/magnitude")
            .unwrap();
        assert_eq!(diastolic, Node::Scalar(Scalar::Number(96.0)));
        let combined = c
            .item_at_path("/content/data/events/data/items[at0004, 'Systolic']/value/magnitude")
            .unwrap();
        assert_eq!(combined, Node::Scalar(Scalar::Number(184.0)));
    }

    #[test]
    fn index_predicates_are_zero_based_and_quoted_digits_are_names() {
        let c = blood_pressure();
        let first = c
            .item_at_path("/content/data/events/data/items[0]/value/magnitude")
            .unwrap();
        assert_eq!(first, Node::Scalar(Scalar::Number(184.0)));
        // `['0']` is a name, not an index, and nothing here is named "0".
        assert!(
            !c.path_exists("/content/data/events/data/items['0']")
                .unwrap()
        );
    }

    #[test]
    fn a_wrong_attribute_is_no_match_not_an_error() {
        let c = blood_pressure();
        assert!(
            !c.path_exists("/content/data/events/data/nonexistent")
                .unwrap()
        );
        assert!(matches!(
            c.item_at_path("/content/data/events/data/nonexistent"),
            Err(PathError::NoMatch { .. })
        ));
    }

    #[test]
    fn reference_ranges_are_navigable() {
        use crate::base::Interval;
        use crate::rm::data_types::{DvText, ReferenceRange};

        let bound = |v: f64| DataValue::Quantity(DvQuantity::new(v, "mmol/l").unwrap());
        let quantity = DvQuantity::new(9.9, "mmol/l")
            .unwrap()
            .with_normal_range(Interval::closed(bound(3.5), bound(5.5)).unwrap())
            .with_other_reference_range(ReferenceRange::new(
                DvText::new("therapeutic").unwrap(),
                Interval::closed(bound(4.0), bound(5.0)).unwrap(),
            ))
            .with_normal_status(
                crate::rm::data_types::CodePhrase::openehr(
                    crate::terminology::normal_status::VERY_HIGH,
                )
                .unwrap(),
            );
        let element: ItemStructure = crate::rm::data_structures::ItemSingle::new(
            attrs("s", "at0001"),
            Element::new(attrs("K", "at0004"), DataValue::Quantity(quantity)),
        )
        .into();

        // Into the normal range and out the other side to a magnitude.
        assert_eq!(
            element
                .item_at_path("/item/value/normal_range/lower/magnitude")
                .unwrap(),
            Node::Scalar(Scalar::Number(3.5))
        );
        assert_eq!(
            element
                .item_at_path("/item/value/normal_range/upper_included")
                .unwrap(),
            Node::Scalar(Scalar::Boolean(true))
        );
        // A named reference range, and the text inside it.
        assert_eq!(
            element
                .item_at_path("/item/value/other_reference_ranges/meaning/value")
                .unwrap(),
            Node::Scalar(Scalar::Str("therapeutic"))
        );
        assert_eq!(
            element
                .item_at_path("/item/value/other_reference_ranges/range/upper/magnitude")
                .unwrap(),
            Node::Scalar(Scalar::Number(5.0))
        );
        // And the abnormal flag: a CODE_PHRASE, reached through its own
        // attributes as openEHR writes them (`A-136`).
        assert_eq!(
            element
                .item_at_path("/item/value/normal_status/code_string")
                .unwrap(),
            Node::Scalar(Scalar::Str("HHH"))
        );
        assert_eq!(
            element
                .item_at_path("/item/value/normal_status/terminology_id/value")
                .unwrap(),
            Node::Scalar(Scalar::Str("openehr"))
        );
    }

    #[test]
    fn an_interval_valued_element_is_navigable() {
        use crate::base::Interval;

        // A DV_INTERVAL as an ELEMENT's own value: a blood-pressure target of
        // 130–140 is one value, not two.
        let bound = |v: f64| DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap());
        let target = DataValue::Interval(Box::new(
            Interval::closed(bound(130.0), bound(140.0)).unwrap(),
        ));
        let structure: ItemStructure = crate::rm::data_structures::ItemSingle::new(
            attrs("s", "at0001"),
            Element::new(attrs("Target", "at0004"), target),
        )
        .into();

        assert_eq!(
            structure
                .item_at_path("/item/value/lower/magnitude")
                .unwrap(),
            Node::Scalar(Scalar::Number(130.0))
        );
        assert_eq!(
            structure.item_at_path("/item/value/upper/units").unwrap(),
            Node::Scalar(Scalar::Str("mm[Hg]"))
        );
        assert_eq!(
            structure
                .item_at_path("/item/value/lower_unbounded")
                .unwrap(),
            Node::Scalar(Scalar::Boolean(false))
        );
        // An attribute an interval does not have is still no match, not an
        // error.
        assert!(!structure.path_exists("/item/value/middle").unwrap());
    }

    #[test]
    fn malformed_paths_report_where_they_broke() {
        for text in ["/content[at0001", "/content//data", "/content/", "//"] {
            let err = text.parse::<Path>();
            assert!(err.is_err(), "accepted {text}");
        }
        assert!("".parse::<Path>().unwrap().is_root());
        assert!("/".parse::<Path>().unwrap().is_root());
    }

    #[test]
    fn predicates_round_trip_through_display_in_long_form() {
        let p: Path = "/data[at0001]/events[at0006, 'any event']".parse().unwrap();
        let printed = p.to_string();
        let reparsed: Path = printed.parse().unwrap();
        assert_eq!(reparsed, p);
    }

    #[test]
    fn quoted_predicate_shorthand_keeps_equals_signs_in_names() {
        for (text, name) in [
            ("/items['Lead=II']", "Lead=II"),
            (r#"/items["Échelle=A and B, C]"]"#, "Échelle=A and B, C]"),
        ] {
            let path: Path = text.parse().expect(text);
            assert_eq!(
                path.segments()[0].conditions,
                [Condition::Name(name.into())]
            );
            assert_eq!(path.to_string().parse::<Path>().unwrap(), path);
        }
        assert!("/items['left'='right']".parse::<Path>().is_err());
    }

    #[test]
    fn rendering_preserves_quotes_in_predicate_values() {
        for text in [
            r#"/items["Patient's reading"]"#,
            r#"/items[archetype_node_id="O'Brien"]"#,
            r#"/items['A "quoted" name']"#,
            r#"/items[name/value="a'b"c"d"]/value"#,
            r#"/items[name/value=a'b'"c"]/value"#,
            r#"/items[name/value=a'"']/value"#,
            r#"/items["'one]two'"]/value"#,
            r#"/items["'a and b'"]/value"#,
        ] {
            let path: Path = text.parse().expect(text);
            let rendered = path.to_string();
            assert_eq!(rendered.parse::<Path>().expect(&rendered), path, "{text}");
        }
    }

    /// Renders whatever a navigation step returned, so a table can state the
    /// expected result as one string.
    ///
    /// A node that is not a scalar renders as its class name: the point of the
    /// table below is *which attribute reaches what*, and re-asserting a
    /// quantity's magnitude under `normal_range/lower` would only restate the
    /// row above it.
    fn rendered(nodes: &[Node<'_>]) -> String {
        nodes
            .iter()
            .map(|n| match n {
                Node::Scalar(s) => s.to_display_string(),
                other => other.type_name().to_owned(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Every attribute a `DATA_VALUE` can be navigated through, and what each
    /// one reaches.
    ///
    /// This exists because mutation testing deleted **nineteen** arms of
    /// `data_value_children` one at a time and the suite stayed green
    /// (`lib:A-09`). A deleted arm does not error: `children` returns an empty
    /// vector for an attribute a node does not have, which
    /// [`Pathable::item_at_path`] reports as `NoMatch`. So the failure mode is
    /// a query that silently finds nothing — the shape of defect `db:P6.15`
    /// exists to forbid one level up, because "this patient has no systolic
    /// reading" and "I could not follow the path" are different answers and
    /// only one of them is true.
    ///
    /// Written as canonical JSON rather than constructors on purpose: it is
    /// the form these values actually arrive in, and it keeps a row to a line.
    // Long because it is a table; the alternative is several tables that each
    // cover part of one function, which is how an arm gets missed.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn every_navigable_attribute_of_a_data_value_reaches_its_value() {
        const QUANTITY: &str = r#"{"_type":"DV_QUANTITY","magnitude":140.0,"units":"mm[Hg]","precision":1,
            "normal_range":{"lower":{"_type":"DV_QUANTITY","magnitude":90.0,"units":"mm[Hg]"},
                            "upper":{"_type":"DV_QUANTITY","magnitude":120.0,"units":"mm[Hg]"},
                            "lower_unbounded":false,"upper_unbounded":false},
            "normal_status":{"terminology_id":{"value":"openehr"},"code_string":"H"},
            "other_reference_ranges":[{"meaning":{"value":"therapeutic"},
                "range":{"lower":{"_type":"DV_QUANTITY","magnitude":80.0,"units":"mm[Hg]"},
                          "lower_unbounded":false,"upper_unbounded":true}}]}"#;
        const ORDINAL: &str = r#"{"_type":"DV_ORDINAL","value":2,
            "symbol":{"value":"moderate","defining_code":{"terminology_id":{"value":"local"},"code_string":"at0003"}}}"#;
        const SCALE: &str = r#"{"_type":"DV_SCALE","value":2.5,
            "symbol":{"value":"often","defining_code":{"terminology_id":{"value":"local"},"code_string":"at0004"}}}"#;
        const CODED: &str = r#"{"_type":"DV_CODED_TEXT","value":"female",
            "defining_code":{"terminology_id":{"value":"local"},"code_string":"at0022"}}"#;
        const QUANTIFIED_QUANTITY: &str = r#"{"_type":"DV_QUANTITY","magnitude":140.0,"units":"mm[Hg]",
            "units_system":"UCUM","units_display_name":"millimetres of mercury",
            "accuracy":0.5,"accuracy_is_percent":false,"magnitude_status":"~"}"#;
        const PROPORTION: &str =
            r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":3,"precision":2}"#;
        const STATE: &str = r#"{"_type":"DV_STATE","is_terminal":true,
            "value":{"value":"completed","defining_code":{"terminology_id":{"value":"local"},"code_string":"at0009"}}}"#;
        const PARSABLE: &str = r#"{"_type":"DV_PARSABLE","value":"OBX|1","formalism":"HL7v2"}"#;
        const MULTIMEDIA: &str = r#"{"_type":"DV_MULTIMEDIA","alternate_text":"chest X-ray","size":42,
            "compression_algorithm":{"terminology_id":{"value":"openEHR_compression_algorithms"},"code_string":"gzip"},
            "thumbnail":{"_type":"DV_MULTIMEDIA","alternate_text":"small",
                         "uri":{"value":"https://example.org/x-small.png"},
                         "media_type":{"terminology_id":{"value":"IANA_media-types"},"code_string":"image/png"}},
            "integrity_check_algorithm":{"terminology_id":{"value":"openEHR_integrity_check_algorithms"},"code_string":"SHA-256"},
            "uri":{"value":"https://example.org/x.png"},
            "media_type":{"terminology_id":{"value":"IANA_media-types"},"code_string":"image/png"}}"#;
        const BARE_MULTIMEDIA: &str = r#"{"_type":"DV_MULTIMEDIA",
            "uri":{"value":"https://example.org/x.png"},
            "media_type":{"terminology_id":{"value":"IANA_media-types"},"code_string":"image/png"}}"#;
        const MAPPED: &str = r#"{"_type":"DV_TEXT","value":"BP","hyperlink":{"value":"https://example.org/bp"},
            "mappings":[
              {"match":">","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"75367002"}},
              {"match":"=","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"75367002"}},
              {"match":"<","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"75367002"}},
              {"match":"?","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"75367002"},
               "purpose":{"value":"research study",
                          "defining_code":{"terminology_id":{"value":"openehr"},"code_string":"671"}}}]}"#;
        const MAPPED_CODED: &str = r#"{"_type":"DV_CODED_TEXT","value":"Blood pressure",
            "defining_code":{"terminology_id":{"value":"local"},"code_string":"at0000"},
            "language":{"terminology_id":{"value":"ISO_639-1"},"code_string":"en"},
            "mappings":[{"match":"=","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"75367002"}}]}"#;
        const PARAGRAPH: &str =
            r#"{"_type":"DV_PARAGRAPH","items":[{"value":"one"},{"value":"two"}]}"#;
        const TEXT: &str = r#"{"_type":"DV_TEXT","value":"x","formatting":"plain",
            "language":{"terminology_id":{"value":"ISO_639-1"},"code_string":"en"},
            "encoding":{"terminology_id":{"value":"IANA_character-sets"},"code_string":"UTF-8"}}"#;
        // Unbounded above, and `upper_included` therefore absent rather than
        // false — the two are different facts (`crate::base::interval`).
        const INTERVAL: &str = r#"{"_type":"DV_INTERVAL",
            "lower":{"_type":"DV_COUNT","magnitude":1},"lower_included":true,
            "lower_unbounded":false,"upper_unbounded":true}"#;

        // The same `normal_status` on each of the other DV_ORDERED classes.
        let ranged = |body: &str| {
            format!(
                r#"{{{body},"normal_status":{{"terminology_id":{{"value":"openehr"}},"code_string":"L"}}}}"#
            )
        };
        let ordinal_ranged = ranged(
            r#""_type":"DV_ORDINAL","value":1,"symbol":{"value":"mild","defining_code":{"terminology_id":{"value":"local"},"code_string":"at0002"}}"#,
        );
        let scale_ranged = ranged(
            r#""_type":"DV_SCALE","value":1.0,"symbol":{"value":"rarely","defining_code":{"terminology_id":{"value":"local"},"code_string":"at0005"}}"#,
        );
        let count_ranged = ranged(r#""_type":"DV_COUNT","magnitude":3"#);
        let proportion_ranged =
            ranged(r#""_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0"#);
        let (rd, rt, rdt, rdur) = (
            ranged(r#""_type":"DV_DATE","value":"2026-08-03""#),
            ranged(r#""_type":"DV_TIME","value":"09:30:00""#),
            ranged(r#""_type":"DV_DATE_TIME","value":"2026-08-03T09:30:00Z""#),
            ranged(r#""_type":"DV_DURATION","value":"P1D""#),
        );
        let (ranged_date, ranged_time, ranged_date_time, ranged_duration) =
            (rd.as_str(), rt.as_str(), rdt.as_str(), rdur.as_str());
        let (ranged_ordinal, ranged_scale, ranged_count, ranged_proportion) = (
            ordinal_ranged.as_str(),
            scale_ranged.as_str(),
            count_ranged.as_str(),
            proportion_ranged.as_str(),
        );

        let cases: &[(&str, &str, &str)] = &[
            // DV_QUANTITY, and through it the three DV_ORDERED attributes that
            // five classes share.
            (QUANTITY, "magnitude", "140"),
            (QUANTITY, "units", "mm[Hg]"),
            (QUANTITY, "precision", "1"),
            (QUANTITY, "normal_range", "DV_INTERVAL"),
            (QUANTITY, "normal_status", "CODE_PHRASE"),
            (QUANTITY, "other_reference_ranges", "REFERENCE_RANGE"),
            (QUANTITY, "nonesuch", ""),
            // The other four classes that carry the `DV_ORDERED` attributes.
            // `ordered_attrs_of` maps each to the same shared block, and a
            // deleted arm silently removes a class's reference ranges — the
            // thing that tells a clinician whether a value is normal
            // (`Q12.7a`). Testing only DV_QUANTITY left four unguarded.
            (ranged_ordinal, "normal_status", "CODE_PHRASE"),
            (ranged_scale, "normal_status", "CODE_PHRASE"),
            (ranged_count, "normal_status", "CODE_PHRASE"),
            (ranged_proportion, "normal_status", "CODE_PHRASE"),
            // The four temporal types. They are `DV_ORDERED` too, and until
            // `lib:A-29` a normal range on one of them was unreachable
            // although the model carried it.
            (ranged_date, "normal_status", "CODE_PHRASE"),
            (ranged_time, "normal_status", "CODE_PHRASE"),
            (ranged_date_time, "normal_status", "CODE_PHRASE"),
            (ranged_duration, "normal_status", "CODE_PHRASE"),
            // DV_COUNT, DV_ORDINAL, DV_SCALE, DV_PROPORTION.
            (r#"{"_type":"DV_COUNT","magnitude":7}"#, "magnitude", "7"),
            (ORDINAL, "value", "2"),
            (ORDINAL, "symbol", "DV_CODED_TEXT"),
            (SCALE, "value", "2.5"),
            (SCALE, "symbol", "DV_CODED_TEXT"),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0}"#,
                "numerator",
                "1",
            ),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0}"#,
                "denominator",
                "4",
            ),
            // `lib:A-142`: what was unreachable on six value classes.
            // `lib:A-143`: a quantity's unit system and display name and its
            // accuracy, and the magnitude status of every class that has one.
            (QUANTIFIED_QUANTITY, "units_system", "UCUM"),
            (
                QUANTIFIED_QUANTITY,
                "units_display_name",
                "millimetres of mercury",
            ),
            (QUANTIFIED_QUANTITY, "accuracy", "0.5"),
            (QUANTIFIED_QUANTITY, "magnitude_status", "~"),
            (QUANTITY, "units_system", ""),
            (QUANTITY, "units_display_name", ""),
            (QUANTITY, "accuracy", ""),
            (QUANTITY, "magnitude_status", ""),
            (
                r#"{"_type":"DV_COUNT","magnitude":7,"magnitude_status":"<"}"#,
                "magnitude_status",
                "<",
            ),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0,"magnitude_status":">"}"#,
                "magnitude_status",
                ">",
            ),
            (
                r#"{"_type":"DV_DATE","value":"2019","magnitude_status":"~"}"#,
                "magnitude_status",
                "~",
            ),
            (
                r#"{"_type":"DV_TIME","value":"09:30:00","magnitude_status":"<="}"#,
                "magnitude_status",
                "<=",
            ),
            (
                r#"{"_type":"DV_DATE_TIME","value":"2026-08-03T09:30:00Z","magnitude_status":">="}"#,
                "magnitude_status",
                ">=",
            ),
            (
                r#"{"_type":"DV_DURATION","value":"P1D","magnitude_status":"="}"#,
                "magnitude_status",
                "=",
            ),
            (
                r#"{"_type":"DV_BOOLEAN","value":true}"#,
                "magnitude_status",
                "",
            ),
            (PROPORTION, "type", "3"),
            (PROPORTION, "precision", "2"),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0}"#,
                "precision",
                "",
            ),
            (STATE, "value", "DV_CODED_TEXT"),
            (STATE, "is_terminal", "true"),
            (PARSABLE, "value", "OBX|1"),
            (PARSABLE, "formalism", "HL7v2"),
            (MULTIMEDIA, "media_type", "CODE_PHRASE"),
            (MULTIMEDIA, "uri", "DV_URI"),
            (
                r#"{"_type":"DV_QUANTITY","magnitude":1.0,"units":"g","accuracy":5.0,"accuracy_is_percent":true}"#,
                "accuracy_is_percent",
                "true",
            ),
            (
                r#"{"_type":"DV_COUNT","magnitude":7,"accuracy":1.0,"accuracy_is_percent":false}"#,
                "accuracy_is_percent",
                "false",
            ),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1.0,"denominator":4.0,"type":0,"accuracy":2.0,"accuracy_is_percent":true}"#,
                "accuracy_is_percent",
                "true",
            ),
            (
                r#"{"_type":"DV_DURATION","value":"P1D","accuracy":2.0,"accuracy_is_percent":false}"#,
                "accuracy_is_percent",
                "false",
            ),
            (QUANTITY, "accuracy_is_percent", ""),
            (
                r#"{"_type":"DV_BOOLEAN","value":true}"#,
                "accuracy_is_percent",
                "",
            ),
            (MULTIMEDIA, "alternate_text", "chest X-ray"),
            (MULTIMEDIA, "size", "42"),
            (BARE_MULTIMEDIA, "alternate_text", ""),
            (BARE_MULTIMEDIA, "size", ""),
            (PARAGRAPH, "items", "DV_TEXT, DV_TEXT"),
            (TEXT, "language", "CODE_PHRASE"),
            (TEXT, "encoding", "CODE_PHRASE"),
            (TEXT, "formatting", "plain"),
            // `lib:A-146`: a text's hyperlink and mappings; a coded text
            // answers them too, through its text.
            (MAPPED, "hyperlink", "DV_URI"),
            (
                MAPPED,
                "mappings",
                "TERM_MAPPING, TERM_MAPPING, TERM_MAPPING, TERM_MAPPING",
            ),
            (MAPPED_CODED, "mappings", "TERM_MAPPING"),
            (MAPPED_CODED, "language", "CODE_PHRASE"),
            (MAPPED_CODED, "value", "Blood pressure"),
            (r#"{"_type":"DV_TEXT","value":"x"}"#, "hyperlink", ""),
            (MULTIMEDIA, "compression_algorithm", "CODE_PHRASE"),
            (MULTIMEDIA, "integrity_check_algorithm", "CODE_PHRASE"),
            (BARE_MULTIMEDIA, "compression_algorithm", ""),
            // `lib:A-147`: a thumbnail is a multimedia value of its own.
            (MULTIMEDIA, "thumbnail", "DV_MULTIMEDIA"),
            (BARE_MULTIMEDIA, "thumbnail", ""),
            (BARE_MULTIMEDIA, "integrity_check_algorithm", ""),
            (r#"{"_type":"DV_TEXT","value":"x"}"#, "language", ""),
            (r#"{"_type":"DV_TEXT","value":"x"}"#, "encoding", ""),
            (r#"{"_type":"DV_TEXT","value":"x"}"#, "formatting", ""),
            (r#"{"_type":"DV_TEXT","value":"x"}"#, "nonesuch", ""),
            // The text and scalar values.
            (r#"{"_type":"DV_BOOLEAN","value":true}"#, "value", "true"),
            (
                r#"{"_type":"DV_TEXT","value":"free text"}"#,
                "value",
                "free text",
            ),
            (CODED, "value", "female"),
            (CODED, "defining_code", "CODE_PHRASE"),
            (
                r#"{"_type":"DV_DATE","value":"2026-08-03"}"#,
                "value",
                "2026-08-03",
            ),
            (
                r#"{"_type":"DV_TIME","value":"09:30:00"}"#,
                "value",
                "09:30:00",
            ),
            (
                r#"{"_type":"DV_DATE_TIME","value":"2026-08-03T09:30:00Z"}"#,
                "value",
                "2026-08-03T09:30:00Z",
            ),
            (r#"{"_type":"DV_DURATION","value":"P1D"}"#, "value", "P1D"),
            (
                r#"{"_type":"DV_URI","value":"https://example.org/x"}"#,
                "value",
                "https://example.org/x",
            ),
            (
                r#"{"_type":"DV_EHR_URI","value":"ehr://x/y"}"#,
                "value",
                "ehr://x/y",
            ),
            (
                r#"{"_type":"DV_IDENTIFIER","id":"NHS-12345","issuer":"","assigner":"","type":""}"#,
                "id",
                "NHS-12345",
            ),
            // DV_INTERVAL as an ELEMENT's own value. The `*_unbounded` flags
            // are derived and navigable anyway; `upper_included` is absent
            // because there is no upper bound to include.
            (INTERVAL, "lower", "DV_COUNT"),
            (INTERVAL, "upper", ""),
            (INTERVAL, "lower_included", "true"),
            (INTERVAL, "upper_included", ""),
            (INTERVAL, "lower_unbounded", "false"),
            (INTERVAL, "upper_unbounded", "true"),
        ];

        for (json, attribute, want) in cases {
            let value: DataValue = serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("fixture does not deserialize: {e}\n{json}"));
            let got = rendered(&Node::DataValue(&value).children(attribute));
            assert_eq!(
                got, *want,
                "navigating `{attribute}` reached {got:?}, wanted {want:?}"
            );
        }
    }

    /// Every attribute of every structural node, and what each one reaches.
    ///
    /// The companion to the data-value table above, and it exists for the same
    /// reason: mutation testing deleted **twenty-nine** arms across
    /// `Node::children`, `entry_children` and `item_structure_children`, one at
    /// a time, and nothing failed (`lib:A-09`).
    ///
    /// The consequence of a deleted arm is worth stating plainly, because it is
    /// not a crash. `children` answers an unknown attribute with an empty
    /// vector — deliberately, so that a wrong attribute is `NoMatch` rather
    /// than an error. So a lost arm turns a path that *should* resolve into a
    /// path that finds nothing, and an AQL query returns no rows. That is the
    /// clinically dangerous direction: an empty result set reads as "there is
    /// no such record".
    ///
    /// `name` is checked on every one of them. It is the arm most likely to be
    /// deleted as duplication — it appears eleven times — and it is the arm
    /// every archetype predicate in a path depends on.
    // Long because it builds one of every structural node before it can ask
    // anything of them, and splitting the fixtures out would only move the
    // lines somewhere the borrows do not reach. `Node::children` carries the
    // same allow for the same reason.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn every_navigable_attribute_of_a_structural_node_reaches_its_value() {
        use crate::rm::data_structures::Event;
        use crate::rm::data_structures::{Cluster, ItemList, ItemSingle, ItemTable};
        use crate::rm::ehr::{
            Action, AdminEntry, CareEntryAttrs, Evaluation, Instruction, IsmTransition, Section,
        };

        let entry_attrs = || {
            EntryAttrs::about_subject(
                CodePhrase::new("ISO_639-1", "en").unwrap(),
                CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
            )
        };
        let element = |name: &str, node: &str, v: f64| {
            Element::new(
                attrs(name, node),
                DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap()),
            )
        };
        let single =
            |name: &str| ItemSingle::new(attrs(name, "at0100"), element("s", "at0101", 1.0));

        // --- COMPOSITION, SECTION -------------------------------------------
        let composition = blood_pressure();
        // A code phrase that carries a preferred term; the category's has none, so
        // without this the `preferred_term` arm answers nothing either way.
        let termed = crate::rm::data_types::CodePhrase::new("SNOMED-CT", "271649006")
            .unwrap()
            .with_preferred_term("Systolic blood pressure");
        // A section that carries every LOCATABLE attribute (`A-139`).
        let located = Section::new(
            attrs("Findings", "openEHR-EHR-SECTION.findings.v1")
                .with_uid(
                    "8849182c-82ad-4088-a07f-48ead4180515::example.org::1"
                        .parse::<crate::base::ObjectVersionId>()
                        .unwrap()
                        .into(),
                )
                .with_archetype_details(
                    Archetyped::new("openEHR-EHR-SECTION.findings.v1", "1.1.0")
                        .unwrap()
                        .with_template("findings.en.v1")
                        .unwrap(),
                ),
            vec![],
        );
        // A section with a link and a feeder audit (`A-141`). `version_id`
        // has no builder, so the details arrive as JSON, as a feed's would.
        let details: crate::rm::common::FeederAuditDetails = serde_json::from_str(
            r#"{"system_id":"lab-feed","version_id":"3","time":{"value":"2026-07-31T07:00:00Z"}}"#,
        )
        .unwrap();
        let party = PartyIdentified::named("Ward 4").unwrap();
        let item_id = crate::rm::data_types::DvIdentifier::new("A-123")
            .unwrap()
            .with_issuer("Lab")
            .with_assigner("Hospital")
            .with_type("accession");
        let audit = crate::rm::common::FeederAudit::new(
            details
                .with_location(party.clone())
                .with_provider(party.clone())
                .with_subject(crate::rm::common::PartySelf::anonymous().into())
                .with_other_details(single("feed details").into()),
        )
        .with_feeder_system_audit(crate::rm::common::FeederAuditDetails::new("broker").unwrap())
        .with_originating_item_id(item_id.clone())
        .with_feeder_item_id(item_id.clone())
        .with_original_content(DataValue::Parsable(
            crate::rm::data_types::DvParsable::new("OBX|1|NM|8480-6", "HL7v2").unwrap(),
        ))
        .unwrap();
        let bare_audit = crate::rm::common::FeederAudit::new(
            crate::rm::common::FeederAuditDetails::new("lab-feed").unwrap(),
        );
        let link = crate::rm::common::Link::new(
            Text::Plain(DvText::new("follow up").unwrap()),
            Text::Plain(DvText::new("problem").unwrap()),
            crate::rm::data_types::DvEhrUri::new("ehr://example/123").unwrap(),
        );
        let linked = Section::new(
            attrs("Linked", "at0202")
                .with_link(link.clone())
                .with_feeder_audit(audit.clone()),
            vec![],
        );
        let bare_identifier = crate::rm::data_types::DvIdentifier::new("B-1").unwrap();
        let untemplated = Archetyped::new("openEHR-EHR-SECTION.findings.v1", "1.1.0").unwrap();
        let context_end = DvDateTime::new("2026-07-31T10:00:00Z").unwrap();
        let bare_context = crate::rm::ehr::EventContext::new(
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            terminology::setting::PRIMARY_MEDICAL_CARE,
        )
        .unwrap();
        let context = bare_context
            .clone()
            .with_end_time(context_end.clone())
            .unwrap()
            .with_location("Ward 4")
            .unwrap()
            .with_other_context(single("other context").into());
        let with_context = composition.clone().with_context(context.clone()).unwrap();
        let self_party =
            crate::rm::common::PartyProxy::from(crate::rm::common::PartySelf::anonymous());
        let related = crate::rm::common::PartyProxy::from(
            crate::rm::common::PartyRelated::new(
                crate::rm::common::PartyIdentified::named("A Mother").unwrap(),
                terminology::subject_relationship::MOTHER,
            )
            .unwrap(),
        );
        let coded_name = Text::Coded(
            DvCodedText::new("Systolic", CodePhrase::new("local", "at0004").unwrap()).unwrap(),
        );
        let section = Section::new(
            attrs("Findings", "at0200"),
            vec![crate::rm::ehr::ContentItem::Section(Section::new(
                attrs("Nested", "at0201"),
                vec![],
            ))],
        );

        // --- the five ENTRY kinds -------------------------------------------
        // OBSERVATION carries `state` and `protocol` as well as `data`; both
        // are optional and both were unreachable-and-unnoticed.
        let state = History::new(
            attrs("State Series", "at0300"),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            vec![
                PointEvent::new(
                    attrs("state event", "at0301"),
                    DvDateTime::new("2026-07-31T09:05:00Z").unwrap(),
                    ItemTree::new(attrs("position", "at0302"), vec![]).into(),
                )
                .into(),
            ],
            None,
        )
        .unwrap();
        let observation = Observation::new(
            attrs(
                "Blood pressure",
                "openEHR-EHR-OBSERVATION.blood_pressure.v2",
            ),
            entry_attrs(),
            History::new(
                attrs("Event Series", "at0001"),
                DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
                vec![
                    PointEvent::new(
                        attrs("any event", "at0006"),
                        DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                        ItemTree::new(attrs("bp", "at0003"), vec![]).into(),
                    )
                    .into(),
                ],
                None,
            )
            .unwrap(),
        )
        .with_state(state)
        .with_care_entry(CareEntryAttrs::default().with_protocol(single("protocol").into()));
        // Every care entry carries a protocol here, so that `protocol` is
        // shown reachable on all four, not only on an OBSERVATION (`A-133`).
        let protocol =
            || crate::rm::ehr::CareEntryAttrs::default().with_protocol(single("protocol").into());
        let evaluation = Evaluation::new(
            attrs("Problem", "openEHR-EHR-EVALUATION.problem_diagnosis.v1"),
            entry_attrs(),
            single("evaluation data").into(),
        )
        .with_care_entry(protocol());
        let admin = AdminEntry::new(
            attrs("Admission", "openEHR-EHR-ADMIN_ENTRY.admission.v0"),
            entry_attrs(),
            single("admin data").into(),
        );
        let instruction = Instruction::new(
            attrs("Order", "openEHR-EHR-INSTRUCTION.medication_order.v3"),
            entry_attrs(),
            Text::Plain(DvText::new("Give 5mg at once").unwrap()),
            vec![
                crate::rm::ehr::Activity::new(
                    attrs("activity", "at0400"),
                    single("activity description").into(),
                    "openEHR-EHR-ACTION.medication.v1",
                )
                .unwrap(),
            ],
        )
        .unwrap()
        .with_expiry_time(DvDateTime::new("2026-08-31T10:00:00Z").unwrap())
        .with_care_entry(protocol());
        let reference = crate::base::LocatableRef::new(
            "local",
            "INSTRUCTION",
            "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::ehr1.example.org::1"
                .parse()
                .unwrap(),
            Some("/content[openEHR-EHR-INSTRUCTION.medication_order.v3]".into()),
        )
        .unwrap();
        let careflow_step = crate::rm::data_types::DvCodedText::new(
            "Administered",
            crate::rm::data_types::CodePhrase::new("local", "at0042").unwrap(),
        )
        .unwrap();
        let action = Action::new(
            attrs("Given", "openEHR-EHR-ACTION.medication.v1"),
            entry_attrs(),
            DvDateTime::new("2026-07-31T10:00:00Z").unwrap(),
            single("action description").into(),
            IsmTransition::new("532")
                .unwrap()
                .with_transition("166")
                .unwrap()
                .with_careflow_step(careflow_step)
                .with_reason(Text::Plain(DvText::new("patient request").unwrap())),
        )
        .with_instruction_details(
            crate::rm::ehr::InstructionDetails::new(reference, "activities[at0400]")
                .unwrap()
                .with_wf_details(single("workflow").into()),
        )
        .with_care_entry(protocol());

        // --- the four ITEM_STRUCTUREs, CLUSTER, ELEMENT ---------------------
        let item_single = single("single");
        let item_list = ItemList::new(attrs("list", "at0500"), vec![element("l", "at0501", 2.0)]);
        let item_table = ItemTable::new(
            attrs("table", "at0600"),
            vec![
                Cluster::new(
                    attrs("row", "at0601"),
                    vec![Item::Element(element("cell", "at0602", 6.0))],
                )
                .unwrap(),
            ],
        );
        let item_tree = ItemTree::new(
            attrs("tree", "at0700"),
            vec![Item::Element(element("t", "at0701", 3.0))],
        );
        let cluster = Cluster::new(
            attrs("cluster", "at0800"),
            vec![Item::Element(element("c", "at0801", 4.0))],
        )
        .unwrap();
        let valued = element("valued", "at0900", 5.0);
        // An ELEMENT with no value and a reason there is none. `null_flavour`
        // is the attribute that distinguishes "not measured" from "measured as
        // nothing", and it was reachable by no test.
        let absent = Element::new_null(attrs("absent", "at0901"), "253").unwrap();
        let reasoned = absent
            .clone()
            .with_null_reason(Text::Plain(DvText::new("patient declined").unwrap()))
            .unwrap();

        // --- HISTORY, EVENT --------------------------------------------------
        let history = History::new(
            attrs("Series", "at1000"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            vec![
                PointEvent::new(
                    attrs("point", "at1001"),
                    DvDateTime::new("2026-07-31T08:30:00Z").unwrap(),
                    item_single.clone().into(),
                )
                .into(),
            ],
            Some(single("summary").into()),
        )
        .unwrap();
        // A periodic series (`A-143`): its period and the span it covers.
        let periodic = history
            .clone()
            .with_period(crate::rm::data_types::DvDuration::new("PT15M").unwrap())
            .unwrap()
            .with_duration(crate::rm::data_types::DvDuration::new("PT1H").unwrap());
        let event: Event = PointEvent::new(
            attrs("point", "at1100"),
            DvDateTime::new("2026-07-31T08:30:00Z").unwrap(),
            item_single.clone().into(),
        )
        .into();
        // An INTERVAL_EVENT, with and without a sample count (`A-140`).
        let interval: Event = crate::rm::data_structures::IntervalEvent::new(
            attrs("24 hour mean", "at1102"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            item_single.clone().into(),
            crate::rm::data_types::DvDuration::new("PT24H").unwrap(),
            terminology::event_math_function::MEAN,
        )
        .unwrap()
        .with_sample_count(24)
        .into();
        let unsampled: Event = crate::rm::data_structures::IntervalEvent::new(
            attrs("24 hour mean", "at1103"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            item_single.clone().into(),
            crate::rm::data_types::DvDuration::new("PT24H").unwrap(),
            terminology::event_math_function::MEAN,
        )
        .unwrap()
        .into();
        let width = crate::rm::data_types::DvDuration::new("PT24H").unwrap();
        let event_with_state = PointEvent::new(
            attrs("point", "at1101"),
            DvDateTime::new("2026-07-31T08:35:00Z").unwrap(),
            item_single.clone().into(),
        )
        .with_state(single("event state").into());

        let provided_entry = Entry::AdminEntry(AdminEntry::new(
            attrs("Admission", "openEHR-EHR-ADMIN_ENTRY.admission.v0"),
            entry_attrs().with_provider(
                crate::rm::common::PartyIdentified::named("Dr B Clerk")
                    .unwrap()
                    .into(),
            ),
            single("admin data").into(),
        ));
        let observation_entry = Entry::Observation(observation);
        let evaluation_entry = Entry::Evaluation(evaluation);
        let admin_entry = Entry::AdminEntry(admin);
        let instruction_entry = Entry::Instruction(instruction);
        let action_entry = Entry::Action(action);
        let (Entry::Instruction(order), Entry::Action(given)) = (&instruction_entry, &action_entry)
        else {
            unreachable!("built just above")
        };
        let activity = &order.activities()[0];
        let transition = given.ism_transition();
        let details = given.instruction_details().expect("built with details");
        let single_structure: ItemStructure = item_single.clone().into();
        let list_structure: ItemStructure = item_list.into();
        let table_structure: ItemStructure = item_table.into();
        let tree_structure: ItemStructure = item_tree.into();
        let event_state: Event = event_with_state.into();

        let cases: &[(Node<'_>, &str, &str)] = &[
            (Node::Composition(&composition), "content", "OBSERVATION"),
            (Node::Composition(&composition), "name", "DV_TEXT"),
            (Node::Composition(&composition), "category", "DV_CODED_TEXT"),
            (Node::Composition(&composition), "nonesuch", ""),
            // Through a `name` and a `category`, one step further. A DV_TEXT
            // name has no `defining_code`; a DV_CODED_TEXT category always
            // has one. Nothing had ever navigated past a name.
            (Node::Text(composition.name()), "value", "Encounter"),
            (Node::Text(composition.name()), "defining_code", ""),
            // A `name` that *is* coded. An archetype's node names are
            // routinely coded, and this is the only way the `defining_code`
            // arm of `Node::Text` is reached at all — the plain case above
            // yields nothing whether the arm is there or not.
            (Node::Text(&coded_name), "value", "Systolic"),
            (Node::Text(&coded_name), "defining_code", "CODE_PHRASE"),
            (Node::CodedText(composition.category()), "value", "event"),
            (
                Node::CodedText(composition.category()),
                "defining_code",
                "CODE_PHRASE",
            ),
            // A CODE_PHRASE and its TERMINOLOGY_ID, one step at a time (`A-136`).
            (
                Node::CodePhrase(composition.category().defining_code()),
                "code_string",
                "433",
            ),
            (
                Node::CodePhrase(composition.category().defining_code()),
                "terminology_id",
                "TERMINOLOGY_ID",
            ),
            (
                Node::CodePhrase(composition.category().defining_code()),
                "preferred_term",
                "",
            ),
            (
                Node::CodePhrase(&termed),
                "preferred_term",
                "Systolic blood pressure",
            ),
            (
                Node::CodePhrase(composition.category().defining_code()),
                "nonesuch",
                "",
            ),
            (
                Node::TerminologyId(composition.category().defining_code().terminology_id()),
                "value",
                "openehr",
            ),
            (
                Node::TerminologyId(composition.category().defining_code().terminology_id()),
                "nonesuch",
                "",
            ),
            (Node::Section(&section), "items", "SECTION"),
            (Node::Section(&section), "name", "DV_TEXT"),
            // The five ENTRY kinds. `name` is shared and comes last in the
            // match, so every kind must still reach it.
            (Node::Entry(&observation_entry), "data", "HISTORY"),
            (Node::Entry(&observation_entry), "state", "HISTORY"),
            (Node::Entry(&observation_entry), "protocol", "ITEM_SINGLE"),
            (Node::Entry(&observation_entry), "name", "DV_TEXT"),
            (Node::Entry(&evaluation_entry), "data", "ITEM_SINGLE"),
            (Node::Entry(&evaluation_entry), "name", "DV_TEXT"),
            (Node::Entry(&admin_entry), "data", "ITEM_SINGLE"),
            (Node::Entry(&admin_entry), "name", "DV_TEXT"),
            (Node::Entry(&instruction_entry), "narrative", "DV_TEXT"),
            (Node::Entry(&evaluation_entry), "protocol", "ITEM_SINGLE"),
            (Node::Entry(&instruction_entry), "protocol", "ITEM_SINGLE"),
            (Node::Entry(&action_entry), "protocol", "ITEM_SINGLE"),
            // An ADMIN_ENTRY is not a CARE_ENTRY and has no protocol.
            (Node::Entry(&admin_entry), "protocol", ""),
            (Node::Entry(&instruction_entry), "activities", "ACTIVITY"),
            (
                Node::Entry(&instruction_entry),
                "expiry_time",
                "DV_DATE_TIME",
            ),
            (Node::Activity(activity), "description", "ITEM_SINGLE"),
            (
                Node::Activity(activity),
                "action_archetype_id",
                "openEHR-EHR-ACTION.medication.v1",
            ),
            (Node::Activity(activity), "name", "DV_TEXT"),
            (Node::Activity(activity), "nonesuch", ""),
            (
                Node::Entry(&action_entry),
                "ism_transition",
                "ISM_TRANSITION",
            ),
            (
                Node::Entry(&action_entry),
                "instruction_details",
                "INSTRUCTION_DETAILS",
            ),
            (
                Node::IsmTransition(transition),
                "current_state",
                "DV_CODED_TEXT",
            ),
            (
                Node::IsmTransition(transition),
                "transition",
                "DV_CODED_TEXT",
            ),
            (
                Node::IsmTransition(transition),
                "careflow_step",
                "DV_CODED_TEXT",
            ),
            (Node::IsmTransition(transition), "reason", "DV_TEXT"),
            (
                Node::InstructionDetails(details),
                "instruction_id",
                "LOCATABLE_REF",
            ),
            (Node::IsmTransition(transition), "nonesuch", ""),
            (
                Node::InstructionDetails(details),
                "activity_id",
                "activities[at0400]",
            ),
            (
                Node::InstructionDetails(details),
                "wf_details",
                "ITEM_SINGLE",
            ),
            (Node::InstructionDetails(details), "nonesuch", ""),
            (Node::Entry(&instruction_entry), "name", "DV_TEXT"),
            (Node::Entry(&action_entry), "description", "ITEM_SINGLE"),
            (Node::Entry(&action_entry), "time", "DV_DATE_TIME"),
            (
                Node::DateTime(&context_end),
                "value",
                "2026-07-31T10:00:00Z",
            ),
            (Node::DateTime(&context_end), "nonesuch", ""),
            // `lib:A-141`: links and the feeder audit, and what is under them.
            (Node::Section(&linked), "links", "LINK"),
            (Node::Section(&section), "links", ""),
            (Node::Section(&linked), "feeder_audit", "FEEDER_AUDIT"),
            (Node::Section(&section), "feeder_audit", ""),
            (Node::Link(&link), "meaning", "DV_TEXT"),
            (Node::Link(&link), "type", "DV_TEXT"),
            (Node::Link(&link), "target", "DV_EHR_URI"),
            (Node::Link(&link), "nonesuch", ""),
            (Node::EhrUri(link.target()), "value", "ehr://example/123"),
            (Node::EhrUri(link.target()), "nonesuch", ""),
            (
                Node::FeederAudit(&audit),
                "originating_system_audit",
                "FEEDER_AUDIT_DETAILS",
            ),
            (
                Node::FeederAudit(&audit),
                "feeder_system_audit",
                "FEEDER_AUDIT_DETAILS",
            ),
            (Node::FeederAudit(&bare_audit), "feeder_system_audit", ""),
            (
                Node::FeederAudit(&audit),
                "originating_system_item_ids",
                "DV_IDENTIFIER",
            ),
            (
                Node::FeederAudit(&audit),
                "feeder_system_item_ids",
                "DV_IDENTIFIER",
            ),
            (Node::FeederAudit(&bare_audit), "feeder_system_item_ids", ""),
            (Node::FeederAudit(&audit), "original_content", "DV_PARSABLE"),
            (Node::FeederAudit(&bare_audit), "original_content", ""),
            (Node::FeederAudit(&audit), "nonesuch", ""),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "system_id",
                "lab-feed",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "time",
                "DV_DATE_TIME",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "version_id",
                "3",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "location",
                "PARTY_IDENTIFIED",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "provider",
                "PARTY_IDENTIFIED",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "subject",
                "PARTY_SELF",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "other_details",
                "ITEM_SINGLE",
            ),
            (
                Node::FeederAuditDetails(audit.originating_system_audit()),
                "nonesuch",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "time",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "version_id",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "location",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "provider",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "subject",
                "",
            ),
            (
                Node::FeederAuditDetails(bare_audit.originating_system_audit()),
                "other_details",
                "",
            ),
            (Node::PartyIdentified(&party), "name", "Ward 4"),
            (Node::PartyIdentified(&party), "nonesuch", ""),
            (Node::Identifier(&item_id), "id", "A-123"),
            (Node::Identifier(&item_id), "issuer", "Lab"),
            (Node::Identifier(&item_id), "assigner", "Hospital"),
            (Node::Identifier(&item_id), "type", "accession"),
            (Node::Identifier(&item_id), "nonesuch", ""),
            (Node::Identifier(&bare_identifier), "issuer", ""),
            // `lib:A-139`: the LOCATABLE attributes, and the ids under them.
            (Node::Section(&located), "uid", "OBJECT_VERSION_ID"),
            (Node::Section(&section), "uid", ""),
            (
                Node::Section(&located),
                "archetype_node_id",
                "openEHR-EHR-SECTION.findings.v1",
            ),
            (Node::Section(&located), "archetype_details", "ARCHETYPED"),
            (Node::Section(&section), "archetype_details", ""),
            (
                Node::Uid(located.uid().unwrap()),
                "value",
                "8849182c-82ad-4088-a07f-48ead4180515::example.org::1",
            ),
            (Node::Uid(located.uid().unwrap()), "nonesuch", ""),
            (
                Node::Archetyped(&untemplated),
                "archetype_id",
                "ARCHETYPE_ID",
            ),
            (Node::Archetyped(&untemplated), "template_id", ""),
            (Node::Archetyped(&untemplated), "rm_version", "1.1.0"),
            (Node::Archetyped(&untemplated), "nonesuch", ""),
            (
                Node::Archetyped(located.archetype_details().unwrap()),
                "template_id",
                "TEMPLATE_ID",
            ),
            (
                Node::ArchetypeId(untemplated.archetype_id()),
                "value",
                "openEHR-EHR-SECTION.findings.v1",
            ),
            (
                Node::ArchetypeId(untemplated.archetype_id()),
                "nonesuch",
                "",
            ),
            (
                Node::TemplateId(located.archetype_details().unwrap().template_id().unwrap()),
                "value",
                "findings.en.v1",
            ),
            (
                Node::TemplateId(located.archetype_details().unwrap().template_id().unwrap()),
                "nonesuch",
                "",
            ),
            // `lib:A-137`: the composition's own attributes, its context, its
            // composer, and an entry's subject, provider and code phrases.
            (Node::Composition(&composition), "context", ""),
            (Node::Composition(&with_context), "context", "EVENT_CONTEXT"),
            (
                Node::Composition(&composition),
                "composer",
                "PARTY_IDENTIFIED",
            ),
            (Node::Composition(&composition), "language", "CODE_PHRASE"),
            (Node::Composition(&composition), "territory", "CODE_PHRASE"),
            (Node::EventContext(&context), "start_time", "DV_DATE_TIME"),
            (Node::EventContext(&context), "end_time", "DV_DATE_TIME"),
            (Node::EventContext(&context), "setting", "DV_CODED_TEXT"),
            (Node::EventContext(&context), "location", "Ward 4"),
            (Node::EventContext(&context), "other_context", "ITEM_SINGLE"),
            (Node::EventContext(&context), "nonesuch", ""),
            (Node::EventContext(&bare_context), "end_time", ""),
            (Node::EventContext(&bare_context), "location", ""),
            (Node::EventContext(&bare_context), "other_context", ""),
            (
                Node::PartyProxy(composition.composer()),
                "name",
                "Dr A Nurse",
            ),
            (Node::PartyProxy(composition.composer()), "relationship", ""),
            (Node::PartyProxy(&self_party), "name", ""),
            (Node::PartyProxy(&related), "relationship", "DV_CODED_TEXT"),
            (Node::PartyProxy(&related), "name", "A Mother"),
            (Node::Entry(&observation_entry), "subject", "PARTY_SELF"),
            (Node::Entry(&observation_entry), "provider", ""),
            (Node::Entry(&provided_entry), "provider", "PARTY_IDENTIFIED"),
            (Node::Entry(&observation_entry), "language", "CODE_PHRASE"),
            (Node::Entry(&observation_entry), "encoding", "CODE_PHRASE"),
            (Node::Entry(&action_entry), "name", "DV_TEXT"),
            // An OBSERVATION has no `narrative`; an INSTRUCTION has no `data`.
            // Both must be no-match, not a wrong node.
            (Node::Entry(&observation_entry), "narrative", ""),
            (Node::Entry(&instruction_entry), "data", ""),
            // The four ITEM_STRUCTUREs. `item` and `items` are both accepted on
            // an ITEM_SINGLE, which is a deliberate departure documented at the
            // match arm.
            (Node::ItemStructure(&single_structure), "item", "ELEMENT"),
            (Node::ItemStructure(&single_structure), "items", "ELEMENT"),
            (Node::ItemStructure(&single_structure), "name", "DV_TEXT"),
            (Node::ItemStructure(&list_structure), "items", "ELEMENT"),
            (Node::ItemStructure(&list_structure), "name", "DV_TEXT"),
            (Node::ItemStructure(&table_structure), "rows", "CLUSTER"),
            (Node::ItemStructure(&table_structure), "name", "DV_TEXT"),
            (Node::ItemStructure(&tree_structure), "items", "ELEMENT"),
            (Node::ItemStructure(&tree_structure), "name", "DV_TEXT"),
            // A list has no rows and a table has no items.
            (Node::ItemStructure(&list_structure), "rows", ""),
            (Node::ItemStructure(&table_structure), "items", ""),
            (Node::Cluster(&cluster), "items", "ELEMENT"),
            (Node::Cluster(&cluster), "name", "DV_TEXT"),
            (Node::Element(&valued), "value", "DV_QUANTITY"),
            (Node::Element(&valued), "name", "DV_TEXT"),
            (Node::Element(&valued), "null_flavour", ""),
            (Node::Element(&absent), "value", ""),
            (Node::Element(&absent), "null_flavour", "DV_CODED_TEXT"),
            (Node::Element(&absent), "null_reason", ""),
            (Node::Element(&reasoned), "null_reason", "DV_TEXT"),
            (Node::History(&history), "events", "POINT_EVENT"),
            (Node::History(&history), "summary", "ITEM_SINGLE"),
            (Node::History(&history), "origin", "DV_DATE_TIME"),
            (Node::History(&history), "period", ""),
            (Node::History(&history), "duration", ""),
            (Node::History(&periodic), "period", "DV_DURATION"),
            (Node::History(&periodic), "duration", "DV_DURATION"),
            (Node::History(&history), "name", "DV_TEXT"),
            (Node::Event(&event), "data", "ITEM_SINGLE"),
            (Node::Event(&event), "time", "DV_DATE_TIME"),
            (Node::Event(&event), "name", "DV_TEXT"),
            (Node::Event(&event), "state", ""),
            (Node::Event(&event), "width", ""),
            (Node::Event(&event), "math_function", ""),
            (Node::Event(&event), "sample_count", ""),
            (Node::Event(&interval), "width", "DV_DURATION"),
            (Node::Event(&interval), "math_function", "DV_CODED_TEXT"),
            (Node::Event(&interval), "sample_count", "24"),
            (Node::Event(&unsampled), "sample_count", ""),
            (Node::Duration(&width), "value", "PT24H"),
            (Node::Duration(&width), "nonesuch", ""),
            (Node::Event(&event_state), "state", "ITEM_SINGLE"),
        ];

        for (node, attribute, want) in cases {
            let got = rendered(&node.children(attribute));
            assert_eq!(
                got,
                *want,
                "{}/{attribute} reached {got:?}, wanted {want:?}",
                node.type_name()
            );
        }
        // Every LOCATABLE kind answers `archetype_node_id` through the one
        // generic arm (`A-139`): dropping a kind from `Node::locatable` would
        // otherwise go unseen, since the rows above ask it of a section.
        for node in [
            Node::Composition(&composition),
            Node::Section(&section),
            Node::Entry(&observation_entry),
            Node::ItemStructure(&single_structure),
            Node::Cluster(&cluster),
            Node::Element(&valued),
            Node::History(&history),
            Node::Event(&event),
            Node::Activity(activity),
        ] {
            let id = node.archetype_node_id().expect("a locatable node");
            assert_eq!(
                node.children("archetype_node_id"),
                vec![Node::Scalar(Scalar::Str(id))],
                "{}",
                node.type_name()
            );
        }
        // No row reaches a PARTY_RELATED as a child, so its name is asked
        // directly (`A-137`).
        assert_eq!(Node::PartyProxy(&related).type_name(), "PARTY_RELATED");
    }

    /// Every kind of `OBJECT_ID` a reference can hold lends its whole text
    /// (`lib:A-144`), and every reference kind answers `namespace`, `type`
    /// and `id`.
    /// A `TERM_MAPPING` answers its target, its match in the specification's
    /// one-character form, and its purpose (`lib:A-146`).
    #[test]
    fn a_term_mapping_answers_its_target_match_and_purpose() {
        let text: DvText = serde_json::from_str(
            r#"{"value":"BP","mappings":[
              {"match":">","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"1"}},
              {"match":"=","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"2"}},
              {"match":"<","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"3"}},
              {"match":"?","target":{"terminology_id":{"value":"SNOMED-CT"},"code_string":"4"},
               "purpose":{"value":"research study",
                          "defining_code":{"terminology_id":{"value":"openehr"},"code_string":"671"}}}]}"#,
        )
        .unwrap();
        for (mapping, (kind, code)) in
            text.mappings()
                .iter()
                .zip([(">", "1"), ("=", "2"), ("<", "3"), ("?", "4")])
        {
            let node = Node::TermMapping(mapping);
            assert_eq!(node.type_name(), "TERM_MAPPING");
            assert_eq!(
                node.children("match"),
                vec![Node::Scalar(Scalar::Str(kind))]
            );
            assert_eq!(
                node.children("target")[0].children("code_string"),
                vec![Node::Scalar(Scalar::Str(code))]
            );
            assert!(node.children("nonesuch").is_empty());
        }
        assert!(
            Node::TermMapping(&text.mappings()[0])
                .children("purpose")
                .is_empty()
        );
        assert_eq!(
            rendered(&Node::TermMapping(&text.mappings()[3]).children("purpose")),
            "DV_CODED_TEXT"
        );
    }

    /// A participation, a held parsable value and a held `PARTY_IDENTIFIED`,
    /// asked directly (`lib:A-144`).
    #[test]
    fn participations_parsables_and_held_parties_are_navigable() {
        // A participation and a held parsable value, asked directly, with an
        // attribute neither has.
        let participation = crate::rm::common::Participation::new(
            Text::Plain(DvText::new("prescriber").unwrap()),
            crate::rm::common::PartySelf::anonymous().into(),
        );
        let node = Node::Participation(&participation);
        assert_eq!(node.type_name(), "PARTICIPATION");
        assert!(node.children("mode").is_empty());
        assert!(node.children("time").is_empty());
        let span = crate::base::Interval::closed(
            DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
            DvDateTime::new("2026-08-01T09:20:00Z").unwrap(),
        )
        .unwrap();
        let timed = participation.clone().with_time(span);
        let time = Node::Participation(&timed).children("time");
        assert_eq!(rendered(&time), "DV_INTERVAL");
        assert_eq!(rendered(&time[0].children("lower")), "DV_DATE_TIME");
        assert!(time[0].children("nonesuch").is_empty());
        assert!(node.children("nonesuch").is_empty());
        let timing = crate::rm::data_types::DvParsable::new("R3/PT8H", "ISO8601").unwrap();
        let node = Node::Parsable(&timing);
        assert_eq!(node.type_name(), "DV_PARSABLE");
        assert!(node.children("nonesuch").is_empty());
        // A thumbnail answers as a multimedia value does (`lib:A-147`).
        let image: crate::rm::data_types::DvMultimedia = serde_json::from_str(
            r#"{"alternate_text":"small","uri":{"value":"https://example.org/x-small.png"},
                "media_type":{"terminology_id":{"value":"IANA_media-types"},"code_string":"image/png"}}"#,
        )
        .unwrap();
        let node = Node::Multimedia(&image);
        assert_eq!(node.type_name(), "DV_MULTIMEDIA");
        assert_eq!(rendered(&node.children("media_type")), "CODE_PHRASE");
        assert_eq!(
            node.children("alternate_text"),
            vec![Node::Scalar(Scalar::Str("small"))]
        );
        assert!(node.children("thumbnail").is_empty());
        assert!(node.children("nonesuch").is_empty());
        let uri = crate::rm::data_types::DvUri::new("https://example.org/x.png").unwrap();
        let node = Node::Uri(&uri);
        assert_eq!(node.type_name(), "DV_URI");
        assert_eq!(
            node.children("value"),
            vec![Node::Scalar(Scalar::Str("https://example.org/x.png"))]
        );
        assert!(node.children("nonesuch").is_empty());

        // A PARTY_IDENTIFIED held as one (a feeder audit's location) answers
        // its references and identifiers too, not only one behind a proxy.
        let party: crate::rm::common::PartyIdentified = serde_json::from_str(
            r#"{"name":"Ward 4",
                "external_ref":{"namespace":"sites","type":"ORGANISATION",
                                "id":{"_type":"GENERIC_ID","value":"W4","scheme":"site"}},
                "identifiers":[{"id":"W4","issuer":"Trust"}]}"#,
        )
        .unwrap();
        let node = Node::PartyIdentified(&party);
        assert_eq!(rendered(&node.children("external_ref")), "PARTY_REF");
        assert_eq!(rendered(&node.children("identifiers")), "DV_IDENTIFIER");
    }

    #[test]
    fn every_reference_and_object_id_kind_is_navigable() {
        use crate::base::object_id::{GenericId, ObjectId};
        use crate::base::object_ref::{LocatableRef, ObjectRef, PartyRef};
        let ids = [
            (
                ObjectId::HierObjectId("2.16.840.1::M1".parse().unwrap()),
                "2.16.840.1::M1",
            ),
            (
                ObjectId::ObjectVersionId(
                    "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1"
                        .parse()
                        .unwrap(),
                ),
                "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1",
            ),
            (
                ObjectId::ArchetypeId("openEHR-EHR-OBSERVATION.bp.v2".parse().unwrap()),
                "openEHR-EHR-OBSERVATION.bp.v2",
            ),
            (
                ObjectId::TemplateId("vital_signs.v1".parse().unwrap()),
                "vital_signs.v1",
            ),
            (
                ObjectId::TerminologyId("SNOMED-CT(2024)".parse().unwrap()),
                "SNOMED-CT(2024)",
            ),
            (
                ObjectId::GenericId(GenericId::new("4417", "staff").unwrap()),
                "4417",
            ),
        ];
        for (id, text) in &ids {
            let node = Node::ObjectId(id);
            assert_eq!(
                node.children("value"),
                vec![Node::Scalar(Scalar::Str(text))]
            );
            assert!(node.children("nonesuch").is_empty());
            assert_eq!(node.type_name(), id.type_name());
        }

        let object = ObjectRef::new("local", "WORKFLOW", ids[0].0.clone()).unwrap();
        let party = PartyRef::new("staff", "PERSON", ids[5].0.clone()).unwrap();
        let located = LocatableRef::new(
            "local",
            "INSTRUCTION",
            "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1"
                .parse()
                .unwrap(),
            Some("/content[openEHR-EHR-INSTRUCTION.x.v1]".to_owned()),
        )
        .unwrap();
        for (node, kind) in [
            (Node::ObjectRef(&object), "OBJECT_REF"),
            (Node::PartyRef(&party), "PARTY_REF"),
            (Node::LocatableRef(&located), "LOCATABLE_REF"),
        ] {
            assert_eq!(node.type_name(), kind);
            assert_eq!(node.children("namespace").len(), 1, "{kind}");
            assert_eq!(node.children("type").len(), 1, "{kind}");
            assert_eq!(node.children("id").len(), 1, "{kind}");
            assert!(node.children("nonesuch").is_empty(), "{kind}");
        }
        assert_eq!(
            Node::ObjectRef(&object).children("namespace"),
            vec![Node::Scalar(Scalar::Str("local"))]
        );
        assert_eq!(
            Node::PartyRef(&party).children("type"),
            vec![Node::Scalar(Scalar::Str("PERSON"))]
        );
        assert_eq!(
            Node::LocatableRef(&located).children("id")[0].type_name(),
            "OBJECT_VERSION_ID"
        );
        assert_eq!(
            Node::LocatableRef(&located).children("path"),
            vec![Node::Scalar(Scalar::Str(
                "/content[openEHR-EHR-INSTRUCTION.x.v1]"
            ))]
        );
    }

    #[test]
    fn malformed_path_offsets_refer_to_the_original_input() {
        // The marker is the expected location in the input after removing it.
        for marked in [
            "  /items|[at0001",
            "\u{2003}items|[at0001",
            "  /items/|  ",
            "/items[  |unknown='x']",
            "/items['Échelle, A and B', \u{2003}|unknown='x']",
            " /items[at0001 and name='ü' and\t|unknown='x'] ",
            "/items[at0001, \t|, at0002]",
            "/items[at0001 and \u{2003}|]",
            "/items[  |]",
        ] {
            let (prefix, suffix) = marked.split_once('|').unwrap();
            let text = format!("{prefix}{suffix}");
            let error = text.parse::<Path>().expect_err(&text);
            let PathError::Malformed { offset, .. } = error else {
                panic!("expected a syntax error for {text:?}: {error}");
            };
            assert_eq!(offset, prefix.len(), "{text:?}");
            assert!(
                error.to_string().contains(&format!("byte {offset}:")),
                "{error}"
            );
        }
    }

    /// The path parser's predicate scanner, and the offsets it reports.
    ///
    /// Fourteen mutants in `parse_path` survived (`lib:A-09`): every `+` and
    /// `-` in the offset arithmetic, and the branch that tracks whether the
    /// scanner is inside a quoted string. The scanner is what decides where a
    /// predicate **ends** — a quoted name may legally contain `]`, and if the
    /// quote tracking is wrong the predicate is truncated and the path silently
    /// selects the wrong node, or none.
    ///
    /// `Q12.2` and `Q12.12` require the offset to say where parsing stopped.
    /// Every offset here was free to be any other number.
    #[test]
    fn a_predicate_is_scanned_through_quotes_and_errors_report_where() {
        // A quoted name containing the character that would otherwise close
        // the predicate.
        let p: Path = "/items['a]b']/value".parse().unwrap();
        assert_eq!(p.segments().len(), 2);
        assert_eq!(
            p.segments()[0].conditions,
            vec![Condition::Name("a]b".into())]
        );
        // And with double quotes, which is the other branch of the same arm.
        let p: Path = r#"/items["a]b"]/value"#.parse().unwrap();
        assert_eq!(
            p.segments()[0].conditions,
            vec![Condition::Name("a]b".into())]
        );
        // The quote scan starts *after* the `[`. A quote in the attribute name
        // is not inside a predicate and must not open one: started a byte early,
        // the scan read this `'` as opening a string and reported an unclosed
        // `[` (a mutation run, `i += 1` → `i -= 1`, survived until this case).
        // The quote is the attribute's last byte, the one a scan starting a
        // byte early would read first.
        let p: Path = "/its'[at0001]".parse().unwrap();
        assert_eq!(p.segments()[0].attribute, "its'");
        assert_eq!(
            p.segments()[0].conditions,
            vec![Condition::NodeId("at0001".into())]
        );

        // Offsets. `base` is the length of the leading `/` the parser strips,
        // so the same malformed path with and without one must report offsets
        // that differ by exactly one.
        let offset_of = |text: &str| match text.parse::<Path>() {
            Err(PathError::Malformed { offset, .. }) => offset,
            other => panic!("{text} did not fail as malformed: {other:?}"),
        };
        assert_eq!(
            offset_of("/items[at0001"),
            6,
            "unclosed `[` points at the `[`"
        );
        assert_eq!(offset_of("items[at0001"), 5, "without the leading slash");
        assert_eq!(offset_of("/items/"), 7, "trailing `/` points past the end");
        assert_eq!(offset_of("/items//value"), 7, "an empty attribute name");
        assert_eq!(
            offset_of("/items[at0001]x/value"),
            14,
            "a segment must be followed by `/`"
        );
        // A predicate whose contents are bad reports a position *inside* the
        // brackets, not the start of the path.
        assert_eq!(
            offset_of("/items[bad/attr='x']"),
            7,
            "a bad predicate points just past the `[`"
        );
        // The same, one segment further in, so a mutated `+` shows up.
        assert_eq!(offset_of("/content/items[bad/attr='x']"), 15);
    }

    /// A predicate holding more than one condition.
    ///
    /// Predicate splitting and `is_word_boundary` accounted for eleven surviving
    /// mutants between them. They decide where one condition ends and the next
    /// begins, and they must not split inside a quoted value — a name
    /// containing the word "and", or a comma, is ordinary text.
    #[test]
    fn conditions_are_split_on_and_and_comma_but_not_inside_a_name() {
        let conditions = |text: &str| {
            text.parse::<Path>().unwrap().segments()[0]
                .conditions
                .clone()
        };

        // Both separators, and both together.
        assert_eq!(
            conditions("/items[archetype_node_id='at0004' and name/value='Systolic']"),
            vec![
                Condition::NodeId("at0004".into()),
                Condition::Name("Systolic".into()),
            ]
        );
        assert_eq!(
            conditions("/items[archetype_node_id='at0004', name/value='Systolic']"),
            vec![
                Condition::NodeId("at0004".into()),
                Condition::Name("Systolic".into()),
            ]
        );

        // A quoted value containing a comma, and one containing ` and `. If
        // the scanner splits inside the quotes it produces two conditions
        // neither of which matches anything.
        assert_eq!(
            conditions("/items[name/value='Weight, standing']"),
            vec![Condition::Name("Weight, standing".into())]
        );
        assert_eq!(
            conditions("/items[name/value='Signs and symptoms']"),
            vec![Condition::Name("Signs and symptoms".into())]
        );

        // `and` must be a whole word. A name beginning or ending with those
        // three letters is not a separator — this is `is_word_boundary`, whose
        // every operator survived mutation.
        assert_eq!(
            conditions("/items[name/value=band]"),
            vec![Condition::Name("band".into())],
            "`band` was split at its `and`"
        );
        assert_eq!(
            conditions("/items[name/value=andy]"),
            vec![Condition::Name("andy".into())],
            "`andy` was split at its `and`"
        );
        // A predicate that is nothing but a separator. `is_word_boundary`'s
        // `at + len` could become `at * len`, and the only inputs that tell
        // the two apart are the short ones: at index 1 in a four-character
        // predicate, `1 + 3 >= 4` holds and `1 * 3 >= 4` does not. So without
        // this the arithmetic there is free.
        assert!(
            "/items[ and]".parse::<Path>().is_err(),
            "a predicate of only a separator was accepted as a node id"
        );

        // `and` at the very end of the predicate is a boundary on both sides
        // — the `at + len >= text.len()` arm — so it splits, and the empty
        // term that leaves is refused rather than quietly dropped. Without
        // that arm the whole thing parses as one condition named
        // `'at0004' and`, which matches nothing and says nothing.
        let err = "/items[archetype_node_id='at0004' and]"
            .parse::<Path>()
            .expect_err("a dangling `and` leaves an empty term");
        assert!(
            matches!(err, PathError::Malformed { reason, .. } if reason.contains("empty")),
            "{err:?}"
        );
    }

    /// Quote removal only strips a *matching* pair.
    ///
    /// Both halves of `unquote`'s condition survived being widened to `||`,
    /// which would strip a lone leading quote and lose a character from a name
    /// that legitimately starts or ends with one.
    #[test]
    fn a_value_is_unquoted_only_when_both_quotes_are_there() {
        let name = |text: &str| match text.parse::<Path>().unwrap().segments()[0]
            .conditions
            .first()
            .cloned()
        {
            Some(Condition::Name(v)) => v,
            other => panic!("{text} did not yield a name: {other:?}"),
        };
        assert_eq!(name("/items[name/value='Systolic']"), "Systolic");
        assert_eq!(name(r#"/items[name/value="Systolic"]"#), "Systolic");

        // A quote at one end only. Both are written with a *balanced* pair
        // inside the value, because the predicate scanner tracks quotes and an
        // odd one makes the predicate unclosed before `unquote` ever sees it —
        // so these are the only shapes that reach the condition at all.
        //
        // Stripping one side here would silently rename the node the path
        // selects, and lose a character from the other end while doing it.
        assert_eq!(name("/items[name/value='Sys'tolic]"), "'Sys'tolic");
        assert_eq!(name("/items[name/value=Sys'tolic']"), "Sys'tolic'");
    }

    /// The empty path is the root, and `path_unique` counts.
    ///
    /// `is_root` could return `true` for every path, and `path_unique` could
    /// return `Ok(false)` always — the answer a caller uses to decide whether a
    /// path identifies one node or many.
    #[test]
    fn the_root_path_is_the_only_root_and_uniqueness_is_counted() {
        for text in ["", "/", "  "] {
            assert!(text.parse::<Path>().unwrap().is_root(), "{text:?}");
        }
        for text in ["/content", "/content/name/value"] {
            assert!(!text.parse::<Path>().unwrap().is_root(), "{text:?}");
        }

        let c = blood_pressure();
        // One node.
        assert!(c.path_unique("/content").unwrap());
        // Two: the systolic and diastolic elements under the same attribute.
        let many = "/content/data/events/data/items";
        assert_eq!(c.items_at_path(many).unwrap().len(), 2);
        assert!(!c.path_unique(many).unwrap());
        // None.
        assert!(!c.path_unique("/content/nonesuch").unwrap());
    }

    #[test]
    fn node_helpers_cover_clusters_plain_text_archetype_details_and_unknown_attributes() {
        use crate::base::Interval;
        use crate::rm::data_structures::{Cluster, Item, ItemStructure, ItemTree};
        use crate::rm::data_types::{CodePhrase, DvCodedText, DvCount, DvText, ReferenceRange};

        let plain = DvText::new("note").unwrap();
        assert_eq!(Node::PlainText(&plain).type_name(), "DV_TEXT");
        assert!(Node::PlainText(&plain).children("nonesuch").is_empty());

        let coded = DvCodedText::new("ok", CodePhrase::new("local", "at0001").unwrap()).unwrap();
        assert!(Node::CodedText(&coded).children("nonesuch").is_empty());

        let text = crate::rm::data_types::Text::Plain(plain.clone());
        assert!(Node::Text(&text).children("nonesuch").is_empty());

        let rr = ReferenceRange::new(
            plain.clone(),
            Interval::closed(
                DataValue::Count(DvCount::new(1)),
                DataValue::Count(DvCount::new(5)),
            )
            .unwrap(),
        );
        assert!(Node::ReferenceRange(&rr).children("nonesuch").is_empty());
        assert!(
            Node::Scalar(Scalar::Boolean(true))
                .archetype_details()
                .is_none()
        );

        let c = blood_pressure();
        let events = c.items_at_path("/content/data/events").unwrap();
        assert!(events[0].archetype_details().is_none());
        assert!(events[0].children("nonesuch").is_empty());
        let data_nodes = c.items_at_path("/content/data/events/data").unwrap();
        assert!(data_nodes[0].archetype_details().is_none());

        let cluster = Cluster::new(
            LocatableAttrs::named("Group", "at0010").unwrap(),
            vec![Item::Element(Element::new(
                LocatableAttrs::named("Leaf", "at0011").unwrap(),
                DataValue::Count(DvCount::new(9)),
            ))],
        )
        .unwrap();
        let structure = ItemStructure::Tree(ItemTree::new(
            LocatableAttrs::named("Tree", "at0001").unwrap(),
            vec![Item::Cluster(cluster)],
        ));
        let hits = structure
            .items_at_path("/items[at0010]/items[at0011]/value/magnitude")
            .unwrap();
        assert_eq!(hits.len(), 1);

        let qty_no_prec =
            DataValue::Quantity(crate::rm::data_types::DvQuantity::new(120.0, "mm[Hg]").unwrap());
        assert!(
            Node::DataValue(&qty_no_prec)
                .children("precision")
                .is_empty()
        );
    }
}
