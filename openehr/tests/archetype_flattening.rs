//! A specialised archetype merged with its parent (`K15.11`, `K15.13`).

use openehr::am::{
    Archetype, CAttribute, CComplexObject, CObject, FlattenError, RmOverlay, flatten,
    parse_definition, parse_terminology, validate_against_archetype,
};
use openehr::path::Pathable as _;
use openehr::rm::data_structures::Cluster;

const PARENT: &str = "openEHR-EHR-CLUSTER.x.v1.0.0";
const CHILD: &str = "openEHR-EHR-CLUSTER.x-y.v1.0.0";

/// Every code `text` names, at one level of specialisation.
fn codes(text: &str, depth: usize) -> Vec<String> {
    let mut found: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter(|word| {
            let number = word
                .strip_prefix("id")
                .or_else(|| word.strip_prefix("at"))
                .or_else(|| word.strip_prefix("ac"));
            number.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
                && word.matches('.').count() == depth
        })
        .map(str::to_owned)
        .collect();
    found.sort();
    found.dedup();
    found
}

fn terms(codes: &[String]) -> String {
    codes
        .iter()
        .map(|code| format!(r#"["{code}"] = <text = <"{code}">>"#))
        .collect::<Vec<_>>()
        .concat()
}

/// An archetype that defines every code it names at its own level. `more` is
/// what follows `term_definitions`.
fn build(id: &str, definition: &str, more: &str) -> Archetype {
    let depth = id.matches('-').count() - 2;
    let terms = terms(&codes(&format!("{definition} {more}"), depth));
    let terminology = format!(r#"term_definitions = <["en"] = <{terms}>> {more}"#);
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&terminology, "en").unwrap(),
    )
    .unwrap()
}

fn child(definition: &str, more: &str) -> Archetype {
    build(CHILD, definition, more).specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap())
}

fn error(error: FlattenError) -> String {
    match error {
        FlattenError::Invalid { rule, path } => format!("{rule} {path}"),
        FlattenError::Unsupported { path, .. } => format!("unsupported {path}"),
        FlattenError::NotItsParent { reason } => reason.to_owned(),
        other => other.to_string(),
    }
}

fn merged(parent: &str, changes: &str) -> Result<CComplexObject, String> {
    flatten(&child(changes, ""), &build(PARENT, parent, ""))
        .map(|flat| flat.definition().clone())
        .map_err(error)
}

/// Merges `changes` to the items of a cluster, and compares the whole result.
#[track_caller]
fn items(parent: &str, changes: &str, expected: &str) {
    let result = merged(
        &format!("CLUSTER[id1] matches {{ items matches {{ {parent} }} }}"),
        &format!("CLUSTER[id1.1] matches {{ /items matches {{ {changes} }} }}"),
    );
    let expected = format!("CLUSTER[id1.1] matches {{ items matches {{ {expected} }} }}");
    assert_eq!(result, Ok(parse_definition(&expected).unwrap()));
}

/// The error for the same.
fn refused(parent: &str, changes: &str) -> String {
    merged(
        &format!("CLUSTER[id1] matches {{ items matches {{ {parent} }} }}"),
        &format!("CLUSTER[id1.1] matches {{ /items matches {{ {changes} }} }}"),
    )
    .unwrap_err()
}

/// The value of one element, merged and compared.
#[track_caller]
fn value(parent: &str, changes: &str, expected: &str) {
    items(
        &format!("ELEMENT[id2] matches {{ value matches {{ {parent} }} }}"),
        &format!("ELEMENT[id2] matches {{ value matches {{ {changes} }} }}"),
        &format!("ELEMENT[id2] matches {{ value matches {{ {expected} }} }}"),
    );
}

fn value_refused(parent: &str, changes: &str) -> String {
    refused(
        &format!("ELEMENT[id2] matches {{ value matches {{ {parent} }} }}"),
        &format!("ELEMENT[id2] matches {{ value matches {{ {changes} }} }}"),
    )
}

#[test]
fn what_is_not_changed_is_inherited_and_what_is_added_goes_last() {
    items(
        "ELEMENT[id2] occurrences matches {0..1} matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id3]",
        "ELEMENT[id0.1] ELEMENT[id2] occurrences matches {1} matches {
             name matches { DV_TEXT[id0.2] } }",
        "ELEMENT[id2] occurrences matches {1} matches {
             value matches { DV_TEXT[id5] } name matches { DV_TEXT[id0.2] } }
         ELEMENT[id3] ELEMENT[id0.1]",
    );
    // A list may hold a class the parent did not name.
    items(
        "ELEMENT[id2]",
        "CLUSTER[id0.1]",
        "ELEMENT[id2] CLUSTER[id0.1]",
    );
}

#[test]
fn a_node_that_occurs_once_is_replaced_and_one_that_repeats_stays() {
    let once = "ELEMENT[id2] occurrences matches {0..1} ELEMENT[id3]";
    items(
        once,
        "ELEMENT[id2.1] matches { value matches { DV_TEXT[id0.1] } }",
        "ELEMENT[id2.1] occurrences matches {0..1} matches { value matches { DV_TEXT[id0.1] } }
         ELEMENT[id3]",
    );
    let many = "ELEMENT[id2] matches { value matches { DV_TEXT[id5] } } ELEMENT[id3]";
    // Each is a copy of the whole node, and the original comes after them.
    items(
        many,
        "ELEMENT[id2.1] ELEMENT[id2.2] occurrences matches {0..1}",
        "ELEMENT[id2.1] matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id2.2] occurrences matches {0..1} matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id2] matches { value matches { DV_TEXT[id5] } } ELEMENT[id3]",
    );
    // The one redefinition of it, once at most, replaces it.
    items(
        many,
        "ELEMENT[id2.1] occurrences matches {0..1}",
        "ELEMENT[id2.1] occurrences matches {0..1} matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id3]",
    );
    // What the parent required is still required.
    items(
        "ELEMENT[id2] occurrences matches {1..*}",
        "ELEMENT[id2.1] occurrences matches {0..1}",
        "ELEMENT[id2.1] occurrences matches {1}",
    );
    // The original may be changed beside its redefinitions.
    items(
        many,
        "ELEMENT[id2.1] ELEMENT[id2] matches { name matches { DV_TEXT[id0.1] } }",
        "ELEMENT[id2.1] matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id2] matches { value matches { DV_TEXT[id5] } name matches { DV_TEXT[id0.1] } }
         ELEMENT[id3]",
    );
}

#[test]
fn an_excluded_node_is_kept_with_nothing_below_it() {
    let many = "ELEMENT[id2] matches { value matches { DV_TEXT[id5] } } ELEMENT[id3]";
    items(
        many,
        "ELEMENT[id2] occurrences matches {0}",
        "ELEMENT[id2] occurrences matches {0} ELEMENT[id3]",
    );
    items(
        many,
        "ELEMENT[id2.1] ELEMENT[id2] occurrences matches {0}",
        "ELEMENT[id2.1] matches { value matches { DV_TEXT[id5] } }
         ELEMENT[id2] occurrences matches {0} ELEMENT[id3]",
    );
    assert_eq!(
        refused(many, "ELEMENT[id2.1] occurrences matches {0}"),
        "VSONPI /items[id2]"
    );
    assert_eq!(
        refused(many, "ELEMENT[id0.1] occurrences matches {0}"),
        "VSONPO /items[id0.1]"
    );
    assert_eq!(
        refused(
            "CLUSTER[id2]",
            "allow_archetype CLUSTER[id2] occurrences matches {0}"
        ),
        "VSONPT /items[id2]"
    );
    items(
        "allow_archetype CLUSTER[id2]",
        "allow_archetype CLUSTER[id2] occurrences matches {0}",
        "allow_archetype CLUSTER[id2] occurrences matches {0}",
    );
    // One the parent requires cannot be excluded, nor one it excluded changed.
    assert_eq!(
        refused(
            "ELEMENT[id2] occurrences matches {1..*}",
            "ELEMENT[id2] occurrences matches {0}"
        ),
        "VSONCO /items[id2]"
    );
    assert_eq!(
        refused("ELEMENT[id2] occurrences matches {0}", "ELEMENT[id2.1]"),
        "VSONCO /items[id2]"
    );
}

