//! Which archetypes a slot lets fill it, and what their content is held to
//! (`K15.46`).

use openehr::am::{
    Archetype, ArchetypeReport, ArchetypeRepository, Provenance, RepositoryError,
    RepositoryOptions, Resolved, parse_definition, parse_terminology, validate_against_archetype,
    validate_with_repository,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable as _;
use openehr::rm::data_structures::Cluster;

fn archetype(id: &str, definition: &str) -> Archetype {
    let terms = ["id1", "id2", "id5", "id6"]
        .map(|code| format!(r#"["{code}"] = <text = <"Term">>"#))
        .concat();
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&format!(r#"term_definitions = <["en"] = <{terms}>>"#), "en").unwrap(),
    )
    .unwrap()
}

/// `CLUSTER[id1]` whose `items` are these slots.
fn with_slots(slots: &str) -> Archetype {
    archetype(
        "openEHR-EHR-CLUSTER.x.v1.0.0",
        &format!("CLUSTER[id1] matches {{ items matches {{ {slots} }} }}"),
    )
}

/// An open slot that takes only a device, of any kind.
const DEVICES: &str = r"allow_archetype CLUSTER[id5] matches {
    include archetype_id/value matches {/openEHR-EHR-CLUSTER\.device(-[a-z]+)*\.v1/}
    exclude archetype_id/value matches {/.*/} }";

/// A cluster that holds the root of the archetype `id`, with one element in it.
fn holding(id: &str) -> Cluster {
    serde_json::from_str(&format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}},
            "archetype_node_id": "openEHR-EHR-CLUSTER.x.v1.0.0",
            "items": [{{"_type": "CLUSTER", "name": {{"value": "f"}}, "archetype_node_id": "{id}",
                "archetype_details": {{"archetype_id": {{"value": "{id}"}}, "rm_version": "1.1.0"}},
                "items": [{{"_type": "ELEMENT", "name": {{"value": "e"}},
                    "archetype_node_id": "id2",
                    "value": {{"_type": "DV_TEXT", "value": "x"}}}}]}}]}}"#
    ))
    .unwrap()
}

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

fn alone(slots: &str, id: &str) -> Vec<String> {
    said(&validate_against_archetype(
        &with_slots(slots),
        holding(id).as_node(),
    ))
}

const NOTHING: [&str; 0] = [];
const DEVICE: &str = "openEHR-EHR-CLUSTER.device.v1.0.3";
const EXAM: &str = "openEHR-EHR-CLUSTER.exam.v1.0.0";

#[test]
fn a_slot_takes_only_what_its_assertions_let_in() {
    for id in [
        DEVICE,
        "openEHR-EHR-CLUSTER.device.v1",
        "openEHR-EHR-CLUSTER.device-pump.v1",
    ] {
        assert_eq!(alone(DEVICES, id), NOTHING, "{id}");
    }
    for id in [EXAM, "openEHR-EHR-CLUSTER.device.v2"] {
        assert_eq!(
            alone(DEVICES, id),
            ["! /items[id5] ARCHETYPE_SLOT.includes"],
            "{id}"
        );
    }
    let all_but_exams = r"allow_archetype CLUSTER[id5] matches {
        include archetype_id/value matches {/.*/}
        exclude archetype_id/value matches {/openEHR-EHR-CLUSTER\.exam\.v1/} }";
    assert_eq!(alone(all_but_exams, DEVICE), NOTHING);
    assert_eq!(
        alone(all_but_exams, EXAM),
        ["! /items[id5] ARCHETYPE_SLOT.excludes"]
    );
}

