//! Which Reference Model class inherits from which (`K15.41`).
//!
//! An archetype that allows a `DV_TEXT` allows a `DV_CODED_TEXT`, and one that
//! allows an `EVENT` can only ever meet one of its subclasses, because `EVENT` is
//! abstract.
//!
//! The table is RM 1.1.0. `openehr-assets/tests/rm_classes.rs` compares it with
//! openEHR's own machine-readable model, so an entry wrong or missing fails there.

/// Whether `class` is one of the Reference Model's, as far as the table tells: one
/// that inherits, or that another inherits from.
pub(super) fn is_known(class: &str) -> bool {
    PARENTS
        .iter()
        .any(|(name, parents)| *name == class || parents.contains(&class))
}

/// Each class that inherits from another, with the classes it names as parents.
const PARENTS: &[(&str, &[&str])] = &[
    ("ACCESS_GROUP_REF", &["OBJECT_REF"]),
    ("ACTION", &["CARE_ENTRY"]),
    ("ACTIVITY", &["LOCATABLE"]),
    ("ACTOR", &["PARTY"]),
    ("ADDRESS", &["LOCATABLE"]),
    ("ADMIN_ENTRY", &["ENTRY"]),
    ("AGENT", &["ACTOR"]),
    ("ARCHETYPE_ID", &["OBJECT_ID"]),
    ("ATTESTATION", &["AUDIT_DETAILS"]),
    ("CAPABILITY", &["LOCATABLE"]),
    ("CARE_ENTRY", &["ENTRY"]),
    ("CITATION", &["VIEW_ENTRY"]),
    ("CLUSTER", &["ITEM"]),
    ("COMPOSITION", &["LOCATABLE"]),
    ("CONSUMABLE_USE", &["RESOURCE_USE"]),
    ("CONTACT", &["LOCATABLE"]),
    ("CONTENT_ITEM", &["LOCATABLE"]),
    ("DATA_STRUCTURE", &["LOCATABLE"]),
    ("DATA_VALUE", &["OPENEHR_DEFINITIONS"]),
    ("DV_ABSOLUTE_QUANTITY", &["DV_QUANTIFIED"]),
    ("DV_AMOUNT", &["DV_QUANTIFIED"]),
    ("DV_BOOLEAN", &["DATA_VALUE"]),
    ("DV_CODED_TEXT", &["DV_TEXT"]),
    ("DV_COUNT", &["DV_AMOUNT"]),
    ("DV_DATE", &["DV_TEMPORAL"]),
    ("DV_DATE_TIME", &["DV_TEMPORAL"]),
    ("DV_DURATION", &["DV_AMOUNT"]),
    ("DV_EHR_URI", &["DV_URI"]),
    ("DV_ENCAPSULATED", &["DATA_VALUE"]),
    ("DV_GENERAL_TIME_SPECIFICATION", &["DV_TIME_SPECIFICATION"]),
    ("DV_IDENTIFIER", &["DATA_VALUE"]),
    ("DV_INTERVAL", &["DATA_VALUE"]),
    ("DV_MULTIMEDIA", &["DV_ENCAPSULATED"]),
    ("DV_ORDERED", &["DATA_VALUE"]),
    ("DV_ORDINAL", &["DV_ORDERED"]),
    ("DV_PARAGRAPH", &["DATA_VALUE"]),
    ("DV_PARSABLE", &["DV_ENCAPSULATED"]),
    ("DV_PERIODIC_TIME_SPECIFICATION", &["DV_TIME_SPECIFICATION"]),
    ("DV_PROPORTION", &["PROPORTION_KIND", "DV_AMOUNT"]),
    ("DV_QUANTIFIED", &["DV_ORDERED"]),
    ("DV_QUANTITY", &["DV_AMOUNT"]),
    ("DV_SCALE", &["DV_ORDERED"]),
    ("DV_STATE", &["DATA_VALUE"]),
    ("DV_TEMPORAL", &["DV_ABSOLUTE_QUANTITY"]),
    ("DV_TEXT", &["DATA_VALUE"]),
    ("DV_TIME", &["DV_TEMPORAL"]),
    ("DV_TIME_SPECIFICATION", &["DATA_VALUE"]),
    ("DV_URI", &["DATA_VALUE"]),
    ("EHR_ACCESS", &["LOCATABLE"]),
    ("EHR_STATUS", &["LOCATABLE"]),
    ("ELEMENT", &["ITEM"]),
    ("ENTRY", &["CONTENT_ITEM"]),
    ("EVALUATION", &["CARE_ENTRY"]),
    ("EVENT", &["LOCATABLE"]),
    ("EVENT_CONTEXT", &["PATHABLE"]),
    (
        "EXTERNAL_ENVIRONMENT_ACCESS",
        &["TERMINOLOGY_SERVICE", "MEASUREMENT_SERVICE"],
    ),
    ("EXTRACT", &["LOCATABLE"]),
    ("EXTRACT_ACTION_REQUEST", &["LOCATABLE"]),
    ("EXTRACT_CHAPTER", &["LOCATABLE"]),
    ("EXTRACT_CONTENT_ITEM", &["EXTRACT_ITEM"]),
    ("EXTRACT_ENTITY_CHAPTER", &["EXTRACT_CHAPTER"]),
    ("EXTRACT_FOLDER", &["EXTRACT_ITEM"]),
    ("EXTRACT_ITEM", &["LOCATABLE"]),
    ("EXTRACT_REQUEST", &["LOCATABLE"]),
    ("FOLDER", &["LOCATABLE"]),
    ("FUNCTION", &["ROUTINE"]),
    ("GENERIC_CONTENT_ITEM", &["EXTRACT_CONTENT_ITEM"]),
    ("GENERIC_ENTRY", &["CONTENT_ITEM"]),
    ("GENERIC_ID", &["OBJECT_ID"]),
    ("GROUP", &["ACTOR"]),
    ("HIER_OBJECT_ID", &["UID_BASED_ID"]),
    ("HISTORY", &["DATA_STRUCTURE"]),
    ("IMPORTED_VERSION", &["VERSION"]),
    ("INSTRUCTION", &["CARE_ENTRY"]),
    ("INSTRUCTION_DETAILS", &["PATHABLE"]),
    ("INTERNET_ID", &["UID"]),
    ("INTERVAL_EVENT", &["EVENT"]),
    ("ISM_TRANSITION", &["PATHABLE"]),
    ("ISO_OID", &["UID"]),
    ("ITEM", &["LOCATABLE"]),
    ("ITEM_LIST", &["ITEM_STRUCTURE"]),
    ("ITEM_SINGLE", &["ITEM_STRUCTURE"]),
    ("ITEM_STRUCTURE", &["DATA_STRUCTURE"]),
    ("ITEM_TABLE", &["ITEM_STRUCTURE"]),
    ("ITEM_TREE", &["ITEM_STRUCTURE"]),
    ("LOCATABLE", &["PATHABLE"]),
    ("LOCATABLE_REF", &["OBJECT_REF"]),
    ("OBJECT_VERSION_ID", &["UID_BASED_ID"]),
    ("OBSERVATION", &["CARE_ENTRY"]),
    ("OPENEHR_CONTENT_ITEM", &["EXTRACT_CONTENT_ITEM"]),
    ("OPENEHR_DEFINITIONS", &["BASIC_DEFINITIONS"]),
    ("ORGANISATION", &["ACTOR"]),
    ("ORIGINAL_VERSION", &["VERSION"]),
    ("PARTY", &["LOCATABLE"]),
    ("PARTY_IDENTIFIED", &["PARTY_PROXY"]),
    ("PARTY_IDENTITY", &["LOCATABLE"]),
    ("PARTY_REF", &["OBJECT_REF"]),
    ("PARTY_RELATED", &["PARTY_IDENTIFIED"]),
    ("PARTY_RELATIONSHIP", &["LOCATABLE"]),
    ("PARTY_SELF", &["PARTY_PROXY"]),
    ("PERSON", &["ACTOR"]),
    ("POINT_EVENT", &["EVENT"]),
    ("PROCEDURE", &["ROUTINE"]),
    ("ROLE", &["PARTY"]),
    ("SECTION", &["CONTENT_ITEM"]),
    ("SERVICE_USE", &["RESOURCE_USE"]),
    ("SYNC_EXTRACT", &["MESSAGE_CONTENT"]),
    ("SYNC_EXTRACT_REQUEST", &["MESSAGE_CONTENT"]),
    ("TEMPLATE_ID", &["OBJECT_ID"]),
    ("TERMINOLOGY_ID", &["OBJECT_ID"]),
    (
        "TERMINOLOGY_SERVICE",
        &[
            "OPENEHR_TERMINOLOGY_GROUP_IDENTIFIERS",
            "OPENEHR_CODE_SET_IDENTIFIERS",
        ],
    ),
    ("TUPLE1", &["TUPLE"]),
    ("TUPLE2", &["TUPLE"]),
    ("UID_BASED_ID", &["OBJECT_ID"]),
    ("UUID", &["UID"]),
    ("VERSIONED_COMPOSITION", &["VERSIONED_OBJECT"]),
    ("VERSIONED_EHR_ACCESS", &["VERSIONED_OBJECT"]),
    ("VERSIONED_EHR_STATUS", &["VERSIONED_OBJECT"]),
    ("VERSIONED_FOLDER", &["VERSIONED_OBJECT"]),
    ("VERSIONED_PARTY", &["VERSIONED_OBJECT"]),
    ("VIEW_ENTRY", &["VIEW_ITEM"]),
    ("VIEW_ITEM", &["CONTENT_ITEM"]),
    ("VIEW_SECTION", &["VIEW_ITEM"]),
    ("X_VERSIONED_COMPOSITION", &["X_VERSIONED_OBJECT"]),
    ("X_VERSIONED_EHR_ACCESS", &["X_VERSIONED_OBJECT"]),
    ("X_VERSIONED_EHR_STATUS", &["X_VERSIONED_OBJECT"]),
    ("X_VERSIONED_FOLDER", &["X_VERSIONED_OBJECT"]),
    ("X_VERSIONED_PARTY", &["X_VERSIONED_OBJECT"]),
];

/// Whether an instance of the Reference Model class `class` may stand where
/// `expected` is asked for: the same class, or one that inherits from it.
///
/// Names are compared as written, and generic parameters are not read. A class
/// this version of the Reference Model does not define conforms only to itself.
///
/// # Examples
///
/// ```
/// use openehr::am::rm_class_conforms_to;
///
/// assert!(rm_class_conforms_to("DV_CODED_TEXT", "DV_TEXT"));
/// assert!(rm_class_conforms_to("POINT_EVENT", "EVENT"));
/// assert!(!rm_class_conforms_to("DV_TEXT", "DV_CODED_TEXT"));
/// ```
#[must_use]
pub fn rm_class_conforms_to(class: &str, expected: &str) -> bool {
    class == expected
        || PARENTS
            .binary_search_by_key(&class, |(name, _)| name)
            .is_ok_and(|at| {
                PARENTS[at]
                    .1
                    .iter()
                    .any(|parent| rm_class_conforms_to(parent, expected))
            })
}
