//! What a small archetype can cost is bounded (`K15.34`, `A-200`).

use openehr::am::{
    Archetype, ArchetypeRepository, ArchetypeTerminology, OperationalTemplate, RepositoryError,
    RepositoryOptions, Resolved, TermDefinition, convert_adl14, expand_template, flatten,
    parse_definition, validate_against_archetype,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;
use std::fmt::Write as _;

/// Has the one archetype, if any.
struct Repository(Option<Archetype>);

impl ArchetypeRepository for Repository {
    fn resolve(&self, _: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        let archetype = self.0.clone().expect("another archetype is named");
        Ok(Resolved::without_provenance(archetype))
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

/// `steps` nodes, each with `references` to the one before it, inside one more
/// object when `wrapped`.
fn doubling(steps: usize, references: usize, wrapped: bool) -> Archetype {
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
        if wrapped {
            inside = format!("CLUSTER[id{next}] matches {{ items matches {{ {inside} }} }}");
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

fn expand(steps: usize, references: usize) -> Result<OperationalTemplate, String> {
    expand_template(
        &doubling(steps, references, false),
        &Repository(None),
        RepositoryOptions::default(),
    )
    .map_err(|error| error.to_string())
}

fn merge(steps: usize, references: usize, wrapped: bool) -> Result<Archetype, String> {
    flatten(&excluding(steps), &doubling(steps, references, wrapped))
        .map_err(|error| error.to_string())
}

#[test]
fn how_deep_references_are_written_out_is_bounded() {
    let deep = |result: Result<(), String>| result.unwrap_err().contains("64 objects deep");
    // The deepest node is 64 objects below the root, and then 65.
    assert!(expand(63, 1).is_ok());
    assert!(deep(expand(64, 1).map(drop)));
    // Merging counts from the reference that is written out.
    for (steps, wrapped) in [(65, false), (33, true)] {
        assert!(merge(steps, 1, wrapped).is_ok(), "{steps}");
        assert!(deep(merge(steps + 1, 1, wrapped).map(drop)), "{steps}");
    }
}

/// The steps are few enough that this ends even without a bound.
#[test]
fn how_much_references_stand_for_is_bounded() {
    assert!(expand(8, 2).is_ok() && merge(8, 2, false).is_ok());
    for large in [expand(17, 2).err(), merge(17, 2, false).err()] {
        let large = large.unwrap();
        assert!(large.contains("more than 100,000 objects"), "{large}");
    }
}

/// An archetype that fills a slot inside another object is written out below it.
#[test]
fn a_filler_is_as_deep_as_the_slot_it_fills_and_what_it_holds() {
    let host = archetype(
        "openEHR-EHR-CLUSTER.host.v1.0.0",
        "CLUSTER[id1] matches { items matches { CLUSTER[id2] matches { items matches {
            use_archetype CLUSTER[id3, openEHR-EHR-CLUSTER.filler.v1] } } } }",
        (1..4).map(|n| format!("id{n}")),
    );
    let expand = |levels: usize| {
        let mut inside = String::new();
        for n in 0..levels {
            inside = format!(
                "CLUSTER[id{}] matches {{ items matches {{ {inside} }} }}",
                n + 2
            )
            .replace(" matches { items matches {  } }", "");
        }
        let filler = archetype(
            "openEHR-EHR-CLUSTER.filler.v1.0.0",
            &format!("CLUSTER[id1] matches {{ items matches {{ {inside} }} }}"),
            (1..levels + 2).map(|n| format!("id{n}")),
        );
        let options = RepositoryOptions::default().allow_unestablished_provenance();
        expand_template(&host, &Repository(Some(filler)), options)
    };
    let written = expand(1).unwrap();
    let json = serde_json::to_string(written.archetype().definition()).unwrap();
    assert!(json.contains("openEHR-EHR-CLUSTER.filler.v1.0.0"), "{json}");
    assert_eq!(json.matches(r#""node_id":"id2""#).count(), 2, "{json}");
    // The slot is the second object below the root.
    assert!(expand(62).is_ok());
    let error = expand(63).unwrap_err().to_string();
    assert!(error.contains("64 objects deep"), "{error}");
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
    assert!(check(18, count).is_conformant());
    // More ways that do not than are tried, so it is neither a pass nor a violation.
    // Few enough that this ends even without a bound.
    let undecided = check(18, text);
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
