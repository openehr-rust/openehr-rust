//! What a small archetype can cost is bounded (`K15.34`, `A-200`).

use openehr::am::{
    Archetype, ArchetypeRepository, ArchetypeTerminology, RepositoryError, RepositoryOptions,
    Resolved, TermDefinition, convert_adl14, expand_template, flatten, parse_definition,
    validate_against_archetype,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;
use std::fmt::Write as _;

struct Empty;

impl ArchetypeRepository for Empty {
    fn resolve(&self, _: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        unreachable!("nothing here names another archetype")
    }
}

fn archetype(id: &str, definition: &str, codes: impl Iterator<Item = String>) -> Archetype {
    let terms = codes.map(|code| (code, TermDefinition::new("x", None).unwrap()));
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        ArchetypeTerminology::new("en", terms.collect()).unwrap(),
    )
    .unwrap()
}

/// `steps` nodes, each with `references` to the one before it.
fn doubling(steps: usize, references: usize) -> Archetype {
    let mut items = "CLUSTER[id2] occurrences matches {0..1}\n".to_owned();
    let mut next = 1000;
    for step in 0..steps {
        let mut inside = String::new();
        for _ in 0..references {
            let _ = writeln!(
                inside,
                "use_node CLUSTER[id{next}] occurrences matches {{0..1}} /items[id{}]",
                step + 2
            );
            next += 1;
        }
        let _ = writeln!(
            items,
            "CLUSTER[id{}] occurrences matches {{0..1}} matches {{ items matches {{ {inside} }} }}",
            step + 3
        );
    }
    archetype(
        "openEHR-EHR-CLUSTER.bounds.v1.0.0",
        &format!("CLUSTER[id1] matches {{ items matches {{ {items} }} }}"),
        (1..steps + 3).chain(1000..next).map(|n| format!("id{n}")),
    )
}

/// A child that excludes every node of `doubling` but the last, so that the
/// references to them are written out.
fn excluding(steps: usize) -> Archetype {
    let mut excluded = String::new();
    for n in 2..steps + 2 {
        let _ = writeln!(excluded, "CLUSTER[id{n}] occurrences matches {{0}}");
    }
    archetype(
        "openEHR-EHR-CLUSTER.bounds-child.v1.0.0",
        &format!("CLUSTER[id1.1] matches {{ /items matches {{ {excluded} }} }}"),
        std::iter::once("id1.1".to_owned()),
    )
    .specialising("openEHR-EHR-CLUSTER.bounds.v1".parse().unwrap())
}

#[test]
fn what_references_stand_for_is_bounded() {
    let expand = |steps, references| {
        expand_template(
            &doubling(steps, references),
            &Empty,
            RepositoryOptions::default(),
        )
        .map_err(|error| error.to_string())
    };
    let merge = |steps, references| {
        flatten(&excluding(steps), &doubling(steps, references)).map_err(|error| error.to_string())
    };
    assert!(expand(8, 2).is_ok() && merge(8, 2).is_ok());
    // The deepest node is 64 objects below the root, and then 65.
    assert!(expand(63, 1).is_ok());
    for (deep, steps) in [(expand(64, 1).err(), 64), (merge(70, 1).err(), 70)] {
        let deep = deep.unwrap();
        assert!(
            deep.contains("more than 64 objects deep"),
            "{steps}: {deep}"
        );
    }
    for large in [expand(40, 2).err(), merge(40, 2).err()] {
        let large = large.unwrap();
        assert!(large.contains("more than 100,000 objects"), "{large}");
    }
}

