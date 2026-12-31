//! ADL 2's `description` section (`K15.37`): who wrote an archetype, under
//! what terms it may be used, and what it is for in each language.
//!
//! The terms are those of [`crate::am::parse_language`]: everything the section
//! says is read into a type that can hold it, or the section is refused at an
//! offset naming what was not. Nothing is skipped.

use crate::am::odin::{Block, Entry, OdinError, Value, parse_attributes};
use crate::am::sections::{term_code, text_list, text_map, unknown};
use crate::base::TerminologyCode;
use serde::Serialize;
use std::collections::BTreeMap;

/// `RESOURCE_DESCRIPTION`: the descriptive metadata of a resource
/// (`org.openehr.base.resource.resource_description`).
///
/// `parent_resource` is a reference back to the owner and is not held. The
/// type can be written with `serde` and not read: a derived `Deserialize` would
/// accept a description with no author, which [`parse_description`] refuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResourceDescription {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    original_author: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_namespace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_publisher: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_contributors: Vec<String>,
    lifecycle_state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    custodian_namespace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    custodian_organisation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    copyright: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    licence: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ip_acknowledgements: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    references: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_package_uri: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    conversion_details: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    details: BTreeMap<String, ResourceDescriptionItem>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    other_details: BTreeMap<String, String>,
}

impl ResourceDescription {
    /// The long-form title, if stated.
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The original author's name and other details, as written. Never empty
    /// (`Original_author_valid`).
    #[must_use]
    pub const fn original_author(&self) -> &BTreeMap<String, String> {
        &self.original_author
    }

    /// The namespace of the original author's organisation, if stated.
    #[must_use]
    pub fn original_namespace(&self) -> Option<&str> {
        self.original_namespace.as_deref()
    }

    /// The organisation that first published this, if stated.
    #[must_use]
    pub fn original_publisher(&self) -> Option<&str> {
        self.original_publisher.as_deref()
    }

    /// Other contributors, each as written.
    #[must_use]
    pub fn other_contributors(&self) -> &[String] {
        &self.other_contributors
    }

    /// The lifecycle state, as written and never empty
    /// (`Lifecycle_state_valid`). The specification's names are typical ones,
    /// `unmanaged` or `published`, and not a closed list, so none is refused.
    #[must_use]
    pub fn lifecycle_state(&self) -> &str {
        &self.lifecycle_state
    }

    /// The namespace of the current custodian, if stated.
    #[must_use]
    pub fn custodian_namespace(&self) -> Option<&str> {
        self.custodian_namespace.as_deref()
    }

    /// The name of the current custodian, if stated.
    #[must_use]
    pub fn custodian_organisation(&self) -> Option<&str> {
        self.custodian_organisation.as_deref()
    }

    /// The copyright statement for the whole resource, if stated.
    #[must_use]
    pub fn copyright(&self) -> Option<&str> {
        self.copyright.as_deref()
    }

    /// The licence, if stated.
    #[must_use]
    pub fn licence(&self) -> Option<&str> {
        self.licence.as_deref()
    }

    /// Acknowledgements of others' intellectual property, by its name.
    #[must_use]
    pub const fn ip_acknowledgements(&self) -> &BTreeMap<String, String> {
        &self.ip_acknowledgements
    }

    /// The material this is based on, by citation key.
    #[must_use]
    pub const fn references(&self) -> &BTreeMap<String, String> {
        &self.references
    }

    /// The package this belongs to, if stated.
    #[must_use]
    pub fn resource_package_uri(&self) -> Option<&str> {
        self.resource_package_uri.as_deref()
    }

    /// How this was converted from another model, if it was.
    #[must_use]
    pub const fn conversion_details(&self) -> &BTreeMap<String, String> {
        &self.conversion_details
    }

    /// What depends on a natural language, by language code.
    #[must_use]
    pub const fn details(&self) -> &BTreeMap<String, ResourceDescriptionItem> {
        &self.details
    }

    /// Any other metadata.
    #[must_use]
    pub const fn other_details(&self) -> &BTreeMap<String, String> {
        &self.other_details
    }
}

