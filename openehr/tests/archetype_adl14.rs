//! Integration tests for ADL 1.4 body conversion and provenance
//! (`K15.8`, `K15.9`, `K15.52`).

use openehr::am::{
    ConversionProvenance, ConvertedAdl14, convert_adl14, parse_definition,
    validate_against_archetype,
};
use openehr::path::Pathable;
use openehr::rm::data_structures::{Cluster, Element};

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

    // 6. A misspelled attribute is let be only where it is empty.
    let empty = format!("{base}    term_binding = <>\n");
    assert!(convert_adl14(&empty).is_ok());

    // 7. Unknown ontology attribute refused by name.
    let with_unknown = format!("{base}    unknown_attr = <\"x\">\n");
    let err = convert_adl14(&with_unknown).unwrap_err();
    assert!(err.reason.contains("unknown_attr"), "{err}");

    // 8. Malformed language and unsupported ADL 1.4 definition constructs.
    let bad_lang = base.replace("original_language = <[ISO_639-1::en]>", "bad_key = <\"x\">");
    assert!(convert_adl14(&bad_lang).is_err());

    let bad_definition = base.replace("CLUSTER[at0000]", "CLUSTER[at0000] matches { items }}");
    let err = convert_adl14(&bad_definition).unwrap_err();
    assert!(err.reason.contains("after the definition's root"), "{err}");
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

/// An archetype with `definition`, which defines every code the tests use.
fn document(class: &str, definition: &str) -> String {
    let codes = [
        "at0000", "at0001", "at0002", "at0003", "at0004", "ac0001", "at0005", "at0006",
    ];
    let terms =
        codes.map(|code| format!("[\"{code}\"] = <text = <\"{code}\"> description = <\"\">>\n"));
    let terms = terms.concat();
    format!(
        "archetype (adl_version=1.4)\n    openEHR-EHR-{class}.test.v1\nconcept\n    [at0000]\n\
         language\n    original_language = <[ISO_639-1::en]>\ndefinition\n{definition}\n\
         ontology\n    term_definitions = <[\"en\"] = <items = <{terms}>>>\n"
    )
}

fn convert(definition: &str) -> ConvertedAdl14 {
    let class = definition.split('[').next().unwrap().trim();
    convert_adl14(&document(class, definition)).unwrap()
}

/// That the ADL 1.4 text `old` means what the ADL 2 text `new` says. ADL 2 gives
/// every object a code: `id9` stands for one ADL 1.4 leaves out.
fn assert_means(old: &str, new: &str) {
    fn without_names(value: &mut serde_json::Value) {
        if let Some(object) = value.as_object_mut() {
            if object.get("node_id").is_some_and(|id| id == "id9") {
                object["node_id"] = serde_json::Value::Null;
            }
            // What a value written inline is called says nothing about a record.
            if object
                .get("_type")
                .is_some_and(|kind| kind == "C_PRIMITIVE_OBJECT")
            {
                object.remove("rm_type_name");
                object.remove("node_id");
            }
            object.values_mut().for_each(without_names);
        } else if let Some(array) = value.as_array_mut() {
            array.iter_mut().for_each(without_names);
        }
    }
    let mut old_means = serde_json::to_value(convert(old).archetype.definition()).unwrap();
    let mut new_means = serde_json::to_value(parse_definition(new).unwrap()).unwrap();
    without_names(&mut old_means);
    without_names(&mut new_means);
    assert_eq!(old_means, new_means, "{old}");
}

