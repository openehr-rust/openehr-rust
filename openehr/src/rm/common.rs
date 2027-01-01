//! The openEHR **Common Information Model**: archetyping, parties,
//! participation, audit, and change control.
//!
//! This module holds the two ideas that make openEHR openEHR.
//!
//! **Archetyping.** Every clinical node is a [`Locatable`]: it carries a
//! runtime `name`, a design-time `archetype_node_id`, and — at archetype roots
//! — an [`Archetyped`] saying which archetype and template shaped it. That is
//! what lets one `COMPOSITION` be read by software that has never seen the
//! archetype it was built from.
//!
//! **Change control.** Nothing in an openEHR record is updated in place. A
//! [`VersionedObject`] holds a tree of [`Version`]s; each version carries the
//! [`AuditDetails`] of its commit; a [`Contribution`] groups the versions
//! committed together. Deletion is a version whose `data` is absent and whose
//! `lifecycle_state` is `deleted` — the record of the deletion is itself a
//! record.
//!
//! # What this module enforces that a plain struct would not
//!
//! [`VersionedObject::commit`] refuses a version whose `uid` names a different
//! versioned object, whose `preceding_version_uid` is not the current latest,
//! or whose version id already exists. Each of those produces a history that
//! *reads back* — it just does not connect, and it does not connect in a way
//! that is invisible until someone asks what changed.

use crate::base::serde_support::{NoAttestation, NoRelationship};
use crate::base::{
    ArchetypeId, HierObjectId, Interval, LocatableRef, ObjectId, ObjectRef, ObjectVersionId,
    PartyRef, TemplateId, UidBasedId,
};
use crate::error::ParseError;
use crate::rm::data_types::{
    DataValue, DvCodedText, DvDate, DvDateTime, DvEhrUri, DvIdentifier, DvMultimedia,
    DvOrdered as _, Text,
};
use crate::terminology;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Archetyping
// ---------------------------------------------------------------------------

/// The archetype and template that shaped a node.
///
/// Present only at archetype roots — that is what `is_archetype_root` means.
/// An `ARCHETYPED` on every node would be a lie about where the archetype
/// boundaries are, and the boundaries are what a template composes.
///
/// ```
/// use openehr::rm::common::Archetyped;
///
/// let a = Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap();
/// assert!(a.archetype_id().constrains("OBSERVATION"));
/// assert_eq!(a.rm_version(), "1.1.0");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archetyped {
    archetype_id: ArchetypeId,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    template_id: Option<TemplateId>,
    rm_version: String,
}

impl Archetyped {
    /// Builds archetype details.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the archetype id is malformed or the RM
    /// version is empty. The RM version matters: it says which release's
    /// invariants the data was built against, and data built against 1.0.2
    /// can contain things 1.1.0 forbids.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::Archetyped;
    ///
    /// let bp = Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0")?;
    /// assert_eq!(bp.archetype_id().to_string(), "openEHR-EHR-OBSERVATION.blood_pressure.v2");
    ///
    /// // A concept name is not an archetype id.
    /// assert!(Archetyped::new("blood_pressure", "1.1.0").is_err());
    /// // Data that does not say which release it was built against.
    /// assert!(Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(archetype_id: &str, rm_version: impl Into<String>) -> Result<Self, ParseError> {
        let rm_version = rm_version.into();
        if rm_version.is_empty() {
            return Err(ParseError::invariant("ARCHETYPED", "Rm_version_valid"));
        }
        Ok(Self {
            archetype_id: archetype_id.parse()?,
            template_id: None,
            rm_version,
        })
    }

    /// Records the template that composed this archetype into a form.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the template id is malformed.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::Archetyped;
    ///
    /// let bp = Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0")?
    ///     .with_template("ehrbase_blood_pressure_simple.de.v0")?;
    /// assert_eq!(
    ///     bp.template_id().map(ToString::to_string).as_deref(),
    ///     Some("ehrbase_blood_pressure_simple.de.v0")
    /// );
    /// // An empty template id names no template.
    /// let bare = Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0")?;
    /// assert!(bare.with_template("").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_template(mut self, template_id: &str) -> Result<Self, ParseError> {
        self.template_id = Some(template_id.parse()?);
        Ok(self)
    }

    /// The archetype.
    #[must_use]
    pub fn archetype_id(&self) -> &ArchetypeId {
        &self.archetype_id
    }

    /// The template, if one was used.
    #[must_use]
    pub fn template_id(&self) -> Option<&TemplateId> {
        self.template_id.as_ref()
    }

    /// The openEHR release the data was built against.
    #[must_use]
    pub fn rm_version(&self) -> &str {
        &self.rm_version
    }
}

/// A typed relationship from one archetyped structure to another.
///
/// `LINK.target` is a [`DvEhrUri`] and not a free URI: a link inside a health
/// record points inside a health record. See [`crate::rm::data_types::uri`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// `link_type` shadows the struct name only because openEHR calls the attribute
// `type`, which is a Rust keyword. Renaming it to something that reads better
// in Rust would break the correspondence with the class definition.
#[allow(clippy::struct_field_names)]
pub struct Link {
    meaning: Text,
    #[serde(rename = "type")]
    link_type: Text,
    target: DvEhrUri,
}

impl Link {
    /// Builds a link.
    #[must_use]
    pub fn new(meaning: Text, link_type: Text, target: DvEhrUri) -> Self {
        Self {
            meaning,
            link_type,
            target,
        }
    }

    /// What the relationship means clinically.
    #[must_use]
    pub fn meaning(&self) -> &Text {
        &self.meaning
    }

    /// The relationship's domain-level classification, such as `problem` or
    /// `issue`.
    #[must_use]
    pub fn link_type(&self) -> &Text {
        &self.link_type
    }

    /// What the link points at.
    #[must_use]
    pub fn target(&self) -> &DvEhrUri {
        &self.target
    }
}

/// What one system in a feeder chain did with the data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeederAuditDetails {
    system_id: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    location: Option<PartyIdentified>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    subject: Option<PartyProxy>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    provider: Option<PartyIdentified>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    time: Option<DvDateTime>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    version_id: Option<String>,
    // Absent until 2026-12-08, so a feeder system's extra details were read and
    // written back as nothing (`J9.17`, `A-101`).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    other_details: Option<Box<crate::rm::data_structures::ItemStructure>>,
}

impl FeederAuditDetails {
    /// Builds feeder audit details.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the system id is empty. A feeder audit whose
    /// system id is blank records that data came from somewhere without saying
    /// where, which is the one fact it exists to carry.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::FeederAuditDetails;
    ///
    /// let lab = FeederAuditDetails::new("lab.example.org")?;
    /// assert_eq!(lab.system_id(), "lab.example.org");
    /// assert!(FeederAuditDetails::new("").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(system_id: impl Into<String>) -> Result<Self, ParseError> {
        let system_id = system_id.into();
        if system_id.is_empty() {
            return Err(ParseError::invariant(
                "FEEDER_AUDIT_DETAILS",
                "System_id_valid",
            ));
        }
        Ok(Self {
            system_id,
            location: None,
            subject: None,
            provider: None,
            time: None,
            version_id: None,
            other_details: None,
        })
    }

    /// Records where the system's handling took place.
    #[must_use]
    pub fn with_location(mut self, location: PartyIdentified) -> Self {
        self.location = Some(location);
        self
    }

    /// Records whom the data the system handled was about.
    #[must_use]
    pub fn with_subject(mut self, subject: PartyProxy) -> Self {
        self.subject = Some(subject);
        self
    }

    /// Records who provided the data to the system.
    #[must_use]
    pub fn with_provider(mut self, provider: PartyIdentified) -> Self {
        self.provider = Some(provider);
        self
    }

    /// Where the system's handling took place. This and the next two were
    /// read and written back since the fields existed, and reachable by no
    /// caller, nor by `validate()`, until `lib:A-135`.
    #[must_use]
    pub fn location(&self) -> Option<&PartyIdentified> {
        self.location.as_ref()
    }

    /// Whom the data was about.
    #[must_use]
    pub fn subject(&self) -> Option<&PartyProxy> {
        self.subject.as_ref()
    }

    /// Who provided the data.
    #[must_use]
    pub fn provider(&self) -> Option<&PartyIdentified> {
        self.provider.as_ref()
    }

    /// Records whatever else the system said about its handling.
    #[must_use]
    pub fn with_other_details(
        mut self,
        other_details: crate::rm::data_structures::ItemStructure,
    ) -> Self {
        self.other_details = Some(Box::new(other_details));
        self
    }

    /// The system's other details, if recorded.
    #[must_use]
    pub fn other_details(&self) -> Option<&crate::rm::data_structures::ItemStructure> {
        self.other_details.as_deref()
    }

    /// Records when the system handled the data.
    #[must_use]
    pub fn with_time(mut self, time: DvDateTime) -> Self {
        self.time = Some(time);
        self
    }

    /// The system's identifier.
    #[must_use]
    pub fn system_id(&self) -> &str {
        &self.system_id
    }

    /// When the system handled the data.
    #[must_use]
    pub fn time(&self) -> Option<&DvDateTime> {
        self.time.as_ref()
    }

    /// The data's version in the originating system.
    #[must_use]
    pub fn version_id(&self) -> Option<&str> {
        self.version_id.as_deref()
    }
}

/// Provenance for data that was converted from a non-openEHR system.
///
/// The reason this exists rather than a note in `other_details`: converted data
/// is the data most likely to be wrong, and the conversion is the most likely
/// place for it to have gone wrong. A `FEEDER_AUDIT` keeps the original
/// content and the identifiers it had, so a discrepancy found years later can
/// be traced to the transform rather than argued about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeederAudit {
    originating_system_audit: FeederAuditDetails,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    originating_system_item_ids: Vec<DvIdentifier>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    feeder_system_audit: Option<FeederAuditDetails>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    feeder_system_item_ids: Vec<DvIdentifier>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    original_content: Option<DataValue>,
}

impl FeederAudit {
    /// Builds a feeder audit.
    ///
    /// # Examples
    ///
    /// A result produced by a laboratory system and passed on by an
    /// integration engine: two systems, each with its own identifier for the
    /// same data.
    ///
    /// ```
    /// use openehr::rm::common::{FeederAudit, FeederAuditDetails};
    /// use openehr::rm::data_types::DvIdentifier;
    ///
    /// let audit = FeederAudit::new(FeederAuditDetails::new("lab.example.org")?)
    ///     .with_originating_item_id(DvIdentifier::new("ACC-20240517-0042")?)
    ///     .with_feeder_system_audit(FeederAuditDetails::new("engine.example.org")?)
    ///     .with_feeder_item_id(DvIdentifier::new("MSG-981")?);
    ///
    /// assert_eq!(audit.originating_system_audit().system_id(), "lab.example.org");
    /// assert_eq!(
    ///     audit.feeder_system_audit().map(FeederAuditDetails::system_id),
    ///     Some("engine.example.org")
    /// );
    /// assert_eq!(audit.feeder_system_item_ids()[0].id(), "MSG-981");
    ///
    /// // A system that does not say where the data came from is refused.
    /// assert!(FeederAuditDetails::new("").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn new(originating_system_audit: FeederAuditDetails) -> Self {
        Self {
            originating_system_audit,
            originating_system_item_ids: Vec::new(),
            feeder_system_audit: None,
            feeder_system_item_ids: Vec::new(),
            original_content: None,
        }
    }

    /// Keeps the pre-conversion content.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] unless the content is a `DV_ENCAPSULATED`
    /// descendant — `DV_PARSABLE` or `DV_MULTIMEDIA`. openEHR types this
    /// attribute `DV_ENCAPSULATED` because the original content is by
    /// definition in a formalism openEHR does not model; accepting a
    /// `DV_TEXT` here would invite a lossy stringification of the very thing
    /// that exists to be lossless.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::{FeederAudit, FeederAuditDetails};
    /// use openehr::rm::data_types::{DataValue, DvParsable, DvText};
    ///
    /// let audit = || -> Result<FeederAudit, Box<dyn std::error::Error>> {
    ///     Ok(FeederAudit::new(FeederAuditDetails::new("lab.example.org")?))
    /// };
    ///
    /// // The HL7 v2 message the result was converted from, kept as it arrived.
    /// let message = DvParsable::new("OBX|1|NM|8480-6^Systolic BP^LN||184|mm[Hg]", "HL7v2")?;
    /// assert!(audit()?.with_original_content(DataValue::Parsable(message)).is_ok());
    /// // Plain text is not encapsulated content, so it is refused.
    /// let text = DataValue::Text(DvText::new("184/96")?);
    /// assert!(audit()?.with_original_content(text).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_original_content(mut self, content: DataValue) -> Result<Self, ParseError> {
        if !matches!(content, DataValue::Parsable(_) | DataValue::Multimedia(_)) {
            return Err(ParseError::invariant(
                "FEEDER_AUDIT",
                "Original_content_encapsulated",
            ));
        }
        self.original_content = Some(content);
        Ok(self)
    }

    /// Records the identifiers the data had in the originating system.
    #[must_use]
    pub fn with_originating_item_id(mut self, id: DvIdentifier) -> Self {
        self.originating_system_item_ids.push(id);
        self
    }

    /// Records the audit details of the system that passed the data on, when
    /// it is not the one that originated it.
    #[must_use]
    pub fn with_feeder_system_audit(mut self, audit: FeederAuditDetails) -> Self {
        self.feeder_system_audit = Some(audit);
        self
    }

    /// Records an identifier the data had in the feeder system.
    #[must_use]
    pub fn with_feeder_item_id(mut self, id: DvIdentifier) -> Self {
        self.feeder_system_item_ids.push(id);
        self
    }

    /// The originating system's audit details.
    #[must_use]
    pub fn originating_system_audit(&self) -> &FeederAuditDetails {
        &self.originating_system_audit
    }

    /// The identifiers the data had in the originating system.
    #[must_use]
    pub fn originating_system_item_ids(&self) -> &[DvIdentifier] {
        &self.originating_system_item_ids
    }

    /// The audit details of the system that passed the data on, if it was not
    /// the one that originated it.
    #[must_use]
    pub fn feeder_system_audit(&self) -> Option<&FeederAuditDetails> {
        self.feeder_system_audit.as_ref()
    }

    /// The identifiers the data had in the feeder system.
    #[must_use]
    pub fn feeder_system_item_ids(&self) -> &[DvIdentifier] {
        &self.feeder_system_item_ids
    }

    /// The pre-conversion content, if kept.
    #[must_use]
    pub fn original_content(&self) -> Option<&DataValue> {
        self.original_content.as_ref()
    }
}

