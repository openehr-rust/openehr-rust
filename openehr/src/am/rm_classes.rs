//! Which Reference Model class inherits from which (`K15.41`), and which
//! attributes each has (`K15.20`).
//!
//! An archetype that allows a `DV_TEXT` allows a `DV_CODED_TEXT`, and one that
//! allows an `EVENT` can only ever meet one of its subclasses, because `EVENT` is
//! abstract.
//!
//! The tables are RM 1.1.0. `openehr-assets/tests/rm_classes.rs` compares them with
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

/// Whether the Reference Model gives `class` this attribute, itself or by way of
/// a class it inherits from. `None` for a class this version of the model does not
/// define.
///
/// Only what the model stores is an attribute. `EVENT.offset`, which archetypes
/// constrain, is a function of two others.
///
/// # Examples
///
/// ```
/// use openehr::am::rm_class_has_attribute;
///
/// assert_eq!(rm_class_has_attribute("POINT_EVENT", "time"), Some(true));
/// assert_eq!(rm_class_has_attribute("POINT_EVENT", "offset"), Some(false));
/// assert_eq!(rm_class_has_attribute("PATIENT", "name"), None);
/// ```
#[must_use]
pub fn rm_class_has_attribute(class: &str, attribute: &str) -> Option<bool> {
    let listed = ATTRIBUTES.iter().any(|(name, _)| *name == class);
    (listed || is_known(class)).then(|| {
        ATTRIBUTES.iter().any(|(owner, attributes)| {
            attributes.contains(&attribute) && rm_class_conforms_to(class, owner)
        })
    })
}

