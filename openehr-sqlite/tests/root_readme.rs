//! The repository root `README.md`'s Rust fragments, compiled and run with
//! their context filled in (`lib:A-124`, `lib:T13.8a`).
//!
//! They live in `openehr-sqlite` because it is the one crate whose tests can
//! see every crate the fragments use: `openehr`, `openehr-store`, this one,
//! and `openehr-postgresql`. `scripts/check-docs.py` fails if a fragment
//! and its body here differ other than in whitespace.

use std::collections::BTreeMap;

use openehr::am::{ArchetypeTerminology, TermDefinition};
use openehr::rm::common::LocatableAttrs;
use openehr::rm::ehr::{Composition, Entry};
use openehr::validation::Validate;

/// A problem list with nothing in it: a valid `EVALUATION`, which the
/// archetype fragment then finds not conformant.
const EMPTY_PROBLEM_LIST: &str = r#"{
  "_type": "EVALUATION",
  "name": {"value": "Problem"},
  "archetype_node_id": "openEHR-EHR-EVALUATION.problem.v1",
  "archetype_details": {
    "archetype_id": {"value": "openEHR-EHR-EVALUATION.problem.v1"},
    "rm_version": "1.1.0"
  },
  "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
  "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
  "subject": {"_type": "PARTY_SELF"},
  "data": {"_type": "ITEM_LIST", "name": {"value": "list"}, "archetype_node_id": "id2", "items": []}
}"#;

/// The composition fragment 3 builds, for the fragments that start from one.
/// Its body is that fragment's, so it ends by binding the composition it
/// returns.
#[allow(clippy::let_and_return)]
fn blood_pressure() -> Composition {
    use openehr::rm::common::{Archetyped, PartyIdentified};
    use openehr::rm::data_structures::{Element, History, ItemTree, PointEvent};
    use openehr::rm::data_types::{CodePhrase, DataValue, DvDateTime, DvQuantity};
    use openehr::rm::ehr::{EntryAttrs, Observation};
    use openehr::terminology::composition_category;

    let at = |name: &str, node: &str| LocatableAttrs::named(name, node).unwrap();
    let quantity = |v: f64| DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap());

    let readings = ItemTree::new(
        at("blood pressure", "at0003"),
        vec![
            Element::new(at("Systolic", "at0004"), quantity(184.0)).into(),
            Element::new(at("Diastolic", "at0005"), quantity(96.0)).into(),
        ],
    );

    let observation = Observation::new(
        at(
            "Blood pressure",
            "openEHR-EHR-OBSERVATION.blood_pressure.v2",
        )
        .with_archetype_details(
            Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap(),
        ),
        EntryAttrs::about_subject(
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
        ),
        History::new(
            at("Event Series", "at0001"),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            vec![
                PointEvent::new(
                    at("any event", "at0006"),
                    DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                    readings.into(),
                )
                .into(),
            ],
            None,
        )
        .unwrap(),
    );

    let composition = Composition::new(
        at("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1").with_archetype_details(
            Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").unwrap(),
        ),
        composition_category::EVENT,
        PartyIdentified::named("Dr A Nurse").unwrap().into(),
        CodePhrase::new("ISO_639-1", "en").unwrap(),
        CodePhrase::new("ISO_3166-1", "GB").unwrap(),
    )
    .unwrap()
    .with_content(observation.into());
    composition
}

/// Root `README.md` fragment 1.
#[allow(clippy::items_after_statements)]
#[test]
fn build_check_address_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let composition = blood_pressure();

    use openehr::path::Pathable;
    use openehr::rm::ehr::Composition;
    use openehr::validation::Validate;

    // Build it, check it against the Reference Model's own invariants…
    assert!(composition.validate().is_empty());

    // …address it by openEHR path…
    let systolic = composition
        .item_at_path(
            "/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]\
         /data/events[at0006]/data/items[at0004]/value/magnitude",
        )
        .unwrap();

    // …and round-trip it through openEHR canonical JSON.
    let json = serde_json::to_string(&composition)?;
    let back: Composition = serde_json::from_str(&json)?;
    assert_eq!(back, composition);
    assert_eq!(
        systolic,
        openehr::path::Node::Scalar(openehr::path::Scalar::Number(184.0))
    );
    Ok(())
}