#[test]
fn a_count_only_narrows() {
    let refusal = |parent: &str, stated: &str| {
        refused(
            &format!("ELEMENT[id2] occurrences matches {{{parent}}}"),
            &format!("ELEMENT[id2] occurrences matches {{{stated}}}"),
        )
    };
    assert_eq!(refusal("0..1", "0..2"), "VSONCO /items[id2]");
    assert_eq!(refusal("1", "0..1"), "VSONCO /items[id2]");
    assert_eq!(refusal("2..3", "4..*"), "VSONCO /items[id2]");
    // Where a node repeats it is enough that the two overlap. Both then hold.
    items(
        "ELEMENT[id2] occurrences matches {1..3}",
        "ELEMENT[id2] occurrences matches {2..*}",
        "ELEMENT[id2] occurrences matches {2..3}",
    );
    // A primitive has a count only where the source writes one (`A-197`).
    let holding = |count: &str, allowed: &str| {
        format!(
            "ELEMENT[id2] matches {{ value matches {{ DV_TEXT[id3] matches {{
            value matches {{ String[id4]{count} matches {{{allowed}}} }} }} }} }}"
        )
    };
    let stated = " occurrences matches {1}";
    items(
        &holding("", r#""a", "b""#),
        &holding(stated, r#""a""#),
        &holding(stated, r#""a""#),
    );
    items(
        &holding(stated, r#""a", "b""#),
        &holding("", r#""a""#),
        &holding(stated, r#""a""#),
    );
    // Several share the parent's count.
    let three = "ELEMENT[id2] occurrences matches {1..3}";
    let two = |a: &str, b: &str| {
        format!(
            "ELEMENT[id2.1] occurrences matches {{{a}}} ELEMENT[id2.2] occurrences matches {{{b}}}"
        )
    };
    assert_eq!(refused(three, &two("2..*", "2..*")), "VSONCO /items[id2]");
    items(three, &two("2", "1"), &format!("{} {three}", two("2", "1")));
    let one = "ELEMENT[id2] occurrences matches {0..1}";
    assert_eq!(refused(one, &two("0..1", "0..2")), "VSONCO /items[id2]");
    // The most the largest count could be: no `u32` holds the least of the two.
    let most = u32::MAX.to_string();
    let any = "ELEMENT[id2]";
    let too_many = two(&format!("{most}..*"), &format!("{most}..*"));
    assert_eq!(refused(any, &too_many), "VSONCO /items[id2]");
}

#[test]
fn a_count_not_stated_is_the_containers() {
    let container = |most: u8| {
        merged(
            &format!(
                "CLUSTER[id1] matches {{ items cardinality matches {{0..{most}}} matches {{ ELEMENT[id2] }} }}"
            ),
            "CLUSTER[id1.1] matches { /items matches { ELEMENT[id2.1] } }",
        )
        .map(|merged| merged.attributes()[0].children().len())
    };
    // With room for one, the new node replaces the old.
    assert_eq!(container(1), Ok(1));
    assert_eq!(container(2), Ok(2));
    assert_eq!(
        refused(
            "ELEMENT[id2] occurrences matches {2..*}",
            "ELEMENT[id2.1] occurrences matches {0..1}"
        ),
        "VSONCO /items[id2]"
    );
}

/// One built in memory may have what no parser gives (`K15.4`).
#[test]
fn an_archetype_built_in_memory_is_refused_rather_than_guessed_at() {
    let element =
        || CObject::Complex(CComplexObject::new("ELEMENT", None, None, Vec::new()).unwrap());
    let with = |id: &str, attributes: Vec<CAttribute>| {
        let definition =
            CComplexObject::new("CLUSTER", Some(id.to_owned()), None, attributes).unwrap();
        let (name, root) = if id == "id1" {
            (PARENT, "id1")
        } else {
            (CHILD, "id1.1")
        };
        let terms = format!(r#"term_definitions = <["en"] = <["{root}"] = <text = <"a">>>>"#);
        let archetype = Archetype::new(
            name.parse().unwrap(),
            definition,
            parse_terminology(&terms, "en").unwrap(),
        )
        .unwrap();
        if id == "id1" {
            archetype
        } else {
            archetype.specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap())
        }
    };
    let items = |children| CAttribute::multiple("items", None, children).unwrap();
    let refusal = |of_parent: Vec<CAttribute>, of_child: Vec<CAttribute>| {
        flatten(&with("id1.1", of_child), &with("id1", of_parent))
            .map_err(error)
            .unwrap_err()
    };
    // A node with no code: one stated, one added, and one a path goes through.
    assert_eq!(
        refusal(vec![items(vec![])], vec![items(vec![element()])]),
        "unsupported /items"
    );
    assert_eq!(
        refusal(vec![], vec![items(vec![element()])]),
        "unsupported /items"
    );
    let through = |path: &str| {
        CAttribute::single("name", None, Vec::new())
            .unwrap()
            .with_differential_path(path)
            .unwrap()
    };
    assert_eq!(
        refusal(vec![items(vec![element()])], vec![through("/items")]),
        "VDIFP /items"
    );
    for path in ["/items[id2", "/[id2]", "/items[two]"] {
        assert_eq!(refusal(vec![], vec![through(path)]), "VDIFP /", "{path}");
    }

    let parent = with("id1", vec![])
        .with_rm_overlay(serde_json::from_str::<RmOverlay>(r#"{"rm_visibility": {}}"#).unwrap());
    assert_eq!(
        flatten(&with("id1.1", vec![]), &parent)
            .map_err(error)
            .unwrap_err(),
        "unsupported /"
    );
}

#[test]
fn a_shared_count_that_cannot_be_stated_is_refused() {
    let two = "ELEMENT[id2.1] occurrences matches {0..1} ELEMENT[id2.2] occurrences matches {0..1}";
    let closed = format!("{two} ELEMENT[id2] occurrences matches {{0}}");
    assert_eq!(
        refused("ELEMENT[id2] occurrences matches {1..*}", &closed),
        "unsupported /items[id2]"
    );
    assert_eq!(
        refused("ELEMENT[id2] occurrences matches {3..*}", &closed),
        "VSONCO /items[id2]"
    );
    assert_eq!(
        refused(
            "ELEMENT[id2]",
            &format!("{two} ELEMENT[id2] occurrences matches {{0..2}}")
        ),
        "unsupported /items[id2]"
    );
    // Nodes of the parent's own kind may make up the count.
    items(
        "ELEMENT[id2] occurrences matches {3..*}",
        two,
        &format!("{two} ELEMENT[id2] occurrences matches {{3..*}}"),
    );
    // Together they keep the count they share, so it need not be stated.
    items(
        "ELEMENT[id2] occurrences matches {1..2}",
        "ELEMENT[id2.1] occurrences matches {1} ELEMENT[id2.2] occurrences matches {0..1}
         ELEMENT[id2] occurrences matches {0}",
        "ELEMENT[id2.1] occurrences matches {1} ELEMENT[id2.2] occurrences matches {0..1}
         ELEMENT[id2] occurrences matches {0}",
    );
}

#[test]
fn markers_order_the_merged_nodes() {
    let parent = "ELEMENT[id2] occurrences matches {0..1} ELEMENT[id3] ELEMENT[id4]";
    let two = "ELEMENT[id2] occurrences matches {0..1}";
    items(
        parent,
        "after [id2] ELEMENT[id0.1] ELEMENT[id0.2] before [id2] ELEMENT[id0.3]",
        &format!("ELEMENT[id0.3] {two} ELEMENT[id0.1] ELEMENT[id0.2] ELEMENT[id3] ELEMENT[id4]"),
    );
    // A redefined node moves too, and can be the anchor.
    items(
        parent,
        "after [id4] ELEMENT[id2.1]",
        "ELEMENT[id3] ELEMENT[id4] ELEMENT[id2.1] occurrences matches {0..1}",
    );
    items(
        parent,
        "ELEMENT[id3.1] ELEMENT[id3.2] before [id3] ELEMENT[id0.1] after [id3] ELEMENT[id0.2]",
        &format!(
            "{two} ELEMENT[id0.1] ELEMENT[id3.1] ELEMENT[id3.2] ELEMENT[id3] ELEMENT[id0.2] ELEMENT[id4]"
        ),
    );
    assert_eq!(refused(parent, "after [id9] ELEMENT[id0.1]"), "VSSM /items");
    // Below an added node there is no parent's node to stand beside.
    assert_eq!(
        refused(
            parent,
            "CLUSTER[id0.1] matches { items matches { after [id2] ELEMENT[id0.2] } }"
        ),
        "VSSM /items[id0.1]/items[id0.2]"
    );
}

#[test]
fn an_attribute_only_narrows() {
    let refusal = |parent: &str, changes: &str| {
        merged(
            &format!("CLUSTER[id1] matches {{ items {parent} matches {{ ELEMENT[id2] }} }}"),
            &format!("CLUSTER[id1.1] matches {{ /items {changes} }}"),
        )
        .unwrap_err()
    };
    assert_eq!(
        refusal("existence matches {1}", "existence matches {0..1}"),
        "VSANCE /items"
    );
    assert_eq!(
        refusal("cardinality matches {1..3}", "cardinality matches {1..4}"),
        "VSANCC /items"
    );
    assert_eq!(
        merged(
            "CLUSTER[id1] matches { items existence matches {0..1} cardinality matches {0..5}
                 matches { ELEMENT[id2] } }",
            "CLUSTER[id1.1] matches { /items existence matches {1} cardinality matches {1..3} }",
        ),
        Ok(parse_definition(
            "CLUSTER[id1.1] matches { items existence matches {1} cardinality matches {1..3}
                 matches { ELEMENT[id2] } }"
        )
        .unwrap())
    );
    // An excluded attribute keeps nothing under it.
    let gone = merged(
        "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }",
        "CLUSTER[id1.1] matches { /items existence matches {0} }",
    )
    .unwrap();
    assert!(gone.attributes()[0].children().is_empty());
    assert_eq!(
        gone.attributes()[0].existence().unwrap().to_string(),
        "0..0"
    );
    // `value` holds one value, whatever the child calls it.
    assert_eq!(
        refused(
            "ELEMENT[id2] matches { value matches { DV_TEXT[id5] } }",
            "ELEMENT[id2] matches { value cardinality matches {0..2} matches { DV_TEXT[id5] } }"
        ),
        "VSAM /items[id2]/value"
    );
    // Each count is allowed alone, and the container has no room for all.
    let full = merged(
        "CLUSTER[id1] matches { items cardinality matches {0..2} matches {
             ELEMENT[id2] occurrences matches {1} ELEMENT[id3] occurrences matches {0..1} } }",
        "CLUSTER[id1.1] matches { /items matches {
             ELEMENT[id3] occurrences matches {1} ELEMENT[id0.1] occurrences matches {1} } }",
    );
    assert!(
        full.unwrap_err()
            .starts_with("the merged archetype is not valid")
    );
}

#[test]
fn a_path_reaches_the_node_it_names() {
    let parent = "CLUSTER[id1] matches { items matches {
        CLUSTER[id2] occurrences matches {0..1} matches { items matches {
            ELEMENT[id3] matches { value matches { DV_TEXT[id4] } } } } } }";
    let expected = |cluster: &str, element: &str, rest: &str| {
        Ok(parse_definition(&format!(
            "CLUSTER[id1.1] matches {{ items matches {{
                CLUSTER[{cluster}] occurrences matches {{0..1}} matches {{ items matches {{
                    {element} matches {{ value matches {{ DV_TEXT[id4] }} {rest} }} }} }} }} }}"
        ))
        .unwrap())
    };
    let name = "name matches { DV_TEXT[id0.1] }";
    // Without a code a step means the only node there, or that one redefined.
    for path in ["/items[id2]/items[id3]", "/items/items", "items[id2]/items"] {
        let change = format!("CLUSTER[id1.1] matches {{ /{path}/{name} }}").replace("//", "/");
        assert_eq!(
            merged(parent, &change),
            expected("id2", "ELEMENT[id3]", name)
        );
    }
    assert_eq!(
        merged(
            parent,
            &format!(
                "CLUSTER[id1.1] matches {{ /items matches {{ CLUSTER[id2.1] }} /items/items/{name} }}"
            )
        ),
        expected("id2.1", "ELEMENT[id3]", name)
    );
    // Two paths through one node, one of which redefines it on the way.
    assert_eq!(
        merged(
            parent,
            &format!(
                "CLUSTER[id1.1] matches {{ /items[id2.1]/items[id3]/{name}
                     /items[id2.1]/items[id3]/value existence matches {{1}} }}"
            )
        ),
        Ok(parse_definition(&format!(
            "CLUSTER[id1.1] matches {{ items matches {{
                CLUSTER[id2.1] occurrences matches {{0..1}} matches {{ items matches {{
                    ELEMENT[id3] matches {{ value existence matches {{1}} matches {{ DV_TEXT[id4] }}
                        {name} }} }} }} }} }}"
        ))
        .unwrap())
    );
}

