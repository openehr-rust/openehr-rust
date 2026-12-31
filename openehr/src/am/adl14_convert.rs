//! ADL 1.4 body conversion to AOM2 with deterministic provenance (`K15.8`,
//! `K15.9`, `K15.52`).
//!
//! [`convert_adl14`] reads a whole ADL 1.4 archetype document (header,
//! `concept`, `language`, optional `description`, `definition`, and `ontology`)
//! into an AOM2 [`Archetype`] paired with [`ConversionProvenance`] recording
//! the source syntax (`"ADL 1.4"`), the lowercase SHA-256 hex digest of the
//! exact input text, and every conversion step applied.
//!
//! The `definition` is read by [`crate::am::cadl14`]. Constructs that have no
//! faithful AOM2 conversion here, such as `invariant` sections (`K15.10`) and
//! `revision_history`, are refused by name at their byte offsets (`K15.9`).

use crate::am::adl14::{Adl14Error, parse_header};
use crate::am::archetype::Archetype;
use crate::am::cadl14::parse_definition;
use crate::am::description::{self, ResourceDescription};
use crate::am::odin::{Block, Entry, OdinError, Value, parse_attributes};
use crate::am::sections::{self, ResourceLanguages};
use crate::am::terminology::{ArchetypeTerminology, TermDefinition};
use core::fmt::Write as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// Provenance of an artefact converted from a legacy openEHR format (`K15.8`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionProvenance {
    /// The legacy syntax read (for example `"ADL 1.4"` or `"OPT 1.4 XML"`).
    pub source_syntax: String,
    /// Lowercase hexadecimal SHA-256 digest of the exact input text.
    pub source_digest: String,
    /// Ordered description of every conversion step applied.
    pub conversions: Vec<String>,
}

/// An ADL 1.4 archetype converted to AOM2 with its provenance (`K15.8`, `K15.52`).
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedAdl14 {
    /// The converted AOM2 archetype.
    pub archetype: Archetype,
    /// The archetype's declared languages.
    pub languages: ResourceLanguages,
    /// Optional `description` section when present and AOM2-compatible.
    pub description: Option<ResourceDescription>,
    /// Source syntax, SHA-256 digest, and conversion steps performed.
    pub provenance: ConversionProvenance,
}

/// Lowercase hexadecimal SHA-256 digest of `input`.
pub(super) fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

const ADL14_SECTIONS: &[&str] = &[
    "language",
    "description",
    "definition",
    "invariant",
    "ontology",
    "revision_history",
];

