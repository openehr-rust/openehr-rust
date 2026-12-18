//! The inventory `analyse` returns (`FC4`).

use openehr_aql::{AliasPaths, FromClass, analyse};

fn class(rm_type: &str, alias: Option<&str>) -> FromClass {
    FromClass {
        rm_type: rm_type.to_owned(),
        alias: alias.map(str::to_owned),
        archetype_id: None,
        condition: None,
        condition_paths: Vec::new(),
        versions: None,
    }
}

fn group(alias: &str, paths: &[&str]) -> AliasPaths {
    AliasPaths {
        alias: alias.to_owned(),
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
    }
}

const BLOOD_PRESSURE: &str = "
    SELECT DISTINCT TOP 7
        o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude AS systolic,
        MAX(c/context/start_time) AS taken, $unit
    FROM EHR e[ehr_id/value=$ehrUid]
        CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
            CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.blood_pressure.v2]
            AND ELEMENT el[at0004, $name]
    WHERE o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude >= 140
        AND (c/name/value MATCHES {'a', c/other} OR NOT EXISTS c/context/health_care_facility)
    ORDER BY c/context/start_time DESC
    LIMIT 5 OFFSET 10
";

#[test]
fn the_inventory_of_a_full_query() {
    let a = analyse(BLOOD_PRESSURE).unwrap();
    assert_eq!(
        a.canonical,
        format!(
            "{}",
            BLOOD_PRESSURE.parse::<openehr_aql::AqlQuery>().unwrap()
        )
    );
    assert!(a.distinct);
    assert_eq!((a.top, a.limit, a.offset), (Some(7), Some(5), Some(10)));
    assert_eq!(a.parameters, ["unit", "ehrUid", "name"]);

    let mut e = class("EHR", Some("e"));
    e.condition = Some("ehr_id/value = $ehrUid".to_owned());
    e.condition_paths = vec!["ehr_id/value".to_owned()];
    let mut c = class("COMPOSITION", Some("c"));
    c.archetype_id = Some("openEHR-EHR-COMPOSITION.encounter.v1".to_owned());
    let mut o = class("OBSERVATION", Some("o"));
    o.archetype_id = Some("openEHR-EHR-OBSERVATION.blood_pressure.v2".to_owned());
    // The node-id shorthand is a condition, never an archetype id.
    let mut el = class("ELEMENT", Some("el"));
    el.condition = Some("archetype_node_id = 'at0004' AND name/value = $name".to_owned());
    el.condition_paths = vec!["archetype_node_id".to_owned(), "name/value".to_owned()];
    assert_eq!(a.from, [e, c, o, el]);

    let systolic = "o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude";
    assert_eq!(
        a.paths,
        [
            // Bound and read by nothing: listed, with no paths.
            group("e", &[]),
            group(
                "c",
                &[
                    "c/context/start_time",
                    "c/name/value",
                    "c/other",
                    "c/context/health_care_facility",
                ]
            ),
            // Used twice, listed once.
            group("o", &[systolic]),
            group("el", &[]),
        ]
    );
}

#[test]
fn a_bare_alias_and_a_class_with_no_alias() {
    let a = analyse("SELECT c FROM EHR CONTAINS COMPOSITION c ORDER BY c").unwrap();
    assert_eq!(
        a.from,
        [class("EHR", None), class("COMPOSITION", Some("c"))]
    );
    assert_eq!(a.paths, [group("c", &["c"])]);
    assert!(a.parameters.is_empty());
    assert!(!a.distinct);
    assert_eq!((a.top, a.limit, a.offset), (None, None, None));
}

#[test]
fn a_repeated_alias_is_grouped_once() {
    // Whether a repeated alias is an error is `openehr::aql`'s to say (`FC1`);
    // it does not, so the inventory lists one group for it.
    let a = analyse("SELECT c/a FROM COMPOSITION c CONTAINS COMPOSITION c").unwrap();
    assert_eq!(a.paths, [group("c", &["c/a"])]);
    assert_eq!(a.from.len(), 2);
}

