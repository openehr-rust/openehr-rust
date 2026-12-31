//! `openehr::am` knows which Reference Model class inherits from which
//! (`lib:K15.41`), checked against openEHR's own machine-readable model.

use openehr::am::{rm_class_conforms_to, rm_class_has_attribute};
use serde_json::{Map, Value};

fn model() -> Map<String, Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/rm-1.1.0-model.json");
    let text = std::fs::read_to_string(path).expect("assets/rm-1.1.0-model.json is committed");
    let document: Value = serde_json::from_str(&text).expect("the model is JSON");
    document["classes"].as_object().expect("classes").clone()
}

/// Whether the model has `class` inherit from `expected`, at any distance.
fn inherits(model: &Map<String, Value>, class: &str, expected: &str) -> bool {
    class == expected
        || model.get(class).is_some_and(|definition| {
            definition["ancestors"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|parent| inherits(model, parent.as_str().expect("name"), expected))
        })
}

/// Whether the model gives `class` this attribute, at any distance.
fn has(model: &Map<String, Value>, class: &str, attribute: &str) -> bool {
    model.get(class).is_some_and(|definition| {
        definition["properties"].get(attribute).is_some()
            || definition["ancestors"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|parent| has(model, parent.as_str().expect("name"), attribute))
    })
}

/// `lib:K15.20`: what a class does not have is not looked for in a record.
#[test]
fn a_class_has_exactly_the_attributes_the_reference_model_says() {
    let model = model();
    let attributes: std::collections::BTreeSet<&String> = model
        .values()
        .filter_map(|definition| definition["properties"].as_object())
        .flat_map(Map::keys)
        .collect();
    let mut wrong = Vec::new();
    let mut held = 0;
    for class in model.keys() {
        // As above; and a class that neither has nor lends anything is not known.
        if class.contains(|c: char| c.is_ascii_lowercase()) {
            continue;
        }
        for attribute in &attributes {
            let says = has(&model, class, attribute);
            if rm_class_has_attribute(class, attribute).unwrap_or(false) != says {
                wrong.push(format!("{class}.{attribute}: the model says {says}"));
            }
            held += usize::from(says);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(held > 500, "{held}");
}

#[test]
fn a_class_conforms_to_exactly_the_classes_the_reference_model_says() {
    let model = model();
    // Classes an archetype can name are written in capitals. The rest are the
    // foundation types, which hold no part of a record by themselves.
    let classes: Vec<&String> = model
        .keys()
        .filter(|name| !name.contains(|c: char| c.is_ascii_lowercase()))
        .collect();
    let mut wrong = Vec::new();
    let mut inherited = 0;
    for class in &classes {
        for expected in &classes {
            let says = inherits(&model, class, expected);
            if rm_class_conforms_to(class, expected) != says {
                wrong.push(format!("{class} to {expected}: the model says {says}"));
            }
            inherited += usize::from(says && class != expected);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Not a pass because the model was empty.
    assert!(inherited > 200, "{inherited}");
}
