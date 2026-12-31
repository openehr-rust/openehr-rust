//! An operational template refuses every record its archetype does (`K15.51`,
//! `K15.17`).
//!
//! Each case is checked twice, against the archetype with its repository and
//! against the template expanded from it. The two are separate paths through
//! `am::validate`, and a template that passes what its archetype refuses has
//! weakened it.

use core::fmt::Write as _;
use openehr::am::{
    Archetype, ArchetypeRepository, OperationalTemplate, Provenance, RepositoryError,
    RepositoryOptions, Resolved, expand_template, parse_definition, parse_terminology,
    validate_against_opt, validate_with_repository,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;

const HOST: &str = "openEHR-EHR-CLUSTER.host.v1.0.0";
const PART: &str = "openEHR-EHR-CLUSTER.part.v1.0.0";
const TEXT: &str = r#"{"_type": "DV_TEXT", "value": "t"}"#;
const CODED: &str = r#"{"_type": "DV_CODED_TEXT", "value": "t",
    "defining_code": {"terminology_id": {"value": "local"}, "code_string": "at1"}}"#;

/// Holds `PART`, whose one element must be text, and nothing else.
struct OnePart;

impl ArchetypeRepository for OnePart {
    fn resolve(&self, id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        if !PART.starts_with(&id.to_string()) {
            return Err(RepositoryError::NotFound { id: id.clone() });
        }
        let part = archetype(
            PART,
            "CLUSTER[id1] matches { items matches {
                ELEMENT[id2] matches { value matches { DV_TEXT[id3] } } } }",
        );
        let provenance = Provenance::new("test", "1", "2026-12-31T00:00:00Z", "sha256:test");
        Ok(Resolved::new(part, provenance))
    }
}

fn archetype(id: &str, definition: &str) -> Archetype {
    let mut terms = String::new();
    for code in 1..10 {
        let _ = write!(terms, r#"["id{code}"] = <text = <"x">>"#);
    }
    let terms = format!(r#"term_definitions = <["en"] = <{terms}>>"#);
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&terms, "en").unwrap(),
    )
    .unwrap()
}

fn element(code: &str, value: &str) -> String {
    format!(
        r#"{{"_type": "ELEMENT", "name": {{"value": "n"}}, "archetype_node_id": "{code}",
            "value": {value}}}"#
    )
}

fn cluster(code: &str, items: &str) -> String {
    format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "n"}}, "archetype_node_id": "{code}",
            "items": [{items}]}}"#
    )
}

/// The root of another archetype, of whatever class `class` says.
fn filler(class: &str, body: &str) -> String {
    format!(
        r#"{{"_type": "{class}", "name": {{"value": "n"}}, "archetype_node_id": "{PART}",
            "archetype_details": {{"archetype_id": {{"value": "{PART}"}}, "rm_version": "1.1.0"}},
            {body}}}"#
    )
}

/// The verdict on a record holding `items`, which must be the same both ways,
/// and by the same rules.
fn verdict(definition: &str, items: &str) -> bool {
    let host = archetype(HOST, definition);
    let record: Cluster = serde_json::from_str(&cluster(HOST, items)).unwrap();
    let options = RepositoryOptions::default();
    let template = expand_template(&host, &OnePart, options).unwrap();
    let json = serde_json::to_string(&template).unwrap();
    let template: OperationalTemplate = serde_json::from_str(&json).unwrap();

    let by_archetype = validate_with_repository(&host, record.as_node(), &OnePart, options);
    let by_template = validate_against_opt(&template, record.as_node());
    let rules = |report: &openehr::am::ArchetypeReport| -> Vec<(String, &'static str)> {
        report
            .violations()
            .iter()
            .map(|v| (v.archetype_path().to_owned(), v.constraint()))
            .collect()
    };
    assert_eq!(rules(&by_archetype), rules(&by_template), "{definition}");
    assert_eq!(
        by_archetype.is_conformant(),
        by_template.is_conformant(),
        "{definition}: {:?} {:?}",
        by_archetype.unchecked(),
        by_template.unchecked()
    );
    by_template.is_conformant()
}

