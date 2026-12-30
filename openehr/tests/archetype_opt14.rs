//! Integration tests for OPT 1.4 XML ingestion into `OperationalTemplate`
//! (`K15.8`, `K15.9`, `K15.16`, `K15.53`).

use openehr::am::{OperationalTemplate, parse_opt14_xml, validate_against_opt};
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;

const SAMPLE_OPT14: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Sample OPT 1.4 template -->
<v1:template xmlns:v1="http://schemas.openehr.org/v1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <language>
    <terminology_id><value>ISO_639-1</value></terminology_id>
    <code_string>en</code_string>
  </language>
  <template_id><value>exam_template</value></template_id>
  <!-- Inner comment -->
  <concept>exam_template</concept>
  <definition>
    <rm_type_name>CLUSTER</rm_type_name>
    <occurrences>
      <lower_included>true</lower_included>
      <upper_included>true</upper_included>
      <lower_unbounded>false</lower_unbounded>
      <upper_unbounded>false</upper_unbounded>
      <lower>1</lower>
      <upper>1</upper>
    </occurrences>
    <node_id>at0000</node_id>
    <attributes xsi:type="C_MULTIPLE_ATTRIBUTE">
      <rm_attribute_name>items</rm_attribute_name>
      <existence>
        <lower_included>true</lower_included>
        <upper_included>true</upper_included>
        <lower_unbounded>false</lower_unbounded>
        <upper_unbounded>false</upper_unbounded>
        <lower>1</lower>
        <upper>1</upper>
      </existence>
      <cardinality>
        <is_ordered>true</is_ordered>
        <is_unique>true</is_unique>
        <interval>
          <lower_included>true</lower_included>
          <lower_unbounded>false</lower_unbounded>
          <upper_unbounded>true</upper_unbounded>
          <lower>1</lower>
        </interval>
      </cardinality>
      <children xsi:type="C_COMPLEX_OBJECT">
        <rm_type_name>ELEMENT</rm_type_name>
        <occurrences>
          <lower>1</lower>
          <upper>1</upper>
        </occurrences>
        <node_id>at0001</node_id>
        <attributes xsi:type="C_SINGLE_ATTRIBUTE">
          <rm_attribute_name>value</rm_attribute_name>
          <children xsi:type="C_COMPLEX_OBJECT">
            <rm_type_name>DV_TEXT</rm_type_name>
            <node_id/>
            <attributes xsi:type="C_SINGLE_ATTRIBUTE">
              <rm_attribute_name>value</rm_attribute_name>
              <children xsi:type="C_PRIMITIVE_OBJECT">
                <rm_type_name>STRING</rm_type_name>
                <item xsi:type="C_STRING">
                  <list>Normal &amp; &lt;ok&gt; &quot;yes&quot; &apos;1&apos;</list>
                  <pattern>[A-Z]+</pattern>
                </item>
              </children>
            </attributes>
          </children>
        </attributes>
      </children>
      <children xsi:type="C_ARCHETYPE_ROOT">
        <rm_type_name>CLUSTER</rm_type_name>
        <occurrences>
          <lower>1</lower>
          <upper>1</upper>
        </occurrences>
        <node_id>at0000</node_id>
        <archetype_id><value>openEHR-EHR-CLUSTER.device.v1</value></archetype_id>
        <attributes xsi:type="C_MULTIPLE_ATTRIBUTE">
          <rm_attribute_name>items</rm_attribute_name>
          <children xsi:type="C_COMPLEX_OBJECT">
            <rm_type_name>ELEMENT</rm_type_name>
            <occurrences><lower>1</lower><upper>1</upper></occurrences>
            <node_id>at0001</node_id>
            <attributes xsi:type="C_SINGLE_ATTRIBUTE">
              <rm_attribute_name>value</rm_attribute_name>
              <children xsi:type="C_COMPLEX_OBJECT">
                <rm_type_name>DV_COUNT</rm_type_name>
                <attributes xsi:type="C_SINGLE_ATTRIBUTE">
                  <rm_attribute_name>magnitude</rm_attribute_name>
                  <children xsi:type="C_PRIMITIVE_OBJECT">
                    <rm_type_name>INTEGER</rm_type_name>
                    <item xsi:type="C_INTEGER">
                      <list>5</list>
                      <range>
                        <lower>1</lower>
                        <upper>10</upper>
                        <lower_included>true</lower_included>
                        <upper_included>true</upper_included>
                      </range>
                    </item>
                  </children>
                </attributes>
              </children>
            </attributes>
          </children>
        </attributes>
        <term_definitions code="at0000">
          <items id="text">Device</items>
          <items id="description">A medical device.</items>
          <items id="comment">Embedded</items>
        </term_definitions>
        <term_definitions code="at0001">
          <items id="text">Count</items>
        </term_definitions>
      </children>
      <children xsi:type="ARCHETYPE_SLOT">
        <rm_type_name>CLUSTER</rm_type_name>
        <node_id>at0002</node_id>
        <is_closed>true</is_closed>
      </children>
    </attributes>
    <archetype_id><value>openEHR-EHR-CLUSTER.exam.v1</value></archetype_id>
    <term_definitions code="at0000">
      <items id="text">Exam</items>
    </term_definitions>
    <term_definitions code="at0001">
      <items id="text">Note</items>
    </term_definitions>
    <term_definitions code="at0002">
      <items id="text">Closed slot</items>
    </term_definitions>
  </definition>
