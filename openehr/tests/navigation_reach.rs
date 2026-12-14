//! Every public accessor of a navigable RM class is an attribute a path
//! reaches, or is listed here with the reason it is not (`lib:A-143`,
//! `lib:Q12.7`).
//!
//! Eight findings in two days (`lib:A-136`–`lib:A-143`) were one defect: an
//! attribute the model carried and a constructor filled, which no arm of
//! `Node::children` answered. A path naming it resolves to nothing, which is
//! not an error (`Node::children` answers an unknown attribute with nothing,
//! deliberately), so an AQL query on it returns no rows and reads as "no such
//! record". Each was found by listing accessors against the navigation
//! table. This test is that listing, run on every build, as
//! `validation_reach.rs` is for `validate()`.
//!
//! It matches by name: an accessor passes when its name appears quoted in
//! `src/path.rs`. That is coarse in one direction only — a name answered for
//! one class hides the same name on another — and it cannot pass an
//! attribute no class answers.

use std::fmt::Write as _;
use std::path::Path;

/// The classes a path can stand on.
const NAVIGABLE: &[&str] = &[
    "Composition",
    "EventContext",
    "Section",
    "Observation",
    "Evaluation",
    "Instruction",
    "Action",
    "AdminEntry",
    "Activity",
    "IsmTransition",
    "InstructionDetails",
    "ItemTree",
    "ItemList",
    "ItemSingle",
    "ItemTable",
    "Cluster",
    "Element",
    "History",
    "PointEvent",
    "IntervalEvent",
    "Link",
    "FeederAudit",
    "FeederAuditDetails",
    "Archetyped",
    "CodePhrase",
    "DvText",
    "DvCodedText",
    "DvQuantity",
    "DvCount",
    "DvOrdinal",
    "DvScale",
    "DvProportion",
    "DvBoolean",
    "DvState",
    "DvIdentifier",
    "DvParagraph",
    "DvDate",
    "DvTime",
    "DvDateTime",
    "DvDuration",
    "DvMultimedia",
    "DvParsable",
    "DvUri",
    "DvEhrUri",
    // `DvInterval` is `Interval<DataValue>`; its accessors are `Interval`'s.
    "Interval",
    "Participation",
    "ObjectRef",
    "PartyRef",
    "LocatableRef",
    "ObjectId",
    "TermMapping",
    "ReferenceRange",
    "PartyIdentified",
    "PartyRelated",
    "PartySelf",
    "EntryAttrs",
    "CareEntryAttrs",
    "LocatableAttrs",
    "OrderedAttrs",
    "TerminologyId",
    "ArchetypeId",
    "TemplateId",
    "HierObjectId",
    "ObjectVersionId",
];

const DERIVED: &str =
    "derived from attributes paths do reach, or a Rust grouping of them; not an RM attribute";
const RESPELLED: &str =
    "the Rust name or exact form of an attribute paths reach under its openEHR spelling";
const PARTS: &str = "a part of an identifier, which paths reach whole as `value`";
const BYTES: &str = "binary content, which a path cannot yield as a scalar";
/// Accessors no path answers, each with the reason. Since `lib:A-147` none is
/// an RM attribute left unreached for later: a new one is either navigated or
/// given a reason of its own here, never filed as "not yet".
const NOT_NAVIGATED: &[(&str, &str)] = &[
    ("category_code", DERIVED),
    ("is_persistent", DERIVED),
    ("is_event", DERIVED),
    ("entries", DERIVED),
    ("is_null", DERIVED),
    ("null_flavour_code", DERIVED),
    ("is_masked", DERIVED),
    ("item_count", DERIVED),
    ("row_count", DERIVED),
    ("column_count", DERIVED),
    ("is_regular", DERIVED),
    ("elements", DERIVED),
    ("interval_start_time", DERIVED),
    ("is_period_consistent", DERIVED),
    ("is_periodic", DERIVED),
    ("has_uid", DERIVED),
    ("as_identified", DERIVED),
    ("is_self", DERIVED),
    ("is_openehr", DERIVED),
    ("verify_integrity", DERIVED),
    ("has_content", DERIVED),
    ("as_ratio", DERIVED),
    ("is_integral", DERIVED),
    ("as_text", DERIVED),
    ("check_openehr_rubric", DERIVED),
    ("as_uri", DERIVED),
    ("concept_name", DERIVED),
    ("specialisations", DERIVED),
    ("major_version", DERIVED),
    ("as_str", DERIVED),
    ("entry", DERIVED),
    ("care_entry", DERIVED),
    ("encapsulated", DERIVED),
    ("link_type", RESPELLED),
    // A reference's `type`; on an `OBJECT_ID` it is the id's own class name.
    ("type_name", RESPELLED),
    ("is_local", DERIVED),
    ("kind", RESPELLED),
    ("id_type", RESPELLED),
    ("value_real", RESPELLED),
    ("magnitude_real", RESPELLED),
    ("numerator_real", RESPELLED),
    ("denominator_real", RESPELLED),
    ("accuracy_real", RESPELLED),
    ("root", PARTS),
    ("extension", PARTS),
    ("object_id", PARTS),
    ("creating_system_id", PARTS),
    ("version_tree_id", PARTS),
    ("is_branch", PARTS),
    ("rm_originator", PARTS),
    ("rm_name", PARTS),
    ("rm_entity", PARTS),
    ("domain_concept", PARTS),
    ("scheme", PARTS),
    ("rest", PARTS),
    // A byte string, which no `Scalar` carries; its algorithm is navigable.
    ("integrity_check", BYTES),
    ("accuracy_unknown", DERIVED),
    ("match_kind", RESPELLED),
    ("is_broader", DERIVED),
    ("is_equivalent", DERIVED),
    ("is_narrower", DERIVED),
];

