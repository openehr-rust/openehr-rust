//! Merging an archetype with all of its parents, fetched from a repository
//! (`K15.11`, `K15.12`, `K15.44`).
//!
//! [`flatten()`] merges one level, given the parent. [`flatten_with_repository`]
//! asks an [`ArchetypeRepository`] for the parent, its parent, and so on, and
//! merges them from the top down. One that cannot be had, or is not the one asked
//! for, refuses the whole: a flat archetype built from part of a lineage looks
//! like a complete one and is not.

use crate::am::archetype::Archetype;
use crate::am::archetype_hrid::{ArchetypeHrid, answers};
use crate::am::flatten::{FlattenError, flatten};
use crate::am::repository::{ArchetypeRepository, RepositoryError, Resolved};
use crate::am::validate::RepositoryOptions;
use crate::base::ArchetypeId;
use core::fmt;

/// An archetype merged with every one of its parents.
#[derive(Debug, Clone, PartialEq)]
pub struct Flattened {
    archetype: Archetype,
    unverified_provenance: Vec<String>,
}

impl Flattened {
    /// The merged archetype. It is flat ([`Archetype::is_flat`]).
    #[must_use]
    pub const fn archetype(&self) -> &Archetype {
        &self.archetype
    }

    /// The merged archetype, by value.
    #[must_use]
    pub fn into_archetype(self) -> Archetype {
        self.archetype
    }

    /// The identifiers of the parents used though their provenance is not
    /// established, because the caller opted in (`K15.26`). Nearest first.
    #[must_use]
    pub fn unverified_provenance(&self) -> &[String] {
        &self.unverified_provenance
    }
}

/// Why an archetype was not merged with its parents.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineageError {
    /// A reference to an archetype is not one a repository can be asked for.
    Reference {
        /// The reference, as written.
        reference: String,
    },
    /// The repository did not give an archetype (`K15.27`).
    Retrieval {
        /// What it was asked for.
        reference: String,
        /// Why it was not given.
        error: RepositoryError,
    },
    /// The repository gave another archetype than the one asked for (`K15.26`).
    NotTheOneRequested {
        /// What it was asked for.
        reference: String,
        /// The identifier of the one it gave.
        returned: String,
    },
    /// Where the archetype came from is not established, and the caller did not
    /// opt in ([`RepositoryOptions::allow_unestablished_provenance`], `K15.26`).
    UnestablishedProvenance {
        /// The identifier of the archetype.
        archetype: String,
    },
    /// An archetype could not be merged with its parent.
    Merge {
        /// The identifier of the child.
        archetype: String,
        /// Why not.
        error: FlattenError,
    },
}

impl fmt::Display for LineageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reference { reference } => {
                write!(f, "`{reference}` is not an archetype identifier")
            }
            Self::Retrieval { reference, error } => {
                write!(f, "`{reference}` could not be retrieved: {error}")
            }
            Self::NotTheOneRequested {
                reference,
                returned,
            } => write!(
                f,
                "asked for `{reference}`, the repository gave `{returned}`"
            ),
            Self::UnestablishedProvenance { archetype } => {
                write!(f, "the provenance of `{archetype}` is not established")
            }
            Self::Merge { archetype, error } => {
                write!(f, "`{archetype}` was not merged with its parent: {error}")
            }
        }
    }
}

