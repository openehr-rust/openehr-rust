//! A minimal ADL 2 reader: the archetype header only.
//!
//! # This is not `K15.5`, and does not claim to be
//!
//! `K15.5` requires the crate to parse **ADL 2** into the AOM2 model in
//! full: header, specialisation, language, description, definition, rules,
//! terminology, and annotations. `K15.6`/`K15.7` require that any construct
//! the parser does not implement be a named refusal, never a silent skip or
//! a resync past it.
//!
//! [`parse_header`] reads only `archetype [meta_data] <id> [specialize
//! <id>]` — this archetype's own [`ArchetypeHrid`] and, if present, its
//! parent's [`ArchetypeId`] — checked against the real ADL 2 grammar
//! (`openEHR/adl-antlr`, `adl2.g4`: `authored_archetype: SYM_ARCHETYPE
//! meta_data? archetypeHrid specialize_section? language_section
//! description_section definition_section rules_section? terminology_section
//! annotations_section?`), and refuses everything from `language` onward by
//! name. It cannot build an [`crate::am::Archetype`], for the same reason
//! [`super::adl14::parse_header`] cannot: no `definition`, no `terminology`.
//!
//! # Two different identifier grammars, on purpose
//!
//! The archetype's own line is the lexer's `ARCHETYPE_HRID` token — read as
//! [`ArchetypeHrid`], which models it faithfully (namespace prefix,
//! three-part version, prerelease suffix). The `specialize` line is
//! `archetype_ref: ARCHETYPE_HRID | ARCHETYPE_REF` (`cadl2.g4`) — either
//! form is legal there, but this reader accepts only the narrower
//! [`ArchetypeId`] shape for it, which is neither of the two exactly. See
//! [`super::ArchetypeHrid`]'s own module documentation and `spec/audit.md`
//! **A-49**'s residual for exactly what that leaves open.
//!
//! # ADL 2 has no `concept` section
//!
//! ADL 1.4's header carries a `concept [<at-code>]` line naming the root
//! concept; ADL 2's grammar removes it entirely — the root concept is
//! expressed through the definition's own root node instead, which this
//! reader does not read. So [`Adl2Header`] carries no concept code where
//! [`super::adl14::Adl14Header`] does; that is a real difference between the
//! two ADL versions, not an oversight here.
//!
//! Node identifiers changed too — ADL 2 uses `id1`/`id1.1` rather than ADL
//! 1.4's `at0001`/`ac0001` (with `at`-code support re-added as an
//! alternative in AM 2.4.0's amendment record) — but the header this reader
//! parses does not carry one, so that difference does not surface here.

use super::adl_lexer::{Lexer, Token};
use super::{
    Archetype, ArchetypeHrid, ArchetypeTerminology, OdinError, ResourceAnnotations,
    ResourceDescription, ResourceLanguages, parse_annotations, parse_component_terminologies,
    parse_definition, parse_description, parse_language, parse_rules, parse_terminology,
};
use crate::base::ArchetypeId;
use std::collections::BTreeMap;

/// A failure to read an ADL 2 header.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ADL 2 header error at offset {offset}: {reason}")]
pub struct Adl2Error {
    /// Byte offset into the source where reading stopped.
    pub offset: usize,
    /// What was expected, or what was found and is not supported.
    pub reason: String,
}

