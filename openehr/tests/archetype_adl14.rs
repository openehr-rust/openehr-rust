//! Integration tests for ADL 1.4 body conversion and provenance
//! (`K15.8`, `K15.9`, `K15.52`).

use openehr::am::{ConversionProvenance, convert_adl14, validate_against_archetype};
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;

const SAMPLE_ADL14: &str = r#"archetype (adl_version=1.4)
    openEHR-EHR-CLUSTER.device.v1

concept
    [at0000]

language
    original_language = <[ISO_639-1::en]>
    translations = <
        ["de"] = <
            language = <[ISO_639-1::de]>
            author = <["name"] = <"Translator">>
        >
    >

description
    original_author = <["name"] = <"Author">>
    lifecycle_state = <"published">
    details = <
        ["en"] = <
            language = <[ISO_639-1::en]>
            purpose = <"Record a device.">
        >
    >

definition
    CLUSTER[at0000] matches {
        items cardinality matches {1..*; unordered} matches {
            ELEMENT[at0001] occurrences matches {1} matches {
                value matches {
                    DV_TEXT[at0002] matches {
                        value matches {"Pump"}
                    }
                }
            }
        }
    }

ontology
    terminologies_available = <"SNOMED-CT", "LOINC">
    term_definitions = <
        ["en"] = <
            items = <
                ["at0000"] = <
                    text = <"Device">
                    description = <"A medical device.">
                    comment = <"General">
                >
                ["at0001"] = <
                    text = <"Device name">
                    description = <"Name of device.">
                >
            >
        >
        ["de"] = <
            items = <
                ["at0000"] = <
                    text = <"Geraet">
                >
                ["at0001"] = <
                    text = <"Geraetename">
                >
            >
        >
    >
    constraint_definitions = <
        ["en"] = <
            items = <
                ["ac0001"] = <
                    text = <"Device type">
                >
            >
        >
        ["de"] = <
            items = <
                ["ac0001"] = <
                    text = <"Geraetetyp">
                >
            >
        >
    >
    term_bindings = <
        ["SNOMED-CT"] = <
            items = <
                ["at0000"] = <[SNOMED-CT::49062001]>
                ["at0002"] = <[SNOMED-CT(2003)::12345]>
            >
        >
        ["LOINC"] = <
            items = <
                ["at0001"] = <http://loinc.org/id/1234-5>
            >
        >
    >
"#;

#[test]
fn converts_adl14_body_ontology_bindings_and_records_sha256_provenance() {
    let converted = convert_adl14(SAMPLE_ADL14).unwrap();
    assert_eq!(
        converted.archetype.archetype_id().to_string(),
        "openEHR-EHR-CLUSTER.device.v1"
    );
    assert_eq!(converted.languages.original_language().code_string(), "en");
    assert!(converted.description.is_some());

    let term = converted
        .archetype
        .terminology()
        .definition("at0000")
        .unwrap();
    assert_eq!(term.text(), "Device");
    assert_eq!(term.description(), Some("A medical device."));
    assert_eq!(
        term.other_items().get("comment").map(String::as_str),
        Some("General")
    );
    assert_eq!(
        converted
            .archetype
            .terminology()
            .definition("ac0001")
            .unwrap()
            .text(),
        "Device type"
    );
    assert_eq!(
        converted.archetype.terminology().bindings()["SNOMED-CT"]["at0000"],
        "[SNOMED-CT::49062001]"
    );
    assert_eq!(
        converted.archetype.terminology().bindings()["SNOMED-CT"]["at0002"],
        "[SNOMED-CT(2003)::12345]"
    );
    assert_eq!(
        converted.archetype.terminology().bindings()["LOINC"]["at0001"],
        "http://loinc.org/id/1234-5"
    );

    // Provenance is deterministic and round-trips through JSON.
    assert_eq!(converted.provenance.source_syntax, "ADL 1.4");
    assert_eq!(converted.provenance.source_digest.len(), 64);
    assert!(
        converted
            .provenance
            .source_digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_eq!(converted.provenance.conversions.len(), 4);
    let prov_json = serde_json::to_string(&converted.provenance).unwrap();
    let prov_back: ConversionProvenance = serde_json::from_str(&prov_json).unwrap();
    assert_eq!(prov_back, converted.provenance);

    // Converted archetype validates real RM data directly.
    let cluster: Cluster = serde_json::from_str(
        r#"{
            "name": {"value": "Device"},
            "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1",
            "items": [{
                "_type": "ELEMENT",
                "name": {"value": "Device name"},
                "archetype_node_id": "at0001",
                "value": {"_type": "DV_TEXT", "value": "Pump"}
            }]
        }"#,
    )
    .unwrap();
    assert!(validate_against_archetype(&converted.archetype, cluster.as_node()).is_conformant());

    // Specialised ADL 1.4 archetype with single-string terminologies_available.
    let specialised = r#"archetype (adl_version=1.4)
    openEHR-EHR-CLUSTER.device-pump.v1
specialize
    openEHR-EHR-CLUSTER.device.v1
concept
    [at0000.1]
language
    original_language = <[ISO_639-1::en]>
definition
    CLUSTER[at0000.1]
ontology
    terminologies_available = <"SNOMED-CT">
    term_definitions = <
        ["en"] = <
            items = <
                ["at0000.1"] = <text = <"Pump">>
            >
        >
    >
"#;
    let spec_conv = convert_adl14(specialised).unwrap();
    assert_eq!(
        spec_conv
            .archetype
            .parent_archetype_id()
            .map(ToString::to_string)
            .as_deref(),
        Some("openEHR-EHR-CLUSTER.device.v1")
    );
}

