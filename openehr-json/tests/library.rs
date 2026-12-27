//! The library, driven through its public API with whole documents.

use crate::fixture_text;
use openehr_json::{
    CLASSES, Document, LossKind, ReadError, Verdict, VersionDocument, check, compare, read, write,
};
use serde_json::{Value, json};

fn report(text: &str) -> openehr_json::Report {
    match check(text) {
        Verdict::Read(report) => report,
        Verdict::Refused(error) => panic!("refused: {error}"),
    }
}

fn refusal(text: &str) -> ReadError {
    match check(text) {
        Verdict::Refused(error) => error,
        Verdict::Read(report) => panic!("read as {}", report.class),
    }
}

fn findings(report: &openehr_json::Report) -> Vec<String> {
    report.findings().map(ToString::to_string).collect()
}

/// Every fixture of a class this crate reads is read as that class, is valid,
/// and is written back without a finding — so each arm of the dispatch is
/// exercised by a real document, not by a stub.
#[test]
fn every_document_class_reads_validates_and_writes_back_clean() {
    for (name, class) in [
        ("composition.json", "COMPOSITION"),
        ("ehr_status.json", "EHR_STATUS"),
        ("folder.json", "FOLDER"),
        ("ehr.json", "EHR"),
        ("contribution.json", "CONTRIBUTION"),
        ("ehr_access.json", "EHR_ACCESS"),
        ("person.json", "PERSON"),
    ] {
        let text = fixture_text(name);
        let document = read(&text).unwrap();
        assert_eq!(document.class(), class, "{name}");
        assert_eq!(document.data_class(), None, "{name}");
        assert!(
            document.validate().is_empty(),
            "{name}: {}",
            document.validate()
        );
        let report = report(&text);
        assert!(report.is_clean(), "{name}: {:?}", report.losses);
        assert!(check(&text).is_clean(), "{name}");
        // And what is written reads back as the same document.
        let written = write(&document).unwrap();
        assert_eq!(read(&written).unwrap(), document, "{name}");
    }
}

/// The written form always names its class at the root, including for the
/// three classes \`openehr\` writes no \`_type\` for, so a written document can
/// be read again by this crate.
#[test]
fn the_written_form_starts_with_its_type() {
    for name in [
        "ehr.json",
        "contribution.json",
        "ehr_access.json",
        "composition.json",
    ] {
        let document = read(&fixture_text(name)).unwrap();
        let written = write(&document).unwrap();
        let expected = format!("{{\n  \"_type\": \"{}\",\n", document.class());
        assert!(written.starts_with(&expected), "{name}: {written}");
        assert_eq!(document.to_value().unwrap()["_type"], document.class());
    }
}

/// A real magnitude's written digits survive: \`37.50\` is written as
/// \`37.50\`, not \`37.5\` (\`db:D-08\`), which is why the fixture writes it so.
#[test]
fn a_magnitude_keeps_its_written_digits() {
    let document = read(&fixture_text("composition.json")).unwrap();
    assert!(write(&document).unwrap().contains("\"magnitude\": 37.50"));
}

/// \`lib:A-101\`'s defect class: a member no \`openehr\` field names is dropped
/// by serde without a word, and \`check\` reports it by pointer.
#[test]
fn a_member_openehr_does_not_read_is_reported() {
    let extra = report(&fixture_text("ehr_status_extra_member.json"));
    assert!(extra.violations.is_empty());
    assert_eq!(findings(&extra), ["missing /favourite_colour"]);
    assert!(!extra.is_clean());

    // Nested, too, and in an array.
    let mut value: Value = serde_json::from_str(&fixture_text("composition.json")).unwrap();
    value["content"][0]["data"]["events"][0]["data"]["items"][0]["value"]["unknown"] = json!(1);
    let report = report(&value.to_string());
    assert_eq!(
        findings(&report),
        ["missing /content/0/data/events/0/data/items/0/value/unknown"]
    );
    // The pointer resolves in the input to the member that was dropped.
    let pointer = &report.findings().next().unwrap().pointer;
    assert_eq!(value.pointer(pointer), Some(&json!(1)));
}