/// Parses a whole ADL 1.4 archetype document and converts it to AOM2 with
/// provenance (`K15.8`, `K15.9`, `K15.52`).
///
/// # Errors
///
/// Returns [`Adl14Error`] at the offending byte offset if the header or any
/// section is malformed, if a required section (`language`, `definition`,
/// `ontology`) is missing, if a section is repeated, if the definition's root
/// code disagrees with `concept`, if an unsupported ADL 1.4 construct
/// (`invariant`, `revision_history`, or a constraint AOM2 cannot state) is present
/// (`K15.9`), or if [`Archetype::new`] refuses the
/// converted archetype.
pub fn convert_adl14(source: &str) -> Result<ConvertedAdl14, Adl14Error> {
    let source_digest = sha256_hex(source);
    let mut conversions = Vec::new();

    let mut headers: Vec<(&'static str, usize, usize)> = Vec::new();
    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n', ' ', '\t']);
        if let Some(&name) = ADL14_SECTIONS.iter().find(|&&k| k == trimmed) {
            if headers.iter().any(|(seen, _, _)| *seen == name) {
                return Err(Adl14Error::at(offset, format!("repeated `{name}` section")));
            }
            headers.push((name, offset, offset + line.len()));
        }
        offset += line.len();
    }

    let header_end = headers.first().map_or(source.len(), |&(_, start, _)| start);
    let header = parse_header(&source[..header_end])?;

    let mut sections: BTreeMap<&'static str, (usize, usize, &str)> = BTreeMap::new();
    for (i, &(name, section_start, content_start)) in headers.iter().enumerate() {
        let content_end = headers
            .get(i + 1)
            .map_or(source.len(), |&(_, next_start, _)| next_start);
        sections.insert(
            name,
            (
                section_start,
                content_start,
                &source[content_start..content_end],
            ),
        );
    }

    if let Some(&(start, _, _)) = sections.get("invariant") {
        return Err(Adl14Error::at(
            start,
            "ADL 1.4 `invariant` section is not converted (K15.9, K15.10)",
        ));
    }
    if let Some(&(start, _, _)) = sections.get("revision_history") {
        return Err(Adl14Error::at(
            start,
            "ADL 1.4 `revision_history` section is not converted (K15.9)",
        ));
    }

    let require = |name: &'static str| -> Result<(usize, &str), Adl14Error> {
        sections
            .get(name)
            .map(|&(_, content_start, text)| (content_start, text))
            .ok_or_else(|| {
                Adl14Error::at(source.len(), format!("missing required `{name}` section"))
            })
    };

    let (lang_start, lang_text) = require("language")?;
    let languages = convert_language(lang_text, &mut conversions)
        .map_err(|e| Adl14Error::at(lang_start + e.offset, e.reason))?;

    let description = sections
        .get("description")
        .map(|&(_, start, text)| {
            let original = languages.original_language().code_string();
            let id = header.archetype_id.to_string();
            convert_description(text, original, id, &mut conversions)
                .map_err(|e| Adl14Error::at(start + e.offset, e.reason))
        })
        .transpose()?;

    let (def_start, def_text) = require("definition")?;
    let definition = parse_definition(def_text, &mut conversions)
        .map_err(|e| Adl14Error::at(def_start + e.offset, e.reason))?;
    if definition.node_id() != Some(header.concept.as_str()) {
        return Err(Adl14Error::at(
            def_start,
            format!(
                "definition root node_id `{}` does not match concept `[{}]`",
                definition.node_id().unwrap_or("<none>"),
                header.concept
            ),
        ));
    }

    let (ont_start, ont_text) = require("ontology")?;
    let terminology = convert_ontology(
        ont_text,
        languages.original_language().code_string(),
        &mut conversions,
    )
    .map_err(|e| Adl14Error::at(ont_start + e.offset, e.reason))?;

    let mut archetype = Archetype::new(header.archetype_id, definition, terminology)
        .map_err(|e| Adl14Error::at(0, e.to_string()))?;
    if let Some(parent) = header.specializes {
        archetype = archetype.specialising(parent).as_flat();
        conversions
            .push("kept as a flat archetype: ADL 1.4 writes a specialised one whole".to_owned());
    }

    Ok(ConvertedAdl14 {
        archetype,
        languages,
        description,
        provenance: ConversionProvenance {
            source_syntax: "ADL 1.4".to_owned(),
            source_digest,
            conversions,
        },
    })
}

/// The `language` section, with a translation's other translators where ADL 2 has
/// them: ADL 1.4 lists them in its `other_details`, one to a line.
fn convert_language(
    source: &str,
    conversions: &mut Vec<String>,
) -> Result<ResourceLanguages, OdinError> {
    let mut entries = parse_attributes(source)?;
    for entry in &mut entries {
        let Value::Keyed(translations) = &mut entry.block.value else {
            continue;
        };
        for translation in translations {
            let Value::Attributes(fields) = &mut translation.block.value else {
                continue;
            };
            let details = fields.iter_mut().find(|f| f.name == "other_details");
            let Some(Value::Keyed(details)) = details.map(|f| &mut f.block.value) else {
                continue;
            };
            let Some(at) = details.iter().position(|d| d.name == "other_contributors") else {
                continue;
            };
            let listed = details.remove(at);
            let offset = listed.offset;
            let lines = listed.block.into_text("a string")?;
            let lines = lines.lines().map(str::trim).filter(|line| !line.is_empty());
            let lines = Value::TextList(lines.map(str::to_owned).collect());
            fields.push(stating("other_contributors", offset, lines));
            conversions.push(format!(
                "moved the other translators of `{}` to its `other_contributors`",
                translation.name
            ));
        }
    }
    sections::languages(entries, source.len())
}