#[test]
fn an_object_that_states_no_count_is_there_once() {
    // "The default occurrences, if none is mentioned, is {1..1}": ADL 2 would
    // infer a lower bound of 0 for `at0001`.
    assert_means(
        "CLUSTER[at0000] matches {
            items cardinality matches {0..*; ordered} matches {
                ELEMENT[at0001] matches {
                    value matches { DV_TEXT matches {*} DV_COUNT }
                }
                ELEMENT[at0002] occurrences matches {0..*} matches {*}
                allow_archetype CLUSTER[at0003]
                use_node ELEMENT[at0004] /items[at0001]
            }
        }",
        "CLUSTER[at0000] matches {
            items cardinality matches {0..*; ordered} matches {
                ELEMENT[at0001] occurrences matches {1} matches {
                    value matches { DV_TEXT[id9] DV_COUNT[id9] }
                }
                ELEMENT[at0002] occurrences matches {0..*}
                allow_archetype CLUSTER[at0003] occurrences matches {1}
                use_node ELEMENT[at0004] /items[at0001]
            }
        }",
    );
    assert_means(
        "CLUSTER[at0000] matches { items matches {*} }",
        "CLUSTER[at0000] matches { items }",
    );
    // An attribute the Reference Model says is a container is one unasked.
    assert_means(
        "CLUSTER[at0000] matches { items ∈ { ELEMENT[at0001] is_in {*} } }",
        "CLUSTER[at0000] matches { items matches { ELEMENT[at0001] occurrences matches {1} } }",
    );
}

#[test]
fn a_required_element_is_missed_and_an_unstated_existence_is_not() {
    let archetype = convert(
        "CLUSTER[at0000] matches {
            items cardinality matches {0..*} matches {
                ELEMENT[at0001] matches { value matches { DV_TEXT matches {*} } }
            }
        }",
    )
    .archetype;
    let conforms = |code: &str| {
        let record: Cluster = serde_json::from_str(&format!(
            r#"{{"name": {{"value": "test"}}, "archetype_node_id": "at0000",
                "items": [{{"_type": "ELEMENT", "name": {{"value": "x"}},
                    "archetype_node_id": "{code}",
                    "null_flavour": {{"value": "unknown", "defining_code": {{
                        "terminology_id": {{"value": "openehr"}}, "code_string": "253"}}}}}}]}}"#
        ))
        .unwrap();
        validate_against_archetype(&archetype, record.as_node()).is_conformant()
    };
    assert!(conforms("at0001"));
    assert!(!conforms("at0002"));
}

#[test]
fn a_count_under_a_single_valued_attribute_says_nothing_but_never() {
    assert_means(
        "ELEMENT[at0000] matches {
            name matches { DV_TEXT[at0001] occurrences matches {1..1} }
            value matches { DV_TEXT occurrences matches {0..1} DV_COUNT occurrences matches {0} }
        }",
        "ELEMENT[at0000] matches {
            name matches { DV_TEXT[at0001] }
            value matches { DV_TEXT[id9] DV_COUNT[id9] occurrences matches {0} }
        }",
    );
}

