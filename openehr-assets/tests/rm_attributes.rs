//! Every attribute RM 1.1.0 declares on a class the crate models is still there
//! after a read and a write (`lib:J9.17`, `lib:A-101`).
//!
//! The documents are built from `assets/rm-1.1.0-model.json`, distilled from the
//! published model, so there is no list of attributes here to fall out of step.
//! What is written by hand is how to spell a value that must parse, and which
//! Rust type reads each class. A class in neither list below fails the test.

use openehr::rm::data_types::DataValue;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

type RoundTrip = fn(Value) -> Result<Value, String>;

fn through<T: Serialize + DeserializeOwned>(input: Value) -> Result<Value, String> {
    let read: T = serde_json::from_value(input).map_err(|e| e.to_string())?;
    serde_json::to_value(&read).map_err(|e| e.to_string())
}

// One row a class; splitting the table would only hide which are in it.
#[allow(clippy::too_many_lines)]
fn modelled() -> Vec<(&'static str, RoundTrip)> {
    use openehr::base::*;
    use openehr::rm::common::*;
    use openehr::rm::data_structures::*;
    use openehr::rm::data_types::*;
    use openehr::rm::demographic::*;
    use openehr::rm::ehr::*;
    use openehr::security::EhrAccess;
    macro_rules! table {
        ($($class:literal => $ty:ty),+ $(,)?) => {
            vec![$(($class, through::<$ty> as RoundTrip)),+]
        };
    }
    table! {
        "ARCHETYPED" => Archetyped,
        "ATTESTATION" => Attestation,
        "AUDIT_DETAILS" => AuditDetails,
        "CONTRIBUTION" => Contribution,
        "FEEDER_AUDIT" => FeederAudit,
        "FEEDER_AUDIT_DETAILS" => FeederAuditDetails,
        "ITEM_TAG" => ItemTag,
        "LINK" => Link,
        "PARTICIPATION" => Participation,
        "PARTY_IDENTIFIED" => PartyIdentified,
        "PARTY_RELATED" => PartyRelated,
        "PARTY_SELF" => PartySelf,
        "REVISION_HISTORY" => RevisionHistory,
        "REVISION_HISTORY_ITEM" => RevisionHistoryItem,
        "CODE_PHRASE" => CodePhrase,
        "DV_BOOLEAN" => DvBoolean,
        "DV_CODED_TEXT" => DvCodedText,
        "DV_COUNT" => DvCount,
        "DV_DATE" => DvDate,
        "DV_DATE_TIME" => DvDateTime,
        "DV_DURATION" => DvDuration,
        "DV_EHR_URI" => DvEhrUri,
        "DV_GENERAL_TIME_SPECIFICATION" => DvGeneralTimeSpecification,
        "DV_IDENTIFIER" => DvIdentifier,
        "DV_MULTIMEDIA" => DvMultimedia,
        "DV_ORDINAL" => DvOrdinal,
        "DV_PARAGRAPH" => DvParagraph,
        "DV_PARSABLE" => DvParsable,
        "DV_PERIODIC_TIME_SPECIFICATION" => DvPeriodicTimeSpecification,
        "DV_PROPORTION" => DvProportion,
        "DV_QUANTITY" => DvQuantity,
        "DV_SCALE" => DvScale,
        "DV_STATE" => DvState,
        "DV_TEXT" => DvText,
        "DV_TIME" => DvTime,
        "DV_URI" => DvUri,
        "REFERENCE_RANGE" => ReferenceRange,
        "TERM_MAPPING" => TermMapping,
        "CLUSTER" => Cluster,
        "ELEMENT" => Element,
        "HISTORY" => History,
        "INTERVAL_EVENT" => IntervalEvent,
        "POINT_EVENT" => PointEvent,
        "ITEM_LIST" => ItemList,
        "ITEM_SINGLE" => ItemSingle,
        "ITEM_TABLE" => ItemTable,
        "ITEM_TREE" => ItemTree,
        "ACTION" => Action,
        "ACTIVITY" => Activity,
        "ADMIN_ENTRY" => AdminEntry,
        "COMPOSITION" => Composition,
        "EHR" => Ehr,
        "EHR_ACCESS" => EhrAccess,
        "EHR_STATUS" => EhrStatus,
        "EVALUATION" => Evaluation,
        "EVENT_CONTEXT" => EventContext,
        "FOLDER" => Folder,
        "INSTRUCTION" => Instruction,
        "INSTRUCTION_DETAILS" => InstructionDetails,
        "ISM_TRANSITION" => IsmTransition,
        "OBSERVATION" => Observation,
        "SECTION" => Section,
        "ADDRESS" => Address,
        "AGENT" => Agent,
        "CAPABILITY" => Capability,
        "CONTACT" => Contact,
        "GROUP" => Group,
        "ORGANISATION" => Organisation,
        "PARTY_IDENTITY" => PartyIdentity,
        "PARTY_RELATIONSHIP" => PartyRelationship,
        "PERSON" => Person,
        "ROLE" => Role,
        "ARCHETYPE_ID" => ArchetypeId,
        "HIER_OBJECT_ID" => HierObjectId,
        "OBJECT_REF" => ObjectRef,
        "OBJECT_VERSION_ID" => ObjectVersionId,
        "PARTY_REF" => PartyRef,
        "LOCATABLE_REF" => LocatableRef,
        "TEMPLATE_ID" => TemplateId,
        "TERMINOLOGY_ID" => TerminologyId,
        "GENERIC_ID" => GenericId,
        "ACCESS_GROUP_REF" => AccessGroupRef,
        "ORIGINAL_VERSION" => OriginalVersion<DataValue>,
        "IMPORTED_VERSION" => ImportedVersion<DataValue>,
        "DV_INTERVAL" => DataValue,
        "VERSIONED_OBJECT" => VersionedObject<DataValue>,
        "VERSIONED_COMPOSITION" => VersionedObject<DataValue>,
        "VERSIONED_EHR_ACCESS" => VersionedObject<DataValue>,
        "VERSIONED_EHR_STATUS" => VersionedObject<DataValue>,
        "VERSIONED_FOLDER" => VersionedObject<DataValue>,
        "VERSIONED_PARTY" => VersionedObject<DataValue>,
    }
}

