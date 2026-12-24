//! Which Reference Model attributes hold a list (`K15.39`).
//!
//! An archetype need not say so: AOM2 keeps `C_ATTRIBUTE.is_multiple` apart from
//! the optional `cardinality`. A parser that takes the missing keyword to mean a
//! single value refuses a child allowed more than once, and 25 files of openEHR's
//! public collection are written that way (`spec/ambiguities.md`).
//!
//! The table is RM 1.1.0, every class with its inherited attributes.
//! `openehr-assets/tests/rm_containers.rs` compares it, through the parser, with
//! openEHR's own machine-readable model, so an entry wrong or missing fails there.

/// Each attribute that is a container in some class, with those classes.
const CONTAINERS: &[(&str, &[&str])] = &[
    ("activities", &["INSTRUCTION"]),
    ("addressees", &["ADDRESSED_MESSAGE"]),
    ("addresses", &["CONTACT"]),
    ("attestations", &["ORIGINAL_VERSION"]),
    ("audits", &["REVISION_HISTORY_ITEM"]),
    ("capabilities", &["ROLE"]),
    ("chapters", &["EXTRACT"]),
    ("compositions", &["EHR"]),
    (
        "contacts",
        &[
            "ACTOR",
            "AGENT",
            "GROUP",
            "ORGANISATION",
            "PARTY",
            "PERSON",
            "ROLE",
        ],
    ),
    ("content", &["COMPOSITION"]),
    ("contribution_list", &["SYNC_EXTRACT_SPEC"]),
    ("contributions", &["EHR"]),
    ("criteria", &["EXTRACT_SPEC"]),
    ("data", &["DV_MULTIMEDIA"]),
    ("entities", &["EXTRACT_MANIFEST"]),
    ("events", &["HISTORY"]),
    ("feeder_system_item_ids", &["FEEDER_AUDIT"]),
    ("folders", &["EHR", "FOLDER"]),
    ("identifiers", &["PARTY_IDENTIFIED", "PARTY_RELATED"]),
    (
        "identities",
        &[
            "ACTOR",
            "AGENT",
            "GROUP",
            "ORGANISATION",
            "PARTY",
            "PERSON",
            "ROLE",
        ],
    ),
    ("integrity_check", &["DV_MULTIMEDIA"]),
    ("item_list", &["EXTRACT_ENTITY_MANIFEST"]),
    (
        "items",
        &[
            "ATTESTATION",
            "CLUSTER",
            "DV_PARAGRAPH",
            "EXTRACT_CHAPTER",
            "EXTRACT_ENTITY_CHAPTER",
            "EXTRACT_FOLDER",
            "FOLDER",
            "ITEM_LIST",
            "ITEM_TREE",
            "REVISION_HISTORY",
            "SECTION",
            "SYNC_EXTRACT",
            "VIEW_SECTION",
        ],
    ),
    ("keywords", &["RESOURCE_DESCRIPTION_ITEM"]),
    (
        "languages",
        &["ACTOR", "AGENT", "GROUP", "ORGANISATION", "PERSON"],
    ),
    (
        "links",
        &[
            "ACTION",
            "ACTIVITY",
            "ACTOR",
            "ADDRESS",
            "ADMIN_ENTRY",
            "AGENT",
            "CAPABILITY",
            "CARE_ENTRY",
            "CITATION",
            "CLUSTER",
            "COMPOSITION",
            "CONTACT",
            "CONTENT_ITEM",
            "DATA_STRUCTURE",
            "EHR_ACCESS",
            "EHR_STATUS",
            "ELEMENT",
            "ENTRY",
            "EVALUATION",
            "EVENT",
            "EXTRACT",
            "EXTRACT_ACTION_REQUEST",
            "EXTRACT_CHAPTER",
            "EXTRACT_CONTENT_ITEM",
            "EXTRACT_ENTITY_CHAPTER",
            "EXTRACT_FOLDER",
            "EXTRACT_ITEM",
            "EXTRACT_REQUEST",
            "FOLDER",
            "GENERIC_CONTENT_ITEM",
            "GENERIC_ENTRY",
            "GROUP",
            "HISTORY",
            "INSTRUCTION",
            "INTERVAL_EVENT",
            "ITEM",
            "ITEM_LIST",
            "ITEM_SINGLE",
            "ITEM_STRUCTURE",
            "ITEM_TABLE",
            "ITEM_TREE",
            "LOCATABLE",
            "OBSERVATION",
            "OPENEHR_CONTENT_ITEM",
            "ORGANISATION",
            "PARTY",
            "PARTY_IDENTITY",
            "PARTY_RELATIONSHIP",
            "PERSON",
            "POINT_EVENT",
            "ROLE",
            "SECTION",
            "VIEW_ENTRY",
            "VIEW_ITEM",
            "VIEW_SECTION",
        ],
    ),
    ("mappings", &["DV_CODED_TEXT", "DV_TEXT"]),
    ("originating_system_item_ids", &["FEEDER_AUDIT"]),
    ("other_contributors", &["RESOURCE_DESCRIPTION"]),
    ("other_ids", &["EXTRACT_ENTITY_MANIFEST"]),
    ("other_input_version_uids", &["ORIGINAL_VERSION"]),
    (
        "other_participations",
        &[
            "ACTION",
            "ADMIN_ENTRY",
            "CARE_ENTRY",
            "ENTRY",
            "EVALUATION",
            "INSTRUCTION",
            "OBSERVATION",
        ],
    ),
    (
        "other_reference_ranges",
        &[
            "DV_ABSOLUTE_QUANTITY",
            "DV_AMOUNT",
            "DV_COUNT",
            "DV_DATE",
            "DV_DATE_TIME",
            "DV_DURATION",
            "DV_ORDERED",
            "DV_ORDINAL",
            "DV_PROPORTION",
            "DV_QUANTIFIED",
            "DV_QUANTITY",
            "DV_SCALE",
            "DV_TEMPORAL",
            "DV_TIME",
        ],
    ),
    ("participations", &["EVENT_CONTEXT", "EXTRACT"]),
    ("reason", &["ISM_TRANSITION"]),
    (
        "relationships",
        &[
            "ACTOR",
            "AGENT",
            "GROUP",
            "ORGANISATION",
            "PARTY",
            "PERSON",
            "ROLE",
        ],
    ),
    (
        "reverse_relationships",
        &[
            "ACTOR",
            "AGENT",
            "GROUP",
            "ORGANISATION",
            "PARTY",
            "PERSON",
            "ROLE",
        ],
    ),
    (
        "roles",
        &["ACTOR", "AGENT", "GROUP", "ORGANISATION", "PERSON"],
    ),
    ("rows", &["ITEM_TABLE"]),
    ("trigger_events", &["EXTRACT_UPDATE_SPEC"]),
    (
        "versions",
        &[
            "CONTRIBUTION",
            "X_CONTRIBUTION",
            "X_VERSIONED_COMPOSITION",
            "X_VERSIONED_EHR_ACCESS",
            "X_VERSIONED_EHR_STATUS",
            "X_VERSIONED_FOLDER",
            "X_VERSIONED_OBJECT",
            "X_VERSIONED_PARTY",
        ],
    ),
];

/// Names that are a container in one class and a single value in another, so the
/// name alone does not say which.
const DEPENDS_ON_THE_CLASS: &[&str] = &["content", "data", "reason"];

/// The classes in which `attribute` is a container.
fn classes(attribute: &str) -> &'static [&'static str] {
    CONTAINERS
        .iter()
        .find(|(name, _)| *name == attribute)
        .map_or(&[], |(_, classes)| classes)
}

/// Whether `attribute` of `class` is a container. A generic class is looked up
/// without its parameters. `false` for a class or attribute that is not openEHR's.
pub(super) fn is_container(class: &str, attribute: &str) -> bool {
    let class = class.split('<').next().unwrap_or(class);
    classes(attribute).contains(&class)
}

/// Whether `attribute` is a container in every class that has it: what can be
/// said when a differential path leaves the owning class unresolved (`K15.11`).
pub(super) fn is_always_a_container(attribute: &str) -> bool {
    !classes(attribute).is_empty() && !DEPENDS_ON_THE_CLASS.contains(&attribute)
}