#[test]
fn codes_quantities_and_ordinals_have_a_syntax_of_their_own() {
    let text = |codes: &str| {
        format!(
            "ELEMENT[at0000] matches {{ value matches {{ DV_CODED_TEXT matches {{
                defining_code matches {{ {codes} }} }} }} }}"
        )
    };
    let new = |codes: &str| text(codes).replace("DV_CODED_TEXT", "DV_CODED_TEXT[id9]");
    let local = r#"terminology_id matches { TERMINOLOGY_ID[id9] matches {
        value matches {"local", "/local\\(.*\\)/"} } }"#;
    assert_means(
        &text("[local::\n at0001, -- first [one]\n at0002; at0001] -- second\n"),
        &new(&format!(
            r#"CODE_PHRASE[id9] matches {{ {local} code_string matches {{"at0001", "at0002"}} }}"#
        )),
    );
    // The change is recorded once, however often it was made.
    let twice = format!(
        "ELEMENT[at0000] matches {{ value matches {{ {0} {0} }} }}",
        { "C_DV_QUANTITY < list = <[\"1\"] = < units = <\"m\"> >> assumed_value = <1> >" }
    );
    assert_eq!(convert(&twice).provenance.conversions.len(), 2);
    assert_means(
        &text("[local::]"),
        &new(&format!("CODE_PHRASE[id9] matches {{ {local} }}")),
    );
    assert_means(&text("[ac0001]"), &new("[ac0001]"));

    let element =
        |value: &str| format!("ELEMENT[at0000] matches {{ value matches {{ {value} }} }}");
    let listed = r#"C_DV_QUANTITY <
        property = <[openehr::125]>
        list = <
            ["1"] = < units = <"mm[Hg]"> magnitude = <|0.0..<1000.0|> precision = <|0|> >
            ["2"] = < units = <"kPa"> precision = <> >
        >
        assumed_value = < units = <"kPa"> magnitude = <1.0> nested = <<>> >
    >"#;
    assert_means(
        &element(listed),
        &element(
            r#"DV_QUANTITY[id9] matches { magnitude matches {|0.0..<1000.0|}
                precision matches {|0|} units matches {"mm[Hg]"} }
            DV_QUANTITY[id9] matches { units matches {"kPa"} }"#,
        ),
    );
    assert_eq!(
        convert(&element(listed)).provenance.conversions[..2],
        [
            "left out the assumed value of a domain type, which constrains no record",
            "left out the `property` of units that are listed",
        ]
    );
    let json = serde_json::to_string(convert(&element(listed)).archetype.definition()).unwrap();
    for (attribute, class) in [
        ("magnitude", "Real"),
        ("precision", "Integer"),
        ("units", "String"),
    ] {
        let (_, after) = json
            .split_once(&format!("\"rm_attribute_name\":\"{attribute}\""))
            .unwrap();
        let (_, named) = after.split_once("\"rm_type_name\":\"").unwrap();
        assert!(named.starts_with(class), "{attribute}: {named}");
    }
    assert_means(&element("C_DV_QUANTITY <>"), &element("DV_QUANTITY[id9]"));
    // Which units measure a property is not known here, so it is unchecked.
    let property = convert(&element("C_DV_QUANTITY < property = <[openehr::125]> >"));
    let record = serde_json::from_str::<Element>(
        r#"{"name": {"value": "x"}, "archetype_node_id": "at0000",
            "value": {"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "m"}}"#,
    )
    .unwrap();
    let report = validate_against_archetype(&property.archetype, record.as_node());
    assert!(report.violations().is_empty() && !report.unchecked().is_empty());

    let ordinal = |value: &str, code: &str| {
        format!(
            r#"DV_ORDINAL[id9] matches {{ value matches {{{value}}} symbol matches {{ DV_CODED_TEXT[id9] matches {{
                defining_code matches {{ CODE_PHRASE[id9] matches {{ {local}
                    code_string matches {{"{code}"}} }} }} }} }} }}"#
        )
    };
    let both = ordinal("-1", "at0001") + &ordinal("2", "at0002");
    assert_means(
        &element("-1|[local::at0001], 2|[local::at0002]; 2"),
        &element(&both),
    );
}

#[test]
fn a_slot_means_what_all_of_its_assertions_say() {
    let slot = |body: &str| {
        format!(
            "SECTION[at0000] matches {{ items cardinality matches {{0..*}} matches {{
                allow_archetype OBSERVATION[at0001] occurrences matches {{0..1}}{body} }} }}"
        )
    };
    let (some, any) = (
        "archetype_id/value matches {/a\\.v1/}",
        "archetype_id/value matches {/.*/}",
    );
    for (old, new) in [
        (
            format!(" matches {{ include {some} }}"),
            format!(" matches {{ include {some} exclude {any} }}"),
        ),
        (
            format!(" matches {{ exclude {some} }}"),
            format!(" matches {{ include {any} exclude {some} }}"),
        ),
        (" matches {*}".to_owned(), String::new()),
    ] {
        assert_means(&slot(&old), &slot(&new));
    }
    let closed = convert(&slot(&format!(" matches {{ exclude {any} }}")));
    assert!(
        closed.provenance.conversions[0].contains("closed"),
        "{:?}",
        closed.provenance
    );
}

