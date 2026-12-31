//! Which constraint a node of a record is checked against (`K15.41`), and what
//! a specialised archetype can say without its parent (`K15.42`).

use openehr::am::{
    Archetype, ArchetypeReport, ArchetypeRepository, Provenance, RepositoryError,
    RepositoryOptions, Resolved, parse_definition, parse_terminology, validate_against_archetype,
    validate_with_repository,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable as _;
use openehr::rm::data_structures::{Cluster, History};

fn archetype(id: &str, definition: &str) -> Archetype {
    with_codes(
        id,
        definition,
        ["id1", "id1.1", "id2", "id2.1", "id3", "id4", "id5", "id6"],
    )
}

fn with_codes<const N: usize>(id: &str, definition: &str, codes: [&str; N]) -> Archetype {
    let terms: String = codes
        .map(|code| format!(r#"["{code}"] = <text = <"Term">>"#))
        .concat();
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&format!(r#"term_definitions = <["en"] = <{terms}>>"#), "en").unwrap(),
    )
    .unwrap()
}

/// `CLUSTER[id1]` whose `items` are constrained as `items` says.
fn cluster_archetype(items: &str) -> Archetype {
    archetype(
        "openEHR-EHR-CLUSTER.x.v1.0.0",
        &format!("CLUSTER[id1] matches {{ items matches {{ {items} }} }}"),
    )
}

fn cluster(items: &[String]) -> Cluster {
    serde_json::from_str(&format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}},
            "archetype_node_id": "openEHR-EHR-CLUSTER.x.v1.0.0", "items": [{}]}}"#,
        items.join(",")
    ))
    .unwrap()
}

fn element(code: &str, value: &str) -> String {
    format!(
        r#"{{"_type": "ELEMENT", "name": {{"value": "e"}},
            "archetype_node_id": "{code}", "value": {value}}}"#
    )
}

/// A `CLUSTER` that is the root of `archetype`, holding one `ELEMENT[id2]`.
fn filler(archetype: &str) -> String {
    format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "f"}}, "archetype_node_id": "{archetype}",
            "archetype_details": {{"archetype_id": {{"value": "{archetype}"}},
                                   "rm_version": "1.1.0"}},
            "items": [{}]}}"#,
        element("id2", TEXT)
    )
}

const TEXT: &str = r#"{"_type": "DV_TEXT", "value": "x"}"#;
const BOOLEAN: &str = r#"{"_type": "DV_BOOLEAN", "value": true}"#;
const CODED: &str = r#"{"_type": "DV_CODED_TEXT", "value": "x", "defining_code":
    {"terminology_id": {"value": "local"}, "code_string": "at1"}}"#;

fn count(magnitude: i64) -> String {
    format!(r#"{{"_type": "DV_COUNT", "magnitude": {magnitude}}}"#)
}

/// What a report says: `! path constraint` for a violation, `? path` for what
/// was not checked.
fn said(report: &ArchetypeReport) -> Vec<String> {
    let violations = report
        .violations()
        .iter()
        .map(|v| format!("! {} {}", v.archetype_path(), v.constraint()));
    let unchecked = report
        .unchecked()
        .iter()
        .map(|u| format!("? {}", u.archetype_path()));
    violations.chain(unchecked).collect()
}

fn items(rule: &str, data: &[String]) -> Vec<String> {
    let data = cluster(data);
    said(&validate_against_archetype(
        &cluster_archetype(rule),
        data.as_node(),
    ))
}

/// What is said of `value` in an `ELEMENT` allowed the `alternatives`.
fn value(alternatives: &str, value: &str) -> Vec<String> {
    items(
        &format!("ELEMENT[id2] matches {{ value matches {{ {alternatives} }} }}"),
        &[element("id2", value)],
    )
}

const NOTHING: [&str; 0] = [];

/// `A-179`: a class allows the classes that inherit from it.
#[test]
fn a_subclass_is_accepted_where_its_parent_is_allowed() {
    assert_eq!(value("DV_TEXT[id3]", CODED), NOTHING);
    assert_eq!(value("DATA_VALUE[id3]", BOOLEAN), NOTHING);
    let wrong = ["! /items[id2]/value[id3] Rm_type_name_matches"];
    assert_eq!(value("DV_CODED_TEXT[id3]", TEXT), wrong);
    assert_eq!(value("DV_TEXT[id3]", BOOLEAN), wrong);

    let events = archetype(
        "openEHR-EHR-HISTORY.x.v1.0.0",
        "HISTORY[id1] matches { events matches { EVENT[id2] } }",
    );
    let history: History = serde_json::from_str(
        r#"{"_type": "HISTORY", "name": {"value": "h"},
            "archetype_node_id": "openEHR-EHR-HISTORY.x.v1.0.0",
            "origin": {"value": "2026-01-01T00:00:00Z"},
            "events": [{"_type": "POINT_EVENT", "name": {"value": "e"},
                "archetype_node_id": "id2", "time": {"value": "2026-01-01T00:00:00Z"},
                "data": {"_type": "ITEM_TREE", "name": {"value": "t"},
                         "archetype_node_id": "id3"}}]}"#,
    )
    .unwrap();
    let report = validate_against_archetype(&events, history.as_node());
    assert_eq!(said(&report), NOTHING);

    let any_item = archetype(
        "openEHR-EHR-ITEM.x.v1.0.0",
        "ITEM[id1] matches { name matches { DV_TEXT[id2] } }",
    );
    let report = validate_against_archetype(&any_item, cluster(&[]).as_node());
    assert_eq!(said(&report), NOTHING);
}