/// The attributes each class states itself, without those it inherits. What
/// `DV_INTERVAL` has from the generic `Interval` is listed as its own.
const ATTRIBUTES: &[(&str, &[&str])] = &[
    (
        "ACTION",
        &[
            "description",
            "instruction_details",
            "ism_transition",
            "time",
        ],
    ),
    (
        "ACTIVITY",
        &["action_archetype_id", "description", "timing"],
    ),
    ("ACTOR", &["languages", "roles"]),
    ("ADDRESS", &["details"]),
    (
        "ADDRESSED_MESSAGE",
        &[
            "addressees",
            "message",
            "sender",
            "sender_reference",
            "urgency",
        ],
    ),
    ("ADMIN_ENTRY", &["data"]),
    ("ARCHETYPED", &["archetype_id", "rm_version", "template_id"]),
    (
        "ATTESTATION",
        &["attested_view", "is_pending", "items", "proof", "reason"],
    ),
    (
        "AUDIT_DETAILS",
        &[
            "change_type",
            "committer",
            "description",
            "system_id",
            "time_committed",
        ],
    ),
    (
        "AUTHORED_RESOURCE",
        &[
            "description",
            "is_controlled",
            "original_language",
            "revision_history",
            "translations",
        ],
    ),
    ("CAPABILITY", &["credentials", "time_validity"]),
    ("CARE_ENTRY", &["guideline_id", "protocol"]),
    (
        "CITATION",
        &["resolved", "source_parent_ref", "source_ref", "source_type"],
    ),
    ("CLUSTER", &["items"]),
    (
        "CODE_PHRASE",
        &["code_string", "preferred_term", "terminology_id"],
    ),
    (
        "COMPOSITION",
        &[
            "category",
            "composer",
            "content",
            "context",
            "language",
            "territory",
        ],
    ),
    ("CONSUMABLE_USE", &["amount"]),
    ("CONTACT", &["addresses", "time_validity"]),
    ("CONTRIBUTION", &["audit", "uid", "versions"]),
    ("DV_ABSOLUTE_QUANTITY", &["accuracy"]),
    ("DV_AMOUNT", &["accuracy", "accuracy_is_percent"]),
    ("DV_BOOLEAN", &["value"]),
    ("DV_CODED_TEXT", &["defining_code"]),
    (
        "DV_COUNT",
        &["magnitude", "normal_range", "other_reference_ranges"],
    ),
    ("DV_DATE", &["value"]),
    ("DV_DATE_TIME", &["value"]),
    ("DV_DURATION", &["value"]),
    ("DV_ENCAPSULATED", &["charset", "language"]),
    ("DV_IDENTIFIER", &["assigner", "id", "issuer", "type"]),
    (
        "DV_INTERVAL",
        &[
            "lower",
            "lower_included",
            "lower_unbounded",
            "upper",
            "upper_included",
            "upper_unbounded",
        ],
    ),
    (
        "DV_MULTIMEDIA",
        &[
            "alternate_text",
            "compression_algorithm",
            "data",
            "integrity_check",
            "integrity_check_algorithm",
            "media_type",
            "size",
            "thumbnail",
            "uri",
        ],
    ),
    (
        "DV_ORDERED",
        &["normal_range", "normal_status", "other_reference_ranges"],
    ),
    ("DV_ORDINAL", &["symbol", "value"]),
    ("DV_PARAGRAPH", &["items"]),
    ("DV_PARSABLE", &["formalism", "value"]),
    (
        "DV_PROPORTION",
        &[
            "denominator",
            "normal_range",
            "numerator",
            "other_reference_ranges",
            "precision",
            "type",
        ],
    ),
    ("DV_QUANTIFIED", &["accuracy", "magnitude_status"]),
    (
        "DV_QUANTITY",
        &[
            "magnitude",
            "normal_range",
            "other_reference_ranges",
            "precision",
            "units",
            "units_display_name",
            "units_system",
        ],
    ),
    ("DV_SCALE", &["symbol", "value"]),
    ("DV_STATE", &["is_terminal", "value"]),
    ("DV_TEMPORAL", &["accuracy"]),
    (
        "DV_TEXT",
        &[
            "encoding",
            "formatting",
            "hyperlink",
            "language",
            "mappings",
            "value",
        ],
    ),
    ("DV_TIME", &["value"]),
    ("DV_TIME_SPECIFICATION", &["value"]),
    ("DV_URI", &["value"]),
    (
        "EHR",
        &[
            "compositions",
            "contributions",
            "directory",
            "ehr_access",
            "ehr_id",
            "ehr_status",
            "folders",
            "system_id",
            "time_created",
        ],
    ),
    ("EHR_ACCESS", &["settings"]),
    (
        "EHR_STATUS",
        &["is_modifiable", "is_queryable", "other_details", "subject"],
    ),
    ("ELEMENT", &["null_flavour", "null_reason", "value"]),
    (
        "ENTRY",
        &[
            "encoding",
            "language",
            "other_participations",
            "provider",
            "subject",
            "workflow_id",
        ],
    ),
    ("EVALUATION", &["data"]),
    ("EVENT", &["data", "state", "time"]),
    (
        "EVENT_CONTEXT",
        &[
            "end_time",
            "health_care_facility",
            "location",
            "other_context",
            "participations",
            "setting",
            "start_time",
        ],
    ),
    (
        "EXTRACT",
        &[
            "chapters",
            "participations",
            "request_id",
            "sequence_nr",
            "specification",
            "system_id",
            "time_created",
        ],
    ),
    ("EXTRACT_ACTION_REQUEST", &["action", "request_id", "uid"]),
    ("EXTRACT_CHAPTER", &["items"]),
    (
        "EXTRACT_CONTENT_ITEM",
        &["is_changed", "is_masked", "is_primary", "item"],
    ),
    ("EXTRACT_ENTITY_CHAPTER", &["extract_id_key"]),
    (
        "EXTRACT_ENTITY_MANIFEST",
        &[
            "ehr_id",
            "extract_id_key",
            "item_list",
            "other_ids",
            "subject_id",
        ],
    ),
    ("EXTRACT_ERROR", &["reason", "request_id"]),
    ("EXTRACT_FOLDER", &["items"]),
    ("EXTRACT_MANIFEST", &["entities"]),
    (
        "EXTRACT_PARTICIPATION",
        &["function", "mode", "performer", "time"],
    ),
    ("EXTRACT_REQUEST", &["extract_spec", "uid", "update_spec"]),
    (
        "EXTRACT_SPEC",
        &[
            "criteria",
            "extract_type",
            "include_multimedia",
            "link_depth",
            "manifest",
            "other_details",
            "priority",
            "version_spec",
        ],
    ),
    (
        "EXTRACT_UPDATE_SPEC",
        &[
            "persist_in_server",
            "repeat_period",
            "trigger_events",
            "update_method",
        ],
    ),
    (
        "EXTRACT_VERSION_SPEC",
        &[
            "commit_time_interval",
            "include_all_versions",
            "include_data",
            "include_revision_history",
        ],
    ),
    (
        "FEEDER_AUDIT",
        &[
            "feeder_system_audit",
            "feeder_system_item_ids",
            "original_content",
            "originating_system_audit",
            "originating_system_item_ids",
        ],
    ),
    (
        "FEEDER_AUDIT_DETAILS",
        &[
            "location",
            "other_details",
            "provider",
            "subject",
            "system_id",
            "time",
            "version_id",
        ],
    ),
    ("FOLDER", &["details", "folders", "items"]),
    (
        "GENERIC_CONTENT_ITEM",
        &[
            "author",
            "authorisation_time",
            "authoriser",
            "creation_time",
            "item",
            "item_status",
            "item_type",
            "item_type_version",
            "other_details",
            "system_id",
            "version_id",
            "version_set_id",
        ],
    ),
    ("GENERIC_ENTRY", &["data"]),
    ("GENERIC_ID", &["scheme"]),
    (
        "HISTORY",
        &["duration", "events", "origin", "period", "summary"],
    ),
    ("IMPORTED_VERSION", &["item"]),
    (
        "INSTRUCTION",
        &["activities", "expiry_time", "narrative", "wf_definition"],
    ),
    (
        "INSTRUCTION_DETAILS",
        &["activity_id", "instruction_id", "wf_details"],
    ),
    (
        "INTERVAL_EVENT",
        &["math_function", "sample_count", "width"],
    ),
    (
        "ISM_TRANSITION",
        &["careflow_step", "current_state", "reason", "transition"],
    ),
    ("ITEM_LIST", &["items"]),
    ("ITEM_SINGLE", &["item"]),
    ("ITEM_TABLE", &["rows"]),
    (
        "ITEM_TAG",
        &["key", "owner_id", "target", "target_path", "value"],
    ),
    ("ITEM_TREE", &["items"]),
    ("LINK", &["meaning", "target", "type"]),
    (
        "LOCATABLE",
        &[
            "archetype_details",
            "archetype_node_id",
            "feeder_audit",
            "links",
            "name",
            "uid",
        ],
    ),
    ("LOCATABLE_REF", &["id", "path"]),
    ("MESSAGE", &["audit", "author", "content", "signature"]),
    ("OBJECT_ID", &["value"]),
    ("OBJECT_REF", &["id", "namespace", "type"]),
    ("OBSERVATION", &["data", "state"]),
    ("OPENEHR_CONTENT_ITEM", &["item"]),
    (
        "ORIGINAL_VERSION",
        &[
            "attestations",
            "data",
            "lifecycle_state",
            "other_input_version_uids",
            "preceding_version_uid",
            "uid",
        ],
    ),
    ("PARTICIPATION", &["function", "mode", "performer", "time"]),
    (
        "PARTY",
        &[
            "contacts",
            "details",
            "identities",
            "relationships",
            "reverse_relationships",
        ],
    ),
    ("PARTY_IDENTIFIED", &["identifiers", "name"]),
    ("PARTY_IDENTITY", &["details"]),
    ("PARTY_PROXY", &["external_ref"]),
    ("PARTY_RELATED", &["relationship"]),
    (
        "PARTY_RELATIONSHIP",
        &["details", "source", "target", "time_validity"],
    ),
    ("REFERENCE_RANGE", &["meaning", "range"]),
    ("RESOURCE_ANNOTATIONS", &["documentation"]),
    (
        "RESOURCE_DESCRIPTION",
        &[
            "details",
            "lifecycle_state",
            "original_author",
            "other_contributors",
            "other_details",
            "parent_resource",
            "resource_package_uri",
        ],
    ),
    (
        "RESOURCE_DESCRIPTION_ITEM",
        &[
            "copyright",
            "keywords",
            "language",
            "misuse",
            "original_resource_uri",
            "other_details",
            "purpose",
            "use",
        ],
    ),
    (
        "RESOURCE_USAGE",
        &["actual", "description", "prospective", "reference", "type"],
    ),
    ("RESOURCE_USE", &["cost_data"]),
    ("REVISION_HISTORY", &["items"]),
    ("REVISION_HISTORY_ITEM", &["audits", "version_id"]),
    ("ROLE", &["capabilities", "performer", "time_validity"]),
    ("SECTION", &["items"]),
    ("SERVICE_USE", &["duration", "identifier", "start_time"]),
    ("SYNC_EXTRACT", &["items", "specification"]),
    ("SYNC_EXTRACT_REQUEST", &["specification"]),
    (
        "SYNC_EXTRACT_SPEC",
        &[
            "all_contributions",
            "contribution_list",
            "contributions_since",
            "includes_versions",
        ],
    ),
    ("TERM_MAPPING", &["match", "purpose", "target"]),
    (
        "TRANSLATION_DETAILS",
        &["accreditaton", "author", "language", "other_details"],
    ),
    ("UID", &["value"]),
    ("VERSION", &["commit_audit", "contribution", "signature"]),
    ("VERSIONED_OBJECT", &["owner_id", "time_created", "uid"]),
    ("VERSION_TREE_ID", &["value"]),
    ("VIEW_ITEM", &["meta_data"]),
    ("VIEW_SECTION", &["items"]),
    ("X_CONTRIBUTION", &["audit", "uid", "versions"]),
    (
        "X_VERSIONED_OBJECT",
        &[
            "extract_version_count",
            "owner_id",
            "revision_history",
            "time_created",
            "total_version_count",
            "uid",
            "versions",
        ],
    ),
];