#[test]
fn adl14_conversion_refuses_unsupported_and_malformed_constructs_by_name() {
    let base = r#"archetype (adl_version=1.4)
    openEHR-EHR-CLUSTER.device.v1
concept
    [at0000]
language
    original_language = <[ISO_639-1::en]>
definition
    CLUSTER[at0000]
ontology
    term_definitions = <
        ["en"] = <
            items = <
                ["at0000"] = <text = <"Device">>
            >
        >
    >
"#;

    // 1. Repeated section.
    let repeated = format!("{base}language\n    original_language = <[ISO_639-1::en]>\n");
    let err = convert_adl14(&repeated).unwrap_err();
    assert!(err.reason.contains("repeated `language`"), "{err}");

    // 2. invariant section refused by name (K15.9, K15.10).
    let with_inv = format!("{base}invariant\n    true\n");
    let err = convert_adl14(&with_inv).unwrap_err();
    assert!(err.reason.contains("invariant"), "{err}");

    // 3. revision_history section refused by name (K15.9).
    let with_rev = format!("{base}revision_history\n    revision_history = <\"1\">\n");
    let err = convert_adl14(&with_rev).unwrap_err();
    assert!(err.reason.contains("revision_history"), "{err}");

    // 4. Missing required sections.
    let no_ont = "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\n";
    let err = convert_adl14(no_ont).unwrap_err();
    assert!(err.reason.contains("missing required `ontology`"), "{err}");

    // 5. Concept mismatch with definition root node_id.
    let mismatch = base.replace("CLUSTER[at0000]", "CLUSTER[at0001]");
    let err = convert_adl14(&mismatch).unwrap_err();
    assert!(err.reason.contains("does not match concept"), "{err}");

    // 6. constraint_bindings refused by name (K15.9).
    let with_cb = format!(
        "{base}    constraint_bindings = <[\"SNOMED-CT\"] = <items = <[\"ac0001\"] = <http://example.org>>>>\n"
    );
    let err = convert_adl14(&with_cb).unwrap_err();
    assert!(err.reason.contains("constraint_bindings"), "{err}");

    // 7. Unknown ontology attribute refused by name.
    let with_unknown = format!("{base}    unknown_attr = <\"x\">\n");
    let err = convert_adl14(&with_unknown).unwrap_err();
    assert!(err.reason.contains("unknown_attr"), "{err}");

    // 8. Malformed language and unsupported ADL 1.4 definition constructs.
    let bad_lang = base.replace("original_language = <[ISO_639-1::en]>", "bad_key = <\"x\">");
    assert!(convert_adl14(&bad_lang).is_err());

    let with_wildcard = base.replace(
        "CLUSTER[at0000]",
        "CLUSTER[at0000] matches { items matches {*} }",
    );
    assert!(convert_adl14(&with_wildcard).is_err());
}

#[test]
fn adl14_conversion_refuses_malformed_ontology_and_invalid_archetype() {
    let cases: &[(&str, &str)] = &[
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    terminologies_available = <\"SNOMED-CT\">\n",
            "no `term_definitions`",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"de\"] = <items = <[\"at0000\"] = <text = <\"X\">>>>>\n",
            "VOLT",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <description = <\"No text\">>>>>\n",
            "has no `text`",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <other = <\"bad\">>>\n",
            "expected `items` wrapper",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <>>\n",
            "expected an ADL 1.4 `items` wrapper",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n    term_bindings = <[\"SNOMED-CT\"] = <items = <[\"at0000\"] = <\"not a uri or code\">>>>\n",
            "terminology code or URI",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    terminologies_available = <[ISO_639-1::en]>\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n",
            "terminology name strings",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n    constraint_definitions = <[\"fr\"] = <items = <[\"ac0001\"] = <text = <\"C\">>>>>\n",
            "not in `term_definitions`",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n    constraint_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"Dup\">>>>>\n",
            "duplicate code",
        ),
        (
            "archetype\n    openEHR-EHR-OBSERVATION.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n",
            "VARDT",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndescription\n    lifecycle_state = <\"published\">\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>>>\n",
            "original_author",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <>>>\n",
            "ARCHETYPE_TERMINOLOGY",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"D\">>>> [\"de\"] = <items = <[\"at0001\"] = <text = <\"X\">>>>>\n",
            "VTLC",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1\nconcept\n    [at0000]\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[at0000]\nontology\n    term_definitions = <[\"en\"] = <items = <[\"at0000\"] = <text = <\"   \">>>>>\n",
            "empty text",
        ),
    ];
    for &(input, expected) in cases {
        let err = convert_adl14(input).unwrap_err();
        assert!(
            err.reason.contains(expected),
            "expected `{expected}` in `{err}`"
        );
    }
}
