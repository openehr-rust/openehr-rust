//! An archetype merged with all of its parents, taken from a repository
//! (`K15.44`), and a record checked against the result.

use openehr::am::{
    Archetype, ArchetypeReport, ArchetypeRepository, FlattenError, LineageError, Provenance,
    RepositoryError, RepositoryOptions, Resolved, flatten_with_repository, parse_definition,
    parse_terminology, validate_with_repository,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable as _;
use openehr::rm::data_structures::Cluster;
use std::cell::RefCell;

const DEVICE: &str = "openEHR-EHR-CLUSTER.device.v1.0.3";
const PUMP: &str = "openEHR-EHR-CLUSTER.device-pump.v1.0.0";
const SMALL: &str = "openEHR-EHR-CLUSTER.device-pump-small.v1.0.0";

fn archetype(id: &str, codes: &[&str], definition: &str) -> Archetype {
    let terms = codes
        .iter()
        .map(|code| format!(r#"["{code}"] = <text = <"Term">>"#))
        .collect::<Vec<_>>()
        .concat();
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&format!(r#"term_definitions = <["en"] = <{terms}>>"#), "en").unwrap(),
    )
    .unwrap()
}

/// Holds an `ELEMENT[id2]` that must have a text, and an optional `ELEMENT[id3]`.
fn device() -> Archetype {
    archetype(
        DEVICE,
        &["id1", "id2", "id3"],
        "CLUSTER[id1] matches { items matches { \
           ELEMENT[id2] occurrences matches {1} matches { value matches { DV_TEXT[id9] } } \
           ELEMENT[id3] occurrences matches {0..1} } }",
    )
}

/// A device with a count as well.
fn pump() -> Archetype {
    archetype(
        PUMP,
        &["id1.1", "id0.5"],
        "CLUSTER[id1.1] matches { /items matches { \
           ELEMENT[id0.5] occurrences matches {0..1} matches { \
             value matches { DV_COUNT[id0.9] } } } }",
    )
    .specialising("openEHR-EHR-CLUSTER.device.v1".parse().unwrap())
}

/// A pump that must state its count.
fn small() -> Archetype {
    archetype(
        SMALL,
        &["id1.1.1", "id0.5.1"],
        "CLUSTER[id1.1.1] matches { /items matches { \
           ELEMENT[id0.5.1] occurrences matches {1} } }",
    )
    .specialising("openEHR-EHR-CLUSTER.device-pump.v1".parse().unwrap())
}

/// Finds an archetype by its major version or its whole one, and records what it
/// was asked for.
struct Shelf {
    held: Vec<Archetype>,
    provenance: bool,
    asked: RefCell<Vec<String>>,
}

fn shelf(held: &[Archetype]) -> Shelf {
    Shelf {
        held: held.to_vec(),
        provenance: true,
        asked: RefCell::default(),
    }
}

impl ArchetypeRepository for Shelf {
    fn resolve(&self, id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        self.asked.borrow_mut().push(id.to_string());
        let found = self
            .held
            .iter()
            .find(|held| {
                let held = held.archetype_id();
                [held.semantic_id(), held.physical_id()].contains(&id.to_string())
            })
            .ok_or_else(|| RepositoryError::NotFound { id: id.clone() })?;
        Ok(if self.provenance {
            let from = Provenance::new("test", "1", "2026-12-24T00:00:00Z", "digest");
            Resolved::new(found.clone(), from)
        } else {
            Resolved::without_provenance(found.clone())
        })
    }
}

/// Gives the same archetype whatever it is asked for.
struct Always(Archetype);

impl ArchetypeRepository for Always {
    fn resolve(&self, _: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        let from = Provenance::new("test", "1", "2026-12-24T00:00:00Z", "digest");
        Ok(Resolved::new(self.0.clone(), from))
    }
}

const STRICT: fn() -> RepositoryOptions = RepositoryOptions::default;

#[test]
fn a_whole_lineage_is_merged() {
    let held = shelf(&[device(), pump()]);
    let flat = flatten_with_repository(&small(), &held, STRICT()).unwrap();
    assert!(flat.unverified_provenance().is_empty());
    assert_eq!(
        *held.asked.borrow(),
        [
            "openEHR-EHR-CLUSTER.device-pump.v1",
            "openEHR-EHR-CLUSTER.device.v1"
        ]
    );
    let flat = flat.into_archetype();
    assert!(flat.is_flat());
    assert_eq!(flat.archetype_id().to_string(), SMALL);
    let codes = flat.node_ids();
    for code in ["id1.1.1", "id2", "id3", "id0.5.1"] {
        assert!(codes.contains(&code), "{code}: {codes:?}");
    }

    // One already flat needs nothing, and a flat parent ends the search.
    let held = shelf(std::slice::from_ref(&flat));
    let same = flatten_with_repository(&flat, &held, STRICT()).unwrap();
    assert_eq!(*same.archetype(), flat);
    assert!(held.asked.borrow().is_empty());
    let merged_pump = flatten_with_repository(&pump(), &shelf(&[device()]), STRICT()).unwrap();
    let held = shelf(&[merged_pump.into_archetype()]);
    let again = flatten_with_repository(&small(), &held, STRICT()).unwrap();
    assert_eq!(*again.archetype(), flat);
    assert_eq!(held.asked.borrow().len(), 1);
}

#[test]
fn a_lineage_with_a_missing_parent_is_refused_whole() {
    let error = flatten_with_repository(&small(), &shelf(&[pump()]), STRICT()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "`openEHR-EHR-CLUSTER.device.v1` could not be retrieved: \
         no archetype found at openEHR-EHR-CLUSTER.device.v1"
    );
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn a_parent_that_is_not_the_one_named_is_refused() {
    let error = flatten_with_repository(&small(), &Always(device()), STRICT()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("asked for `openEHR-EHR-CLUSTER.device-pump.v1`, the repository gave `{DEVICE}`")
    );
    assert!(std::error::Error::source(&error).is_none());
}

/// An archetype that names itself, or one as deep as itself, would never end.
#[test]
fn a_lineage_that_does_not_rise_is_refused() {
    let itself = pump().specialising("openEHR-EHR-CLUSTER.device-pump.v1".parse().unwrap());
    let error = flatten_with_repository(&itself, &Always(itself.clone()), STRICT()).unwrap_err();
    let LineageError::Merge { archetype, error } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(archetype, PUMP);
    assert!(matches!(error, FlattenError::Invalid { rule: "VACSD", path } if path == "/"));

    // One that names a parent and has the codes of an archetype without one.
    let level = device().specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
    let error = flatten_with_repository(&level, &shelf(&[]), STRICT()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("`{DEVICE}` was not merged with its parent: VACSD at /")
    );

    // Two levels up at once.
    let skips = small().specialising("openEHR-EHR-CLUSTER.device.v1".parse().unwrap());
    let error = flatten_with_repository(&skips, &shelf(&[device()]), STRICT()).unwrap_err();
    assert!(
        error.to_string().starts_with(&format!("`{SMALL}`")),
        "{error}"
    );
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn a_specialised_archetype_that_names_no_parent_is_refused() {
    let orphan = archetype(PUMP, &["id1.1"], "CLUSTER[id1.1]");
    let held = shelf(&[device()]);
    let error = flatten_with_repository(&orphan, &held, STRICT()).unwrap_err();
    assert!(
        matches!(
            &error,
            LineageError::Merge {
                error: FlattenError::NotItsParent { .. },
                ..
            }
        ),
        "{error:?}"
    );
    assert!(held.asked.borrow().is_empty());
}

/// The child at fault is the one named, not the one the caller gave.
#[test]
fn a_merge_that_fails_names_the_archetype_at_fault() {
    let wide = archetype(
        PUMP,
        &["id1.1", "id2.1"],
        "CLUSTER[id1.1] matches { /items matches { \
           ELEMENT[id2.1] occurrences matches {0..5} } }",
    )
    .specialising("openEHR-EHR-CLUSTER.device.v1".parse().unwrap());
    let error = flatten_with_repository(&small(), &shelf(&[device(), wide]), STRICT()).unwrap_err();
    let LineageError::Merge { archetype, error } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(archetype, PUMP);
    assert!(matches!(error, FlattenError::Invalid { .. }), "{error:?}");
}

#[test]
fn a_parent_of_unestablished_provenance_needs_the_callers_yes() {
    let mut held = shelf(&[device(), pump()]);
    held.provenance = false;
    let error = flatten_with_repository(&small(), &held, STRICT()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("the provenance of `{PUMP}` is not established")
    );
    let options = RepositoryOptions::default().allow_unestablished_provenance();
    let flat = flatten_with_repository(&small(), &held, options).unwrap();
    assert_eq!(flat.unverified_provenance(), [PUMP, DEVICE]);
}

fn element(code: &str, value: &str) -> String {
    format!(
        r#"{{"_type": "ELEMENT", "name": {{"value": "e"}},
            "archetype_node_id": "{code}", "value": {value}}}"#
    )
}

fn cluster_json(id: &str, items: &[String]) -> String {
    format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}}, "archetype_node_id": "{id}",
            "archetype_details": {{"archetype_id": {{"value": "{id}"}}, "rm_version": "1.1.0"}},
            "items": [{}]}}"#,
        items.join(",")
    )
}

