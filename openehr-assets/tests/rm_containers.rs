//! `openehr::am` knows which Reference Model attributes are containers
//! (`lib:K15.39`), checked against openEHR's own machine-readable model.
//!
//! The question is put to the parser, not to its table: for every class and
//! attribute of `assets/rm-1.1.0-model.json`, an attribute written with no
//! `cardinality` is a container exactly where the model says so.

use openehr::am::parse_definition;
use serde_json::{Map, Value};

fn model() -> Map<String, Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/rm-1.1.0-model.json");
    let text = std::fs::read_to_string(path).expect("assets/rm-1.1.0-model.json is committed");
    let document: Value = serde_json::from_str(&text).expect("the model is JSON");
    document["classes"].as_object().expect("classes").clone()
}

/// Every attribute of `class`, inherited ones included, and whether it is a
/// container. The nearest declaration wins.
fn attributes(model: &Map<String, Value>, class: &str) -> std::collections::BTreeMap<String, bool> {
    let mut all = std::collections::BTreeMap::new();
    for (name, property) in model[class]["properties"].as_object().into_iter().flatten() {
        all.insert(name.clone(), property.get("container").is_some());
    }
    for ancestor in model[class]["ancestors"].as_array().into_iter().flatten() {
        let ancestor = ancestor.as_str().expect("ancestor name");
        if model.contains_key(ancestor) {
            for (name, container) in attributes(model, ancestor) {
                all.entry(name).or_insert(container);
            }
        }
    }
    all
}

#[test]
fn an_attribute_is_a_container_exactly_where_the_reference_model_says() {
    let model = model();
    let (mut containers, mut singles) = (0, 0);
    let mut wrong = Vec::new();
    for class in model
        .keys()
        .filter(|class| model[*class]["rm"] == Value::Bool(true))
    {
        for (attribute, container) in attributes(&model, class) {
            let text = format!("{class}[id1] matches {{ {attribute} matches {{ CLUSTER[id2] }} }}");
            let definition = parse_definition(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
            if definition.attributes()[0].is_multiple() != container {
                wrong.push(format!("{class}.{attribute}: the model says {container}"));
            }
            if container {
                containers += 1;
            } else {
                singles += 1;
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Not a pass because the model was empty.
    assert!(containers > 100 && singles > 300, "{containers}, {singles}");
}