</v1:template>
"#;

#[test]
fn ingests_opt14_xml_and_validates_offline() {
    let bom_source = format!("\u{feff}{SAMPLE_OPT14}");
    let ingested = parse_opt14_xml(&bom_source).unwrap();
    assert_eq!(ingested.template_id, "exam_template");
    assert_eq!(ingested.provenance.source_syntax, "OPT 1.4 XML");
    assert_eq!(ingested.provenance.source_digest.len(), 64);
    assert!(ingested.opt.archetype().is_flat());
    assert!(
        ingested
            .opt
            .component_terminology("openEHR-EHR-CLUSTER.device.v1")
            .is_some()
    );

    // JSON round-trip.
    let json = serde_json::to_string(&ingested.opt).unwrap();
    let round_tripped: OperationalTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(round_tripped, ingested.opt);

    let make_cluster = |count: i64| -> Cluster {
        serde_json::from_str(&format!(
            r#"{{
                "name": {{"value": "Exam"}},
                "archetype_node_id": "openEHR-EHR-CLUSTER.exam.v1",
                "items": [
                    {{
                        "_type": "ELEMENT",
                        "name": {{"value": "Note"}},
                        "archetype_node_id": "at0001",
                        "value": {{"_type": "DV_TEXT", "value": "OK"}}
                    }},
                    {{
                        "_type": "CLUSTER",
                        "name": {{"value": "Device"}},
                        "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1",
                        "archetype_details": {{
                            "archetype_id": {{"value": "openEHR-EHR-CLUSTER.device.v1"}},
                            "rm_version": "1.1.0"
                        }},
                        "items": [
                            {{
                                "_type": "ELEMENT",
                                "name": {{"value": "Count"}},
                                "archetype_node_id": "at0001",
                                "value": {{"_type": "DV_COUNT", "magnitude": {count}}}
                            }}
                        ]
                    }}
                ]
            }}"#
        ))
        .unwrap()
    };

    let good = make_cluster(5);
    let report = validate_against_opt(&round_tripped, good.as_node());
    assert!(
        report.is_conformant(),
        "violations={:?} unchecked={:?}",
        report.violations(),
        report.unchecked()
    );

    let bad = make_cluster(99);
    let bad_report = validate_against_opt(&round_tripped, bad.as_node());
    assert!(!bad_report.is_conformant());
    assert!(
        bad_report
            .violations()
            .iter()
            .any(|v| v.archetype_id().to_string() == "openEHR-EHR-CLUSTER.device.v1"),
        "{:?}",
        bad_report.violations()
    );
}

