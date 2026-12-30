//! [`openehr_archetype::build`] over archetypes written for the purpose
//! (`FC6b`).

use std::error::Error as _;

use openehr_archetype::{
    Dialect, ReadError, Stage, Verdict, build, build_bytes, build_source, position,
};

use crate::fixtures::{ADL2_BUILDS, ADL2_OK, ADL14_OK, HEADER_ONLY, adl2_default_value};

#[test]
fn an_adl2_file_builds_an_archetype() {
    let built = build(ADL2_BUILDS).unwrap();
    let archetype = &built.archetype;
    assert_eq!(
        archetype.archetype_id().to_string(),
        "openEHR-EHR-CLUSTER.device.v1.0.0"
    );
    assert_eq!(archetype.node_ids(), ["id1", "id2", "id3"]);
    assert_eq!(archetype.undefined_codes(), ["id3"]);
    let term = archetype.terminology().definition("id2").unwrap();
    assert_eq!(term.text(), "Serial number");
    assert_eq!(archetype.parent_archetype_id(), None);
    assert_eq!(built.languages.original_language().code_string(), "en");
    let description = built.description.unwrap().unwrap();
    assert_eq!(description.original_author()["name"], "A. Author");
    assert_eq!(built.unread, ["rules"]);

    // The versions the header declares are carried (`lib:K15.2`).
    let json = serde_json::to_value(archetype).unwrap();
    assert_eq!(json["adl_version"], "2.0.6");
    assert_eq!(json["rm_release"], "1.1.0");
}

#[test]
fn a_specialised_file_names_its_parent() {
    let child = ADL2_BUILDS
        .replace(
            "\nlanguage",
            "\nspecialize\n    openEHR-EHR-CLUSTER.item.v1\n\nlanguage",
        )
        .replace("id1]", "id1.1]")
        .replace("\"id1\"", "\"id1.1\"");
    let archetype = build(&child).unwrap().archetype;
    assert_eq!(
        archetype.parent_archetype_id().map(ToString::to_string),
        Some("openEHR-EHR-CLUSTER.item.v1".to_owned())
    );
    assert_eq!(archetype.specialisation_depth(), 1);
}

/// Each stage, whether `openehr` refused or there was nothing to give it, and
/// the text at the offset reported.
#[test]
fn each_refusal_names_its_stage_and_its_place() {
    let without = |from: &str, to: &str| {
        let (before, rest) = ADL2_BUILDS.split_once(from).unwrap();
        format!("{before}{}", &rest[rest.find(to).unwrap()..])
    };
    let cases = [
        (
            adl2_default_value(),
            Stage::Definition,
            true,
            Some("_default"),
        ),
        (
            HEADER_ONLY.to_owned(),
            Stage::DefinitionSection,
            false,
            None,
        ),
        (ADL14_OK.to_owned(), Stage::Dialect, false, None),
        (
            without("\nlanguage", "\ndescription"),
            Stage::LanguageSection,
            false,
            None,
        ),
        (
            ADL2_BUILDS.replace("[ISO_639-1::en]", "3"),
            Stage::Language,
            true,
            Some("3>"),
        ),
        (
            ADL2_BUILDS
                .split("terminology\n")
                .next()
                .unwrap()
                .to_owned(),
            Stage::TerminologySection,
            false,
            None,
        ),
        (
            ADL2_OK.to_owned(),
            Stage::Terminology,
            true,
            Some("term_definitions"),
        ),
        (
            ADL2_BUILDS
                .replace("OBSERVATION", "CLUSTER")
                .replace("CLUSTER[id1]", "ELEMENT[id1]"),
            Stage::Archetype,
            true,
            None,
        ),
    ];
    for (source, stage, by_name, at) in cases {
        let error = build(&source).unwrap_err();
        assert_eq!(error.stage(), stage, "{error}");
        assert_eq!(error.is_refusal_by_name(), by_name, "{error}");
        let dialect = if stage == Stage::Dialect {
            Dialect::Adl14
        } else {
            Dialect::Adl2
        };
        assert_eq!(error.dialect(), dialect);
        match (error.offset(), at) {
            (Some(offset), Some(at)) => {
                assert!(source[offset..].starts_with(at), "{error}");
            }
            (offset, at) => assert_eq!((offset, at), (None, None), "{error}"),
        }
        assert!(error.to_string().contains(error.reason()), "{error}");
        assert_eq!(error.source().is_some(), by_name, "{error}");

        // The verdict is the same fact, sorted.
        match build_source(&source) {
            Verdict::Refused {
                error: same,
                position: place,
            } => {
                assert!(by_name);
                assert_eq!(place, error.offset().and_then(|o| position(&source, o)));
                assert_eq!(same, error);
            }
            Verdict::Failed {
                stage: same,
                reason,
            } => {
                assert!(!by_name);
                assert_eq!((same, reason.as_str()), (stage, error.reason()));
            }
            other => panic!("{other:?}"),
        }
    }
}