#[test]
fn a_path_to_nothing_is_refused() {
    let parent = "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] matches { value matches { DV_TEXT[id4] } } ELEMENT[id3] } }";
    let refusal = |change: &str| {
        merged(parent, &format!("CLUSTER[id1.1] matches {{ {change} }}")).unwrap_err()
    };
    let name = "name matches { DV_TEXT[id0.1] }";
    assert_eq!(refusal(&format!("/items[id9]/{name}")), "VDIFP /items[id9]");
    // Two nodes, and no code to choose by.
    assert_eq!(refusal(&format!("/items/{name}")), "VDIFP /items");
    assert_eq!(refusal(&format!("/links[id2]/{name}")), "VDIFP /links");
    assert_eq!(
        refusal("/items[id3]/value[id4]/value matches {/a/}"),
        "VDIFP /items[id3]/value"
    );
    // A path cannot go through a node this archetype adds.
    assert_eq!(
        refusal(&format!(
            "/items matches {{ ELEMENT[id0.2] }} /items[id0.2]/{name}"
        )),
        "VDIFP /items[id0.2]"
    );
    assert_eq!(
        refusal(&format!(
            "links matches {{ ELEMENT[id0.2] }} /links[id0.2]/{name}"
        )),
        "VDIFP /links"
    );
    assert_eq!(
        refusal("/items[id2]/value[id4]/value[id9]/value matches {/a/}"),
        "VDIFP /items[id2]/value[id4]/value"
    );
    // One attribute stated twice, by a path and without.
    assert_eq!(
        refusal("/items matches { ELEMENT[id2] } items matches { ELEMENT[id3] }"),
        "VOKU /items"
    );
    assert_eq!(
        refusal("/items matches { ELEMENT[id0.1] ELEMENT[id0.1] }"),
        "VCOSU /items[id0.1]"
    );
    assert_eq!(
        refusal("/items matches { CLUSTER[id0.1] matches { /items matches { ELEMENT[id0.2] } } }"),
        "VDIFP /items[id0.1]/items"
    );
}

#[test]
fn an_added_node_has_a_code_of_its_own() {
    let parent = "ELEMENT[id2] CLUSTER[id3]";
    assert_eq!(refused(parent, "ELEMENT[id9]"), "VSONIN /items[id9]");
    assert_eq!(refused(parent, "ELEMENT[id9.1]"), "VSONIN /items[id9.1]");
    // Nor may a code of the parent appear where the parent has it not.
    assert_eq!(
        refused(
            parent,
            "CLUSTER[id3] matches { items matches { ELEMENT[id2.1] } }"
        ),
        "VSONIN /items[id3]/items[id2.1]"
    );
}

#[test]
fn a_class_may_become_one_that_inherits_from_it() {
    value("DATA_VALUE[id5]", "DV_TEXT[id5]", "DV_TEXT[id5]");
    value(
        "DV_TEXT[id5]",
        "DV_CODED_TEXT[id5.1]",
        "DV_CODED_TEXT[id5.1]",
    );
    value(
        "DV_INTERVAL<DV_ORDERED>[id5]",
        "DV_INTERVAL<DV_COUNT>[id5]",
        "DV_INTERVAL<DV_COUNT>[id5]",
    );
    let at = "/items[id2]/value[id5]";
    assert_eq!(
        value_refused("DV_TEXT[id5]", "DV_COUNT[id5.1]"),
        format!("VSONCT {at}")
    );
    assert_eq!(
        value_refused("DV_CODED_TEXT[id5]", "DV_TEXT[id5]"),
        format!("VSONCT {at}")
    );
    assert_eq!(
        value_refused(
            "DV_INTERVAL<DV_COUNT>[id5]",
            "DV_INTERVAL<DV_QUANTITY>[id5]"
        ),
        format!("VSONCT {at}")
    );
    assert_eq!(
        value_refused("DV_INTERVAL<DV_COUNT>[id5]", "DV_INTERVAL[id5]"),
        format!("VSONCT {at}")
    );
    // Whether one class of another model inherits from another is not known.
    assert_eq!(
        value_refused("MY_TEXT[id5]", "DV_TEXT[id5]"),
        format!("unsupported {at}")
    );
    assert_eq!(
        value_refused("DV_TEXT[id5]", "MY_TEXT[id5]"),
        format!("unsupported {at}")
    );
    value("MY_TEXT[id5]", "MY_TEXT[id5]", "MY_TEXT[id5]");
}

#[test]
fn an_added_choice_is_one_the_parent_allows() {
    value(
        "DV_TEXT[id5]",
        "DV_CODED_TEXT[id0.1]",
        "DV_TEXT[id5] DV_CODED_TEXT[id0.1]",
    );
    let at = "/items[id2]/value[id0.1]";
    assert_eq!(
        value_refused("DV_TEXT[id5]", "DV_COUNT[id0.1]"),
        format!("VSONCT {at}")
    );
    assert_eq!(
        value_refused(
            "DV_TEXT[id5] DV_COUNT[id6] occurrences matches {0}",
            "DV_COUNT[id0.1]"
        ),
        format!("VSONCT {at}")
    );
    // Several choices may replace one.
    value(
        "DATA_VALUE[id5]",
        "DV_TEXT[id5.1] DV_COUNT[id5.2]",
        "DV_TEXT[id5.1] DV_COUNT[id5.2]",
    );
    value(
        "DATA_VALUE[id5]",
        "DV_TEXT[id5.1] DATA_VALUE[id5]",
        "DV_TEXT[id5.1] DATA_VALUE[id5]",
    );
}

#[test]
fn a_node_keeps_its_kind_unless_it_said_nothing() {
    let slot = "allow_archetype CLUSTER[id2.1] occurrences matches {0..1}";
    items("CLUSTER[id2]", slot, slot);
    let full = "CLUSTER[id2] occurrences matches {0..1} matches { items matches { ELEMENT[id3] } }";
    assert_eq!(refused(full, slot), "VSONT /items[id2]");
    assert_eq!(
        refused("allow_archetype CLUSTER[id2]", "CLUSTER[id2.1]"),
        "VSONT /items[id2]"
    );
    assert_eq!(
        refused(
            "allow_archetype CLUSTER[id2]",
            "allow_archetype CLUSTER[id2] CLUSTER[id2.1]"
        ),
        "VSONT /items[id2]"
    );
    let named = "/items[id2]/items matches { ELEMENT[id0.1] }";
    assert_eq!(
        merged(
            "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] } }",
            &format!("CLUSTER[id1.1] matches {{ {named} }}")
        ),
        Err("VDIFP /items[id2]".to_owned())
    );
    assert_eq!(
        value_refused("DV_TEXT[id5]", "\"b\""),
        "VSONT /items[id2]/value[Primitive_node_id]"
    );
}

