//! A container whose `cardinality` an archetype leaves out (`K15.39`).

use openehr::am::{CAttribute, MultiplicityInterval, parse_definition};

fn first_attribute(text: &str) -> CAttribute {
    parse_definition(text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .attributes()[0]
        .clone()
}

/// openEHR's own archetypes write a repeatable item this way.
#[test]
fn a_repeatable_child_of_a_container_needs_no_cardinality() {
    let items = first_attribute(
        "CLUSTER[id1] matches { items matches { ELEMENT[id2] occurrences matches {0..5} } }",
    );
    assert!(items.is_multiple());
    assert!(
        items.cardinality().is_none(),
        "nothing is filled in (`K15.3`)"
    );
}

/// The rule still holds where one value is all the model allows.
#[test]
fn a_repeatable_child_of_a_single_value_is_refused() {
    for text in [
        "ELEMENT[id1] matches { value matches { DV_TEXT[id2] occurrences matches {0..5} } }",
        // An attribute no openEHR class has: `VACSO_attribute_wrong_cardinality`.
        "ENTRY[id1] matches { element_attr matches { ELEMENT[id2] occurrences matches {0..5} } }",
        // A container name, in a class where it holds one value.
        "OBSERVATION[id1] matches { data matches { HISTORY[id2] occurrences matches {0..5} } }",
        // A container name, in a class that does not have it.
        "ELEMENT[id1] matches { items matches { ELEMENT[id2] occurrences matches {0..5} } }",
    ] {
        let refusal = parse_definition(text).expect_err(text).to_string();
        assert!(
            refusal.contains("upper bound exceeds 1"),
            "{text}: {refusal}"
        );
    }
}

#[test]
fn an_inherited_attribute_and_a_generic_class_are_known() {
    assert!(
        first_attribute("PERSON[id1] matches { contacts matches { CONTACT[id2] } }").is_multiple()
    );
    assert!(
        first_attribute("HISTORY<ITEM_TREE>[id1] matches { events matches { EVENT[id2] } }")
            .is_multiple()
    );
}

/// `/content` is on the root, whose class is known. A longer path leads to an
/// object only flattening finds, so its name alone must settle it.
#[test]
fn a_differential_path_is_answered_as_far_as_it_can_be() {
    let multiple = |text: &str| first_attribute(text).is_multiple();
    assert!(multiple(
        "COMPOSITION[id1.1] matches { /content matches { SECTION[id2] } }"
    ));
    assert!(!multiple(
        "OBSERVATION[id1.1] matches { /data matches { HISTORY[id2] } }"
    ));
    assert!(multiple(
        "OBSERVATION[id1.1] matches { /data[id2]/events matches { EVENT[id3] } }"
    ));
    assert!(!multiple(
        "OBSERVATION[id1.1] matches { /protocol[id2]/data matches { ELEMENT[id3] } }"
    ));
    assert!(!multiple(
        "OBSERVATION[id1.1] matches { /data[id2]/origin matches { DV_DATE_TIME[id3] } }"
    ));
}

/// AOM2 infers a child's upper bound from the container that owns it.
#[test]
fn a_child_of_an_unlimited_container_is_unlimited() {
    let items = first_attribute("CLUSTER[id1] matches { items matches { ELEMENT[id2] } }");
    assert_eq!(
        items.children()[0].effective_occurrences(&items),
        Some(MultiplicityInterval::from_zero_to(None))
    );
    let value = first_attribute("ELEMENT[id1] matches { value matches { DV_TEXT[id2] } }");
    assert_eq!(
        value.children()[0].effective_occurrences(&value),
        Some(MultiplicityInterval::from_zero_to(Some(1)))
    );
}

/// The JSON form says it only for a container with no `cardinality`; one written
/// before the field existed still reads.
#[test]
fn the_json_form_keeps_what_is_a_container() {
    let items = first_attribute("CLUSTER[id1] matches { items matches { ELEMENT[id2] } }");
    let json = serde_json::to_value(&items).expect("serialises");
    assert_eq!(json["is_multiple"], true);
    assert_eq!(
        serde_json::from_value::<CAttribute>(json).expect("reads back"),
        items
    );

    let stated = first_attribute(
        "CLUSTER[id1] matches { items cardinality matches {0..4} matches { ELEMENT[id2] } }",
    );
    let json = serde_json::to_value(&stated).expect("serialises");
    assert!(json.get("is_multiple").is_none());
    assert!(
        serde_json::from_value::<CAttribute>(json)
            .expect("reads back")
            .is_multiple()
    );
}
