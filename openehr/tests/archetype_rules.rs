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
        ("1 = 3.", ".", "unexpected character"),
        ("$x: 123", "123", "type identifier"),
        ("$x: lower", "lower", "uppercase"),
        ("$x: List<Integer", "", "close generic"),
        ("exists 1", "1", "after `exists`"),
        ("for_all 1 in /a | true", "1", "variable after quantifier"),
        ("for_all $x = /a | true", "=", "`in` or `:`"),
        ("for_all $x of /a | true", "of", "`in` or `:`"),
        // A `/` begins a path only before a name; before a digit it divides.
        ("1 = /2", "/", "expected an expression"),
        ("(true", "", "expected `)`"),
        ("(true false", "false", "expected `)`"),
        ("$x: List<Integer(", "(", "close generic"),
        ("1 = \"é\\z\"", "z", "unsupported escape"),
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

/// Every spelling of every operator, and what binds tighter.
#[test]
fn operators_have_their_spellings_and_their_precedence() {
    let shown = |source: &str| {
        fn show(expr: &RuleExpr) -> String {
            match expr {
                RuleExpr::Binary { op, left, right } => {
                    format!("({} {op:?} {})", show(left), show(right))
                }
                RuleExpr::Unary { op, expr } => format!("({op:?} {})", show(expr)),
                RuleExpr::Integer { value } => value.to_string(),
                RuleExpr::Real { value } | RuleExpr::Path { value } => value.clone(),
                RuleExpr::Variable { name } => name.clone(),
                other => format!("{other:?}"),
            }
        }
        let statements = parse_rules(source).unwrap();
        let [RuleStatement::Assertion { tag: None, expr }] = &statements[..] else {
            panic!("{source}: {statements:?}");
        };
        show(expr)
    };
    for (spelling, name) in [
        ("implies", "Implies"),
        ("or", "Or"),
        ("xor", "Xor"),
        ("and", "And"),
        ("=", "Eq"),
        ("/=", "Ne"),
        ("!=", "Ne"),
        ("<", "Lt"),
        ("<=", "Le"),
        (">", "Gt"),
        (">=", "Ge"),
        ("+", "Add"),
        ("-", "Sub"),
        ("*", "Mul"),
        ("/", "Div"),
        ("%", "Mod"),
        ("^", "Pow"),
    ] {
        assert_eq!(shown(&format!("$a {spelling} 2")), format!("($a {name} 2)"));
    }
    for (source, expected) in [
        ("$a>=1.5", "($a Ge 1.5)"),
        ("8/2/2", "((8 Div 2) Div 2)"),
        ("/a/b/2", "/a/b/2"),
        ("2^3^2", "(2 Pow (3 Pow 2))"),
        ("1+2*3", "(1 Add (2 Mul 3))"),
        ("(1+2)*3", "((1 Add 2) Mul 3)"),
        ("not $a and $b", "((Not $a) And $b)"),
        ("$a or $b xor $c and $d", "($a Or ($b Xor ($c And $d)))"),
        ("$a implies $b or $c", "($a Implies ($b Or $c))"),
        ("-1 < 2 -- less\n", "((Neg 1) Lt 2)"),
    ] {
        assert_eq!(shown(source), expected, "{source}");
    }
    // After a value a `/` divides, so `b` is a name and not a path.
    for source in ["$a /b", "PI /b", "1 /b", "(1) /b"] {
        let error = parse_rules(source).unwrap_err();
        assert!(error.reason.contains("identifier `b`"), "{error}");
    }
}

/// The tree nests 64 deep and no deeper, whichever way it is written. A chain of
/// operators nests too, without a bracket in it (`K15.50`, `A-201`).
#[test]
fn an_expression_nests_to_the_bound_and_no_further() {
    let around = |open: &str, inner: &str, close: &str, n: usize| {
        format!("{}{inner}{}", open.repeat(n), close.repeat(n))
    };
    for (open, inner, close, deepest) in [
        ("", "$a", " + 1", 63),
        ("", "$a", " * 2", 63),
        ("", "$a", " and $b", 63),
        ("", "$a", " or $b", 63),
        ("", "$a", " xor $b", 63),
        ("", "$a", " implies $b", 63),
        ("2 ^ ", "2", "", 63),
        ("not ", "$a", "", 63),
        ("- ", "1", "", 63),
        ("f(", "1", ")", 31),
        ("for_all $i in /a | ", "$i", "", 63),
        ("there_exists $i in /a | ", "$i", "", 63),
        ("(", "$a", ")", 64),
        ("($a + ", "1", ")", 63),
    ] {
        let rules = parse_rules(&around(open, inner, close, deepest)).unwrap();
        let json = serde_json::to_string(&rules).unwrap();
        let read = serde_json::from_str::<Vec<RuleStatement>>(&json);
        assert_eq!(read.unwrap(), rules, "{open}{close}");
        for n in [deepest + 1, 10_000] {
            let error = parse_rules(&around(open, inner, close, n)).unwrap_err();
            assert!(error.reason.contains("nesting"), "{open}{close}: {error}");
        }
    }
    let list = |n: usize| format!("$x: {}", around("List<", "Real", ">", n));
    assert!(parse_rules(&list(64)).is_ok());
    for n in [65, 10_000] {
        let error = parse_rules(&list(n)).unwrap_err();
        assert!(error.reason.contains("nesting"), "{error}");
    }
}

/// What stands side by side is not nested.
#[test]
fn siblings_do_not_nest() {
    let many = |one: &str| format!("f({}1)", format!("{one}, ").repeat(100));
    for one in [
        "(1)",
        "f(1)",
        "not $a",
        "- 1",
        "2 ^ 2",
        "for_all $i in /a | $i",
        "there_exists $i in /a | $i",
    ] {
        assert!(parse_rules(&many(one)).is_ok(), "{one}");
    }
    let types = format!("$x: Map<{}Real>", "List<Real>, ".repeat(100));
    assert!(parse_rules(&types).is_ok());
}
