//! [`openehr_archetype::read`] over archetypes written for the purpose (`FC6`).

use std::error::Error as _;

use openehr_archetype::{
    Dialect, Position, ReadError, Stage, definition_section, header_section, position, read,
};

use crate::fixtures::{ADL2_OK, ADL14_OK, HEADER_ONLY, TEMPLATE, adl2_default_value};

#[test]
fn an_adl2_file_reads_header_and_definition() {
    let file = read(ADL2_OK).unwrap();
    assert_eq!(file.dialect, Dialect::Adl2);
    assert_eq!(file.adl_version.as_deref(), Some("2.0.6"));
    assert_eq!(
        file.archetype_id.to_string(),
        "openEHR-EHR-CLUSTER.device.v1.0.0"
    );
    assert_eq!(file.specializes, None);
    assert_eq!(file.concept, None);
    assert_eq!(file.definition.rm_type_name(), "CLUSTER");
    assert_eq!(file.definition.node_id(), Some("id1"));
}

#[test]
fn an_adl14_file_reads_with_its_concept_and_parent() {
    let file = read(ADL14_OK).unwrap();
    assert_eq!(file.dialect, Dialect::Adl14);
    assert_eq!(file.adl_version.as_deref(), Some("1.4"));
    assert_eq!(file.concept.as_deref(), Some("at0000.1"));
    assert_eq!(
        file.specializes.map(|p| p.to_string()).as_deref(),
        Some("openEHR-EHR-CLUSTER.device.v1")
    );
    assert_eq!(file.definition.node_id(), Some("at0000.1"));
}

#[test]
fn an_undeclared_version_with_a_concept_line_is_read_as_adl14() {
    let source = ADL14_OK.replace("archetype (adl_version=1.4)", "archetype");
    let file = read(&source).unwrap();
    assert_eq!(file.dialect, Dialect::Adl14);
    assert_eq!(file.adl_version, None);
}

#[test]
fn an_undeclared_version_without_one_is_read_as_adl2() {
    let source = ADL2_OK.replace(
        "archetype (adl_version=2.0.6; rm_release=1.1.0)",
        "archetype",
    );
    assert_eq!(read(&source).unwrap().dialect, Dialect::Adl2);
}

#[test]
fn crlf_line_endings_read_the_same() {
    let file = read(&ADL2_OK.replace('\n', "\r\n")).unwrap();
    assert_eq!(file.definition.rm_type_name(), "CLUSTER");
}

#[test]
fn a_definition_at_the_end_of_the_file_reads() {
    let source = ADL2_OK.split("terminology").next().unwrap();
    assert!(read(source).is_ok());
}

#[test]
fn a_header_refusal_is_by_name_and_keeps_the_readers_error() {
    let error = read(TEMPLATE).unwrap_err();
    assert!(matches!(error, ReadError::Adl2Header(_)), "{error:?}");
    assert_eq!(error.stage(), Stage::Header);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(error.is_refusal_by_name());
    assert_eq!(error.offset(), Some(0));
    assert!(error.reason().contains("archetype"), "{error}");
    assert!(
        error
            .to_string()
            .starts_with("header (ADL 2) at offset 0: "),
        "{error}"
    );
    assert!(error.source().is_some());
}

#[test]
fn an_adl14_header_refusal_names_the_adl14_reader() {
    let source = ADL14_OK.replace("[at0000.1]  --", "[id1]  --");
    let error = read(&source).unwrap_err();
    assert!(matches!(error, ReadError::Adl14Header(_)), "{error:?}");
    assert_eq!(error.dialect(), Dialect::Adl14);
    assert_eq!(error.stage(), Stage::Header);
    assert!(error.reason().contains("AT_CODE"), "{error}");
    let offset = error.offset().unwrap();
    assert!(source[offset..].starts_with("id1"), "{offset}");
    assert!(error.source().is_some());
}

