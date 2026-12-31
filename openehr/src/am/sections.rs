//! ADL 2's `language` and `terminology` sections (`K15.35`).
//!
//! Two parsers, each over one section's own text, on the terms
//! [`crate::am::parse_definition`] set for `definition`: everything in the
//! section is read into a type that can hold it, or the section is refused at
//! an offset naming what was not. Nothing is skipped.
//!
//! **These are not `K15.5`**, which asks for a whole ADL 2 file. With
//! [`crate::am::parse_adl2_header`] and [`crate::am::parse_definition`] they
//! supply everything [`crate::am::Archetype::new`] takes. [`crate::am::parse_description`]
//! and [`crate::am::parse_annotations`] read the metadata beside it, and
//! [`parse_component_terminologies`] reads `component_terminologies` (`K15.48`).
//! The `rules` section still has no reader, so a caller that builds an
//! `Archetype` this way has left it unread and has to say so.
//!
//! ADL 1.4's `ontology` section is a different structure, lists of `items` and
//! separate `constraint_definitions`, and is refused rather than converted
//! (`K15.9`).

use crate::am::odin::{Block, Entry, OdinError, Value, parse_attributes};
use crate::am::{ArchetypeTerminology, TermDefinition};
use crate::base::TerminologyCode;
use crate::error::ParseError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// `TRANSLATION_DETAILS`: who translated a resource into one language
/// (`org.openehr.base.resource.translation_details`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationDetails {
    language: TerminologyCode,
    #[serde(deserialize_with = "crate::base::serde_support::unique_map")]
    author: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accreditation: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::base::serde_support::unique_map"
    )]
    other_details: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version_last_translated: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    other_contributors: Vec<String>,
}

impl TranslationDetails {
    /// The language translated into.
    #[must_use]
    pub const fn language(&self) -> &TerminologyCode {
        &self.language
    }

    /// The primary translator's name and other details, as written.
    #[must_use]
    pub const fn author(&self) -> &BTreeMap<String, String> {
        &self.author
    }

    /// The translator's accreditation, if stated.
    #[must_use]
    pub fn accreditation(&self) -> Option<&str> {
        self.accreditation.as_deref()
    }

    /// Any other metadata.
    #[must_use]
    pub const fn other_details(&self) -> &BTreeMap<String, String> {
        &self.other_details
    }

    /// The version of the resource last translated, if stated.
    #[must_use]
    pub fn version_last_translated(&self) -> Option<&str> {
        self.version_last_translated.as_deref()
    }

    /// Additional contributors to the translation.
    #[must_use]
    pub fn other_contributors(&self) -> &[String] {
        &self.other_contributors
    }
}

/// The languages an archetype declares: `AUTHORED_RESOURCE`'s
/// `original_language` and `translations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLanguages {
    original_language: TerminologyCode,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::base::serde_support::unique_map"
    )]
    translations: BTreeMap<String, TranslationDetails>,
}

impl ResourceLanguages {
    /// The language the archetype was authored in. Its
    /// [`code_string`](TerminologyCode::code_string) is what
    /// [`parse_terminology`] takes.
    #[must_use]
    pub const fn original_language(&self) -> &TerminologyCode {
        &self.original_language
    }

    /// The translations, by language code.
    #[must_use]
    pub const fn translations(&self) -> &BTreeMap<String, TranslationDetails> {
        &self.translations
    }
}

/// Parses the text of an ADL 2 `language` section, the keyword line excluded.
///
/// # Errors
///
/// Returns [`OdinError`] at the first thing that is malformed, repeated, or
/// not an attribute `AUTHORED_RESOURCE` or `TRANSLATION_DETAILS` has; if
/// `original_language` is missing (`VDEOL`); if a translation lacks its
/// language or author; or if a translation is listed under a key that is not
/// its own language.
///
/// # Examples
///
/// ```
/// let languages = openehr::am::parse_language(
///     r#"
///     original_language = <[ISO_639-1::en]>
///     translations = <
///         ["de"] = <
///             language = <[ISO_639-1::de]>
///             author = <["name"] = <"A. Translator">>
///         >
///     >"#,
/// )?;
/// assert_eq!(languages.original_language().code_string(), "en");
/// assert_eq!(languages.translations()["de"].author()["name"], "A. Translator");
/// # Ok::<(), openehr::am::OdinError>(())
/// ```
pub fn parse_language(source: &str) -> Result<ResourceLanguages, OdinError> {
    languages(parse_attributes(source)?, source.len())
}