#[test]
fn ingests_opt14_xml_real_boolean_and_open_slot_variants() {
    let real_bool_opt = r"<template>
      <language><code_string>en</code_string></language>
      <template_id><value>rb</value></template_id>
      <definition>
        <rm_type_name>ELEMENT</rm_type_name>
        <node_id>at0000</node_id>
        <archetype_id><value>openEHR-EHR-ELEMENT.rb.v1</value></archetype_id>
        <attributes type='C_MULTIPLE_ATTRIBUTE'>
          <rm_attribute_name>items</rm_attribute_name>
          <cardinality>
            <is_ordered>false</is_ordered>
            <is_unique>false</is_unique>
            <interval><lower>0</lower><upper_unbounded>true</upper_unbounded></interval>
          </cardinality>
          <children xsi:type='C_ARCHETYPE_ROOT'>
            <rm_type_name>CLUSTER</rm_type_name>
            <archetype_id><value>openEHR-EHR-CLUSTER.sub.v1</value></archetype_id>
            <term_definitions code='at0000'><items id='text'>Sub</items></term_definitions>
          </children>
          <children xsi:type='ARCHETYPE_SLOT'>
            <rm_type_name>CLUSTER</rm_type_name>
            <node_id>at0003</node_id>
          </children>
          <children xsi:type='C_PRIMITIVE_OBJECT'>
            <rm_type_name>STRING</rm_type_name>
            <item xsi:type='C_STRING'><list>plain</list></item>
          </children>
        </attributes>
        <attributes type='C_SINGLE_ATTRIBUTE'>
          <rm_attribute_name>value</rm_attribute_name>
          <children xsi:type='C_PRIMITIVE_OBJECT'>
            <rm_type_name>REAL</rm_type_name>
            <occurrences><upper_unbounded>false</upper_unbounded></occurrences>
            <item xsi:type='C_REAL'>
              <list>1.5</list>
              <range><lower>0.0</lower><upper>10.0</upper><lower_included>true</lower_included><upper_included>false</upper_included></range>
            </item>
          </children>
          <children xsi:type='C_PRIMITIVE_OBJECT'>
            <rm_type_name>BOOLEAN</rm_type_name>
            <item xsi:type='C_BOOLEAN'>
              <true_valid>true</true_valid>
              <false_valid>false</false_valid>
            </item>
          </children>
        </attributes>
        <term_definitions code='at0000'><items id='text'>RB</items></term_definitions>
      </definition>
    </template>";
    assert!(parse_opt14_xml(real_bool_opt).is_ok());
}

#[test]
fn opt14_xml_refuses_unsupported_types_deep_nesting_and_malformed_xml() {
    // 1. Nesting deeper than 64 is refused (K15.34).
    let mut deep = String::new();
    for _ in 0..66 {
        deep.push_str("<a>");
    }
    for _ in 0..66 {
        deep.push_str("</a>");
    }
    let err = parse_opt14_xml(&deep).unwrap_err();
    assert!(err.reason.contains("maximum depth"), "{err}");

    let xml_cases: &[(&str, &str)] = &[
        ("<!-- comment -->not-a-tag", "expected opening XML tag"),
        (
            "<?xml version=\"1.0\"",
            "unterminated XML processing instruction",
        ),
        ("<!-- unterminated", "unterminated XML comment"),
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
        (
            "<template><x>&amp</x></template>",
            "unterminated XML entity",
        ),
        (
            "<template><x>&unknown;</x></template>",
            "unsupported XML entity",
        ),
        (
            "<template><x>a</x></template>",
            "missing required `<template_id>`",
        ),
        (
            "<template><template_id><value>   </value></template_id></template>",
            "empty `<value>`",
        ),
        (
            "<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rules/></definition></template>",
            "OPT 1.4 `<rules>`",
        ),
        (
            "<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><archetype_id><value>not-an-id</value></archetype_id></definition></template>",
            "ARCHETYPE_HRID",
        ),
        (
            r#"<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rm_type_name>CLUSTER</rm_type_name><node_id>at0000</node_id><archetype_id><value>openEHR-EHR-OBSERVATION.t.v1</value></archetype_id><term_definitions code="at0000"><items id="text">T</items></term_definitions></definition></template>"#,
            "VARDT",
        ),
    ];
    for &(input, expected) in xml_cases {
        let err = parse_opt14_xml(input).unwrap_err();
        assert!(
            err.reason.contains(expected),
            "expected `{expected}` in `{err}` for `{input}`"
        );
    }
}

