//! [`read`]: one ADL file's text, read whole (`FC6`).
//!
//! The work is cutting, not parsing. Each of `openehr::am`'s readers refuses
//! anything past its own slice (`lib:K15.6`, `lib:K15.7`), so handing one a
//! whole file is a refusal by construction. This module finds the slices by
//! the column-zero section keywords and hands each to the reader that owns
//! it.

use core::fmt;

use openehr::am::{
    Adl2Error, Adl14Error, ArchetypeHrid, CComplexObject, CadlError, OdinError, parse_adl2_header,
    parse_adl14_header, parse_definition,
};
use openehr::base::ArchetypeId;
use openehr::error::ParseError;

/// Every top-level section that can follow `definition` in either ADL
/// dialect. A column-zero line holding exactly one of these ends the
/// `definition` section; anything else is the definition's own text.
///
/// This is `openehr/tests/adl_corpus.rs`'s `SECTION_AFTER_DEFINITION`,
/// verbatim, and has to stay so: `FC6` names that file's rule, and two runs
/// over the same corpus can only be compared if both cut the same text.
pub const SECTIONS_AFTER_DEFINITION: &[&str] = &[
    "rules",
    "terminology",
    "annotations",
    "component_terminologies",
    "invariant",
    "ontology",
];

/// Every top-level section that can follow the header in either dialect: the
/// same column-zero rule, applied one boundary earlier.
///
/// `concept` is deliberately absent. It is part of ADL 1.4's header, and
/// [`openehr::am::parse_adl14_header`] reads it; ADL 2 has no such section,
/// and an ADL 2 header followed by one is refused by
/// [`openehr::am::parse_adl2_header`], by name. Cutting it off here would hide
/// that refusal.
pub const SECTIONS_AFTER_HEADER: &[&str] = &[
    "language",
    "description",
    "definition",
    "rules",
    "terminology",
    "annotations",
    "component_terminologies",
    "invariant",
    "ontology",
];

/// The two dialects a header can be read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dialect {
    /// ADL 2, read by [`openehr::am::parse_adl2_header`].
    Adl2,
    /// ADL 1.4, read by [`openehr::am::parse_adl14_header`].
    Adl14,
}

impl Dialect {
    /// The dialect's name as the CLI prints it: `ADL 2` or `ADL 1.4`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Adl2 => "ADL 2",
            Self::Adl14 => "ADL 1.4",
        }
    }
}

impl fmt::Display for Dialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The stage of [`read`], [`crate::build()`] or [`crate::check_bytes`] that
/// stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// The bytes are not UTF-8, which ADL 2 requires. Reported by
    /// [`crate::check_bytes`] only; [`read`] takes a `&str`.
    Encoding,
    /// A header reader refused the header.
    Header,
    /// No column-zero `definition` line was found.
    DefinitionSection,
    /// [`openehr::am::parse_definition`] refused the `definition` section.
    Definition,
    /// The file is ADL 1.4, which [`crate::build()`] does not convert.
    Dialect,
    /// No column-zero `language` line was found. [`crate::build()`] only.
    LanguageSection,
    /// [`openehr::am::parse_language`] refused the `language` section.
    Language,
    /// [`openehr::am::parse_description`] refused the `description` section.
    /// Never a file's verdict: see [`crate::Built::description`].
    Description,
    /// [`openehr::am::parse_annotations`] refused the optional metadata.
    Annotations,
    /// More than one section has the same role in a build.
    RepeatedSection,
    /// No column-zero `terminology` line was found. [`crate::build()`] only.
    TerminologySection,
    /// [`openehr::am::parse_terminology`] refused the `terminology` section.
    Terminology,
    /// [`openehr::am::parse_component_terminologies`] refused the
    /// `component_terminologies` section.
    ComponentTerminologies,
    /// [`openehr::am::Archetype::new`] refused what the sections make
    /// together.
    Archetype,
}