/// The `description` section, with what ADL 2 has moved put where ADL 2 reads it.
/// None of it constrains a record.
fn convert_description(
    source: &str,
    original_language: &str,
    archetype_id: String,
    conversions: &mut Vec<String>,
) -> Result<ResourceDescription, OdinError> {
    let mut note = |change: &str| {
        if !conversions.iter().any(|said| said == change) {
            conversions.push(change.to_owned());
        }
    };
    // `keywords = <>` states nothing.
    let stated = |entry: &Entry| entry.block.value != Value::Empty;
    let mut entries = parse_attributes(source)?;
    entries.retain(stated);
    let has_one = entries.iter().any(|entry| entry.name == "copyright");
    let mut copyright = None;
    for entry in &mut entries {
        let Value::Keyed(items) = &mut entry.block.value else {
            continue;
        };
        if entry.name != "details" {
            continue;
        }
        items.sort_by_key(|item| item.name != original_language);
        for item in items {
            let Value::Attributes(fields) = &mut item.block.value else {
                continue;
            };
            fields.retain(stated);
            if !fields.iter().any(|field| field.name == "purpose") {
                fields.push(stating("purpose", item.offset, Value::Text(String::new())));
                note("gave a description that states no `purpose` an empty one");
            }
            let Some(at) = fields.iter().position(|field| field.name == "copyright") else {
                continue;
            };
            let moved = fields.remove(at);
            if item.name == original_language && !has_one {
                copyright = Some(moved);
                note("moved the original language's `copyright` to the description");
                continue;
            }
            if copyright
                .as_ref()
                .is_some_and(|original: &Entry| original.block.value == moved.block.value)
            {
                note("dropped a `copyright` that repeats the original language's");
                continue;
            }
            note("moved the `copyright` of one language to its `other_details`");
            let details = fields
                .iter_mut()
                .find(|field| field.name == "other_details");
            if let Some(details) = details {
                let Value::Keyed(all) = &mut details.block.value else {
                    return Err(details.block.refuse("a map of strings"));
                };
                all.push(moved);
            } else {
                let offset = moved.offset;
                let value = Value::Keyed(vec![moved]);
                fields.push(stating("other_details", offset, value));
            }
        }
    }
    entries.extend(copyright);
    // AOM2 also recommends the `time`, and this crate reads no clock.
    let text = |name, text| stating(name, 0, Value::Text(text));
    let tool = format!("openehr {}", env!("CARGO_PKG_VERSION"));
    let details = vec![text("source_model", archetype_id), text("tool", tool)];
    entries.push(stating("conversion_details", 0, Value::Keyed(details)));
    description::from_entries(entries, source.len())
}

fn stating(name: &str, offset: usize, value: Value) -> Entry {
    Entry {
        name: name.to_owned(),
        offset,
        block: Block { offset, value },
    }
}

type LangTerms = BTreeMap<String, (usize, BTreeMap<String, TermDefinition>)>;
type BindingGroups = Vec<(String, BTreeMap<String, String>)>;

fn convert_ontology(
    source: &str,
    original_language: &str,
    conversions: &mut Vec<String>,
) -> Result<ArchetypeTerminology, OdinError> {
    let mut term_defs: Option<LangTerms> = None;
    let mut constraint_defs: Option<LangTerms> = None;
    let mut bindings: BindingGroups = Vec::new();

    for entry in parse_attributes(source)? {
        match entry.name.as_str() {
            // Some tools misspell what they leave empty.
            _ if entry.block.value == Value::Empty => {}
            "term_definitions" => {
                term_defs = Some(parse_ontology_terms(entry.block)?);
                conversions.push("unwrapped ontology.term_definitions items wrapper".to_owned());
            }
            "constraint_definitions" => {
                constraint_defs = Some(parse_ontology_terms(entry.block)?);
                conversions.push(
                    "merged ontology.constraint_definitions into terminology.term_definitions"
                        .to_owned(),
                );
            }
            "term_bindings" => {
                bindings.extend(parse_ontology_bindings(entry.block)?);
                conversions.push("unwrapped ontology.term_bindings items wrapper".to_owned());
            }
            "terminologies_available" => {
                validate_string_list(&entry.block)?;
                conversions.push("dropped ADL 1.4 ontology.terminologies_available".to_owned());
            }
            // ADL 2 binds an `ac`-code where it binds the others.
            "constraint_bindings" => {
                bindings.extend(parse_ontology_bindings(entry.block)?);
                conversions.push(
                    "merged ontology.constraint_bindings into terminology.term_bindings".to_owned(),
                );
            }
            _ => {
                return Err(OdinError::at(
                    entry.offset,
                    format!(
                        "`{}` is not a supported ADL 1.4 ontology attribute (K15.9)",
                        entry.name
                    ),
                ));
            }
        }
    }

    let mut term_defs = term_defs.ok_or_else(|| {
        OdinError::at(
            source.len(),
            "ADL 1.4 `ontology` section has no `term_definitions`",
        )
    })?;

    if let Some(constraints) = constraint_defs {
        for (lang, (at, codes)) in constraints {
            let Some((_, target)) = term_defs.get_mut(&lang) else {
                return Err(OdinError::at(
                    at,
                    format!("`constraint_definitions` language `{lang}` not in `term_definitions`"),
                ));
            };
            for (code, def) in codes {
                if target.insert(code.clone(), def).is_some() {
                    return Err(OdinError::at(
                        at,
                        format!(
                            "duplicate code `{code}` across term_definitions and constraint_definitions"
                        ),
                    ));
                }
            }
        }
    }

    let (orig_at, orig_terms) = term_defs.remove(original_language).ok_or_else(|| {
        OdinError::at(
            source.len(),
            format!("no term_definitions for original language `{original_language}` (VOLT)"),
        )
    })?;

    let mut terminology = ArchetypeTerminology::new(original_language, orig_terms)
        .map_err(|e| OdinError::at(orig_at, e.to_string()))?;

    for (lang, (at, terms)) in term_defs {
        terminology = terminology
            .with_translation(lang, terms)
            .map_err(|e| OdinError::at(at, e.to_string()))?;
    }

    for (terminology_id, map) in bindings {
        for (code, target) in map {
            terminology = terminology.with_binding(terminology_id.clone(), code, target);
        }
    }

    Ok(terminology)
}