/// The attributes every `LOCATABLE` carries.
///
/// Held as one struct and flattened into each clinical class, mirroring
/// openEHR's own placement of them on the abstract parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocatableAttrs {
    name: Text,
    archetype_node_id: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    uid: Option<UidBasedId>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    links: Vec<Link>,
    // Boxed for deserializer frame size, not for ownership. `LocatableAttrs`
    // is flattened into every clinical class, so serde generates one
    // `visit_map` per embedding class holding an `Option<T>` local per field.
    // `FEEDER_AUDIT` transitively contains a `DATA_VALUE` — a 22-variant enum
    // — and it is present on well under 1% of nodes. Boxing trades a rare
    // allocation for a stack cost paid on every node of every document.
    // See spec/audit.md A-03 for the measurements.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    archetype_details: Option<Box<Archetyped>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    feeder_audit: Option<Box<FeederAudit>>,
}

impl LocatableAttrs {
    /// Builds the locatable attributes.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if `archetype_node_id` is empty. Every locatable
    /// has one — an at-code such as `at0004` for an internal node, or a full
    /// archetype id at a root — and a node without one cannot be addressed by
    /// a path, which makes it unreachable by AQL and by templates alike.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_types::Text;
    ///
    /// let systolic = LocatableAttrs::new(Text::plain("Systolic")?, "at0004")?;
    /// assert_eq!(systolic.archetype_node_id(), "at0004");
    /// // A node with no node id cannot be reached by a path.
    /// assert!(LocatableAttrs::new(Text::plain("Systolic")?, "").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(name: Text, archetype_node_id: impl Into<String>) -> Result<Self, ParseError> {
        let archetype_node_id = archetype_node_id.into();
        if archetype_node_id.is_empty() {
            return Err(ParseError::invariant(
                "LOCATABLE",
                "Archetype_node_id_valid",
            ));
        }
        Ok(Self {
            name,
            archetype_node_id,
            uid: None,
            links: Vec::new(),
            archetype_details: None,
            feeder_audit: None,
        })
    }

    /// Builds locatable attributes with a plain-text name.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the name is empty or the node id is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    ///
    /// assert!(LocatableAttrs::named("Systolic", "at0004").is_ok());
    /// assert!(LocatableAttrs::named("", "at0004").is_err());
    /// assert!(LocatableAttrs::named("Systolic", "").is_err());
    /// ```
    pub fn named(name: &str, archetype_node_id: &str) -> Result<Self, ParseError> {
        Self::new(Text::plain(name)?, archetype_node_id)
    }

    /// Marks this node as an archetype root.
    #[must_use]
    pub fn with_archetype_details(mut self, details: Archetyped) -> Self {
        self.archetype_details = Some(Box::new(details));
        self
    }

    /// Gives the node a persistent identifier.
    #[must_use]
    pub fn with_uid(mut self, uid: UidBasedId) -> Self {
        self.uid = Some(uid);
        self
    }

    /// Adds a link to another archetyped structure.
    #[must_use]
    pub fn with_link(mut self, link: Link) -> Self {
        self.links.push(link);
        self
    }

    /// Records where the data came from.
    #[must_use]
    pub fn with_feeder_audit(mut self, audit: FeederAudit) -> Self {
        self.feeder_audit = Some(Box::new(audit));
        self
    }

    /// Whether the node carries a persistent identifier.
    ///
    /// Optional on most locatables and **required** on a `PARTY`, which is why
    /// this is a question the attributes can answer directly rather than only
    /// through the [`Locatable`] trait.
    #[must_use]
    pub fn has_uid(&self) -> bool {
        self.uid.is_some()
    }

    /// The node's runtime name.
    #[must_use]
    pub fn name(&self) -> &Text {
        &self.name
    }

    /// The node's design-time code.
    #[must_use]
    pub fn archetype_node_id(&self) -> &str {
        &self.archetype_node_id
    }

    /// The node's persistent identifier, if it has one.
    #[must_use]
    pub fn uid(&self) -> Option<&UidBasedId> {
        self.uid.as_ref()
    }

    /// The archetype root metadata used by path navigation.
    pub(crate) fn archetype_details(&self) -> Option<&Archetyped> {
        self.archetype_details.as_deref()
    }

    /// The links, for path navigation (`lib:A-141`); the public reading is
    /// [`Locatable::links`].
    pub(crate) fn links(&self) -> &[Link] {
        &self.links
    }

    /// The feeder audit, for path navigation (`lib:A-141`); the public
    /// reading is [`Locatable::feeder_audit`].
    pub(crate) fn feeder_audit(&self) -> Option<&FeederAudit> {
        self.feeder_audit.as_deref()
    }
}

/// Read access to the attributes of `LOCATABLE`.
///
/// Implemented by every clinical class. The trait is what lets path
/// navigation, validation, and redaction walk a composition without a match
/// arm per class.
pub trait Locatable {
    /// The `LOCATABLE` attributes.
    fn locatable(&self) -> &LocatableAttrs;

    /// The openEHR class name, as it appears in `_type`.
    fn rm_type_name(&self) -> &'static str;

    /// The runtime name of the node — what a clinician sees as its label.
    fn name(&self) -> &Text {
        &self.locatable().name
    }

    /// The design-time code: an at-code, or an archetype id at a root.
    fn archetype_node_id(&self) -> &str {
        &self.locatable().archetype_node_id
    }

    /// The node's persistent identifier, if it has one.
    fn uid(&self) -> Option<&UidBasedId> {
        self.locatable().uid.as_ref()
    }

    /// Links to other archetyped structures.
    fn links(&self) -> &[Link] {
        &self.locatable().links
    }

    /// The archetype details, present only at archetype roots.
    fn archetype_details(&self) -> Option<&Archetyped> {
        self.locatable().archetype_details()
    }

    /// Provenance for converted data, if any.
    fn feeder_audit(&self) -> Option<&FeederAudit> {
        self.locatable().feeder_audit.as_deref()
    }

    /// Whether this node is the root of an archetype.
    fn is_archetype_root(&self) -> bool {
        self.locatable().archetype_details.is_some()
    }

    /// The clinical concept this node expresses.
    ///
    /// openEHR defines `concept` as the name of the *archetype root*, so this
    /// answers only at a root and returns `None` elsewhere rather than
    /// offering an internal node's name as though it were a concept.
    fn concept(&self) -> Option<&Text> {
        self.is_archetype_root().then(|| self.name())
    }
}

/// Implements [`Locatable`] for a struct with a `locatable: LocatableAttrs`
/// field.
macro_rules! impl_locatable {
    ($ty:ty, $class:literal) => {
        impl $crate::rm::common::Locatable for $ty {
            fn locatable(&self) -> &$crate::rm::common::LocatableAttrs {
                &self.locatable
            }

            fn rm_type_name(&self) -> &'static str {
                $class
            }
        }
    };
}

pub(crate) use impl_locatable;

// ---------------------------------------------------------------------------
// Parties
// ---------------------------------------------------------------------------

/// The subject of the record, referred to without naming them.
///
/// `PARTY_SELF` with no `external_ref` is how openEHR supports a fully
/// anonymous record: the entry says "the subject of this record", and nothing
/// in the record says who that is. This is not a degenerate case to be
/// normalised away — it is the representation a research extract needs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PartySelf {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    external_ref: Option<PartyRef>,
}

impl PartySelf {
    /// The record subject, anonymously.
    #[must_use]
    pub fn anonymous() -> Self {
        Self::default()
    }

    /// The record subject, with a demographic reference.
    #[must_use]
    pub fn with_external_ref(external_ref: PartyRef) -> Self {
        Self {
            external_ref: Some(external_ref),
        }
    }

    /// The demographic reference, if any.
    #[must_use]
    pub fn external_ref(&self) -> Option<&PartyRef> {
        self.external_ref.as_ref()
    }
}

/// A party other than the record subject, identified by name, by formal
/// identifiers, or by a demographic reference.
///
/// ```
/// use openehr::rm::common::PartyIdentified;
///
/// let composer = PartyIdentified::named("Dr A Nurse").unwrap();
/// assert_eq!(composer.name(), Some("Dr A Nurse"));
///
/// // At least one of name, identifiers, or external_ref is required: a
/// // PARTY_IDENTIFIED with none of them identifies nobody.
/// assert!(PartyIdentified::new(None, Vec::new(), None).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyIdentified {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    external_ref: Option<PartyRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    identifiers: Vec<DvIdentifier>,
    // A `PARTY_RELATED` flattens this class and takes `relationship` first.
    #[serde(rename = "relationship", default, skip_serializing)]
    no_relationship: NoRelationship,
}

impl PartyIdentified {
    /// Builds an identified party.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if all three of `name`, `identifiers`, and
    /// `external_ref` are absent (`Basic_validity`), or if `name` is present
    /// and empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::PartyIdentified;
    /// use openehr::rm::data_types::DvIdentifier;
    ///
    /// // Identified by a registration number alone: no name is needed.
    /// let id = DvIdentifier::new("GMC-7012345")?;
    /// assert!(PartyIdentified::new(None, vec![id], None).is_ok());
    ///
    /// // Identified by nothing at all.
    /// let nobody = PartyIdentified::new(None, vec![], None).unwrap_err();
    /// assert!(nobody.to_string().contains("Basic_validity"), "{nobody}");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        name: Option<String>,
        identifiers: Vec<DvIdentifier>,
        external_ref: Option<PartyRef>,
    ) -> Result<Self, ParseError> {
        if name.as_ref().is_some_and(String::is_empty) {
            return Err(ParseError::invariant("PARTY_IDENTIFIED", "Name_valid"));
        }
        if name.is_none() && identifiers.is_empty() && external_ref.is_none() {
            return Err(ParseError::invariant("PARTY_IDENTIFIED", "Basic_validity"));
        }
        Ok(Self {
            external_ref,
            name,
            identifiers,
            no_relationship: NoRelationship,
        })
    }

    /// Builds a party identified only by name.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the name is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::PartyIdentified;
    ///
    /// assert_eq!(PartyIdentified::named("Dr A Nurse")?.name(), Some("Dr A Nurse"));
    /// // An empty name identifies nobody (`Name_valid`).
    /// assert!(PartyIdentified::named("").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn named(name: impl Into<String>) -> Result<Self, ParseError> {
        Self::new(Some(name.into()), Vec::new(), None)
    }

    /// The party's name, if recorded.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The party's formal identifiers.
    #[must_use]
    pub fn identifiers(&self) -> &[DvIdentifier] {
        &self.identifiers
    }

    /// The demographic reference, if any.
    #[must_use]
    pub fn external_ref(&self) -> Option<&PartyRef> {
        self.external_ref.as_ref()
    }
}

/// A party whose relationship to the record subject is recorded.
///
/// This is how an entry says it is *about someone else* — a family history
/// about a mother, a finding about a foetus. Without it, an entry recorded
/// during a consultation reads as a finding about the patient, which is how a
/// mother's breast cancer becomes the patient's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyRelated {
    #[serde(flatten)]
    identified: PartyIdentified,
    relationship: DvCodedText,
}

impl PartyRelated {
    /// Builds a related party from an openEHR `subject_relationship` code.
    ///
    /// Taking a code rather than a `DV_CODED_TEXT` makes
    /// `Relationship_valid` hold by construction, as it does for every other
    /// coded attribute in this crate: the rubric cannot disagree with the code
    /// because the caller never supplies one.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the code is not in the openEHR
    /// `subject_relationship` group (`Relationship_valid`).
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::{PartyIdentified, PartyRelated};
    /// use openehr::terminology::subject_relationship;
    ///
    /// let mother = PartyRelated::new(PartyIdentified::named("A Mother")?, subject_relationship::MOTHER)?;
    /// assert_eq!(mother.relationship().value(), "mother");
    /// // A code outside the group is refused rather than carried.
    /// assert!(PartyRelated::new(PartyIdentified::named("A Mother")?, "999").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(identified: PartyIdentified, relationship_code: &str) -> Result<Self, ParseError> {
        let relationship = terminology::subject_relationship::GROUP
            .coded_text(relationship_code)
            .ok_or_else(|| ParseError::invariant("PARTY_RELATED", "Relationship_valid"))?;
        Ok(Self {
            identified,
            relationship,
        })
    }

    /// Builds a related party from an already-coded relationship.
    ///
    /// For reading data that arrived from elsewhere, where the relationship may
    /// legitimately be coded against a terminology this crate does not carry.
    /// The group membership is then checked by [`crate::validation`] rather
    /// than here.
    #[must_use]
    pub fn from_coded(identified: PartyIdentified, relationship: DvCodedText) -> Self {
        Self {
            identified,
            relationship,
        }
    }

    /// The relationship to the record subject.
    #[must_use]
    pub fn relationship(&self) -> &DvCodedText {
        &self.relationship
    }

    /// The party's identifying attributes.
    #[must_use]
    pub fn as_identified(&self) -> &PartyIdentified {
        &self.identified
    }

    /// Whether the relationship is `0|self|` — the record subject themselves.
    #[must_use]
    pub fn is_self(&self) -> bool {
        self.relationship.defining_code().is_openehr()
            && self.relationship.defining_code().code_string()
                == terminology::subject_relationship::SELF
    }
}

/// Any reference to a party from inside the health record.
///
/// The variants differ substantially in size — a [`PartySelf`] is one optional
/// reference and a [`PartyRelated`] carries identifiers and a coded
/// relationship. Boxing the large variant would shrink the enum and put a heap
/// allocation on the path of every clinical statement's `subject`, which is the
/// hottest field in the model; the enum stays flat deliberately.
///
/// # Reading a payload with no `_type`
///
/// In a JSON object, `relationship` implies `PARTY_RELATED`, then `name` or
/// `identifiers` imply `PARTY_IDENTIFIED`, and the fallback is `PARTY_SELF`.
/// Checking the relationship first preserves whom the data is about when the
/// object also carries a name or identifiers.
#[derive(Debug, Clone, PartialEq)]
// See the note on the variants' sizes above.
#[allow(clippy::large_enum_variant)]
pub enum PartyProxy {
    /// The record subject.
    SelfParty(PartySelf),
    /// A named or identified party.
    Identified(PartyIdentified),
    /// A party with a stated relationship to the record subject.
    Related(PartyRelated),
}

impl PartyProxy {
    /// The demographic reference, if any.
    #[must_use]
    pub fn external_ref(&self) -> Option<&PartyRef> {
        match self {
            Self::SelfParty(p) => p.external_ref(),
            Self::Identified(p) => p.external_ref(),
            Self::Related(p) => p.as_identified().external_ref(),
        }
    }