#[test]
fn values_keep_their_meaning() {
    assert_means(
        r#"ELEMENT[at0000] matches { value matches {
            DV_TEXT matches { value matches {/a.*/} }
            DV_URI matches { value existence matches {0..1} matches {"a", "b"} }
            DV_COUNT matches { magnitude matches {|0..5|} }
            DV_COUNT matches { magnitude matches {1, 2} }
            DV_INTERVAL<DV_COUNT> matches {*}
            DV_DATE matches { value }
        } }"#,
        r#"ELEMENT[at0000] matches { value matches {
            DV_TEXT[id9] matches { value matches {/a.*/} }
            DV_URI[id9] matches { value existence matches {0..1} matches {"a", "b"} }
            DV_COUNT[id9] matches { magnitude matches {|0..5|} }
            DV_COUNT[id9] matches { magnitude matches {1, 2} }
            DV_INTERVAL<DV_COUNT>[id9]
            DV_DATE[id9] matches { value }
        } }"#,
    );
    // `...` lets in every other string (ADL 1.4, "open list").
    let open = convert(
        r#"ELEMENT[at0000] matches { value matches { DV_TEXT matches { value matches {"a", "b", ...} } } }"#,
    );
    let text = serde_json::from_str::<Element>(
        r#"{"name": {"value": "x"}, "archetype_node_id": "at0000",
            "value": {"_type": "DV_TEXT", "value": "c"}}"#,
    )
    .unwrap();
    assert!(validate_against_archetype(&open.archetype, text.as_node()).is_conformant());
    assert!(open.provenance.conversions[0].starts_with("an open list"));
}

#[test]
fn what_cannot_be_read_or_converted_is_named() {
    let deep = format!(
        "CLUSTER[at0000] matches {{ {} ",
        "items matches { CLUSTER[at0001] matches { ".repeat(70)
    );
    let element =
        |value: &str| format!("ELEMENT[at0000] matches {{ value matches {{ {value} }} }}");
    let items = |value: &str| format!("CLUSTER[at0000] matches {{ items matches {{ {value} }} }}");
    for (definition, reason) in [
        (
            element("DV_TEXT occurrences {1}"),
            "expected `matches` after",
        ),
        (element("DV_TEXT occurrences matches {0..2}"), "VACSO"),
        (element("C_OTHER <>"), "domain type `C_OTHER`"),
        (
            element("C_DV_QUANTITY < other = <1> >"),
            "`other` is not known",
        ),
        (
            element("C_DV_QUANTITY < list = <[\"1\"] = < other = <1> >> >"),
            "`other` is not known",
        ),
        (
            element("C_DV_QUANTITY < list = <[\"1\"] = < units = <1> >> >"),
            "expected the units",
        ),
        (
            element("C_DV_QUANTITY < list = <[\"1\"] = < precision = <|1|> >> >"),
            "states no units",
        ),
        (
            element("C_DV_QUANTITY < list = <[\"1\"] = < units = <\"/m/\"> >> >"),
            "regular expression",
        ),
        (
            element("C_DV_QUANTITY < property = <1> >"),
            "expected a code",
        ),
        (
            element("C_DV_QUANTITY < assumed_value = <1"),
            "a value is not closed",
        ),
        (element("1|[at0001]"), "is not one code"),
        (
            element("1|[local::at0001, at0002]"),
            "is not one code",
        ),
        (
            element("[at0001]"),
            "neither a terminology nor a constraint",
        ),
        (element("[/a/::b]"), "regular expression"),
        (element("1|[/a/::b]"), "regular expression"),
        (
            items("1|[local::at0001], 2|[local::at0002]"),
            "a list of values",
        ),
        (items("allow_archetype CLUSTER"), "a slot has no code"),
        (items("use_node ELEMENT[at0001]"), "expected the path"),
        (
            items("allow_archetype CLUSTER[at0001] matches { a/b matches {/x/} }"),
            "expected `include` or `exclude`",
        ),
        (
            items("allow_archetype CLUSTER[at0001] matches { include a/b = 1 }"),
            "no other assertion is read",
        ),
        (
            "CLUSTER[at0000] matches { items matches { allow_archetype CLUSTER[at0001] matches { include"
                .to_owned(),
            "expected an assertion",
        ),
        (
            "ELEMENT[at0000] matches { value matches {/a".to_owned(),
            "closing delimiter",
        ),
        (deep, "nested more than 64 deep"),
    ] {
        let class = definition.split('[').next().unwrap().to_owned();
        let error = convert_adl14(&document(&class, &definition)).unwrap_err();
        assert!(error.reason.contains(reason), "{definition}: {error}");
    }
}

