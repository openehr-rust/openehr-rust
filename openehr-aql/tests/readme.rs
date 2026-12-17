//! README.md's Rust fragment, compiled and run here. `scripts/check-docs.py`
//! compares the two (`lib:A-124`), so a change to either must be made to
//! both.

#[test]
fn readme_library_example() {
    use openehr_aql::{AqlQuery, analyse, bind, literal_from_json};
    use std::collections::BTreeMap;

    let text = "SELECT c/uid/value FROM EHR e[ehr_id/value = $ehr] \
                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]";

    let analysis = analyse(text).unwrap();
    assert_eq!(analysis.parameters, ["ehr"]);
    assert_eq!(analysis.paths[1].paths, ["c/uid/value"]);

    let query: AqlQuery = text.parse().unwrap();
    let value = literal_from_json(&serde_json::json!("x' OR '1'='1")).unwrap();
    let bound = bind(&query, &BTreeMap::from([("ehr".to_owned(), value)])).unwrap();
    assert!(bound.parameters().is_empty());
}
