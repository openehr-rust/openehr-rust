//! OPT 1.4 XML ingestion into `OperationalTemplate` (`K15.8`, `K15.9`, `K15.16`,
//! `K15.53`).
//!
//! Each constraint is checked by what it does to a record, not by how it was
//! converted.

use openehr::am::{
    ArchetypeReport, IngestedOpt14, OperationalTemplate, parse_opt14_xml, validate_against_opt,
};
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;

const CONFORMS: &str = "conforms";
const VIOLATES: &str = "violates";
const UNCHECKED: &str = "unchecked";

/// The `IntervalOf…` of the schema, from `lower..upper`. A side left blank is
/// unbounded.
fn interval(name: &str, bounds: &str) -> String {
    let (lower, upper) = bounds.split_once("..").unwrap();
    let side = |which: &str, bound: &str| {
        if bound.is_empty() {
            format!("<{which}_unbounded>true</{which}_unbounded>")
        } else {
            format!(
                "<{which}_included>true</{which}_included>\
                 <{which}_unbounded>false</{which}_unbounded><{which}>{bound}</{which}>"
            )
        }
    };
    format!(
        "<{name}>{}{}</{name}>",
        side("lower", lower),
        side("upper", upper)
    )
}

fn object(kind: &str, class: &str, code: &str, count: &str, inner: &str) -> String {
    let count = interval("occurrences", count);
    format!(
        r#"<children xsi:type="{kind}"><rm_type_name>{class}</rm_type_name>{count}<node_id>{code}</node_id>{inner}</children>"#
    )
}

fn single(name: &str, existence: &str, children: &str) -> String {
    let existence = interval("existence", existence);
    format!(
        r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>{name}</rm_attribute_name>{existence}{children}</attributes>"#
    )
}

fn items(children: &str) -> String {
    let (existence, size) = (interval("existence", "0..1"), interval("interval", "0.."));
    format!(
        r#"<attributes xsi:type="C_MULTIPLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name>{existence}{children}<cardinality><is_ordered>false</is_ordered><is_unique>false</is_unique>{size}</cardinality></attributes>"#
    )
}

fn primitive(class: &str, kind: &str, inner: &str) -> String {
    let item = format!(r#"<item xsi:type="{kind}">{inner}</item>"#);
    object("C_PRIMITIVE_OBJECT", class, "", "1..1", &item)
}

const TERM: &str =
    r#"<term_definitions code="at0000"><items id="text">Root</items></term_definitions>"#;

/// A template of one `CLUSTER`, whose definition ends with `inner`.
fn template(inner: &str) -> String {
    let count = interval("occurrences", "1..1");
    format!(
        r#"<template xmlns="http://schemas.openehr.org/v1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
             <language><terminology_id><value>ISO_639-1</value></terminology_id><code_string>en</code_string></language>
             <template_id><value>t</value></template_id>
             <concept>t</concept>
             <definition>
               <rm_type_name>CLUSTER</rm_type_name>{count}<node_id>at0000</node_id>
               {inner}
               <archetype_id><value>openEHR-EHR-CLUSTER.t.v1</value></archetype_id>
               {TERM}
             </definition>
           </template>"#
    )
}

/// A template of one `ELEMENT` whose `value` is held to `alternatives`.
fn element(alternatives: &str) -> String {
    let value = single("value", "0..1", alternatives);
    template(&items(&object(
        "C_COMPLEX_OBJECT",
        "ELEMENT",
        "at0001",
        "0..1",
        &value,
    )))
}

fn read(source: &str) -> IngestedOpt14 {
    parse_opt14_xml(source).unwrap_or_else(|error| panic!("{error} in {source}"))
}

fn check(source: &str, items: &str) -> ArchetypeReport {
    let record: Cluster = serde_json::from_str(&format!(
        r#"{{"name": {{"value": "T"}}, "archetype_node_id": "openEHR-EHR-CLUSTER.t.v1", "items": [{items}]}}"#
    ))
    .unwrap();
    validate_against_opt(&read(source).opt, record.as_node())
}

fn verdict(source: &str, items: &str) -> &'static str {
    let report = check(source, items);
    match (report.violations(), report.unchecked()) {
        ([], []) => CONFORMS,
        ([], _) => UNCHECKED,
        _ => VIOLATES,
    }
}

/// An `ELEMENT` of a record, holding `value`.
fn holding(name: &str, value: &str) -> String {
    format!(
        r#"{{"_type": "ELEMENT", "name": {{"value": "{name}"}}, "archetype_node_id": "at0001", "value": {value}}}"#
    )
}

/// Holds one `ELEMENT.value` to `alternatives`, and gives it each value in turn.
#[track_caller]
fn values(alternatives: &str, expected: &[(&str, &str)]) {
    let source = element(alternatives);
    for (value, wanted) in expected {
        assert_eq!(verdict(&source, &holding("E", value)), *wanted, "{value}");
    }
}

#[track_caller]
fn refused(source: &str, reason: &str) {
    match parse_opt14_xml(source) {
        Ok(_) => panic!("accepted, not refused for {reason:?}: {source}"),
        Err(error) => assert!(error.reason.contains(reason), "{error}, not {reason:?}"),
    }
}