/// Real records leave `archetype_details` out, and still name the archetype in
/// `archetype_node_id` (`A-195`).
#[test]
fn a_root_without_details_is_known_by_its_node_id() {
    let bare = |slots: &str, id: &str| {
        let mut json = serde_json::to_value(holding(id)).unwrap();
        let details = json["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("archetype_details");
        assert!(details.is_some());
        let record: Cluster = serde_json::from_value(json).unwrap();
        said(&validate_against_archetype(
            &with_slots(slots),
            record.as_node(),
        ))
    };
    assert_eq!(bare(DEVICES, DEVICE), NOTHING);
    assert_eq!(
        bare(DEVICES, EXAM),
        ["! /items[id5] ARCHETYPE_SLOT.includes"]
    );
    assert_eq!(
        bare("allow_archetype CLUSTER[id5] closed", DEVICE),
        ["! /items[id5] ARCHETYPE_SLOT.is_closed"]
    );
    let filled = format!("use_archetype CLUSTER[id5, {DEVICE}]");
    assert_eq!(bare(&filled, DEVICE), ["? /items[id5]"]);
    // It may specialise the one named, and there is no repository to ask.
    assert_eq!(bare(&filled, EXAM), ["? /items"]);
}

/// ADL 2 §4.3: "understood as a recommendation".
#[test]
fn an_include_without_an_exclude_forbids_nothing() {
    let advice = r"allow_archetype CLUSTER[id5] matches {
        include archetype_id/value matches {/openEHR-EHR-CLUSTER\.device\.v1/} }";
    assert_eq!(alone(advice, DEVICE), NOTHING);
    assert_eq!(alone(advice, EXAM), NOTHING);
}

#[test]
fn a_slot_whose_assertions_cannot_be_read_is_unchecked() {
    let unread = r"allow_archetype CLUSTER[id5] matches {
        include archetype_id/value matches {/openEHR-EHR-CLUSTER\.\w+\.v1/}
        exclude archetype_id/value matches {/.*/} }";
    let report = validate_against_archetype(&with_slots(unread), holding(DEVICE).as_node());
    assert_eq!(said(&report), ["? /items[id5]"]);
    let detail = report.unchecked()[0].detail().unwrap();
    assert!(
        detail.starts_with(DEVICE) && detail.contains("escape"),
        "{detail}"
    );
}

/// Two slots for one class are told apart by what each takes.
#[test]
fn an_archetype_goes_to_the_slot_that_takes_it() {
    let two = format!(
        r"{DEVICES} allow_archetype CLUSTER[id6] occurrences matches {{1}} matches {{
            include archetype_id/value matches {{/openEHR-EHR-CLUSTER\.exam\.v1/}}
            exclude archetype_id/value matches {{/.*/}} }}"
    );
    assert_eq!(alone(&two, EXAM), NOTHING);
    assert_eq!(alone(&two, DEVICE), ["! /items[id6] Occurrences"]);
    assert_eq!(
        alone(&two, "openEHR-EHR-CLUSTER.other.v1"),
        ["! /items Alternatives", "? /items[id6]"]
    );
}

struct Only(Archetype);

impl ArchetypeRepository for Only {
    fn resolve(&self, id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        if self.0.archetype_id().to_string() != id.to_string() {
            return Err(RepositoryError::NotFound { id: id.clone() });
        }
        let from = Provenance::new("test", "1", "2026-12-24T00:00:00Z", "digest");
        Ok(Resolved::new(self.0.clone(), from))
    }
}

/// With a repository, what fills an open slot is checked against its archetype.
#[test]
fn the_content_of_an_open_slot_is_checked_where_there_is_a_repository() {
    let of = |slots: &str, id: &str, value: &str| {
        let device = archetype(
            DEVICE,
            &format!(
                "CLUSTER[id1] matches {{ items matches {{ ELEMENT[id2] matches {{ \
                   value matches {{ {value}[id9] }} }} }} }}"
            ),
        );
        said(&validate_with_repository(
            &with_slots(slots),
            holding(id).as_node(),
            &Only(device),
            RepositoryOptions::default(),
        ))
    };
    for slots in [DEVICES, "allow_archetype CLUSTER[id5]"] {
        assert_eq!(of(slots, DEVICE, "DV_TEXT"), NOTHING);
        assert_eq!(
            of(slots, DEVICE, "DV_COUNT"),
            ["! /items[id5]/items[id2]/value[id9] Rm_type_name_matches"]
        );
        assert_eq!(
            of(slots, "openEHR-EHR-CLUSTER.device-pump.v1", "DV_TEXT"),
            ["? /items[id5]"]
        );
    }
    // One that may not be there is not looked at further.
    assert_eq!(
        of(DEVICES, EXAM, "DV_TEXT"),
        ["! /items[id5] ARCHETYPE_SLOT.includes"]
    );
}