impl Stage {
    /// The stage's name in the CLI's output, such as `header` or
    /// `definition-section`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Encoding => "encoding",
            Self::Header => "header",
            Self::DefinitionSection => "definition-section",
            Self::Definition => "definition",
            Self::Dialect => "dialect",
            Self::LanguageSection => "language-section",
            Self::Language => "language",
            Self::Description => "description",
            Self::Annotations => "annotations",
            Self::RepeatedSection => "repeated-section",
            Self::TerminologySection => "terminology-section",
            Self::Terminology => "terminology",
            Self::ComponentTerminologies => "component-terminologies",
            Self::Archetype => "archetype",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What [`read`] read: the header and the `definition` section, and nothing
/// else. [`crate::build()`] goes on to an [`openehr::am::Archetype`].
#[derive(Debug, Clone, PartialEq)]
pub struct ArchetypeFile {
    /// The dialect the header was read as.
    pub dialect: Dialect,
    /// The `adl_version` the header's metadata declares, if it declares one.
    /// Carried, not enforced, on the terms `lib:K15.2` sets.
    pub adl_version: Option<String>,
    /// The `rm_release` the header's metadata declares, on the same terms.
    pub rm_release: Option<String>,
    /// The archetype's own identifier, from the header.
    pub archetype_id: ArchetypeHrid,
    /// The parent it specialises, from the header's `specialize` clause.
    pub specializes: Option<ArchetypeId>,
    /// ADL 1.4's `concept` code. Always `None` for ADL 2, which has no
    /// `concept` section.
    pub concept: Option<String>,
    /// The `definition` section, as [`openehr::am::parse_definition`] read it.
    pub definition: CComplexObject,
}

/// Why [`read`] or [`crate::build()`] stopped: the stage, and the reader's own error unchanged.
///
/// Keeping the stage and the error apart is the point (`FC6`). A header or
/// definition refusal is `openehr` naming a construct at an offset
/// (`lib:K15.6`); a missing `definition` section is this crate finding no
/// text to give a reader at all, and no reader has said anything.
/// [`ReadError::is_refusal_by_name`] is that distinction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// [`openehr::am::parse_adl2_header`] refused the header.
    Adl2Header(Adl2Error),
    /// [`openehr::am::parse_adl14_header`] refused the header.
    Adl14Header(Adl14Error),
    /// The header was read, and no column-zero `definition` line follows.
    NoDefinitionSection {
        /// The dialect the header was read as.
        dialect: Dialect,
    },
    /// [`openehr::am::parse_definition`] refused the `definition` section.
    Definition {
        /// The dialect the header was read as.
        dialect: Dialect,
        /// The byte offset in the file where the section's text starts; the
        /// error's own offset counts from here.
        section_start: usize,
        /// The parser's error, unchanged.
        error: CadlError,
    },
    /// The file is ADL 1.4, whose `ontology` section and codes are a different
    /// structure. `openehr` does not convert them (`lib:K15.8`), and nor does
    /// this crate.
    NotConverted,
    /// No column-zero `language` line. ADL 2 requires the section, and it says
    /// which language's terms are the original ones.
    NoLanguageSection,
    /// [`openehr::am::parse_language`] refused the `language` section.
    Language {
        /// The byte offset in the file where the section's text starts.
        section_start: usize,
        /// The parser's error, unchanged.
        error: OdinError,
    },
    /// [`openehr::am::parse_description`] refused the `description` section.
    /// [`crate::build()`] never returns this as its own error: it is in
    /// [`crate::Built::description`].
    Description {
        /// The byte offset in the file where the section's text starts.
        section_start: usize,
        /// The parser's error, unchanged.
        error: OdinError,
    },
    /// [`openehr::am::parse_annotations`] refused the metadata.
    /// Reported alongside the archetype in [`crate::Built::annotations`].
    Annotations {
        /// The byte offset in the file where the section's text starts.
        section_start: usize,
        /// The parser's error, unchanged.
        error: OdinError,
    },
    /// Section extraction found a second copy of a section it reads.
    RepeatedSection {
        /// The byte offset of the repeated keyword.
        offset: usize,
        /// Which section was repeated.
        reason: String,
    },
    /// No column-zero `terminology` line.
    NoTerminologySection,
    /// [`openehr::am::parse_terminology`] refused the `terminology` section.
    Terminology {
        /// The byte offset in the file where the section's text starts.
        section_start: usize,
        /// The parser's error, unchanged.
        error: OdinError,
    },
    /// [`openehr::am::parse_component_terminologies`] refused the
    /// `component_terminologies` section.
    ComponentTerminologies {
        /// The byte offset in the file where the section's text starts.
        section_start: usize,
        /// The parser's error, unchanged.
        error: OdinError,
    },
    /// [`openehr::am::Archetype::new`] refused the whole, naming an AOM2 rule
    /// no single section breaks.
    Archetype(ParseError),
}