/// `A-180`: a value has no code, and its class says which alternative it is.
#[test]
fn a_choice_of_classes_is_decided_by_the_class() {
    let choice = "DV_TEXT[id3] DV_BOOLEAN[id4]";
    assert_eq!(value(choice, TEXT), NOTHING);
    assert_eq!(value(choice, BOOLEAN), NOTHING);
    assert_eq!(
        value(choice, &count(1)),
        ["! /items[id2]/value Rm_type_name_matches"]
    );
    let required = "DV_TEXT[id3] occurrences matches {1} DV_BOOLEAN[id4]";
    assert_eq!(value(required, TEXT), NOTHING);
    assert_eq!(
        value(required, BOOLEAN),
        ["! /items[id2]/value[id3] Occurrences"]
    );
}

#[test]
fn a_choice_within_one_class_is_decided_by_trying_each() {
    let ranges = |occurrences: &str, second: &str| {
        format!(
            "DV_COUNT[id3] {occurrences} matches {{ magnitude matches {{|0..5|}} }} \
             DV_COUNT[id4] matches {{ magnitude matches {{|{second}|}} }}"
        )
    };
    let apart = ranges("", "10..20");
    assert_eq!(value(&apart, &count(3)), NOTHING);
    assert_eq!(value(&apart, &count(12)), NOTHING);
    assert_eq!(
        value(&apart, &count(7)),
        ["! /items[id2]/value Alternatives"]
    );

    let required = "occurrences matches {1}";
    assert_eq!(value(&ranges(required, "10..20"), &count(3)), NOTHING);
    assert_eq!(
        value(&ranges(required, "10..20"), &count(12)),
        ["! /items[id2]/value[id3] Occurrences"]
    );
    // It keeps both, and the record does not say which it is.
    assert_eq!(value(&ranges("", "4..20"), &count(4)), NOTHING);
    assert_eq!(
        value(&ranges(required, "4..20"), &count(4)),
        ["? /items[id2]/value[id3]"]
    );
}

/// `K15.56`: alternatives that differ only in what they are intervals of.
#[test]
fn a_choice_of_interval_types_is_decided_by_the_bounds() {
    let of_counts = |upper: i64| {
        format!(
            r#"{{"_type": "DV_INTERVAL", "lower": {}, "upper": {}, "lower_included": true,
                "upper_included": true, "lower_unbounded": false, "upper_unbounded": false}}"#,
            count(1),
            count(upper)
        )
    };
    let either = "DV_INTERVAL<DV_QUANTITY>[id3] matches { upper matches { DV_QUANTITY[id4] } }
         DV_INTERVAL<DV_COUNT>[id5] matches { upper matches { DV_COUNT[id6] matches {
             magnitude matches {|<=5|} } } }";
    assert_eq!(value(either, &of_counts(5)), NOTHING);
    assert_eq!(
        value(either, &of_counts(6)),
        ["! /items[id2]/value[id5]/upper[id6]/magnitude[Primitive_node_id] C_INTEGER"]
    );
    assert_eq!(value("DV_INTERVAL<DV_COUNT>[id3]", &of_counts(5)), NOTHING);
    assert_eq!(
        value("DV_INTERVAL<DV_DATE>[id3]", &of_counts(5)),
        ["! /items[id2]/value[id3] Rm_type_name_matches"]
    );
}