/// A payload in a form \`openehr\` reads leniently (bare-string identifiers,
/// \`_type\` omitted) is read, and each member written back differently is
/// reported; what \`openehr\` writes instead then checks clean.
#[test]
fn a_lenient_payload_reports_what_is_rewritten_and_its_rewrite_is_clean() {
    let text = fixture_text("composition_lenient.json");
    let report = report(&text);
    assert!(report.violations.is_empty());
    assert_eq!(
        findings(&report),
        [
            "changed /archetype_details/archetype_id",
            "changed /language/terminology_id",
            "changed /territory/terminology_id",
            "changed /category/defining_code/terminology_id",
            // An empty \`content\` is written by leaving it out.
            "missing /content",
        ]
    );
    let written = write(&read(&text).unwrap()).unwrap();
    assert!(check(&written).is_clean(), "{written}");
}

#[test]
fn a_document_that_breaks_an_invariant_is_a_finding() {
    let report = report(&fixture_text("ehr_status_not_root.json"));
    assert!(
        report
            .losses
            .iter()
            .all(|l| l.kind == LossKind::ImplicitType)
    );
    let invariants: Vec<&str> = report
        .violations
        .violations()
        .iter()
        .map(|v| v.invariant)
        .collect();
    assert_eq!(invariants, ["Is_archetype_root"]);
    assert!(!report.is_clean());
}

#[test]
fn a_type_left_implicit_is_listed_and_not_a_finding() {
    let report = report(&fixture_text("ehr_status.json"));
    assert!(report.is_clean());
    let implicit: Vec<&str> = report.losses.iter().map(|l| l.pointer.as_str()).collect();
    assert_eq!(implicit, ["/archetype_details/_type", "/subject/_type"]);
}

// ---------------------------------------------------------------------------
// Refusals (FC5): each by name.
// ---------------------------------------------------------------------------

#[test]
fn not_json_is_refused_with_its_position() {
    let error = refusal("{\"_type\": \"COMPOSITION\",\n");
    assert!(
        matches!(error, ReadError::NotJson { line: 2, .. }),
        "{error:?}"
    );
    assert!(error.to_string().starts_with("not JSON: truncated JSON"));
}

#[test]
fn a_value_that_is_not_an_object_is_refused_naming_what_it_is() {
    for (text, found) in [
        ("null", "null"),
        ("true", "a boolean"),
        ("1.5", "a number"),
        ("\"COMPOSITION\"", "a string"),
        ("[]", "an array"),
    ] {
        assert_eq!(refusal(text), ReadError::NotAnObject { found }, "{text}");
    }
    assert_eq!(
        refusal("[]").to_string(),
        "not a JSON object: the document is an array"
    );
}

