//! The paths an openEHR query writes into an instruction workflow resolve
//! (`lib:A-133`, `lib:Q12.7`).
//!
//! `ACTION.ism_transition`, `ACTION.instruction_details` and the `ACTIVITY`
//! node itself were missing from the navigation table, and `protocol` was
//! reachable on an `OBSERVATION` only. A path naming any of them resolved to
//! no match, which an AQL query reports as no rows: "which medication orders
//! are active" answered "none" for every record.

use openehr::path::{Node, Pathable, Scalar};
use openehr::rm::ehr::Composition;

const COMPOSITION: &str = r#"{
  "_type": "COMPOSITION",
  "name": {"value": "Medication list"},
  "archetype_node_id": "openEHR-EHR-COMPOSITION.medication_list.v0",
  "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
  "territory": {"terminology_id": {"value": "ISO_3166-1"}, "code_string": "GB"},
  "category": {"value": "persistent",
               "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "431"}},
  "composer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"},
  "content": [
    {
      "_type": "INSTRUCTION",
      "name": {"value": "Medication order"},
      "archetype_node_id": "openEHR-EHR-INSTRUCTION.medication_order.v3",
      "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
      "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
      "subject": {"_type": "PARTY_SELF"},
      "narrative": {"value": "Amoxicillin 500 mg three times a day"},
      "activities": [{
        "name": {"value": "Order"},
        "archetype_node_id": "at0001",
        "action_archetype_id": "/openEHR-EHR-ACTION\\.medication\\.v1/",
        "description": {
          "_type": "ITEM_TREE", "name": {"value": "Order details"}, "archetype_node_id": "at0002",
          "items": [{"_type": "ELEMENT", "name": {"value": "Medication item"},
                     "archetype_node_id": "at0070", "value": {"_type": "DV_TEXT", "value": "Amoxicillin"}}]
        }
      }]
    },
    {
      "_type": "ACTION",
      "name": {"value": "Medication management"},
      "archetype_node_id": "openEHR-EHR-ACTION.medication.v1",
      "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
      "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
      "subject": {"_type": "PARTY_SELF"},
      "time": {"value": "2026-08-01T09:00:00Z"},
      "description": {"_type": "ITEM_TREE", "name": {"value": "Tree"}, "archetype_node_id": "at0017", "items": []},
      "ism_transition": {
        "current_state": {"value": "active",
          "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "245"}}
      },
      "instruction_details": {
        "instruction_id": {"namespace": "local", "type": "INSTRUCTION",
          "id": {"_type": "OBJECT_VERSION_ID", "value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::ehr1.example.org::1"},
          "path": "/content[openEHR-EHR-INSTRUCTION.medication_order.v3]"},
        "activity_id": "activities[at0001]"
      }
    },
    {
      "_type": "EVALUATION",
      "name": {"value": "Problem"},
      "archetype_node_id": "openEHR-EHR-EVALUATION.problem_diagnosis.v1",
      "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
      "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
      "subject": {"_type": "PARTY_SELF"},
      "data": {"_type": "ITEM_TREE", "name": {"value": "d"}, "archetype_node_id": "at0001", "items": []},
      "protocol": {"_type": "ITEM_TREE", "name": {"value": "Protocol"}, "archetype_node_id": "at0032", "items": []}
    }
  ]
}"#;

#[test]
fn an_instruction_workflow_is_navigable_by_the_paths_queries_write() {
    let composition: Composition = serde_json::from_str(COMPOSITION).unwrap();
    let at = |path: &str| {
        composition
            .item_at_path(path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
    };

    // The state an ACTION moved the order to: the most common workflow filter.
    assert_eq!(
        at(
            "/content[openEHR-EHR-ACTION.medication.v1]/ism_transition/current_state/defining_code/code_string"
        ),
        Node::Scalar(Scalar::Str("245"))
    );
    // An activity by its node id, then its description, as templates write it.
    assert_eq!(
        at(
            "/content[openEHR-EHR-INSTRUCTION.medication_order.v3]/activities[at0001]\
            /description[at0002]/items[at0070]/value/value"
        ),
        Node::Scalar(Scalar::Str("Amoxicillin"))
    );
    // Which activity an action fulfilled.
    assert_eq!(
        at("/content[openEHR-EHR-ACTION.medication.v1]/instruction_details/activity_id"),
        Node::Scalar(Scalar::Str("activities[at0001]"))
    );
    // The new nodes describe themselves: an ACTIVITY is a LOCATABLE with a
    // name and node id; a transition and an action's details are neither.
    let activity = at("/content[openEHR-EHR-INSTRUCTION.medication_order.v3]/activities[at0001]");
    assert_eq!(
        (
            activity.type_name(),
            activity.name(),
            activity.archetype_node_id()
        ),
        ("ACTIVITY", Some("Order"), Some("at0001"))
    );
    assert!(
        activity.archetype_details().is_none(),
        "not an archetype root"
    );
    for (path, kind) in [
        ("ism_transition", "ISM_TRANSITION"),
        ("instruction_details", "INSTRUCTION_DETAILS"),
    ] {
        let node = at(&format!(
            "/content[openEHR-EHR-ACTION.medication.v1]/{path}"
        ));
        assert_eq!(node.type_name(), kind);
        assert_eq!(
            (node.name(), node.archetype_node_id()),
            (None, None),
            "{kind}"
        );
        assert!(node.archetype_details().is_none(), "{kind}");
    }

    // A protocol on a care entry other than an OBSERVATION.
    assert_eq!(
        at("/content[openEHR-EHR-EVALUATION.problem_diagnosis.v1]/protocol[at0032]/name/value"),
        Node::Scalar(Scalar::Str("Protocol"))
    );
}