#[test]
fn a_choice_that_cannot_be_checked_in_full_is_unchecked() {
    let choice = r#"DV_TEXT[id3] matches { value matches {/a\w/} }
                    DV_TEXT[id4] matches { value matches {"b"} }"#;
    let text = |t: &str| format!(r#"{{"_type": "DV_TEXT", "value": "{t}"}}"#);
    assert_eq!(value(choice, &text("b")), NOTHING);
    assert_eq!(value(choice, &text("c")), ["? /items[id2]/value"]);
    // An expression that is read decides it (`K15.45`).
    let choice = r#"DV_TEXT[id3] matches { value matches {/a.*/} }
                    DV_TEXT[id4] matches { value matches {"b"} }"#;
    assert_eq!(value(choice, &text("ab")), NOTHING);
    assert_eq!(
        value(choice, &text("c")),
        ["! /items[id2]/value Alternatives"]
    );
}

/// `A-196`: `EVENT.offset` is a function, and `property` was never in a record.
/// Neither is missing from one, and neither was looked at.
#[test]
fn an_attribute_the_class_does_not_have_is_unchecked() {
    let quantity = r#"{"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "mg"}"#;
    let holds = |inner: &str| value(&format!("DV_QUANTITY[id3] matches {{ {inner} }}"), quantity);
    let unchecked = ["? /items[id2]/value[id3]/property"];
    for asked in [
        r#"property matches {"mass"}"#,
        r#"property existence matches {1} matches {"mass"}"#,
        "property existence matches {1}",
    ] {
        assert_eq!(holds(asked), unchecked, "{asked}");
    }
    for nothing in [
        "property existence matches {0..1}",
        "property existence matches {0}",
        // An attribute it has, and leaves out.
        "precision matches {1}",
    ] {
        assert_eq!(holds(nothing), NOTHING, "{nothing}");
    }
    assert_eq!(
        holds("precision existence matches {1} matches {1}"),
        ["! /items[id2]/value[id3]/precision Existence"]
    );
}

/// `A-197`: constraining an optional attribute does not require it.
#[test]
fn a_value_written_inline_states_no_count() {
    let quantity = r#"{"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "mg"}"#;
    let precise = r#"{"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "mg", "precision": 2}"#;
    let asked = "DV_QUANTITY[id3] matches { precision matches {1} }";
    assert_eq!(value(asked, quantity), NOTHING);
    assert_eq!(
        value(asked, precise),
        ["! /items[id2]/value[id3]/precision[Primitive_node_id] C_INTEGER"]
    );
    let parsed = parse_definition(asked).unwrap();
    assert!(parsed.attributes()[0].children()[0].occurrences().is_none());
}

/// `A-196`: computed from the parts, and constrained like any other attribute.
#[test]
fn whether_a_proportion_is_integral_is_checked() {
    let proportion = |numerator: f64| {
        format!(
            r#"{{"_type": "DV_PROPORTION", "numerator": {numerator:?}, "denominator": 4.0, "type": 0}}"#
        )
    };
    let whole = "DV_PROPORTION[id3] matches { is_integral existence matches {1} matches {True} }";
    assert_eq!(value(whole, &proportion(1.0)), NOTHING);
    assert_eq!(
        value(whole, &proportion(1.5)),
        ["! /items[id2]/value[id3]/is_integral[Primitive_node_id] C_BOOLEAN"]
    );
}

/// `A-177`: the root of an archetype carries its identifier, not the slot's code.
#[test]
fn an_archetype_in_an_open_slot_is_matched_to_it() {
    let device = [filler("openEHR-EHR-CLUSTER.device.v1")];
    assert_eq!(items("allow_archetype CLUSTER[id5]", &device), NOTHING);
    assert_eq!(items("allow_archetype ITEM[id5]", &device), NOTHING);
    assert_eq!(
        items("allow_archetype CLUSTER[id5] closed", &device),
        ["! /items[id5] ARCHETYPE_SLOT.is_closed"]
    );
    let refused = ["! /items Unrecognised_node_id"];
    assert_eq!(items("allow_archetype ELEMENT[id5]", &device), refused);
    assert_eq!(items("CLUSTER[id5]", &device), refused);
    // One of two slots is closed, so it is the other.
    assert_eq!(
        items(
            "allow_archetype CLUSTER[id5] closed allow_archetype CLUSTER[id6]",
            &device
        ),
        NOTHING
    );
    // The identifier alone makes a root (`A-195`). A code does not.
    let bare = |id| [element(id, TEXT)];
    let slot = "allow_archetype ELEMENT[id5]";
    assert_eq!(items(slot, &bare("openEHR-EHR-ELEMENT.e.v1")), NOTHING);
    assert_eq!(items(slot, &bare("id7")), refused);
}

struct Fixed(Archetype);

impl ArchetypeRepository for Fixed {
    fn resolve(&self, _: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        let from = Provenance::new("test", "1", "2026-12-24T00:00:00Z", "digest");
        Ok(Resolved::new(self.0.clone(), from))
    }
}

const DEVICE: &str = "openEHR-EHR-CLUSTER.device.v1";

/// What is said of `data` where `items` is `rule` and the repository holds a
/// device archetype with this definition.
fn resolved(rule: &str, device: &str, data: &[String]) -> Vec<String> {
    said(&validate_with_repository(
        &cluster_archetype(rule),
        cluster(data).as_node(),
        &Fixed(archetype(DEVICE, device)),
        RepositoryOptions::default(),
    ))
}

#[test]
fn an_archetype_in_a_filled_slot_is_matched_by_the_archetype_it_names() {
    let rule = format!("use_archetype CLUSTER[id5, {DEVICE}]");
    let any = "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }";
    let text = "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { \
                value matches { DV_BOOLEAN[id3] } } } }";
    for id in [DEVICE, "openEHR-EHR-CLUSTER.device.v1.4.0"] {
        assert_eq!(resolved(&rule, any, &[filler(id)]), NOTHING, "{id}");
        assert_eq!(
            resolved(&rule, text, &[filler(id)]),
            ["! /items[id5]/items[id2]/value[id3] Rm_type_name_matches"],
            "{id}"
        );
    }
    // Another archetype may specialise the one named. Its class can rule it out.
    for id in [
        "openEHR-EHR-CLUSTER.device.v2",
        "openEHR-EHR-CLUSTER.device-pump.v1",
    ] {
        assert_eq!(resolved(&rule, any, &[filler(id)]), ["? /items"], "{id}");
    }
    let of_elements = "use_archetype ELEMENT[id5, openEHR-EHR-ELEMENT.e.v1]";
    assert_eq!(
        resolved(of_elements, any, &[filler(DEVICE)]),
        ["! /items Unrecognised_node_id"]
    );
}

#[test]
fn a_proxy_checks_the_target_at_the_reference_path() {
    let rule = "use_node ITEM[id4] /items[id2]
        ELEMENT[id2] occurrences matches {0..1} matches {
            value matches { DV_TEXT[id3] } }";
    assert_eq!(items(rule, &[element("id4", TEXT)]), NOTHING);
    assert_eq!(
        items(rule, &[element("id4", BOOLEAN)]),
        ["! /items[id4]/value[id3] Rm_type_name_matches"]
    );
    assert_eq!(
        items(rule, &[element("id4", TEXT), element("id4", TEXT)]),
        ["! /items[id4] Occurrences"]
    );
    let overridden = rule.replace("ITEM[id4]", "ITEM[id4] occurrences matches {2}");
    assert_eq!(items(&overridden, &[]), ["! /items[id4] Occurrences"]);
    assert_eq!(
        items(&overridden, &[element("id4", TEXT), element("id4", TEXT)]),
        NOTHING
    );
    let wrong = filler(DEVICE).replacen(DEVICE, "id4", 1);
    assert_eq!(
        items(rule, &[wrong]),
        ["! /items[id4] Rm_type_name_matches"]
    );
}

#[test]
fn a_proxy_uses_the_targets_container_and_the_fillers_own_tree() {
    let nested = "CLUSTER[id2] matches { items cardinality matches {0..1; unordered}
        matches { ELEMENT[id3] } } use_node ELEMENT[id4] /items[id2]/items";
    let one = element("id4", TEXT);
    assert_eq!(items(nested, std::slice::from_ref(&one)), NOTHING);
    assert_eq!(
        items(nested, &[one.clone(), one]),
        ["! /items[id4] Occurrences"]
    );
    let required = "ELEMENT[id2] occurrences matches {1} use_node ELEMENT[id4] /items[id2]";
    assert_eq!(
        items(required, &[element("id2", TEXT)]),
        ["! /items[id4] Occurrences"]
    );

    let rule = format!("use_archetype CLUSTER[id5, {DEVICE}]");
    let device = "CLUSTER[id1] matches { items matches {
        use_node ELEMENT[id2] /items[id3]
        ELEMENT[id3] matches { value matches { DV_BOOLEAN[id4] } } } }";
    assert_eq!(
        resolved(&rule, device, &[filler(DEVICE)]),
        ["! /items[id5]/items[id2]/value[id4] Rm_type_name_matches"]
    );
}