/// `A-190`: the template dropped what was prohibited, and then allowed it.
#[test]
fn what_an_archetype_prohibits_its_template_prohibits() {
    let no_value = "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] matches { value existence matches {0} } } }";
    assert!(!verdict(no_value, &element("id2", TEXT)));

    let no_element = "CLUSTER[id1] matches { items cardinality matches {0..*; unordered} matches {
        ELEMENT[id2] occurrences matches {0} } }";
    assert!(verdict(no_element, ""));
    assert!(!verdict(no_element, &element("id2", TEXT)));
    assert!(!verdict(no_element, &element("id7", TEXT)));

    let no_coded_text = "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches {
        value matches { DV_TEXT[id3] DV_CODED_TEXT[id4] occurrences matches {0} } } } }";
    assert!(verdict(no_coded_text, &element("id2", TEXT)));
    assert!(!verdict(no_coded_text, &element("id2", CODED)));

    let closed_slot =
        "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] closed } }";
    assert!(!verdict(closed_slot, &filler("CLUSTER", r#""items": []"#)));
}

/// What is under something prohibited is not expanded, so what it refers to need
/// not be there to have.
#[test]
fn nothing_below_a_prohibition_is_expanded() {
    let nothing_to_resolve = "CLUSTER[id1] matches { items matches {
        ELEMENT[id2]
        use_node ELEMENT[id3] occurrences matches {0} /items[id2]
        use_archetype CLUSTER[id4, openEHR-EHR-CLUSTER.absent.v1] occurrences matches {0}
        allow_archetype CLUSTER[id7] occurrences matches {0}
        CLUSTER[id5] occurrences matches {0} matches { items matches {
            use_archetype CLUSTER[id6, openEHR-EHR-CLUSTER.absent.v1] } }
    } }";
    assert!(verdict(nothing_to_resolve, &element("id2", TEXT)));
    assert!(!verdict(nothing_to_resolve, &element("id3", TEXT)));
    assert!(!verdict(nothing_to_resolve, &cluster("id5", "")));
    assert!(!verdict(nothing_to_resolve, &cluster("id7", "")));

    let excluded_by_its_target = "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] occurrences matches {0} matches { value matches { DV_TEXT[id7] } }
        use_node ELEMENT[id3] /items[id2]
    } }";
    assert!(!verdict(excluded_by_its_target, &element("id3", TEXT)));
}

/// A reference with no count of its own has its target's, and where the target
/// states none, what the target's own container allows (`K15.32`).
#[test]
fn a_reference_keeps_the_count_its_target_has() {
    let from_the_owner = "CLUSTER[id1] matches { items cardinality matches {0..*; unordered} matches {
        CLUSTER[id2] matches { items cardinality matches {0..1; unordered} matches { ELEMENT[id3] } }
        use_node ELEMENT[id4] /items[id2]/items[id3]
    } }";
    let one = element("id4", TEXT);
    assert!(verdict(from_the_owner, &one));
    assert!(!verdict(from_the_owner, &format!("{one}, {one}")));
}

/// The class of a filler is its archetype's, which the slot's may only be a
/// parent of.
#[test]
fn a_filler_is_of_its_archetypes_class() {
    let slot = "CLUSTER[id1] matches { items matches {
        use_archetype ITEM[id2, openEHR-EHR-CLUSTER.part.v1] } }";
    let body = format!(r#""items": [{}]"#, element("id2", TEXT));
    assert!(verdict(slot, &filler("CLUSTER", &body)));
    assert!(!verdict(
        slot,
        &filler("ELEMENT", &format!(r#""value": {TEXT}"#))
    ));
}

/// An archetype said to be flat already is not merged again, so a marker it still
/// carries comes this far. A template has no parent to place nodes among.
#[test]
fn an_ordering_marker_does_not_reach_the_template() {
    let mut terms = String::new();
    for code in ["id1.1", "id0.2", "id0.3"] {
        let _ = write!(terms, r#"["{code}"] = <text = <"x">>"#);
    }
    let merged = Archetype::new(
        "openEHR-EHR-CLUSTER.merged.v1.0.0".parse().unwrap(),
        parse_definition(
            "CLUSTER[id1.1] matches { items matches {
                before [id5]
                ELEMENT[id0.2]
                allow_archetype CLUSTER[id0.3]
            } }",
        )
        .unwrap(),
        parse_terminology(&format!(r#"term_definitions = <["en"] = <{terms}>>"#), "en").unwrap(),
    )
    .unwrap()
    .specialising("openEHR-EHR-CLUSTER.host.v1".parse().unwrap())
    .as_flat();
    let first = |archetype: &Archetype| {
        archetype.definition().attributes()[0].children()[0]
            .sibling_order()
            .is_some()
    };
    assert!(first(&merged));
    let template = expand_template(&merged, &OnePart, RepositoryOptions::default()).unwrap();
    assert!(!first(template.archetype()));
}