impl Adl2Error {
    fn at(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

/// What a minimal ADL 2 header names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adl2Header {
    /// This archetype's own identifier — the header's `ARCHETYPE_HRID`
    /// token, in full (namespace, prerelease suffix, and all).
    pub archetype_id: ArchetypeHrid,
    /// The parent this archetype specialises, if the optional
    /// `specialize_section` is present. Narrower than the grammar allows
    /// there — see the module documentation.
    pub specializes: Option<ArchetypeId>,
}

/// Whether `word` is the specialisation keyword.
///
/// `adl_keywords.g4`, which both grammars import, spells it
/// `'\n'[Ss][Pp][Ee][Cc][Ii][Aa][Ll][Ii][SsZz][Ee]`: case-insensitive, and
/// both the American `specialize` and the British `specialise` (adl-antlr
/// 17cc378). Only `specialize` was read, so 170 files of the public corpus
/// that wrote `specialise` were refused at the header (`lib:A-153`, found
/// by `openehr-archetype`'s corpus run). ADL 2 shares the keyword file with ADL 1.4.
fn is_specialize_keyword(word: &str) -> bool {
    word.eq_ignore_ascii_case("specialize") || word.eq_ignore_ascii_case("specialise")
}

fn expect_word(lexer: &mut Lexer<'_>, want: &str) -> Result<(), Adl2Error> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Word(w)) if w.eq_ignore_ascii_case(want) => Ok(()),
        Some(other) => Err(Adl2Error::at(
            offset,
            format!("expected `{want}`, found {other}"),
        )),
        None => Err(Adl2Error::at(
            offset,
            format!("expected `{want}`, found end of input"),
        )),
    }
}

fn expect_id(lexer: &mut Lexer<'_>, what: &'static str) -> Result<String, Adl2Error> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Word(w)) => Ok(w),
        Some(other) => Err(Adl2Error::at(
            offset,
            format!("expected {what}, found {other}"),
        )),
        None => Err(Adl2Error::at(
            offset,
            format!("expected {what}, found end of input"),
        )),
    }
}

fn expect_archetype_hrid(
    lexer: &mut Lexer<'_>,
    what: &'static str,
) -> Result<ArchetypeHrid, Adl2Error> {
    let id_text = expect_id(lexer, what)?;
    id_text.parse().map_err(|_| {
        Adl2Error::at(
            lexer.offset() - id_text.len(),
            format!("`{id_text}` is not a valid ARCHETYPE_HRID"),
        )
    })
}

fn expect_archetype_id(
    lexer: &mut Lexer<'_>,
    what: &'static str,
) -> Result<ArchetypeId, Adl2Error> {
    let id_text = expect_id(lexer, what)?;
    id_text.parse().map_err(|_| {
        Adl2Error::at(
            lexer.offset() - id_text.len(),
            format!(
                "`{id_text}` does not parse as this reader's ArchetypeId — narrower than the \
                 `archetype_ref: ARCHETYPE_HRID | ARCHETYPE_REF` grammar allows here, see the \
                 module documentation"
            ),
        )
    })
}

/// Reads an ADL 2 archetype's header: `archetype`, optional `meta_data`,
/// the archetype's own identifier, and an optional `specialize` clause.
///
/// Refuses, naming the offset, as soon as it reaches anything past the
/// header — `language_section` is the next, mandatory production in the
/// real grammar, and this reader implements none of it (see the module
/// documentation for why).
///
/// # Errors
///
/// Returns [`Adl2Error`] if the header does not match `archetype
/// meta_data? <id> (specialize <id>)?`, or if anything follows it.
///
/// # Examples
///
/// ```
/// use openehr::am::parse_adl2_header;
///
/// let header = parse_adl2_header(
///     "archetype (adl_version=2.0.6; rm_release=1.1.0)\n    openEHR-EHR-OBSERVATION.blood_pressure.v2.1.0\n",
/// )?;
/// assert_eq!(header.archetype_id.to_string(), "openEHR-EHR-OBSERVATION.blood_pressure.v2.1.0");
/// assert!(header.specializes.is_none());
///
/// // `language` is where the real grammar continues; this reader stops there,
/// // and says so rather than returning a header that looks complete.
/// assert!(parse_adl2_header(
///     "archetype\n    openEHR-EHR-OBSERVATION.blood_pressure.v2.1.0\nlanguage\n",
/// ).is_err());
/// assert!(parse_adl2_header("template\n    openEHR-EHR-COMPOSITION.t.v1.0.0\n").is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse_header(source: &str) -> Result<Adl2Header, Adl2Error> {
    let mut lexer = Lexer::new(source);

    expect_word(&mut lexer, "archetype")?;

    // `meta_data`: `(adl_version=2.4.0; uid=...; ...)`, optional.
    if lexer.peek_symbol_is('(') {
        lexer
            .skip_parenthesised()
            .map_err(|offset| Adl2Error::at(offset, "unterminated `(...)` metadata"))?;
    }

    let archetype_id = expect_archetype_hrid(&mut lexer, "an archetype identifier")?;

    // `specialize_section`: `specialize <parent-id>`, optional.
    let specializes = if lexer.peek_word().is_some_and(is_specialize_keyword) {
        // The keyword was just peeked, so this consumes exactly it.
        lexer.next();
        Some(expect_archetype_id(
            &mut lexer,
            "the specialised archetype's identifier",
        )?)
    } else {
        None
    };

    // Everything past here is `language_section` onward, per `K15.6`/
    // `K15.7`: named, not silently stopped short of.
    if !lexer.at_end() {
        return Err(Adl2Error::at(
            lexer.offset(),
            "the header is the last thing this reader parses; `language`, \
             `description`, `definition`, `rules`, `terminology`, and \
             `annotations` are outside the header (K15.5)",
        ));
    }

    Ok(Adl2Header {
        archetype_id,
        specializes,
    })
}

