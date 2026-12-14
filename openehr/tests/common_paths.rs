//! The paths openEHR's own AQL examples write resolve on a record read from
//! canonical JSON, the way a stored composition is read (`lib:Q12.7`).
//!
//! Six findings in one day (`lib:A-136`–`lib:A-141`) were each one of these
//! paths matching nothing: `…/defining_code/code_string`, `c/context/start_time/value`,
//! `c/uid/value`, `c/archetype_details/template_id/value`, an interval event's
//! `width`, a feeder audit's `system_id`. A path that resolves to nothing is
//! not an error here (`Node::children` answers an unknown attribute with
//! nothing, deliberately), so an AQL query on such a path returns no rows,
//! which reads as "no such record". Each was found by reading the navigation
//! table, never by a test failing. This suite asks the questions a query asks,
//! of a record shaped as a real one is, and states the answer it must get.

use openehr::path::{Node, Pathable, Scalar};
use openehr::rm::ehr::Composition;

const COMPOSITION: &str = r#"{
  "_type": "COMPOSITION",
  "name": {"value": "Vital signs"},
  "uid": {"_type": "OBJECT_VERSION_ID", "value": "8849182c-82ad-4088-a07f-48ead4180515::example.org::1"},
  "archetype_node_id": "openEHR-EHR-COMPOSITION.encounter.v1",
  "archetype_details": {
    "archetype_id": {"value": "openEHR-EHR-COMPOSITION.encounter.v1"},
    "template_id": {"value": "vital_signs.en.v1"},
    "rm_version": "1.1.0"
  },
  "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
  "territory": {"terminology_id": {"value": "ISO_3166-1"}, "code_string": "GB"},
  "category": {"value": "event",
               "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "433"}},
  "composer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"},
  "context": {
    "start_time": {"value": "2026-08-01T09:00:00Z"},
    "setting": {"value": "other care",
                "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "238"}},
    "location": "Ward 4"
  },
  "content": [{
    "_type": "OBSERVATION",
    "name": {"value": "Blood pressure"},
    "archetype_node_id": "openEHR-EHR-OBSERVATION.blood_pressure.v2",
    "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
    "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
    "subject": {"_type": "PARTY_SELF"},
    "links": [{
      "meaning": {"value": "follow up"},
      "type": {"value": "problem"},
      "target": {"value": "ehr://8849182c-82ad-4088-a07f-48ead4180515/"}
    }],
    "feeder_audit": {
      "originating_system_audit": {"system_id": "bp-monitor"}
    },
    "data": {
      "name": {"value": "History"},
      "archetype_node_id": "at0001",
      "origin": {"value": "2026-08-01T08:00:00Z"},
      "events": [{
        "_type": "INTERVAL_EVENT",
        "name": {"value": "24 hour average"},
        "archetype_node_id": "at0006",
        "time": {"value": "2026-08-01T08:00:00Z"},
        "width": {"value": "PT24H"},
        "math_function": {"value": "mean",
                          "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "146"}},
        "data": {
          "_type": "ITEM_TREE",
          "name": {"value": "blood pressure"},
          "archetype_node_id": "at0003",
          "items": [
            {"_type": "ELEMENT", "name": {"value": "Systolic"}, "archetype_node_id": "at0004",
             "value": {"_type": "DV_QUANTITY", "magnitude": 120.0, "units": "mm[Hg]"}},
            {"_type": "ELEMENT", "name": {"value": "Position"}, "archetype_node_id": "at0008",
             "value": {"_type": "DV_CODED_TEXT", "value": "Sitting",
                       "defining_code": {"terminology_id": {"value": "local"}, "code_string": "at1001"}}},
            {"_type": "ELEMENT", "name": {"value": "Diastolic"}, "archetype_node_id": "at0005",
             "null_flavour": {"value": "unknown",
                              "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "253"}}}
          ]
        }
      }]
    }
  }]
}"#;

const BP: &str = "/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]";

#[test]
fn the_paths_queries_write_resolve_on_a_record_read_from_json() {
    let composition: Composition = serde_json::from_str(COMPOSITION).unwrap();
    let event = format!("{BP}/data[at0001]/events[at0006]");
    let items = format!("{event}/data[at0003]/items");
    let text = |s: &'static str| Node::Scalar(Scalar::Str(s));
    let cases: Vec<(String, Node<'_>)> = vec![
        // The composition's own attributes.
        (
            "/uid/value".into(),
            text("8849182c-82ad-4088-a07f-48ead4180515::example.org::1"),
        ),
        (
            "/archetype_node_id".into(),
            text("openEHR-EHR-COMPOSITION.encounter.v1"),
        ),
        (
            "/archetype_details/template_id/value".into(),
            text("vital_signs.en.v1"),
        ),
        (
            "/archetype_details/archetype_id/value".into(),
            text("openEHR-EHR-COMPOSITION.encounter.v1"),
        ),
        ("/archetype_details/rm_version".into(), text("1.1.0")),
        ("/name/value".into(), text("Vital signs")),
        ("/language/code_string".into(), text("en")),
        ("/territory/terminology_id/value".into(), text("ISO_3166-1")),
        ("/category/defining_code/code_string".into(), text("433")),
        ("/composer/name".into(), text("Dr A Nurse")),
        (
            "/context/start_time/value".into(),
            text("2026-08-01T09:00:00Z"),
        ),
        (
            "/context/setting/defining_code/code_string".into(),
            text("238"),
        ),
        ("/context/location".into(), text("Ward 4")),
        // An entry's.
        (format!("{BP}/language/code_string"), text("en")),
        (format!("{BP}/encoding/code_string"), text("UTF-8")),
        (
            format!("{BP}/links/target/value"),
            text("ehr://8849182c-82ad-4088-a07f-48ead4180515/"),
        ),
        (
            format!("{BP}/feeder_audit/originating_system_audit/system_id"),
            text("bp-monitor"),
        ),
        (
            format!("{BP}/data[at0001]/origin/value"),
            text("2026-08-01T08:00:00Z"),
        ),
        // The event's.
        (format!("{event}/time/value"), text("2026-08-01T08:00:00Z")),
        (format!("{event}/width/value"), text("PT24H")),
        (
            format!("{event}/math_function/defining_code/code_string"),
            text("146"),
        ),
        // The values.
        (
            format!("{items}[at0004]/value/magnitude"),
            Node::Scalar(Scalar::Number(120.0)),
        ),
        (format!("{items}[at0004]/value/units"), text("mm[Hg]")),
        (format!("{items}[at0008]/value/value"), text("Sitting")),
        (
            format!("{items}[at0008]/value/defining_code/code_string"),
            text("at1001"),
        ),
        (
            format!("{items}[at0008]/value/defining_code/terminology_id/value"),
            text("local"),
        ),
        (
            format!("{items}[at0005]/null_flavour/defining_code/code_string"),
            text("253"),
        ),
    ];
    for (path, want) in cases {
        let got = composition.item_at_path(&path);
        assert_eq!(got.as_ref().ok(), Some(&want), "{path}: {got:?}");
    }
}

const ORDER: &str = r#"{
  "_type": "COMPOSITION",
  "name": {"value": "Medication order"},
  "archetype_node_id": "openEHR-EHR-COMPOSITION.encounter.v1",
  "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
  "territory": {"terminology_id": {"value": "ISO_3166-1"}, "code_string": "GB"},
  "category": {"value": "event",
               "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "433"}},
  "composer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"},
  "context": {
    "start_time": {"value": "2026-08-01T09:00:00Z"},
    "setting": {"value": "other care",
                "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "238"}},
    "participations": [{
      "function": {"value": "prescriber"},
      "time": {"lower": {"value": "2026-08-01T09:00:00Z"}, "upper": {"value": "2026-08-01T09:20:00Z"},
               "lower_included": true, "upper_included": false,
               "lower_unbounded": false, "upper_unbounded": false},
      "mode": {"value": "face-to-face communication",
               "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "216"}},
      "performer": {
        "_type": "PARTY_IDENTIFIED",
        "name": "Dr B Prescriber",
        "external_ref": {"namespace": "staff", "type": "PERSON",
                         "id": {"_type": "GENERIC_ID", "value": "4417", "scheme": "staff-number"}},
        "identifiers": [{"id": "C123", "issuer": "GMC", "assigner": "GMC", "type": "registration"}]
      }
    }]
  },
  "content": [{
    "_type": "INSTRUCTION",
    "name": {"value": "Medication order"},
    "archetype_node_id": "openEHR-EHR-INSTRUCTION.medication_order.v3",
    "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
    "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
    "subject": {"_type": "PARTY_SELF"},
    "workflow_id": {"namespace": "local", "type": "WORKFLOW",
                    "id": {"_type": "HIER_OBJECT_ID", "value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b"}},
    "guideline_id": {"namespace": "guidelines", "type": "GUIDELINE",
                     "id": {"_type": "GENERIC_ID", "value": "NG136", "scheme": "NICE"}},
    "other_participations": [{
      "function": {"value": "verifier"},
      "performer": {"_type": "PARTY_IDENTIFIED", "name": "Pharmacist C"}
    }],
    "narrative": {"value": "Amoxicillin 500 mg three times a day"},
    "wf_definition": {"value": "order -> dispense", "formalism": "text/plain"},
    "activities": [{
      "name": {"value": "Order"},
      "archetype_node_id": "at0001",
      "action_archetype_id": "/openEHR-EHR-ACTION\\.medication\\.v1/",
      "timing": {"value": "R3/2026-08-01T08:00:00Z/PT8H", "formalism": "ISO8601"},
      "description": {"_type": "ITEM_TREE", "name": {"value": "Order details"},
                      "archetype_node_id": "at0002", "items": []}
    }]
  }]
}"#;

/// References and participations: who took part and in what role, and the
/// workflow and guideline an entry belongs to (`lib:A-144`). Each of these
/// matched nothing until then.
#[test]
fn references_and_participations_resolve_on_a_record_read_from_json() {
    let composition: Composition = serde_json::from_str(ORDER).unwrap();
    let order = "/content[openEHR-EHR-INSTRUCTION.medication_order.v3]";
    let performer = "/context/participations/performer";
    let text = |s: &'static str| Node::Scalar(Scalar::Str(s));
    let cases: Vec<(String, Node<'_>)> = vec![
        (
            "/context/participations/function/value".into(),
            text("prescriber"),
        ),
        // `lib:A-145`: when they took part.
        (
            "/context/participations/time/lower/value".into(),
            text("2026-08-01T09:00:00Z"),
        ),
        (
            "/context/participations/time/upper/value".into(),
            text("2026-08-01T09:20:00Z"),
        ),
        (
            "/context/participations/time/upper_included".into(),
            Node::Scalar(Scalar::Boolean(false)),
        ),
        (
            "/context/participations/mode/defining_code/code_string".into(),
            text("216"),
        ),
        (format!("{performer}/name"), text("Dr B Prescriber")),
        (format!("{performer}/external_ref/namespace"), text("staff")),
        (format!("{performer}/external_ref/type"), text("PERSON")),
        (format!("{performer}/external_ref/id/value"), text("4417")),
        (format!("{performer}/identifiers/id"), text("C123")),
        (
            format!("{order}/workflow_id/id/value"),
            text("87284370-2d4b-4e3d-a3f3-f303d2f4f34b"),
        ),
        (format!("{order}/guideline_id/id/value"), text("NG136")),
        (
            format!("{order}/other_participations/performer/name"),
            text("Pharmacist C"),
        ),
        (
            format!("{order}/wf_definition/formalism"),
            text("text/plain"),
        ),
        (
            format!("{order}/wf_definition/value"),
            text("order -> dispense"),
        ),
        (
            format!("{order}/activities[at0001]/timing/value"),
            text("R3/2026-08-01T08:00:00Z/PT8H"),
        ),
    ];
    for (path, want) in cases {
        let got = composition.item_at_path(&path);
        assert_eq!(got.as_ref().ok(), Some(&want), "{path}: {got:?}");
    }
}