/// Concrete RM classes the crate does not read, each group with its reason.
const NOT_MODELLED: &[(&str, &str)] = &[
    (
        "EXTRACT EXTRACT_ACTION_REQUEST EXTRACT_CHAPTER EXTRACT_ENTITY_CHAPTER \
         EXTRACT_ENTITY_MANIFEST EXTRACT_ERROR EXTRACT_FOLDER EXTRACT_MANIFEST \
         EXTRACT_PARTICIPATION EXTRACT_REQUEST EXTRACT_SPEC EXTRACT_UPDATE_SPEC \
         EXTRACT_VERSION_SPEC GENERIC_CONTENT_ITEM OPENEHR_CONTENT_ITEM SYNC_EXTRACT \
         SYNC_EXTRACT_REQUEST SYNC_EXTRACT_SPEC X_CONTRIBUTION X_VERSIONED_COMPOSITION \
         X_VERSIONED_EHR_ACCESS X_VERSIONED_EHR_STATUS X_VERSIONED_FOLDER \
         X_VERSIONED_OBJECT X_VERSIONED_PARTY",
        "the EHR Extract model, excluded by `lib:S1.6`",
    ),
    (
        "ADDRESSED_MESSAGE GENERIC_ENTRY MESSAGE",
        "messaging and the Integration package, excluded by `lib:S1.6`",
    ),
    (
        "RESOURCE_DESCRIPTION RESOURCE_DESCRIPTION_ITEM TRANSLATION_DETAILS",
        "authored-resource metadata, which belongs to the Archetype Model",
    ),
    (
        "CODE_SET_ACCESS MEASUREMENT_SERVICE OPENEHR_CODE_SET_IDENTIFIERS \
         OPENEHR_TERMINOLOGY_GROUP_IDENTIFIERS TERMINOLOGY_ACCESS TERMINOLOGY_SERVICE",
        "service interfaces and constant holders; nothing is stored",
    ),
    (
        "PROPORTION_KIND VIEW_STATUS",
        "enumerations, written as the value of an attribute and never as an object",
    ),
    (
        "CITATION CONSUMABLE_USE RESOURCE_USAGE SERVICE_USE VIEW_SECTION",
        "not implemented (`lib:A-104`, open)",
    ),
];

/// Attributes of a modelled class that are deliberately not carried.
const NOT_CARRIED: &[(&str, &str, &str)] = &[];

fn model() -> Map<String, Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/rm-1.1.0-model.json");
    let text = std::fs::read_to_string(path).expect("assets/rm-1.1.0-model.json is committed");
    let document: Value = serde_json::from_str(&text).expect("the model is JSON");
    document["classes"].as_object().expect("classes").clone()
}

/// Declared and inherited properties; the nearest declaration wins.
fn properties(model: &Map<String, Value>, class: &str) -> Map<String, Value> {
    let mut all = model[class]["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for ancestor in model[class]["ancestors"].as_array().into_iter().flatten() {
        let ancestor = ancestor.as_str().expect("ancestor name");
        if model.contains_key(ancestor) {
            for (name, property) in properties(model, ancestor) {
                all.entry(name).or_insert(property);
            }
        }
    }
    all
}

