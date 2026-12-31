//! The **Archetype Model**: AOM2 as Rust types.
//!
//! # What this is, and what it is not yet
//!
//! openEHR is a two-level model. The [Reference Model](crate::rm) is the small,
//! stable structure — `COMPOSITION`, `OBSERVATION`, `ELEMENT`, `DV_QUANTITY` —
//! and an **archetype** is a constraint on it that says which of those may
//! appear where, how many times, and with what values. A **template** combines
//! archetypes for a local purpose, and an **operational template** is the
//! flattened result a runtime validates against.
//!
//! This module started as the *object model* for those artefacts and has
//! grown the machinery around it that does not need a parser to exist:
//!
//! | Capability | Requirement | State |
//! | --- | --- | --- |
//! | AOM2 as types, with construction-time checking | `K15.1`–`K15.4` | **here** |
//! | ADL 2 parsing | `K15.5` | partial — [`parse_adl2`] (`K15.49`) reads a whole ADL 2 archetype document (header, `language`, `description`, `definition`, `rules`, `terminology`, `annotations`, and `component_terminologies`); `rules` evaluation (`K15.10`) and `template` files are not implemented |
//! | ADL 2's `language` and `terminology` sections | `K15.35` | **here** ([`parse_language`], [`parse_terminology`]) |
//! | ADL 2's `description` section | `K15.37` | **here** ([`parse_description`]) |
//! | ADL 2's `annotations` section | `K15.47` | **here** ([`parse_annotations`]) |
//! | ADL 2's `component_terminologies` section | `K15.48` | **here** ([`parse_component_terminologies`]) |
//! | Whole-file ADL 2 archetype document | `K15.49` | **here** ([`parse_adl2`]) |
//! | ADL 2 `rules` model and parser | `K15.50` | **here** ([`parse_rules`]; evaluation remains `K15.10`) |
//! | Refusal discipline: an unimplemented construct is refused by name at its offset, never skipped or returned as a partial tree | `K15.6`–`K15.7` | **here**, for the parsers that exist (`cadl`, `adl2`, `adl14`) and binding on any `K15.5` adds |
//! | ADL 1.4 ingestion and conversion | `K15.8`–`K15.10`, `K15.52` | partial — [`convert_adl14`] converts ADL 1.4 documents (header, `concept`, `language`, optional `description`, `definition`, and `ontology`) into AOM2 with SHA-256 [`ConversionProvenance`] and refuses `invariant`, `revision_history`, `constraint_bindings`, and ADL 1.4-only cADL constructs by name (`K15.9`); full ADL 1.4 domain-type conversion remains `K15.8` |
//! | Merging a specialised archetype with its parent | `K15.12`, `K15.13`, `K15.43` | **here** ([`flatten()`]); what it cannot merge is refused, so `K15.11` is still open |
//! | Regular expressions, and which archetypes a slot lets in | `K15.45`, `K15.46` | **here** (`validate`), for the forms cADL lists |
//! | Merging one with its whole lineage, taken from a repository | `K15.44` | **here** ([`flatten_with_repository`]) |
//! | Template expansion, operational templates | `K15.14`–`K15.17`, `K15.51`, `K15.53` | partial — [`expand_template`] and [`OperationalTemplate`] expand a template archetype with lineage and `C_ARCHETYPE_ROOT` fillers into a self-contained OPT2 validated offline by [`validate_against_opt`], and [`parse_opt14_xml`] ingests OPT 1.4 XML `<template>` documents with SHA-256 provenance; ADL 2 `template` files remain open |
//! | Validating data against an archetype | `K15.18`–`K15.23` | **here** (`validate`) |
//! | Retrieval, CKM included | `K15.24`–`K15.27` | **here** (`repository`, `validate`) |
//! | Which nodes need a term, and what is left undecided | `K15.36` | **here** ([`Archetype::undefined_codes`]) |
//! | What an attribute leaves unstated is the Reference Model's | `K15.38` | **here** ([`CAttribute::existence`], `validate`) |
//! | An unstated `occurrences` stays unstated and is inferred only by AOM2's own rule | `K15.32` | **here** ([`CObject::effective_occurrences`]; `A-71`) |
//!
//! **So this crate can tell you whether a `COMPOSITION` conforms to an
//! archetype you already have in memory, or to a `C_ARCHETYPE_ROOT` filler
//! resolved through a repository you supply — not whether it conforms to the
//! `rules` of one read from ADL, which nothing here reads.** One specialised from
//! a parent is merged with its whole lineage first by
//! [`validate::validate_with_repository`] (`K15.44`).
//! [`validate::validate_against_archetype`] has no parents to merge, and reports
//! its root unchecked. Neither expands a template
//! (`K15.14`, not implemented) first; a construct they cannot check — an
//! unresolved filler, a date pattern, an unmodelled primitive
//! kind — is reported
//! *unchecked*, never as a silent pass (`K15.20`). [`crate::validation`]
//! remains Reference-Model-level and separate (`K15.19`); `K15.30` requires
//! that said wherever validation is offered rather than left for a reader to
//! infer from what is missing. The remaining gap is registered as `A-40` in
//! `spec/audit.md`, and every requirement still unimplemented above appears
//! in the conformance matrix as `spec` — in force, unimplemented — rather
//! than as a plan.
//!
//! # Why an object model first
//!
//! Because everything else needs it and it needs nothing else. A parser has to
//! parse *into* something, flattening merges two of these, validation walks one
//! against data, and retrieval returns one. Building it first also means the
//! refusal discipline the rest of §15 depends on can be tested now: an
//! unrepresentable primitive constraint becomes
//! [`CPrimitive::Unsupported`] and survives a round trip, rather than being
//! dropped into an archetype that then permits anything.
//!
//! # Which openEHR release
//!
//! [`AM_RELEASE`] names it (`K15.2`). An artefact's own declared versions are
//! carried and not enforced, on the same terms `S1.16` sets for
//! `ARCHETYPED.rm_version`: an older artefact is readable, and what it declares
//! is preserved so a caller can decide.
//!
//! Note that within that release AOM 2 and ADL 2 are STABLE while **OPT 2 is at
//! DEVELOPMENT status**. `K15.15` makes OPT2 this crate's internal form
//! regardless, and `K15.16` requires reading the legacy OPT 1.4 that deployed
//! systems actually emit — a development-status specification is a real risk to
//! take deliberately rather than discover.
//!
//! # Example
//!
//! ```
//! use openehr::am::{
//!     Archetype, ArchetypeTerminology, CAttribute, CComplexObject, CObject,
//!     MultiplicityInterval, TermDefinition,
//! };
//! use std::collections::BTreeMap;
//!
//! // An archetype is built in memory, without a parser (`K15.4`).
//! let mut terms = BTreeMap::new();
//! terms.insert("id1".to_owned(), TermDefinition::new("Body weight", None).unwrap());
//! terms.insert("at0004".to_owned(), TermDefinition::new("Weight", None).unwrap());
//!
//! let weight = CObject::Complex(CComplexObject::new(
//!     "ELEMENT", Some("at0004".to_owned()), Some(MultiplicityInterval::MANDATORY), Vec::new(),
//! ).unwrap());
//!
//! let archetype = Archetype::new(
//!     "openEHR-EHR-OBSERVATION.body_weight.v2".parse().unwrap(),
//!     CComplexObject::new(
//!         "OBSERVATION", Some("id1".to_owned()), Some(MultiplicityInterval::MANDATORY),
//!         vec![CAttribute::single("data", MultiplicityInterval::MANDATORY, vec![weight]).unwrap()],
//!     ).unwrap(),
//!     ArchetypeTerminology::new("en", terms).unwrap(),
//! ).unwrap();
//!
//! assert_eq!(archetype.node_ids(), ["id1", "at0004"]);
//! ```

