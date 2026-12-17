//! Whole-file ADL reading and checking, over [`openehr::am`].
//!
//! # Trademarks
//!
//! openEHR® is the registered trademark of the openEHR Foundation and is used
//! with the permission of openEHR International. Use of the trademark does not
//! constitute endorsement of this product by openEHR International or openEHR
//! Foundation.
//!
//! # What this crate does
//!
//! `openehr::am` has three readers, each for a slice of an ADL file: the
//! ADL 2 header ([`openehr::am::parse_adl2_header`]), the ADL 1.4 header and
//! concept line ([`openehr::am::parse_adl14_header`]), and the `definition`
//! section's own grammar rule ([`openehr::am::parse_definition`]). None of
//! them takes a whole file, and each refuses anything outside its slice. So a
//! caller holding a `.adls` or `.adl` file has to find the header, choose the
//! dialect, cut the `definition` section out, and keep the two kinds of
//! failure apart. This crate is that assembly, done once (`FC6`):
//!
//! - [`read()`] reads one file's text into an [`ArchetypeFile`], or says which
//!   stage refused and keeps the reader's own error ([`ReadError`]);
//! - [`check_paths`] walks files and directories and gives **every** file a
//!   [`Verdict`] — parsed, refused by name, failed, or unreadable — in a
//!   stable sorted order (`FC6a`);
//! - [`cli`] is the `openehr-archetype check` command over both (`FC2`,
//!   `FC3`).
//!
//! ```
//! let source = "archetype (adl_version=2.0.6)
//!     openEHR-EHR-CLUSTER.device.v1.0.0
//!
//! definition
//!     CLUSTER[id1] matches {
//!         items matches {
//!             ELEMENT[id2]
//!         }
//!     }
//!
//! terminology
//! ";
//! let file = openehr_archetype::read(source)?;
//! assert_eq!(file.dialect, openehr_archetype::Dialect::Adl2);
//! assert_eq!(file.definition.rm_type_name(), "CLUSTER");
//! # Ok::<(), openehr_archetype::ReadError>(())
//! ```
//!
//! # What it deliberately does not do
//!
//! **It adds no rule of its own** (`FC1`). Whether a header or a definition is
//! acceptable is decided by `openehr`'s readers and nothing else; this crate
//! only decides which text each reader is given. A rule added here would stop
//! applying the moment somebody called `openehr` directly.
//!
//! **It does not build an [`openehr::am::Archetype`], and so cannot run
//! [`openehr::am::Archetype::check`].** [`openehr::am::Archetype::new`] needs
//! an [`openehr::am::ArchetypeTerminology`], and `openehr` has no reader for
//! the `terminology` (ADL 2) or `ontology` (ADL 1.4) section — that is part of
//! `lib:K15.5`, not implemented. Building a terminology from the definition's
//! own node ids would make `VATDF` ("every code used is defined") pass by
//! construction, which is a check reported as run that was not (`W0.3`). So
//! "parsed" here means what it means in `openehr/spec/corpus.md`: the header
//! and the `definition` section were read, and nothing more. It does not mean
//! the archetype is valid.
//!
//! **It reads no other section.** `language`, `description`, `rules`,
//! `terminology`, `annotations`, `invariant` and `ontology` are neither
//! read nor checked. Their text is outside every slice this crate hands to a
//! reader.
//!
//! **It does not convert ADL 1.4.** An ADL 1.4 header is read by the ADL 1.4
//! reader, but its `definition` goes to the same [`openehr::am::parse_definition`]
//! as ADL 2's, which reads the ADL 1.4 subset it shares with ADL 2 and refuses
//! the rest by name (`lib:K15.8` is not implemented).
//!
//! # Requirements
//!
//! `FC1`, `FC2`, `FC3`, `FC6`, `FC6a` and `FC8` in
//! `spec/focused-crates/index.md`; `lib:K15.6` and `lib:K15.7` in
//! `openehr/spec/15-archetypes.md` for the refusal discipline it preserves.

#![forbid(unsafe_code)]
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
// Current nightly requires the feature gate but also reports it as unused.
// Keep coverage output warning-free without weakening ordinary builds.
#![cfg_attr(coverage_nightly, allow(unused_features))]

mod check;
pub mod cli;
mod read;

pub use check::{
    FileReport, Summary, Totals, Verdict, VerdictKind, check_bytes, check_paths, check_source,
};
pub use read::{
    ArchetypeFile, Dialect, Position, ReadError, SECTIONS_AFTER_DEFINITION, SECTIONS_AFTER_HEADER,
    Stage, definition_section, header_section, position, read,
};
