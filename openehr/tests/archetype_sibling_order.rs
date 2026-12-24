//! `after [id3]` and `before [id3]` in a specialised archetype (`K15.40`).

use openehr::am::{
    Archetype, ArchetypeTerminology, CObject, SiblingOrder, TermDefinition, parse_definition,
};
use openehr::error::ParseError;
use std::collections::BTreeMap;

/// The children of the root's one attribute.
fn children(text: &str) -> Vec<CObject> {
    let definition = parse_definition(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    definition.attributes()[0].children().to_vec()
}

/// ADL 2's own example, shortened: a marker is written once for the nodes that
/// follow it, and the first of them carries it.
#[test]
fn a_marker_is_carried_by_the_node_it_is_written_before() {
    let nodes = children(
        "CLUSTER[id1.1] matches { /items matches {
            before [id3]
            ELEMENT[id2.1]
            ELEMENT[id0.32]
            after [id26] CLUSTER[id0.35]
        } }",
    );
    let places: Vec<_> = nodes
        .iter()
        .map(|node| {
            node.sibling_order()
                .map(|o| (o.is_before(), o.is_after(), o.sibling_node_id()))
        })
        .collect();
    assert_eq!(
        places,
        [
            Some((true, false, "id3")),
            None,
            Some((false, true, "id26"))
        ]
    );
}

#[test]
fn a_marker_names_a_node_identifier() {
    for error in [
        SiblingOrder::before("Severity").unwrap_err(),
        SiblingOrder::after("").unwrap_err(),
    ] {
        assert_eq!(
            (error.kind, error.reason),
            ("SIBLING_ORDER", "malformed node identifier")
        );
    }
}

#[test]
fn a_malformed_marker_is_refused_where_it_goes_wrong() {
    for (marked, reason) in [
        ("after ELEMENT[id2]", "expected `[`"),
        ("before [Severity] ELEMENT[id2]", "not a valid id-"),
        ("ELEMENT[id2] after [id3]", "expected an RM type name"),
    ] {
        let text = format!("CLUSTER[id1.1] matches {{ items matches {{ {marked} }} }}");
        let error = parse_definition(&text).expect_err(marked);
        assert!(error.reason.contains(reason), "{marked}: {error}");
    }
}

#[test]
fn every_kind_of_node_can_carry_a_marker() {
    let after = SiblingOrder::after("id3").unwrap();
    for (node, kind) in [
        ("ELEMENT[id0.2]", "C_COMPLEX_OBJECT"),
        ("String[id0.2]", "C_PRIMITIVE_OBJECT"),
        ("allow_archetype CLUSTER[id0.2]", "ARCHETYPE_SLOT"),
        (
            "use_archetype CLUSTER[id0.2, openEHR-EHR-CLUSTER.device.v1]",
            "C_ARCHETYPE_ROOT",
        ),
        (
            "use_node ELEMENT[id0.2] /items[id4]",
            "C_COMPLEX_OBJECT_PROXY",
        ),
    ] {
        let text = format!("CLUSTER[id1.1] matches {{ items matches {{ after [id3] {node} }} }}");
        let nodes = children(&text);
        assert_eq!(serde_json::to_value(&nodes[0]).unwrap()["_type"], kind);
        assert_eq!(nodes[0].sibling_order(), Some(&after), "{node}");
    }
}

#[test]
fn a_marker_survives_json_and_its_absence_adds_nothing() {
    let nodes = children(
        "CLUSTER[id1.1] matches { items matches { ELEMENT[id2.1] before [id3] ELEMENT[id0.2] } }",
    );
    let json = serde_json::to_value(&nodes).unwrap();
    assert!(json[0].get("sibling_order").is_none());
    assert_eq!(
        json[1]["sibling_order"],
        serde_json::json!({"is_before": true, "sibling_node_id": "id3"})
    );
    assert_eq!(serde_json::from_value::<Vec<CObject>>(json).unwrap(), nodes);
}

fn build(definition: &str) -> Result<Archetype, ParseError> {
    let definition = parse_definition(definition).unwrap();
    let mut terms = BTreeMap::new();
    for code in [
        definition.node_id().unwrap(),
        "id2",
        "id3.1",
        "id0.2",
        "id0.3",
        "id0.0.2",
        "id0.1.1",
    ] {
        terms.insert(code.to_owned(), TermDefinition::new(code, None).unwrap());
    }
    Archetype::new(
        "openEHR-EHR-CLUSTER.device.v1".parse().unwrap(),
        definition,
        ArchetypeTerminology::new("en", terms).unwrap(),
    )
}

/// `VSSM`, as far as this archetype alone shows it.
#[test]
fn a_marker_that_cannot_name_a_node_of_the_parent_is_refused() {
    let refused = |definition: &str, code: &str| {
        let error = build(definition).expect_err(definition);
        assert_eq!(
            (error.reason, error.input.as_str()),
            ("VSSM", code),
            "{definition}"
        );
    };
    // No parent.
    refused(
        "CLUSTER[id1] matches { items matches { after [id2] ELEMENT[id2] } }",
        "id2",
    );
    // Deeper than this archetype.
    refused(
        "CLUSTER[id1.1] matches { items matches { after [id3.1.1] ELEMENT[id0.2] } }",
        "id3.1.1",
    );
    // Redefined at this level, and not beside the marker.
    refused(
        "CLUSTER[id1.1] matches { items matches { after [id3.1] ELEMENT[id0.2] } }",
        "id3.1",
    );
    // Beside the marker, and added here: the parent has no such node.
    refused(
        "CLUSTER[id1.1] matches { items matches { ELEMENT[id0.2] after [id0.2] ELEMENT[id0.3] } }",
        "id0.2",
    );
    refused(
        "CLUSTER[id1.1.1] matches { items matches { ELEMENT[id0.0.2] after [id0.0.2] ELEMENT[id3.1] } }",
        "id0.0.2",
    );
    // Nested, and after a marker that is allowed.
    refused(
        "CLUSTER[id1.1] matches { items matches { after [id2] CLUSTER[id0.2] matches { items matches { after [id9.9] ELEMENT[id0.3] } } } }",
        "id9.9",
    );
}

/// Whether the parent has the node is not known here, so the marker is let through.
#[test]
fn a_marker_the_parent_could_satisfy_is_accepted() {
    for definition in [
        "CLUSTER[id1.1] matches { items matches { after [id99] ELEMENT[id0.2] } }",
        "CLUSTER[id1.1] matches { items matches { ELEMENT[id3.1] after [id3.1] ELEMENT[id0.2] } }",
        // Added by the parent, and redefined here.
        "CLUSTER[id1.1.1] matches { items matches { before [id0.32] ELEMENT[id0.0.2] } }",
        "CLUSTER[id1.1.1] matches { items matches { ELEMENT[id0.1.1] before [id0.1.1] ELEMENT[id0.0.2] } }",
    ] {
        build(definition).unwrap_or_else(|e| panic!("{definition}: {e}"));
    }
}
