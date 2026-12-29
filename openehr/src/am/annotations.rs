//! Documentary metadata attached to paths in ADL 2 (`K15.47`).

use crate::am::odin::{OdinError, parse_attributes};
use crate::am::sections::{text_map, unknown};
use crate::base::serde_support::{UniqueMap, unique_nested_map};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// Documentation in one language, keyed first by path, then by tag.
pub type PathAnnotations = BTreeMap<String, BTreeMap<String, String>>;

/// `RESOURCE_ANNOTATIONS` from the BASE Resource Model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceAnnotations {
    /// Documentation by language. A path may name an unconstrained Reference
    /// Model attribute, so it need not occur in the archetype's definition.
    #[serde(deserialize_with = "documentation")]
    pub documentation: BTreeMap<String, PathAnnotations>,
}

// Reject repeated keys at all three levels before collecting the maps (J9.16).
fn documentation<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, PathAnnotations>, D::Error> {
    let languages = unique_nested_map::<_, UniqueMap<String>>(d)?;
    Ok(languages
        .into_iter()
        .map(|(language, paths)| {
            (
                language,
                paths
                    .into_iter()
                    .map(|(path, tags)| (path, tags.0))
                    .collect(),
            )
        })
        .collect())
}

/// Reads the text after the ADL 2 `annotations` keyword (`K15.47`).
///
/// Language and path keys are preserved without checking them against other
/// sections. Annotations are metadata and impose no constraint on data.
///
/// # Errors
///
/// Returns an [`OdinError`] at the offending byte for malformed ODIN,
/// repeated keys, unsupported groups or values of the wrong shape. A missing
/// `documentation` group is reported at the end of the input.
///
/// # Examples
///
/// ```
/// let section = r#"documentation = <["en"] = <["/subject"] = <["note"] = <"Optional">>>>"#;
/// let annotations = openehr::am::parse_annotations(section)?;
/// assert_eq!(annotations.documentation["en"]["/subject"]["note"], "Optional");
/// # Ok::<(), openehr::am::OdinError>(())
/// ```
pub fn parse_annotations(source: &str) -> Result<ResourceAnnotations, OdinError> {
    let mut entries = parse_attributes(source)?;
    if let Some(other) = entries.iter().find(|entry| entry.name != "documentation") {
        return Err(unknown(other, "RESOURCE_ANNOTATIONS"));
    }
    // The ODIN reader already refused any repeated attribute or key.
    let group = entries.pop().ok_or_else(|| {
        OdinError::at(
            source.len(),
            "missing `documentation` in RESOURCE_ANNOTATIONS",
        )
    })?;
    let mut documentation = BTreeMap::new();
    for language in group.block.into_keyed("documentation keyed by language")? {
        let mut paths = PathAnnotations::new();
        for path in language.block.into_keyed("annotations keyed by path")? {
            paths.insert(path.name, text_map(path.block)?);
        }
        documentation.insert(language.name, paths);
    }
    Ok(ResourceAnnotations { documentation })
}