/// The languages the attributes of the section state. `end` is where it ends.
pub(super) fn languages(entries: Vec<Entry>, end: usize) -> Result<ResourceLanguages, OdinError> {
    let mut original = None;
    let mut translations = BTreeMap::new();
    for entry in entries {
        match entry.name.as_str() {
            "original_language" => original = Some(term_code(entry.block)?),
            "translations" => {
                for translation in entry.block.into_keyed("translations keyed by language")? {
                    let (key, offset) = (translation.name.clone(), translation.offset);
                    let details = translation_details(translation)?;
                    if details.language.code_string() != key {
                        return Err(OdinError::at(
                            offset,
                            format!(
                                "the translation listed under `{key}` is into `{}`",
                                details.language.code_string()
                            ),
                        ));
                    }
                    translations.insert(key, details);
                }
            }
            _ => return Err(unknown(&entry, "language")),
        }
    }
    let original_language = original
        .ok_or_else(|| OdinError::at(end, "the section states no original_language (VDEOL)"))?;
    Ok(ResourceLanguages {
        original_language,
        translations,
    })
}

fn translation_details(entry: Entry) -> Result<TranslationDetails, OdinError> {
    let offset = entry.offset;
    let (mut language, mut author) = (None, None);
    let mut accreditation = None;
    let mut other_details = BTreeMap::new();
    let mut version_last_translated = None;
    let mut other_contributors = Vec::new();
    for field in entry.block.into_attributes("TRANSLATION_DETAILS")? {
        match field.name.as_str() {
            "language" => language = Some(term_code(field.block)?),
            "author" => author = Some(text_map(field.block)?),
            "accreditation" => accreditation = Some(field.block.into_text("a string")?),
            "other_details" => other_details = text_map(field.block)?,
            "version_last_translated" => {
                version_last_translated = Some(field.block.into_text("a string")?);
            }
            "other_contributors" => {
                other_contributors = text_list(field.block)?;
            }
            _ => return Err(unknown(&field, "TRANSLATION_DETAILS")),
        }
    }
    let missing = |what| OdinError::at(offset, format!("a translation has no `{what}`"));
    Ok(TranslationDetails {
        language: language.ok_or_else(|| missing("language"))?,
        author: author.ok_or_else(|| missing("author"))?,
        accreditation,
        other_details,
        version_last_translated,
        other_contributors,
    })
}

/// Parses the text of an ADL 2 `terminology` section, the keyword line
/// excluded. `original_language` is the `language` section's, from
/// [`parse_language`]: the terminology does not repeat it.
///
/// # Errors
///
/// Returns [`OdinError`] at the first thing that is malformed, repeated, or
/// not part of an `ARCHETYPE_TERMINOLOGY` this crate can hold;
/// `terminology_extracts` is refused by name (`K15.6`). A rule of
/// [`ArchetypeTerminology`]'s own that fails is reported at the entry that
/// broke it, naming AOM2's code: `VOLT`, `VTLC`, `VTVSID`, `VTVSMD`, and
/// `VTVSUQ` for a member listed twice.
///
/// # Examples
///
/// ```
/// use openehr::am::{Archetype, parse_definition, parse_terminology};
///
/// let terminology = parse_terminology(
///     r#"
///     term_definitions = <
///         ["en"] = <
///             ["id1"] = <text = <"Device"> description = <"Any device.">>
///             ["id2"] = <text = <"Serial number"> description = <"As printed.">>
///         >
///     >"#,
///     "en",
/// )?;
/// let definition = parse_definition(
///     "CLUSTER[id1] matches { items cardinality matches {0..*} matches { ELEMENT[id2] } }",
/// )?;
/// let device = Archetype::new(
///     "openEHR-EHR-CLUSTER.device.v1.0.0".parse()?,
///     definition,
///     terminology,
/// )?;
/// let serial = device.terminology().definition("id2").map(|term| term.text());
/// assert_eq!(serial, Some("Serial number"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse_terminology(
    source: &str,
    original_language: &str,
) -> Result<ArchetypeTerminology, OdinError> {
    terminology_from_entries(parse_attributes(source)?, original_language, source.len())
}

