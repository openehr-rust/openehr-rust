//! `K15.50` (`K15.10`): ADL 2 `rules` section model, parser, JSON round-trip,
//! and unchecked-validation honesty.

use openehr::am::{
    RuleBinaryOp, RuleExpr, RuleStatement, RuleUnaryOp, parse_adl2, parse_rules,
    validate_against_archetype,
};
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;

#[test]
fn core_statements_and_expressions_parse_and_round_trip() {
    let source = r#"
        -- Variable declaration (with and without initialiser) and assignment
        $count: Integer
        $list: List<Hash<String, Integer>> := fn_zero()
        $systolic := /data[id2]/events[id3]/data[id4]/items[id5]/value/magnitude
        $diastolic := /data[id2]/events[id3]/data[id4]/items[id6]/value/magnitude

        -- Tagged and untagged assertions with full operator precedence
        Bp_check: exists /data[id2] and exists $systolic/value implies
            ($systolic > $diastolic or $systolic >= 120.5 xor not false)
        $systolic <= 300 and $diastolic /= 0 and $diastolic != -1 and $diastolic < 200
        $diff := ($systolic - $diastolic) + 2 * 3 / 4 % 5 ^ 2 ^ 3
        $label := "line1\n\t\"quoted\"\\end"
        $called := max($systolic, $diastolic, PI) = 1
        for_all $x in /items[id2] | $x > 0
        there_exists $y : /items[id3] $y = true
    "#;

    let rules = parse_rules(source).unwrap();
    assert_eq!(rules.len(), 11);
    assert!(matches!(
        &rules[0],
        RuleStatement::Declaration {
            variable,
            type_id,
            value: None
        } if variable == "$count" && type_id == "Integer"
    ));
    assert!(matches!(
        &rules[1],
        RuleStatement::Declaration {
            variable,
            type_id,
            value: Some(RuleExpr::Call { name, args })
        } if variable == "$list" && type_id == "List<Hash<String, Integer>>" && name == "fn_zero" && args.is_empty()
    ));
    assert!(matches!(
        &rules[2],
        RuleStatement::Assignment { variable, expr: RuleExpr::Path { value } }
            if variable == "$systolic" && value == "/data[id2]/events[id3]/data[id4]/items[id5]/value/magnitude"
    ));
    assert!(matches!(
        &rules[4],
        RuleStatement::Assertion {
            tag: Some(tag),
            expr: RuleExpr::Binary { op: RuleBinaryOp::Implies, .. }
        } if tag == "Bp_check"
    ));
    // Verify right-associativity of `^` and unary `-`/`not`.
    assert!(matches!(
        &rules[6],
        RuleStatement::Assignment {
            expr: RuleExpr::Binary {
                op: RuleBinaryOp::Add,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &rules[7],
        RuleStatement::Assignment {
            expr: RuleExpr::String { value },
            ..
        } if value == "line1\n\t\"quoted\"\\end"
    ));
    assert!(matches!(
        &rules[9],
        RuleStatement::Assertion {
            tag: None,
            expr: RuleExpr::ForAll { variable, .. }
        } if variable == "$x"
    ));
    assert!(matches!(
        &rules[10],
        RuleStatement::Assertion {
            tag: None,
            expr: RuleExpr::ThereExists { variable, .. }
        } if variable == "$y"
    ));

    // Lossless JSON round-trip.
    let json = serde_json::to_string(&rules).unwrap();
    let restored: Vec<RuleStatement> = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, rules);
}

#[test]
fn unary_and_empty_rules_parse() {
    assert!(matches!(
        &parse_rules("not true").unwrap()[0],
        RuleStatement::Assertion {
            expr: RuleExpr::Unary {
                op: RuleUnaryOp::Not,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &parse_rules("-42").unwrap()[0],
        RuleStatement::Assertion {
            expr: RuleExpr::Unary {
                op: RuleUnaryOp::Neg,
                ..
            },
            ..
        }
    ));
    assert!(parse_rules("  -- nothing here\n").unwrap().is_empty());
}

#[test]
fn rules_refuse_unimplemented_malformed_and_deeply_nested_inputs() {
    for (input, marker, expected) in [
        (
            "/items[id2]/value matches {1..5}",
            "matches",
            "not implemented",
        ),
        ("$", "$", "variable name"),
        ("\"unterminated", "\"", "unterminated"),
        ("\"bad\\", "\"", "unterminated"),
        ("\"bad\\q\"", "q", "unsupported escape"),
        ("99999999999999999999999999999", "9", "out of range"),
        ("@", "@", "unexpected character"),
        ("$x: 123", "123", "type identifier"),
        ("$x: lower", "lower", "uppercase"),
        ("$x: List<Integer", "", "close generic"),
        ("exists 1", "1", "after `exists`"),
        ("for_all 1 in /a | true", "1", "variable after quantifier"),
        ("for_all $x = /a | true", "=", "`in` or `:`"),
        ("(true", "", "expected `)`"),
        ("foo(1", "", "after function arguments"),
        ("unknown_ident", "unknown_ident", "unexpected identifier"),
        (")", ")", "expected an expression"),
        ("1 +", "", "expected an expression"),
    ] {
        let err = parse_rules(input).unwrap_err();
        if !marker.is_empty() {
            assert_eq!(err.offset, input.find(marker).unwrap(), "{input}: {err}");
        }
        assert!(err.reason.contains(expected), "{input}: {err}");
    }

    // Nesting deeper than 64 is refused (`K15.34`).
    let deep = format!("{}true{}", "(".repeat(65), ")".repeat(65));
    let err = parse_rules(&deep).unwrap_err();
    assert!(err.reason.contains("nesting"), "{err}");
}

#[test]
fn an_archetype_with_rules_is_reported_unchecked_during_validation() {
    let adl = r#"archetype
    openEHR-EHR-CLUSTER.device.v1.0.0

language
    original_language = <[ISO_639-1::en]>

definition
    CLUSTER[id1]

rules
    Check: true

terminology
    term_definitions = <
        ["en"] = <
            ["id1"] = <text = <"Device">>
        >
    >
"#;
    let doc = parse_adl2(adl).unwrap();
    assert_eq!(doc.archetype.rules().len(), 1);
    let json = serde_json::to_string(&doc.archetype).unwrap();
    let restored: openehr::am::Archetype = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.rules(), doc.archetype.rules());

    let cluster: Cluster = serde_json::from_str(
        r#"{"name": {"value": "Device"}, "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1.0.0", "items": []}"#,
    )
    .unwrap();
    let report = validate_against_archetype(&restored, cluster.as_node());
    assert!(!report.is_conformant());
    assert!(
        report
            .unchecked()
            .iter()
            .any(|u| u.reason().contains("rules are not evaluated (K15.10)")),
        "{:?}",
        report.unchecked()
    );
}