impl ReadError {
    /// The stage that stopped.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        match self {
            Self::Adl2Header(_) | Self::Adl14Header(_) => Stage::Header,
            Self::NoDefinitionSection { .. } => Stage::DefinitionSection,
            Self::Definition { .. } => Stage::Definition,
            Self::NotConverted => Stage::Dialect,
            Self::NoLanguageSection => Stage::LanguageSection,
            Self::Language { .. } => Stage::Language,
            Self::Description { .. } => Stage::Description,
            Self::Annotations { .. } => Stage::Annotations,
            Self::RepeatedSection { .. } => Stage::RepeatedSection,
            Self::NoTerminologySection => Stage::TerminologySection,
            Self::Terminology { .. } => Stage::Terminology,
            Self::ComponentTerminologies { .. } => Stage::ComponentTerminologies,
            Self::Archetype(_) => Stage::Archetype,
        }
    }

    /// The dialect the header was being read as when reading stopped.
    #[must_use]
    pub const fn dialect(&self) -> Dialect {
        match self {
            Self::Adl2Header(_)
            | Self::NoLanguageSection
            | Self::Language { .. }
            | Self::Description { .. }
            | Self::Annotations { .. }
            | Self::RepeatedSection { .. }
            | Self::NoTerminologySection
            | Self::Terminology { .. }
            | Self::ComponentTerminologies { .. }
            | Self::Archetype(_) => Dialect::Adl2,
            Self::Adl14Header(_) | Self::NotConverted => Dialect::Adl14,
            Self::NoDefinitionSection { dialect } | Self::Definition { dialect, .. } => *dialect,
        }
    }

    /// Whether `openehr` refused, naming what it refused (`lib:K15.6`), rather
    /// than this crate finding nothing to give it.
    ///
    /// Whether the name is the *right* one is a separate question, and not
    /// this crate's to answer: `openehr/spec/corpus.md` records a refusal
    /// under the wrong name as a finding against `openehr` (`lib:A-70`).
    #[must_use]
    pub const fn is_refusal_by_name(&self) -> bool {
        !matches!(
            self,
            Self::NoDefinitionSection { .. }
                | Self::NotConverted
                | Self::RepeatedSection { .. }
                | Self::NoLanguageSection
                | Self::NoTerminologySection
        )
    }

    /// The byte offset in the file where reading stopped, when there is one.
    ///
    /// `None` for a missing section or an unconverted file, which have no
    /// position; for a rule over the whole archetype; and for an offset that does not fit a `usize` once the
    /// section's own start is added: an unknown position, never an invented
    /// one (`RCA-P-3`).
    #[must_use]
    pub fn offset(&self) -> Option<usize> {
        match self {
            Self::RepeatedSection { offset, .. } => Some(*offset),
            Self::Adl2Header(e) => Some(e.offset),
            Self::Adl14Header(e) => Some(e.offset),
            Self::NoDefinitionSection { .. }
            | Self::NotConverted
            | Self::NoLanguageSection
            | Self::NoTerminologySection
            | Self::Archetype(_) => None,
            Self::Definition {
                section_start,
                error,
                ..
            } => section_start.checked_add(error.offset),
            Self::Language {
                section_start,
                error,
            }
            | Self::Annotations {
                section_start,
                error,
            }
            | Self::Description {
                section_start,
                error,
            }
            | Self::Terminology {
                section_start,
                error,
            }
            | Self::ComponentTerminologies {
                section_start,
                error,
            } => section_start.checked_add(error.offset),
        }
    }

    /// The reader's own reason, or this crate's where no reader was reached.
    /// For [`Self::Archetype`] it is the AOM2 rule's name; the error itself
    /// also carries the code that broke it.
    #[must_use]
    pub fn reason(&self) -> &str {
        match self {
            Self::RepeatedSection { reason, .. } => reason,
            Self::Adl2Header(e) => &e.reason,
            Self::Adl14Header(e) => &e.reason,
            Self::NoDefinitionSection { .. } => {
                "no `definition` line at column zero, so there is no definition section to read"
            }
            Self::Definition { error, .. } => &error.reason,
            Self::NotConverted => {
                "an ADL 1.4 file is not converted to an ADL 2 archetype (lib:K15.8)"
            }
            Self::NoLanguageSection => {
                "no `language` line at column zero, so there is no original language"
            }
            Self::NoTerminologySection => {
                "no `terminology` line at column zero, so there are no terms"
            }
            Self::Language { error, .. }
            | Self::Annotations { error, .. }
            | Self::Description { error, .. }
            | Self::Terminology { error, .. }
            | Self::ComponentTerminologies { error, .. } => &error.reason,
            Self::Archetype(error) => error.reason,
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (stage, dialect) = (self.stage(), self.dialect());
        match self.offset() {
            // The rule's name alone would not say which code broke it.
            _ if let Self::Archetype(error) = self => write!(f, "{stage} ({dialect}): {error}"),
            Some(offset) => write!(
                f,
                "{stage} ({dialect}) at offset {offset}: {}",
                self.reason()
            ),
            None => write!(f, "{stage} ({dialect}): {}", self.reason()),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Adl2Header(e) => Some(e),
            Self::Adl14Header(e) => Some(e),
            Self::NoDefinitionSection { .. }
            | Self::RepeatedSection { .. }
            | Self::NotConverted
            | Self::NoLanguageSection
            | Self::NoTerminologySection => None,
            Self::Definition { error, .. } => Some(error),
            Self::Language { error, .. }
            | Self::Annotations { error, .. }
            | Self::Description { error, .. }
            | Self::Terminology { error, .. }
            | Self::ComponentTerminologies { error, .. } => Some(error),
            Self::Archetype(error) => Some(error),
        }
    }
}