#[test]
fn a_reference_to_a_node_is_kept_or_written_out() {
    let parent =
        "CLUSTER[id2] occurrences matches {0..1} matches { items matches { ELEMENT[id3] } }
                  use_node CLUSTER[id4] /items[id2]";
    let target =
        "CLUSTER[id2] occurrences matches {0..1} matches { items matches { ELEMENT[id3] } }";
    items(
        parent,
        "use_node CLUSTER[id4] occurrences matches {1} /items[id2]",
        &format!("{target} use_node CLUSTER[id4] occurrences matches {{1}} /items[id2]"),
    );
    // Its own count holds where it states one.
    let twice = |count: &str| {
        format!("{target} use_node CLUSTER[id4] occurrences matches {{{count}}} /items[id2]")
    };
    items(
        &twice("0..2"),
        "use_node CLUSTER[id4] occurrences matches {2} /items[id2]",
        &twice("2"),
    );
    // Its count is the target's, so this one is replaced.
    let written_out = |name: &str| {
        format!(
            "{target} CLUSTER[{name}] occurrences matches {{0..1}} matches {{ items matches {{
                 ELEMENT[id3] ELEMENT[id0.1] }} }}"
        )
    };
    let add = "matches { items matches { ELEMENT[id0.1] } }";
    items(
        parent,
        &format!("CLUSTER[id4.1] {add}"),
        &written_out("id4.1"),
    );
    assert_eq!(
        merged(
            &format!("CLUSTER[id1] matches {{ items matches {{ {parent} }} }}"),
            "CLUSTER[id1.1] matches { /items[id4]/items matches { ELEMENT[id0.1] } }"
        ),
        Ok(parse_definition(&format!(
            "CLUSTER[id1.1] matches {{ items matches {{ {} }} }}",
            written_out("id4")
        ))
        .unwrap())
    );
    assert_eq!(
        refused(
            &format!("{parent} CLUSTER[id5]"),
            "use_node CLUSTER[id4] /items[id5]"
        ),
        "unsupported /items[id4]"
    );
    assert_eq!(
        refused(parent, "use_node CLUSTER[id4] /items[id4]"),
        "unsupported /items[id4]"
    );
    assert_eq!(
        refused(
            "allow_archetype CLUSTER[id2] use_node CLUSTER[id4] /items[id2]",
            &format!("CLUSTER[id4] {add}")
        ),
        "unsupported /items[id2]"
    );
    // A reference may leave out a code where there is one node, and only there.
    let nested = "CLUSTER[id2] matches { items matches { ELEMENT[id3] } }";
    let reference = "use_node ELEMENT[id4] /items[id2]/items";
    items(
        &format!("{nested} {reference}"),
        "ELEMENT[id0.1]",
        &format!("{nested} {reference} ELEMENT[id0.1]"),
    );
    assert_eq!(
        refused(
            &format!("{nested} {reference}"),
            "CLUSTER[id2] matches { items matches { ELEMENT[id0.1] } }"
        ),
        "unsupported /items[id2]/items"
    );
    // The only replacement inherits the reference.
    items(
        parent,
        "CLUSTER[id2.1]",
        &format!(
            "{} use_node CLUSTER[id4] /items[id2.1]",
            target.replace("id2", "id2.1")
        ),
    );
    assert_eq!(
        refused(parent, "CLUSTER[id2.1] CLUSTER[id2.2]"),
        "unsupported /items[id2]"
    );
}

#[test]
fn a_restated_proxy_with_deeper_edits_is_written_out() {
    let target =
        "CLUSTER[id2] occurrences matches {0..1} matches { items matches { ELEMENT[id3] } }";
    let parent = format!("{target} use_node CLUSTER[id4] /items[id2]");
    assert_eq!(
        merged(
            &format!("CLUSTER[id1] matches {{ items matches {{ {parent} }} }}"),
            "CLUSTER[id1.1] matches {
                /items matches { use_node CLUSTER[id4] /items[id2] }
                /items[id4]/items matches { ELEMENT[id0.1] }
            }"
        ),
        Ok(parse_definition(&format!(
            "CLUSTER[id1.1] matches {{ items matches {{ {target} CLUSTER[id4] occurrences matches {{0..1}} matches {{ items matches {{ ELEMENT[id3] ELEMENT[id0.1] }} }} }} }}"
        ))
        .unwrap())
    );
    // Restating a wider proxy class with deeper edits keeps the target's narrower class;
    // narrowing to an incompatible subclass of the proxy is VSONCT.
    let typed_parent =
        "CLUSTER[id1] matches { items cardinality matches {0..3; unordered} matches {
        ELEMENT[id2] matches { value matches { DV_TEXT[id3] } }
        use_node ITEM[id4] /items[id2] } }";
    assert_eq!(
        merged(
            typed_parent,
            "CLUSTER[id1.1] matches {
                /items matches { use_node ITEM[id4] /items[id2] }
                /items[id4]/value matches { DV_CODED_TEXT[id3.1] }
            }"
        ),
        Ok(parse_definition(
            "CLUSTER[id1.1] matches { items cardinality matches {0..3; unordered} matches {
                ELEMENT[id2] matches { value matches { DV_TEXT[id3] } }
                ELEMENT[id4] occurrences matches {0..3} matches { value matches { DV_CODED_TEXT[id3.1] } } } }"
        )
        .unwrap())
    );
    assert_eq!(
        merged(
            typed_parent,
            "CLUSTER[id1.1] matches {
                /items matches { use_node CLUSTER[id4] /items[id2] }
                /items[id4]/items matches { ELEMENT[id0.1] }
            }"
        ),
        Err("VSONCT /items[id4]".to_owned())
    );
    // Narrowing the proxy's class below the target's class updates the inline class.
    let wide_target = "CLUSTER[id1] matches { items matches {
        ITEM[id2]
        use_node ITEM[id4] /items[id2] } }";
    assert_eq!(
        merged(
            wide_target,
            "CLUSTER[id1.1] matches {
                /items matches { use_node CLUSTER[id4] /items[id2] }
                /items[id4]/items matches { ELEMENT[id0.1] }
            }"
        ),
        Ok(parse_definition(
            "CLUSTER[id1.1] matches { items matches {
                ITEM[id2]
                CLUSTER[id4] matches { items matches { ELEMENT[id0.1] } } } }"
        )
        .unwrap())
    );
}

#[test]
fn a_proxy_follows_a_unique_redefinition_at_each_step() {
    let parent = "CLUSTER[id2] occurrences matches {0..1} matches {
        items matches { ELEMENT[id3] occurrences matches {0..1} } }
        use_node ELEMENT[id4] /items[id2]/items[id3]";
    items(
        parent,
        "CLUSTER[id2.1] matches { items matches { ELEMENT[id3.1] } }",
        &parent.replace("id2", "id2.1").replace("id3", "id3.1"),
    );
    // Keep a step with no code as written when it remains unambiguous.
    let short = parent.replace("/items[id3]", "/items");
    items(&short, "CLUSTER[id2.1]", &short.replace("id2", "id2.1"));
    // Update the nested reference without changing the neighbouring slot.
    let nested = "ELEMENT[id2] occurrences matches {0..1}
        CLUSTER[id3] matches { items matches { use_node ELEMENT[id4] /items[id2]
            allow_archetype CLUSTER[id5] } }";
    items(nested, "ELEMENT[id2.1]", &nested.replace("id2", "id2.1"));
    // An entirely new path is already exact in the child's tree.
    let new = "ELEMENT[id0.1] use_node ELEMENT[id0.2] /items[id0.1]";
    items("ELEMENT[id2]", new, &format!("ELEMENT[id2] {new}"));
    // A new sibling does not take a reference from a node that stays.
    let original = "ELEMENT[id2] use_node ELEMENT[id4] /items[id2]";
    items(
        original,
        "ELEMENT[id2.1]",
        &format!("ELEMENT[id2.1] {original}"),
    );
    assert_eq!(
        refused(
            "ELEMENT[id2]",
            "ELEMENT[id0.1] use_node ELEMENT[id0.2] /items[id0]"
        ),
        "unsupported /items[id0]"
    );
}