/// `RESOURCE_DESCRIPTION_ITEM`: a resource described in one language
/// (`org.openehr.base.resource.resource_description_item`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResourceDescriptionItem {
    language: TerminologyCode,
    purpose: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    keywords: Vec<String>,
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    usage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    misuse: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    original_resource_uri: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    other_details: BTreeMap<String, String>,
}

impl ResourceDescriptionItem {
    /// The language this item is written in.
    #[must_use]
    pub const fn language(&self) -> &TerminologyCode {
        &self.language
    }

    /// What the resource is for, as written: it can be empty, which the
    /// specification does not forbid.
    #[must_use]
    pub fn purpose(&self) -> &str {
        &self.purpose
    }

    /// Keywords for finding the resource.
    #[must_use]
    pub fn keywords(&self) -> &[String] {
        &self.keywords
    }

    /// `use`, a Rust keyword: where the resource can be used, if stated.
    #[must_use]
    pub fn usage(&self) -> Option<&str> {
        self.usage.as_deref()
    }

    /// Where the resource should not be used, if stated.
    #[must_use]
    pub fn misuse(&self) -> Option<&str> {
        self.misuse.as_deref()
    }

    /// The documents this formalises, by meaning.
    #[must_use]
    pub const fn original_resource_uri(&self) -> &BTreeMap<String, String> {
        &self.original_resource_uri
    }

    /// Any other metadata in this language.
    #[must_use]
    pub const fn other_details(&self) -> &BTreeMap<String, String> {
        &self.other_details
    }
}

/// Parses the text of an ADL 2 `description` section, the keyword line
/// excluded.
///
/// # Errors
///
/// Returns [`OdinError`] at the first thing that is malformed, repeated, or not
/// an attribute `RESOURCE_DESCRIPTION` or `RESOURCE_DESCRIPTION_ITEM` has; if
/// `original_author` or `lifecycle_state` is missing or empty; if an item lacks
/// its `language` or `purpose`; or if an item is listed under a key that is not
/// its own language. ADL 1.4's `copyright` inside an item is refused with where
/// AOM2 puts it.
///
/// # Examples
///
/// ```
/// let description = openehr::am::parse_description(
///     r#"
///     original_author = <["name"] = <"A. Author">>
///     lifecycle_state = <"unmanaged">
///     details = <
///         ["en"] = <
///             language = <[ISO_639-1::en]>
///             purpose = <"To record a device.">
///             keywords = <"device", "equipment">
///         >
///     >"#,
/// )?;
/// assert_eq!(description.original_author()["name"], "A. Author");
/// assert_eq!(description.details()["en"].keywords(), ["device", "equipment"]);
/// # Ok::<(), openehr::am::OdinError>(())
/// ```
pub fn parse_description(source: &str) -> Result<ResourceDescription, OdinError> {
    from_entries(parse_attributes(source)?, source.len())
}