const TEXT: &str = r#"{"_type": "DV_TEXT", "value": "x"}"#;
const COUNT: &str = r#"{"_type": "DV_COUNT", "magnitude": 3}"#;

fn check(
    archetype: &Archetype,
    json: &str,
    held: &dyn ArchetypeRepository,
    options: RepositoryOptions,
) -> ArchetypeReport {
    let record: Cluster = serde_json::from_str(json).unwrap();
    validate_with_repository(archetype, record.as_node(), held, options)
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

/// What the parents state is checked, and a record that keeps it conforms.
#[test]
fn a_record_is_checked_against_the_whole_lineage() {
    let held = shelf(&[device(), pump()]);
    let of = |items: &[String]| check(&small(), &cluster_json(SMALL, items), &held, STRICT());
    let name = element("id2", TEXT);
    let report = of(&[name.clone(), element("id0.5.1", COUNT)]);
    assert!(report.is_conformant(), "{report:?}");
    assert_eq!(said(&of(&[name])), ["! /items[id0.5.1] Occurrences"]);
    assert_eq!(
        said(&of(&[element("id0.5.1", COUNT)])),
        ["! /items[id2] Occurrences"]
    );
    assert_eq!(
        said(&of(&[element("id2", COUNT), element("id0.5.1", TEXT)])),
        [
            "! /items[id2]/value[id9] Rm_type_name_matches",
            "! /items[id0.5.1]/value[id0.9] Rm_type_name_matches"
        ]
    );
}

/// Without a parent, only what the archetype states itself is checked, and the
/// report says why.
#[test]
fn a_record_whose_archetype_is_not_merged_is_unchecked() {
    let json = cluster_json(PUMP, &[element("id2", TEXT)]);
    let report = check(&pump(), &json, &shelf(&[]), STRICT());
    assert!(!report.is_conformant());
    assert!(report.violations().is_empty(), "{report:?}");
    let root = &report.unchecked()[0];
    assert_eq!(root.archetype_path(), "");
    assert!(root.detail().unwrap().contains("could not be retrieved"));
}

/// The slot names `v1` and the repository has `v1.0.0` (`A-183`).
#[test]
fn a_specialised_filler_is_merged_and_checked() {
    let outer = archetype(
        "openEHR-EHR-CLUSTER.outer.v1.0.0",
        &["id1", "id5"],
        "CLUSTER[id1] matches { items matches { \
           use_archetype CLUSTER[id5, openEHR-EHR-CLUSTER.device-pump.v1] } }",
    );
    let of = |held: &Shelf, items: &[String], options| {
        let pump = cluster_json("openEHR-EHR-CLUSTER.device-pump.v1", items);
        let json = cluster_json("openEHR-EHR-CLUSTER.outer.v1", &[pump]);
        check(&outer, &json, held, options)
    };
    let name = [element("id2", TEXT)];
    let mut held = shelf(&[device(), pump()]);
    let report = of(&held, &name, STRICT());
    assert!(report.is_conformant(), "{report:?}");
    assert_eq!(
        said(&of(&held, &[], STRICT())),
        ["! /items[id5]/items[id2] Occurrences"]
    );

    // The filler and its parent are both on trust, at one path.
    held.provenance = false;
    let opted = RepositoryOptions::default().allow_unestablished_provenance();
    let report = of(&held, &name, opted);
    assert!(report.is_conformant(), "{report:?}");
    assert_eq!(report.unverified_provenance(), ["/items[id5]"]);
}

/// The archetype is the caller's own, and its parent is on trust.
#[test]
fn a_parent_used_on_trust_is_recorded_at_the_root() {
    let mut held = shelf(&[device()]);
    held.provenance = false;
    let json = cluster_json(PUMP, &[element("id2", TEXT)]);
    let opted = RepositoryOptions::default().allow_unestablished_provenance();
    let report = check(&pump(), &json, &held, opted);
    assert!(report.is_conformant(), "{report:?}");
    assert_eq!(report.unverified_provenance(), [""]);
}

/// A reference that is not an archetype identifier is not asked for.
#[test]
fn a_reference_that_cannot_be_asked_for_is_unchecked() {
    let outer = archetype(
        "openEHR-EHR-CLUSTER.outer.v1.0.0",
        &["id1", "id5"],
        "CLUSTER[id1] matches { items matches { \
           use_archetype CLUSTER[id5, openEHR-EHR-CLUSTER.device.v1.0.0-alpha] } }",
    );
    let filler = cluster_json("openEHR-EHR-CLUSTER.device.v1", &[element("id2", TEXT)]);
    let held = shelf(&[device()]);
    let json = cluster_json("openEHR-EHR-CLUSTER.outer.v1", &[filler]);
    let report = check(&outer, &json, &held, STRICT());
    assert_eq!(said(&report), ["? /items[id5]"]);
    assert_eq!(
        report.unchecked()[0].detail(),
        Some("`openEHR-EHR-CLUSTER.device.v1.0.0-alpha` is not an archetype identifier")
    );
    assert!(held.asked.borrow().is_empty());
}

/// What is said of a cluster whose `items` are constrained by `slots` and hold
/// the root of one archetype.
fn filled(
    slots: &str,
    (id, items): (&str, &[String]),
    held: &Shelf,
    options: RepositoryOptions,
) -> ArchetypeReport {
    let outer = archetype(
        "openEHR-EHR-CLUSTER.outer.v1.0.0",
        &["id1", "id5", "id6", "id7"],
        &format!("CLUSTER[id1] matches {{ items matches {{ {slots} }} }}"),
    );
    let json = cluster_json("openEHR-EHR-CLUSTER.outer.v1", &[cluster_json(id, items)]);
    check(&outer, &json, held, options)
}

const FOR_A_DEVICE: &str =
    "use_archetype CLUSTER[id5, openEHR-EHR-CLUSTER.device.v1] occurrences matches {1}";

/// The slot names the device, and the record holds a pump or a small pump.
#[test]
fn a_filler_may_specialise_the_archetype_its_slot_names() {
    let held = shelf(&[device(), pump(), small()]);
    let of = |id, items: &[String]| filled(FOR_A_DEVICE, (id, items), &held, STRICT());
    let (name, count) = (element("id2", TEXT), element("id0.5.1", COUNT));
    for id in [PUMP, "openEHR-EHR-CLUSTER.device-pump.v1"] {
        let report = of(id, std::slice::from_ref(&name));
        assert!(report.is_conformant(), "{report:?}");
    }
    let report = of(SMALL, &[name.clone(), count.clone()]);
    assert!(report.is_conformant(), "{report:?}");

    // It is held to its own rules and to those it inherits.
    assert_eq!(
        said(&of(SMALL, &[name])),
        ["! /items[id5]/items[id0.5.1] Occurrences"]
    );
    assert_eq!(
        said(&of(SMALL, &[count])),
        ["! /items[id5]/items[id2] Occurrences"]
    );
}

#[test]
fn a_filler_goes_to_the_slot_that_names_its_nearest_parent() {
    let slots = "allow_archetype CLUSTER[id6] occurrences matches {0} \
                 use_archetype CLUSTER[id5, openEHR-EHR-CLUSTER.device.v1] \
                   occurrences matches {0} \
                 use_archetype CLUSTER[id7, openEHR-EHR-CLUSTER.device-pump.v1] \
                   occurrences matches {1}";
    let held = shelf(&[device(), pump(), small()]);
    let items = [element("id2", TEXT), element("id0.5.1", COUNT)];
    let report = filled(slots, (SMALL, &items), &held, STRICT());
    assert!(report.is_conformant(), "{report:?}");
}

/// Its parents are known, and the slot names none of them.
#[test]
fn a_filler_that_does_not_specialise_the_one_named_is_a_violation() {
    let id = "openEHR-EHR-CLUSTER.other.v1.0.0";
    let specialised = "openEHR-EHR-CLUSTER.other-kind.v1.0.0";
    let other = archetype(id, &["id1"], "CLUSTER[id1]");
    let kind = archetype(specialised, &["id1.1"], "CLUSTER[id1.1]")
        .specialising("openEHR-EHR-CLUSTER.other.v1".parse().unwrap());
    let held = shelf(&[other, kind]);
    let refused = ["! /items Unrecognised_node_id", "! /items[id5] Occurrences"];
    for id in [id, specialised] {
        held.asked.borrow_mut().clear();
        let report = filled(FOR_A_DEVICE, (id, &[]), &held, STRICT());
        assert_eq!(said(&report), refused, "{id}");
        // What its last parent says is not needed.
        assert_eq!(held.asked.borrow().len(), 1, "{id}");
    }

    // An open slot takes it, and the other stays empty.
    let open = format!("{FOR_A_DEVICE} allow_archetype CLUSTER[id6]");
    let report = filled(&open, (id, &[]), &held, STRICT());
    assert_eq!(said(&report), ["! /items[id5] Occurrences"]);
}

/// Whether it specialises the one named cannot be known, so nothing is claimed.
#[test]
fn a_filler_whose_parents_are_not_known_is_unchecked() {
    let of = |held: &Shelf, id, options| filled(FOR_A_DEVICE, (id, &[]), held, options);
    let report = of(&shelf(&[]), PUMP, STRICT());
    assert_eq!(said(&report), ["? /items", "? /items[id5]"]);
    let detail = report.unchecked()[0].detail().unwrap();
    assert!(detail.contains("could not be retrieved"), "{detail}");

    let report = of(&shelf(&[small()]), SMALL, STRICT());
    assert_eq!(said(&report), ["? /items", "? /items[id5]"]);

    let orphan = archetype(PUMP, &["id1.1"], "CLUSTER[id1.1]");
    let report = of(&shelf(&[orphan]), PUMP, STRICT());
    assert_eq!(said(&report), ["? /items", "? /items[id5]"]);
    let detail = report.unchecked()[0].detail().unwrap();
    assert!(detail.contains("does not say"), "{detail}");
}

/// A verdict that rests on an archetype of unestablished provenance says so.
#[test]
fn what_a_filler_specialises_may_be_taken_on_trust() {
    let mut held = shelf(&[device(), pump()]);
    held.provenance = false;
    let items = [element("id2", TEXT)];
    let report = filled(FOR_A_DEVICE, (PUMP, &items), &held, STRICT());
    assert_eq!(said(&report), ["? /items", "? /items[id5]"]);

    let opted = RepositoryOptions::default().allow_unestablished_provenance();
    let report = filled(FOR_A_DEVICE, (PUMP, &items), &held, opted);
    assert!(report.is_conformant(), "{report:?}");
    assert_eq!(report.unverified_provenance(), ["/items", "/items[id5]"]);
}