/// The classes a macro's `impl $ty` block is expanded for. A macro that
/// defines an accessor and is missing here fails the scan rather than
/// hiding its classes from it.
const MACRO_TYPES: &[(&str, &[&str])] = &[
    (
        "temporal",
        &["DvDate", "DvTime", "DvDateTime", "DvDuration"],
    ),
    ("temporal_accuracy", &["DvDate", "DvTime", "DvDateTime"]),
    // The demographic actor classes, which no path navigates: a path stands
    // on a composition.
    ("actor", &[]),
];

/// Every `(class, accessor)` of a navigable class: a `pub fn` taking only
/// `&self`, in an inherent `impl` outside test code.
fn accessors(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("src is readable") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            // The Archetype Model is not navigated by path.
            if path.file_name().is_some_and(|n| n != "am") {
                accessors(&path, out);
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        let body = text.split("#[cfg(test)]").next().unwrap_or_default();
        let mut class: Option<String> = None;
        let mut in_macro: Option<String> = None;
        for line in body.lines() {
            if let Some(rest) = line.strip_prefix("macro_rules! ") {
                in_macro = Some(rest.trim_end_matches(" {").to_owned());
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("impl $ty {") {
                class = Some(format!("$ty:{}", in_macro.clone().unwrap_or_default()));
                continue;
            }
            if let (Some(c), Some(rest)) = (&class, trimmed.strip_prefix("pub fn "))
                && let Some(macro_name) = c.strip_prefix("$ty:")
                && let Some((name, args)) = rest.split_once('(')
                && (args.starts_with("&self)") || args.starts_with("self)"))
            {
                let types = MACRO_TYPES
                    .iter()
                    .find(|(m, _)| *m == macro_name)
                    .map_or_else(
                        || vec![format!("unmapped macro {macro_name}")],
                        |(_, t)| t.iter().map(|&s| s.to_owned()).collect(),
                    );
                for t in types {
                    out.push((t, name.to_owned()));
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("impl") {
                // `impl Foo {` or `impl<'a> Foo<'a> {`; a trait impl (`for`) is
                // not the class's own surface.
                let rest = rest
                    .split_once('>')
                    .map_or(rest, |(g, r)| if g.starts_with('<') { r } else { rest });
                class = (line.ends_with('{') && !line.contains(" for ")).then(|| {
                    rest.trim()
                        .split(['<', ' ', '{'])
                        .next()
                        .unwrap_or("")
                        .to_owned()
                });
            } else if line.starts_with('}') {
                class = None;
            } else if let (Some(c), Some(rest)) = (&class, line.strip_prefix("    pub fn "))
                && NAVIGABLE.contains(&c.as_str())
                && let Some((name, args)) = rest.split_once('(')
                && (args.starts_with("&self)") || args.starts_with("self)"))
            {
                out.push((c.clone(), name.to_owned()));
            }
        }
    }
}

#[test]
fn every_accessor_of_a_navigable_class_is_reached_by_a_path() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    // Production code only: a test fixture's JSON quoting `"scheme"` is not
    // an arm that answers it.
    let path_rs = std::fs::read_to_string(src.join("path.rs")).expect("path.rs");
    let navigation = path_rs.split("#[cfg(test)]").next().unwrap_or_default();
    let mut found = Vec::new();
    accessors(&src, &mut found);
    assert!(
        found.len() > 150,
        "the scan found only {} accessors; it has stopped reading the classes",
        found.len()
    );

    // A guard is only as wide as its input list: a class renamed or moved
    // into a trait impl would drop out of the scan silently.
    let empty: Vec<&str> = NAVIGABLE
        .iter()
        .copied()
        .filter(|class| !found.iter().any(|(c, _)| c == class))
        .collect();
    assert!(empty.is_empty(), "no accessors found for {empty:?}");

    let mut unreached = String::new();
    let mut allowed_and_seen = Vec::new();
    for (class, name) in &found {
        if navigation.contains(&format!("\"{name}\"")) {
            continue;
        }
        if NOT_NAVIGATED.iter().any(|(n, _)| n == name) {
            allowed_and_seen.push(name.as_str());
            continue;
        }
        let _ = writeln!(unreached, "  {class}::{name}");
    }
    assert!(
        unreached.is_empty(),
        "accessors no path reaches — add an arm to `Node::children` and a row to \
         `every_navigable_attribute_of_a_*_node_reaches_its_value`, or list the name in \
         NOT_NAVIGATED with the reason:\n{unreached}"
    );

    // An entry that outlived its reason hides the next accessor of that name.
    for (name, _) in NOT_NAVIGATED {
        assert!(
            !navigation.contains(&format!("\"{name}\"")),
            "`{name}` is now navigated; remove it from NOT_NAVIGATED"
        );
        assert!(
            allowed_and_seen.contains(name),
            "`{name}` is no longer an accessor of a navigable class; remove it from NOT_NAVIGATED"
        );
    }
}
