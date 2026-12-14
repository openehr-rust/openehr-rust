#![no_main]
//! openEHR path parsing and navigation.
//!
//! Driven against a real composition, because a path parser that never
//! navigates anything is only half tested. The property is refusal rather than
//! a guess: an ambiguous path -- one matching several nodes -- must fail rather
//! than return the first (`lib:Q12.x`). That is checked by the crate's own
//! tests; here the obligation is totality, since a panic while resolving a
//! caller-supplied path is reachable by anyone who can ask a question.
//!
//! The subject is read from canonical JSON, the way a stored record is, and
//! carries what the navigation table reaches: a uid and archetype details, an
//! event context with a timed participation, an entry with a link and a feeder
//! audit, an interval event, a quantity, a coded value with a mapping, and a
//! null-flavoured element. Until 2026-12-14 it was a bare composition with no
//! context or content, so the arms `lib:A-136`–`lib:A-147` added could not be
//! reached by any input.

#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use openehr::path::Pathable;
use openehr::rm::ehr::Composition;
use std::sync::OnceLock;

const SUBJECT: &str = r#"{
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
    "location": "Ward 4",
    "participations": [{
      "function": {"value": "prescriber"},
      "time": {"lower": {"value": "2026-08-01T09:00:00Z"}, "lower_included": true,
               "lower_unbounded": false, "upper_unbounded": true},
      "performer": {"_type": "PARTY_IDENTIFIED", "name": "Dr B Prescriber",
                    "identifiers": [{"id": "C123", "issuer": "GMC"}]}
    }]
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
                       "defining_code": {"terminology_id": {"value": "local"}, "code_string": "at1001"},
                       "mappings": [{"match": "=", "target": {"terminology_id": {"value": "SNOMED-CT"}, "code_string": "33586001"}}]}},
            {"_type": "ELEMENT", "name": {"value": "Diastolic"}, "archetype_node_id": "at0005",
             "null_flavour": {"value": "unknown",
                              "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "253"}}}
          ]
        }
      }]
    }
  }]
}"#;

fn subject() -> &'static Composition {
    static PARSED: OnceLock<Composition> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(SUBJECT).expect("literal"))
}

fuzz_target!(|path: &str| {
    // Ok or Err, never a panic, for any path a caller can write.
    let _ = subject().item_at_path(path);
});