#[test]
fn an_unresolved_proxy_cannot_pass_a_record() {
    for rule in [
        "use_node ELEMENT[id4] /items[id4]",
        "use_node ELEMENT[id4] /items[id2] CLUSTER[id2]",
        "use_node ELEMENT[id4] /items CLUSTER[id2]",
        "use_node ELEMENT[id4] /items[id2] use_node ELEMENT[id2] occurrences matches {0..1} /items[id4]",
    ] {
        assert_eq!(
            items(rule, &[element("id4", TEXT)]),
            ["? /items[id4]", "? /items[id4]"],
            "{rule}"
        );
    }
}

/// A record has no place for a namespace, so the slot's is not compared. Here the
/// filler is matched, and then not resolved for want of a repository.
#[test]
fn a_namespace_does_not_keep_a_filler_from_its_slot() {
    let rule = format!("use_archetype CLUSTER[id5, org.example::{DEVICE}]");
    assert_eq!(items(&rule, &[filler(DEVICE)]), ["? /items[id5]"]);
}

#[test]
fn a_filler_counts_only_once_towards_a_shared_limit() {
    let parent = with_codes(
        "openEHR-EHR-CLUSTER.x.v1.0.0",
        "CLUSTER[id1] matches { items matches { CLUSTER[id2] occurrences matches {0..1} } }",
        ["id1", "id2"],
    );
    let slots = "allow_archetype CLUSTER[id2.1] allow_archetype CLUSTER[id2.2]";
    let check = |extra: &str, data: &[String]| {
        let changes = with_codes(
            "openEHR-EHR-CLUSTER.x-y.v1.0.0",
            &format!("CLUSTER[id1.1] matches {{ /items matches {{ {slots} {extra} }} }}"),
            ["id1.1", "id2.1", "id2.2", "id0.1"],
        )
        .specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
        let flat = openehr::am::flatten(&changes, &parent).unwrap();
        said(&validate_against_archetype(&flat, cluster(data).as_node()))
    };
    let one = [filler(DEVICE)];
    let two = [filler(DEVICE), filler(DEVICE)];
    assert_eq!(check("", &one), NOTHING);
    assert_eq!(
        check("", &two),
        [
            "! /items[id2] Occurrences",
            "? /items[id2.1]",
            "? /items[id2.2]"
        ]
    );
    // A third, unrelated slot might take either member.
    let outside = "allow_archetype CLUSTER[id0.1]";
    assert_eq!(check(outside, &one), NOTHING);
    assert_eq!(
        check(outside, &two),
        ["? /items[id2]", "? /items[id2.1]", "? /items[id2.2]"]
    );
}