#[test]
fn opt14_xml_refuses_unsupported_xsi_types_and_bad_values() {
    let wrap = |inner: &str| {
        format!(
            r#"<template>
              <language><code_string>en</code_string></language>
              <template_id><value>t</value></template_id>
              <definition>
                <rm_type_name>CLUSTER</rm_type_name>
                <node_id>at0000</node_id>
                <archetype_id><value>openEHR-EHR-CLUSTER.t.v1</value></archetype_id>
                {inner}
                <term_definitions code="at0000"><items id="text">T</items></term_definitions>
              </definition>
            </template>"#
        )
    };

    let cases: &[(&str, &str)] = &[
        (
            r#"<attributes xsi:type="C_OTHER"><rm_attribute_name>items</rm_attribute_name></attributes>"#,
            "unsupported OPT 1.4 attribute xsi:type",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children/></attributes>"#,
            "missing `xsi:type`",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_DV_QUANTITY"/></attributes>"#,
            "unsupported OPT 1.4 object xsi:type `C_DV_QUANTITY`",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>DATE</rm_type_name><item/></children></attributes>"#,
            "missing `xsi:type` on OPT 1.4 `<item>`",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>DATE</rm_type_name><item xsi:type="C_DATE"/></children></attributes>"#,
            "unsupported OPT 1.4 primitive xsi:type `C_DATE`",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>INTEGER</rm_type_name><item xsi:type="C_INTEGER"><list>abc</list></item></children></attributes>"#,
            "invalid integer",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>INTEGER</rm_type_name><item xsi:type="C_INTEGER"><range><lower>abc</lower></range></item></children></attributes>"#,
            "invalid integer lower",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>INTEGER</rm_type_name><item xsi:type="C_INTEGER"><range><upper>abc</upper></range></item></children></attributes>"#,
            "invalid integer upper",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>REAL</rm_type_name><item xsi:type="C_REAL"><list>abc</list></item></children></attributes>"#,
            "invalid real",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>REAL</rm_type_name><item xsi:type="C_REAL"><range><lower>abc</lower></range></item></children></attributes>"#,
            "invalid real lower",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><children xsi:type="C_PRIMITIVE_OBJECT"><rm_type_name>REAL</rm_type_name><item xsi:type="C_REAL"><range><upper>abc</upper></range></item></children></attributes>"#,
            "invalid real upper",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><existence><lower>bad</lower></existence></attributes>"#,
            "invalid multiplicity lower",
        ),
        (
            r#"<attributes xsi:type="C_SINGLE_ATTRIBUTE"><rm_attribute_name>items</rm_attribute_name><existence><lower>0</lower><upper>bad</upper></existence></attributes>"#,
            "invalid multiplicity upper",
        ),
    ];

    for &(inner, expected) in cases {
        let err = parse_opt14_xml(&wrap(inner)).unwrap_err();
        assert!(
            err.reason.contains(expected),
            "expected `{expected}` in `{err}`"
        );
    }
}

#[test]
fn opt14_xml_refuses_malformed_term_definitions() {
    let bad_td_cases: &[(&str, &str)] = &[
        (
            r#"<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rm_type_name>CLUSTER</rm_type_name><node_id>at0000</node_id><archetype_id><value>openEHR-EHR-CLUSTER.t.v1</value></archetype_id><term_definitions><items id="text">T</items></term_definitions></definition></template>"#,
            "missing `code`",
        ),
        (
            r#"<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rm_type_name>CLUSTER</rm_type_name><node_id>at0000</node_id><archetype_id><value>openEHR-EHR-CLUSTER.t.v1</value></archetype_id><term_definitions code="at0000"><items>T</items></term_definitions></definition></template>"#,
            "missing `id`",
        ),
        (
            r#"<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rm_type_name>CLUSTER</rm_type_name><node_id>at0000</node_id><archetype_id><value>openEHR-EHR-CLUSTER.t.v1</value></archetype_id><term_definitions code="at0000"><items id="description">D</items></term_definitions></definition></template>"#,
            "has no `text`",
        ),
        (
            r#"<template><language><code_string>en</code_string></language><template_id><value>t</value></template_id><definition><rm_type_name>CLUSTER</rm_type_name><node_id>at0000</node_id><archetype_id><value>openEHR-EHR-OBSERVATION.t.v1</value></archetype_id><term_definitions code="at0000"><items id="text">T</items></term_definitions></definition></template>"#,
            "VARDT",
        ),
    ];
    for &(input, expected) in bad_td_cases {
        let err = parse_opt14_xml(input).unwrap_err();
        assert!(
            err.reason.contains(expected),
            "expected `{expected}` in `{err}`"
        );
    }
}