/// Root `README.md` fragment 2.
#[allow(clippy::items_after_statements)]
#[test]
fn quick_start_main() -> Result<(), Box<dyn std::error::Error>> {
    use openehr::aql::AqlQuery;
    use openehr::base::iso8601::Date;

    fn main() -> Result<(), Box<dyn std::error::Error>> {
        // A date known only to the month stays that way.
        let onset: Date = "2024-05".parse()?;
        println!("onset: {}", onset.as_str());

        // AQL is parsed and checked before anything runs it.
        let query: AqlQuery =
            "SELECT c/name/value FROM EHR e CONTAINS COMPOSITION c LIMIT 10".parse()?;
        query.check()?;
        println!("query: {query}");
        Ok(())
    }
    main()
}

/// Root `README.md` fragment 3.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_build_a_composition() {
    use openehr::rm::common::{Archetyped, LocatableAttrs, PartyIdentified};
    use openehr::rm::data_structures::{Element, History, ItemTree, PointEvent};
    use openehr::rm::data_types::{CodePhrase, DataValue, DvDateTime, DvQuantity};
    use openehr::rm::ehr::{Composition, EntryAttrs, Observation};
    use openehr::terminology::composition_category;
    use openehr::validation::Validate;

    let at = |name: &str, node: &str| LocatableAttrs::named(name, node).unwrap();
    let quantity = |v: f64| DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap());

    let readings = ItemTree::new(
        at("blood pressure", "at0003"),
        vec![
            Element::new(at("Systolic", "at0004"), quantity(184.0)).into(),
            Element::new(at("Diastolic", "at0005"), quantity(96.0)).into(),
        ],
    );

    let observation = Observation::new(
        at(
            "Blood pressure",
            "openEHR-EHR-OBSERVATION.blood_pressure.v2",
        )
        .with_archetype_details(
            Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap(),
        ),
        EntryAttrs::about_subject(
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
        ),
        History::new(
            at("Event Series", "at0001"),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            vec![
                PointEvent::new(
                    at("any event", "at0006"),
                    DvDateTime::new("2026-07-31T09:15:00Z").unwrap(),
                    readings.into(),
                )
                .into(),
            ],
            None,
        )
        .unwrap(),
    );

    let composition = Composition::new(
        at("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1").with_archetype_details(
            Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").unwrap(),
        ),
        composition_category::EVENT,
        PartyIdentified::named("Dr A Nurse").unwrap().into(),
        CodePhrase::new("ISO_639-1", "en").unwrap(),
        CodePhrase::new("ISO_3166-1", "GB").unwrap(),
    )
    .unwrap()
    .with_content(observation.into());

    assert!(composition.validate().is_empty());
}

/// Root `README.md` fragment 4.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_validate_incoming() -> Result<(), Box<dyn std::error::Error>> {
    let incoming = serde_json::to_string(&blood_pressure())?;

    use openehr::validation::Validate;

    let composition: Composition = serde_json::from_str(&incoming)?;

    let report = composition.validate();
    if !report.is_empty() {
        for violation in report.violations() {
            // Names the path, the class, and the invariant — never the value.
            eprintln!(
                "{}: {} failed {}",
                violation.path, violation.class, violation.invariant
            );
        }
        return Err(report.into());
    }
    Ok(())
}

/// Root `README.md` fragment 5.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_address_by_path() -> Result<(), Box<dyn std::error::Error>> {
    let composition = blood_pressure();

    use openehr::path::Pathable;

    let magnitude = composition.item_at_path(
        "/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]\
         /data/events[at0006]/data/items[at0004]/value/magnitude",
    )?;
    assert_eq!(
        magnitude,
        openehr::path::Node::Scalar(openehr::path::Scalar::Number(184.0))
    );
    Ok(())
}

/// Root `README.md` fragment 6.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_aql() -> Result<(), Box<dyn std::error::Error>> {
    use openehr::aql::AqlQuery;

    let query: AqlQuery = "SELECT c/uid/value FROM EHR e \
         CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]"
        .parse()?;

    println!("{:?}", query.archetype_ids()); // what it would filter on
    println!("{:?}", query.aliases());
    query.check()?; // static checks: unknown alias, …

    // It returns a syntax tree, never rows — and says so.
    Ok(())
}