    /// The party's formal identifiers, if this form carries any.
    ///
    /// Empty for a `PARTY_SELF`, which is anonymous by design and legitimately
    /// so (`M5.16`) — not missing data.
    ///
    /// Beside [`PartyProxy::external_ref`] and [`PartyProxy::name`] because a
    /// caller asking "which party is this?" should not have to match on the
    /// variant to find out. A caller that did would answer the question three
    /// ways, and the one that drifted would be the one nobody re-read.
    #[must_use]
    pub fn identifiers(&self) -> &[DvIdentifier] {
        match self {
            Self::SelfParty(_) => &[],
            Self::Identified(p) => p.identifiers(),
            Self::Related(p) => p.as_identified().identifiers(),
        }
    }

    /// The party's name, if this form carries one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::SelfParty(_) => None,
            Self::Identified(p) => p.name(),
            Self::Related(p) => p.as_identified().name(),
        }
    }

    /// The openEHR class name, as it appears in `_type`.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::SelfParty(_) => "PARTY_SELF",
            Self::Identified(_) => "PARTY_IDENTIFIED",
            Self::Related(_) => "PARTY_RELATED",
        }
    }

    /// Whether this proxy denotes the record subject.
    ///
    /// True for `PARTY_SELF`, and for a `PARTY_RELATED` whose relationship is
    /// `0|self|`. Both spellings occur, and code that checks only the first
    /// treats a self-related entry as being about somebody else.
    #[must_use]
    pub fn is_subject(&self) -> bool {
        match self {
            Self::SelfParty(_) => true,
            Self::Identified(_) => false,
            Self::Related(p) => p.is_self(),
        }
    }
}

impl From<PartySelf> for PartyProxy {
    fn from(v: PartySelf) -> Self {
        Self::SelfParty(v)
    }
}

impl From<PartyIdentified> for PartyProxy {
    fn from(v: PartyIdentified) -> Self {
        Self::Identified(v)
    }
}

impl From<PartyRelated> for PartyProxy {
    fn from(v: PartyRelated) -> Self {
        Self::Related(v)
    }
}

impl Serialize for PartyProxy {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Tagged<'a, T: Serialize> {
            #[serde(rename = "_type")]
            ty: &'static str,
            #[serde(flatten)]
            inner: &'a T,
        }
        match self {
            Self::SelfParty(p) => Tagged {
                ty: "PARTY_SELF",
                inner: p,
            }
            .serialize(s),
            Self::Identified(p) => Tagged {
                ty: "PARTY_IDENTIFIED",
                inner: p,
            }
            .serialize(s),
            Self::Related(p) => Tagged {
                ty: "PARTY_RELATED",
                inner: p,
            }
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for PartyProxy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        // A flat wire struct rather than an intermediate `serde_json::Value`,
        // for the reason given on [`Text`]'s deserializer: `subject` appears on
        // every entry, and a `Value` round trip per party doubled the stack
        // depth of reading a composition.
        #[derive(Deserialize)]
        struct Wire {
            #[serde(rename = "_type", default)]
            ty: Option<String>,
            #[serde(default)]
            external_ref: Option<PartyRef>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            identifiers: Vec<DvIdentifier>,
            #[serde(default)]
            relationship: Option<DvCodedText>,
        }

        // Serde also reads a derived struct from positional fields. Require a
        // map before inferring a party so that [] cannot name the patient (lib:A-87).
        struct PartyObject;

        impl<'de> serde::de::Visitor<'de> for PartyObject {
            type Value = Wire;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a PARTY_PROXY object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Wire, A::Error> {
                Wire::deserialize(serde::de::value::MapAccessDeserializer::new(map))
            }
        }

        let wire = d.deserialize_map(PartyObject)?;
        let kind = match wire.ty.as_deref() {
            Some(known @ ("PARTY_SELF" | "PARTY_IDENTIFIED" | "PARTY_RELATED")) => known,
            Some(other) => {
                return Err(D::Error::custom(format!(
                    "{other} is not a PARTY_PROXY class"
                )));
            }
            None if wire.relationship.is_some() => "PARTY_RELATED",
            None if wire.name.is_some() || !wire.identifiers.is_empty() => "PARTY_IDENTIFIED",
            None => "PARTY_SELF",
        };
        if kind == "PARTY_SELF" {
            return Ok(Self::SelfParty(PartySelf {
                external_ref: wire.external_ref,
            }));
        }
        if kind != "PARTY_RELATED" && wire.relationship.is_some() {
            return Err(D::Error::custom(
                "only a PARTY_RELATED has a relationship: declare one to keep it",
            ));
        }
        let identified = PartyIdentified {
            external_ref: wire.external_ref,
            name: wire.name,
            identifiers: wire.identifiers,
            no_relationship: NoRelationship,
        };
        if kind == "PARTY_IDENTIFIED" {
            return Ok(Self::Identified(identified));
        }
        let relationship = wire
            .relationship
            .ok_or_else(|| D::Error::missing_field("relationship"))?;
        Ok(Self::Related(PartyRelated {
            identified,
            relationship,
        }))
    }
}

/// A party's involvement in an activity, and in what capacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Participation {
    function: Text,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    mode: Option<DvCodedText>,
    performer: PartyProxy,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    time: Option<Interval<DvDateTime>>,
}

impl Participation {
    /// Builds a participation.
    #[must_use]
    pub fn new(function: Text, performer: PartyProxy) -> Self {
        Self {
            function,
            mode: None,
            performer,
            time: None,
        }
    }

    /// Records how the party took part — in person, by telephone, by letter.
    #[must_use]
    pub fn with_mode(mut self, mode: DvCodedText) -> Self {
        self.mode = Some(mode);
        self
    }

    /// Records when the participation happened.
    #[must_use]
    pub fn with_time(mut self, time: Interval<DvDateTime>) -> Self {
        self.time = Some(time);
        self
    }

    /// What the party did.
    #[must_use]
    pub fn function(&self) -> &Text {
        &self.function
    }

    /// How the party took part.
    #[must_use]
    pub fn mode(&self) -> Option<&DvCodedText> {
        self.mode.as_ref()
    }

    /// Who took part.
    #[must_use]
    pub fn performer(&self) -> &PartyProxy {
        &self.performer
    }

    /// When they took part.
    #[must_use]
    pub fn time(&self) -> Option<&Interval<DvDateTime>> {
        self.time.as_ref()
    }
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

/// Who committed what, when, and why.
///
/// Every version in an openEHR record carries one. This is the class that
/// answers HIPAA §164.312(b) and IEC 62304's traceability requirement, and the
/// reason [`VersionedObject::commit`] will not accept a version without one.
///
/// ```
/// use openehr::rm::common::{AuditDetails, PartyIdentified};
/// use openehr::rm::data_types::DvDateTime;
/// use openehr::terminology::audit_change_type;
///
/// let audit = AuditDetails::new(
///     "ehr1.example.org",
///     DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
///     audit_change_type::CREATION,
///     PartyIdentified::named("Dr A Nurse").unwrap().into(),
/// ).unwrap();
/// assert_eq!(audit.change_type().value(), "creation");
/// assert!(audit.is_creation());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditDetails {
    system_id: String,
    time_committed: DvDateTime,
    change_type: DvCodedText,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    description: Option<Text>,
    committer: PartyProxy,
    // What an `ATTESTATION` adds. It flattens this class and takes them first.
    #[serde(rename = "attested_view", default, skip_serializing)]
    no_attested_view: NoAttestation,
    #[serde(rename = "proof", default, skip_serializing)]
    no_proof: NoAttestation,
    #[serde(rename = "items", default, skip_serializing)]
    no_items: NoAttestation,
    #[serde(rename = "reason", default, skip_serializing)]
    no_reason: NoAttestation,
    #[serde(rename = "is_pending", default, skip_serializing)]
    no_is_pending: NoAttestation,
}

impl AuditDetails {
    /// Builds audit details from an openEHR change-type code.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the system id is empty, or if the code is not
    /// in the `audit_change_type` group. Taking the code rather than a
    /// `DV_CODED_TEXT` is deliberate: it makes it impossible to build an audit
    /// record whose rubric and code disagree.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::{AuditDetails, PartyIdentified};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::audit_change_type;
    ///
    /// let audit = |system: &str, change: &str| -> Result<_, Box<dyn std::error::Error>> {
    ///     Ok(AuditDetails::new(
    ///         system,
    ///         DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///         change,
    ///         PartyIdentified::named("Dr A Nurse")?.into(),
    ///     ))
    /// };
    ///
    /// assert!(audit("example.org", audit_change_type::AMENDMENT)?.is_ok());
    /// // "250" is amendment; "999" is nothing, and a rubric cannot be invented.
    /// assert!(audit("example.org", "999")?.is_err());
    /// assert!(audit("", audit_change_type::AMENDMENT)?.is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        system_id: impl Into<String>,
        time_committed: DvDateTime,
        change_type_code: &str,
        committer: PartyProxy,
    ) -> Result<Self, ParseError> {
        let system_id = system_id.into();
        if system_id.is_empty() {
            return Err(ParseError::invariant("AUDIT_DETAILS", "System_id_valid"));
        }
        let change_type = terminology::audit_change_type::GROUP
            .coded_text(change_type_code)
            .ok_or_else(|| ParseError::invariant("AUDIT_DETAILS", "Change_type_valid"))?;
        Ok(Self {
            system_id,
            time_committed,
            change_type,
            description: None,
            committer,
            no_attested_view: NoAttestation,
            no_proof: NoAttestation,
            no_items: NoAttestation,
            no_reason: NoAttestation,
            no_is_pending: NoAttestation,
        })
    }

    /// Records why the change was made.
    #[must_use]
    pub fn with_description(mut self, description: Text) -> Self {
        self.description = Some(description);
        self
    }

    /// The repository that accepted the commit.
    #[must_use]
    pub fn system_id(&self) -> &str {
        &self.system_id
    }

    /// When the commit happened.
    #[must_use]
    pub fn time_committed(&self) -> &DvDateTime {
        &self.time_committed
    }

    /// What kind of change it was.
    #[must_use]
    pub fn change_type(&self) -> &DvCodedText {
        &self.change_type
    }

    /// Why the change was made, if recorded.
    #[must_use]
    pub fn description(&self) -> Option<&Text> {
        self.description.as_ref()
    }

    /// Who committed it.
    #[must_use]
    pub fn committer(&self) -> &PartyProxy {
        &self.committer
    }

    /// The openEHR change-type code.
    #[must_use]
    pub fn change_type_code(&self) -> &str {
        self.change_type.defining_code().code_string()
    }

    /// Whether this audit records the creation of the object.
    #[must_use]
    pub fn is_creation(&self) -> bool {
        self.change_type_code() == terminology::audit_change_type::CREATION
    }

    /// Whether this audit records a logical deletion.
    #[must_use]
    pub fn is_deletion(&self) -> bool {
        self.change_type_code() == terminology::audit_change_type::DELETED
    }
}

/// A signature over content by a healthcare agent.
///
/// An `ATTESTATION` is an `AUDIT_DETAILS` that also says *this is right, and I
/// say so*. The `proof` is an `OpenPGP` signature; this crate carries it and does
/// **not** verify it, because verifying needs a key ring and a trust policy
/// that belong to the deployment. [`Attestation::proof`] returning `Some` is
/// therefore not evidence of anything, and the documentation says so where a
/// caller will read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attestation {
    #[serde(flatten)]
    audit: AuditDetails,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    attested_view: Option<DvMultimedia>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    proof: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    items: Vec<DvEhrUri>,
    reason: Text,
    is_pending: bool,
}

impl Attestation {
    /// Builds an attestation.
    #[must_use]
    pub fn new(audit: AuditDetails, reason: Text, is_pending: bool) -> Self {
        Self {
            audit,
            attested_view: None,
            proof: None,
            items: Vec::new(),
            reason,
            is_pending,
        }
    }

    /// Attaches the rendering the attester actually saw.
    ///
    /// This matters more than it looks: a clinician signs what was on the
    /// screen, and the screen is a template's rendering of the data, not the
    /// data. Keeping the rendering is what makes the signature meaningful
    /// years later when the template has changed.
    #[must_use]
    pub fn with_attested_view(mut self, view: DvMultimedia) -> Self {
        self.attested_view = Some(view);
        self
    }

    /// Attaches an `OpenPGP` signature.
    ///
    /// **Not verified by this crate.** See the type's documentation.
    #[must_use]
    pub fn with_proof(mut self, proof: impl Into<String>) -> Self {
        self.proof = Some(proof.into());
        self
    }

    /// Narrows the attestation to specific nodes.
    #[must_use]
    pub fn with_item(mut self, item: DvEhrUri) -> Self {
        self.items.push(item);
        self
    }

    /// The commit metadata.
    #[must_use]
    pub fn audit(&self) -> &AuditDetails {
        &self.audit
    }

    /// Why the content was attested.
    #[must_use]
    pub fn reason(&self) -> &Text {
        &self.reason
    }

    /// Whether the attestation is still outstanding.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.is_pending
    }

    /// The rendering the attester saw, if kept.
    #[must_use]
    pub fn attested_view(&self) -> Option<&DvMultimedia> {
        self.attested_view.as_ref()
    }

    /// The `OpenPGP` signature, if present. **Unverified.**
    #[must_use]
    pub fn proof(&self) -> Option<&str> {
        self.proof.as_deref()
    }

    /// The specific nodes attested to; empty means the whole object.
    #[must_use]
    pub fn items(&self) -> &[DvEhrUri] {
        &self.items
    }
}

/// One version's audit trail: the commit, plus any attestations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionHistoryItem {
    version_id: ObjectVersionId,
    audits: Vec<AuditDetails>,
}

impl RevisionHistoryItem {
    /// Builds a revision history item.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the audit list is empty (`Audits_valid`). A
    /// version with no audit is a change nobody made.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::base::ObjectVersionId;
    /// use openehr::rm::common::{AuditDetails, PartyIdentified, RevisionHistoryItem};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::audit_change_type;
    ///
    /// let version: ObjectVersionId =
    ///     "8849182c-82ad-4088-a07f-48ead4180515::example.org::1".parse()?;
    /// let created = AuditDetails::new(
    ///     "example.org",
    ///     DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///     audit_change_type::CREATION,
    ///     PartyIdentified::named("Dr A Nurse")?.into(),
    /// )?;
    ///
    /// assert!(RevisionHistoryItem::new(version.clone(), vec![created]).is_ok());
    /// assert!(RevisionHistoryItem::new(version, vec![]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(version_id: ObjectVersionId, audits: Vec<AuditDetails>) -> Result<Self, ParseError> {
        if audits.is_empty() {
            return Err(ParseError::invariant(
                "REVISION_HISTORY_ITEM",
                "Audit_valid",
            ));
        }
        Ok(Self { version_id, audits })
    }

    /// Which version this describes.
    #[must_use]
    pub fn version_id(&self) -> &ObjectVersionId {
        &self.version_id
    }

    /// The commit and attestation records.
    #[must_use]
    pub fn audits(&self) -> &[AuditDetails] {
        &self.audits
    }
}