/// Parses the text of an ADL 2 `component_terminologies` section, the keyword
/// line excluded (`K15.48`).
///
/// Each entry under `component_terminologies = <["<archetype_id>"] = <...>>`
/// is parsed as an [`ArchetypeTerminology`] using `original_language`, on the
/// same rules as [`parse_terminology`].
///
/// # Errors
///
/// Returns [`OdinError`] at the offending byte for malformed ODIN, repeated
/// keys, an empty archetype key, a missing `component_terminologies` group,
/// `terminology_extracts` (`K15.6`), unknown top-level attributes, or any
/// terminology error inside a component entry.
///
/// # Examples
///
/// ```
/// let section = r#"
///     component_terminologies = <
///         ["openEHR-EHR-CLUSTER.device.v1.0.0"] = <
///             term_definitions = <
///                 ["en"] = <
///                     ["id1"] = <text = <"Device">>
///                 >
///             >
///         >
///     >"#;
/// let components = openehr::am::parse_component_terminologies(section, "en")?;
/// assert_eq!(
///     components["openEHR-EHR-CLUSTER.device.v1.0.0"]
///         .definition("id1")
///         .map(|term| term.text()),
///     Some("Device")
/// );
/// # Ok::<(), openehr::am::OdinError>(())
/// ```
pub fn parse_component_terminologies(
    source: &str,
    original_language: &str,
) -> Result<BTreeMap<String, ArchetypeTerminology>, OdinError> {
    let mut entries = None;
    for entry in parse_attributes(source)? {
        match entry.name.as_str() {
            "component_terminologies" => {
                entries = Some(
                    entry
                        .block
                        .into_keyed("component terminologies keyed by archetype id")?,
                );
            }
            "terminology_extracts" => {
                return Err(OdinError::at(
                    entry.offset,
                    "terminology_extracts is not implemented by this parser (K15.6)",
                ));
            }
            _ => return Err(unknown(&entry, "OPERATIONAL_TEMPLATE")),
        }
    }
    let Some(components) = entries else {
        return Err(OdinError::at(
            source.len(),
            "missing `component_terminologies` in OPERATIONAL_TEMPLATE",
        ));
    };
    let mut out = BTreeMap::new();
    for component in components {
        if component.name.is_empty() {
            return Err(OdinError::at(
                component.offset,
                "a component terminology key must not be empty",
            ));
        }
        let offset = component.offset;
        let fields = component.block.into_attributes("ARCHETYPE_TERMINOLOGY")?;
        let terminology = terminology_from_entries(fields, original_language, offset)?;
        out.insert(component.name, terminology);
    }
    Ok(out)
}

fn terminology_from_entries(
    entries: Vec<Entry>,
    original_language: &str,
    missing_offset: usize,
) -> Result<ArchetypeTerminology, OdinError> {
    let (mut definitions, mut value_sets, mut bindings) = (None, Vec::new(), Vec::new());
    for entry in entries {
        match entry.name.as_str() {
            "term_definitions" => {
                let offset = entry.offset;
                definitions = Some((offset, entry.block.into_keyed("terms keyed by language")?));
            }
            "value_sets" => value_sets = entry.block.into_keyed("value sets keyed by ac-code")?,
            "term_bindings" => {
                bindings = entry.block.into_keyed("bindings keyed by terminology")?;
            }
            "terminology_extracts" => {
                return Err(OdinError::at(
                    entry.offset,
                    "terminology_extracts is not implemented by this parser (K15.6)",
                ));
            }
            _ => return Err(unknown(&entry, "ARCHETYPE_TERMINOLOGY")),
        }
    }
    let Some((offset, languages)) = definitions else {
        return Err(OdinError::at(
            missing_offset,
            "the section has no term_definitions",
        ));
    };

    let (original, translations): (Vec<_>, Vec<_>) = languages
        .into_iter()
        .partition(|language| language.name == original_language);
    // Keys are unique, so there is at most one.
    let Some(original) = original.into_iter().next() else {
        return Err(OdinError::at(
            offset,
            format!("no terms in the original language, `{original_language}` (VOLT)"),
        ));
    };
    let at = original.offset;
    let mut terminology = ArchetypeTerminology::new(original_language, terms(original.block)?)
        .map_err(|error| rule(at, &error))?;
    for translation in translations {
        let at = translation.offset;
        terminology = terminology
            .with_translation(translation.name, terms(translation.block)?)
            .map_err(|error| rule(at, &error))?;
    }
    for value_set in value_sets {
        let at = value_set.offset;
        let (code, members) = value_set_members(value_set)?;
        terminology = terminology
            .with_value_set(code, members)
            .map_err(|error| rule(at, &error))?;
    }
    for external in bindings {
        for binding in external
            .block
            .into_keyed("bindings keyed by code or path")?
        {
            let Value::Uri(target) = binding.block.value else {
                return Err(binding.block.refuse("the URI a binding points to"));
            };
            terminology = terminology.with_binding(external.name.clone(), binding.name, target);
        }
    }
    Ok(terminology)
}