/// A spelling for a value whose type alone does not say what will parse.
fn spelled(class: &str, property: &str) -> Option<Value> {
    const UUID: &str = "8849182c-82ad-4088-a07f-48ead4180515";
    Some(match (class, property) {
        ("DV_DATE", "value") => json!("2024-05-01"),
        ("DV_TIME", "value") => json!("10:00:00"),
        ("DV_DATE_TIME", "value") => json!("2024-05-01T10:00:00Z"),
        ("DV_DURATION", "value") => json!("P1D"),
        ("DV_URI", "value") => json!("http://example.org/"),
        ("DV_EHR_URI", "value") => json!("ehr:/x"),
        ("HIER_OBJECT_ID", "value") => json!(UUID),
        ("OBJECT_VERSION_ID", "value") => json!(format!("{UUID}::local::1")),
        ("ARCHETYPE_ID", "value") => json!("openEHR-EHR-OBSERVATION.x.v1"),
        ("TERMINOLOGY_ID", "value") => json!("local"),
        ("DV_PROPORTION", "type") => json!(0),
        ("TERM_MAPPING", "match") => json!("="),
        // A party reference names a demographic class, refused otherwise
        // by its reader as by its constructor (`lib:I2.21a`, `lib:I2.23`).
        ("PARTY_REF", "type") => json!("PERSON"),
        ("ACCESS_GROUP_REF", "type") => json!("ACCESS_GROUP"),
        (_, "magnitude_status") => json!(">"),
        // The crate's access-control schemes are named by `scheme` (`X11`).
        // `DV_INTERVAL<DV_DATE>`; the model records the interval and not its
        // parameter.
        (_, "time_validity") => json!({
            "lower": {"_type": "DV_DATE", "value": "2024-05-01"},
            "upper": {"_type": "DV_DATE", "value": "2024-05-02"},
            "lower_included": true, "upper_included": true,
            "lower_unbounded": false, "upper_unbounded": false,
        }),
        ("DV_INTERVAL", "lower" | "upper") => json!({"_type": "DV_COUNT", "magnitude": 1}),
        ("EHR_ACCESS", "settings") => json!({"scheme": "x"}),
        ("POINT_EVENT" | "INTERVAL_EVENT", "data") => {
            json!({"_type": "ITEM_TREE", "name": {"value": "x"}, "archetype_node_id": "at0001"})
        }
        _ => return None,
    })
}

/// The concrete class to write where the model names an abstract one.
fn concrete(class: &str) -> &str {
    match class {
        "DATA_VALUE" | "Any" | "T" => "DV_TEXT",
        "ITEM" => "ELEMENT",
        "ITEM_STRUCTURE" | "LOCATABLE" => "ITEM_TREE",
        "CONTENT_ITEM" => "EVALUATION",
        "EVENT" => "POINT_EVENT",
        "PARTY_PROXY" => "PARTY_SELF",
        "UID_BASED_ID" | "OBJECT_ID" => "HIER_OBJECT_ID",
        "DV_AMOUNT" => "DV_COUNT",
        "DV_ENCAPSULATED" => "DV_PARSABLE",
        "VERSION" => "ORIGINAL_VERSION",
        other => other,
    }
}

fn value(model: &Map<String, Value>, kind: &str) -> Value {
    match kind {
        "String" | "L" => json!("x"),
        "Integer" | "Integer64" => json!(1),
        "Real" => json!(1.5),
        "Boolean" => json!(true),
        "Character" => json!("|"),
        "Octet" => json!("eA=="),
        "Iso8601_date_time" => json!("2024-05-01T10:00:00Z"),
        "Iso8601_duration" => json!("P1D"),
        "DV_INTERVAL" => json!({
            "lower": {"_type": "DV_DATE_TIME", "value": "2024-05-01T10:00:00Z"},
            "upper": {"_type": "DV_DATE_TIME", "value": "2024-05-02T10:00:00Z"},
            "lower_included": true, "upper_included": true,
            "lower_unbounded": false, "upper_unbounded": false,
        }),
        class => document(model, concrete(class), false),
    }
}

/// A document of `class`: with every property when `full`, else the mandatory.
fn document(model: &Map<String, Value>, class: &str, full: bool) -> Value {
    assert!(model.contains_key(class), "the model has no class {class}");
    let mut object = Map::new();
    object.insert("_type".into(), json!(class));
    for (name, property) in properties(model, class) {
        if !full && property["mandatory"] != json!(true) {
            continue;
        }
        let kind = property["type"].as_str().expect("a typed property");
        let one = spelled(class, &name).unwrap_or_else(|| value(model, kind));
        let written = match property["container"].as_str() {
            _ if kind == "Octet" => one,
            Some("Hash") => json!({"x": one}),
            Some(_) => json!([one]),
            None if kind == "Hash" => json!({"x": "x"}),
            None => one,
        };
        object.insert(name, written);
    }
    Value::Object(object)
}