#[test]
fn a_proxy_retains_its_constraints_when_its_target_is_excluded() {
    let parent = build(
        PARENT,
        "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] occurrences matches {0..1} matches { value matches { DV_TEXT[id3] } }
        use_node ITEM[id4] occurrences matches {1} /items[id2]
        use_node ELEMENT[id5] /items[id2] } }",
        "",
    );
    let change = child(
        "CLUSTER[id1.1] matches { /items matches {
        ELEMENT[id2] occurrences matches {0} } }",
        "",
    );
    let flat = flatten(&change, &parent).unwrap();
    let restored: Archetype = serde_json::from_str(&serde_json::to_string(&flat).unwrap()).unwrap();
    let of = |ids: &[&str], value| broken(&restored, &cluster(ids, value));
    assert_eq!(
        restored.definition().attributes()[0].children()[1].rm_type_name(),
        "ELEMENT"
    );
    assert_eq!(
        of(&["id4"], r#"{"_type":"DV_BOOLEAN","value":true}"#),
        ["/items[id4]/value[id3] Rm_type_name_matches"]
    );
    assert!(of(&["id4"], TEXT).is_empty());
    assert_eq!(of(&[], TEXT), ["/items[id4] Occurrences"]);
    assert_eq!(of(&["id4", "id5"], TEXT), ["/items[id5] Occurrences"]);
    assert_eq!(of(&["id4", "id2"], TEXT), ["/items[id2] Occurrences"]);
    assert_eq!(parent.node_ids(), ["id1", "id2", "id3", "id4", "id5"]);
    assert_eq!(restored.node_ids(), ["id1.1", "id2", "id4", "id3", "id5"]);

    // A reference with an explicit zero must stay excluded as well.
    let zero = "use_node ELEMENT[id4] occurrences matches {0} /items[id2]";
    items(
        &format!("ELEMENT[id2] {zero}"),
        "ELEMENT[id2] occurrences matches {0}",
        &format!("ELEMENT[id2] occurrences matches {{0}} {zero}"),
    );
}

#[test]
fn a_proxy_to_an_excluded_target_resolves_nested_references() {
    // A nested reference to a live target survives exclusion and follows a
    // unique redefinition, including inside a nested complex object.
    let parent = "CLUSTER[id2] matches { items matches {
        CLUSTER[id3] matches { items matches {
            use_node ELEMENT[id4] /items[id5]
            allow_archetype CLUSTER[id6] } } } }
        use_node CLUSTER[id7] occurrences matches {1} /items[id2]
        ELEMENT[id5] occurrences matches {0..1} matches { value matches { DV_TEXT[id8] } }";
    let expected = "CLUSTER[id2] occurrences matches {0}
        CLUSTER[id7] occurrences matches {1} matches { items matches {
            CLUSTER[id3] matches { items matches {
                use_node ELEMENT[id4] /items[id5.1]
                allow_archetype CLUSTER[id6] } } } }
        ELEMENT[id5.1] occurrences matches {0..1} matches { value matches { DV_TEXT[id8] } }";
    items(
        parent,
        "CLUSTER[id2] occurrences matches {0} ELEMENT[id5.1]",
        expected,
    );

    // A nested locally counted reference to another excluded target expands
    // recursively, while a deferred one stays pointed at the excluded stub.
    let chained = "CLUSTER[id2] matches { items matches {
        use_node ELEMENT[id3] occurrences matches {1} /items[id5]
        use_node ELEMENT[id6] /items[id5] } }
        use_node CLUSTER[id4] occurrences matches {1} /items[id2]
        ELEMENT[id5] occurrences matches {0..1} matches { value matches { DV_TEXT[id7] } }";
    let expected_chained = "CLUSTER[id2] occurrences matches {0}
        CLUSTER[id4] occurrences matches {1} matches { items matches {
            ELEMENT[id3] occurrences matches {1} matches { value matches { DV_TEXT[id7] } }
            use_node ELEMENT[id6] /items[id5] } }
        ELEMENT[id5] occurrences matches {0}";
    items(
        chained,
        "CLUSTER[id2] occurrences matches {0} ELEMENT[id5] occurrences matches {0}",
        expected_chained,
    );

    // A diamond (two live references inside an excluded target pointing to the
    // same excluded object) is not a cycle and expands both cleanly.
    let diamond = "CLUSTER[id2] matches { items matches {
        use_node ELEMENT[id3] occurrences matches {1} /items[id5]
        use_node ELEMENT[id4] occurrences matches {0..1} /items[id5] } }
        use_node CLUSTER[id6] occurrences matches {1} /items[id2]
        ELEMENT[id5] matches { value matches { DV_TEXT[id7] } }";
    let expected_diamond = "CLUSTER[id2] occurrences matches {0}
        CLUSTER[id6] occurrences matches {1} matches { items matches {
            ELEMENT[id3] occurrences matches {1} matches { value matches { DV_TEXT[id7] } }
            ELEMENT[id4] occurrences matches {0..1} matches { value matches { DV_TEXT[id7] } } } }
        ELEMENT[id5] occurrences matches {0}";
    items(
        diamond,
        "CLUSTER[id2] occurrences matches {0} ELEMENT[id5] occurrences matches {0}",
        expected_diamond,
    );
}

#[test]
fn a_proxy_cannot_copy_an_unavailable_target() {
    let excluded = "CLUSTER[id2] occurrences matches {0}";
    let local = "use_node CLUSTER[id0.1] occurrences matches {0..1} /items[id2]";
    assert_eq!(refused(excluded, local), "unsupported /items[id2]");

    // A nested reference whose target disappears when its owner is excluded.
    let missing_nested = "CLUSTER[id2] matches { items matches {
        ELEMENT[id3]
        use_node ELEMENT[id4] /items[id2]/items[id3] } }
        use_node CLUSTER[id5] occurrences matches {1} /items[id2]";
    assert_eq!(
        refused(missing_nested, excluded),
        "unsupported /items[id2]/items[id3]"
    );

    // A nested reference whose target has ambiguous replacements.
    let ambiguous_nested = "CLUSTER[id2] matches { items matches {
        use_node ELEMENT[id3] /items[id5] } }
        use_node CLUSTER[id4] occurrences matches {1} /items[id2]
        ELEMENT[id5] occurrences matches {0..1}";
    assert_eq!(
        refused(
            ambiguous_nested,
            "CLUSTER[id2] occurrences matches {0} ELEMENT[id5.1] ELEMENT[id5.2]"
        ),
        "unsupported /items[id5]"
    );

    // Direct self-cycle inside an excluded target.
    let self_cycle = "CLUSTER[id2] matches { items matches {
        use_node CLUSTER[id3] occurrences matches {0..1} /items[id2] } }
        use_node CLUSTER[id4] occurrences matches {1} /items[id2]";
    assert_eq!(refused(self_cycle, excluded), "unsupported /items[id2]");

    // Mutual cycle between two excluded targets.
    let mutual_cycle = "CLUSTER[id2] matches { items matches {
        use_node CLUSTER[id3] occurrences matches {0..1} /items[id4] } }
        CLUSTER[id4] matches { items matches {
        use_node CLUSTER[id5] occurrences matches {0..1} /items[id2] } }
        use_node CLUSTER[id6] occurrences matches {1} /items[id2]";
    assert_eq!(
        refused(
            mutual_cycle,
            "CLUSTER[id2] occurrences matches {0} CLUSTER[id4] occurrences matches {0}"
        ),
        "unsupported /items[id2]"
    );
}

#[test]
fn a_proxy_needs_one_compatible_complex_target() {
    let add = "ELEMENT[id0.1]";
    for (target, expected) in [
        ("CLUSTER[id2]", "VUNT"),
        ("UNKNOWN_CLASS[id2]", "unsupported"),
        ("use_node ELEMENT[id2] /items[id3]", "VUNP"),
    ] {
        let source = format!("use_node ELEMENT[id4] /items[id2] {target} ELEMENT[id3]");
        assert_eq!(refused(&source, add), format!("{expected} /items[id2]"));
    }
    // An ambiguous or malformed path in a tree read from JSON must not
    // quietly select the first matching node.
    let parent = build(
        PARENT,
        "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] use_node ELEMENT[id4] /items[id2] } }",
        "",
    );
    let child = child(
        "CLUSTER[id1.1] matches { /items matches { ELEMENT[id0.1] } }",
        "",
    );
    let check = |json: serde_json::Value, path: &str| {
        let parent: Archetype = serde_json::from_value(json).unwrap();
        assert_eq!(
            flatten(&child, &parent).map_err(error).unwrap_err(),
            format!("unsupported {path}")
        );
    };
    let tree = serde_json::to_value(&parent).unwrap();
    for path in ["items[id2]", "//items[id2]", "/items[id2]/"] {
        let mut json = tree.clone();
        json["definition"]["attributes"][0]["children"][1]["target_path"] = path.into();
        check(json, path);
    }
    for duplicate_attribute in [true, false] {
        let mut json = tree.clone();
        let attributes = &mut json["definition"]["attributes"];
        let values = if duplicate_attribute {
            attributes
        } else {
            &mut attributes[0]["children"]
        };
        let values = values.as_array_mut().unwrap();
        values.push(values[0].clone());
        check(json, "/items[id2]");
    }
}

