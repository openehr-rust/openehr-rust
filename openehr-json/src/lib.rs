//! Canonical openEHR JSON documents: read by `_type`, validated, and checked for
//! what writing them back loses.
//!
//! # Trademarks
//!
//! openEHR® is the registered trademark of the openEHR Foundation and is used
//! with the permission of openEHR International. Use of the trademark does not
//! constitute endorsement of this product by openEHR International or openEHR
//! Foundation.
//!
//! # What it does
//!
//! Three things to one document, each with `openehr`'s own functions:
//!
//! 1. **Read** ([`read()`]). The top-level `_type` chooses `openehr`'s reader for
//!    that class; anything else is refused by name — not JSON, not an object,
//!    no `_type`, or a `_type` this crate does not read (`FC5`). [`CLASSES`] lists
//!    those it does.
//! 2. **Validate** ([`Document::validate`]), with `openehr::validation::Validate`.
//!    serde calls no constructor, so a document read from JSON has had no
//!    other check (`lib:A-23`). Every class read here has a `Validate` impl;
//!    one that did not would not be read, because a class with no validation
//!    must not be reported clean (`FC5`).
//! 3. **Compare** ([`check()`], [`compare()`]). Write the document back and report,
//!    by JSON pointer, every member of the input the written form does not
//!    reproduce (`FC5a`). That is the defect class of `lib:A-101`: serde ignores
//!    a member no field names, so a reader missing a field drops it silently,
//!    and only a comparison against the *input* can see it.
//!
//! [`write()`] prints the written form, and the `openehr-json` binary does all of
//! this from a shell ([`cli`]).
//!
//! ```
//! use openehr_json::{check, read, write, Verdict};
//!
//! let text = r#"{"_type": "CONTRIBUTION",
//!   "uid": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666666"},
//!   "versions": [{"_type": "OBJECT_REF", "namespace": "local", "type": "COMPOSITION",
//!     "id": {"_type": "OBJECT_VERSION_ID",
//!            "value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1"}}],
//!   "audit": {"system_id": "example.org",
//!     "time_committed": {"value": "2026-07-31T09:10:00Z"},
//!     "change_type": {"value": "creation",
//!       "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "249"}},
//!     "committer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"}}}"#;
//!
//! let document = read(text)?;
//! assert_eq!(document.class(), "CONTRIBUTION");
//! assert!(document.validate().is_empty());
//! assert!(write(&document)?.starts_with("{\n  \"_type\": \"CONTRIBUTION\""));
//! assert!(check(text).is_clean());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # What it does not do
//!
//! - **It adds no rule** (`FC1`). Whether a document reads, whether it is
//!   valid, and what it writes back are each `openehr`'s answer. A rule enforced
//!   here and not there would stop applying to anyone calling `openehr` directly.
//!   A defect found here is a finding against `openehr`, registered there.
//! - **No archetype or template conformance.** Validation is Reference-Model
//!   level, as `openehr::validation` is.
//! - **No digest form.** [`write()`] is pretty-printed for people; the bytes a
//!   digest is taken over are `openehr::security::canonical`'s.
//! - **No `VERSIONED_OBJECT`**, which canonical JSON does not exchange as a
//!   document.
//! - **It never prints a clinical value.** A report carries JSON pointers,
//!   invariant names and `openehr`'s fixed details; a `serde_json` message that
//!   quotes the input has the quotation removed ([`ReadError`]).
//!
//! # Requirements
//!
//! `spec/focused-crates/index.md`: `FC1` (inward only, no rule of its own),
//! `FC2` (a library and a binary; exit 0, 1, 2), `FC3` (text by default, `--json`,
//! nothing unread called clean), `FC5` (read by `_type`, refusals by name, no
//! unvalidated class called clean), `FC5a` (losses by JSON pointer), `FC8` (not
//! published).

#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
// The feature gate is consumed only by nightly coverage builds; stable sees
// the attribute but no unstable feature use.
#![cfg_attr(coverage_nightly, allow(unused_features))]
#![forbid(unsafe_code)]

pub mod cli;
mod document;
mod lossless;
mod verdict;

pub use document::{
    CLASSES, Document, NoData, ReadError, VersionDocument, WriteError, read, write,
};
pub use lossless::{Loss, LossKind, compare};
pub use verdict::{Report, Verdict, check};