/// The audit trail of a versioned object, **most recent last**.
///
/// # openEHR contradicts itself here, and this is the resolution
///
/// The `REVISION_HISTORY` class table says three things about the order of
/// `items`, and they do not agree:
///
/// | Where | Says |
/// | --- | --- |
/// | class *Purpose* | "The list is in most-recent-**first** order" |
/// | `items` *Meaning* | "The items in this history in most-recent-**last** order" |
/// | `most_recent_version` postcondition | `Result.is_equal(items.last.version_id.value)` |
///
/// Two of the three say most-recent-last, and one of those two is executable.
/// A postcondition is a statement a conformant implementation can be tested
/// against; a Purpose line is prose. This crate follows the postcondition, so
/// [`RevisionHistory::items`] is oldest-first and
/// [`RevisionHistory::most_recent_version`] returns the last.
///
/// Recorded rather than silently chosen, because a caller iterating this list
/// to render an audit trail will get it backwards if they trust the other
/// sentence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionHistory {
    items: Vec<RevisionHistoryItem>,
}

impl RevisionHistory {
    /// Builds a revision history.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the item list is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::base::ObjectVersionId;
    /// use openehr::rm::common::{AuditDetails, PartyIdentified, RevisionHistory, RevisionHistoryItem};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::audit_change_type;
    ///
    /// let audit = AuditDetails::new(
    ///     "example.org",
    ///     DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///     audit_change_type::CREATION,
    ///     PartyIdentified::named("Dr A Nurse")?.into(),
    /// )?;
    /// let first: ObjectVersionId = "8849182c-82ad-4088-a07f-48ead4180515::example.org::1".parse()?;
    /// let history = RevisionHistory::new(vec![RevisionHistoryItem::new(first.clone(), vec![audit])?])?;
    /// assert_eq!(history.most_recent_version(), Some(&first));
    /// // A history of nothing asserts an audit trail that is blank.
    /// assert!(RevisionHistory::new(vec![]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(items: Vec<RevisionHistoryItem>) -> Result<Self, ParseError> {
        if items.is_empty() {
            return Err(ParseError::invariant("REVISION_HISTORY", "Items_valid"));
        }
        Ok(Self { items })
    }

    /// The items, oldest first — see the type's documentation.
    #[must_use]
    pub fn items(&self) -> &[RevisionHistoryItem] {
        &self.items
    }

    /// The most recent version's identifier: the **last** item.
    ///
    /// `None` only for a history with no items, which [`RevisionHistory::new`]
    /// refuses and `validate()` reports as `Items_valid`. This returned the
    /// identifier itself, with "# Panics — Never: the constructor rejects an
    /// empty history", until `A-116`: the derived `Deserialize` writes
    /// `items` straight in, so `{"items":[]}` read cleanly and panicked here
    /// (`L10.1c`).
    #[must_use]
    pub fn most_recent_version(&self) -> Option<&ObjectVersionId> {
        self.items.last().map(RevisionHistoryItem::version_id)
    }

    /// The commit time of the most recent item.
    ///
    /// openEHR's `most_recent_version_time_committed`, whose postcondition
    /// reads `items.last.audits.first.time_committed`.
    ///
    /// `None` for a history with no items, or whose last item has no audits.
    /// Constructors refuse both and `validate()` reports both; a history read
    /// from JSON has passed neither, and indexing `audits()[0]` on one
    /// panicked (`A-116`, `L10.1c`).
    #[must_use]
    pub fn most_recent_version_time_committed(&self) -> Option<&DvDateTime> {
        self.items
            .last()?
            .audits()
            .first()
            .map(AuditDetails::time_committed)
    }
}

// ---------------------------------------------------------------------------
// Change control
// ---------------------------------------------------------------------------

/// A version of a versioned object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
#[serde(tag = "_type")]
// An IMPORTED_VERSION wraps an ORIGINAL_VERSION plus its own audit, so it is
// necessarily larger. Boxing it would add an allocation per imported version
// and change nothing a caller can observe; the size difference is inherent to
// the model rather than a modelling slip.
#[allow(clippy::large_enum_variant)]
pub enum Version<T> {
    /// A version created here.
    #[serde(rename = "ORIGINAL_VERSION")]
    Original(OriginalVersion<T>),
    /// A version received from another system, wrapped so that its original
    /// identity survives the import.
    #[serde(rename = "IMPORTED_VERSION")]
    Imported(ImportedVersion<T>),
}

impl<T> Version<T> {
    /// The version's identifier.
    #[must_use]
    pub fn uid(&self) -> &ObjectVersionId {
        match self {
            Self::Original(v) => &v.uid,
            // Delegating, per openEHR: an imported version's identity is the
            // identity it had where it was created, not a new one minted here.
            // Minting a local id would make the same clinical fact appear twice
            // when the two systems next exchange data.
            Self::Imported(v) => &v.item.uid,
        }
    }

    /// The version this one succeeds, if any.
    #[must_use]
    pub fn preceding_version_uid(&self) -> Option<&ObjectVersionId> {
        match self {
            Self::Original(v) => v.preceding_version_uid.as_ref(),
            Self::Imported(v) => v.item.preceding_version_uid.as_ref(),
        }
    }

    /// Attestations attached to this version.
    ///
    /// Empty for an imported version: an `IMPORTED_VERSION` wraps the item it
    /// received, and an attestation made elsewhere travels inside that item
    /// rather than being re-asserted here.
    #[must_use]
    pub fn attestations(&self) -> &[Attestation] {
        match self {
            Self::Original(v) => &v.attestations,
            Self::Imported(v) => &v.item.attestations,
        }
    }

    /// The versions merged into this one, empty when it is not a merge.
    #[must_use]
    pub fn other_input_version_uids(&self) -> &[ObjectVersionId] {
        match self {
            Self::Original(v) => &v.other_input_version_uids,
            Self::Imported(v) => &v.item.other_input_version_uids,
        }
    }

    /// The signature over this version, where one was supplied.
    ///
    /// Carried opaquely: this crate does not verify it (`S1.11`), because doing
    /// so needs key management that belongs to the deployment.
    ///
    /// An imported version's signature is the **importer's**, over the wrapper
    /// it created; the wrapped original keeps its own. They are different
    /// assertions by different parties, so this returns the outer one and
    /// `Version::Imported(v) => v.item().signature()` reaches the inner.
    #[must_use]
    pub fn signature(&self) -> Option<&str> {
        match self {
            Self::Original(v) => v.signature.as_deref(),
            Self::Imported(v) => v.signature.as_deref(),
        }
    }

    /// The version's content, absent for a logically deleted version.
    #[must_use]
    pub fn data(&self) -> Option<&T> {
        match self {
            Self::Original(v) => v.data.as_ref(),
            Self::Imported(v) => v.item.data.as_ref(),
        }
    }

    /// The commit metadata.
    #[must_use]
    pub fn commit_audit(&self) -> &AuditDetails {
        match self {
            Self::Original(v) => &v.commit_audit,
            Self::Imported(v) => &v.commit_audit,
        }
    }

    /// The `CONTRIBUTION` this version names as the change set it belongs to.
    ///
    /// For an imported version this is the **import's** contribution, on the
    /// wrapper; the wrapped original keeps its own.
    #[must_use]
    pub fn contribution(&self) -> &ObjectRef {
        match self {
            Self::Original(v) => &v.contribution,
            Self::Imported(v) => &v.contribution,
        }
    }

    /// The lifecycle state code.
    #[must_use]
    pub fn lifecycle_state_code(&self) -> &str {
        match self {
            Self::Original(v) => v.lifecycle_state.defining_code().code_string(),
            Self::Imported(v) => v.item.lifecycle_state.defining_code().code_string(),
        }
    }

    /// Whether this version marks the object as deleted.
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.lifecycle_state_code() == terminology::version_lifecycle_state::DELETED
    }
}

/// A version created by this system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct OriginalVersion<T> {
    uid: ObjectVersionId,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    preceding_version_uid: Option<ObjectVersionId>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    other_input_version_uids: Vec<ObjectVersionId>,
    lifecycle_state: DvCodedText,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    data: Option<T>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    attestations: Vec<Attestation>,
    commit_audit: AuditDetails,
    contribution: ObjectRef,
    /// openEHR declares `signature` on `VERSION`, so an original version
    /// inherits it as surely as an imported one does (`A-18`). It was missing
    /// here, which meant a locally created version could not be signed at all —
    /// only a version that had arrived from somewhere else.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    signature: Option<String>,
}

impl<T> OriginalVersion<T> {
    /// Attaches a signature over this version.
    ///
    /// **Carried, never verified.** Verifying it needs key management that
    /// belongs to the deployment (`S1.11`, `X11.11`), and a library that
    /// checked a signature it could not establish trust for would be asserting
    /// something it does not know.
    #[must_use]
    pub fn with_signature(mut self, signature: impl Into<String>) -> Self {
        self.signature = Some(signature.into());
        self
    }

    /// The signature over this version, if one was supplied. **Unverified.**
    #[must_use]
    pub fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    /// Builds a version.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the lifecycle state code is not in the
    /// `version_lifecycle_state` group, or if `data` is absent while the state
    /// is not `deleted`. The second rule is the one worth having: a version
    /// with no data and a `complete` state claims the content is finished and
    /// then does not supply it.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
    /// use openehr::rm::common::{AuditDetails, OriginalVersion, PartyIdentified};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::{audit_change_type, version_lifecycle_state};
    ///
    /// let audit = || -> Result<AuditDetails, Box<dyn std::error::Error>> {
    ///     Ok(AuditDetails::new(
    ///         "example.org",
    ///         DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///         audit_change_type::CREATION,
    ///         PartyIdentified::named("Dr A Nurse")?.into(),
    ///     )?)
    /// };
    /// let first: ObjectVersionId =
    ///     "8849182c-82ad-4088-a07f-48ead4180515::example.org::1".parse()?;
    /// let contribution_id: HierObjectId = "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01".parse()?;
    /// let contribution =
    ///     ObjectRef::new("local", "CONTRIBUTION", ObjectId::HierObjectId(contribution_id))?;
    /// let version = |state: &str, data: Option<String>| -> Result<_, Box<dyn std::error::Error>> {
    ///     let (uid, to) = (first.clone(), contribution.clone());
    ///     Ok(OriginalVersion::new(uid, None, state, data, audit()?, to))
    /// };
    ///
    /// assert!(version(version_lifecycle_state::COMPLETE, Some("content".into()))?.is_ok());
    /// // "Complete", and no content: refused.
    /// assert!(version(version_lifecycle_state::COMPLETE, None)?.is_err());
    /// // A deletion has no content to supply.
    /// assert!(version(version_lifecycle_state::DELETED, None)?.is_ok());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        uid: ObjectVersionId,
        preceding_version_uid: Option<ObjectVersionId>,
        lifecycle_state_code: &str,
        data: Option<T>,
        commit_audit: AuditDetails,
        contribution: ObjectRef,
    ) -> Result<Self, ParseError> {
        let lifecycle_state = terminology::version_lifecycle_state::GROUP
            .coded_text(lifecycle_state_code)
            .ok_or_else(|| ParseError::invariant("ORIGINAL_VERSION", "Lifecycle_state_valid"))?;
        if data.is_none() && lifecycle_state_code != terminology::version_lifecycle_state::DELETED {
            return Err(ParseError::invariant("ORIGINAL_VERSION", "Data_valid"));
        }
        // `VERSION.Preceding_version_uid_validity`: the first version has no
        // predecessor and every later one has exactly one. openEHR states it as
        // an exclusive or, and both halves matter — a first version naming a
        // predecessor claims a history that does not exist, and a later one
        // naming none starts a second history in the same container.
        //
        // Nothing enforced this, in the library or the store. The store refuses
        // a rootless successor only when the container already has a head, so
        // committing version 2 into an *empty* container succeeded and produced
        // a history whose first entry says it is not the first (`A-23`).
        if uid.version_tree_id().is_first() == preceding_version_uid.is_some() {
            return Err(ParseError::invariant(
                "VERSION",
                "Preceding_version_uid_validity",
            ));
        }
        Ok(Self {
            uid,
            preceding_version_uid,
            other_input_version_uids: Vec::new(),
            signature: None,
            lifecycle_state,
            data,
            attestations: Vec::new(),
            commit_audit,
            contribution,
        })
    }

    /// Adds an attestation.
    #[must_use]
    pub fn with_attestation(mut self, attestation: Attestation) -> Self {
        self.attestations.push(attestation);
        self
    }

    /// Records the other versions merged into this one.
    #[must_use]
    pub fn with_other_input_version_uid(mut self, uid: ObjectVersionId) -> Self {
        self.other_input_version_uids.push(uid);
        self
    }

    /// The version's identifier.
    #[must_use]
    pub fn uid(&self) -> &ObjectVersionId {
        &self.uid
    }

    /// The content.
    #[must_use]
    pub fn data(&self) -> Option<&T> {
        self.data.as_ref()
    }

    /// The commit metadata.
    #[must_use]
    pub fn commit_audit(&self) -> &AuditDetails {
        &self.commit_audit
    }

    /// The contribution this version was committed in.
    #[must_use]
    pub fn contribution(&self) -> &ObjectRef {
        &self.contribution
    }

    /// The attestations over this version.
    #[must_use]
    pub fn attestations(&self) -> &[Attestation] {
        &self.attestations
    }

    /// Whether this version was produced by merging others.
    #[must_use]
    pub fn is_merged(&self) -> bool {
        !self.other_input_version_uids.is_empty()
    }
}

/// A version received from another system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct ImportedVersion<T> {
    item: OriginalVersion<T>,
    commit_audit: AuditDetails,
    contribution: ObjectRef,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    signature: Option<String>,
}

impl<T> ImportedVersion<T> {
    /// Wraps an original version for import.
    ///
    /// The wrapping is the point: the import gets its own audit — who imported
    /// it, into which system, when — while the wrapped version keeps the
    /// original's audit and identifier. Flattening the two would leave no way
    /// to tell an authored record from a received one.
    #[must_use]
    pub fn new(
        item: OriginalVersion<T>,
        commit_audit: AuditDetails,
        contribution: ObjectRef,
    ) -> Self {
        Self {
            item,
            commit_audit,
            contribution,
            signature: None,
        }
    }