/// `lib:K15.37`: metadata that is refused leaves the archetype built, and the
/// refusal is reported at its place in the file.
#[test]
fn a_refused_description_is_reported_beside_the_archetype() {
    let source = ADL2_BUILDS.replace("lifecycle_state", "state");
    let error = build(&source).unwrap().description.unwrap().unwrap_err();
    assert_eq!(error.stage(), Stage::Description);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(error.is_refusal_by_name() && error.source().is_some());
    assert!(source[error.offset().unwrap()..].starts_with("state ="));
    assert!(error.reason().contains("`state`"), "{error}");
    let Verdict::Built {
        description_refused,
        unread,
        ..
    } = build_source(&source)
    else {
        panic!("expected an archetype");
    };
    assert_eq!(description_refused, Some(error));
    assert_eq!(unread, ["rules"]);

    // No section is not a refusal: AOM2 makes it optional.
    let (before, rest) = ADL2_BUILDS.split_once("description\n").unwrap();
    let without = format!("{before}{}", &rest[rest.find("definition\n").unwrap()..]);
    assert_eq!(build(&without).unwrap().description, None);
}

/// `VARDT` alone would not say which code or class broke the rule.
#[test]
fn an_archetype_wide_refusal_names_what_broke_the_rule() {
    let error = build(&ADL2_BUILDS.replace("CLUSTER[id1]", "ELEMENT[id1]")).unwrap_err();
    assert!(matches!(error, ReadError::Archetype(_)), "{error:?}");
    assert_eq!(error.reason(), "VARDT");
    let text = error.to_string();
    assert!(
        text.starts_with("archetype (ADL 2): ") && text.contains("ELEMENT"),
        "{text}"
    );
}

#[test]
fn bytes_are_decoded_before_they_are_built() {
    let marked = [b"\xEF\xBB\xBF", ADL2_BUILDS.as_bytes()].concat();
    let Verdict::Built {
        unread,
        undefined_codes,
        ..
    } = build_bytes(&marked)
    else {
        panic!("expected an archetype");
    };
    assert_eq!(unread, ["rules"]);
    assert_eq!(undefined_codes, ["id3"]);
    assert!(matches!(
        build_bytes(b"archetype \xa9"),
        Verdict::Failed {
            stage: Stage::Encoding,
            ..
        }
    ));
}

#[test]
fn annotations_are_metadata_and_errors_keep_file_offsets() {
    assert!(build(ADL2_BUILDS).unwrap().annotations.is_none());
    let source = format!(
        "{ADL2_BUILDS}annotations\r\n    documentation = <[\"en\"] = <[\"/subject\"] = <[\"note\"] = <\"Résumé\">>>>\r\n"
    );
    let built = build(&source).unwrap();
    assert_eq!(built.unread, ["rules"]);
    assert_eq!(
        built.annotations.unwrap().unwrap().documentation["en"]["/subject"]["note"],
        "Résumé"
    );

    let bad = source.replace("Résumé\">", "Résumé\",\"extra\">");
    let built = build(&bad).unwrap();
    let error = built.annotations.unwrap().unwrap_err();
    assert_eq!(error.stage(), Stage::Annotations);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(error.is_refusal_by_name() && error.source().is_some());
    assert_eq!(error.offset(), bad.find("<\"Résumé"));
    assert!(error.reason().contains("a string"));
    let Verdict::Built {
        annotations_refused,
        description_refused,
        unread,
        ..
    } = build_source(&bad)
    else {
        panic!("metadata must leave the archetype intact");
    };
    assert_eq!(annotations_refused, Some(error));
    assert!(description_refused.is_none());
    assert_eq!(unread, ["rules"]);
}

#[test]
fn component_terminologies_are_read_and_refusals_keep_file_offsets() {
    assert!(
        build(ADL2_BUILDS)
            .unwrap()
            .component_terminologies
            .is_none()
    );
    let source = format!(
        "{ADL2_BUILDS}component_terminologies\r\n    component_terminologies = <[\"openEHR-EHR-CLUSTER.sub.v1.0.0\"] = <term_definitions = <[\"en\"] = <[\"id1\"] = <text = <\"Sub\">>>>>>\r\n"
    );
    let built = build(&source).unwrap();
    assert_eq!(built.unread, ["rules"]);
    let components = built.component_terminologies.unwrap();
    assert_eq!(
        components["openEHR-EHR-CLUSTER.sub.v1.0.0"]
            .definition("id1")
            .unwrap()
            .text(),
        "Sub"
    );

    let bad = source.replace("component_terminologies =", "other =");
    let error = build(&bad).unwrap_err();
    assert_eq!(error.stage(), Stage::ComponentTerminologies);
    assert_eq!(error.dialect(), Dialect::Adl2);
    assert!(error.is_refusal_by_name() && error.source().is_some());
    assert_eq!(error.offset(), bad.find("other ="));
    assert!(error.reason().contains("OPERATIONAL_TEMPLATE"));
}

#[test]
fn building_does_not_drop_repeated_sections() {
    let original = format!(
        "{ADL2_BUILDS}annotations\ndocumentation = <>\ncomponent_terminologies\ncomponent_terminologies = <>\n"
    );
    for name in [
        "language",
        "description",
        "definition",
        "terminology",
        "annotations",
        "component_terminologies",
    ] {
        let source = format!("{original}{name}  \r\n");
        let error = build(&source).unwrap_err();
        assert_eq!(error.stage(), Stage::RepeatedSection);
        assert_eq!(error.dialect(), Dialect::Adl2);
        assert_eq!(error.offset(), Some(original.len()));
        assert!(error.source().is_none());
        assert_eq!(
            error.to_string(),
            format!(
                "repeated-section (ADL 2) at offset {}: the `{name}` section occurs more than once",
                original.len()
            )
        );
        assert_eq!(
            build_source(&source),
            Verdict::Failed {
                stage: Stage::RepeatedSection,
                reason: format!("at offset {}: {}", original.len(), error.reason()),
            }
        );
    }
}