/// A 1-based line and column (in characters) in a file's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, counting from 1.
    pub line: usize,
    /// The column in characters, counting from 1.
    pub column: usize,
}

/// The line and column of a byte `offset` in `source`.
///
/// `None` when the offset is past the end of `source` or not on a character
/// boundary: a position that cannot be computed is absent, not guessed.
///
/// # Examples
///
/// ```
/// use openehr_archetype::{Position, position};
///
/// assert_eq!(position("ab\ncd", 4), Some(Position { line: 2, column: 2 }));
/// assert_eq!(position("ab", 9), None);
/// ```
#[must_use]
pub fn position(source: &str, offset: usize) -> Option<Position> {
    let before = source.get(..offset)?;
    let line = before.matches('\n').count().checked_add(1)?;
    let last_line = before.rsplit('\n').next()?;
    let column = last_line.chars().count().checked_add(1)?;
    Some(Position { line, column })
}

/// Each line of `source` with the byte offset it starts at, its terminator
/// included, so offsets stay offsets into the file as written (CRLF too).
pub(crate) fn lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    source.split_inclusive('\n').scan(0_usize, |next, line| {
        let at = *next;
        // Cannot overflow: the sum is bounded by `source.len()`. Ending the
        // walk if it did is still correct rather than a wrapped offset.
        *next = next.checked_add(line.len())?;
        Some((at, line))
    })
}