impl core::error::Error for LineageError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Retrieval { error, .. } => Some(error),
            Self::Merge { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Asks `repository` for the archetype `reference` names, and holds the answer to
/// being that one and to the caller's terms on provenance (`K15.26`).
pub(super) fn retrieve(
    reference: &str,
    repository: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> Result<Resolved, LineageError> {
    // `ARCHETYPE_ID` has no place for a namespace, so it is asked for without
    // one and the answer is held to it.
    let bare = reference.rsplit_once("::").map_or(reference, |(_, id)| id);
    let Ok(id) = bare.parse::<ArchetypeId>() else {
        return Err(LineageError::Reference {
            reference: reference.to_owned(),
        });
    };
    let resolved = repository
        .resolve(&id)
        .map_err(|error| LineageError::Retrieval {
            reference: reference.to_owned(),
            error,
        })?;
    let found = resolved.archetype().archetype_id();
    if !answers(found, reference) {
        return Err(LineageError::NotTheOneRequested {
            reference: reference.to_owned(),
            returned: found.to_string(),
        });
    }
    if resolved.provenance().is_none() && !options.allows_unestablished_provenance() {
        return Err(LineageError::UnestablishedProvenance {
            archetype: found.to_string(),
        });
    }
    Ok(resolved)
}

/// The parent a specialised archetype names.
fn named_parent(child: &Archetype) -> Result<String, LineageError> {
    child
        .parent_archetype_id()
        .map(ToString::to_string)
        .ok_or_else(|| LineageError::Merge {
            archetype: child.archetype_id().to_string(),
            error: FlattenError::NotItsParent {
                reason: "the archetype does not say which one it specialises",
            },
        })
}

/// Follows the parents of the archetype named `id` up to the first for which
/// `slots` answers with any, and gives those: a slot that names a nearer parent is
/// meant before one that names a farther. Also whether that rests on an archetype
/// of unestablished provenance.
///
/// An archetype marked flat still says what it specialises, so it is followed too.
pub(super) fn slots_for_a_parent(
    id: &str,
    slots: &dyn Fn(&ArchetypeHrid) -> Vec<usize>,
    repository: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> Result<(Vec<usize>, bool), LineageError> {
    let (mut found, mut on_trust) = (Vec::new(), false);
    let mut at = retrieve(id, repository, options)?;
    for above in (0..at.archetype().specialisation_depth()).rev() {
        on_trust |= at.provenance().is_none();
        let parent = named_parent(at.archetype())?;
        found = parent
            .parse::<ArchetypeHrid>()
            .iter()
            .flat_map(slots)
            .collect();
        if !found.is_empty() {
            break;
        }
        if above > 0 {
            at = retrieve(&parent, repository, options)?;
        }
    }
    Ok((found, on_trust))
}

/// Merges `archetype` with its parent, that one with its own, and so on, taking
/// each from `repository` (`K15.44`).
///
/// A flat archetype is answered as it is, and nothing is asked for.
///
/// # Errors
///
/// Returns [`LineageError`] if a parent cannot be retrieved, is not the one asked
/// for, or cannot be merged. Nothing is merged in part.
///
/// # Examples
///
/// ```
/// use openehr::am::{
///     Archetype, ArchetypeRepository, RepositoryError, RepositoryOptions, Resolved,
///     flatten_with_repository, parse_definition, parse_terminology,
/// };
/// use openehr::base::ArchetypeId;
///
/// fn device(id: &str, codes: &str, definition: &str) -> Archetype {
///     let terms = format!(r#"term_definitions = <["en"] = <{codes}>>"#);
///     Archetype::new(
///         id.parse().unwrap(),
///         parse_definition(definition).unwrap(),
///         parse_terminology(&terms, "en").unwrap(),
///     )
///     .unwrap()
/// }
///
/// /// A repository that has one archetype and does not know where it is from.
/// struct One;
///
/// impl ArchetypeRepository for One {
///     fn resolve(&self, _: &ArchetypeId) -> Result<Resolved, RepositoryError> {
///         Ok(Resolved::without_provenance(device(
///             "openEHR-EHR-CLUSTER.device.v1.0.3",
///             r#"["id1"] = <text = <"Device">> ["id2"] = <text = <"Name">>"#,
///             "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }",
///         )))
///     }
/// }
///
/// let pump = device(
///     "openEHR-EHR-CLUSTER.device-pump.v1.0.0",
///     r#"["id1.1"] = <text = <"Pump">>"#,
///     "CLUSTER[id1.1]",
/// )
/// .specialising("openEHR-EHR-CLUSTER.device.v1".parse()?);
///
/// // Where the parent came from is not established, so using it needs a yes.
/// assert!(flatten_with_repository(&pump, &One, RepositoryOptions::default()).is_err());
/// let options = RepositoryOptions::default().allow_unestablished_provenance();
/// let flat = flatten_with_repository(&pump, &One, options)?;
/// assert_eq!(flat.archetype().node_ids(), ["id1.1", "id2"]);
/// assert_eq!(flat.unverified_provenance(), ["openEHR-EHR-CLUSTER.device.v1.0.3"]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn flatten_with_repository(
    archetype: &Archetype,
    repository: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> Result<Flattened, LineageError> {
    let not_merged = |child: &Archetype, error| LineageError::Merge {
        archetype: child.archetype_id().to_string(),
        error,
    };
    // AOM2's rule that an archetype is one level below its parent.
    let wrong_depth = |child: &Archetype| {
        let (rule, path) = ("VACSD", "/".to_owned());
        not_merged(child, FlattenError::Invalid { rule, path })
    };
    let mut unverified_provenance = Vec::new();
    let mut children = Vec::new();
    let mut top = archetype.clone();
    // One turn for each level above this one, so it ends whatever the repository
    // answers.
    for depth in (0..archetype.specialisation_depth()).rev() {
        if top.is_flat() {
            break;
        }
        let resolved = retrieve(&named_parent(&top)?, repository, options)?;
        let parent = resolved.archetype();
        if parent.specialisation_depth() != depth {
            return Err(wrong_depth(&top));
        }
        if resolved.provenance().is_none() {
            unverified_provenance.push(parent.archetype_id().to_string());
        }
        children.push(core::mem::replace(&mut top, parent.clone()));
    }
    // It names a parent, and its codes are those of an archetype that has none.
    if !top.is_flat() {
        return Err(wrong_depth(&top));
    }
    let mut merged = top;
    while let Some(child) = children.pop() {
        merged = flatten(&child, &merged).map_err(|error| not_merged(&child, error))?;
    }
    Ok(Flattened {
        archetype: merged,
        unverified_provenance,
    })
}