    /// The wrapped version, as it was where it was created.
    #[must_use]
    pub fn item(&self) -> &OriginalVersion<T> {
        &self.item
    }

    /// The audit of the import itself.
    #[must_use]
    pub fn commit_audit(&self) -> &AuditDetails {
        &self.commit_audit
    }
}

impl<T> From<OriginalVersion<T>> for Version<T> {
    fn from(v: OriginalVersion<T>) -> Self {
        Self::Original(v)
    }
}

impl<T> From<ImportedVersion<T>> for Version<T> {
    fn from(v: ImportedVersion<T>) -> Self {
        Self::Imported(v)
    }
}

/// Why a commit to a [`VersionedObject`] was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CommitError {
    /// The version's `uid` names a different versioned object.
    #[error("version belongs to a different versioned object")]
    WrongObject,

    /// A version with this identifier is already in the history.
    #[error("a version with this id already exists")]
    DuplicateVersion,

    /// The first version of an object must not claim a predecessor, and every
    /// later version must.
    #[error("preceding_version_uid is absent on a successor, or present on the first version")]
    PrecedingVersionMismatch,

    /// The claimed predecessor is not the current latest version.
    ///
    /// This is the concurrent-write case: two clients read version 3 and both
    /// commit version 4. openEHR's answer is a branch, not a silent overwrite,
    /// so this refusal is the point at which a caller must decide.
    #[error("preceding version is not the current latest (concurrent modification)")]
    NotLatest,

    /// The version's tree position does not sort after the latest version's.
    ///
    /// Raised by a persistent store, which finds the latest version by tree
    /// position: an append that sorted behind its predecessor would be
    /// accepted and never be the head (`db:H5.8`, `db:D-38`).
    /// [`VersionedObject`] keeps versions in commit order and does not raise it.
    #[error("version tree position does not follow the latest version")]
    NotAfterLatest,
}

/// A version's place in the tree; a trunk version has zero for both branch
/// numbers.
fn tree_position(uid: &ObjectVersionId) -> (u32, u32, u32) {
    let tree = uid.version_tree_id();
    (
        tree.trunk_version(),
        tree.branch_number().unwrap_or(0),
        tree.branch_version().unwrap_or(0),
    )
}

/// The container for all versions of one logical object.
///
/// ```
/// use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
/// use openehr::rm::common::{AuditDetails, OriginalVersion, PartyIdentified, VersionedObject};
/// use openehr::rm::data_types::DvDateTime;
/// use openehr::terminology::{audit_change_type, version_lifecycle_state};
///
/// let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
/// let owner = ObjectRef::new("local", "EHR", ObjectId::HierObjectId(uid.clone())).unwrap();
/// let mut vo: VersionedObject<String> =
///     VersionedObject::new(uid, owner.clone(), DvDateTime::new("2026-07-31T09:00:00Z").unwrap());
///
/// let audit = AuditDetails::new(
///     "ehr1.example.org",
///     DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
///     audit_change_type::CREATION,
///     PartyIdentified::named("Dr A Nurse").unwrap().into(),
/// ).unwrap();
///
/// let v1 = OriginalVersion::new(
///     "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1".parse().unwrap(),
///     None,
///     version_lifecycle_state::COMPLETE,
///     Some("first".to_string()),
///     audit.clone(),
///     owner.clone(),
/// ).unwrap();
/// vo.commit(v1.into()).unwrap();
/// assert_eq!(vo.version_count(), 1);
///
/// // A second version claiming no predecessor would make the history two
/// // roots, neither wrong on its face. It is now refused one step earlier: the
/// // version cannot be built at all (`VERSION.Preceding_version_uid_validity`).
/// assert!(OriginalVersion::new(
///     "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::2".parse().unwrap(),
///     None,
///     version_lifecycle_state::COMPLETE,
///     Some("second".to_string()),
///     audit.clone(),
///     owner.clone(),
/// ).is_err());
///
/// // `CommitError::PrecedingVersionMismatch` still exists, because a version
/// // that arrived as JSON never went through the constructor — deserialization
/// // is lenient by design (`J9.9`). It is reached by naming a predecessor that
/// // is not the current head.
/// let stale = OriginalVersion::new(
///     "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::3".parse().unwrap(),
///     Some("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::2".parse().unwrap()),
///     version_lifecycle_state::COMPLETE,
///     Some("third".to_string()),
///     audit,
///     owner,
/// ).unwrap();
/// assert!(vo.commit(stale.into()).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct VersionedObject<T> {
    uid: HierObjectId,
    owner_id: ObjectRef,
    time_created: DvDateTime,
    #[serde(skip_serializing_if = "Vec::is_empty", default = "Vec::new")]
    versions: Vec<Version<T>>,
}

impl<T> VersionedObject<T> {
    /// Builds an empty versioned object.
    #[must_use]
    pub fn new(uid: HierObjectId, owner_id: ObjectRef, time_created: DvDateTime) -> Self {
        Self {
            uid,
            owner_id,
            time_created,
            versions: Vec::new(),
        }
    }

    /// The object's identifier.
    #[must_use]
    pub fn uid(&self) -> &HierObjectId {
        &self.uid
    }

    /// The EHR or repository that owns it.
    #[must_use]
    pub fn owner_id(&self) -> &ObjectRef {
        &self.owner_id
    }

    /// When the object was created.
    #[must_use]
    pub fn time_created(&self) -> &DvDateTime {
        &self.time_created
    }

    /// Every version, oldest first.
    #[must_use]
    pub fn all_versions(&self) -> &[Version<T>] {
        &self.versions
    }

    /// How many versions the object has.
    #[must_use]
    pub fn version_count(&self) -> usize {
        self.versions.len()
    }

    /// The most recently committed version.
    #[must_use]
    pub fn latest_version(&self) -> Option<&Version<T>> {
        self.versions.last()
    }

    /// The version with the given identifier.
    #[must_use]
    pub fn version_with_id(&self, uid: &ObjectVersionId) -> Option<&Version<T>> {
        self.versions.iter().find(|v| v.uid() == uid)
    }

    /// Whether the object has a version with the given identifier.
    #[must_use]
    pub fn has_version_id(&self, uid: &ObjectVersionId) -> bool {
        self.version_with_id(uid).is_some()
    }

    /// The version that was current at a given time.
    ///
    /// Returns the version with the greatest `time_committed` at or before
    /// `time`, whatever order the versions were committed in; among equal
    /// instants, the later tree position (trunk, then branch). A store answers
    /// the same way (`db:H5.13`).  Returns `None` if the object had no version yet — which is a
    /// different answer from "the object was empty", and the caller needs the
    /// difference to answer "what did the clinician see at 09:15?".
    ///
    /// Versions whose commit time is not comparable with `time` are skipped
    /// rather than assumed to be before it: one carries a UTC offset and the
    /// other does not, or a commit time of `09:00Z` is asked about at
    /// `09:00:30Z`. Among those that qualify, a partial commit time counts from
    /// the earliest instant it can mean. See [`crate::base::iso8601`].
    #[must_use]
    pub fn version_at_time(&self, time: &DvDateTime) -> Option<&Version<T>> {
        self.versions
            .iter()
            .filter(|v| {
                matches!(
                    v.commit_audit().time_committed().semantic_cmp(time),
                    Some(core::cmp::Ordering::Less | core::cmp::Ordering::Equal)
                )
            })
            .max_by(|a, b| {
                // Both qualify, so one must be chosen even where their own
                // order is open (`V8.6`, `lib:A-166`).
                a.commit_audit()
                    .time_committed()
                    .value()
                    .earliest_cmp(b.commit_audit().time_committed().value())
                    .unwrap_or(core::cmp::Ordering::Equal)
                    .then_with(|| tree_position(a.uid()).cmp(&tree_position(b.uid())))
            })
    }

    /// Whether the object had any version at a given time.
    #[must_use]
    pub fn has_version_at_time(&self, time: &DvDateTime) -> bool {
        self.version_at_time(time).is_some()
    }

    /// Appends a version, checking that it belongs to this history.
    ///
    /// # Errors
    ///
    /// See [`CommitError`]. Each variant is a history that would read back and
    /// not connect.
    ///
    /// # Examples
    ///
    /// Two clients read version 1 and both save a successor. The second is
    /// refused rather than silently replacing the first:
    ///
    /// ```
    /// use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
    /// use openehr::rm::common::{
    ///     AuditDetails, CommitError, OriginalVersion, PartyIdentified, VersionedObject,
    /// };
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::{audit_change_type, version_lifecycle_state};
    ///
    /// const OBJECT: &str = "8849182c-82ad-4088-a07f-48ead4180515";
    /// let id = |n: u32| -> Result<ObjectVersionId, Box<dyn std::error::Error>> {
    ///     Ok(format!("{OBJECT}::example.org::{n}").parse()?)
    /// };
    /// let reference = |kind: &str| -> Result<ObjectRef, Box<dyn std::error::Error>> {
    ///     let uid: HierObjectId = "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01".parse()?;
    ///     Ok(ObjectRef::new("local", kind, ObjectId::HierObjectId(uid))?)
    /// };
    /// let version = |n: u32, after: Option<u32>| -> Result<_, Box<dyn std::error::Error>> {
    ///     let audit = AuditDetails::new(
    ///         "example.org",
    ///         DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///         audit_change_type::CREATION,
    ///         PartyIdentified::named("Dr A Nurse")?.into(),
    ///     )?;
    ///     let preceding = after.map(id).transpose()?;
    ///     let state = version_lifecycle_state::COMPLETE;
    ///     let data = Some(format!("revision {n}"));
    ///     let contribution = reference("CONTRIBUTION")?;
    ///     Ok(OriginalVersion::new(id(n)?, preceding, state, data, audit, contribution)?.into())
    /// };
    ///
    /// let mut history = VersionedObject::new(
    ///     OBJECT.parse()?,
    ///     reference("EHR")?,
    ///     DvDateTime::new("2024-05-17T09:00:00Z")?,
    /// );
    /// history.commit(version(1, None)?)?;
    /// history.commit(version(2, Some(1))?)?;
    /// // Also written after reading version 1, but version 2 is now the latest.
    /// assert_eq!(history.commit(version(3, Some(1))?), Err(CommitError::NotLatest));
    /// assert_eq!(history.commit(version(2, Some(1))?), Err(CommitError::DuplicateVersion));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn commit(&mut self, version: Version<T>) -> Result<(), CommitError> {
        if version.uid().object_id() != self.uid.root() {
            return Err(CommitError::WrongObject);
        }
        if self.has_version_id(version.uid()) {
            return Err(CommitError::DuplicateVersion);
        }
        match (self.latest_version(), version.preceding_version_uid()) {
            (None, None) => {}
            (None, Some(_)) | (Some(_), None) => {
                return Err(CommitError::PrecedingVersionMismatch);
            }
            (Some(latest), Some(preceding)) => {
                if latest.uid() != preceding {
                    return Err(CommitError::NotLatest);
                }
            }
        }
        self.versions.push(version);
        Ok(())
    }

    /// The object's audit trail, oldest first (see [`RevisionHistory`]).
    ///
    /// Returns `None` for an object with no versions: [`RevisionHistory`]
    /// refuses to be empty, and an empty history object would assert that the
    /// audit trail exists and is blank.
    #[must_use]
    pub fn revision_history(&self) -> Option<RevisionHistory> {
        let items: Vec<RevisionHistoryItem> = self
            .versions
            .iter()
            .filter_map(|v| {
                RevisionHistoryItem::new(v.uid().clone(), vec![v.commit_audit().clone()]).ok()
            })
            .collect();
        RevisionHistory::new(items).ok()
    }
}

/// A set of versions committed together as one change.
///
/// The unit a user recognises: "I saved the consultation" is one contribution
/// and five compositions. openEHR restricts a contribution's own change type to
/// three of the nine codes, and this type enforces that.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    uid: HierObjectId,
    /// `OBJECT_REF`s, as the RM types them, not bare version ids. Holding
    /// only the id read a canonical contribution as an error and would have
    /// dropped each reference's namespace and type on the way back out
    /// (`lib:A-103`, `lib:V8.16a`).
    versions: Vec<ObjectRef>,
    audit: AuditDetails,
}

impl Contribution {
    /// The change types a `CONTRIBUTION.audit` may carry.
    pub const PERMITTED_CHANGE_TYPES: [&'static str; 3] = [
        terminology::audit_change_type::CREATION,
        terminology::audit_change_type::AMENDMENT,
        terminology::audit_change_type::DELETED,
    ];

    /// Builds a contribution from references to the versions it committed.
    ///
    /// Each reference is kept as given: its namespace, type and identifier
    /// are what a serialized contribution writes back. Most callers want
    /// [`Contribution::from_version_ids`], which makes the local references.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the version list is empty (`Versions_valid`)
    /// or if the audit's change type is not one of
    /// [`Contribution::PERMITTED_CHANGE_TYPES`].
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
    /// use openehr::rm::common::{AuditDetails, Contribution, PartyIdentified};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::audit_change_type;
    ///
    /// let audit = |change: &str| -> Result<AuditDetails, Box<dyn std::error::Error>> {
    ///     Ok(AuditDetails::new(
    ///         "example.org",
    ///         DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///         change,
    ///         PartyIdentified::named("Dr A Nurse")?.into(),
    ///     )?)
    /// };
    /// let uid: HierObjectId = "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01".parse()?;
    /// let id: ObjectVersionId =
    ///     "8849182c-82ad-4088-a07f-48ead4180515::example.org::1".parse()?;
    /// let saved = ObjectRef::new("local", "COMPOSITION", ObjectId::ObjectVersionId(id))?;
    ///
    /// let creation = audit(audit_change_type::CREATION)?;
    /// let made = Contribution::new(uid.clone(), vec![saved.clone()], creation.clone())?;
    /// assert_eq!(made.versions()[0].type_name(), "COMPOSITION");
    /// // A contribution that saves nothing.
    /// assert!(Contribution::new(uid.clone(), vec![], creation).is_err());
    /// // A version may be a modification; a contribution may not.
    /// let modification = audit(audit_change_type::MODIFICATION)?;
    /// assert!(Contribution::new(uid, vec![saved], modification).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        uid: HierObjectId,
        versions: Vec<ObjectRef>,
        audit: AuditDetails,
    ) -> Result<Self, ParseError> {
        if versions.is_empty() {
            return Err(ParseError::invariant("CONTRIBUTION", "Versions_valid"));
        }
        if !Self::PERMITTED_CHANGE_TYPES.contains(&audit.change_type_code()) {
            return Err(ParseError::invariant(
                "CONTRIBUTION",
                "Audit_change_type_valid",
            ));
        }
        Ok(Self {
            uid,
            versions,
            audit,
        })
    }

    /// The contribution's identifier.
    #[must_use]
    pub fn uid(&self) -> &HierObjectId {
        &self.uid
    }

    /// Builds a contribution naming each committed version by its id, as a
    /// reference in namespace `local` of type `VERSION` — the form an
    /// openEHR server writes for its own versions.
    ///
    /// # Errors
    ///
    /// As [`Contribution::new`]: an empty list or a change type a
    /// contribution may not carry.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::base::{HierObjectId, ObjectId, ObjectVersionId};
    /// use openehr::rm::common::{AuditDetails, Contribution, PartyIdentified};
    /// use openehr::rm::data_types::DvDateTime;
    /// use openehr::terminology::audit_change_type;
    ///
    /// let audit = AuditDetails::new(
    ///     "example.org",
    ///     DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///     audit_change_type::CREATION,
    ///     PartyIdentified::named("Dr A Nurse")?.into(),
    /// )?;
    /// let id: ObjectVersionId = "8849182c-82ad-4088-a07f-48ead4180515::example.org::1".parse()?;
    /// let contribution = Contribution::from_version_ids(
    ///     "0d6e2a2c-5a54-4d6b-9a0e-6c1f4b8d9e01".parse::<HierObjectId>()?,
    ///     vec![id.clone()],
    ///     audit,
    /// )?;
    /// let saved = &contribution.versions()[0];
    /// assert_eq!((saved.namespace(), saved.type_name()), ("local", "VERSION"));
    /// assert_eq!(saved.id(), &ObjectId::ObjectVersionId(id));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_version_ids(
        uid: HierObjectId,
        versions: Vec<ObjectVersionId>,
        audit: AuditDetails,
    ) -> Result<Self, ParseError> {
        let versions = versions
            .into_iter()
            .map(|id| ObjectRef::local("VERSION", ObjectId::ObjectVersionId(id)))
            .collect();
        Self::new(uid, versions, audit)
    }

    /// References to the versions committed in this change.
    #[must_use]
    pub fn versions(&self) -> &[ObjectRef] {
        &self.versions
    }

    /// The change's audit metadata.
    #[must_use]
    pub fn audit(&self) -> &AuditDetails {
        &self.audit
    }
}