/// Root `README.md` fragment 7.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_store() -> Result<(), Box<dyn std::error::Error>> {
    let contribution = conformance::sample_contribution(conformance::CONTRIBUTION, &[1]);
    let version = conformance::sample_version(1, None, 0);

    use openehr_sqlite::SqliteStore;
    use openehr_store::{Store, conformance};

    let mut store = SqliteStore::in_memory()?;
    store.install()?;

    let ehr = conformance::sample_ehr();
    store.create_ehr(&ehr)?;

    store.create_contribution(ehr.ehr_id(), &contribution)?;
    // `version.contribution()` names that CONTRIBUTION; one that names another is refused.
    let outcome =
        store.commit_composition(ehr.ehr_id(), &version, &contribution.uid().to_string())?;

    // The one query the index exists for — AQL's `CONTAINS COMPOSITION c[...]`
    let found = store
        .find_compositions_by_archetype(ehr.ehr_id(), "openEHR-EHR-COMPOSITION.encounter.v1")?;
    assert_eq!(outcome, outcome.clone());
    assert!(
        !found.is_empty(),
        "the committed composition is found by its archetype"
    );
    Ok(())
}

/// Root `README.md` fragment 8.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_access_control() -> Result<(), Box<dyn std::error::Error>> {
    let attrs = LocatableAttrs::named("access", "openEHR-EHR-EHR_ACCESS.access.v1")?;

    use openehr::security::{AccessRequest, EhrAccess, GroupSettings, Operation};

    // Everything defaults to deny: no settings recorded is not "wide open".
    let bare = EhrAccess::new(attrs);
    let request = AccessRequest {
        operation: Operation::Read,
        groups: &["care-team".to_owned()],
        is_subject: false,
    };
    assert!(!bare.decide(&request).is_permit());

    let configured = bare.with_settings(
        GroupSettings::new()
            .permit(Operation::Read, "care-team")
            .into(),
    );
    assert!(configured.decide(&request).is_permit());
    Ok(())
}

/// Root `README.md` fragment 9.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_redaction() -> Result<(), Box<dyn std::error::Error>> {
    let composition = blood_pressure();

    use openehr::security::{RedactionRule, Redactor};

    // Redaction masks; it does not delete. A withheld element becomes
    // `272｜masked｜` — there is a value here and you are not being shown it.
    // Deleting it instead would turn "the patient withheld their HIV status"
    // into "the patient has no HIV status", a clinical statement nobody made.
    let (filtered, count) = Redactor::new()
        .with_rule(RedactionRule::node_id("at0011"))
        .with_reason("Withheld under the patient's recorded consent preferences")
        .redact_counting(&composition)?;

    // The redacted document still validates: a filter that produces something
    // the receiving system rejects has achieved nothing.
    assert!(filtered.validate().is_empty());
    assert_eq!(
        count.masked, 0,
        "the composition has no at0011 node to withhold"
    );
    assert!(count.examined > 0);
    Ok(())
}

/// Root `README.md` fragment 10.
#[allow(clippy::items_after_statements)]
#[test]
fn tutorial_archetype() -> Result<(), Box<dyn std::error::Error>> {
    let mut terms = BTreeMap::new();
    for (code, text) in [("id1", "Problem"), ("id2", "List"), ("id3", "Diagnosis")] {
        terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
    }
    let terminology = ArchetypeTerminology::new("en", terms)?;
    let id = "openEHR-EHR-EVALUATION.problem.v1".parse()?;
    let empty: Entry = serde_json::from_str(EMPTY_PROBLEM_LIST)?;

    use openehr::am::{Archetype, parse_definition, validate_against_archetype};
    use openehr::path::Pathable;

    // The `definition` section of an archetype: a problem list must hold one
    // diagnosis.
    let definition = parse_definition(
        "EVALUATION[id1] matches {
            data matches {
                ITEM_LIST[id2] matches {
                    items cardinality matches {1..*; unordered} matches {
                        ELEMENT[id3] occurrences matches {1}
                    }
                }
            }
        }",
    )?;
    let archetype = Archetype::new(id, definition, terminology)?;

    // A record with an empty list is a valid EVALUATION, and not conformant.
    assert!(empty.validate().is_empty());
    let report = validate_against_archetype(&archetype, empty.as_node());
    assert!(!report.is_conformant());
    // /data[id2]/items: openEHR-EHR-EVALUATION.problem.v1 does not satisfy Existence
    Ok(())
}

/// Root `README.md` fragment 11.
#[allow(clippy::items_after_statements)]
#[test]
fn generating_ddl() {
    use openehr_postgresql::PostgresqlDialect;
    use openehr_store::ddl_script;

    println!("{}", ddl_script(&PostgresqlDialect));
}