mod adl14;
mod adl14_convert;
mod adl2;
mod adl_lexer;
mod annotations;
mod archetype;
mod archetype_hrid;
mod cadl;
mod cadl_lexer;
mod constraint;
mod description;
mod flatten;
mod lineage;
mod multiplicity;
mod narrowing;
mod odin;
mod opt14;
mod pattern;
mod repository;
mod rm_classes;
mod rm_containers;
mod rm_overlay;
mod rules;
mod sections;
mod slot;
mod template;
mod terminology;
mod validate;
mod xml;

pub use adl2::{
    Adl2Document, Adl2Error, Adl2Header, parse_adl2, parse_header as parse_adl2_header,
};
pub use adl14::{Adl14Error, Adl14Header, parse_header as parse_adl14_header};
pub use adl14_convert::{ConversionProvenance, ConvertedAdl14, convert_adl14};
pub use annotations::{PathAnnotations, ResourceAnnotations, parse_annotations};
pub use archetype::{Archetype, ROOT_OCCURRENCES};
pub use archetype_hrid::{ArchetypeHrid, VersionStatus};
pub use cadl::{CadlError, parse_definition};
pub use constraint::{
    ArchetypeSlot, CArchetypeRoot, CAttribute, CAttributeTuple, CComplexObject,
    CComplexObjectProxy, CObject, CPrimitive, CPrimitiveObject, CPrimitiveTuple, ConstraintStatus,
    NodeIdSyntax, PrimitiveValue, SiblingOrder,
};
pub use description::{ResourceDescription, ResourceDescriptionItem, parse_description};
pub use flatten::{FlattenError, flatten};
pub use lineage::{Flattened, LineageError, flatten_with_repository};
pub use multiplicity::{Cardinality, MultiplicityInterval};
pub use odin::OdinError;
pub use opt14::{IngestedOpt14, Opt14Error, parse_opt14_xml};
pub use repository::{ArchetypeRepository, Provenance, RepositoryError, Resolved};
pub use rm_classes::{rm_class_conforms_to, rm_class_has_attribute};
pub use rm_overlay::{RmAttributeVisibility, RmOverlay, VisibilityType};
pub use rules::{RuleBinaryOp, RuleError, RuleExpr, RuleStatement, RuleUnaryOp, parse_rules};
pub use sections::{
    ResourceLanguages, TranslationDetails, parse_component_terminologies, parse_language,
    parse_terminology,
};
pub use template::{OperationalTemplate, TemplateError, expand_template};
pub use terminology::{ArchetypeTerminology, TermDefinition};
pub use validate::{
    ArchetypeReport, ArchetypeViolation, RepositoryOptions, Unchecked, validate_against_archetype,
    validate_against_opt, validate_with_repository,
};

/// The openEHR Archetype Model release these types are modelled against
/// (`K15.2`).
///
/// Within it, AOM 2 and ADL 2 are STABLE and OPT 2 is at DEVELOPMENT status.
pub const AM_RELEASE: &str = "2.3.0";