/// The description the attributes of its section state. `end` is where the section
/// ends, which is where something missing from it is reported.
pub(super) fn from_entries(
    entries: Vec<Entry>,
    end: usize,
) -> Result<ResourceDescription, OdinError> {
    let mut texts = BTreeMap::new();
    let mut maps = BTreeMap::new();
    let mut other_contributors = Vec::new();
    let mut details = BTreeMap::new();
    for entry in entries {
        match entry.name.as_str() {
            "title"
            | "original_namespace"
            | "original_publisher"
            | "lifecycle_state"
            | "custodian_namespace"
            | "custodian_organisation"
            | "copyright"
            | "licence" => {
                let text = entry.block.into_text("a string")?;
                texts.insert(entry.name, text);
            }
            // Typed `String`, and openEHR's own examples write a string in one
            // place and a URI in another. The text is the same either way.
            "resource_package_uri" => {
                let text = match entry.block.value {
                    Value::Uri(uri) => uri,
                    _ => entry.block.into_text("a string or a URI")?,
                };
                texts.insert(entry.name, text);
            }
            "original_author"
            | "ip_acknowledgements"
            | "references"
            | "conversion_details"
            | "other_details" => {
                let map = text_map(entry.block)?;
                maps.insert(entry.name, map);
            }
            "other_contributors" => other_contributors = text_list(entry.block)?,
            "details" => details = items(entry.block)?,
            _ => return Err(unknown(&entry, "RESOURCE_DESCRIPTION")),
        }
    }
    let missing = |what| {
        OdinError::at(
            end,
            format!("the section states no {what}, or an empty one"),
        )
    };
    let original_author = maps
        .remove("original_author")
        .filter(|author| !author.is_empty())
        .ok_or_else(|| missing("original_author"))?;
    let lifecycle_state = texts
        .remove("lifecycle_state")
        .filter(|state| !state.is_empty())
        .ok_or_else(|| missing("lifecycle_state"))?;
    Ok(ResourceDescription {
        title: texts.remove("title"),
        original_author,
        original_namespace: texts.remove("original_namespace"),
        original_publisher: texts.remove("original_publisher"),
        other_contributors,
        lifecycle_state,
        custodian_namespace: texts.remove("custodian_namespace"),
        custodian_organisation: texts.remove("custodian_organisation"),
        copyright: texts.remove("copyright"),
        licence: texts.remove("licence"),
        ip_acknowledgements: maps.remove("ip_acknowledgements").unwrap_or_default(),
        references: maps.remove("references").unwrap_or_default(),
        resource_package_uri: texts.remove("resource_package_uri"),
        conversion_details: maps.remove("conversion_details").unwrap_or_default(),
        details,
        other_details: maps.remove("other_details").unwrap_or_default(),
    })
}

/// `details`: one item for each language, under that language's code.
fn items(block: Block) -> Result<BTreeMap<String, ResourceDescriptionItem>, OdinError> {
    let mut out = BTreeMap::new();
    for entry in block.into_keyed("description items keyed by language")? {
        let (key, offset) = (entry.name.clone(), entry.offset);
        let item = item(entry)?;
        if item.language.code_string() != key {
            return Err(OdinError::at(
                offset,
                format!(
                    "the description listed under `{key}` is in `{}`",
                    item.language.code_string()
                ),
            ));
        }
        out.insert(key, item);
    }
    Ok(out)
}

fn item(entry: Entry) -> Result<ResourceDescriptionItem, OdinError> {
    let offset = entry.offset;
    let (mut language, mut purpose, mut usage, mut misuse) = (None, None, None, None);
    let mut keywords = Vec::new();
    let (mut original_resource_uri, mut other_details) = (BTreeMap::new(), BTreeMap::new());
    for field in entry.block.into_attributes("RESOURCE_DESCRIPTION_ITEM")? {
        match field.name.as_str() {
            "language" => language = Some(term_code(field.block)?),
            "purpose" => purpose = Some(field.block.into_text("a string")?),
            "keywords" => keywords = text_list(field.block)?,
            "use" => usage = Some(field.block.into_text("a string")?),
            "misuse" => misuse = Some(field.block.into_text("a string")?),
            "original_resource_uri" => original_resource_uri = text_map(field.block)?,
            "other_details" => other_details = text_map(field.block)?,
            // ADL 1.4 has it here. Moving it is a converter's decision, which
            // needs every other language's to make (AOM2, "Changes from
            // Previous Versions").
            "copyright" => {
                return Err(OdinError::at(
                    field.offset,
                    "`copyright` is not an attribute of RESOURCE_DESCRIPTION_ITEM: ADL 2 states it \
                     once, in RESOURCE_DESCRIPTION, and a translation's own in `other_details`",
                ));
            }
            _ => return Err(unknown(&field, "RESOURCE_DESCRIPTION_ITEM")),
        }
    }
    let missing = |what| OdinError::at(offset, format!("a description item has no `{what}`"));
    Ok(ResourceDescriptionItem {
        language: language.ok_or_else(|| missing("language"))?,
        purpose: purpose.ok_or_else(|| missing("purpose"))?,
        keywords,
        usage,
        misuse,
        original_resource_uri,
        other_details,
    })
}