/// A node that refers to itself twice, under one code. A member may be either.
#[test]
fn trying_alternatives_within_alternatives_is_bounded() {
    let reference = "use_node CLUSTER[at0001] occurrences matches {0..*} /items[at0001]\n";
    let source = format!(
        "archetype (adl_version=1.4)\n    openEHR-EHR-CLUSTER.bounds.v1\nconcept\n    [at0000]\n\
         language\n    original_language = <[ISO_639-1::en]>\ndefinition\n\
         CLUSTER[at0000] matches {{ items cardinality matches {{0..*}} matches {{\n\
         CLUSTER[at0001] occurrences matches {{0..*}} matches {{\n\
         items cardinality matches {{0..*}} matches {{\n{reference}{reference}\
         ELEMENT[at0002] occurrences matches {{0..*}} matches {{ value matches {{ DV_COUNT }} }}\n\
         }} }} }} }}\n\
         ontology\n    term_definitions = <[\"en\"] = <items = <\n\
         [\"at0000\"] = <text = <\"a\"> description = <\"\">>\n\
         [\"at0001\"] = <text = <\"b\"> description = <\"\">>\n\
         [\"at0002\"] = <text = <\"c\"> description = <\"\">>>>>\n"
    );
    let archetype = convert_adl14(&source).unwrap().archetype;
    let check = |depth: usize, value: &str| {
        let mut item = format!(
            r#"{{"_type": "ELEMENT", "name": {{"value": "x"}}, "archetype_node_id": "at0002",
                "value": {value}}}"#
        );
        for _ in 0..depth {
            item = format!(
                r#"{{"_type": "CLUSTER", "name": {{"value": "x"}},
                    "archetype_node_id": "at0001", "items": [{item}]}}"#
            );
        }
        let record = format!(
            r#"{{"name": {{"value": "x"}}, "archetype_node_id": "at0000", "items": [{item}]}}"#
        );
        let record = serde_json::from_str::<Cluster>(&record).unwrap();
        validate_against_archetype(&archetype, record.as_node())
    };
    let count = r#"{"_type": "DV_COUNT", "magnitude": 1}"#;
    let text = r#"{"_type": "DV_TEXT", "value": "x"}"#;
    assert!(check(6, count).is_conformant());
    let wrong = check(6, text);
    assert!(!wrong.violations().is_empty() && wrong.unchecked().is_empty());
    // One way that fits is enough, and it is the first tried.
    assert!(check(40, count).is_conformant());
    // Two to the fortieth power of ways that do not: not all are tried, so it is
    // neither a pass nor a violation.
    let undecided = check(40, text);
    assert!(undecided.violations().is_empty() && !undecided.unchecked().is_empty());
}

/// A member that fits one sibling and may be another, whose codes are elsewhere,
/// leaves the other undecided and not missing.
#[test]
fn an_alternative_not_decided_is_not_missing() {
    let sibling = |count: &str, inside: &str| {
        format!(
            "ELEMENT[at0001] occurrences matches {{{count}}} matches {{ value matches {{ \
             DV_CODED_TEXT {inside} }} }}\n"
        )
    };
    let source = format!(
        "archetype (adl_version=1.4)\n    openEHR-EHR-CLUSTER.bounds.v1\nconcept\n    [at0000]\n\
         language\n    original_language = <[ISO_639-1::en]>\ndefinition\n\
         CLUSTER[at0000] matches {{ items cardinality matches {{0..*}} matches {{\n{}{}}} }}\n\
         ontology\n    term_definitions = <[\"en\"] = <items = <\n\
         [\"at0000\"] = <text = <\"a\"> description = <\"\">>\n\
         [\"at0001\"] = <text = <\"b\"> description = <\"\">>>>>\n\
         constraint_definitions = <[\"en\"] = <items = <\n\
         [\"ac0001\"] = <text = <\"c\"> description = <\"\">>>>>\n",
        sibling("0..1", ""),
        sibling("1..1", "matches { defining_code matches {[ac0001]} }"),
    );
    let archetype = convert_adl14(&source).unwrap().archetype;
    let record = serde_json::from_str::<Cluster>(
        r#"{"name": {"value": "x"}, "archetype_node_id": "at0000", "items": [
            {"_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0001",
             "value": {"_type": "DV_CODED_TEXT", "value": "x", "defining_code":
                {"terminology_id": {"value": "SNOMED-CT"}, "code_string": "1"}}}]}"#,
    )
    .unwrap();
    let report = validate_against_archetype(&archetype, record.as_node());
    assert_eq!(report.violations(), [], "{report:?}");
    assert!(!report.unchecked().is_empty());
}