/// Whether `line` is the section keyword `keyword` at column zero.
///
/// `trim_end` and nothing else, as `openehr/tests/adl_corpus.rs` does: a
/// keyword with leading whitespace is the previous section's text, and a
/// trailing `\r` or space is a line ending.
pub(crate) fn is_keyword_line(line: &str, keywords: &[&str]) -> bool {
    keywords.contains(&line.trim_end())
}

/// The header: everything before the first column-zero line in
/// [`SECTIONS_AFTER_HEADER`], or the whole text if there is none.
///
/// # Examples
///
/// ```
/// let source = "archetype\n    openEHR-EHR-CLUSTER.x.v1.0.0\nlanguage\n    x\n";
/// assert_eq!(openehr_archetype::header_section(source), "archetype\n    openEHR-EHR-CLUSTER.x.v1.0.0\n");
/// ```
#[must_use]
pub fn header_section(source: &str) -> &str {
    let end = lines(source)
        .find(|(_, line)| is_keyword_line(line, SECTIONS_AFTER_HEADER))
        .map_or(source.len(), |(at, _)| at);
    // `end` is a line start, so always a character boundary.
    source.get(..end).unwrap_or(source)
}

/// The `definition` section: the byte offset its text starts at, and the
/// text from the line after the first column-zero `definition` line up to the
/// next column-zero line in [`SECTIONS_AFTER_DEFINITION`], or the end.
///
/// The rule is `openehr/tests/adl_corpus.rs`'s (`FC6`). An extraction that
/// misses the true boundary hands [`openehr::am::parse_definition`] a
/// truncated or overlong text, which it refuses: never a partial parse
/// (`lib:K15.7`).
///
/// # Examples
///
/// ```
/// let source = "archetype\n    x\ndefinition\n    CLUSTER[id1]\nterminology\n";
/// let (start, text) = openehr_archetype::definition_section(source).unwrap();
/// assert_eq!(text, "    CLUSTER[id1]\n");
/// assert_eq!(&source[start..start + text.len()], text);
/// assert_eq!(openehr_archetype::definition_section("archetype\n    x\n"), None);
/// ```
#[must_use]
pub fn definition_section(source: &str) -> Option<(usize, &str)> {
    section(source, "definition", SECTIONS_AFTER_DEFINITION)
}

/// The section `name`: where its text starts, and the text up to the next
/// column-zero line in `ends`, or the end.
pub(crate) fn section<'a>(source: &'a str, name: &str, ends: &[&str]) -> Option<(usize, &'a str)> {
    let mut rest = lines(source);
    let (at, line) = rest.by_ref().find(|(_, line)| line.trim_end() == name)?;
    let start = at.checked_add(line.len())?;
    let end = rest
        .find(|(_, line)| is_keyword_line(line, ends))
        .map_or(source.len(), |(at, _)| at);
    Some((start, source.get(start..end)?))
}

/// The value the header's `(...)` metadata declares for `name`, if any.
fn declared(header: &str, name: &str) -> Option<String> {
    let text = header.trim_start();
    let keyword_end = text.find(|c: char| c.is_whitespace() || c == '(')?;
    let meta = text.get(keyword_end..)?.trim_start().strip_prefix('(')?;
    let (meta, _) = meta.split_once(')')?;
    meta.split(';').find_map(|item| {
        let (key, value) = item.split_once('=')?;
        (key.trim() == name).then(|| value.trim().to_owned())
    })
}

