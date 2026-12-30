//! [`build()`]: one ADL 2 file's text into an [`Archetype`] (`FC6b`).

use std::collections::BTreeMap;

use openehr::am::{
    Archetype, ArchetypeTerminology, ResourceAnnotations, ResourceDescription, ResourceLanguages,
    parse_annotations, parse_component_terminologies, parse_description, parse_language,
    parse_terminology,
};

use crate::read::{
    Dialect, ReadError, SECTIONS_AFTER_HEADER, is_keyword_line, lines, read, section,
};

/// The sections [`build()`] reads. Any other the file has is listed in
/// [`Built::unread`].
const SECTIONS_READ: &[&str] = &[
    "language",
    "description",
    "definition",
    "terminology",
    "annotations",
    "component_terminologies",
];

/// An archetype, and what its file holds that is not in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// The archetype, with the parent, `adl_version` and `rm_release` its
    /// header states. [`Archetype::new`] accepted it.
    pub archetype: Archetype,
    /// The `language` section: the original language and who translated the
    /// rest. No [`Archetype`] field holds it.
    pub languages: ResourceLanguages,
    /// The `description` section, or why it was refused; `None` when the file
    /// has none, which AOM2 allows. It is metadata: a refusal here leaves the
    /// constraints whole, so it is reported beside the archetype and does not
    /// end the build.
    pub description: Option<Result<ResourceDescription, ReadError>>,
    /// The optional `annotations` section, on the same terms as [`Self::description`].
    pub annotations: Option<Result<ResourceAnnotations, ReadError>>,
    /// The optional `component_terminologies` section, keyed by archetype id
    /// (`lib:K15.48`).
    pub component_terminologies: Option<BTreeMap<String, ArchetypeTerminology>>,
    /// The sections the file has that nothing here read, such as `rules`,
    /// in file order. A rule in one of them is not in
    /// the archetype and was not checked, so a caller that uses the archetype
    /// to validate data has to say so (`lib:K15.10`).
    pub unread: Vec<&'static str>,
}

/// Builds an [`Archetype`] from one ADL 2 file's text.
///
/// [`read`] goes first, then the `language` section, the `terminology` section
/// and [`Archetype::new`], each by its own `openehr` reader. The first refusal
/// of a constraint ends the build (`lib:K15.7`). Metadata refusals are
/// recorded in [`Built::description`] and [`Built::annotations`].
///
/// # Errors
///
/// [`ReadError`]: any of [`read`]'s, [`ReadError::NotConverted`] for an ADL 1.4
/// file, [`ReadError::RepeatedSection`] for a section read twice,
/// [`ReadError::NoLanguageSection`] or
/// [`ReadError::NoTerminologySection`] for a missing section,
/// [`ReadError::Language`] or [`ReadError::Terminology`] when one is refused,
/// and [`ReadError::Archetype`] when the parts are sound and disagree.
///
/// # Examples
///
/// ```
/// let source = r#"archetype (adl_version=2.0.6; rm_release=1.1.0)
///     openEHR-EHR-CLUSTER.device.v1.0.0
///
/// language
///     original_language = <[ISO_639-1::en]>
///
/// description
///     original_author = <["name"] = <"A. Author">>
///     lifecycle_state = <"unmanaged">
///
/// definition
///     CLUSTER[id1]
///
/// terminology
///     term_definitions = <
///         ["en"] = <
///             ["id1"] = <text = <"Device">>
///         >
///     >
/// "#;
/// let built = openehr_archetype::build(source)?;
/// assert_eq!(built.archetype.terminology().definition("id1").unwrap().text(), "Device");
/// assert_eq!(built.languages.original_language().code_string(), "en");
/// let description = built.description.expect("the file has the section")?;
/// assert_eq!(description.lifecycle_state(), "unmanaged");
/// assert!(built.unread.is_empty());
/// # Ok::<(), openehr_archetype::ReadError>(())
/// ```
pub fn build(source: &str) -> Result<Built, ReadError> {
    let file = read(source)?;
    if file.dialect == Dialect::Adl14 {
        return Err(ReadError::NotConverted);
    }

    let unread = unread(source)?;
    let (section_start, text) =
        section(source, "language", SECTIONS_AFTER_HEADER).ok_or(ReadError::NoLanguageSection)?;
    let languages = parse_language(text).map_err(|error| ReadError::Language {
        section_start,
        error,
    })?;

    let description =
        section(source, "description", SECTIONS_AFTER_HEADER).map(|(section_start, text)| {
            parse_description(text).map_err(|error| ReadError::Description {
                section_start,
                error,
            })
        });

    let (section_start, text) = section(source, "terminology", SECTIONS_AFTER_HEADER)
        .ok_or(ReadError::NoTerminologySection)?;
    let terminology = parse_terminology(text, languages.original_language().code_string())
        .map_err(|error| ReadError::Terminology {
            section_start,
            error,
        })?;

    let annotations =
        section(source, "annotations", SECTIONS_AFTER_HEADER).map(|(section_start, text)| {
            parse_annotations(text).map_err(|error| ReadError::Annotations {
                section_start,
                error,
            })
        });

    let component_terminologies = section(source, "component_terminologies", SECTIONS_AFTER_HEADER)
        .map(|(section_start, text)| {
            parse_component_terminologies(text, languages.original_language().code_string())
                .map_err(|error| ReadError::ComponentTerminologies {
                    section_start,
                    error,
                })
        })
        .transpose()?;

    let mut archetype = Archetype::new(file.archetype_id, file.definition, terminology)
        .map_err(ReadError::Archetype)?
        .with_versions(file.adl_version, file.rm_release);
    if let Some(parent) = file.specializes {
        archetype = archetype.specialising(parent);
    }
    Ok(Built {
        archetype,
        languages,
        description,
        annotations,
        component_terminologies,
        unread,
    })
}

/// Every section keyword at column zero that [`build()`] has no reader for.
/// Section extraction returns the first occurrence, so check for ambiguity
/// before handing any extracted metadata to a reader.
fn unread(source: &str) -> Result<Vec<&'static str>, ReadError> {
    let mut unread = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (offset, line) in lines(source) {
        let Some(name) = SECTIONS_AFTER_HEADER
            .iter()
            .copied()
            .find(|name| is_keyword_line(line, &[name]))
        else {
            continue;
        };
        if !SECTIONS_READ.contains(&name) {
            unread.push(name);
        } else if !seen.insert(name) {
            return Err(ReadError::RepeatedSection {
                offset,
                reason: format!("the `{name}` section occurs more than once"),
            });
        }
    }
    Ok(unread)
}
