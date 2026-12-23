//! `format` is idempotent and its text parses to an equal tree (`FC4`).
//!
//! The queries are taken from `openehr`'s own AQL tests (`src/aql.rs` and
//! `tests/guarantees.rs`), the shapes that broke rendering before
//! (`lib:A-05`, `lib:A-37`) among them. A query that failed here would be a
//! finding against `openehr::aql`'s `Display`, registered there, not worked
//! around in this crate.

use openehr_aql::{AqlQuery, format};

/// Every query of the round-trip property.
pub const QUERIES: &[&str] = &[
    "SELECT DISTINCT TOP 3 c/uid/value FROM EHR e CONTAINS COMPOSITION c LIMIT 2 OFFSET 1",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c AND OBSERVATION o",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c OR OBSERVATION o",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c NOT CONTAINS OBSERVATION o",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE EXISTS c/context",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE NOT EXISTS c/context",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES {'a', 'b'}",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES ('a', $p)",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE (c/a = 1 AND c/b = 2.0) OR c/d = true",
    "SELECT 1.0, 'x', true, $q FROM EHR e",
    "SELECT e/ehr_id/value FROM EHR e ORDER BY e/ehr_id/value DESC",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value LIKE 'a%' LIMIT 1",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES {$a, $b, $a} LIMIT 1",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1",
    "SELECT c/uid/value FROM EHR e[ehr_id/value = $x] CONTAINS COMPOSITION c LIMIT 1",
    "SELECT c FROM EHR e CONTAINS COMPOSITION c WHERE c/x = $p AND c/y = $p LIMIT 1",
    "SELECT COUNT(c/uid/value) FROM EHR e CONTAINS COMPOSITION c LIMIT 1",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/a != c/b LIMIT 1",
    "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE NOT (c/a < 1 OR c/b >= 2) LIMIT 1",
    "select c/uid from COMPOSITION c limit 1",
    "SELECT c/uid FROM COMPOSITION c LIMIT 5 OFFSET 10",
    "SELECT c/uid FROM COMPOSITION c WHERE c/v > -2.5",
    "SELECT c/uid FROM COMPOSITION c WHERE c/v MATCHES {-1, 0, 1}",
    "SELECT c/uid FROM COMPOSITION c WHERE c/v > -0.0",
    "SELECT c/uid FROM COMPOSITION c WHERE c/v = -9223372036854775808",
    "SELECT c/uid FROM COMPOSITION c WHERE c/archetype_node_id = 'openEHR-EHR-COMPOSITION.encounter.v1'",
    "SELECT 'résultat' FROM EHR e ORDER BY e/items[at0001]/items",
    "SELECT MAX(ABS(c/value)) FROM COMPOSITION c",
    "SELECT c FROM COMPOSITION c WHERE c/value MATCHES {F(c/value, G(c/other))}",
    "SELECT c/uid FROM COMPOSITION c[name/value = 'x']",
    "SELECT c/uid FROM COMPOSITION c[archetype_node_id = 'openEHR-EHR-COMPOSITION.encounter.v1']",
    "SELECT c/uid FROM COMPOSITION c[at0001.1]",
    "SELECT o FROM EHR e CONTAINS OBSERVATION o[at0001]",
    "SELECT o FROM EHR e CONTAINS ELEMENT o[id5.1.2]",
    "SELECT o FROM EHR e CONTAINS ELEMENT o[at0004, 'Systolic']",
    "SELECT o FROM EHR e CONTAINS ELEMENT o[at0004, $name]",
    "SELECT o FROM EHR e CONTAINS ELEMENT o[archetype_node_id = 'at0004' AND name/value = $name]",
    "SELECT NOW() FROM EHR CONTAINS COMPOSITION c[(c/name/value = 'x')] WHERE c/a MATCHES {} ORDER BY c",
    "SELECT c FROM (EHR e CONTAINS COMPOSITION c) OR EHR x",
    "SELECT c FROM EHR e CONTAINS (COMPOSITION c OR EHR x)",
    "SELECT c FROM (EHR e CONTAINS COMPOSITION c) CONTAINS OBSERVATION o",
    "SELECT c FROM (EHR e AND EHR f) CONTAINS COMPOSITION c",
    r"SELECT c FROM EHR e WHERE c/name/value = 'it\'s'",
    r"SELECT c FROM EHR e WHERE c/name/value = 'back\\slash'",
    "SELECT c FROM EHR e WHERE c/name/value = 'Müller'",
    "SELECT c FROM EHR e WHERE c/a = 1 OR (c/b = 2 OR c/c = 3)",
    "SELECT c FROM EHR e WHERE c/a = 1 AND (c/b = 2 AND c/c = 3)",
    "SELECT c FROM EHR e WHERE NOT NOT c/a = 1",
    "SELECT c FROM EHR e WHERE NOT (c/a = 1 AND c/b = 2) OR c/c = 3",
    "SELECT c/uid/value AS id, c/context/start_time AS taken FROM EHR e[ehr_id/value=$ehrUid] \
        CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
        CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.blood_pressure.v2] \
        WHERE o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude >= 140 \
        ORDER BY c/context/start_time DESC, c/uid/value ASC LIMIT 5",
    "SELECT o/data[at0001, 'a]b']/value FROM OBSERVATION o",
    "SELECT c FROM EHR e WHERE c/n = 0.000001 AND c/m = 123456789.125",
    "SELECT CURRENT_DATE_TIME() AS now FROM EHR e",
];

#[test]
fn format_is_idempotent_and_reparses_to_an_equal_tree() {
    for text in QUERIES {
        let original: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text:?}: {e}"));
        let once = format(text).unwrap();
        let reparsed: AqlQuery = once.parse().unwrap_or_else(|e| {
            panic!("{text:?} formatted to {once:?}, which does not parse: {e}")
        });
        assert_eq!(
            reparsed, original,
            "{text:?} formatted to {once:?}, a different tree"
        );
        assert_eq!(
            format(&once).unwrap(),
            once,
            "formatting {text:?} is not idempotent"
        );
    }
}

#[test]
fn format_is_display() {
    for text in QUERIES {
        let query: AqlQuery = text.parse().unwrap();
        assert_eq!(format(text).unwrap(), query.to_string());
    }
}

#[test]
fn format_does_not_check_aliases() {
    // Formatting is not a verdict: a query with an unbound alias still tidies.
    assert_eq!(
        format("select o/value from COMPOSITION c").unwrap(),
        "SELECT o/value FROM COMPOSITION c"
    );
}

#[test]
fn format_passes_a_parse_error_through() {
    let error = format("SELECT * FROM COMPOSITION c").unwrap_err();
    assert!(error.reason.contains("SELECT *"), "{error}");
    let error = format("SELECT c FROM COMPOSITION c LIMIT").unwrap_err();
    assert_eq!(error.offset, "SELECT c FROM COMPOSITION c LIMIT".len());
}