/// A whole ADL 2 archetype document read by [`parse_adl2`] (`K15.49`).
#[derive(Debug, Clone, PartialEq)]
pub struct Adl2Document {
    /// The built archetype, with its parent if specialised.
    pub archetype: Archetype,
    /// The `language` section.
    pub languages: ResourceLanguages,
    /// The optional `description` section. `None` too when it is refused: see
    /// [`refused_metadata`](Self::refused_metadata).
    pub description: Option<ResourceDescription>,
    /// The optional `annotations` section, on the same terms.
    pub annotations: Option<ResourceAnnotations>,
    /// The optional `component_terminologies` section.
    pub component_terminologies: Option<BTreeMap<String, ArchetypeTerminology>>,
    /// Why `description` or `annotations` was refused, in that order. They constrain
    /// no record, so the archetype is kept without them (`K15.37`, `K15.47`). Empty
    /// when each one the document has was read.
    pub refused_metadata: Vec<Adl2Error>,
}

const ADL2_SECTIONS: &[&str] = &[
    "language",
    "description",
    "definition",
    "rules",
    "terminology",
    "annotations",
    "component_terminologies",
];

/// Reads a whole ADL 2 archetype document (`K15.49`).
///
/// Splits top-level sections at column-zero keywords and parses the header,
/// `language`, optional `description`, `definition`, `terminology`, optional
/// `annotations`, and optional `component_terminologies` into an
/// [`Adl2Document`]. A `description` or `annotations` it refuses is left out, and
/// the reason is in [`Adl2Document::refused_metadata`].
///
/// # Errors
///
/// Returns [`Adl2Error`] at the offending byte offset if the header or any
/// other section is malformed, if a section is repeated, if a required section (`language`, `definition`,
/// `terminology`) is missing, or if [`Archetype::new`] refuses the assembled
/// archetype (`K15.7`).
///
/// # Examples
///
/// ```
/// let doc = openehr::am::parse_adl2(
///     r#"archetype (adl_version=2.0.6; rm_release=1.1.0)
///     openEHR-EHR-CLUSTER.device.v1.0.0
///
/// language
///     original_language = <[ISO_639-1::en]>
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
/// "#,
/// )?;
/// assert_eq!(doc.archetype.terminology().definition("id1").unwrap().text(), "Device");
/// assert_eq!(doc.languages.original_language().code_string(), "en");
/// # Ok::<(), openehr::am::Adl2Error>(())
/// ```
pub fn parse_adl2(source: &str) -> Result<Adl2Document, Adl2Error> {
    let mut headers: Vec<(&'static str, usize, usize)> = Vec::new();
    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n', ' ', '\t']);
        if let Some(&name) = ADL2_SECTIONS.iter().find(|&&k| k == trimmed) {
            if headers.iter().any(|(seen, _, _)| *seen == name) {
                return Err(Adl2Error::at(offset, format!("repeated `{name}` section")));
            }
            headers.push((name, offset, offset + line.len()));
        }
        offset += line.len();
    }

    let header_end = headers.first().map_or(source.len(), |&(_, start, _)| start);
    let header = parse_header(&source[..header_end])?;

    let mut sections: BTreeMap<&'static str, (usize, &str)> = BTreeMap::new();
    for (i, &(name, _, content_start)) in headers.iter().enumerate() {
        let content_end = headers
            .get(i + 1)
            .map_or(source.len(), |&(_, next_start, _)| next_start);
        sections.insert(name, (content_start, &source[content_start..content_end]));
    }

    let require = |name: &'static str| -> Result<(usize, &str), Adl2Error> {
        sections.get(name).copied().ok_or_else(|| {
            Adl2Error::at(source.len(), format!("missing required `{name}` section"))
        })
    };

    let (lang_start, lang_text) = require("language")?;
    let languages =
        parse_language(lang_text).map_err(|e| Adl2Error::at(lang_start + e.offset, e.reason))?;

    let mut refused_metadata = Vec::new();
    let mut refused = |start, e: OdinError| {
        refused_metadata.push(Adl2Error::at(start + e.offset, e.reason));
    };
    let description = sections
        .get("description")
        .and_then(|&(start, text)| parse_description(text).map_err(|e| refused(start, e)).ok());
    let annotations = sections
        .get("annotations")
        .and_then(|&(start, text)| parse_annotations(text).map_err(|e| refused(start, e)).ok());

    let (def_start, def_text) = require("definition")?;
    let definition =
        parse_definition(def_text).map_err(|e| Adl2Error::at(def_start + e.offset, e.reason))?;

    let rules = sections
        .get("rules")
        .map(|&(start, text)| {
            parse_rules(text).map_err(|e| Adl2Error::at(start + e.offset, e.reason))
        })
        .transpose()?
        .unwrap_or_default();

    let (term_start, term_text) = require("terminology")?;
    let original_lang = languages.original_language().code_string();
    let terminology = parse_terminology(term_text, original_lang)
        .map_err(|e| Adl2Error::at(term_start + e.offset, e.reason))?;

    let component_terminologies = sections
        .get("component_terminologies")
        .map(|&(start, text)| {
            parse_component_terminologies(text, original_lang)
                .map_err(|e| Adl2Error::at(start + e.offset, e.reason))
        })
        .transpose()?;

    let mut archetype = Archetype::new(header.archetype_id, definition, terminology)
        .map_err(|e| Adl2Error::at(0, e.to_string()))?
        .with_rules(rules);
    if let Some(parent) = header.specializes {
        archetype = archetype.specialising(parent);
    }

    Ok(Adl2Document {
        archetype,
        languages,
        description,
        annotations,
        component_terminologies,
        refused_metadata,
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn reads_a_bare_header() {
        let header =
            parse_header("archetype\n\topenEHR-EHR-OBSERVATION.blood_pressure.v2\n").unwrap();
        assert_eq!(
            header.archetype_id.to_string(),
            "openEHR-EHR-OBSERVATION.blood_pressure.v2"
        );
        assert_eq!(header.specializes, None);
    }

    #[test]
    fn reads_meta_data_and_specialisation() {
        let source = "archetype (adl_version=2.4.0; uid=b5f2a220-5967-4d0c-b246-static)\n\
                       \topenEHR-EHR-OBSERVATION.blood_pressure.v2\n\
                       specialize\n\topenEHR-EHR-OBSERVATION.blood_pressure.v1\n";
        let header = parse_header(source).unwrap();
        assert_eq!(
            header.specializes.map(|id| id.to_string()),
            Some("openEHR-EHR-OBSERVATION.blood_pressure.v1".to_owned())
        );
    }

    /// `lib:A-153`: `adl_keywords.g4` reads the keyword in either spelling
    /// and any case, so `specialise` and `SPECIALISE` name the parent too.
    #[test]
    fn the_british_spelling_of_specialize_names_the_parent_too() {
        for keyword in ["specialise", "SPECIALISE", "Specialize"] {
            let source = format!(
                "archetype (adl_version=2.4.0)\n\topenEHR-EHR-OBSERVATION.blood_pressure.v2\n\
                 {keyword}\n\topenEHR-EHR-OBSERVATION.blood_pressure.v1\n"
            );
            let header = parse_header(&source).unwrap();
            assert_eq!(
                header.specializes.map(|id| id.to_string()),
                Some("openEHR-EHR-OBSERVATION.blood_pressure.v1".to_owned()),
                "{keyword}"
            );
        }
        // Not any word with that stem: `specialised` is still refused.
        assert!(
            parse_header(
                "archetype\n\topenEHR-EHR-OBSERVATION.bp.v2\nspecialised\n\topenEHR-EHR-OBSERVATION.bp.v1\n"
            )
            .is_err()
        );
    }

    /// ADL 2 has no `concept` section — confirming the absence is
    /// deliberate, not a stalled parser: a source shaped like ADL 1.4's
    /// header (with a trailing `concept [at0000]`) is refused, naming the
    /// offset where the unexpected `concept` token sits, not silently
    /// accepted as if this reader recognised it.
    #[test]
    fn a_trailing_concept_section_is_refused_not_silently_accepted() {
        let source =
            "archetype\n\topenEHR-EHR-OBSERVATION.blood_pressure.v1\nconcept\n\t[at0000]\n";
        let err = parse_header(source).unwrap_err();
        assert!(err.reason.contains("K15.5"), "{err}");
    }

    /// A bad identifier is refused at its first byte, not past it.
    #[test]
    fn a_refused_identifier_is_pointed_at_from_its_start() {
        for (source, token) in [
            (
                "archetype\n\topenEHR-EHR-OBSERVATION.bp\n",
                "openEHR-EHR-OBSERVATION.bp",
            ),
            (
                "archetype\n\topenEHR-EHR-OBSERVATION.bp.v2\nspecialize\n\tparent\n",
                "parent",
            ),
        ] {
            let err = parse_header(source).unwrap_err();
            assert_eq!(
                &source[err.offset..][..token.len()],
                token,
                "{source:?}: {err}"
            );
        }
    }

    #[test]
    fn a_malformed_archetype_id_is_refused_naming_it() {
        let err = parse_header("archetype\n\tnot an archetype id\n").unwrap_err();
        assert!(err.reason.contains("ARCHETYPE_HRID"), "{err}");
    }

    #[test]
    fn missing_archetype_id_is_refused_not_defaulted() {
        let err = parse_header("archetype\n").unwrap_err();
        assert!(err.reason.contains("end of input"), "{err}");
    }

    #[test]
    fn token_and_parent_identifier_errors_name_what_was_found() {
        let mut lexer = Lexer::new("[");
        let err = expect_word(&mut lexer, "archetype").unwrap_err();
        assert!(err.reason.contains("found `[`"), "{err}");

        let mut lexer = Lexer::new("");
        let err = expect_word(&mut lexer, "archetype").unwrap_err();
        assert!(err.reason.contains("end of input"), "{err}");

        let mut lexer = Lexer::new("[");
        let err = expect_id(&mut lexer, "an identifier").unwrap_err();
        assert!(err.reason.contains("found `[`"), "{err}");

        let mut lexer = Lexer::new("not-an-archetype-id");
        let err = expect_archetype_id(&mut lexer, "a parent identifier").unwrap_err();
        assert!(err.reason.contains("narrower"), "{err}");
    }

    #[test]
    fn unterminated_metadata_is_refused_at_the_end() {
        let err = parse_header("archetype (adl_version=2.4.0").unwrap_err();
        assert!(err.reason.contains("unterminated"), "{err}");
        assert_eq!(err.offset, "archetype (adl_version=2.4.0".len());
    }
}
