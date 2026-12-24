//! `K15.38`: what an archetype asks of an attribute it mentions and says
//! nothing more about, through the public API.

use openehr::am::{
    Archetype, CAttribute, CComplexObject, CObject, MultiplicityInterval, parse_definition,
    parse_terminology, validate_against_archetype,
};
use openehr::path::Pathable as _;
use openehr::rm::data_structures::Cluster;

const TERMS: &str = r#"
    term_definitions = <
        ["en"] = <
            ["id1"] = <text = <"Root">>
            ["id2"] = <text = <"Element">>
            ["id3"] = <text = <"Group">>
        >
    >"#;

/// The violations, as `path constraint`, of a `CLUSTER` holding `items`
/// against `CLUSTER[id1]` with `attributes`. Nothing may be left unchecked.
#[track_caller]
fn violations(attributes: &str, items: &[&str]) -> Vec<String> {
    let archetype = Archetype::new(
        "openEHR-EHR-CLUSTER.x.v1.0.0".parse().unwrap(),
        parse_definition(&format!("CLUSTER[id1] matches {{ {attributes} }}")).unwrap(),
        parse_terminology(TERMS, "en").unwrap(),
    )
    .unwrap();
    let data: Cluster = serde_json::from_str(&format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}},
            "archetype_node_id": "openEHR-EHR-CLUSTER.x.v1.0.0", "items": [{}]}}"#,
        items.join(",")
    ))
    .unwrap();
    let report = validate_against_archetype(&archetype, data.as_node());
    assert!(report.unchecked().is_empty(), "{:?}", report.unchecked());
    report
        .violations()
        .iter()
        .map(|v| format!("{} {}", v.archetype_path(), v.constraint()))
        .collect()
}

const ELEMENT: &str = r#"{"_type": "ELEMENT", "name": {"value": "e"},
    "archetype_node_id": "id2", "value": {"_type": "DV_TEXT", "value": "x"}}"#;

/// An `ELEMENT` whose `null_flavour` is constrained as `rule` says.
fn null_flavour(rule: &str) -> String {
    format!(
        "items cardinality matches {{0..*}} matches {{ ELEMENT[id2] matches {{ \
         null_flavour {rule} }} }}"
    )
}

/// `A-173`: `existence` is written only to override the Reference Model, where
/// `null_flavour` is optional. Mentioning it does not make it required.
#[test]
fn an_attribute_with_no_stated_existence_may_be_absent() {
    let mentioned = null_flavour("matches { DV_CODED_TEXT[id3] }");
    assert_eq!(violations(&mentioned, &[ELEMENT]), [""; 0]);
    let required = null_flavour("existence matches {1} matches { DV_CODED_TEXT[id3] }");
    assert_eq!(
        violations(&required, &[ELEMENT]),
        ["/items[id2]/null_flavour Existence"]
    );
}

/// `A-174`: `existence matches {0}` prohibits the attribute.
#[test]
fn a_prohibited_attribute_that_is_present_is_a_violation() {
    let value = |rule| {
        format!(
            "items cardinality matches {{0..*}} matches {{ ELEMENT[id2] matches {{ value {rule} }} }}"
        )
    };
    assert_eq!(
        violations(&value("existence matches {0}"), &[ELEMENT]),
        ["/items[id2]/value Existence"]
    );
    assert_eq!(
        violations(&value("existence matches {0..1}"), &[ELEMENT]),
        [""; 0]
    );
    assert_eq!(
        violations(&null_flavour("existence matches {0}"), &[ELEMENT]),
        [""; 0]
    );
}

/// `A-174`: `occurrences` counts objects in the data, so a required child is
/// missed whether or not the attribute that should hold it is there.
#[test]
fn a_required_child_of_an_absent_attribute_is_a_violation() {
    for existence in ["", "existence matches {0..1}"] {
        let rule =
            format!("{existence} matches {{ DV_CODED_TEXT[id3] occurrences matches {{1}} }}");
        assert_eq!(
            violations(&null_flavour(&rule), &[ELEMENT]),
            ["/items[id2]/null_flavour[id3] Occurrences"],
            "{existence}"
        );
    }
    // One fault is reported once: the attribute itself is required and absent.
    let rule = "existence matches {1} matches { DV_CODED_TEXT[id3] occurrences matches {1} }";
    assert_eq!(
        violations(&null_flavour(rule), &[ELEMENT]),
        ["/items[id2]/null_flavour Existence"]
    );
}

/// `A-175`: a container whose `cardinality` was not written takes the
/// Reference Model's, so its members are not limited to one. What the archetype
/// does state still holds.
#[test]
fn a_container_with_no_stated_cardinality_holds_as_many_as_the_model_allows() {
    let items = |rule: &str| format!("items matches {{ ELEMENT[id2] {rule} }}");
    for count in 0..=3 {
        assert_eq!(
            violations(&items(""), &vec![ELEMENT; count]),
            [""; 0],
            "{count}"
        );
    }
    assert_eq!(
        violations(&items("occurrences matches {0..1}"), &[ELEMENT, ELEMENT]),
        ["/items[id2] Occurrences"]
    );
}

/// `A-176`: an attribute with no child constraints allows any value (AOM2's
/// `any_allowed`), coded or not.
#[test]
fn an_attribute_with_no_child_constraints_allows_any_value() {
    assert_eq!(
        violations("items cardinality matches {0..*}", &[ELEMENT]),
        [""; 0]
    );
    assert_eq!(
        violations("items cardinality matches {0..1}", &[ELEMENT, ELEMENT]),
        ["/items Cardinality"]
    );
    assert_eq!(
        violations("name existence matches {1}", &[ELEMENT]),
        [""; 0]
    );
}

/// `CLUSTER.items` is mandatory in the Reference Model, so an empty one is
/// present and counts as zero members. `links` is optional, and an empty one is
/// an absent one.
#[test]
fn a_cardinality_applies_to_an_empty_container_only_where_the_model_requires_it() {
    let some = "items cardinality matches {1..*} matches { ELEMENT[id2] }";
    assert_eq!(violations(some, &[]), ["/items Cardinality"]);
    assert_eq!(violations(some, &[ELEMENT]), [""; 0]);
    let any = "items cardinality matches {0..*} matches { ELEMENT[id2] }";
    assert_eq!(violations(any, &[]), [""; 0]);
    let links = "links cardinality matches {1..*}";
    assert_eq!(violations(links, &[ELEMENT]), [""; 0]);
}

/// `A-175`, for an archetype built without the parser, which need not say that
/// `items` is a container (`K15.39`).
#[test]
fn a_container_not_declared_as_one_still_holds_as_many_as_the_model_allows() {
    let element = CComplexObject::new("ELEMENT", Some("id2".to_owned()), None, vec![]).unwrap();
    let items = CAttribute::single(
        "items",
        MultiplicityInterval::MANDATORY,
        vec![CObject::Complex(element)],
    )
    .unwrap();
    assert!(!items.is_multiple());
    let archetype = Archetype::new(
        "openEHR-EHR-CLUSTER.x.v1.0.0".parse().unwrap(),
        CComplexObject::new("CLUSTER", Some("id1".to_owned()), None, vec![items]).unwrap(),
        parse_terminology(TERMS, "en").unwrap(),
    )
    .unwrap();
    let data: Cluster = serde_json::from_str(&format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}},
            "archetype_node_id": "openEHR-EHR-CLUSTER.x.v1.0.0",
            "items": [{ELEMENT}, {ELEMENT}]}}"#
    ))
    .unwrap();
    assert!(validate_against_archetype(&archetype, data.as_node()).is_conformant());
}