/// An archetype that may be the one a required slot names leaves it open.
#[test]
fn a_required_slot_is_not_missing_while_a_node_may_fill_it() {
    let rule = format!(
        "use_archetype CLUSTER[id5, {DEVICE}] occurrences matches {{1}} \
         allow_archetype CLUSTER[id6]"
    );
    assert_eq!(
        items(&rule, &[filler("openEHR-EHR-CLUSTER.device-pump.v1")]),
        ["? /items[id5]"]
    );
    assert_eq!(items(&rule, &[]), ["! /items[id5] Occurrences"]);
}

/// `CLUSTER[id1.1]`, a specialised archetype, with these `items`.
fn child(items: &str) -> Archetype {
    archetype(
        "openEHR-EHR-CLUSTER.x-y.v1.0.0",
        &format!("CLUSTER[id1.1] matches {{ items matches {{ {items} }} }}"),
    )
}

fn of_child(items: &str, data: &[String]) -> Vec<String> {
    let data = cluster(data);
    said(&validate_against_archetype(&child(items), data.as_node()))
}

/// `A-178`: without its parent, a specialised archetype cannot pass a record.
#[test]
fn a_specialised_archetype_alone_never_passes_a_record() {
    let own = "ELEMENT[id2.1]";
    let data = cluster(&[element("id2.1", TEXT)]);
    let report = validate_against_archetype(&child(own), data.as_node());
    assert_eq!(said(&report), ["? "]);
    assert_eq!(
        report.unchecked()[0].detail(),
        Some("openEHR-EHR-CLUSTER.x-y.v1.0.0")
    );
    assert!(validate_against_archetype(&child(own).as_flat(), data.as_node()).is_conformant());

    // A node the parent may define is not a violation. One it cannot is.
    let inherited = [element("id2", TEXT)];
    assert_eq!(of_child(own, &inherited), ["? ", "? /items"]);
    assert_eq!(of_child(own, &[filler(DEVICE)]), ["? ", "? /items"]);
    assert_eq!(
        of_child(own, &[element("id0.9", TEXT)]),
        ["! /items Unrecognised_node_id", "? "]
    );
    let flat = child(own).as_flat();
    assert_eq!(
        said(&validate_against_archetype(
            &flat,
            cluster(&inherited).as_node()
        )),
        ["! /items Unrecognised_node_id"]
    );
}

