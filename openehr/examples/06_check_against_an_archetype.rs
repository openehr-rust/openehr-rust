//! Check a record against an archetype, not only against the Reference Model.
//!
//! ```sh
//! cargo run --example 06_check_against_an_archetype
//! ```
//!
//! [`Validate`](openehr::validation::Validate) answers "is this a valid
//! `EVALUATION`?". An archetype asks something narrower: "is this the
//! `EVALUATION` this clinical model describes?" The two verdicts are separate
//! types on purpose (`K15.19`): a record can pass the first and fail the
//! second.
//!
//! The archetype here is built from the cADL text of its `definition` section
//! by [`parse_definition`](openehr::am::parse_definition). This crate does not
//! parse a whole ADL file, flatten a specialised archetype, or build an
//! operational template (`A-40`), so what is shown is an archetype that is
//! already flat, checked against an instance already in memory.

use std::collections::BTreeMap;

use openehr::am::{
    Archetype, ArchetypeTerminology, TermDefinition, parse_definition, validate_against_archetype,
};
use openehr::path::Pathable;
use openehr::rm::ehr::Entry;
use openehr::validation::Validate;

/// One mandatory element in a list: the smallest constraint with something to
/// refuse.
const DEFINITION: &str = "
EVALUATION[id1] matches {
    data matches {
        ITEM_LIST[id2] matches {
            items cardinality matches {1..*; unordered} matches {
                ELEMENT[id3] occurrences matches {1}
            }
        }
    }
}";

fn record(items: &str) -> Result<Entry, serde_json::Error> {
    serde_json::from_str(&format!(
        r#"{{
          "_type": "EVALUATION",
          "name": {{"value": "Problem"}},
          "archetype_node_id": "openEHR-EHR-EVALUATION.problem.v1",
          "archetype_details": {{
            "archetype_id": {{"value": "openEHR-EHR-EVALUATION.problem.v1"}},
            "rm_version": "1.1.0"
          }},
          "language": {{"terminology_id": {{"value": "ISO_639-1"}}, "code_string": "en"}},
          "encoding": {{"terminology_id": {{"value": "IANA_character-sets"}}, "code_string": "UTF-8"}},
          "subject": {{"_type": "PARTY_SELF"}},
          "data": {{
            "_type": "ITEM_LIST",
            "name": {{"value": "list"}},
            "archetype_node_id": "id2",
            "items": [{items}]
          }}
        }}"#
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut terms = BTreeMap::new();
    for (code, text) in [("id1", "Problem"), ("id2", "List"), ("id3", "Diagnosis")] {
        terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
    }
    let archetype = Archetype::new(
        "openEHR-EHR-EVALUATION.problem.v1".parse()?,
        parse_definition(DEFINITION)?,
        ArchetypeTerminology::new("en", terms)?,
    )?;

    let diagnosis = r#"{
      "_type": "ELEMENT",
      "name": {"value": "Diagnosis"},
      "archetype_node_id": "id3",
      "value": {"_type": "DV_TEXT", "value": "Asthma"}
    }"#;

    // A record with the diagnosis: valid, and conformant.
    let full = record(diagnosis)?;
    assert!(full.validate().is_empty());
    let report = validate_against_archetype(&archetype, full.as_node());
    println!(
        "with a diagnosis:    conformant = {}",
        report.is_conformant()
    );
    assert!(report.is_conformant(), "{report:?}");

    // The same record without it. Still a valid EVALUATION — the Reference
    // Model does not know what a problem list must hold — and not conformant.
    let empty = record("")?;
    assert!(empty.validate().is_empty());
    let report = validate_against_archetype(&archetype, empty.as_node());
    println!(
        "without a diagnosis: conformant = {}",
        report.is_conformant()
    );
    for violation in report.violations() {
        // A path and the constraint broken; never a value from the record.
        println!("  {violation}");
    }
    assert!(!report.is_conformant());
    assert!(!report.violations().is_empty());
    Ok(())
}