#[test]
fn an_object_without_a_string_type_is_refused() {
    assert_eq!(
        refusal("{}"),
        ReadError::NoType {
            pointer: String::new()
        }
    );
    let error = refusal(r#"{"_type": 7}"#);
    assert_eq!(
        error,
        ReadError::TypeNotString {
            pointer: String::new()
        }
    );
    assert_eq!(
        error.to_string(),
        "_type at the document root is not a string"
    );
}

#[test]
fn a_type_this_crate_does_not_read_is_refused_by_name() {
    let error = refusal(r#"{"_type": "VERSIONED_COMPOSITION"}"#);
    let ReadError::UnknownType {
        pointer,
        name,
        expected,
    } = &error
    else {
        panic!("{error:?}");
    };
    assert_eq!(
        (pointer.as_str(), name.as_str()),
        ("", "VERSIONED_COMPOSITION")
    );
    for class in CLASSES {
        assert!(expected.contains(class), "{class}");
    }
    assert!(error.to_string().starts_with(
        "_type \"VERSIONED_COMPOSITION\" at the document root is not a class this reads"
    ));
    // A long name is cut, so a report cannot carry a document's worth of it.
    let long = "X".repeat(1000);
    let ReadError::UnknownType { name, .. } = refusal(&json!({"_type": long}).to_string()) else {
        panic!()
    };
    assert_eq!(name.chars().count(), 64);
    for name in [
        "",
        "1INVALID",
        "NAME\"MARKER",
        "NAME`MARKER",
        "patient data",
    ] {
        let error = refusal(&json!({"_type": name}).to_string());
        assert!(
            error.to_string().contains("<invalid class name>"),
            "{error}"
        );
    }
    let error = refusal(r#"{"_type":"VERSIONED_2"}"#);
    assert!(error.to_string().contains("VERSIONED_2"));
}

#[test]
fn every_listed_class_is_dispatched_and_none_other() {
    // Each listed class reaches \`openehr\`'s reader (an empty object is then
    // refused by it, as that class), and is never refused as unknown.
    for class in CLASSES {
        let error = refusal(&json!({"_type": class}).to_string());
        assert!(
            matches!(error, ReadError::Unreadable { .. }),
            "{class}: {error:?}"
        );
    }
}

#[test]
fn openehrs_refusal_is_reported_without_echoing_the_input() {
    let mut value: Value = serde_json::from_str(&fixture_text("ehr.json")).unwrap();
    value["ehr_id"]["value"] = json!("not a uid, and patient data");
    let error = refusal(&value.to_string());
    let ReadError::Unreadable { class, reason, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(*class, "EHR");
    assert!(!reason.contains("patient"), "{reason}");
    assert!(!error.to_string().contains("patient"), "{error}");
    let mut value: Value = serde_json::from_str(&fixture_text("ehr_status.json")).unwrap();
    for bad in [json!("a\"MARKER"), json!("a`MARKER"), json!(918_273_645)] {
        value["is_queryable"] = bad;
        let error = read(&value.to_string()).unwrap_err();
        let ReadError::Unreadable {
            reason,
            line,
            column,
            ..
        } = &error
        else {
            panic!("{error:?}");
        };
        assert_eq!(reason, "JSON does not fit the model");
        assert_eq!(*line, 1);
        assert!(*column > 0);
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains("MARKER"));
        assert!(!diagnostic.contains("918273645"));
    }
}

#[test]
fn a_party_of_every_kind_is_read_as_a_party() {
    for kind in ["PERSON", "ORGANISATION", "GROUP", "AGENT", "ROLE"] {
        let error = refusal(&json!({"_type": kind}).to_string());
        assert!(
            matches!(error, ReadError::Unreadable { class: "PARTY", .. }),
            "{kind}: {error:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Versions, dispatched on the class of their data.
// ---------------------------------------------------------------------------

fn audit(change: &str, code: &str) -> Value {
    json!({
        "system_id": "example.org",
        "time_committed": {"_type": "DV_DATE_TIME", "value": "2026-07-31T09:10:00Z"},
        "change_type": {
            "_type": "DV_CODED_TEXT",
            "value": change,
            "defining_code": {
                "_type": "CODE_PHRASE",
                "terminology_id": {"_type": "TERMINOLOGY_ID", "value": "openehr"},
                "code_string": code
            }
        },
        "committer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"}
    })
}

fn original(data: Option<Value>) -> Value {
    let (state, code) = if data.is_some() {
        ("complete", "532")
    } else {
        ("deleted", "523")
    };
    let mut version = json!({
        "_type": "ORIGINAL_VERSION",
        "uid": {"_type": "OBJECT_VERSION_ID",
                "value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1"},
        "lifecycle_state": {
            "_type": "DV_CODED_TEXT",
            "value": state,
            "defining_code": {
                "_type": "CODE_PHRASE",
                "terminology_id": {"_type": "TERMINOLOGY_ID", "value": "openehr"},
                "code_string": code
            }
        },
        "commit_audit": audit("creation", "249"),
        "contribution": {
            "_type": "OBJECT_REF", "namespace": "local", "type": "CONTRIBUTION",
            "id": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666666"}
        }
    });
    if let Some(data) = data {
        version["data"] = data;
    }
    version
}

fn fixture_value(name: &str) -> Value {
    serde_json::from_str(&fixture_text(name)).unwrap()
}

#[test]
fn a_version_is_read_by_the_class_of_its_data() {
    for (name, data_class) in [
        ("composition.json", "COMPOSITION"),
        ("ehr_status.json", "EHR_STATUS"),
        ("folder.json", "FOLDER"),
        ("ehr_access.json", "EHR_ACCESS"),
        ("person.json", "PERSON"),
    ] {
        let text = original(Some(fixture_value(name))).to_string();
        let document = read(&text).unwrap();
        assert_eq!(document.class(), "ORIGINAL_VERSION", "{name}");
        assert_eq!(document.data_class(), Some(data_class), "{name}");
        let report = report(&text);
        assert!(
            report.is_clean(),
            "{name}: {} {:?}",
            report.violations,
            report.losses
        );
        // The data names its class in the written form, even for an
        // EHR_ACCESS, which \`openehr\` writes without one.
        assert_eq!(
            document.to_value().unwrap()["data"]["_type"],
            data_class,
            "{name}"
        );
    }
}

#[test]
fn a_version_carries_the_violations_of_its_data() {
    let text = original(Some(fixture_value("ehr_status_not_root.json"))).to_string();
    let document = read(&text).unwrap();
    let invariants: Vec<&str> = document
        .validate()
        .violations()
        .iter()
        .map(|v| v.invariant)
        .collect();
    assert_eq!(invariants, ["Is_archetype_root"]);
    assert!(!check(&text).is_clean());
}

#[test]
fn a_version_without_data_is_read_as_one_without_data() {
    for text in [original(None).to_string(), {
        let mut v = original(None);
        v["data"] = Value::Null;
        v.to_string()
    }] {
        let document = read(&text).unwrap();
        assert!(matches!(
            &document,
            Document::Version(VersionDocument::NoData(_))
        ));
        assert_eq!(
            (document.class(), document.data_class()),
            ("ORIGINAL_VERSION", None)
        );
        assert!(document.validate().is_empty(), "{}", document.validate());
        assert!(check(&text).is_clean());
    }
}

#[test]
fn an_imported_version_is_read_by_the_class_of_its_items_data() {
    let mut item = original(Some(fixture_value("ehr_status.json")));
    item.as_object_mut().unwrap().remove("_type");
    let text = json!({
        "_type": "IMPORTED_VERSION",
        "item": item,
        "commit_audit": audit("creation", "249"),
        "contribution": {
            "_type": "OBJECT_REF", "namespace": "local", "type": "CONTRIBUTION",
            "id": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666667"}
        }
    })
    .to_string();
    let document = read(&text).unwrap();
    assert_eq!(
        (document.class(), document.data_class()),
        ("IMPORTED_VERSION", Some("EHR_STATUS"))
    );
    assert!(check(&text).is_clean());
    assert_eq!(
        document.to_value().unwrap()["item"]["data"]["_type"],
        "EHR_STATUS"
    );

    // With no data at all.
    let mut empty = original(None);
    empty.as_object_mut().unwrap().remove("_type");
    let text = json!({
        "_type": "IMPORTED_VERSION",
        "item": empty,
        "commit_audit": audit("creation", "249"),
        "contribution": {
            "_type": "OBJECT_REF", "namespace": "local", "type": "CONTRIBUTION",
            "id": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666667"}
        }
    })
    .to_string();
    let document = read(&text).unwrap();
    assert_eq!(
        (document.class(), document.data_class()),
        ("IMPORTED_VERSION", None)
    );
}

#[test]
fn every_kind_of_version_data_has_its_document_arm() {
    // Each data class, as an imported version too, so that \`class()\` answers
    // \`IMPORTED_VERSION\` for every arm.
    for name in [
        "composition.json",
        "ehr_status.json",
        "folder.json",
        "ehr_access.json",
        "person.json",
    ] {
        let mut item = original(Some(fixture_value(name)));
        item.as_object_mut().unwrap().remove("_type");
        let text = json!({
            "_type": "IMPORTED_VERSION", "item": item,
            "commit_audit": audit("creation", "249"),
            "contribution": {"_type": "OBJECT_REF", "namespace": "local", "type": "CONTRIBUTION",
                "id": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666667"}}
        })
        .to_string();
        let document = read(&text).unwrap();
        assert_eq!(document.class(), "IMPORTED_VERSION", "{name}");
        assert!(check(&text).is_clean(), "{name}");
    }
}

#[test]
fn version_data_that_cannot_name_its_class_is_refused() {
    let text = original(Some(json!({"name": {"value": "x"}}))).to_string();
    assert_eq!(
        refusal(&text),
        ReadError::NoType {
            pointer: "/data".to_owned()
        }
    );
    assert_eq!(refusal(&text).to_string(), "no _type at /data");
    let text = original(Some(json!("a string"))).to_string();
    assert_eq!(
        refusal(&text),
        ReadError::NoType {
            pointer: "/data".to_owned()
        }
    );
    let text = original(Some(json!({"_type": "EHR"}))).to_string();
    let ReadError::UnknownType { pointer, name, .. } = refusal(&text) else {
        panic!()
    };
    assert_eq!((pointer.as_str(), name.as_str()), ("/data", "EHR"));
}

#[test]
fn compare_is_exported_for_a_caller_with_its_own_values() {
    let losses = compare(&json!({"a": 1}), &json!({}));
    assert_eq!(losses[0].kind, LossKind::Missing);
}