/// The attributes of `class` that do not come back, or why it did not read.
fn lost(model: &Map<String, Value>, class: &str, read: RoundTrip) -> Result<Vec<String>, String> {
    let written = read(document(model, class, true))?;
    Ok(properties(model, class)
        .keys()
        .filter(|name| written.get(name.as_str()).is_none())
        .cloned()
        .collect())
}

#[test]
fn every_attribute_of_every_modelled_class_survives_a_read_and_a_write() {
    let model = model();
    let mut failures = Vec::new();
    for (class, read) in modelled() {
        let excused: Vec<&str> = NOT_CARRIED
            .iter()
            .filter(|(c, _, _)| *c == class)
            .map(|(_, a, _)| *a)
            .collect();
        match lost(&model, class, read) {
            Err(error) => failures.push(format!("{class}: did not read: {error}")),
            Ok(lost) => {
                for name in &lost {
                    if !excused.contains(&name.as_str()) {
                        failures.push(format!("{class}.{name}: dropped"));
                    }
                }
                for name in excused {
                    if !lost.iter().any(|l| l == name) {
                        failures.push(format!("{class}.{name}: listed as not carried, but is"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn every_concrete_rm_class_is_read_or_listed_as_not_modelled() {
    let model = model();
    let read: Vec<&str> = modelled().iter().map(|(class, _)| *class).collect();
    let listed: Vec<&str> = NOT_MODELLED
        .iter()
        .flat_map(|(classes, _)| classes.split_whitespace())
        .collect();
    let mut failures = Vec::new();
    for (class, entry) in &model {
        if entry["rm"] != json!(true) || entry["abstract"] == json!(true) {
            continue;
        }
        match (
            read.contains(&class.as_str()),
            listed.contains(&class.as_str()),
        ) {
            (false, false) => failures.push(format!("{class}: neither read nor listed")),
            (true, true) => failures.push(format!("{class}: read and listed as not modelled")),
            _ => {}
        }
    }
    for class in listed {
        if !model.contains_key(class) {
            failures.push(format!("{class}: listed, but not in the model"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every class with `ancestor` among its ancestors, however far up.
fn descends(model: &Map<String, Value>, class: &str, ancestor: &str) -> bool {
    model[class]["ancestors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|parent| {
            parent == ancestor || (model.contains_key(parent) && descends(model, parent, ancestor))
        })
}

/// What `written` holds at the attribute, whatever its container.
fn held<'a>(written: &'a Value, name: &str, container: Option<&str>) -> Option<&'a Value> {
    let found = written.get(name)?;
    match container {
        Some("Hash") => found.get("x"),
        Some(_) => found.get(0),
        None => Some(found),
    }
}

/// Wherever the model declares a class, a document may hold a subclass of it.
/// Reading one keeps every attribute of the subclass, or is refused (`J9.17`,
/// `J9.18`). The test above writes each class only in its own place, which is
/// how a `DV_CODED_TEXT` given as a `DV_TEXT` lost its code unseen (`A-202`).
#[test]
fn a_subclass_in_its_parents_place_is_kept_whole_or_refused() {
    let model = model();
    let readers = modelled();
    let mut failures = Vec::new();
    let (mut kept, mut refused) = (0, 0);
    for (class, read) in &readers {
        for (name, property) in properties(&model, class) {
            let declared = property["type"].as_str().expect("a typed property");
            let container = property["container"].as_str();
            for (subclass, _) in &readers {
                if !model.contains_key(declared) || !descends(&model, subclass, declared) {
                    continue;
                }
                let one = document(&model, subclass, true);
                let mut input = document(&model, class, true);
                input[&name] = match container {
                    Some("Hash") => json!({"x": one}),
                    Some(_) => json!([one]),
                    None => one,
                };
                let Ok(written) = read(input) else {
                    refused += 1;
                    continue;
                };
                kept += 1;
                let Some(there) = held(&written, &name, container) else {
                    failures.push(format!("{class}.{name}: a {subclass} is dropped"));
                    continue;
                };
                for attribute in properties(&model, subclass).keys() {
                    if there.get(attribute).is_none() {
                        failures.push(format!(
                            "{class}.{name}: a {subclass} loses its {attribute}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    // Both answers occur. A test that met no subclass would also pass above.
    assert!(kept > 20 && refused > 20, "kept {kept}, refused {refused}");
}

/// The check has to be able to fail: a type that keeps only `value` loses the
/// rest of a `DV_TEXT`'s attributes.
#[test]
fn a_reader_that_drops_an_attribute_is_noticed() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct OnlyValue {
        value: String,
    }
    let lost = lost(&model(), "DV_TEXT", through::<OnlyValue>).expect("it reads");
    assert!(lost.iter().any(|name| name == "mappings"), "{lost:?}");
    assert!(!lost.iter().any(|name| name == "value"), "{lost:?}");
    assert!(through::<DataValue>(document(&model(), "DV_TEXT", true)).is_ok());
}