#[test]
fn every_containment_operator_is_walked() {
    let a = analyse(
        "SELECT x FROM (EHR e CONTAINS COMPOSITION c[name/value = $n]) \
         OR EHR x NOT CONTAINS OBSERVATION o AND ELEMENT el[openEHR-EHR-ELEMENT.x.v1]",
    )
    .unwrap();
    let aliases: Vec<_> = a.from.iter().map(|c| c.alias.clone().unwrap()).collect();
    assert_eq!(aliases, ["e", "c", "x", "o", "el"]);
    assert_eq!(a.parameters, ["n"]);
    assert_eq!(a.from[1].condition_paths, ["name/value"]);
    assert_eq!(
        a.from[4].archetype_id.as_deref(),
        Some("openEHR-EHR-ELEMENT.x.v1")
    );
}

#[test]
fn a_condition_path_is_listed_once() {
    let a = analyse("SELECT c FROM COMPOSITION c[name/value = 'a' OR name/value = 'b']").unwrap();
    assert_eq!(a.from[0].condition_paths, ["name/value"]);
}

#[test]
fn a_parse_error_is_openehrs() {
    let error = analyse("SELECT c FROM COMPOSITION c WHERE").unwrap_err();
    let expected = "SELECT c FROM COMPOSITION c WHERE"
        .parse::<openehr_aql::AqlQuery>()
        .unwrap_err();
    assert_eq!(error, expected);
}

#[test]
fn an_unbound_alias_is_refused_by_check() {
    let text = "SELECT o/value FROM COMPOSITION c";
    let error = analyse(text).unwrap_err();
    let expected = text
        .parse::<openehr_aql::AqlQuery>()
        .unwrap()
        .check()
        .unwrap_err();
    assert_eq!(error, expected);
    assert!(error.reason.contains("`o`"), "{error}");
}

/// `Q12.9g` and `Q12.9h`: a `VERSION` class's predicate is listed with it,
/// and an archetype on a path's root alias is in `archetype_ids`, the list an
/// authorisation check reads.
#[test]
fn a_version_class_and_a_root_predicate_are_in_the_inventory() {
    let a = analyse(
        "SELECT c[openEHR-EHR-COMPOSITION.report.v1]/uid/value \
         FROM EHR e CONTAINS VERSION v[ALL_VERSIONS] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.x.v1]",
    )
    .unwrap();
    let version = &a.from[1];
    assert_eq!(version.rm_type, "VERSION");
    assert_eq!(version.versions.as_deref(), Some("ALL_VERSIONS"));
    assert_eq!(
        analyse("SELECT v FROM VERSION v[LATEST_VERSION]")
            .unwrap()
            .from[0]
            .versions
            .as_deref(),
        Some("LATEST_VERSION")
    );
    assert_eq!(
        a.archetype_ids,
        [
            "openEHR-EHR-COMPOSITION.x.v1",
            "openEHR-EHR-COMPOSITION.report.v1"
        ]
    );
    assert_eq!(
        a.paths[2].paths,
        ["c[openEHR-EHR-COMPOSITION.report.v1]/uid/value"]
    );
}

#[test]
fn the_inventory_serialises_to_json() {
    let a =
        analyse("SELECT c/uid FROM COMPOSITION c[openEHR-EHR-COMPOSITION.x.v1] LIMIT 2").unwrap();
    let value = serde_json::to_value(&a).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "canonical": "SELECT c/uid FROM COMPOSITION c[openEHR-EHR-COMPOSITION.x.v1] LIMIT 2",
            "distinct": false,
            "top": null,
            "limit": 2,
            "offset": null,
            "from": [{
                "rm_type": "COMPOSITION",
                "alias": "c",
                "archetype_id": "openEHR-EHR-COMPOSITION.x.v1",
                "condition": null,
                "condition_paths": [],
                "versions": null,
            }],
            "archetype_ids": ["openEHR-EHR-COMPOSITION.x.v1"],
            "parameters": [],
            "paths": [{ "alias": "c", "paths": ["c/uid"] }],
        })
    );
}