fn parse_ontology_terms(block: Block) -> Result<LangTerms, OdinError> {
    let mut out = BTreeMap::new();
    for lang_entry in block.into_keyed("term definitions keyed by language")? {
        let lang_name = lang_entry.name.clone();
        let at = lang_entry.offset;
        let items_block = unwrap_items_wrapper(lang_entry)?;
        let mut terms = BTreeMap::new();
        for term in items_block.into_keyed("terms keyed by code")? {
            let term_at = term.offset;
            let (mut text, mut description, mut others) = (None, None, Vec::new());
            for field in term
                .block
                .into_attributes("a term's text and description")?
            {
                let value = field.block.into_text("a string")?;
                match field.name.as_str() {
                    "text" => text = Some(value),
                    "description" => description = Some(value),
                    _ => others.push((field.name, value)),
                }
            }
            let text = text.ok_or_else(|| {
                OdinError::at(term_at, format!("the term `{}` has no `text`", term.name))
            })?;
            let mut def = TermDefinition::new(text, description)
                .map_err(|e| OdinError::at(term_at, e.to_string()))?;
            for (k, v) in others {
                def = def.with_other_item(k, v);
            }
            terms.insert(term.name, def);
        }
        out.insert(lang_name, (at, terms));
    }
    Ok(out)
}

fn parse_ontology_bindings(block: Block) -> Result<BindingGroups, OdinError> {
    let mut out = Vec::new();
    for ext in block.into_keyed("term bindings keyed by terminology id")? {
        let name = ext.name.clone();
        let items_block = unwrap_items_wrapper(ext)?;
        let mut map = BTreeMap::new();
        for binding in items_block.into_keyed("bindings keyed by code or path")? {
            let target = match binding.block.value {
                Value::TermCode {
                    terminology,
                    version,
                    code,
                } => match version {
                    Some(v) => format!("[{terminology}({v})::{code}]"),
                    None => format!("[{terminology}::{code}]"),
                },
                Value::Uri(uri) => uri,
                _ => {
                    return Err(binding
                        .block
                        .refuse("a terminology code or URI binding target"));
                }
            };
            map.insert(binding.name, target);
        }
        out.push((name, map));
    }
    Ok(out)
}

fn unwrap_items_wrapper(entry: Entry) -> Result<Block, OdinError> {
    let at = entry.offset;
    let mut items = None;
    for field in entry.block.into_attributes("an ADL 1.4 `items` wrapper")? {
        if field.name == "items" {
            items = Some(field.block);
        } else {
            return Err(OdinError::at(
                field.offset,
                format!(
                    "expected `items` wrapper in ADL 1.4 ontology, found `{}`",
                    field.name
                ),
            ));
        }
    }
    Ok(items.unwrap_or(Block {
        offset: at,
        value: Value::Empty,
    }))
}

fn validate_string_list(block: &Block) -> Result<(), OdinError> {
    match block.value {
        Value::Text(_) | Value::TextList(_) => Ok(()),
        _ => Err(block.refuse("a list of terminology name strings")),
    }
}
