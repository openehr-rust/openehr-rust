//! [`check()`]: read, validate, and compare (`FC5`, `FC5a`).

use crate::document::{Document, ReadError, read_with_input};
use crate::lossless::{Loss, compare, unwritten};
use openehr::ValidationReport;

/// What [`check()`] found in a document that was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The document's class, as [`Document::class`] names it.
    pub class: &'static str,
    /// For a version, its data's class, as [`Document::data_class`] names it.
    pub data_class: Option<&'static str>,
    /// Every Reference Model invariant `openehr` found broken.
    pub violations: ValidationReport,
    /// Every member of the input the written form does not reproduce.
    pub losses: Vec<Loss>,
}

impl Report {
    /// No violation and no loss that is a finding. A `_type` left implicit
    /// is reported in [`Report::losses`] and does not count; see
    /// [`crate::LossKind::ImplicitType`].
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty() && self.findings().next().is_none()
    }

    /// The losses that are findings: all of them but a `_type` left implicit.
    pub fn findings(&self) -> impl Iterator<Item = &Loss> {
        self.losses.iter().filter(|loss| loss.kind.is_finding())
    }
}

/// The outcome of checking one text.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The text was not read as a document; see [`ReadError`].
    Refused(ReadError),
    /// The text was read, validated, and compared; the report may be clean.
    Read(Report),
}

impl Verdict {
    /// Clean: read, no violation, and nothing lost. A refused text is never
    /// clean (`FC3`).
    #[must_use]
    pub fn is_clean(&self) -> bool {
        match self {
            Self::Refused(_) => false,
            Self::Read(report) => report.is_clean(),
        }
    }
}

/// Reads a document, validates it with `openehr`, writes it back, and reports
/// every member of the input the written form does not reproduce.
///
/// A clean verdict means: `openehr` read it, found no invariant broken, and
/// writes back every member it had, except `_type` members it leaves
/// implicit, which are listed and not counted.
///
/// Every verdict is `openehr`'s: whether it reads, whether it is valid, and
/// what its writer writes (`FC1`). This function decides only which reader
/// to call and compares the two texts. See [`crate::compare`] for what counts
/// as the same.
///
/// # Examples
///
/// ```
/// use openehr_json::{check, Verdict};
///
/// // A member no `openehr` field names: serde drops it without a word.
/// let text = r#"{"_type": "EHR_STATUS",
///   "name": {"value": "EHR Status"},
///   "archetype_node_id": "openEHR-EHR-EHR_STATUS.generic.v1",
///   "archetype_details": {"archetype_id": {"value": "openEHR-EHR-EHR_STATUS.generic.v1"},
///                         "rm_version": "1.1.0"},
///   "subject": {"_type": "PARTY_SELF"},
///   "is_queryable": true, "is_modifiable": true,
///   "favourite_colour": "green"}"#;
/// let Verdict::Read(report) = check(text) else { panic!("refused") };
/// assert!(report.violations.is_empty());
/// let findings: Vec<String> = report.findings().map(ToString::to_string).collect();
/// assert_eq!(findings, ["missing /favourite_colour"]);
/// assert!(!report.is_clean());
/// ```
#[must_use]
pub fn check(text: &str) -> Verdict {
    match read_with_input(text) {
        Err(error) => Verdict::Refused(error),
        Ok((input, document)) => Verdict::Read(assess(&input, &document)),
    }
}

fn assess(input: &serde_json::Value, document: &Document) -> Report {
    Report {
        class: document.class(),
        data_class: document.data_class(),
        violations: document.validate(),
        losses: document
            .to_value()
            .map_or_else(unwritten, |written| compare(input, &written)),
    }
}
