//! A subclass's attributes where only its parent can be held (`J9.18`).
//!
//! Each was read and silently dropped (`A-202`).

use openehr::base::{AccessGroupRef, LocatableRef, ObjectRef, PartyRef};
use openehr::rm::common::{Attestation, AuditDetails, PartyIdentified, PartyProxy, PartyRelated};
use openehr::rm::data_types::{DvCodedText, DvText, Text};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn coded() -> Value {
    json!({"_type": "DV_CODED_TEXT", "value": "mother", "defining_code":
        {"terminology_id": {"value": "openehr"}, "code_string": "10"}})
}

fn related() -> Value {
    json!({"_type": "PARTY_RELATED", "name": "A. Person", "relationship": coded()})
}

fn audit() -> Value {
    json!({"_type": "AUDIT_DETAILS", "system_id": "example.org",
        "time_committed": {"value": "2026-01-02T03:04:05Z"},
        "change_type": {"value": "creation", "defining_code":
            {"terminology_id": {"value": "openehr"}, "code_string": "249"}},
        "committer": {"_type": "PARTY_IDENTIFIED", "name": "A. Person"}})
}

fn with(mut value: Value, member: &str, given: Value) -> Value {
    value[member] = given;
    value
}

/// The reader's refusal of `document` as a `T`, which must name `member` and
/// must not quote what the document held.
fn refused<T: DeserializeOwned>(document: &Value, member: &str) {
    let Err(error) = serde_json::from_value::<T>(document.clone()) else {
        panic!("read, and {member} dropped: {document}");
    };
    let error = error.to_string();
    assert!(error.contains(member), "{error}");
    assert!(!error.contains("mother"), "{error}");
}

#[test]
fn a_coded_text_is_not_read_where_only_a_plain_one_is_held() {
    refused::<DvText>(&coded(), "defining_code");
    // Declaring it plain does not make the code disposable.
    refused::<Text>(&with(coded(), "_type", "DV_TEXT".into()), "defining_code");
    let kept: DvCodedText = serde_json::from_value(coded()).expect("coded");
    assert_eq!(kept.defining_code().code_string(), "10");
    let kept: Text = serde_json::from_value(coded()).expect("text");
    assert!(matches!(kept, Text::Coded(_)));
    let plain = json!({"value": "x", "defining_code": null});
    serde_json::from_value::<DvText>(plain).expect("null is absent");
}

#[test]
fn a_related_party_is_not_read_where_only_an_identified_one_is_held() {
    refused::<PartyIdentified>(&related(), "relationship");
    let declared = with(related(), "_type", "PARTY_IDENTIFIED".into());
    refused::<PartyProxy>(&declared, "relationship");
    serde_json::from_value::<PartyRelated>(related()).expect("related");
    assert!(matches!(
        serde_json::from_value::<PartyProxy>(related()),
        Ok(PartyProxy::Related(_))
    ));
}

#[test]
fn an_attestation_is_not_read_where_only_audit_details_are_held() {
    serde_json::from_value::<AuditDetails>(audit()).expect("audit");
    for (member, given) in [
        ("attested_view", json!({})),
        ("proof", json!("mother")),
        ("items", json!([])),
        ("reason", json!({"value": "mother"})),
        ("is_pending", json!(false)),
    ] {
        refused::<AuditDetails>(&with(audit(), member, given), "ATTESTATION");
    }
    let attested = with(
        with(audit(), "reason", json!({"value": "witnessed"})),
        "is_pending",
        false.into(),
    );
    serde_json::from_value::<Attestation>(attested).expect("attestation");
}

#[test]
fn a_locatable_ref_is_not_read_where_only_an_object_ref_is_held() {
    let reference = json!({"_type": "LOCATABLE_REF", "namespace": "local",
        "type": "COMPOSITION", "path": "/content[1]",
        "id": {"_type": "HIER_OBJECT_ID", "value": "1b4e28ba-2fa1-11d2-883f-0016d3cca427"}});
    refused::<ObjectRef>(&reference, "path");
    let kept: LocatableRef = serde_json::from_value(reference).expect("locatable");
    assert_eq!(
        serde_json::to_value(kept).expect("json")["path"],
        "/content[1]"
    );
}

/// What a reference is written as, after being read with `tag` as its `_type`.
fn written<T: DeserializeOwned + serde::Serialize>(tag: &str, class: &str) -> Value {
    let reference = json!({"_type": tag, "namespace": "local", "type": class,
        "id": {"_type": "HIER_OBJECT_ID", "value": "1b4e28ba-2fa1-11d2-883f-0016d3cca427"}});
    let read: T = serde_json::from_value(reference).expect("reference");
    serde_json::to_value(read).expect("json")["_type"].clone()
}

/// `J9.7` lets the tag be ignored on a concrete class, and `J9.10` then asks
/// for it not to come back (`A-204`).
#[test]
fn a_reference_does_not_write_back_a_tag_that_is_not_its_own() {
    for tag in ["BOGUS", "DV_TEXT", "OBJECT_REF"] {
        assert_eq!(written::<PartyRef>(tag, "PERSON"), Value::Null, "{tag}");
        assert_eq!(written::<AccessGroupRef>(tag, "ACCESS_GROUP"), Value::Null);
        assert_eq!(written::<LocatableRef>(tag, "COMPOSITION"), Value::Null);
    }
    assert_eq!(written::<ObjectRef>("BOGUS", "COMPOSITION"), Value::Null);
    assert_eq!(written::<PartyRef>("PARTY_REF", "PERSON"), "PARTY_REF");
    assert_eq!(
        written::<AccessGroupRef>("ACCESS_GROUP_REF", "ACCESS_GROUP"),
        "ACCESS_GROUP_REF"
    );
    assert_eq!(
        written::<LocatableRef>("LOCATABLE_REF", "COMPOSITION"),
        "LOCATABLE_REF"
    );
    // A parent's place may declare any of its subclasses.
    for tag in [
        "OBJECT_REF",
        "PARTY_REF",
        "LOCATABLE_REF",
        "ACCESS_GROUP_REF",
    ] {
        assert_eq!(written::<ObjectRef>(tag, "COMPOSITION"), tag);
    }
}