#[test]
fn a_proxy_cannot_widen_the_target_or_its_inferred_count() {
    // With no limit on the target, writing it out invents none.
    items(
        "ELEMENT[id2] use_node ELEMENT[id4] /items[id2]",
        "ELEMENT[id4]",
        "ELEMENT[id2] ELEMENT[id4]",
    );
    // A stated count on the target wins over its owner's cardinality.
    let explicit = "CLUSTER[id2] matches { items cardinality matches {0..3; unordered}
        matches { ELEMENT[id3] occurrences matches {1} } }";
    items(
        &format!("{explicit} use_node ELEMENT[id4] /items[id2]/items[id3]"),
        "ELEMENT[id4]",
        &format!("{explicit} ELEMENT[id4] occurrences matches {{1}}"),
    );
    let nested = "CLUSTER[id2] matches { items cardinality matches {0..1; unordered}
        matches { ELEMENT[id3] } } use_node ITEM[id4] /items[id2]/items[id3]";
    assert_eq!(
        refused(nested, "ELEMENT[id4] occurrences matches {0..2}"),
        "VSONCO /items[id4]"
    );
    assert_eq!(refused(nested, "CLUSTER[id4]"), "VSONCT /items[id4]");
    items(
        nested,
        "ELEMENT[id4]",
        "CLUSTER[id2] matches { items cardinality matches {0..1; unordered}
            matches { ELEMENT[id3] } } ELEMENT[id4] occurrences matches {0..1}",
    );
}

#[test]
fn a_slot_is_closed_narrowed_or_filled() {
    let slot = "allow_archetype CLUSTER[id2] occurrences matches {0..2}";
    let filler =
        "use_archetype CLUSTER[id2.1, openEHR-EHR-CLUSTER.z.v1] occurrences matches {0..1}";
    let some = "matches { include archetype_id/value matches {/a/} }";
    // ADL 2 has no way to write a closed slot with a count.
    let (open, closed) = (
        "allow_archetype CLUSTER[id2]",
        "allow_archetype CLUSTER[id2] closed",
    );
    items(open, closed, closed);
    items(
        slot,
        &format!("allow_archetype CLUSTER[id2] {some}"),
        &format!("{slot} {some}"),
    );
    items(slot, filler, &format!("{filler} {slot}"));
    items(
        open,
        &format!("{filler} {closed}"),
        &format!("{filler} {closed}"),
    );
    // A filler that states no count is given none: the slot holds the count.
    items(
        slot,
        "use_archetype CLUSTER[id2.1, openEHR-EHR-CLUSTER.z.v1]",
        &format!("use_archetype CLUSTER[id2.1, openEHR-EHR-CLUSTER.z.v1] {slot}"),
    );
    // What limits the slot already still does.
    items(
        &format!("{slot} {some}"),
        "allow_archetype CLUSTER[id2] occurrences matches {0..1}",
        &format!("allow_archetype CLUSTER[id2] occurrences matches {{0..1}} {some}"),
    );
    let at = "/items[id2]";
    let other = "matches { include archetype_id/value matches {/b/} }";
    assert_eq!(
        refused(
            &format!("{slot} {some}"),
            &format!("allow_archetype CLUSTER[id2] {other}")
        ),
        format!("unsupported {at}")
    );
    // Alone, `include` is advice. With `exclude` it binds (`K15.46`).
    let limited = |include: &str| {
        format!(
            "{slot} matches {{ include archetype_id/value matches {{/{include}/}} \
             exclude archetype_id/value matches {{/.*/}} }}"
        )
    };
    let allowed = limited(r"openEHR-EHR-CLUSTER\.z\.v1");
    items(
        &format!("{slot} {some}"),
        filler,
        &format!("{filler} {slot} {some}"),
    );
    items(&allowed, filler, &format!("{filler} {allowed}"));
    assert_eq!(refused(&limited("a"), filler), format!("VARXS {at}"));
    assert_eq!(
        refused(&limited(r"\w"), filler),
        format!("unsupported {at}")
    );
    assert_eq!(refused(closed, filler), format!("VDSSP {at}"));
    assert_eq!(
        refused(closed, "allow_archetype CLUSTER[id2]"),
        format!("VDSSP {at}")
    );
    assert_eq!(
        refused(slot, "allow_archetype CLUSTER[id2.1]"),
        format!("VDSSID {at}")
    );
    assert_eq!(
        refused(
            slot,
            "use_archetype ELEMENT[id2.1, openEHR-EHR-ELEMENT.z.v1]"
        ),
        format!("VSONCT {at}")
    );
}

#[test]
fn an_archetype_used_by_name_is_not_changed_inside() {
    let used = "use_archetype CLUSTER[id2, openEHR-EHR-CLUSTER.z.v1]";
    items(
        used,
        &format!("{used} occurrences matches {{0..1}}"),
        &format!("{used} occurrences matches {{0..1}}"),
    );
    assert_eq!(
        refused(
            used,
            "use_archetype CLUSTER[id2, openEHR-EHR-CLUSTER.z-z.v1]"
        ),
        "unsupported /items[id2]"
    );
}

#[test]
fn a_value_only_narrows() {
    let count =
        |values: &str| format!("DV_COUNT[id5] matches {{ magnitude matches {{{values}}} }}");
    value(&count("|0..9|"), &count("|1..5|"), &count("|1..5|"));
    let at = "/items[id2]/value[id5]/magnitude[Primitive_node_id]";
    assert_eq!(
        value_refused(&count("|0..9|"), &count("|0..10|")),
        format!("VPOV {at}")
    );
    assert_eq!(
        value_refused(&count("1, 2, 3"), &count("|1..3|")),
        format!("unsupported {at}")
    );

    let tuple = |rows: &str| {
        format!("DV_QUANTITY[id5] matches {{ [magnitude, units] matches {{ {rows} }} }}")
    };
    let (kg, lb) = ("[{|0.0..9.0|}, {\"kg\"}]", "[{|0.0..9.0|}, {\"lb\"}]");
    let less = "[{|1.0..5.0|}, {\"kg\"}]";
    value(&tuple(&format!("{kg}, {lb}")), &tuple(less), &tuple(less));
    value("DV_QUANTITY[id5]", &tuple(kg), &tuple(kg));
    let at = "/items[id2]/value[id5]";
    assert_eq!(
        value_refused(&tuple(less), &tuple(kg)),
        format!("VTPNC {at}")
    );
    assert_eq!(value_refused(&tuple(kg), &tuple(lb)), format!("VTPNC {at}"));
    assert_eq!(
        value_refused(&tuple(kg), &tuple("[{|0.0..9.0|}, {/k./}]")),
        format!("unsupported {at}")
    );
}