/// A tag on a versioned object, or on a node within one: `ITEM_TAG`
/// (RM 1.1.0, `lib:V8.20`).
///
/// A key, an optional value, the object tagged, an optional path into it,
/// and the container that owns the tag. openEHR keeps tags beside the data
/// rather than in it, so tagging never creates a version.
///
/// ```
/// use openehr::base::{HierObjectId, ObjectId, ObjectRef, UidBasedId};
/// use openehr::rm::common::ItemTag;
///
/// let ehr: HierObjectId = "6ba7b810-9dad-11d1-80b4-00c04fd430c8".parse()?;
/// let target: UidBasedId = "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::ehr1.example.org::1".parse()?;
/// let owner = ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr))?;
///
/// let tag = ItemTag::new("review", target.clone(), owner.clone())?
///     .with_value("pending")?
///     .with_target_path("/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]")?;
/// assert_eq!((tag.key(), tag.value()), ("review", Some("pending")));
///
/// // A tag with no key names nothing (`Inv_key_valid`), and an empty value or
/// // path is a second spelling of "none".
/// assert!(ItemTag::new("", target.clone(), owner.clone()).is_err());
/// assert!(ItemTag::new("review", target.clone(), owner.clone())?.with_value("").is_err());
/// assert!(ItemTag::new("review", target, owner)?.with_target_path("").is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemTag {
    key: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    value: Option<String>,
    target: UidBasedId,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    target_path: Option<String>,
    owner_id: ObjectRef,
}

impl ItemTag {
    /// Builds a tag with a key and no value.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the key is empty (`Inv_key_valid`).
    pub fn new(
        key: impl Into<String>,
        target: UidBasedId,
        owner_id: ObjectRef,
    ) -> Result<Self, ParseError> {
        let key = key.into();
        if key.is_empty() {
            return Err(ParseError::invariant("ITEM_TAG", "Inv_key_valid"));
        }
        Ok(Self {
            key,
            value: None,
            target,
            target_path: None,
            owner_id,
        })
    }

    /// Gives the tag a value.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the value is empty (`Inv_value_valid`): omit it
    /// for a tag that is only a key.
    pub fn with_value(mut self, value: impl Into<String>) -> Result<Self, ParseError> {
        let value = value.into();
        if value.is_empty() {
            return Err(ParseError::invariant("ITEM_TAG", "Inv_value_valid"));
        }
        self.value = Some(value);
        Ok(self)
    }

    /// Narrows the tag to a node within the target.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the path is empty: omit it to tag the whole
    /// target, as `LOCATABLE_REF.path` does (`I2.24`).
    pub fn with_target_path(mut self, path: impl Into<String>) -> Result<Self, ParseError> {
        let path = path.into();
        if path.is_empty() {
            return Err(ParseError::new(
                "ITEM_TAG",
                "empty target_path (omit it to tag the whole target)",
                "",
            ));
        }
        self.target_path = Some(path);
        Ok(self)
    }

    /// The tag's key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The tag's value, if it has one.
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// The versioned object or version tagged.
    #[must_use]
    pub fn target(&self) -> &UidBasedId {
        &self.target
    }

    /// The node within the target, or `None` for the whole of it.
    #[must_use]
    pub fn target_path(&self) -> Option<&str> {
        self.target_path.as_deref()
    }

    /// The container that owns the tag.
    #[must_use]
    pub fn owner_id(&self) -> &ObjectRef {
        &self.owner_id
    }
}

/// A time-bounded validity period, used across the demographic model.
pub type DateValidity = Interval<DvDate>;