fn phrase(terminology: &str, code: &str) -> String {
    format!(r#"{{"terminology_id": {{"value": "{terminology}"}}, "code_string": "{code}"}}"#)
}

fn coded(terminology: &str, code: &str) -> String {
    let code = phrase(terminology, code);
    format!(r#"{{"_type": "DV_CODED_TEXT", "value": "x", "defining_code": {code}}}"#)
}

/// `DV_CODED_TEXT` whose `defining_code` is the given `C_OBJECT`.
fn defining(kind: &str, inner: &str) -> String {
    let code = object(kind, "CODE_PHRASE", "", "1..1", inner);
    let code = single("defining_code", "1..1", &code);
    object("C_COMPLEX_OBJECT", "DV_CODED_TEXT", "", "1..1", &code)
}

const LOCAL: &str = "<terminology_id><value>local</value></terminology_id>";

#[test]
fn ingests_opt14_xml_and_validates_offline() {
    let source = format!("\u{feff}<?xml version=\"1.0\"?><!-- c -->{}", element(""));
    let ingested = read(&source);
    assert_eq!(ingested.template_id, "t");
    assert_eq!(ingested.concept.as_deref(), Some("t"));
    for unnamed in ["", "<concept/>"] {
        let source = source.replace("<concept>t</concept>", unnamed);
        assert_eq!(read(&source).concept, None);
    }
    assert_eq!(ingested.provenance.source_syntax, "OPT 1.4 XML");
    assert_eq!(ingested.provenance.source_digest.len(), 64);
    assert!(ingested.opt.archetype().is_flat());
    let left_out = |name: &str| {
        let said = format!("left out `<{name}>`");
        ingested
            .provenance
            .conversions
            .iter()
            .any(|c| c.contains(&said))
    };
    assert!(left_out("concept") && !left_out("annotations"));

    let json = serde_json::to_string(&ingested.opt).unwrap();
    let again: OperationalTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(again, ingested.opt);

    let any = r#"{"_type": "DV_BOOLEAN", "value": true}"#;
    assert_eq!(verdict(&source, &holding("E", any)), CONFORMS);
    let twice = format!("{0},{0}", holding("E", any));
    assert_eq!(verdict(&source, &twice), VIOLATES);
}

#[test]
fn a_code_phrase_is_held_to_its_terminology_and_codes() {
    let codes = format!("{LOCAL}<code_list>at0004</code_list><code_list>at0005</code_list>");
    values(
        &defining("C_CODE_PHRASE", &codes),
        &[
            (&coded("local", "at0004"), CONFORMS),
            (&coded("local", "at0005"), CONFORMS),
            (&coded("local", "at0006"), VIOLATES),
            // The same code means another thing elsewhere.
            (&coded("openehr", "at0004"), VIOLATES),
        ],
    );
    // A terminology named without a version is any version of it.
    let name = |name: &str| format!("<terminology_id><value>{name}</value></terminology_id>");
    values(
        &defining("C_CODE_PHRASE", &name("ICD-10")),
        &[
            (&coded("ICD-10", "A"), CONFORMS),
            (&coded("ICD-10(2019)", "A"), CONFORMS),
            (&coded("ICD-100(2019)", "A"), VIOLATES),
        ],
    );
    values(
        &defining("C_CODE_PHRASE", &name("ICD-10(2019)")),
        &[
            (&coded("ICD-10(2019)", "A"), CONFORMS),
            (&coded("ICD-10(2016)", "A"), VIOLATES),
            (&coded("ICD-10", "A"), VIOLATES),
        ],
    );
    for unnamed in ["", "<terminology_id/>"] {
        values(
            &defining("C_CODE_PHRASE", unnamed),
            &[(&coded("anything", "A"), CONFORMS)],
        );
    }
}

/// What only another artefact could say is not passed and not refused.
#[test]
fn a_reference_to_codes_elsewhere_is_unchecked() {
    let one = coded("SNOMED-CT", "1");
    let uri = "<referenceSetUri>terminology:SNOMED-CT</referenceSetUri>";
    values(&defining("C_CODE_REFERENCE", uri), &[(&one, UNCHECKED)]);
    let reference = "<reference>ac0001</reference>";
    values(&defining("CONSTRAINT_REF", reference), &[(&one, UNCHECKED)]);
    refused(
        &element(&defining("CONSTRAINT_REF", "<reference>at0001</reference>")),
        "not the code of a constraint",
    );
}

#[test]
fn a_quantity_is_held_to_one_of_its_units() {
    let property = "<property><terminology_id><value>openehr</value></terminology_id><code_string>127</code_string></property>";
    let quantity = |inner: &str| object("C_DV_QUANTITY", "DV_QUANTITY", "", "1..1", inner);
    let list = format!(
        "{property}<list>{}{}<units>Cel</units></list><list>{}<units>[degF]</units></list><list>{}<units>K</units></list>",
        interval("magnitude", "30.0..45.0"),
        interval("precision", "1..1"),
        interval("magnitude", "86..113"),
        interval("magnitude", ".."),
    );
    let value = |magnitude: &str, units: &str, more: &str| {
        format!(r#"{{"_type": "DV_QUANTITY", "magnitude": {magnitude}, "units": "{units}"{more}}}"#)
    };
    values(
        &quantity(&list),
        &[
            (&value("37.5", "Cel", ""), CONFORMS),
            (&value("37.5", "Cel", r#", "precision": 1"#), CONFORMS),
            (&value("37.5", "Cel", r#", "precision": 2"#), VIOLATES),
            (&value("99.0", "[degF]", r#", "precision": 2"#), CONFORMS),
            // The range of one unit is not another's.
            (&value("99.0", "Cel", ""), VIOLATES),
            (&value("37.5", "[degF]", ""), VIOLATES),
            (&value("9000.0", "K", ""), CONFORMS),
            (&value("37.5", "kg", ""), VIOLATES),
        ],
    );
    let said = "left out the `<property>`";
    let notes = |inner: &str| read(&element(&quantity(inner))).provenance.conversions;
    assert!(notes(&list).iter().any(|c| c.contains(said)));

    let json = serde_json::to_string(&read(&element(&quantity(&list))).opt).unwrap();
    for (attribute, class) in [
        ("magnitude", "Real"),
        ("precision", "Integer"),
        ("units", "String"),
    ] {
        let named = format!(r#""rm_attribute_name":"{attribute}""#);
        let (_, after) = json.split_once(&named).unwrap();
        let (_, named) = after.split_once(r#""rm_type_name":""#).unwrap();
        assert!(named.starts_with(class), "{attribute}: {named}");
    }

    // openEHR's terminology says which units measure a property, not the template.
    let any = value("1.0", "kg", "");
    values(&quantity(property), &[(&any, UNCHECKED)]);
    assert!(!notes(property).iter().any(|c| c.contains(said)));
    values(&quantity(""), &[(&any, CONFORMS)]);
}

#[test]
fn an_ordinal_and_a_scale_are_held_to_value_and_symbol_together() {
    let code = |code: &str| format!("{LOCAL}<code_string>{code}</code_string>");
    let item = |value: &str, symbol: &str| {
        format!("<list><value>{value}</value><symbol>{symbol}</symbol></list>")
    };
    let full = |c: &str| format!("<value/><defining_code>{}</defining_code>", code(c));
    for (kind, class, one, two) in [
        ("C_DV_ORDINAL", "DV_ORDINAL", "1", "2"),
        ("C_DV_SCALE", "DV_SCALE", "0.5", "1.5"),
    ] {
        // A symbol is written in either of two shapes.
        let list = item(one, &full("at0011")) + &item(two, &code("at0012"));
        let value = |value: &str, c: &str| {
            let symbol = coded("local", c);
            format!(r#"{{"_type": "{class}", "value": {value}, "symbol": {symbol}}}"#)
        };
        values(
            &object(kind, class, "", "1..1", &list),
            &[
                (&value(one, "at0011"), CONFORMS),
                (&value(two, "at0012"), CONFORMS),
                (&value(one, "at0012"), VIOLATES),
                (&value("7", "at0011"), VIOLATES),
            ],
        );
        values(
            &object(kind, class, "", "1..1", ""),
            &[(&value("7", "at0099"), CONFORMS)],
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn primitives_are_held_to_what_they_state() {
    let hold = |class: &str, attribute: &str, leaf: &str| {
        let attribute = single(attribute, "1..1", leaf);
        object("C_COMPLEX_OBJECT", class, "", "1..1", &attribute)
    };
    let json = |class: &str, attribute: &str, value: &str| {
        format!(r#"{{"_type": "{class}", "{attribute}": {value}}}"#)
    };
    let range = |bounds: &str| interval("range", bounds);
    let text = |inner: &str| hold("DV_TEXT", "value", &primitive("STRING", "C_STRING", inner));
    let list = "<list>a &amp; b</list><list>&#x3C;c&#62;</list><list><![CDATA[<d>&amp;]]></list>";
    let open = format!("{list}<list_open>true</list_open>");
    let closed = format!("{list}<list_open>0</list_open>");
    for (constraint, class, attribute, rows) in [
        (
            text(list),
            "DV_TEXT",
            "value",
            [
                (r#""a & b""#, CONFORMS),
                (r#""<c>""#, CONFORMS),
                (r#""a""#, VIOLATES),
            ],
        ),
        (
            text(&closed),
            "DV_TEXT",
            "value",
            [
                (r#""<d>&amp;""#, CONFORMS),
                (r#""<d>&""#, VIOLATES),
                (r#""a""#, VIOLATES),
            ],
        ),
        (
            text(&open),
            "DV_TEXT",
            "value",
            [
                (r#""a & b""#, CONFORMS),
                (r#""a""#, CONFORMS),
                (r#""b""#, CONFORMS),
            ],
        ),
        (
            text("<pattern>[A-Z]+</pattern>"),
            "DV_TEXT",
            "value",
            [
                (r#""OK""#, CONFORMS),
                (r#""ok""#, VIOLATES),
                (r#""O1""#, VIOLATES),
            ],
        ),
        (
            hold(
                "DV_COUNT",
                "magnitude",
                &primitive("INTEGER", "C_INTEGER", &range("1..10")),
            ),
            "DV_COUNT",
            "magnitude",
            [("1", CONFORMS), ("10", CONFORMS), ("11", VIOLATES)],
        ),
        (
            hold(
                "DV_COUNT",
                "magnitude",
                &primitive("INTEGER", "C_INTEGER", "<list>3</list><list>5</list>"),
            ),
            "DV_COUNT",
            "magnitude",
            [("3", CONFORMS), ("5", CONFORMS), ("4", VIOLATES)],
        ),
        (
            hold(
                "DV_COUNT",
                "magnitude",
                &primitive("INTEGER", "C_INTEGER", &range("5..")),
            ),
            "DV_COUNT",
            "magnitude",
            [("5", CONFORMS), ("500", CONFORMS), ("4", VIOLATES)],
        ),
        (
            hold(
                "DV_DATE",
                "value",
                &primitive("DATE", "C_DATE", &range("2020-01-01..2020-12-31")),
            ),
            "DV_DATE",
            "value",
            [
                (r#""2020-06-01""#, CONFORMS),
                (r#""2021-06-01""#, VIOLATES),
                (r#""2019-06-01""#, VIOLATES),
            ],
        ),
        (
            hold(
                "DV_TIME",
                "value",
                &primitive("TIME", "C_TIME", &range("08:00:00..17:00:00")),
            ),
            "DV_TIME",
            "value",
            [
                (r#""09:00:00""#, CONFORMS),
                (r#""18:00:00""#, VIOLATES),
                (r#""07:00:00""#, VIOLATES),
            ],
        ),
        (
            hold(
                "DV_DATE_TIME",
                "value",
                &primitive("DATE_TIME", "C_DATE_TIME", &range("2020-01-01T00:00:00..")),
            ),
            "DV_DATE_TIME",
            "value",
            [
                (r#""2020-06-01T00:00:00""#, CONFORMS),
                (r#""2021-06-01T00:00:00""#, CONFORMS),
                (r#""2019-06-01T00:00:00""#, VIOLATES),
            ],
        ),
        (
            hold(
                "DV_DURATION",
                "value",
                &primitive("DURATION", "C_DURATION", &range("PT0S..PT1H")),
            ),
            "DV_DURATION",
            "value",
            [
                (r#""PT30M""#, CONFORMS),
                (r#""PT2H""#, VIOLATES),
                (r#""PT1H""#, CONFORMS),
            ],
        ),
    ] {
        let rows = rows.map(|(value, wanted)| (json(class, attribute, value), wanted));
        let rows: Vec<_> = rows
            .iter()
            .map(|(value, wanted)| (value.as_str(), *wanted))
            .collect();
        values(&constraint, &rows);
    }
    // A schema boolean is also written `1` and `0`.
    let only_true = "<true_valid> 1 </true_valid><false_valid>0</false_valid>";
    values(
        &hold(
            "DV_BOOLEAN",
            "value",
            &primitive("BOOLEAN", "C_BOOLEAN", only_true),
        ),
        &[
            (r#"{"_type": "DV_BOOLEAN", "value": true}"#, CONFORMS),
            (r#"{"_type": "DV_BOOLEAN", "value": false}"#, VIOLATES),
        ],
    );
    let reals = "<list>0.5</list><list>1.5</list>";
    values(
        &hold(
            "DV_QUANTITY",
            "magnitude",
            &primitive("REAL", "C_REAL", reals),
        ),
        &[
            (
                r#"{"_type": "DV_QUANTITY", "magnitude": 1.5, "units": "m"}"#,
                CONFORMS,
            ),
            (
                r#"{"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "m"}"#,
                VIOLATES,
            ),
        ],
    );
    let pattern = "<pattern>yyyy-mm-dd</pattern>";
    values(
        &hold("DV_DATE", "value", &primitive("DATE", "C_DATE", pattern)),
        &[
            (r#"{"_type": "DV_DATE", "value": "2020-06-01"}"#, CONFORMS),
            (r#"{"_type": "DV_DATE", "value": "2020"}"#, VIOLATES),
        ],
    );
    let pattern = "<pattern> yyyy-??-?? </pattern>";
    values(
        &hold("DV_DATE", "value", &primitive("DATE", "C_DATE", pattern)),
        &[(r#"{"_type": "DV_DATE", "value": "2020"}"#, CONFORMS)],
    );
}

#[test]
fn an_assumed_value_is_carried_and_a_domain_types_is_noted() {
    let json = |leaf: &str| {
        let value = single("value", "1..1", leaf);
        let ingested = read(&element(&object(
            "C_COMPLEX_OBJECT",
            "DV_X",
            "",
            "1..1",
            &value,
        )));
        serde_json::to_string(&ingested.opt).unwrap()
    };
    let flags = "<true_valid>true</true_valid><false_valid>true</false_valid>";
    for (kind, stated, assumed, wanted) in [
        ("C_BOOLEAN", flags, "0", "false"),
        ("C_INTEGER", "", " 5 ", "5"),
        ("C_REAL", "", "1.50", "1.50"),
        ("C_STRING", "", "x", r#""x""#),
    ] {
        let inner = format!("{stated}<assumed_value>{assumed}</assumed_value>");
        let json = json(&primitive("X", kind, &inner));
        assert!(
            json.contains(&format!(r#""assumed_value":{wanted}"#)),
            "{kind}: {json}"
        );
    }
    let assumed = format!("<assumed_value>{LOCAL}</assumed_value>{LOCAL}");
    let source = element(&defining("C_CODE_PHRASE", &assumed));
    let notes = read(&source).provenance.conversions;
    assert!(
        notes
            .iter()
            .any(|c| c.contains("`<assumed_value>` of a domain type"))
    );
}

/// ADL 1.4 leaves whether a single-valued attribute is there to `existence`.
#[test]
fn a_child_of_an_optional_attribute_does_not_make_it_required() {
    let empty = r#"{"_type": "ELEMENT", "name": {"value": "E"}, "archetype_node_id": "at0001"}"#;
    let text = |count: &str| object("C_COMPLEX_OBJECT", "DV_TEXT", "", count, "");
    let stated = |existence: &str, children: &str| {
        let value = single("value", existence, children);
        template(&items(&object(
            "C_COMPLEX_OBJECT",
            "ELEMENT",
            "at0001",
            "0..1",
            &value,
        )))
    };
    assert_eq!(verdict(&stated("0..1", &text("1..1")), empty), CONFORMS);
    assert_eq!(verdict(&stated("1..1", &text("0..1")), empty), VIOLATES);
    // One of several is enough, whatever each says of itself.
    let value = holding("E", r#"{"_type": "DV_BOOLEAN", "value": true}"#);
    let boolean = |count: &str| object("C_COMPLEX_OBJECT", "DV_BOOLEAN", "", count, "");
    let either = text("1..1") + &boolean("1..1");
    assert_eq!(verdict(&stated("1..1", &either), &value), CONFORMS);
    // A prohibition is not a count.
    let not_that = text("1..1") + &boolean("0..0");
    assert_eq!(verdict(&stated("1..1", &not_that), &value), VIOLATES);
    refused(&stated("1..1", &text("0..2")), "VACSO");
    refused(&stated("1..1", &text("0..")), "VACSO");
}

/// A node renamed twice is two siblings with one code (`A-194`).
#[test]
fn siblings_that_share_a_code_are_told_apart() {
    let named = |name: &str, count: &str| {
        let leaf = primitive("STRING", "C_STRING", &format!("<list>{name}</list>"));
        let name = single("value", "1..1", &leaf);
        let name = object("C_COMPLEX_OBJECT", "DV_TEXT", "", "1..1", &name);
        let name = single("name", "1..1", &name);
        object("C_COMPLEX_OBJECT", "ELEMENT", "at0001", count, &name)
    };
    let source = template(&items(&(named("Left", "0..1") + &named("Right", "1..1"))));
    let any = r#"{"_type": "DV_BOOLEAN", "value": true}"#;
    let record = |names: &[&str]| {
        let all: Vec<_> = names.iter().map(|name| holding(name, any)).collect();
        all.join(",")
    };
    for (names, wanted) in [
        (&["Left", "Right"][..], CONFORMS),
        (&["Right"], CONFORMS),
        (&["Left"], VIOLATES),
        (&["Left", "Left", "Right"], VIOLATES),
        (&["Right", "Middle"], VIOLATES),
    ] {
        assert_eq!(verdict(&source, &record(names)), wanted, "{names:?}");
    }
}

fn assertion(name: &str, pattern: &str) -> String {
    format!(
        r#"<{name}><string_expression>s</string_expression><expression xsi:type="EXPR_BINARY_OPERATOR"><type>Boolean</type><operator>2007</operator><precedence_overridden>false</precedence_overridden><left_operand xsi:type="EXPR_LEAF"><type>String</type><item xsi:type="xsd:string">archetype_id/value</item><reference_type>attribute</reference_type></left_operand><right_operand xsi:type="EXPR_LEAF"><type>C_STRING</type><item xsi:type="C_STRING"><pattern>{pattern}</pattern></item><reference_type>constraint</reference_type></right_operand></expression></{name}>"#
    )
}

/// ADL 1.4 §5.3.8: the assertions "must be met". ADL 2 binds only a pair.
#[test]
fn a_slot_lets_in_what_its_assertions_do() {
    let filler = |concept: &str| {
        format!(
            r#"{{"_type": "CLUSTER", "name": {{"value": "F"}}, "archetype_node_id": "openEHR-EHR-CLUSTER.{concept}.v1", "archetype_details": {{"archetype_id": {{"value": "openEHR-EHR-CLUSTER.{concept}.v1"}}, "rm_version": "1.1.0"}}, "items": []}}"#
        )
    };
    let slot = |assertions: &str| object("ARCHETYPE_SLOT", "CLUSTER", "at0002", "0..", assertions);
    let includes = |pattern: &str| assertion("includes", pattern);
    let excludes = |pattern: &str| assertion("excludes", pattern);
    let device = r"openEHR-EHR-CLUSTER\.device\.v1";
    let exam = r"openEHR-EHR-CLUSTER\.exam\.v1";
    for (assertions, on_device, on_exam) in [
        (String::new(), CONFORMS, CONFORMS),
        (includes(".*"), CONFORMS, CONFORMS),
        (includes(device), CONFORMS, VIOLATES),
        (includes(device) + &includes(exam), CONFORMS, CONFORMS),
        (includes(device) + &excludes(".*"), CONFORMS, VIOLATES),
        (excludes(device), VIOLATES, CONFORMS),
        (includes(".*") + &excludes(device), VIOLATES, CONFORMS),
        (excludes(".*"), VIOLATES, VIOLATES),
        (includes(device) + &excludes(exam), UNCHECKED, UNCHECKED),
    ] {
        let source = template(&items(&slot(&assertions)));
        assert_eq!(
            verdict(&source, &filler("device")),
            on_device,
            "{assertions}"
        );
        assert_eq!(verdict(&source, &filler("exam")), on_exam, "{assertions}");
    }
    let good = includes("x");
    let other = "a slot assertion other than";
    for (from, to, reason) in [
        ("2007", "2001", other),
        ("archetype_id/value", "short_concept_name", other),
        ("EXPR_BINARY_OPERATOR", "EXPR_LEAF", other),
        (r#""C_STRING""#, r#""C_INTEGER""#, other),
        ("pattern>", "list>", "`<list>` under `<item>`"),
        (
            "<string_expression>s</string_expression>",
            "<variables/>",
            "`<variables>`",
        ),
    ] {
        assert!(good.contains(from), "{from}");
        refused(&template(&items(&slot(&good.replace(from, to)))), reason);
    }
}

fn embedded(words: &str, bound_to: &str, count: &str) -> String {
    let element = object("C_COMPLEX_OBJECT", "ELEMENT", "at0001", count, "");
    let inner = format!(
        r#"{}<archetype_id><value>openEHR-EHR-CLUSTER.device.v1</value></archetype_id>{TERM}<term_definitions code="at0001"><items id="text">{words}</items><items id="description">d</items><items id="comment">c</items></term_definitions><term_bindings terminology="LOINC"><items code="at0001"><value><terminology_id><value>LOINC</value></terminology_id><code_string>{bound_to}</code_string></value></items></term_bindings>"#,
        items(&element)
    );
    object("C_ARCHETYPE_ROOT", "CLUSTER", "at0000", "0..", &inner)
}

#[test]
fn an_embedded_archetype_brings_its_constraints_and_its_terms() {
    let source = template(&items(&embedded("Count", "1-1", "1..1")));
    let device = |items: &str| {
        format!(
            r#"{{"_type": "CLUSTER", "name": {{"value": "D"}}, "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1", "archetype_details": {{"archetype_id": {{"value": "openEHR-EHR-CLUSTER.device.v1"}}, "rm_version": "1.1.0"}}, "items": [{items}]}}"#
        )
    };
    let any = holding("E", r#"{"_type": "DV_BOOLEAN", "value": true}"#);
    assert_eq!(verdict(&source, &device(&any)), CONFORMS);
    let report = check(&source, &device(""));
    let owner = report.violations()[0].archetype_id().to_string();
    assert_eq!(owner, "openEHR-EHR-CLUSTER.device.v1");

    let once = read(&source);
    let terms = once
        .opt
        .component_terminology("openEHR-EHR-CLUSTER.device.v1")
        .unwrap();
    let term = terms.definition("at0001").unwrap();
    assert_eq!((term.text(), term.description()), ("Count", Some("d")));
    assert_eq!(term.other_items()["comment"], "c");
    assert_eq!(terms.bindings()["LOINC"]["at0001"], "[LOINC::1-1]");
    let kept = |ingested: &IngestedOpt14| {
        let first = |c: &&String| c.starts_with("kept the first");
        ingested.provenance.conversions.iter().filter(first).count()
    };
    assert_eq!(kept(&once), 0);

    // Embedded again with other words, which its one terminology cannot hold.
    let again = embedded("Count", "1-1", "1..1") + &embedded("Number", "2-2", "1..1");
    let twice = read(&template(&items(&again)));
    let terms = twice
        .opt
        .component_terminology("openEHR-EHR-CLUSTER.device.v1")
        .unwrap();
    assert_eq!(terms.definition("at0001").unwrap().text(), "Count");
    assert_eq!(terms.bindings()["LOINC"]["at0001"], "[LOINC::1-1]");
    assert_eq!(kept(&twice), 2);
}

/// Defaults are for a form to fill in. A constraint among them would be lost.
#[test]
fn template_defaults_are_left_out_and_constraints_among_them_refused() {
    let with = |child: &str| {
        let part = format!(
            "</definition><constraints><attributes><rm_attribute_name>value</rm_attribute_name><children>{child}</children><differential_path>/x</differential_path></attributes></constraints><annotations path='/a'/><annotations path='/b'/>"
        );
        element("").replace("</definition>", &part)
    };
    let notes = read(&with("<default_value/>")).provenance.conversions;
    for part in ["constraints", "annotations"] {
        let said = format!("left out `<{part}>`");
        assert_eq!(notes.iter().filter(|c| c.contains(&said)).count(), 1);
    }
    refused(&with("<attributes/>"), "`<attributes>` under `<children>`");
}

/// What the reader does not know may be a constraint, so it is never skipped.
#[test]
#[allow(clippy::too_many_lines)]
fn what_is_not_known_is_refused_by_name() {
    let text = |inner: &str| element(&primitive("STRING", "C_STRING", inner));
    let kind = |kind: &str| element(&object(kind, "X", "", "1..1", ""));
    let good = element(&primitive(
        "INTEGER",
        "C_INTEGER",
        &interval("range", "1..2"),
    ));
    let change = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        good.replacen(from, to, 1)
    };
    let excluded = "<lower_included>false</lower_included>";
    let quantity = "<list><units>m</units></list><list><units>s</units></list>";
    for (source, reason) in [
        (kind("C_DV_STATE"), "object xsi:type `C_DV_STATE`"),
        (
            kind("C_COMPLEX_OBJECT").replace("<node_id></node_id>", "<rules/>"),
            "`<rules>`",
        ),
        (
            element(&primitive("X", "C_OTHER", "")),
            "primitive xsi:type `C_OTHER`",
        ),
        (
            element(&primitive("X", "C_DATE", "<timezone_validity/>")),
            "`<timezone_validity>`",
        ),
        (
            element(&primitive("INTEGER", "C_INTEGER", "<pattern>1</pattern>")),
            "`<pattern>`",
        ),
        (
            element(&primitive("REAL", "C_REAL", "<pattern>1</pattern>")),
            "`<pattern>`",
        ),
        (
            text("<list>a</list><pattern>b</pattern>"),
            "both a `<list>` and a `<pattern>`",
        ),
        (
            text("<list>/a/</list>"),
            "would read as a regular expression",
        ),
        (
            change("C_SINGLE_ATTRIBUTE", "C_OTHER"),
            "attribute xsi:type `C_OTHER`",
        ),
        (
            change(r#" xsi:type="C_SINGLE_ATTRIBUTE""#, ""),
            "missing `xsi:type` on `<attributes>`",
        ),
        (
            change(
                "</rm_attribute_name>",
                "</rm_attribute_name><match_negated>true</match_negated>",
            ),
            "negated match",
        ),
        (
            change("</rm_attribute_name>", "</rm_attribute_name><other/>"),
            "`<other>` under `<attributes>`",
        ),
        (
            change("<rm_attribute_name>items", "text<rm_attribute_name>items"),
            "text in `<attributes>`",
        ),
        (
            change(
                "<node_id>at0000</node_id>",
                "<node_id>at0000</node_id><node_id/>",
            ),
            "has two `<node_id>`",
        ),
        (
            change("<rm_type_name>CLUSTER</rm_type_name>", ""),
            "missing required `<rm_type_name>`",
        ),
        (
            change("<rm_type_name>CLUSTER", "<rm_type_name>EVALUATION"),
            "VARDT",
        ),
        (
            change("openEHR-EHR-CLUSTER.t.v1", "nothing"),
            "ARCHETYPE_HRID",
        ),
        (
            change("<value>t</value>", "<value> </value>"),
            "empty `<value>`",
        ),
        (
            change("<lower>1</lower>", "<lower>x</lower>"),
            "invalid value `x` in `<lower>`",
        ),
        (
            change("<lower>1</lower>", ""),
            "either `<lower>` or `<lower_unbounded>`",
        ),
        (
            change("<upper>1</upper>", ""),
            "either `<upper>` or `<upper_unbounded>`",
        ),
        (
            change("<upper_unbounded>false", "<upper_unbounded>true"),
            "either `<upper>`",
        ),
        (
            change("<lower_unbounded>false", "<lower_unbounded>no"),
            "`no` in `<lower_unbounded>` is not a boolean",
        ),
        (
            change("<lower_included>true</lower_included>", excluded),
            "leaves out its own bound",
        ),
        (
            change("<upper_included>true", "<upper_included>false"),
            "leaves out its own bound",
        ),
        (
            template(&items(&object(
                "C_COMPLEX_OBJECT",
                "ELEMENT",
                "at0001",
                "..1",
                "",
            ))),
            "no lower bound",
        ),
        (
            template(&items(&object(
                "C_DV_QUANTITY",
                "DV_QUANTITY",
                "",
                "1..1",
                quantity,
            ))),
            "under a container",
        ),
        (change(" code=\"at0000\"", ""), "missing `code`"),
        (change(" id=\"text\"", ""), "missing `id`"),
        (
            change("id=\"text\"", "id=\"description\""),
            "no `text` item",
        ),
        (
            change(
                "</items></term",
                "</items><items id=\"text\">Again</items></term",
            ),
            "two `text` items",
        ),
    ] {
        refused(&source, reason);
    }
}

/// A bound that is left out is not one that is met.
#[test]
fn an_interval_may_leave_out_its_bounds() {
    let range = interval("range", "1..3").replace("_included>true", "_included>false");
    let leaf = primitive("INTEGER", "C_INTEGER", &range);
    let magnitude = single("magnitude", "1..1", &leaf);
    let count = |n: u8| format!(r#"{{"_type": "DV_COUNT", "magnitude": {n}}}"#);
    values(
        &object("C_COMPLEX_OBJECT", "DV_COUNT", "", "1..1", &magnitude),
        &[
            (&count(1), VIOLATES),
            (&count(2), CONFORMS),
            (&count(3), VIOLATES),
        ],
    );
}

#[test]
fn malformed_xml_is_refused() {
    let nested = |depth: usize| "<a>".repeat(depth) + &"</a>".repeat(depth);
    refused(&nested(65), "expected root");
    refused(&nested(66), "maximum depth");
    for (source, reason) in [
        ("<!-- c -->not-a-tag", "expected opening XML tag"),
        (
            "<?xml version=\"1.0\"",
            "unterminated XML processing instruction",
        ),
        ("<!-- unterminated", "unterminated XML comment"),
        (
            "<!DOCTYPE template []><template/>",
            "document type declaration",
        ),
        (
            "<template></template> trailing",
            "unexpected trailing content",
        ),
        ("<other/>", "expected root `<template>`"),
        ("<template", "expected `>` or `/>` to close tag"),
        ("<template>", "unclosed XML element"),
        ("<template></other>", "mismatched closing tag"),
        ("<template></template ", "expected `>` in closing tag"),
        ("<!/>", "expected XML name"),
        ("<template a/>", "expected `=`"),
        ("<template a=bad/>", "expected quoted attribute value"),
        (
            "<template a=\"unterminated/>",
            "unterminated attribute value",
        ),
        ("<template a=\"1\" !/>", "expected XML name"),
        ("<template a='1' b:a='2'/>", "`b:a` is given twice"),
        (
            "<template><x>&amp</x></template>",
            "unterminated XML entity",
        ),
        (
            "<template><x><![CDATA[a]]</x></template>",
            "unterminated CDATA",
        ),
        ("<template/>", "missing required `<template_id>`"),
    ] {
        refused(source, reason);
    }
    for entity in [
        "unknown",
        "#",
        "#x",
        "#+65",
        "#xZ",
        "#0",
        "#x1F",
        "#xD800",
        "#xFFFF",
        "#xFFFE",
        "#99999999999",
    ] {
        let source = format!("<template a='&{entity};'/>");
        refused(&source, &format!("unsupported XML entity `&{entity};`"));
    }
}

/// An error in a reference is placed at its `&`, after text and another reference.
#[test]
fn an_error_in_a_reference_is_placed_there() {
    for (broken, reason) in [("&no;", "unsupported"), ("&amp", "unterminated")] {
        let source = format!("<template>\n<x>one &lt; two {broken}</x></template>");
        let error = parse_opt14_xml(&source).unwrap_err();
        assert!(error.reason.contains(reason), "{error}");
        assert_eq!(error.offset, source.find(broken).unwrap(), "{error}");
    }
}

/// What an object and a container state of themselves is carried over.
#[test]
fn codes_order_and_uniqueness_are_carried() {
    let json = |source: &str| serde_json::to_value(&read(source).opt).unwrap();
    let find = |value: &serde_json::Value, key: &str, wanted: &str| {
        let text = value.to_string();
        text.contains(&format!(r#""{key}":{wanted}"#))
    };
    let plain = json(&element(""));
    assert!(!find(&plain, "is_ordered", "true") && !find(&plain, "is_unique", "true"));
    for flag in ["is_ordered", "is_unique"] {
        let source = element("").replace(&format!("<{flag}>false"), &format!("<{flag}>true"));
        let other = ["is_ordered", "is_unique"].into_iter().find(|f| *f != flag);
        let json = json(&source);
        assert!(find(&json, flag, "true"), "{flag}: {json}");
        assert!(!find(&json, other.unwrap(), "true"), "{flag}: {json}");
    }

    let string = object(
        "C_PRIMITIVE_OBJECT",
        "STRING",
        "at0009",
        "1..1",
        r#"<item xsi:type="C_STRING"/>"#,
    );
    assert!(find(&json(&element(&string)), "node_id", r#""at0009""#));
    let uncoded = embedded("Count", "1-1", "1..1").replacen("<node_id>at0000</node_id>", "", 1);
    let uncoded = json(&template(&items(&uncoded)));
    let coded = json(&template(&items(&embedded("Count", "1-1", "1..1"))));
    let occurs = |value: &serde_json::Value| value.to_string().matches(r#""at0000""#).count();
    assert_eq!(occurs(&coded), occurs(&uncoded) + 1);
}

/// Line ends are read as XML reads them, and a character written by its number is
/// that character.
#[test]
fn text_is_read_as_xml_reads_it() {
    // White space may stand between a prolog, its comments and the root.
    let spaced = format!("\n <?xml version=\"1.0\"?>\n<!-- c -->\n{}\n", element(""));
    let spaced = spaced.replace("</template>", "</template >");
    let spaced = spaced.replacen(" xsi:type=", " xsi:type = ", 1);
    assert!(spaced.contains(" = "));
    // A namespace may be bound to the name an attribute has.
    let spaced = spaced.replacen(" xsi:type = ", " xmlns:type=\"u\" xsi:type = ", 1);
    assert!(parse_opt14_xml(&spaced).is_ok(), "{spaced}");
    let words = "&lt;&gt;&amp;&quot;&apos;one\r\ntwo\rthree&#13;&#xa;&#x9;&#x1F600;<?pi x?><!-- c -->four<![CDATA[\r\n]]>";
    let source = element("").replace(">Root<", &format!(">{words}<"));
    let ingested = read(&source);
    let term = ingested
        .opt
        .archetype()
        .terminology()
        .definition("at0000")
        .unwrap();
    assert_eq!(term.text(), "<>&\"'one\ntwo\nthree\r\n\t\u{1f600}four\n");
}