#[test]
fn what_a_description_says_in_the_old_places_is_moved() {
    let with = |head: &str, details: &str| {
        document("CLUSTER", "CLUSTER[at0000]").replace(
            "definition\n",
            &format!(
                "description\n    original_author = <[\"name\"] = <\"A\">>\n    \
                 lifecycle_state = <\"draft\">\n    other_contributors = <>\n    {head}\n    \
                 details = <{details}>\ndefinition\n"
            ),
        )
    };
    let item = |language: &str, more: &str| {
        format!("[\"{language}\"] = <language = <[ISO_639-1::{language}]> keywords = <> {more}>")
    };
    let all = item("en", r#"copyright = <"(c) A"> purpose = <"P">"#)
        + &item("de", r#"copyright = <"(c) B">"#)
        + &item(
            "fr",
            r#"copyright = <"(c) C"> other_details = <["k"] = <"v">>"#,
        )
        + &item("nl", r#"copyright = <"(c) A"> purpose = <"P">"#);
    let converted = convert_adl14(&with("", &all)).unwrap();
    let description = converted.description.unwrap();
    assert_eq!(description.copyright(), Some("(c) A"));
    let details = description.details();
    assert_eq!(details["en"].purpose(), "P");
    assert!(details["en"].other_details().is_empty());
    assert_eq!(details["de"].purpose(), "");
    assert_eq!(details["de"].other_details()["copyright"], "(c) B");
    assert_eq!(details["fr"].other_details()["copyright"], "(c) C");
    assert_eq!(details["fr"].other_details()["k"], "v");
    // One that repeats the original language's is dropped (AOM2, "Changes from
    // Previous Versions").
    assert!(details["nl"].other_details().is_empty());
    let how = description.conversion_details();
    assert_eq!(how["source_model"], "openEHR-EHR-CLUSTER.test.v1");
    assert_eq!(
        how["tool"],
        format!("openehr {}", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        converted.provenance.conversions[..4],
        [
            "moved the original language's `copyright` to the description",
            "gave a description that states no `purpose` an empty one",
            "moved the `copyright` of one language to its `other_details`",
            "dropped a `copyright` that repeats the original language's",
        ]
    );

    // One the description states for all is kept.
    let stated = convert_adl14(&with("copyright = <\"(c) All\">", &all)).unwrap();
    let stated = stated.description.unwrap();
    assert_eq!(stated.copyright(), Some("(c) All"));
    assert_eq!(stated.details()["en"].other_details()["copyright"], "(c) A");

    for (details, reason) in [
        (
            r#""text""#.to_owned(),
            "description items keyed by language",
        ),
        (
            r#"["en"] = <"text">"#.to_owned(),
            "RESOURCE_DESCRIPTION_ITEM",
        ),
        (
            item("de", r#"copyright = <"B"> other_details = <"text">"#),
            "a map of strings",
        ),
    ] {
        let error = convert_adl14(&with("", &details)).unwrap_err();
        assert!(error.reason.contains(reason), "{details}: {error}");
    }
}

#[test]
fn a_specialised_archetype_is_whole_and_bindings_keep_their_codes() {
    let source = document("CLUSTER", "CLUSTER[at0000.1]")
        .replace("[at0000]", "[at0000.1]")
        .replace("\"at0000\"", "\"at0000.1\"")
        .replace(
            "concept",
            "specialise\n    openEHR-EHR-CLUSTER.parent.v1\nconcept",
        )
        + "    term_bindings = <[\"S\"] = <items = <[\"at0001\"] = <[S::1]>>>>\n    \
           constraint_bindings = <[\"S\"] = <items = <[\"ac0001\"] = <http://example.org?q=1>>>>\n";
    let converted = convert_adl14(&source).unwrap();
    // ADL 1.4 has no differential form: "expressed in 'flat' form ADL".
    assert!(converted.archetype.is_flat());
    let bound = &converted.archetype.terminology().bindings()["S"];
    assert_eq!(bound["at0001"], "[S::1]");
    assert_eq!(bound["ac0001"], "http://example.org?q=1");
}

#[test]
fn many_siblings_are_not_deep() {
    let sibling = "ELEMENT[at0001] occurrences matches {0..*} matches { value matches {*} }\n";
    let nested = "CLUSTER[at0002] occurrences matches {0..*} matches { items matches { ELEMENT[at0001] } }\n";
    let many = (sibling.to_owned() + nested).repeat(70);
    let source = format!("CLUSTER[at0000] matches {{ items matches {{ {many} }} }}");
    let error = convert_adl14(&document("CLUSTER", &source)).err();
    assert_eq!(error, None);
}

#[test]
fn an_error_is_placed_in_the_whole_file() {
    let base = document("CLUSTER", "CLUSTER[at0000]").replace(
        "definition\n",
        "description\n    original_author = <[\"name\"] = <\"A\">>\n    \
         lifecycle_state = <\"draft\">\ndefinition\n",
    );
    for (before, bad) in [
        ("original_language = ", "nonsense"),
        ("lifecycle_state = ", "nonsense"),
        ("definition\n", "] nonsense"),
        ("term_definitions = ", "nonsense"),
    ] {
        let source = base.replacen(before, &format!("{before}{bad} "), 1);
        let error = convert_adl14(&source).unwrap_err();
        assert!(source[error.offset..].starts_with(bad), "{error}: {source}");
    }
}

#[test]
fn the_other_translators_are_listed_where_adl_2_has_them() {
    let with = |details: &str| {
        document("CLUSTER", "CLUSTER[at0000]").replace(
            "definition\n",
            &format!(
                "    translations = <[\"de\"] = <language = <[ISO_639-1::de]> \
                 author = <[\"name\"] = <\"A\">> {details}>>\ndefinition\n"
            ),
        )
    };
    let listed =
        "other_details = <[\"k\"] = <\"v\"> [\"other_contributors\"] = <\"B, X\n   C, Y\">>";
    let converted = convert_adl14(&with(listed)).unwrap();
    let german = &converted.languages.translations()["de"];
    assert_eq!(german.other_contributors(), ["B, X", "C, Y"]);
    assert_eq!(german.other_details().len(), 1);
    assert!(converted.provenance.conversions[0].contains("other translators of `de`"));

    let kept = convert_adl14(&with("other_details = <[\"k\"] = <\"v\">>")).unwrap();
    assert_eq!(
        kept.languages.translations()["de"].other_details()["k"],
        "v"
    );
    let list = "other_details = <[\"other_contributors\"] = <\"B\", \"C\">>";
    let error = convert_adl14(&with(list)).unwrap_err();
    assert!(error.reason.contains("a string"), "{error}");
    let broken = with("").replace("[\"de\"] = <", "[\"de\"] = <\"text\"> [\"fr\"] = <");
    assert!(convert_adl14(&broken).is_err());
}