/// A reference to a node inside a version, re-exported here because
/// [`Attestation`] and the demographic model both point at one.
pub type NodeRef = LocatableRef;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::base::{HierObjectId, ObjectId};
    use crate::rm::data_types::DvText;

    /// Every constructor names the invariant it refuses on, and a party read
    /// as related without its relationship is a missing field, not a guess.
    #[test]
    fn constructors_and_decoders_refuse_what_they_cannot_hold() {
        fn named<T>(r: Result<T, ParseError>) -> String {
            r.err().map_or_else(String::new, |e| e.to_string())
        }
        let id = |v: u32| -> ObjectVersionId {
            format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{v}")
                .parse()
                .unwrap()
        };
        assert!(
            named(Archetyped::new("openEHR-EHR-OBSERVATION.x.v1", "")).contains("Rm_version_valid")
        );
        assert!(
            named(LocatableAttrs::new(DvText::new("n").unwrap().into(), ""))
                .contains("Archetype_node_id_valid")
        );
        assert!(named(RevisionHistoryItem::new(id(1), Vec::new())).contains("Audit_valid"));
        assert!(
            named(AuditDetails::new(
                "ehr1.example.org",
                DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                "no-such-code",
                PartyIdentified::named("Dr A Nurse").unwrap().into(),
            ))
            .contains("Change_type_valid")
        );
        let (_, owner) = versioned();
        assert!(
            named(OriginalVersion::new(
                id(1),
                None,
                "no-such-state",
                Some("x".to_string()),
                audit(terminology::audit_change_type::CREATION),
                owner,
            ))
            .contains("Lifecycle_state_valid")
        );
        let related = serde_json::from_str::<PartyProxy>(r#"{"_type":"PARTY_RELATED","name":"A"}"#);
        assert!(related.unwrap_err().to_string().contains("relationship"));
        let uid = HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8").unwrap();
        let c = Contribution::from_version_ids(
            uid.clone(),
            vec![id(1)],
            audit(terminology::audit_change_type::CREATION),
        )
        .unwrap();
        assert_eq!(c.uid(), &uid);
    }

    /// `V8.20`: each `ITEM_TAG` builder accepts and refuses as documented,
    /// naming openEHR's invariant where it has one.
    #[test]
    fn an_item_tag_builds_and_refuses_as_documented() {
        let target: UidBasedId = "87284370-2d4b-4e3d-a3f3-f303d2f4f34b".parse().unwrap();
        let owner = ObjectRef::new(
            "local",
            "EHR",
            ObjectId::HierObjectId(
                HierObjectId::from_uid_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap(),
            ),
        )
        .unwrap();
        let tag = || ItemTag::new("review", target.clone(), owner.clone()).unwrap();
        let full = tag()
            .with_value("pending")
            .unwrap()
            .with_target_path("/content")
            .unwrap();
        assert_eq!(
            (full.key(), full.value(), full.target_path()),
            ("review", Some("pending"), Some("/content"))
        );
        assert_eq!(full.target(), &target);
        assert_eq!(full.owner_id(), &owner);

        let error = |r: Result<ItemTag, ParseError>| r.unwrap_err().to_string();
        assert!(error(ItemTag::new("", target.clone(), owner.clone())).contains("Inv_key_valid"));
        assert!(error(tag().with_value("")).contains("Inv_value_valid"));
        assert!(error(tag().with_target_path("")).contains("target_path"));
    }

    fn audit(code: &str) -> AuditDetails {
        AuditDetails::new(
            "ehr1.example.org",
            DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
            code,
            PartyIdentified::named("Dr A Nurse").unwrap().into(),
        )
        .unwrap()
    }

    /// An imported version answers every `Version` accessor from the wrapped
    /// item or its own import audit, never from a default; and the
    /// remaining plain accessors report what they were built with.
    #[test]
    fn imported_versions_links_and_related_parties_report_what_they_hold() {
        let (mut vo, owner) = versioned();
        let original = version(1, None, &owner, terminology::audit_change_type::CREATION);
        let Version::Original(inner) = original.clone() else {
            unreachable!("version() builds an original")
        };
        let import_audit = audit(terminology::audit_change_type::CREATION);
        let import_contribution = ObjectRef::new(
            "local",
            "CONTRIBUTION",
            ObjectId::HierObjectId(
                HierObjectId::from_uid_str("66666666-7777-8888-9999-000000000001").unwrap(),
            ),
        )
        .unwrap();
        let imported: Version<String> =
            ImportedVersion::new(inner, import_audit.clone(), import_contribution.clone()).into();
        assert_eq!(imported.uid(), original.uid());
        assert_eq!(imported.preceding_version_uid(), None);
        assert_eq!(imported.attestations(), original.attestations());
        assert_eq!(
            imported.other_input_version_uids(),
            original.other_input_version_uids()
        );
        assert_eq!(imported.signature(), None);
        assert_eq!(imported.data(), original.data());
        assert_eq!(imported.commit_audit(), &import_audit);
        // The wrapper's contribution and the original's own, which differ.
        assert_eq!(imported.contribution(), &import_contribution);
        assert_eq!(original.contribution(), &owner);
        assert_eq!(
            imported.lifecycle_state_code(),
            original.lifecycle_state_code()
        );
        assert!(!imported.is_deleted());
        vo.commit(imported).unwrap();
        assert_eq!(vo.owner_id(), &owner);
        assert_eq!(vo.time_created().as_str(), "2026-07-31T09:00:00Z");

        let link = Link::new(
            DvText::new("meaning").unwrap().into(),
            DvText::new("issue").unwrap().into(),
            DvEhrUri::new("ehr://example.org/records/1").unwrap(),
        );
        assert_eq!(link.meaning().value(), "meaning");
        assert_eq!(link.link_type().value(), "issue");

        let related: PartyProxy = PartyRelated::new(
            PartyIdentified::named("A Mother").unwrap(),
            terminology::subject_relationship::MOTHER,
        )
        .unwrap()
        .into();
        assert_eq!(related.external_ref(), None);
        assert!(related.identifiers().is_empty());
        assert_eq!(related.name(), Some("A Mother"));
    }

    fn versioned() -> (VersionedObject<String>, ObjectRef) {
        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let owner = ObjectRef::new("local", "EHR", ObjectId::HierObjectId(uid.clone())).unwrap();
        (
            VersionedObject::new(
                uid,
                owner.clone(),
                DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            ),
            owner,
        )
    }

    fn version(n: u32, preceding: Option<u32>, owner: &ObjectRef, code: &str) -> Version<String> {
        let id = |v: u32| -> ObjectVersionId {
            format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{v}")
                .parse()
                .unwrap()
        };
        OriginalVersion::new(
            id(n),
            preceding.map(id),
            terminology::version_lifecycle_state::COMPLETE,
            Some(format!("content {n}")),
            audit(code),
            owner.clone(),
        )
        .unwrap()
        .into()
    }

    #[test]
    fn a_well_formed_history_commits() {
        let (mut vo, owner) = versioned();
        vo.commit(version(
            1,
            None,
            &owner,
            terminology::audit_change_type::CREATION,
        ))
        .unwrap();
        vo.commit(version(
            2,
            Some(1),
            &owner,
            terminology::audit_change_type::AMENDMENT,
        ))
        .unwrap();
        assert_eq!(vo.version_count(), 2);
        assert_eq!(
            vo.latest_version()
                .unwrap()
                .uid()
                .version_tree_id()
                .trunk_version(),
            2
        );
    }

    #[test]
    fn concurrent_writes_are_refused_rather_than_silently_ordered() {
        let (mut vo, owner) = versioned();
        vo.commit(version(
            1,
            None,
            &owner,
            terminology::audit_change_type::CREATION,
        ))
        .unwrap();
        vo.commit(version(
            2,
            Some(1),
            &owner,
            terminology::audit_change_type::AMENDMENT,
        ))
        .unwrap();
        // Two clients both read version 1 and both write version 3 against it.
        let stale = version(
            3,
            Some(1),
            &owner,
            terminology::audit_change_type::AMENDMENT,
        );
        assert_eq!(vo.commit(stale), Err(CommitError::NotLatest));
    }

    #[test]
    fn a_version_of_another_object_is_refused() {
        let (mut vo, owner) = versioned();
        let foreign = OriginalVersion::new(
            "11111111-2222-3333-4444-555555555555::ehr1.example.org::1"
                .parse()
                .unwrap(),
            None,
            terminology::version_lifecycle_state::COMPLETE,
            Some("x".to_string()),
            audit(terminology::audit_change_type::CREATION),
            owner,
        )
        .unwrap();
        assert_eq!(vo.commit(foreign.into()), Err(CommitError::WrongObject));
    }

    #[test]
    fn a_duplicate_version_id_is_refused() {
        let (mut vo, owner) = versioned();
        vo.commit(version(
            1,
            None,
            &owner,
            terminology::audit_change_type::CREATION,
        ))
        .unwrap();
        assert_eq!(
            vo.commit(version(
                1,
                None,
                &owner,
                terminology::audit_change_type::CREATION
            )),
            Err(CommitError::DuplicateVersion)
        );
    }

    #[test]
    fn a_deleted_version_may_have_no_data_and_others_may_not() {
        let (_, owner) = versioned();
        let id: ObjectVersionId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::2"
            .parse()
            .unwrap();
        // Version 2, so it names version 1. This test built it with no
        // predecessor until `Preceding_version_uid_validity` was enforced, and
        // the fixture was itself an instance of the state the invariant
        // forbids — which is how `A-23` came to be believable: the impossible
        // version was easy enough to construct that a test did it by accident.
        let preceding: ObjectVersionId =
            "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1"
                .parse()
                .unwrap();
        assert!(
            OriginalVersion::<String>::new(
                id.clone(),
                Some(preceding.clone()),
                terminology::version_lifecycle_state::DELETED,
                None,
                audit(terminology::audit_change_type::DELETED),
                owner.clone(),
            )
            .is_ok()
        );
        assert!(
            OriginalVersion::<String>::new(
                id,
                Some(preceding),
                terminology::version_lifecycle_state::COMPLETE,
                None,
                audit(terminology::audit_change_type::CREATION),
                owner,
            )
            .is_err()
        );
    }

    #[test]
    fn a_version_number_and_its_predecessor_must_agree() {
        let (_, owner) = versioned();
        let first: ObjectVersionId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1"
            .parse()
            .unwrap();
        let second: ObjectVersionId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::2"
            .parse()
            .unwrap();
        let build = |uid: ObjectVersionId, preceding: Option<ObjectVersionId>| {
            OriginalVersion::new(
                uid,
                preceding,
                terminology::version_lifecycle_state::COMPLETE,
                Some("content".to_owned()),
                audit(terminology::audit_change_type::CREATION),
                owner.clone(),
            )
        };

        // The two legal shapes.
        assert!(build(first.clone(), None).is_ok());
        assert!(build(second.clone(), Some(first.clone())).is_ok());

        // A first version claiming a history that does not exist.
        assert_eq!(
            build(first, Some(second.clone())).unwrap_err().to_string(),
            ParseError::invariant("VERSION", "Preceding_version_uid_validity").to_string()
        );
        // A successor starting a second history in the same container. The
        // store refuses this only once the container has a head, so committing
        // it into an empty one succeeded (`A-23`).
        assert_eq!(
            build(second, None).unwrap_err().to_string(),
            ParseError::invariant("VERSION", "Preceding_version_uid_validity").to_string()
        );
    }

    #[test]
    fn contribution_change_types_are_restricted() {
        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let vs: Vec<ObjectVersionId> = vec![
            "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::s.example::1"
                .parse()
                .unwrap(),
        ];
        assert!(
            Contribution::from_version_ids(
                uid.clone(),
                vs.clone(),
                audit(terminology::audit_change_type::CREATION)
            )
            .is_ok()
        );
        // `synthesis` is a valid AUDIT_DETAILS change type and not a valid
        // CONTRIBUTION one.
        assert!(
            Contribution::from_version_ids(
                uid.clone(),
                vs,
                audit(terminology::audit_change_type::SYNTHESIS)
            )
            .is_err()
        );
        assert!(
            Contribution::from_version_ids(
                uid,
                Vec::new(),
                audit(terminology::audit_change_type::CREATION)
            )
            .is_err()
        );
    }

    #[test]
    fn party_proxy_infers_its_class_without_a_type_tag() {
        let related: PartyProxy = serde_json::from_str(
            r#"{"name":"Jane","relationship":{"value":"mother","defining_code":{"terminology_id":{"value":"openehr"},"code_string":"10"}}}"#,
        )
        .unwrap();
        assert_eq!(related.type_name(), "PARTY_RELATED");
        assert!(!related.is_subject());

        let identified: PartyProxy = serde_json::from_str(r#"{"name":"Dr A Nurse"}"#).unwrap();
        assert_eq!(identified.type_name(), "PARTY_IDENTIFIED");

        let subject: PartyProxy = serde_json::from_str("{}").unwrap();
        assert_eq!(subject.type_name(), "PARTY_SELF");
        assert!(subject.is_subject());
    }

    #[test]
    fn a_self_related_party_counts_as_the_subject() {
        // The trap: code that checks only for PARTY_SELF treats an entry whose
        // subject is PARTY_RELATED(0|self|) as being about somebody else.
        let self_related = PartyRelated::new(
            PartyIdentified::named("The patient").unwrap(),
            terminology::subject_relationship::SELF,
        )
        .unwrap();
        assert!(PartyProxy::Related(self_related).is_subject());
    }

    #[test]
    fn version_at_time_takes_the_greatest_instant_not_the_last_committed() {
        // `lib:A-89`: version 2 is backdated to before version 1.
        let owner = versioned().1;
        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let mut vo: VersionedObject<String> = VersionedObject::new(
            uid,
            owner.clone(),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
        );
        let id = |n: u32| -> ObjectVersionId {
            format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{n}")
                .parse()
                .unwrap()
        };
        for (n, at) in [(1, "2026-07-31T09:10:00Z"), (2, "2026-07-31T09:05:00Z")] {
            let audit = AuditDetails::new(
                "ehr1.example.org",
                DvDateTime::new(at).unwrap(),
                terminology::audit_change_type::CREATION,
                PartyIdentified::named("Dr A Nurse").unwrap().into(),
            )
            .unwrap();
            let version = OriginalVersion::new(
                id(n),
                (n > 1).then(|| id(n - 1)),
                terminology::version_lifecycle_state::COMPLETE,
                Some("content".to_owned()),
                audit,
                owner.clone(),
            )
            .unwrap();
            vo.commit(version.into()).unwrap();
        }
        let at = |t: &str| {
            vo.version_at_time(&DvDateTime::new(t).unwrap())
                .map(|v| v.uid().clone())
        };
        assert_eq!(at("2026-07-31T09:15:00Z"), Some(id(1)));
        assert_eq!(at("2026-07-31T09:07:00Z"), Some(id(2)));
        assert_eq!(at("2026-07-31T09:00:00Z"), None);
    }

    #[test]
    fn version_at_time_breaks_an_equal_instant_by_tree_position() {
        // `lib:A-89`: the later tree position wins, not the later commit, so a
        // branch committed last does not displace a later trunk version.
        let latest = |trees: &[&str]| {
            let (mut vo, owner) = versioned();
            let id = |tree: &str| -> ObjectVersionId {
                format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{tree}")
                    .parse()
                    .unwrap()
            };
            for (n, tree) in trees.iter().enumerate() {
                let version = OriginalVersion::new(
                    id(tree),
                    n.checked_sub(1).map(|p| id(trees[p])),
                    terminology::version_lifecycle_state::COMPLETE,
                    Some("content".to_owned()),
                    audit(terminology::audit_change_type::CREATION),
                    owner.clone(),
                )
                .unwrap();
                vo.commit(version.into()).unwrap();
            }
            let at = DvDateTime::new("2026-07-31T10:00:00Z").unwrap();
            vo.version_at_time(&at).map(|v| v.uid().clone()).unwrap()
        };
        let expect = |tree: &str| format!("::{tree}");
        for (trees, winner) in [
            (["1", "2", "1.1.1"], "2"),
            (["1", "1.2.1", "1.1.1"], "1.2.1"),
            (["1", "1.1.2", "1.1.1"], "1.1.2"),
        ] {
            assert!(
                latest(&trees).to_string().ends_with(&expect(winner)),
                "{trees:?}"
            );
        }
    }

    #[test]
    fn version_at_time_skips_incomparable_commit_times() {
        let (mut vo, owner) = versioned();
        vo.commit(version(
            1,
            None,
            &owner,
            terminology::audit_change_type::CREATION,
        ))
        .unwrap();
        // Commit times carry `Z`; a local-time query is not comparable with
        // them, and answering "the latest" would be a guess about the zone.
        let local = DvDateTime::new("2026-07-31T10:00:00").unwrap();
        assert!(vo.version_at_time(&local).is_none());
        let utc = DvDateTime::new("2026-07-31T10:00:00Z").unwrap();
        assert!(vo.version_at_time(&utc).is_some());
    }

    /// An `AUDIT_DETAILS` reports every field it was built with.
    ///
    /// Seven mutants lived in these accessors (`lib:A-09`): `system_id` could
    /// answer `""` or `"xyzzy"`, `description` could answer `None`, and
    /// `is_creation`/`is_deletion` could each be a constant.
    ///
    /// This is the provenance every committed version carries — who changed
    /// what, when, and on whose system — and it is inside the hash chain
    /// (`db:M3.16`). An accessor that lies produces a record that reads back
    /// wrong while the digest still verifies, because the digest is taken over
    /// the stored bytes and not over what the accessor says about them.
    #[test]
    fn audit_details_report_the_change_they_record() {
        let a = audit(terminology::audit_change_type::CREATION)
            .with_description(Text::Plain(DvText::new("initial commit").unwrap()));

        assert_eq!(a.system_id(), "ehr1.example.org");
        assert_eq!(a.time_committed().as_str(), "2026-07-31T09:15:00Z");
        assert_eq!(
            a.change_type_code(),
            terminology::audit_change_type::CREATION
        );
        assert_eq!(a.description().map(Text::value), Some("initial commit"));
        assert_eq!(a.committer().name(), Some("Dr A Nurse"));

        // The two predicates are derived from the code, and each must answer
        // for itself: a creation is not a deletion.
        assert!(a.is_creation());
        assert!(!a.is_deletion());

        let deleted = audit(terminology::audit_change_type::DELETED);
        assert!(deleted.is_deletion());
        assert!(
            !deleted.is_creation(),
            "a deletion was reported as a creation"
        );

        // A third code is neither, so neither predicate may be a constant.
        let amended = audit(terminology::audit_change_type::AMENDMENT);
        assert!(!amended.is_creation());
        assert!(!amended.is_deletion());

        // No description is absent rather than empty — "no reason was given"
        // and "the reason was blank" are different records.
        assert_eq!(
            audit(terminology::audit_change_type::CREATION).description(),
            None
        );

        // A system id is required, because an audit with no system says
        // nothing about where the change came from (`System_id_valid`).
        assert!(
            AuditDetails::new(
                "",
                DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                terminology::audit_change_type::CREATION,
                PartyIdentified::named("Dr A Nurse").unwrap().into(),
            )
            .is_err()
        );
    }

    /// An `ORIGINAL_VERSION` reports its content, its attestations, and
    /// whether it was merged.
    ///
    /// `data` could answer `None` for every version — which is how a deleted
    /// version is represented, so a constant `None` makes every version look
    /// deleted. `is_merged` could be a constant or have its `!` dropped.
    #[test]
    fn an_original_version_reports_its_content_and_provenance() {
        let (_, owner) = versioned();
        let id = |v: u32| -> ObjectVersionId {
            format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{v}")
                .parse()
                .unwrap()
        };

        let v = OriginalVersion::new(
            id(1),
            None,
            terminology::version_lifecycle_state::COMPLETE,
            Some("content".to_owned()),
            audit(terminology::audit_change_type::CREATION),
            owner.clone(),
        )
        .unwrap();

        assert_eq!(v.uid(), &id(1));
        assert_eq!(v.data(), Some(&"content".to_owned()));
        assert_eq!(v.commit_audit().system_id(), "ehr1.example.org");
        assert_eq!(v.contribution(), &owner);
        assert!(v.attestations().is_empty());
        // No other input version uids means it was not merged.
        assert!(!v.is_merged());

        // A version carrying another input version *is* a merge.
        let merged = OriginalVersion::new(
            id(2),
            Some(id(1)),
            terminology::version_lifecycle_state::COMPLETE,
            Some("merged".to_owned()),
            audit(terminology::audit_change_type::AMENDMENT),
            owner.clone(),
        )
        .unwrap()
        .with_other_input_version_uid(id(1));
        assert!(
            merged.is_merged(),
            "a version with another input is a merge"
        );
        assert_eq!(merged.data(), Some(&"merged".to_owned()));

        // A deleted version carries no data, and that is what distinguishes
        // it — so `data()` must report the difference rather than a constant.
        let deleted = OriginalVersion::new(
            id(3),
            Some(id(2)),
            // A version with no data must say it is deleted (`Data_valid`);
            // that pairing is what makes an absent `data` meaningful.
            terminology::version_lifecycle_state::DELETED,
            None::<String>,
            audit(terminology::audit_change_type::DELETED),
            owner,
        )
        .unwrap();
        assert_eq!(deleted.data(), None);
        assert!(deleted.commit_audit().is_deletion());
    }

    /// A `VERSIONED_OBJECT` reports the versions it holds and which was
    /// current when.
    ///
    /// `all_versions` could answer an empty slice and `has_version_at_time`
    /// could answer a constant (`lib:A-09`). "Was there a version of this
    /// record at that time" is the query `db:P6.11` requires a store to serve,
    /// and a constant `true` says yes for a record that did not yet exist.
    #[test]
    fn a_versioned_object_reports_its_history_and_what_was_current_when() {
        let (mut vo, owner) = versioned();
        vo.commit(version(
            1,
            None,
            &owner,
            terminology::audit_change_type::CREATION,
        ))
        .unwrap();
        vo.commit(version(
            2,
            Some(1),
            &owner,
            terminology::audit_change_type::AMENDMENT,
        ))
        .unwrap();

        assert_eq!(vo.version_count(), 2);
        assert_eq!(vo.all_versions().len(), 2, "the history was reported empty");
        assert_eq!(
            vo.latest_version().and_then(Version::data),
            Some(&"content 2".to_owned())
        );

        // Both commits are at 09:15:00, so a time before them has no version
        // and a time after them has one. A constant answer cannot be right for
        // both.
        let before: DvDateTime = "2026-07-31T09:00:00Z".parse().unwrap();
        let after: DvDateTime = "2026-07-31T10:00:00Z".parse().unwrap();
        assert!(
            !vo.has_version_at_time(&before),
            "a version was reported before the record existed"
        );
        assert!(vo.has_version_at_time(&after));
        assert!(vo.version_at_time(&before).is_none());
        assert!(vo.version_at_time(&after).is_some());
    }

    /// A party reports the name, identifiers and reference it was built with.
    ///
    /// Eight mutants lived in these accessors (`lib:A-09`). `identifiers`
    /// could answer an empty slice and `external_ref` could answer `None` for
    /// every party — which is who the patient, the composer, or the committer
    /// *is*. `PARTY_IDENTIFIED.Basic_validity` exists because a party with none
    /// of the three identifies nobody; an accessor that hides two of them
    /// leaves a record that satisfies the invariant and reads as anonymous.
    #[test]
    fn a_party_reports_every_way_it_identifies_someone() {
        let nhs = DvIdentifier::new("943-476-5919").unwrap();
        let person = PartyRef::new(
            "demographic",
            "PERSON",
            ObjectId::HierObjectId(
                HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8").unwrap(),
            ),
        )
        .unwrap();

        let full = PartyIdentified::new(
            Some("Dr A Nurse".to_owned()),
            vec![nhs.clone()],
            Some(person.clone()),
        )
        .unwrap();
        assert_eq!(full.name(), Some("Dr A Nurse"));
        assert_eq!(full.identifiers(), &[nhs.clone()][..]);
        assert_eq!(full.external_ref(), Some(&person));

        // Each of the three alone is enough to identify someone, and each must
        // be readable — so no accessor may be constant across these.
        let by_name = PartyIdentified::named("Dr A Nurse").unwrap();
        assert_eq!(by_name.name(), Some("Dr A Nurse"));
        assert!(by_name.identifiers().is_empty());
        assert_eq!(by_name.external_ref(), None);

        let by_id = PartyIdentified::new(None, vec![nhs.clone()], None).unwrap();
        assert_eq!(by_id.name(), None);
        assert_eq!(by_id.identifiers(), &[nhs][..]);

        let by_ref = PartyIdentified::new(None, Vec::new(), Some(person.clone())).unwrap();
        assert_eq!(by_ref.external_ref(), Some(&person));

        // None of the three: refused (`Basic_validity`). An empty name is
        // refused separately (`Name_valid`).
        assert!(PartyIdentified::new(None, Vec::new(), None).is_err());
        assert!(PartyIdentified::named("").is_err());

        // Through the proxy, which is what an audit and a composition hold.
        let proxy: PartyProxy = full.into();
        assert_eq!(proxy.name(), Some("Dr A Nurse"));
        assert_eq!(proxy.identifiers().len(), 1);
        assert_eq!(proxy.external_ref(), Some(&person));
        assert!(
            !proxy.is_subject(),
            "an identified party is not the subject"
        );

        // `PARTY_SELF` is the subject of the record. Anonymous carries no
        // reference; the other constructor carries one, and the accessor must
        // tell them apart.
        let anonymous = PartySelf::anonymous();
        assert_eq!(anonymous.external_ref(), None);
        let known = PartySelf::with_external_ref(person.clone());
        assert_eq!(known.external_ref(), Some(&person));
        assert_ne!(anonymous, known);

        let self_proxy: PartyProxy = anonymous.into();
        assert!(
            self_proxy.is_subject(),
            "PARTY_SELF is the subject of the record"
        );
        assert_eq!(self_proxy.name(), None);
        assert!(self_proxy.identifiers().is_empty());
    }

    /// A locatable reports its uid, links, and feeder audit.
    ///
    /// All three accessors could answer nothing (`lib:A-09`). The feeder audit
    /// is the provenance of imported data — which system sent it, when, and as
    /// what — and a `LINK` is the relation between two records. Both are
    /// optional in openEHR, so a constant "absent" is indistinguishable from
    /// the common case and nothing downstream notices.
    #[test]
    fn a_locatable_reports_its_identity_links_and_provenance() {
        let bare = LocatableAttrs::named("Encounter", "at0000").unwrap();
        assert_eq!(bare.archetype_node_id(), "at0000");
        assert_eq!(bare.uid(), None);

        let uid = UidBasedId::from(
            "6BA7B810-9DAD-11D1-80B4-00C04FD430C8"
                .parse::<HierObjectId>()
                .unwrap(),
        );
        let link = Link::new(
            Text::Plain(DvText::new("follow-up").unwrap()),
            Text::Plain(DvText::new("issue").unwrap()),
            DvEhrUri::new("ehr://example.org/records/1").unwrap(),
        );
        let feeder = FeederAudit::new(
            FeederAuditDetails::new("lab.example.org")
                .unwrap()
                .with_time("2026-07-30T08:00:00Z".parse().unwrap()),
        )
        .with_originating_item_id(DvIdentifier::new("LAB-7").unwrap());

        let attrs = LocatableAttrs::named("Encounter", "at0000")
            .unwrap()
            .with_uid(uid.clone())
            .with_link(link.clone())
            .with_feeder_audit(feeder);
        assert_eq!(attrs.uid(), Some(&uid));

        // `links` and `feeder_audit` are defaults on the `Locatable` trait, so
        // they are only reachable through a concrete class.
        let full = crate::rm::data_structures::Element::new(
            attrs,
            DataValue::Text(DvText::new("value").unwrap()),
        );
        assert_eq!(Locatable::uid(&full), Some(&uid));
        assert_eq!(full.links(), &[link][..]);
        let audit = full.feeder_audit().expect("a feeder audit was recorded");
        assert_eq!(
            audit.originating_system_audit().system_id(),
            "lab.example.org"
        );
        assert_eq!(
            audit
                .originating_system_audit()
                .time()
                .map(DvDateTime::as_str),
            Some("2026-07-30T08:00:00Z")
        );
        assert_eq!(audit.originating_system_item_ids().len(), 1);
        // Nothing was said about a feeder system, and both can be.
        assert_eq!(audit.feeder_system_audit(), None);
        assert!(audit.feeder_system_item_ids().is_empty());
        let relayed = audit
            .clone()
            .with_feeder_system_audit(FeederAuditDetails::new("hub.example.org").unwrap())
            .with_feeder_item_id(DvIdentifier::new("HUB-3").unwrap());
        assert_eq!(
            relayed
                .feeder_system_audit()
                .map(FeederAuditDetails::system_id),
            Some("hub.example.org")
        );
        assert_eq!(relayed.feeder_system_item_ids().len(), 1);
        assert_eq!(relayed.feeder_system_item_ids()[0].id(), "HUB-3");
        let again: FeederAudit =
            serde_json::from_str(&serde_json::to_string(&relayed).unwrap()).unwrap();
        assert_eq!(again, relayed);
        // No original content was kept, and that is different from keeping an
        // empty one.
        assert_eq!(audit.original_content(), None);

        // `version_id` has no builder — it arrives only by deserialization —
        // so this is the one path that reads it back at all.
        let details: FeederAuditDetails =
            serde_json::from_str(r#"{"system_id":"lab.example.org","version_id":"rev-42"}"#)
                .expect("deserialize");
        assert_eq!(details.version_id(), Some("rev-42"));
        assert_eq!(details.system_id(), "lab.example.org");
        assert_eq!(details.time(), None);
        // And absent when it was not sent.
        let plain = FeederAuditDetails::new("lab.example.org").unwrap();
        assert_eq!(plain.version_id(), None);
    }

    /// The remaining optional attributes of the change-control envelope.
    ///
    /// Nine accessors could each answer nothing (`lib:A-09`). `is_deleted` is
    /// the one that matters most — a constant `true` reports every version as
    /// logically deleted — and the collections are the ones that go quiet:
    /// an empty `attestations` or `versions` is indistinguishable from the
    /// common case, so nothing downstream notices.
    #[test]
    fn the_optional_parts_of_a_version_and_its_contribution_are_reported() {
        let (_, owner) = versioned();
        let id = |v: u32| -> ObjectVersionId {
            format!("87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::{v}")
                .parse()
                .unwrap()
        };
        let attestation = Attestation::new(
            audit(terminology::audit_change_type::ATTESTATION),
            Text::Plain(DvText::new("countersigned").unwrap()),
            false,
        );

        let original = OriginalVersion::new(
            id(1),
            None,
            terminology::version_lifecycle_state::COMPLETE,
            Some("content".to_owned()),
            audit(terminology::audit_change_type::CREATION),
            owner.clone(),
        )
        .unwrap()
        .with_attestation(attestation.clone())
        .with_other_input_version_uid(id(1));

        // Read on the concrete `ORIGINAL_VERSION` as well as through the
        // `VERSION` enum: they are separate accessors, and testing only the
        // enum leaves the concrete one free to answer nothing.
        assert_eq!(
            original.attestations().len(),
            1,
            "an attestation was dropped"
        );
        assert_eq!(original.attestations()[0].reason().value(), "countersigned");

        let live: Version<String> = original.into();
        assert!(
            !live.is_deleted(),
            "a complete version was reported deleted"
        );
        assert_eq!(live.attestations().len(), 1, "an attestation was dropped");
        assert_eq!(live.other_input_version_uids(), &[id(1)][..]);

        let deleted: Version<String> = OriginalVersion::new(
            id(2),
            Some(id(1)),
            terminology::version_lifecycle_state::DELETED,
            None::<String>,
            audit(terminology::audit_change_type::DELETED),
            owner.clone(),
        )
        .unwrap()
        .into();
        assert!(deleted.is_deleted());
        // Both must be answerable, so `is_deleted` cannot be a constant.
        assert_ne!(live.is_deleted(), deleted.is_deleted());
        // And an unattested version says so rather than reporting one.
        assert!(deleted.attestations().is_empty());

        // A CONTRIBUTION lists the versions it committed. Reporting none makes
        // a change set that changed nothing, which `Versions_valid` forbids at
        // construction — so an empty accessor contradicts the invariant.
        let contribution = Contribution::from_version_ids(
            HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8").unwrap(),
            vec![id(1), id(2)],
            audit(terminology::audit_change_type::CREATION),
        )
        .unwrap();
        // Each is a local reference to a VERSION, in the order given.
        let held: Vec<(&str, &str, String)> = contribution
            .versions()
            .iter()
            .map(|r| (r.namespace(), r.type_name(), r.id().value()))
            .collect();
        assert_eq!(
            held,
            [
                ("local", "VERSION", id(1).to_string()),
                ("local", "VERSION", id(2).to_string()),
            ]
        );
        // The infallible local constructor makes what the checked one does.
        assert_eq!(
            contribution.versions()[0],
            ObjectRef::new("local", "VERSION", ObjectId::ObjectVersionId(id(1))).unwrap()
        );
        assert_eq!(contribution.audit().system_id(), "ehr1.example.org");
        assert!(
            Contribution::new(
                HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8").unwrap(),
                Vec::new(),
                audit(terminology::audit_change_type::CREATION),
            )
            .is_err(),
            "a contribution with no versions was accepted"
        );
    }

    /// The optional attributes of an `ARCHETYPED`, a `PARTICIPATION` and a
    /// `FEEDER_AUDIT`.
    ///
    /// Each accessor could answer `None` for every instance. A template id
    /// says which template shaped the data; a participation's time says *when*
    /// someone took part, which is not the same as when the record was
    /// committed; and the original content is the pre-conversion form an
    /// import kept.
    #[test]
    fn optional_attributes_are_absent_only_when_they_were_not_recorded() {
        // ARCHETYPED: with and without a template.
        let bare = Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").unwrap();
        assert_eq!(bare.template_id(), None);
        assert_eq!(bare.rm_version(), "1.1.0");
        let templated = Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0")
            .unwrap()
            .with_template("vital_signs.v1")
            .unwrap();
        assert_eq!(
            templated.template_id().map(ToString::to_string),
            Some("vital_signs.v1".to_owned())
        );

        // PARTICIPATION: a time interval is optional and distinct from the
        // commit time.
        let performer: PartyProxy = PartyIdentified::named("Dr A Nurse").unwrap().into();
        let p = Participation::new(
            Text::Plain(DvText::new("performer").unwrap()),
            performer.clone(),
        );
        assert_eq!(p.time(), None);
        let window = Interval::closed(
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            DvDateTime::new("2026-07-31T09:30:00Z").unwrap(),
        )
        .unwrap();
        let timed = Participation::new(Text::Plain(DvText::new("performer").unwrap()), performer)
            .with_time(window.clone());
        assert_eq!(timed.time(), Some(&window));

        // FEEDER_AUDIT: the original content an import kept, if any.
        let plain = FeederAudit::new(FeederAuditDetails::new("lab.example.org").unwrap());
        assert_eq!(plain.original_content(), None);
        // Must be a DV_ENCAPSULATED (`Original_content_encapsulated`): the
        // point is to keep the pre-conversion payload, not a description of it.
        let original = DataValue::Parsable(
            crate::rm::data_types::DvParsable::new("OBX|1|NM|...", "HL7v2").unwrap(),
        );
        let kept = FeederAudit::new(FeederAuditDetails::new("lab.example.org").unwrap())
            .with_original_content(original.clone())
            .unwrap();
        assert_eq!(kept.original_content(), Some(&original));

        // PARTY_SELF: `anonymous` is the default shape, so a mutant replacing
        // it with `Default::default()` is only visible beside a non-default
        // one.
        let anonymous = PartySelf::anonymous();
        assert_eq!(anonymous.external_ref(), None);
        assert_eq!(anonymous, PartySelf::default());

        // VERSIONED_OBJECT: committing a version with a preceding_version_uid into an empty
        // container is refused as PrecedingVersionMismatch.
        let container_uid: HierObjectId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B".parse().unwrap();
        let owner = ObjectRef::new(
            "local",
            "EHR",
            ObjectId::HierObjectId(container_uid.clone()),
        )
        .unwrap();
        let mut vo: VersionedObject<String> = VersionedObject::new(
            container_uid.clone(),
            owner.clone(),
            DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
        );
        let v1_uid: ObjectVersionId = format!("{container_uid}::ehr1.example.org::1")
            .parse()
            .unwrap();
        let v2_uid: ObjectVersionId = format!("{container_uid}::ehr1.example.org::2")
            .parse()
            .unwrap();
        let audit = AuditDetails::new(
            "ehr1.example.org",
            DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
            terminology::audit_change_type::AMENDMENT,
            PartyIdentified::named("Dr A").unwrap().into(),
        )
        .unwrap();
        let v2: Version<String> = OriginalVersion::new(
            v2_uid,
            Some(v1_uid),
            terminology::version_lifecycle_state::COMPLETE,
            Some("v2".to_owned()),
            audit,
            owner,
        )
        .unwrap()
        .into();
        assert_eq!(vo.commit(v2), Err(CommitError::PrecedingVersionMismatch));
    }

    /// `J9.17`, `A-101`.
    #[test]
    fn feeder_audit_details_keep_their_other_details() {
        let json = r#"{"system_id":"lab","other_details":{"_type":"ITEM_TREE","name":{"_type":"DV_TEXT","value":"x"},"archetype_node_id":"at0001"}}"#;
        let read: FeederAuditDetails = serde_json::from_str(json).unwrap();
        let other = read.other_details().expect("recorded").clone();
        let built = FeederAuditDetails::new("lab").unwrap();
        assert_eq!(built.other_details(), None);
        assert_eq!(built.with_other_details(other), read);
        assert!(
            serde_json::to_string(&read)
                .unwrap()
                .contains("other_details")
        );
    }
}