/// Which header reader to use.
///
/// This chooses a reader; it decides nothing about the file (`FC1`). A
/// declared `adl_version` is believed: `1.4` selects ADL 1.4, and anything
/// else ADL 2 — ADL 1.5 was ADL 2's pre-release name. With no declaration,
/// a column-zero `concept` line selects ADL 1.4, because it is the one
/// header section ADL 2 removed (`openehr::am`'s `adl2` module
/// documentation). A wrong choice cannot turn into a pass: the chosen reader
/// refuses what it does not read, by name.
fn dialect_of(header: &str, adl_version: Option<&str>) -> Dialect {
    let adl14 = match adl_version {
        Some(version) => version.starts_with("1.4"),
        None => lines(header).any(|(_, line)| line.trim_end() == "concept"),
    };
    if adl14 { Dialect::Adl14 } else { Dialect::Adl2 }
}

/// Reads one ADL file's text: the header with its dialect's reader, then the
/// `definition` section with [`openehr::am::parse_definition`] (`FC6`).
///
/// The stages run in file order and the first refusal ends the read. Nothing
/// is returned unless every stage succeeded: never a partial parse
/// (`lib:K15.7`).
///
/// # Errors
///
/// [`ReadError`], naming the stage and carrying the reader's own error:
/// [`ReadError::Adl2Header`] or [`ReadError::Adl14Header`] when the header is
/// refused, [`ReadError::NoDefinitionSection`] when there is no `definition`
/// line at column zero, and [`ReadError::Definition`] when the section is
/// refused.
///
/// # Examples
///
/// ```
/// use openehr_archetype::{Dialect, ReadError, Stage, read};
///
/// let adl14 = "archetype (adl_version=1.4)
///     openEHR-EHR-CLUSTER.device.v1
/// concept
///     [at0000]
/// definition
///     CLUSTER[at0000] matches {
///         items matches {
///             ELEMENT[at0001]
///         }
///     }
/// ontology
/// ";
/// let file = read(adl14)?;
/// assert_eq!(file.dialect, Dialect::Adl14);
/// assert_eq!(file.concept.as_deref(), Some("at0000"));
///
/// // `_default` is refused by `parse_definition`, by name, and the
/// // refusal keeps the parser's own reason.
/// let refused = read(&adl14.replace("ELEMENT[at0001]", "ELEMENT[at0001] matches {_default = <1>}")).unwrap_err();
/// assert_eq!(refused.stage(), Stage::Definition);
/// assert!(refused.is_refusal_by_name());
/// assert!(refused.reason().contains("default_value"));
/// # Ok::<(), ReadError>(())
/// ```
pub fn read(source: &str) -> Result<ArchetypeFile, ReadError> {
    let header = header_section(source);
    let adl_version = declared(header, "adl_version");
    let dialect = dialect_of(header, adl_version.as_deref());
    let (archetype_id, specializes, concept) = match dialect {
        Dialect::Adl2 => {
            let h = parse_adl2_header(header).map_err(ReadError::Adl2Header)?;
            (h.archetype_id, h.specializes, None)
        }
        Dialect::Adl14 => {
            let h = parse_adl14_header(header).map_err(ReadError::Adl14Header)?;
            (h.archetype_id, h.specializes, Some(h.concept))
        }
    };
    let (section_start, text) =
        definition_section(source).ok_or(ReadError::NoDefinitionSection { dialect })?;
    let definition = parse_definition(text).map_err(|error| ReadError::Definition {
        dialect,
        section_start,
        error,
    })?;
    Ok(ArchetypeFile {
        dialect,
        adl_version,
        rm_release: declared(header, "rm_release"),
        archetype_id,
        specializes,
        concept,
        definition,
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn the_declared_version_is_read_from_the_metadata_only() {
        let v = |h: &str| declared(h, "adl_version");
        assert_eq!(
            v("archetype (adl_version=2.0.6; rm_release=1.1.0)\n x\n").as_deref(),
            Some("2.0.6")
        );
        assert_eq!(
            v("archetype(rm_release=1.1.0;adl_version = 1.4 )\n").as_deref(),
            Some("1.4")
        );
        assert_eq!(
            v("archetype (rm_release=1.1.0; generated)\n").as_deref(),
            None
        );
        assert_eq!(v("archetype\n    x (adl_version=1.4)\n").as_deref(), None);
        assert_eq!(v("archetype (adl_version=1.4\n").as_deref(), None);
        assert_eq!(v("archetype").as_deref(), None);
        assert_eq!(v("").as_deref(), None);
    }

    #[test]
    fn the_dialect_follows_the_declaration_then_the_concept_line() {
        assert_eq!(dialect_of("", Some("1.4")), Dialect::Adl14);
        assert_eq!(dialect_of("", Some("1.4.1")), Dialect::Adl14);
        assert_eq!(dialect_of("concept\n", Some("2.0.6")), Dialect::Adl2);
        assert_eq!(dialect_of("", Some("1.5")), Dialect::Adl2);
        assert_eq!(dialect_of("archetype\nconcept\r\n", None), Dialect::Adl14);
        assert_eq!(dialect_of("archetype\n  concept\n", None), Dialect::Adl2);
        assert_eq!(dialect_of("archetype\n", None), Dialect::Adl2);
    }

    #[test]
    fn lines_carry_their_offsets_and_terminators() {
        let got: Vec<_> = lines("a\r\nbc\nd").collect();
        assert_eq!(got, [(0, "a\r\n"), (3, "bc\n"), (6, "d")]);
        assert_eq!(lines("").count(), 0);
    }

    #[test]
    fn a_keyword_counts_only_at_column_zero() {
        assert!(is_keyword_line("rules\r\n", SECTIONS_AFTER_DEFINITION));
        assert!(is_keyword_line("rules  ", SECTIONS_AFTER_DEFINITION));
        assert!(!is_keyword_line(" rules", SECTIONS_AFTER_DEFINITION));
        assert!(!is_keyword_line("rules matches", SECTIONS_AFTER_DEFINITION));
    }

    #[test]
    fn names_are_stable() {
        assert_eq!(Dialect::Adl2.to_string(), "ADL 2");
        assert_eq!(Dialect::Adl14.to_string(), "ADL 1.4");
        let stages = [
            Stage::Encoding,
            Stage::Header,
            Stage::DefinitionSection,
            Stage::Definition,
            Stage::Dialect,
            Stage::LanguageSection,
            Stage::Language,
            Stage::Description,
            Stage::Annotations,
            Stage::RepeatedSection,
            Stage::TerminologySection,
            Stage::Terminology,
            Stage::ComponentTerminologies,
            Stage::Archetype,
        ];
        // Exhaustive match so adding a Stage variant fails to compile until tested.
        for stage in stages {
            let expected = match stage {
                Stage::Encoding => "encoding",
                Stage::Header => "header",
                Stage::DefinitionSection => "definition-section",
                Stage::Definition => "definition",
                Stage::Dialect => "dialect",
                Stage::LanguageSection => "language-section",
                Stage::Language => "language",
                Stage::Description => "description",
                Stage::Annotations => "annotations",
                Stage::RepeatedSection => "repeated-section",
                Stage::TerminologySection => "terminology-section",
                Stage::Terminology => "terminology",
                Stage::ComponentTerminologies => "component-terminologies",
                Stage::Archetype => "archetype",
            };
            assert_eq!(stage.to_string(), expected);
        }
    }

    #[test]
    fn an_offset_that_does_not_fit_is_unknown_not_wrapped() {
        let error = ReadError::Definition {
            dialect: Dialect::Adl2,
            section_start: usize::MAX,
            error: CadlError {
                offset: 1,
                reason: "r".to_owned(),
            },
        };
        assert_eq!(error.offset(), None);
        assert_eq!(error.to_string(), "definition (ADL 2): r");
    }
}