/// One language's terms, by code.
fn terms(block: Block) -> Result<BTreeMap<String, TermDefinition>, OdinError> {
    let mut out = BTreeMap::new();
    for term in block.into_keyed("terms keyed by code")? {
        let at = term.offset;
        let (mut text, mut description, mut others) = (None, None, Vec::new());
        for item in term
            .block
            .into_attributes("a term's text and description")?
        {
            let value = item.block.into_text("a string")?;
            match item.name.as_str() {
                "text" => text = Some(value),
                "description" => description = Some(value),
                // `ARCHETYPE_TERM.other_items`: any other key, carried.
                _ => others.push((item.name, value)),
            }
        }
        let text = text
            .ok_or_else(|| OdinError::at(at, format!("the term `{}` has no `text`", term.name)))?;
        let mut definition =
            TermDefinition::new(text, description).map_err(|error| rule(at, &error))?;
        for (key, value) in others {
            definition = definition.with_other_item(key, value);
        }
        out.insert(term.name, definition);
    }
    Ok(out)
}

/// `VALUE_SET`: its `id`, which must be the key it is listed under, and its
/// `members`.
fn value_set_members(entry: Entry) -> Result<(String, BTreeSet<String>), OdinError> {
    let (key, offset) = (entry.name, entry.offset);
    let (mut id, mut members) = (None, None);
    for field in entry
        .block
        .into_attributes("a value set's id and members")?
    {
        match field.name.as_str() {
            "id" => id = Some(field.block.into_text("a string")?),
            "members" => {
                let at = field.block.offset;
                let mut set = BTreeSet::new();
                for member in text_list(field.block)? {
                    if let Some(repeated) = set.replace(member) {
                        return Err(OdinError::at(
                            at,
                            format!("the member `{repeated}` is listed twice (VTVSUQ)"),
                        ));
                    }
                }
                members = Some(set);
            }
            _ => return Err(unknown(&field, "VALUE_SET")),
        }
    }
    if id.as_deref() != Some(key.as_str()) {
        return Err(OdinError::at(
            offset,
            format!(
                "the value set listed under `{key}` has {}",
                id.map_or_else(|| "no `id`".to_owned(), |id| format!("the id `{id}`"))
            ),
        ));
    }
    let members = members
        .ok_or_else(|| OdinError::at(offset, format!("the value set `{key}` has no `members`")))?;
    Ok((key, members))
}

pub(super) fn term_code(block: Block) -> Result<TerminologyCode, OdinError> {
    match block.value {
        Value::TermCode {
            terminology,
            version,
            code,
        } => {
            let term = TerminologyCode::new(terminology, code);
            Ok(match version {
                Some(version) => term.with_terminology_version(version),
                None => term,
            })
        }
        _ => Err(block.refuse("a term code such as `[ISO_639-1::en]`")),
    }
}

/// `Hash<String, String>`.
pub(super) fn text_map(block: Block) -> Result<BTreeMap<String, String>, OdinError> {
    block
        .into_keyed("strings keyed by name")?
        .into_iter()
        .map(|entry| Ok((entry.name, entry.block.into_text("a string")?)))
        .collect()
}

/// `List<String>`. One string alone is a list of one: authors write that as
/// often as ODIN's own `"x", ...`.
pub(super) fn text_list(block: Block) -> Result<Vec<String>, OdinError> {
    match block.value {
        Value::TextList(list) => Ok(list),
        Value::Text(text) => Ok(vec![text]),
        _ => Err(block.refuse("a list of strings")),
    }
}

/// A rule of the type being built, at the entry that broke it.
fn rule(offset: usize, error: &ParseError) -> OdinError {
    OdinError::at(offset, error.to_string())
}

pub(super) fn unknown(entry: &Entry, class: &str) -> OdinError {
    OdinError::at(
        entry.offset,
        format!("`{}` is not an attribute of {class}", entry.name),
    )
}
