#![no_main]
//! Whole files: an OPT 1.4 template and an ADL 1.4 archetype, and a record
//! checked against what they convert to (`db:T11.9`).
//!
//! A clinical service reads templates that a modelling tool wrote
//! (`db:S1.26`), then checks records against them. Neither step may end the
//! process, whatever the file says, and one record against one template always
//! has one answer.

#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use openehr::am::{
    OperationalTemplate, convert_adl14, parse_opt14_xml, validate_against_archetype,
    validate_against_opt,
};
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;
use std::sync::OnceLock;

/// One element of each kind of value a constraint can be about.
const RECORD: &str = r#"{
  "name": {"value": "T"},
  "archetype_node_id": "openEHR-EHR-CLUSTER.t.v1",
  "items": [
    {"_type": "ELEMENT", "name": {"value": "a"}, "archetype_node_id": "at0001",
     "value": {"_type": "DV_QUANTITY", "magnitude": 5.0, "units": "mm[Hg]", "precision": 1}},
    {"_type": "ELEMENT", "name": {"value": "b"}, "archetype_node_id": "at0001",
     "value": {"_type": "DV_CODED_TEXT", "value": "x",
               "defining_code": {"terminology_id": {"value": "local"}, "code_string": "at0004"}}},
    {"_type": "ELEMENT", "name": {"value": "c"}, "archetype_node_id": "at0002",
     "value": {"_type": "DV_DATE_TIME", "value": "2026-08-01T09:00:00Z"}},
    {"_type": "ELEMENT", "name": {"value": "d"}, "archetype_node_id": "at0002",
     "value": {"_type": "DV_DATE", "value": "2026-08"}},
    {"_type": "ELEMENT", "name": {"value": "e"}, "archetype_node_id": "at0003",
     "value": {"_type": "DV_TIME", "value": "09:30"}},
    {"_type": "ELEMENT", "name": {"value": "f"}, "archetype_node_id": "at0003",
     "value": {"_type": "DV_DURATION", "value": "P1Y2M"}},
    {"_type": "ELEMENT", "name": {"value": "g"}, "archetype_node_id": "at0004",
     "value": {"_type": "DV_ORDINAL", "value": 1, "symbol": {"value": "x",
               "defining_code": {"terminology_id": {"value": "local"}, "code_string": "at0005"}}}},
    {"_type": "ELEMENT", "name": {"value": "h"}, "archetype_node_id": "at0004",
     "value": {"_type": "DV_INTERVAL", "lower": {"_type": "DV_COUNT", "magnitude": 1},
               "lower_included": true, "lower_unbounded": false, "upper_unbounded": true}},
    {"_type": "CLUSTER", "name": {"value": "i"}, "archetype_node_id": "at0005",
     "items": [{"_type": "ELEMENT", "name": {"value": "j"}, "archetype_node_id": "at0001",
                "value": {"_type": "DV_BOOLEAN", "value": true}}]}
  ]
}"#;

fn record() -> &'static Cluster {
    static RECORD_READ: OnceLock<Cluster> = OnceLock::new();
    RECORD_READ.get_or_init(|| serde_json::from_str(RECORD).unwrap())
}

fuzz_target!(|text: &str| {
    match parse_opt14_xml(text) {
        Err(error) => assert!(text.is_char_boundary(error.offset)),
        Ok(read) => {
            let report = validate_against_opt(&read.opt, record().as_node());
            // A template is kept as JSON. What is read back is the same one, and
            // says the same of the record.
            let json = serde_json::to_string(&read.opt).unwrap();
            let again: OperationalTemplate = serde_json::from_str(&json).unwrap();
            assert_eq!(again, read.opt);
            assert_eq!(validate_against_opt(&again, record().as_node()), report);
        }
    }
    match convert_adl14(text) {
        Err(error) => assert!(text.is_char_boundary(error.offset)),
        Ok(read) => {
            let _ = validate_against_archetype(&read.archetype, record().as_node());
        }
    }
});