#[test]
fn the_terminology_is_the_sum_of_both() {
    let definition = |root: &str, code: &str| {
        format!(
            "CLUSTER[{root}] matches {{ items matches {{ ELEMENT[id2] matches {{ value matches {{
                 DV_CODED_TEXT[id5] matches {{ defining_code matches {{[{code}]}} }} }} }} }} }}"
        )
    };
    let set = |code: &str, members: &str| {
        format!(r#"value_sets = <["{code}"] = <id = <"{code}"> members = <{members}>>>"#)
    };
    let binding = |code: &str, to: &str| {
        format!(r#"term_bindings = <["x"] = <["{code}"] = <http://x.org/{to}>>>"#)
    };
    let parent = build(
        PARENT,
        &definition("id1", "ac1"),
        &format!("{} {}", binding("at7", "1"), set("ac1", r#""at7", "at8""#)),
    );
    let flat = flatten(
        &child(
            &definition("id1.1", "ac1.1"),
            &format!("{} {}", binding("ac1.1", "2"), set("ac1.1", r#""at7""#)),
        ),
        &parent,
    )
    .unwrap();
    let terminology = flat.terminology();
    for code in ["id1", "id1.1", "id2", "at7", "at8", "ac1", "ac1.1"] {
        assert!(terminology.defines(code), "{code}");
    }
    assert_eq!(terminology.bindings()["x"].len(), 2);
    // The redefined value set replaces the one no longer named.
    assert_eq!(terminology.value_set_codes().collect::<Vec<_>>(), ["ac1.1"]);
    // It may only lose members.
    let wider = child(&definition("id1.1", "ac1.1"), &set("ac1.1", r#""at0.9""#));
    assert_eq!(
        flatten(&wider, &parent).map_err(error).unwrap_err(),
        "VPOV /items[id2]/value[id5]/defining_code[Primitive_node_id]"
    );
}

#[test]
fn a_value_set_still_named_is_kept() {
    let coded = |id: &str, code: &str| {
        format!(
            "ELEMENT[{id}] matches {{ value matches {{ DV_CODED_TEXT[id5] matches {{
                 defining_code matches {{[{code}]}} }} }} }}"
        )
    };
    let set = |code: &str, members: &str| {
        format!(r#"value_sets = <["{code}"] = <id = <"{code}"> members = <{members}>>>"#)
    };
    let parent = build(
        PARENT,
        &format!(
            "CLUSTER[id1] matches {{ items matches {{ {} }} }}",
            coded("id2", "ac1")
        ),
        &set("ac1", r#""at7", "at8""#),
    );
    let changes = format!(
        "CLUSTER[id1.1] matches {{ /items matches {{ {} }} }}",
        coded("id2.1", "ac1.1")
    );
    let flat = flatten(&child(&changes, &set("ac1.1", r#""at7""#)), &parent).unwrap();
    let kept: Vec<_> = flat.terminology().value_set_codes().collect();
    assert_eq!(kept, ["ac1", "ac1.1"]);

    // And one the child does not redefine, though nothing names it.
    let parent = build(PARENT, "CLUSTER[id1]", &set("ac1", r#""at7", "at8""#));
    let own = child("CLUSTER[id1.1]", &set("ac0.1", r#""at0.7""#));
    let flat = flatten(&own, &parent).unwrap();
    let kept: Vec<_> = flat.terminology().value_set_codes().collect();
    assert_eq!(kept, ["ac0.1", "ac1"]);
}

#[test]
fn only_languages_both_have_are_kept() {
    let archetype = |id: &str, code: &str, original: &str, languages: &[&str]| {
        let terms: String = languages
            .iter()
            .map(|language| format!(r#"["{language}"] = <["{code}"] = <text = <"{language}">>>"#))
            .collect::<Vec<_>>()
            .concat();
        Archetype::new(
            id.parse().unwrap(),
            parse_definition(&format!("CLUSTER[{code}]")).unwrap(),
            parse_terminology(&format!("term_definitions = <{terms}>"), original).unwrap(),
        )
        .unwrap()
    };
    let languages = |of_child: (&str, &[&str]), of_parent: (&str, &[&str])| {
        let one = archetype(CHILD, "id1.1", of_child.0, of_child.1)
            .specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
        let flat = flatten(&one, &archetype(PARENT, "id1", of_parent.0, of_parent.1));
        flat.map(|flat| {
            let kept: Vec<_> = flat.terminology().languages().map(str::to_owned).collect();
            (
                flat.terminology().original_language().to_owned(),
                kept.join(" "),
            )
        })
        .map_err(error)
    };
    let is = |original: &str, kept: &str| Ok((original.to_owned(), kept.to_owned()));
    assert_eq!(
        languages(("de", &["de", "en"]), ("en", &["de", "en", "fr"])),
        is("de", "de en")
    );
    // The child's own is not kept, so it is the parent's, or else any.
    assert_eq!(
        languages(("de", &["de", "en"]), ("en", &["en", "fr"])),
        is("en", "en")
    );
    assert_eq!(
        languages(("de", &["de", "fr"]), ("en", &["en", "fr"])),
        is("fr", "fr")
    );
    assert_eq!(
        languages(("de", &["de"]), ("en", &["en"])),
        Err("VTLC /".to_owned())
    );
}

#[test]
fn a_lineage_is_merged_from_the_top_down() {
    let top = build(
        PARENT,
        "CLUSTER[id1] matches { items matches { ELEMENT[id2] ELEMENT[id3] } }",
        "",
    );
    let middle = child(
        "CLUSTER[id1.1] matches { /items matches { ELEMENT[id2.1] } }",
        "",
    );
    let bottom = build(
        "openEHR-EHR-CLUSTER.x-y-z.v1.0.0",
        "CLUSTER[id1.1.1] matches { /items matches { ELEMENT[id2.1.1] ELEMENT[id3.0.1] } }",
        "",
    )
    .specialising("openEHR-EHR-CLUSTER.x-y.v1".parse().unwrap());

    let reason =
        |child: &Archetype, parent: &Archetype| flatten(child, parent).map_err(error).unwrap_err();
    assert_eq!(
        reason(&bottom, &middle),
        "the parent is not flat, and must be merged with its own first"
    );
    assert_eq!(
        reason(&bottom, &top),
        "the archetype specialises another one"
    );
    assert_eq!(
        reason(&top, &top),
        "the archetype does not say which one it specialises"
    );

    let middle = flatten(&middle, &top).unwrap();
    assert_eq!(reason(&middle, &top), "the archetype is flat already");
    let flat = flatten(&bottom, &middle).unwrap();
    assert!(flat.is_flat());
    assert_eq!(flat.archetype_id(), bottom.archetype_id());
    assert_eq!(flat.parent_archetype_id(), bottom.parent_archetype_id());
    assert_eq!(
        flat.node_ids(),
        ["id1.1.1", "id2.1.1", "id2.1", "id2", "id3.0.1", "id3"]
    );
    assert!(flat.undefined_codes().is_empty());

    // `id2` has redefinitions already, so a change to its count is theirs too.
    let changed = |id: &str, count: &str| {
        let more = format!(
            "CLUSTER[id1.1.1] matches {{ /items matches {{ ELEMENT[{id}] occurrences matches {{{count}}} }} }}"
        );
        let more = build("openEHR-EHR-CLUSTER.x-y-z.v1.0.0", &more, "")
            .specialising("openEHR-EHR-CLUSTER.x-y.v1".parse().unwrap());
        flatten(&more, &middle)
            .map(|flat| flat.node_ids().join(" "))
            .map_err(error)
    };
    assert_eq!(
        changed("id2", "0..3"),
        Err("unsupported /items[id2]".to_owned())
    );
    assert_eq!(changed("id2", "0"), Ok("id1.1.1 id2.1 id2 id3".to_owned()));
    // Nothing limits `id2`, so nothing is lost where one node replaces it.
    assert_eq!(
        changed("id2.0.1", "0..1"),
        Ok("id1.1.1 id2.1 id2.0.1 id3".to_owned())
    );
}

#[test]
fn a_shared_count_is_not_lost_one_level_down() {
    let top = build(
        PARENT,
        "CLUSTER[id1] matches { items matches { ELEMENT[id2] occurrences matches {1..*} } }",
        "",
    );
    let middle = child(
        "CLUSTER[id1.1] matches { /items matches { ELEMENT[id2.1] } }",
        "",
    );
    let middle = flatten(&middle, &top).unwrap();
    let bottom = |change: &str| {
        let definition = format!("CLUSTER[id1.1.1] matches {{ /items matches {{ {change} }} }}");
        let bottom = build("openEHR-EHR-CLUSTER.x-y-z.v1.0.0", &definition, "")
            .specialising("openEHR-EHR-CLUSTER.x-y.v1".parse().unwrap());
        flatten(&bottom, &middle).map_err(error).unwrap_err()
    };
    for change in [
        "ELEMENT[id2] occurrences matches {0}",
        "ELEMENT[id2.0.1] occurrences matches {1}",
    ] {
        assert_eq!(bottom(change), "unsupported /items[id2]");
    }
}

#[test]
fn an_archetype_not_a_level_below_its_parent_is_refused() {
    let parent = build(PARENT, "CLUSTER[id1]", "");
    let deep = build("openEHR-EHR-CLUSTER.x-y-z.v1.0.0", "CLUSTER[id1.1.1]", "")
        .specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
    assert_eq!(
        flatten(&deep, &parent).map_err(error).unwrap_err(),
        "VACSD /"
    );
    // Codes of the other style are not redefinitions of these.
    let other = build(CHILD, "CLUSTER[at0000.1]", "")
        .specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
    assert_eq!(
        flatten(&other, &parent).map_err(error).unwrap_err(),
        "VACSD /"
    );
    // A code the parent should define, defined here.
    let more =
        r#"term_definitions = <["en"] = <["id1.1"] = <text = <"a">> ["id7"] = <text = <"b">>>>"#;
    let defines = Archetype::new(
        CHILD.parse().unwrap(),
        parse_definition("CLUSTER[id1.1]").unwrap(),
        parse_terminology(more, "en").unwrap(),
    )
    .unwrap()
    .specialising("openEHR-EHR-CLUSTER.x.v1".parse().unwrap());
    assert_eq!(
        flatten(&defines, &parent).map_err(error).unwrap_err(),
        "VTSD id7"
    );
}

fn cluster(codes: &[&str], value: &str) -> Cluster {
    let items: Vec<String> = codes
        .iter()
        .map(|code| {
            format!(
                r#"{{"_type": "ELEMENT", "name": {{"value": "e"}}, "archetype_node_id": "{code}",
                    "value": {value}}}"#
            )
        })
        .collect();
    serde_json::from_str(&format!(
        r#"{{"_type": "CLUSTER", "name": {{"value": "c"}},
            "archetype_node_id": "{CHILD}", "items": [{}]}}"#,
        items.join(",")
    ))
    .unwrap()
}

const TEXT: &str = r#"{"_type": "DV_TEXT", "value": "t"}"#;

#[test]
fn optional_redefinitions_share_one_place_even_after_a_round_trip() {
    let parent = build(
        PARENT,
        "CLUSTER[id1] matches { items matches {
            ELEMENT[id2] occurrences matches {0..1} ELEMENT[id20]
            ELEMENT[id3] occurrences matches {0..1} } }",
        "",
    );
    let changes = child(
        "CLUSTER[id1.1] matches { /items matches {
        ELEMENT[id2.1] ELEMENT[id2.2] occurrences matches {0..1}
        ELEMENT[id3.1] ELEMENT[id3.2] } }",
        "",
    );
    let flat = flatten(&changes, &parent).unwrap();
    assert_eq!(
        flat.node_ids(),
        ["id1.1", "id2.1", "id2.2", "id20", "id3.1", "id3.2"]
    );
    let json = serde_json::to_string(&flat).unwrap();
    assert!(json.contains(r#""exclusive_redefinitions":["id2","id3"]"#));
    assert!(
        !serde_json::to_string(&parent)
            .unwrap()
            .contains("exclusive_redefinitions")
    );
    let restored: Archetype = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, flat);
    let of = |ids: &[&str]| broken(&restored, &cluster(ids, TEXT));
    assert!(of(&["id20"]).is_empty());
    assert!(of(&["id2.2", "id20", "id3.1"]).is_empty());
    assert_eq!(
        of(&["id2.1", "id2.2", "id3.2"]),
        ["/items[id2] Occurrences"]
    );
    assert_eq!(of(&["id3.1", "id3.2"]), ["/items[id3] Occurrences"]);
    assert_eq!(of(&["id2"]), ["/items Unrecognised_node_id"]);
}

#[test]
fn exclusive_redefinitions_still_bind_after_another_merge() {
    let parent = build(
        PARENT,
        "CLUSTER[id1] matches { items matches { ELEMENT[id2] occurrences matches {0..1} } }",
        "",
    );
    let middle = child(
        "CLUSTER[id1.1] matches { /items matches { ELEMENT[id2.1] ELEMENT[id2.2] } }",
        "",
    );
    let middle = flatten(&middle, &parent).unwrap();
    let last = build(
        "openEHR-EHR-CLUSTER.x-y-z.v1.0.0",
        "CLUSTER[id1.1.1] matches { /items matches { ELEMENT[id2.1.1] ELEMENT[id2.1.2] } }",
        "",
    )
    .specialising("openEHR-EHR-CLUSTER.x-y.v1".parse().unwrap());
    let flat = flatten(&last, &middle).unwrap();
    let limits = flat.definition().attributes()[0].exclusive_redefinitions();
    assert_eq!(
        limits.iter().map(String::as_str).collect::<Vec<_>>(),
        ["id2", "id2.1"]
    );
    let of = |ids: &[&str]| broken(&flat, &cluster(ids, TEXT));
    assert!(of(&["id2.1.1"]).is_empty());
    assert_eq!(of(&["id2.1.2", "id2.2"]), ["/items[id2] Occurrences"]);
    assert_eq!(
        of(&["id2.1.1", "id2.1.2"]),
        ["/items[id2] Occurrences", "/items[id2.1] Occurrences"]
    );
}

/// What a record breaks, with nothing left unchecked.
fn broken(archetype: &Archetype, record: &Cluster) -> Vec<String> {
    let report = validate_against_archetype(archetype, record.as_node());
    assert!(report.unchecked().is_empty(), "{:?}", report.unchecked());
    report
        .violations()
        .iter()
        .map(|violation| format!("{} {}", violation.archetype_path(), violation.constraint()))
        .collect()
}

#[test]
fn a_record_is_checked_against_what_the_parent_asks_too() {
    let parent = "CLUSTER[id1] matches { items matches {
        ELEMENT[id2] occurrences matches {1..2} ELEMENT[id3] occurrences matches {1} } }";
    let changes = "CLUSTER[id1.1] matches { /items matches { ELEMENT[id2.1] ELEMENT[id2.2] } }";
    let flat = flatten(&child(changes, ""), &build(PARENT, parent, "")).unwrap();
    let nothing: [&str; 0] = [];
    let of = |codes: &[&str]| broken(&flat, &cluster(codes, TEXT));
    // The parent requires `id3`, which the child does not mention.
    assert_eq!(
        of(&["id2", "id2.1", "id2.2"]).last().unwrap(),
        "/items[id3] Occurrences"
    );
    // Any of the three is one of the two the parent allows.
    let one = flatten(
        &child(
            "CLUSTER[id1.1] matches { /items matches {
                 ELEMENT[id2.1] occurrences matches {0..2}
                 ELEMENT[id2.2] occurrences matches {0..2} } }",
            "",
        ),
        &build(PARENT, parent, ""),
    )
    .unwrap();
    let of = |codes: &[&str]| broken(&one, &cluster(codes, TEXT));
    assert_eq!(of(&["id2.1", "id3"]), nothing);
    assert_eq!(of(&["id2.1", "id2.2", "id3"]), nothing);
    assert_eq!(of(&["id2", "id2.2", "id3"]), nothing);
    assert_eq!(of(&["id3"]), ["/items[id2] Occurrences"]);
    assert_eq!(
        of(&["id2.1", "id2.2", "id2", "id3"]),
        ["/items[id2] Occurrences"]
    );
    assert_eq!(
        of(&["id2.1", "id2.1", "id2.1", "id3"]),
        ["/items[id2.1] Occurrences", "/items[id2] Occurrences"]
    );
}

#[test]
fn an_excluded_node_does_not_count_those_that_replace_it() {
    let flat = flatten(
        &child(
            "CLUSTER[id1.1] matches { /items matches {
                 ELEMENT[id2.1] ELEMENT[id2] occurrences matches {0} } }",
            "",
        ),
        &build(
            PARENT,
            "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }",
            "",
        ),
    )
    .unwrap();
    let nothing: [&str; 0] = [];
    assert_eq!(broken(&flat, &cluster(&["id2.1", "id2.1"], TEXT)), nothing);
    assert_eq!(
        broken(&flat, &cluster(&["id2"], TEXT)),
        ["/items[id2] Occurrences"]
    );
}