#[test]
fn what_a_specialised_archetype_states_itself_is_still_checked() {
    let value = |rule: &str, value: &str| {
        of_child(
            &format!("ELEMENT[id2.1] matches {{ value matches {{ {rule} }} }}"),
            &[element("id2.1", value)],
        )
    };
    let path = "/items[id2.1]/value";
    assert_eq!(value("DV_TEXT[id3]", TEXT), ["? "]);
    // The parent may allow another class, or another value of the same one.
    let open = ["? ".to_owned(), format!("? {path}")];
    assert_eq!(value("DV_TEXT[id3]", BOOLEAN), open);
    assert_eq!(value("DV_TEXT[id3] DV_COUNT[id4]", BOOLEAN), open);
    let small = "DV_COUNT[id3] matches { magnitude matches {|0..5|} }";
    assert_eq!(value(small, &count(3)), ["? "]);
    assert_eq!(value(small, &count(7)), open);

    // A primitive constraint replaces the parent's.
    let named = |name: &str| {
        archetype(
            "openEHR-EHR-CLUSTER.x-y.v1.0.0",
            &format!("CLUSTER[id1.1] matches {{ archetype_node_id matches {{\"{name}\"}} }}"),
        )
    };
    let said_of = |name| {
        said(&validate_against_archetype(
            &named(name),
            cluster(&[]).as_node(),
        ))
    };
    assert_eq!(said_of("openEHR-EHR-CLUSTER.x.v1.0.0"), ["? "]);
    assert_eq!(
        said_of("other"),
        ["! /archetype_node_id[Primitive_node_id] C_STRING", "? "]
    );
}

/// A filler is judged by its own depth, and what follows it by the outer one's.
#[test]
fn a_specialised_filler_is_unchecked_and_nothing_around_it_is() {
    let rule = format!("use_archetype CLUSTER[id5, {DEVICE}]");
    let specialised = "CLUSTER[id1.1] matches { items matches { ELEMENT[id2.1] } }";
    assert_eq!(
        resolved(&rule, specialised, &[filler(DEVICE), element("id9", TEXT)]),
        [
            "! /items Unrecognised_node_id",
            "? /items[id5]",
            "? /items[id5]/items"
        ]
    );
}

#[test]
fn an_archetype_is_flat_unless_it_specialises_another() {
    let plain = cluster_archetype("ELEMENT[id2]");
    assert!(plain.is_flat());
    assert!(!serde_json::to_string(&plain).unwrap().contains("flattened"));
    let declared = plain.specialising("openEHR-EHR-CLUSTER.p.v1".parse().unwrap());
    assert!(!declared.is_flat());
    assert_eq!(
        said(&validate_against_archetype(
            &declared,
            cluster(&[element("id9", TEXT)]).as_node()
        )),
        ["? ", "? /items"]
    );
    let differential = child("ELEMENT[id2.1]");
    assert!(!differential.is_flat());
    let flat = differential.as_flat();
    assert!(flat.is_flat());
    let text = serde_json::to_string(&flat).unwrap();
    assert_eq!(serde_json::from_str::<Archetype>(&text).unwrap(), flat);
}