#[test]
fn an_adl2_header_with_a_concept_section_is_refused_not_cut() {
    // `concept` is not a header boundary, so the ADL 2 reader sees it and
    // refuses it by name.
    let source = ADL2_OK.replace("\nlanguage", "\nconcept\n    [at0000]\nlanguage");
    let error = read(&source).unwrap_err();
    assert!(matches!(error, ReadError::Adl2Header(_)), "{error:?}");
    assert!(error.reason().contains("K15.5"), "{error}");
}

#[test]
fn no_definition_section_is_a_failure_not_a_refusal() {
    let error = read(HEADER_ONLY).unwrap_err();
    assert_eq!(
        error,
        ReadError::NoDefinitionSection {
            dialect: Dialect::Adl2
        }
    );
    assert_eq!(error.stage(), Stage::DefinitionSection);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(!error.is_refusal_by_name());
    assert_eq!(error.offset(), None);
    assert!(error.source().is_none());
    assert_eq!(
        error.to_string(),
        "definition-section (ADL 2): no `definition` line at column zero, so there is no definition section to read"
    );
}

#[test]
fn an_indented_definition_keyword_is_not_a_section() {
    let source = ADL2_OK.replace("\ndefinition\n", "\n definition\n");
    assert_eq!(definition_section(&source), None);
    assert!(matches!(
        read(&source),
        Err(ReadError::NoDefinitionSection { .. })
    ));
}

#[test]
fn a_definition_refusal_carries_a_file_offset() {
    let source = adl2_default_value();
    let error = read(&source).unwrap_err();
    let ReadError::Definition {
        dialect,
        section_start,
        error: inner,
    } = &error
    else {
        panic!("{error:?}");
    };
    assert_eq!(*dialect, Dialect::Adl2);
    assert!(inner.reason.contains("default_value"), "{inner}");
    let offset = error.offset().unwrap();
    assert_eq!(offset, section_start + inner.offset);
    assert!(
        source[offset..].starts_with("_default"),
        "{}",
        &source[offset..]
    );
    assert_eq!(error.stage(), Stage::Definition);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(error.is_refusal_by_name());
    assert!(error.source().is_some());
    assert!(
        error
            .to_string()
            .starts_with(&format!("definition (ADL 2) at offset {offset}: "))
    );
    assert_eq!(
        position(&source, offset),
        Some(Position {
            line: 13,
            column: 35
        })
    );
}

#[test]
fn a_column_zero_keyword_inside_the_definition_ends_it_and_is_never_a_partial_parse() {
    // The cut follows adl_corpus.rs: `rules` at column zero ends the section,
    // so the parser sees an unclosed object and refuses it (`lib:K15.7`).
    let source = ADL2_OK.replace(
        "            ELEMENT[id2]\n",
        "rules\n            ELEMENT[id2]\n",
    );
    let error = read(&source).unwrap_err();
    assert_eq!(error.stage(), Stage::Definition);
}

#[test]
fn the_header_is_cut_at_the_first_section_keyword() {
    assert_eq!(
        header_section(ADL2_OK),
        "archetype (adl_version=2.0.6; rm_release=1.1.0)\n    openEHR-EHR-CLUSTER.device.v1.0.0\n\n"
    );
    assert_eq!(header_section("archetype\n    x"), "archetype\n    x");
    assert!(header_section(ADL14_OK).contains("concept"));
}

#[test]
fn the_definition_section_is_cut_at_the_next_section_keyword() {
    let (start, text) = definition_section(ADL2_OK).unwrap();
    assert!(text.trim_start().starts_with("CLUSTER[id1]"));
    assert!(!text.contains("terminology"));
    assert_eq!(&ADL2_OK[start..start + text.len()], text);
    let (_, text) = definition_section(ADL14_OK).unwrap();
    assert!(!text.contains("ontology"));
}

#[test]
fn positions_count_lines_and_characters() {
    assert_eq!(position("", 0), Some(Position { line: 1, column: 1 }));
    assert_eq!(position("é\nx", 3), Some(Position { line: 2, column: 1 }));
    assert_eq!(position("éa", 2), Some(Position { line: 1, column: 2 }));
    assert_eq!(position("é", 1), None);
    assert_eq!(position("a", 2), None);
}