#[test]
fn a_value_is_checked_against_the_choice_for_its_own_class() {
    let choice = |more: &str| {
        flatten(
            &child(
                &format!("CLUSTER[id1.1] matches {{ /items[id2]/value matches {{ {more} }} }}"),
                "",
            ),
            &build(
                PARENT,
                "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { value matches {
                     DV_TEXT[id5] } } } }",
                "",
            ),
        )
        .unwrap()
    };
    let coded = |text: &str| {
        format!(
            r#"{{"_type": "DV_CODED_TEXT", "value": "{text}", "defining_code": {{
                "terminology_id": {{"value": "local"}}, "code_string": "at1"}}}}"#
        )
    };
    let nothing: [&str; 0] = [];
    // A coded text must be the one allowed, though a text may be anything.
    let one = choice("DV_CODED_TEXT[id0.1] matches { value matches {\"yes\"} }");
    assert_eq!(broken(&one, &cluster(&["id2"], TEXT)), nothing);
    assert_eq!(broken(&one, &cluster(&["id2"], &coded("yes"))), nothing);
    assert_eq!(broken(&one, &cluster(&["id2"], &coded("no"))).len(), 1);
}

#[test]
fn a_choice_removed_does_not_hide_another_for_its_class() {
    let parent = "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { value matches {
        DV_COUNT[id5] matches { magnitude matches {|0..5|} }
        DV_COUNT[id6] matches { magnitude matches {|0..9|} } } } } }";
    let changes = "CLUSTER[id1.1] matches { /items[id2]/value matches {
        DV_COUNT[id5] occurrences matches {0} } }";
    let flat = flatten(&child(changes, ""), &build(PARENT, parent, "")).unwrap();
    let nothing: [&str; 0] = [];
    let count = |n: u8| format!(r#"{{"_type": "DV_COUNT", "magnitude": {n}}}"#);
    assert_eq!(broken(&flat, &cluster(&["id2"], &count(3))), nothing);
    assert_eq!(broken(&flat, &cluster(&["id2"], &count(10))).len(), 1);

    // With no other for its class, it is what the value breaks.
    let parent = "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { value matches {
        DV_COUNT[id5] DV_TEXT[id6] } } } }";
    let flat = flatten(&child(changes, ""), &build(PARENT, parent, "")).unwrap();
    assert_eq!(
        broken(&flat, &cluster(&["id2"], &count(3))),
        ["/items[id2]/value[id5] Occurrences"]
    );
}

#[test]
fn a_value_that_may_be_either_redefinition_may_satisfy_what_they_redefine() {
    // Neither expression can be read, so which one the value is for is unknown.
    let definition = r"CLUSTER[id1.1] matches { items matches { ELEMENT[id2] matches { value matches {
        DV_TEXT[id5] occurrences matches {1}
        DV_CODED_TEXT[id5.1] matches { value matches {/a\w*/} }
        DV_CODED_TEXT[id5.2] matches { value matches {/b\w*/} } } } } }";
    let flat = child(definition, "").as_flat();
    let coded = r#"{"_type": "DV_CODED_TEXT", "value": "a", "defining_code": {
        "terminology_id": {"value": "local"}, "code_string": "at1"}}"#;
    let report = validate_against_archetype(&flat, cluster(&["id2"], coded).as_node());
    assert_eq!(report.violations(), []);
    let unchecked = report.unchecked().iter();
    assert!(
        unchecked
            .clone()
            .any(|node| node.archetype_path() == "/items[id2]/value[id5]"),
        "{:?}",
        unchecked.collect::<Vec<_>>()
    );
}

#[test]
fn an_error_says_what_is_wrong_and_where() {
    let shown = |parent: &str, changes: &str| {
        let error = flatten(&child(changes, ""), &build(PARENT, parent, "")).unwrap_err();
        let _: &dyn std::error::Error = &error;
        error.to_string()
    };
    assert_eq!(
        shown(
            "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }",
            "CLUSTER[id1.1] matches { /items matches { CLUSTER[id2.1] } }"
        ),
        "VSONCT at /items[id2]"
    );
    assert_eq!(
        shown(
            "CLUSTER[id1] matches { items matches { X[id2] } }",
            "CLUSTER[id1.1] matches { /items matches { Y[id2.1] } }"
        ),
        "not supported: a class of a model this crate does not know, at /items[id2]"
    );
    let top = build(PARENT, "CLUSTER[id1]", "");
    assert_eq!(
        flatten(&top, &top).unwrap_err().to_string(),
        "the archetype does not say which one it specialises"
    );
}
