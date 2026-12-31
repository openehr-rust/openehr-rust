//! The suite every engine runs.
//!
//! # Why the tests live here and not in each engine crate
//!
//! Because a test copied five times is a test that agrees with itself four
//! times and drifts once. The sibling FHIR monorepo in this repository records
//! the consequence: its concurrency and redaction suites existed only for
//! `PostgreSQL`, and porting them to two more engines immediately found three
//! defects that had been shipping — one of them in a port already advertised at
//! Store level.
//!
//! So the suite is written once, takes a [`Store`], and is called from each
//! engine's own test target against a real connection.

use crate::dialect::Dialect;
use crate::error::Result;
use crate::store::Store;
use openehr::base::{GenericId, HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
use openehr::rm::common::{
    Archetyped, AuditDetails, CommitError, Contribution, LocatableAttrs, OriginalVersion,
    PartyIdentified, PartySelf, Version, VersionedObject,
};
use openehr::rm::data_types::{CodePhrase, DvDateTime, MagnitudeStatus};
use openehr::rm::ehr::{Composition, Ehr, EhrStatus};
use openehr::terminology::{audit_change_type, composition_category, version_lifecycle_state};

/// The record identifier the suite uses.
pub const RECORD: &str = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B";
/// The `EHR_STATUS` versioned object's own container identifier.
///
/// Deliberately distinct from `RECORD`. Earlier this fixture gave
/// `EHR.ehr_status` the EHR's own id (`RECORD`) — the same identifier
/// `sample_version`'s compositions use as *their* container — which was inert
/// as long as nothing ever looked up "whatever is committed at the container
/// `EHR.ehr_status` names". `ehr_is_modifiable` (`db:H5.17`) does exactly that
/// lookup, and with one uid naming two unrelated containers it read back a
/// composition's own JSON and tried to parse it as an `EhrStatus`. Real
/// `VERSIONED_OBJECT`s never share a uid across kinds; the fixture now
/// doesn't either.
pub const EHR_STATUS_RECORD: &str = "5B1FBA00-6C2E-4E9B-9A9C-DDEDD8B87C43";
/// The committing system the suite uses.
pub const SYSTEM: &str = "ehr1.example.org";
/// The contribution the sample versions name as theirs. A commit into any other
/// takes the version through [`in_contribution`] (`db:H5.22`).
pub const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";

fn sample_reference() -> ObjectRef {
    ObjectRef::new(
        "local",
        "CONTRIBUTION",
        ObjectId::HierObjectId(HierObjectId::from_uid_str(CONTRIBUTION).expect("literal")),
    )
    .expect("literal")
}

/// Builds the suite's EHR.
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_ehr() -> Ehr {
    let uid = HierObjectId::from_uid_str(RECORD).expect("literal");
    // openEHR requires these to name the versioned containers, not the record
    // (`EHR.Ehr_status_valid`, `Ehr_access_valid`). This fixture built both as
    // "EHR" from the day it was written, and nothing checked — see `lib:A-21`.
    // The `EHR_STATUS` container is `EHR_STATUS_RECORD`, not `RECORD` itself —
    // see that constant's own comment for why the two must differ.
    let status = ObjectRef::new(
        "local",
        "VERSIONED_EHR_STATUS",
        ObjectId::HierObjectId(HierObjectId::from_uid_str(EHR_STATUS_RECORD).expect("literal")),
    )
    .expect("literal");
    let access = ObjectRef::new(
        "local",
        "VERSIONED_EHR_ACCESS",
        ObjectId::HierObjectId(uid.clone()),
    )
    .expect("literal");
    Ehr::new(
        HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").expect("literal"),
        uid,
        status,
        access,
        DvDateTime::new("2026-08-01T09:00:00Z").expect("literal"),
    )
    .expect("literal")
}

/// Builds a valid composition.
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_composition(name: &str) -> Composition {
    Composition::new(
        LocatableAttrs::named(name, "openEHR-EHR-COMPOSITION.encounter.v1")
            .expect("literal")
            .with_archetype_details(
                Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").expect("literal"),
            ),
        composition_category::EVENT,
        PartyIdentified::named("Dr A Nurse")
            .expect("literal")
            .into(),
        CodePhrase::new("ISO_639-1", "en").expect("literal"),
        CodePhrase::new("ISO_3166-1", "GB").expect("literal"),
    )
    .expect("literal")
}

/// An OPT 1.4 template for [`sample_composition`], which must have the name
/// `name` (`db:H5.26`).
#[must_use]
pub fn sample_template(template_id: &str, name: &str) -> String {
    let once = |tag: &str| {
        format!(
            "<{tag}><lower_included>true</lower_included><upper_included>true</upper_included>\
             <lower_unbounded>false</lower_unbounded><upper_unbounded>false</upper_unbounded>\
             <lower>1</lower><upper>1</upper></{tag}>"
        )
    };
    let attribute = |attribute: &str, child: &str| {
        format!(
            "<attributes xsi:type=\"C_SINGLE_ATTRIBUTE\">\
             <rm_attribute_name>{attribute}</rm_attribute_name>{}{child}</attributes>",
            once("existence")
        )
    };
    let object = |kind: &str, class: &str, inner: &str| {
        format!(
            "<children xsi:type=\"{kind}\"><rm_type_name>{class}</rm_type_name>{}<node_id/>{inner}</children>",
            once("occurrences")
        )
    };
    let text = format!("<item xsi:type=\"C_STRING\"><list>{name}</list></item>");
    let value = attribute("value", &object("C_PRIMITIVE_OBJECT", "STRING", &text));
    let named = attribute("name", &object("C_COMPLEX_OBJECT", "DV_TEXT", &value));
    format!(
        "<template xmlns=\"http://schemas.openehr.org/v1\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
         <language><terminology_id><value>ISO_639-1</value></terminology_id>\
         <code_string>en</code_string></language>\
         <template_id><value>{template_id}</value></template_id><concept>c</concept>\
         <definition><rm_type_name>COMPOSITION</rm_type_name>{}<node_id>at0000</node_id>{named}\
         <archetype_id><value>openEHR-EHR-COMPOSITION.encounter.v1</value></archetype_id>\
         <template_id><value>{template_id}</value></template_id>\
         <term_definitions code=\"at0000\"><items id=\"text\">Encounter</items></term_definitions>\
         </definition></template>",
        once("occurrences")
    )
}

/// Builds a version of the sample composition.
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_version(n: u32, preceding: Option<u32>, minute: u32) -> Version<Composition> {
    sample_version_for_system(n, preceding, minute, SYSTEM)
}

/// Builds a version attributed to a particular creating system.
///
/// This variant exists for the two-system concurrency case. Two writers can
/// independently choose the same tree position while producing distinct
/// version UIDs, which exercises the tree-position constraint rather than the
/// primary key.
///
/// # Panics
///
/// Never: the fixed fixture identifiers and timestamp are known to parse. The
/// caller must supply a valid `creating_system_id` for an object version UID.
#[must_use]
pub fn sample_version_for_system(
    n: u32,
    preceding: Option<u32>,
    minute: u32,
    creating_system_id: &str,
) -> Version<Composition> {
    sample_version_at(
        n,
        preceding,
        &format!("2026-08-01T09:{minute:02}:00Z"),
        creating_system_id,
        SYSTEM,
    )
}

fn sample_version_at(
    n: u32,
    preceding: Option<u32>,
    committed: &str,
    creating_system_id: &str,
    preceding_system_id: &str,
) -> Version<Composition> {
    let version_id = |v: u32, system: &str| -> ObjectVersionId {
        format!("{RECORD}::{system}::{v}")
            .parse()
            .expect("fixture creating system")
    };
    let audit = AuditDetails::new(
        creating_system_id,
        DvDateTime::new(committed).expect("fixture time"),
        if preceding.is_none() {
            audit_change_type::CREATION
        } else {
            audit_change_type::AMENDMENT
        },
        PartyIdentified::named("Dr A Nurse")
            .expect("literal")
            .into(),
    )
    .expect("literal");
    OriginalVersion::new(
        version_id(n, creating_system_id),
        preceding.map(|v| version_id(v, preceding_system_id)),
        version_lifecycle_state::COMPLETE,
        Some(sample_composition(&format!("Encounter {n}"))),
        audit,
        sample_reference(),
    )
    .expect("literal")
    .into()
}

/// Builds the suite's contribution.
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_contribution(uid: &str, versions: &[u32]) -> Contribution {
    Contribution::from_version_ids(
        HierObjectId::from_uid_str(uid).expect("literal"),
        versions
            .iter()
            .map(|v| format!("{RECORD}::{SYSTEM}::{v}").parse().expect("literal"))
            .collect(),
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new("2026-08-01T09:05:00Z").expect("literal"),
            audit_change_type::CREATION,
            PartyIdentified::named("Dr A Nurse")
                .expect("literal")
                .into(),
        )
        .expect("literal"),
    )
    .expect("literal")
}

/// A contribution declaring exactly `versions` (full `OBJECT_VERSION_ID`s),
/// for a story whose versions are not [`sample_contribution`]'s composition
/// versions of [`RECORD`] (`db:H5.22`: a commit must be declared).
///
/// # Panics
///
/// If a version id does not parse, which is a fixture bug.
#[must_use]
pub fn sample_contribution_declaring(uid: &str, versions: &[String]) -> Contribution {
    Contribution::from_version_ids(
        HierObjectId::from_uid_str(uid).expect("literal"),
        versions
            .iter()
            .map(|v| v.parse().expect("fixture version uid"))
            .collect(),
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new("2026-08-01T09:05:00Z").expect("literal"),
            audit_change_type::CREATION,
            PartyIdentified::named("Dr A Nurse")
                .expect("literal")
                .into(),
        )
        .expect("literal"),
    )
    .expect("literal")
}

/// The composition version `n` of [`RECORD`], as [`sample_version`] makes it.
#[must_use]
pub fn composition_version_uid(n: u32) -> String {
    format!("{RECORD}::{SYSTEM}::{n}")
}

/// The status version `n`, as [`sample_ehr_status_version`] makes it.
#[must_use]
pub fn status_version_uid(n: u32) -> String {
    format!("{EHR_STATUS_RECORD}::{SYSTEM}::{n}")
}

/// A contribution declaring composition versions `compositions` and status
/// versions `statuses`.
#[must_use]
pub fn sample_contribution_of(uid: &str, compositions: &[u32], statuses: &[u32]) -> Contribution {
    let versions: Vec<String> = compositions
        .iter()
        .map(|n| composition_version_uid(*n))
        .chain(statuses.iter().map(|n| status_version_uid(*n)))
        .collect();
    sample_contribution_declaring(uid, &versions)
}

/// Builds a sample `EHR_STATUS`.
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_ehr_status(is_modifiable: bool) -> EhrStatus {
    EhrStatus::new(
        LocatableAttrs::named("EHR Status", "openEHR-EHR-EHR_STATUS.generic.v1")
            .expect("literal")
            .with_archetype_details(
                Archetyped::new("openEHR-EHR-EHR_STATUS.generic.v1", "1.0.0").expect("literal"),
            ),
        PartySelf::anonymous(),
        true,
        is_modifiable,
    )
}

/// Builds a version of the sample `EHR_STATUS`.
///
/// The container's own id is `EHR_STATUS_RECORD`, matching the `ObjectRef`
/// [`sample_ehr`] gives `EHR.ehr_status` — not `RECORD`, which names the EHR
/// itself and, separately, the container `sample_version`'s compositions use.
/// [`Store::commit_ehr_status`] enforces that match
/// ([`crate::require_ehr_status_container`]).
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn sample_ehr_status_version(
    n: u32,
    preceding: Option<u32>,
    minute: u32,
    is_modifiable: bool,
) -> Version<EhrStatus> {
    let id = |v: u32| -> ObjectVersionId {
        format!("{EHR_STATUS_RECORD}::{SYSTEM}::{v}")
            .parse()
            .expect("literal")
    };
    let audit = AuditDetails::new(
        SYSTEM,
        DvDateTime::new(&format!("2026-08-01T09:{minute:02}:00Z")).expect("literal"),
        if preceding.is_none() {
            audit_change_type::CREATION
        } else {
            audit_change_type::AMENDMENT
        },
        PartyIdentified::named("Dr A Nurse")
            .expect("literal")
            .into(),
    )
    .expect("literal");
    OriginalVersion::new(
        id(n),
        preceding.map(id),
        version_lifecycle_state::COMPLETE,
        Some(sample_ehr_status(is_modifiable)),
        audit,
        sample_reference(),
    )
    .expect("literal")
    .into()
}

/// Runs every store test against one engine.
///
/// Each engine's test target calls this with a connected, empty store. Every
/// assertion states the failure it guards, because a suite shared by five
/// engines is one nobody owns unless it explains itself.
///
/// # Errors
///
/// Returns the first engine error. A conformance failure panics instead, so the
/// assertion message names what broke.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion — that is the test
/// reporting, not a defect in this function.
// Long on purpose: this is one narrative of a record's life — create, commit,
// refuse, read back, time-travel, index — and splitting it into a dozen
// helpers would hide the order, which is itself part of what is being tested.
#[allow(clippy::too_many_lines)]
pub fn run<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;

    // Installing twice must be safe: a deployment runs migrations on every
    // boot, and a schema installer that only works once is one that fails on
    // the second pod.
    store.install()?;

    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;

    let round_tripped = store.get_ehr(&ehr_id)?;
    // The whole record, not just its id. This compared `ehr_id` alone while
    // its message claimed a round trip, and the gap hid `lib:A-21`: the fixture
    // built `ehr_status` and `ehr_access` with type `"EHR"`, the store read them
    // back as `VERSIONED_EHR_STATUS` and `VERSIONED_EHR_ACCESS`, and the
    // reference type changed silently on every round trip.
    assert_eq!(round_tripped, ehr, "{engine}: an EHR did not round-trip");

    // A second create must conflict rather than overwrite. Overwriting an EHR
    // silently rebases every version in it.
    assert!(
        matches!(
            store.create_ehr(&ehr),
            Err(crate::StoreError::Conflict { .. })
        ),
        "{engine}: creating an EHR twice did not conflict"
    );

    let contribution_uid = "22222222-3333-4444-5555-666666666666";
    store.create_contribution(&ehr_id, &sample_contribution(contribution_uid, &[1, 2]))?;

    // --- the commit rules, which are the reason this suite exists -----------
    let first = store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(1, None, 5), contribution_uid),
        contribution_uid,
    )?;
    assert!(
        first.created_container,
        "{engine}: first commit did not create a container"
    );

    // A duplicate version id.
    assert!(
        matches!(
            store.commit_composition(
                &ehr_id,
                &in_contribution(&sample_version(1, None, 6), contribution_uid),
                contribution_uid
            ),
            Err(crate::StoreError::Commit(CommitError::DuplicateVersion))
        ),
        "{engine}: a duplicate version id was accepted"
    );

    // A successor claiming no predecessor.
    //
    // Built by deserialization, because `sample_version(2, None, ..)` no longer
    // *exists*: `OriginalVersion::new` refuses it as of `lib:A-23`. That is the
    // point — the shape is now unconstructible through the constructor and
    // still arrives over the wire, which is exactly the path that was
    // unchecked. Deserialization stays lenient by design (`lib:J9.9`), so this
    // is how a caller's bad JSON reaches a store.
    let rootless = |container: &str| -> Version<Composition> {
        let mut value: serde_json::Value =
            serde_json::to_value(sample_version(2, Some(1), 7)).expect("the fixture serialises");
        value
            .as_object_mut()
            .expect("a version is an object")
            .remove("preceding_version_uid");
        serde_json::from_str(
            &serde_json::to_string(&value)
                .expect("json")
                .replace(RECORD, container),
        )
        .expect("deserialization is lenient by design")
    };

    // Into an **empty** container. The assertion after this covers the same
    // shape once a head exists, and that was the only one there was — so
    // committing version 2 into a container with nothing in it succeeded, and
    // produced a history whose first entry says it is not the first.
    assert!(
        matches!(
            store.commit_composition(
                &ehr_id,
                &in_contribution(
                    &rootless("3F2504E0-4F89-11D3-9A0C-0305E82C3301"),
                    contribution_uid
                ),
                contribution_uid
            ),
            Err(crate::StoreError::Invalid(_))
        ),
        "{engine}: a rootless successor was accepted into an empty container"
    );

    // And where a head does exist. Refused by the version's own invariant now
    // rather than by the head comparison, so the message changes; what matters
    // is that it is still refused.
    assert!(
        matches!(
            store.commit_composition(
                &ehr_id,
                &in_contribution(&rootless(RECORD), contribution_uid),
                contribution_uid
            ),
            Err(crate::StoreError::Invalid(_)
                | crate::StoreError::Commit(CommitError::PrecedingVersionMismatch))
        ),
        "{engine}: a rootless successor was accepted"
    );

    let second = store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(2, Some(1), 10), contribution_uid),
        contribution_uid,
    )?;
    assert!(!second.created_container);

    // The concurrent-write case: two clients both read version 1 and both write
    // version 3 against it. openEHR's answer is a branch, not a silent
    // overwrite, so the store must refuse and let the caller decide.
    assert!(
        matches!(
            store.commit_composition(
                &ehr_id,
                &in_contribution(&sample_version(3, Some(1), 12), contribution_uid),
                contribution_uid
            ),
            Err(crate::StoreError::Commit(CommitError::NotLatest))
        ),
        "{engine}: a stale predecessor was accepted — concurrent writes are being lost"
    );

    // --- reads ---------------------------------------------------------------
    let container = HierObjectId::from_uid_str(RECORD)?;
    let latest = store.latest_version(&container)?;
    assert_eq!(latest.trunk_version, 2, "{engine}: wrong head version");

    let all = store.all_versions(&container)?;
    assert_eq!(all.len(), 2, "{engine}: wrong version count");
    assert_eq!(
        all[0].trunk_version, 1,
        "{engine}: all_versions must be oldest first (V8.7a)"
    );

    let by_id: ObjectVersionId = format!("{RECORD}::{SYSTEM}::1").parse()?;
    let one = store.get_version(&by_id)?;
    assert_eq!(one.uid, by_id.to_string());
    assert_eq!(
        one.branch_number, None,
        "{engine}: the SQL trunk sentinel leaked into branch_number"
    );
    assert_eq!(
        one.branch_version, None,
        "{engine}: the SQL trunk sentinel leaked into branch_version"
    );
    assert!(one.data_json.is_some(), "{engine}: content was not stored");
    assert!(!one.is_deleted);
    assert_eq!(one.audit_change_type_code, audit_change_type::CREATION);
    assert_eq!(
        one.audit_time_committed.text, "2026-08-01T09:05:00Z",
        "{engine}: the authoritative lexical form of a commit time was altered"
    );
    assert!(
        one.audit_time_committed.utc_seconds.is_some(),
        "{engine}: an anchored instant produced no derived value"
    );

    // Time travel. At 09:07 the record was at version 1; at 09:20 at version 2.
    let at_0907 = store.version_at_time(&container, &DvDateTime::new("2026-08-01T09:07:00Z")?)?;
    assert_eq!(
        at_0907.trunk_version, 1,
        "{engine}: version_at_time went forwards"
    );
    let at_0920 = store.version_at_time(&container, &DvDateTime::new("2026-08-01T09:20:00Z")?)?;
    assert_eq!(at_0920.trunk_version, 2);
    // Before the first commit there was no version. "No version yet" and "the
    // earliest version" are different answers, and a caller reconstructing what
    // a clinician saw needs the difference.
    assert!(
        matches!(
            store.version_at_time(&container, &DvDateTime::new("2026-08-01T08:00:00Z")?),
            Err(crate::StoreError::NotFound { .. })
        ),
        "{engine}: version_at_time invented a version before the record existed"
    );

    // --- the index -----------------------------------------------------------
    let found =
        store.find_compositions_by_archetype(&ehr_id, "openEHR-EHR-COMPOSITION.encounter.v1")?;
    assert_eq!(
        found.len(),
        2,
        "{engine}: archetype index did not find both versions"
    );
    assert_eq!(found[0].category_code, composition_category::EVENT);
    assert_eq!(found[0].language_code, "en");
    assert_eq!(found[0].composer_name.as_deref(), Some("Dr A Nurse"));

    let none =
        store.find_compositions_by_archetype(&ehr_id, "openEHR-EHR-COMPOSITION.report.v1")?;
    assert!(
        none.is_empty(),
        "{engine}: archetype index matched the wrong archetype"
    );

    // R4.10: rebuild every returned index row from the canonical JSON read
    // back from the engine. The document in storage, not the original Rust
    // value, must remain the complete source for every projected fact.
    for stored_index in &found {
        let version_uid: ObjectVersionId = stored_index.version_uid.parse()?;
        let stored_version = store.get_version(&version_uid)?;
        let data_json = stored_version.data_json.as_deref().unwrap_or_else(|| {
            panic!(
                "{engine}: indexed version {} has no stored composition",
                stored_index.version_uid
            )
        });
        let composition: Composition = serde_json::from_str(data_json)?;
        let rebuilt = crate::record::CompositionIndexRow::project(
            &stored_index.version_uid,
            &stored_index.ehr_id,
            &composition,
        )?;
        assert_eq!(
            &rebuilt, stored_index,
            "{engine}: an index row cannot be reproduced from its stored canonical JSON"
        );
    }

    // --- the tamper-evidence chain (M3.16) -----------------------------------
    //
    // Here rather than in one engine's own tests. These assertions were written
    // against SQLite first and left there, which would have let a second engine
    // pass `run` while chaining nothing at all — the failure this module's
    // header is about, in the module itself.
    let chained = store.all_versions(&container)?;
    assert!(
        chained.len() >= 2,
        "{engine}: the chain assertions need at least two versions"
    );
    assert_eq!(
        chained[0].chain.previous, [0u8; 32],
        "{engine}: the first version must link to the genesis digest"
    );
    for pair in chained.windows(2) {
        assert_eq!(
            pair[1].chain.previous, pair[0].chain.digest,
            "{engine}: version {} does not link to {}",
            pair[1].uid, pair[0].uid
        );
    }
    for row in &chained {
        assert_ne!(
            row.chain.digest, [0u8; 32],
            "{engine}: a version has no chain digest"
        );
        assert_ne!(
            row.chain.content, row.chain.digest,
            "{engine}: the content digest and the entry digest must differ"
        );
    }

    // --- tamper detection, over the rows the engine actually returned --------
    //
    // The assertions above check that the chain *links*. That is a claim about
    // the writer. `PR12.12` asks for a different one: that altering a stored
    // row is **detected** — a claim about the detector, which a well-formed
    // chain over rows nobody has tried to corrupt says nothing about.
    //
    // Corrupting a row is engine-specific: it means getting past the
    // append-only triggers of `M3.17`, which each engine spells its own way.
    // So the corruption lives in each engine crate and the *judgement* lives
    // here, which is the same division as the rest of this module. What is
    // asserted here is that an untampered history verifies — the other half,
    // and the one that fails first if `verify_versions` is wrong about the
    // canonical bytes.
    let verdict = crate::integrity::verify_versions(&chained, &[]);
    assert!(
        verdict.is_intact(),
        "{engine}: a freshly written history did not verify: {verdict:?}"
    );
    // Unkeyed rather than Verified, and the suite says so out loud. Nothing
    // signed these entries, so the chain detects an edit by someone who cannot
    // recompute a digest and not one by an attacker holding the database. A
    // suite that accepted `Verified` here would be accepting a claim no key
    // backs.
    assert_eq!(
        verdict,
        crate::integrity::Integrity::Unkeyed,
        "{engine}: an unsigned chain must not report as Verified"
    );

    // A deleted version carries no content and is hashed as canonical `null`.
    // If `verify_versions` got that wrong, every deletion in every record would
    // report as altered — a false accusation against exactly the rows an
    // investigation looks at hardest. Cheap to assert, and it has to be here
    // rather than in a unit test because it depends on what the *engine*
    // returns for a NULL `data_json`.
    assert!(
        chained.iter().any(|row| row.data_json.is_some()),
        "{engine}: the fixture must include content for the digest to cover"
    );

    // --- the checkpoint (M3.16c) ---------------------------------------------
    let checkpoint = store.chain_checkpoint(&container)?;
    assert!(
        checkpoint.starts_with(&format!("entries={} ", chained.len())),
        "{engine}: the checkpoint must count the versions it covers: {checkpoint}"
    );
    assert!(
        !checkpoint.contains("Encounter"),
        "{engine}: a checkpoint must carry no clinical content: {checkpoint}"
    );

    // --- the attributes that used to be dropped (D-07) -----------------------
    //
    // The sample carries none of them, so what is asserted is that the columns
    // read back as absent rather than as something invented. A store that
    // returned `Some("")` here would be losing the distinction between "no
    // description" and "an empty one".
    let head = store.latest_version(&container)?;
    assert!(
        head.audit_description.is_none(),
        "{engine}: an absent audit description must read back absent"
    );
    assert!(
        head.signature.is_none(),
        "{engine}: an absent signature must read back absent"
    );
    assert!(
        head.attestations_json.is_none(),
        "{engine}: no attestations must be NULL, not an empty array"
    );
    assert!(
        head.other_input_version_uids_json.is_none(),
        "{engine}: a non-merge must be NULL, not an empty array"
    );

    // --- missing things ------------------------------------------------------
    let absent = HierObjectId::from_uid_str("99999999-9999-4999-8999-999999999999")?;
    assert!(matches!(
        store.get_ehr(&absent),
        Err(crate::StoreError::NotFound { .. })
    ));
    assert!(matches!(
        store.latest_version(&absent),
        Err(crate::StoreError::NotFound { .. })
    ));

    Ok(())
}

/// Checks inclusive historical reads within one UTC second (`db:H5.13`).
/// Run against a fresh store.
///
/// # Errors
///
/// Returns a fixture or database error.
///
/// # Panics
///
/// Panics if a lookup returns the wrong version or invents an earlier one.
pub fn run_fractional_history<S: Store>(store: &mut S) -> Result<()> {
    store.install()?;
    let ehr = sample_ehr();
    store.create_ehr(&ehr)?;
    let contribution = "22222222-3333-4444-5555-666666666666";
    store.create_contribution(
        ehr.ehr_id(),
        &sample_contribution(contribution, &[1, 2, 3, 4, 5, 6, 7]),
    )?;
    let container = HierObjectId::from_uid_str(RECORD)?;
    for (n, committed) in [
        (1, "2026-08-02T00:05:00,100+05:45"),
        (2, "2026-08-01T18:20:00.900Z"),
        (3, "2026-08-01T18:20:00.9000001Z"),
        // Same instant as version 3. Version 5 has a later trunk but an earlier time.
        (4, "2026-08-02T00:05:00.900000100+05:45"),
        (5, "2026-08-01T18:20:00.850Z"),
        (6, "2026-08-01T18:20:01.200Z"),
        (7, "2026-08-01T18:20:02.300"),
    ] {
        let previous = (n > 1).then(|| n - 1);
        store.commit_composition(
            ehr.ehr_id(),
            &in_contribution(
                &sample_version_at(n, previous, committed, SYSTEM, SYSTEM),
                contribution,
            ),
            contribution,
        )?;
    }
    for (query, expected) in [
        ("2026-08-01T18:20:00.099Z", None),
        ("2026-08-01T18:20:00.100Z", Some(1)),
        ("2026-08-01T18:20:00.500Z", Some(1)),
        ("2026-08-01T18:20:00.850Z", Some(5)),
        ("2026-08-02T00:05:00.900+05:45", Some(2)),
        ("2026-08-01T18:20:00.90000009Z", Some(2)),
        ("2026-08-01T18:20:00.9000001Z", Some(4)),
        ("2026-08-01T18:20:01.100Z", Some(4)),
        ("2026-08-01T18:20:03.000Z", Some(6)),
        ("2026-08-01T18:20:03.000", None),
    ] {
        let actual = match store.version_at_time(&container, &DvDateTime::new(query)?) {
            Ok(row) => Some(row.trunk_version),
            Err(crate::StoreError::NotFound { .. }) => None,
            Err(error) => return Err(error),
        };
        assert_eq!(actual, expected, "{query}");
    }
    Ok(())
}

/// An as-of read claims a commit written to the hour or the minute only once
/// every instant it could mean has passed, and until then answers with the
/// version before it (`lib:D3.14`, `lib:A-166`, `db:H5.13`). Run against a fresh
/// store.
///
/// # Errors
///
/// Returns a fixture or database error.
///
/// # Panics
///
/// Panics if a lookup returns a version not yet shown to be committed, or
/// loses the one before it.
pub fn run_partial_history<S: Store>(store: &mut S) -> Result<()> {
    store.install()?;
    let ehr = sample_ehr();
    store.create_ehr(&ehr)?;
    let contribution = "22222222-3333-4444-5555-777777777777";
    store.create_contribution(
        ehr.ehr_id(),
        &sample_contribution(contribution, &[1, 2, 3, 4]),
    )?;
    let container = HierObjectId::from_uid_str(RECORD)?;
    for (n, committed) in [
        (1, "2026-08-01T07:10:00Z"),
        (2, "2026-08-01T09Z"),
        (3, "2026-08-01T11:30+02:00"),
        (4, "2026-08-01T10:15Z"),
    ] {
        let previous = (n > 1).then(|| n - 1);
        store.commit_composition(
            ehr.ehr_id(),
            &in_contribution(
                &sample_version_at(n, previous, committed, SYSTEM, SYSTEM),
                contribution,
            ),
            contribution,
        )?;
    }
    for (query, expected) in [
        ("2026-08-01T07:09:59Z", None),
        // Version 2 is some time in the hour from 09:00.
        ("2026-08-01T09:00:00Z", Some(1)),
        ("2026-08-01T09:20:00Z", Some(1)),
        // Version 3 is 09:30 to 09:31, and 2 may still be to come.
        ("2026-08-01T09:30:30Z", Some(1)),
        ("2026-08-01T09:31:00Z", Some(3)),
        ("2026-08-01T10:00:00Z", Some(3)),
        ("2026-08-01T10:15:59.9Z", Some(3)),
        ("2026-08-01T10:16:00Z", Some(4)),
        ("2026-08-02T00:00:00Z", Some(4)),
    ] {
        let actual = match store.version_at_time(&container, &DvDateTime::new(query)?) {
            Ok(row) => Some(row.trunk_version),
            Err(crate::StoreError::NotFound { .. }) => None,
            Err(error) => return Err(error),
        };
        assert_eq!(actual, expected, "{query}");
    }
    Ok(())
}

/// What [`run_aql_times`] must see refused once encounters D and E exist.
const AQL_TIME_REFUSALS: [&str; 5] = [
    // D is some time in the minute from 09:00.
    "WHERE c/context/start_time/value >= '2026-08-02T09:00:15Z'",
    "WHERE '2026-08-02T09:00:15Z' <= c/context/start_time/value",
    "ORDER BY c/context/start_time/value",
    // No offset, no order; and text that is no time at all.
    "WHERE c/context/start_time/value >= '2026-08-01T08:00:00'",
    "WHERE c/context/start_time/value >= 'yesterday'",
];

/// AQL compares and sorts a time by the instant it names, not by its text, and
/// refuses where the record does not settle the answer (`db:P6.27`, `db:D-57`).
/// Run against a fresh store.
///
/// # Errors
///
/// Returns a fixture or database error.
///
/// # Panics
///
/// Panics if a query leaves out a matching encounter, returns one that does
/// not match, or answers where no order is established.
pub fn run_aql_times<S: Store>(store: &mut S) -> Result<()> {
    use crate::aql::Cell;
    use openehr::aql::{AqlQuery, Literal};
    use openehr::rm::ehr::EventContext;
    use openehr::terminology::setting;
    use std::collections::HashMap;

    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let contribution = "33333333-4444-5555-6666-888888888888";
    // As text these run C, A, B; as instants, B (07:00Z), A (08:30Z), C (12:00Z).
    let encounters = [
        ("A", "2026-08-01T08:30:00Z"),
        ("B", "2026-08-01T09:00:00+02:00"),
        ("C", "2026-08-01T07:00:00-05:00"),
        // Committed last, for `AQL_TIME_REFUSALS`: a time known to the minute.
        ("D", "2026-08-02T09:00Z"),
        ("E", "2026-08-02T09:00:30Z"),
    ];
    let uid = |n: usize| format!("10000000-0000-0000-0000-00000000000{n}::{SYSTEM}::1");
    let declared: Vec<String> = (0..encounters.len()).map(uid).collect();
    store.create_contribution(
        &ehr_id,
        &sample_contribution_declaring(contribution, &declared),
    )?;
    let params = HashMap::from([("ehrUid".to_owned(), Literal::String(ehr_id.to_string()))]);
    let ask = |store: &S, tail: &str| -> Result<Vec<Vec<Cell>>> {
        let query: AqlQuery = format!(
            "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] \
             CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] {tail} LIMIT 10"
        )
        .parse()?;
        Ok(crate::aql::execute(store, &query, &params)?.rows)
    };
    let names = |names: &[&str]| -> Vec<Vec<Cell>> {
        names
            .iter()
            .map(|name| vec![Cell::Str((*name).to_owned())])
            .collect()
    };
    let commit = |store: &mut S, n: usize| -> Result<()> {
        let (name, start) = encounters[n];
        let model = sample_version(1, None, 0);
        let version: Version<Composition> = OriginalVersion::new(
            uid(n).parse()?,
            None,
            version_lifecycle_state::COMPLETE,
            Some(
                sample_composition(name)
                    .with_context(EventContext::new(DvDateTime::new(start)?, setting::HOME)?)?,
            ),
            model.commit_audit().clone(),
            sample_reference(),
        )
        .expect("fixture")
        .into();
        store.commit_composition(
            &ehr_id,
            &in_contribution(&version, contribution),
            contribution,
        )?;
        Ok(())
    };
    for n in 0..3 {
        commit(store, n)?;
    }

    // Both spellings openEHR allows for the path.
    for path in ["c/context/start_time/value", "c/context/start_time"] {
        for (tail, expected) in [
            (format!("ORDER BY {path}"), &["B", "A", "C"][..]),
            (format!("ORDER BY {path} DESC"), &["C", "A", "B"]),
            (
                format!("WHERE {path} >= '2026-08-01T08:00:00Z' ORDER BY {path}"),
                &["A", "C"],
            ),
            (format!("WHERE {path} = '2026-08-01T07:00:00Z'"), &["B"]),
            (format!("WHERE '2026-08-01T08:00:00Z' > {path}"), &["B"]),
            // The day before decides for every one of them.
            (
                format!("WHERE {path} > '2026-07-31' ORDER BY {path}"),
                &["B", "A", "C"],
            ),
        ] {
            assert_eq!(ask(store, &tail)?, names(expected), "{engine}: {tail}");
        }
    }

    commit(store, 3)?;
    commit(store, 4)?;
    for tail in AQL_TIME_REFUSALS {
        let error = ask(store, tail).expect_err(tail);
        assert!(
            matches!(error, crate::StoreError::AqlUnsupported(_)),
            "{engine}: {error}"
        );
        let why = error.to_string();
        assert!(why.contains("c/context/start_time/value"), "{why}");
        assert!(!why.contains("yesterday"), "a value was echoed: {why}");
    }
    Ok(())
}

/// Proves that a valid non-English openEHR rubric reaches storage unchecked,
/// while the same text explicitly declared English is still refused
/// (`lib:D3.7a`, `lib:A-81`). Run against a fresh store.
///
/// # Errors
///
/// Returns a fixture or database error.
///
/// # Panics
///
/// Panics if the store rejects the Spanish record or accepts the English
/// negative control.
pub fn run_language_validation<S: Store>(store: &mut S) -> Result<()> {
    const CONTAINER: &str = "10000000-0000-0000-0000-000000000081";
    const CONTRIBUTION: &str = "81000000-0000-0000-0000-000000000001";

    store.install()?;
    let ehr = sample_ehr();
    store.create_ehr(&ehr)?;

    let version_id = |n| -> ObjectVersionId {
        format!("{CONTAINER}::{SYSTEM}::{n}")
            .parse()
            .expect("fixture")
    };
    store.create_contribution(
        ehr.ehr_id(),
        &Contribution::from_version_ids(
            HierObjectId::from_uid_str(CONTRIBUTION).expect("fixture"),
            vec![version_id(1), version_id(2)],
            AuditDetails::new(
                SYSTEM,
                DvDateTime::new("2026-08-01T10:00:00Z").expect("fixture"),
                audit_change_type::CREATION,
                PartyIdentified::named("Dra Ejemplo")
                    .expect("fixture")
                    .into(),
            )
            .expect("fixture"),
        )
        .expect("fixture"),
    )?;

    let composition = |language: &str| -> Composition {
        serde_json::from_str(&format!(
            r#"{{
              "_type":"COMPOSITION",
              "name":{{"value":"Encuentro"}},
              "archetype_node_id":"openEHR-EHR-COMPOSITION.encounter.v1",
              "archetype_details":{{"archetype_id":{{"value":"openEHR-EHR-COMPOSITION.encounter.v1"}},"rm_version":"1.1.0"}},
              "language":{{"terminology_id":{{"value":"ISO_639-1"}},"code_string":"{language}"}},
              "territory":{{"terminology_id":{{"value":"ISO_3166-1"}},"code_string":"ES"}},
              "category":{{"value":"evento","defining_code":{{"terminology_id":{{"value":"openehr"}},"code_string":"433"}}}},
              "composer":{{"_type":"PARTY_IDENTIFIED","name":"Dra Ejemplo"}}
            }}"#
        ))
        .expect("fixture")
    };
    let owner = ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr.ehr_id().clone()))
        .expect("fixture");
    // The change type is passed rather than derived from `n`: no store checks
    // it, so a derived one was a branch no test could see change.
    let version = |n, language: &str, change_type| -> Version<Composition> {
        OriginalVersion::new(
            version_id(n),
            (n > 1).then(|| version_id(n - 1)),
            version_lifecycle_state::COMPLETE,
            Some(composition(language)),
            AuditDetails::new(
                SYSTEM,
                DvDateTime::new(&format!("2026-08-01T10:0{n}:00Z")).expect("fixture"),
                change_type,
                PartyIdentified::named("Dra Ejemplo")
                    .expect("fixture")
                    .into(),
            )
            .expect("fixture"),
            owner.clone(),
        )
        .expect("fixture")
        .into()
    };

    store.commit_composition(
        ehr.ehr_id(),
        &in_contribution(&version(1, "es", audit_change_type::CREATION), CONTRIBUTION),
        CONTRIBUTION,
    )?;
    assert!(
        matches!(
            store.commit_composition(
                ehr.ehr_id(),
                &in_contribution(
                    &version(2, "en", audit_change_type::AMENDMENT),
                    CONTRIBUTION
                ),
                CONTRIBUTION
            ),
            Err(crate::StoreError::Invalid(_))
        ),
        "{}: accepted Spanish rubric text explicitly declared English",
        store.engine()
    );
    // The same version in the language its text is written in commits. So the
    // refusal above was for the language and nothing else, and it left the
    // container where it was. Without this, any `Invalid` passed: a mutant
    // that gave version 2 the wrong `preceding_version_uid` was refused too,
    // and the check could not tell the two apart (`cargo mutants`,
    // 2026-12-21).
    store.commit_composition(
        ehr.ehr_id(),
        &in_contribution(
            &version(2, "es", audit_change_type::AMENDMENT),
            CONTRIBUTION,
        ),
        CONTRIBUTION,
    )?;
    Ok(())
}

/// Runs the `EHR_STATUS` versioning story against one engine.
///
/// Separate from [`run`] rather than folded into it: this is a different
/// class's narrative, not another beat in a composition's — `EHR_STATUS`
/// has no `openehr_composition_index` row to check, and this suite is what
/// found out `get_version`/`latest_version`/`all_versions`/`version_at_time`
/// needed no changes at all to serve a second versioned class, because
/// nothing in their own implementation names `Composition` (`M3.35`,
/// `M3.20`).
///
/// # Errors
///
/// Returns the first engine error. A conformance failure panics instead.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_ehr_status<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;

    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;

    let contribution_uid = "33333333-4444-5555-6666-777777777777";
    store.create_contribution(
        &ehr_id,
        &sample_contribution_of(contribution_uid, &[1, 2], &[1, 2]),
    )?;

    // Commit the first version — active, modifiable — and read it back every
    // way the trait offers, none of which was written with `EHR_STATUS` in
    // mind.
    let first = store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(1, None, 10, true),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert!(
        first.created_container,
        "{engine}: first EHR_STATUS commit did not create a container"
    );

    let by_id: ObjectVersionId = format!("{EHR_STATUS_RECORD}::{SYSTEM}::1").parse()?;
    let read = store.get_version(&by_id)?;
    assert_eq!(
        read.uid,
        by_id.to_string(),
        "{engine}: EHR_STATUS did not round-trip through get_version"
    );
    assert!(
        read.data_json.is_some(),
        "{engine}: EHR_STATUS content was not stored"
    );

    let container_uid = HierObjectId::from_uid_str(EHR_STATUS_RECORD)?;
    let latest = store.latest_version(&container_uid)?;
    assert_eq!(
        latest.uid, read.uid,
        "{engine}: latest_version did not find the EHR_STATUS just committed"
    );

    // The same commit rules `commit_composition` enforces, against the same
    // shared check (`check_commit_rules`) — proven here rather than assumed
    // from the fact both call it.
    assert!(
        matches!(
            store.commit_ehr_status(
                &ehr_id,
                &in_contribution(
                    &sample_ehr_status_version(1, None, 11, true),
                    contribution_uid
                ),
                contribution_uid,
            ),
            Err(crate::StoreError::Commit(CommitError::DuplicateVersion))
        ),
        "{engine}: a duplicate EHR_STATUS version id did not refuse"
    );

    // A second version — deactivating the record — and `all_versions`
    // oldest first, exactly as it already is for compositions (`V8.7a`).
    let second = store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(2, Some(1), 20, false),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert!(
        !second.created_container,
        "{engine}: second EHR_STATUS commit created a new container"
    );

    let all = store.all_versions(&container_uid)?;
    assert_eq!(all.len(), 2, "{engine}: wrong EHR_STATUS version count");
    assert_eq!(
        all[0].trunk_version, 1,
        "{engine}: EHR_STATUS all_versions must be oldest first"
    );

    let at_0915 =
        store.version_at_time(&container_uid, &DvDateTime::new("2026-08-01T09:15:00Z")?)?;
    assert_eq!(
        at_0915.trunk_version, 1,
        "{engine}: EHR_STATUS version_at_time went forwards"
    );

    Ok(())
}

/// The `is_modifiable` commit gate (`db:H5.17`): a deactivated `EHR` refuses
/// new content, and a reactivation committed earlier in the same
/// `CONTRIBUTION` is honoured by the very next content commit — the ordering
/// `FerroEHR`'s `#2673` names as the one a naive "check once, up front"
/// implementation gets wrong.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_is_modifiable_gate<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;

    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;

    let contribution_uid = "44444444-5555-6666-7777-888888888888";
    store.create_contribution(
        &ehr_id,
        &sample_contribution_of(contribution_uid, &[1, 2, 3], &[1, 2]),
    )?;

    // No `EHR_STATUS` has ever been committed for this EHR: a freshly created
    // record is modifiable by default, so this commit succeeds.
    store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(1, None, 5), contribution_uid),
        contribution_uid,
    )?;

    // Deactivate. A content commit that follows must now be refused.
    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(1, None, 6, false),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert!(
        matches!(
            store.commit_composition(
                &ehr_id,
                &in_contribution(&sample_version(2, Some(1), 7), contribution_uid),
                contribution_uid
            ),
            Err(crate::StoreError::NotModifiable { .. })
        ),
        "{engine}: a content commit against a deactivated EHR was not refused"
    );

    // Reactivate, then commit content — both within this same contribution,
    // reactivation first. The gate re-reads `is_modifiable` fresh on every
    // call, so this succeeds even though the identical content commit was
    // refused moments earlier, before the reactivation landed.
    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(2, Some(1), 8, true),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    store
        .commit_composition(
            &ehr_id,
            &in_contribution(&sample_version(2, Some(1), 9), contribution_uid),
            contribution_uid,
        )
        .unwrap_or_else(|e| {
            panic!(
                "{engine}: a content commit after reactivation, later in the same \
                 contribution, was refused: {e}"
            )
        });

    Ok(())
}

/// `db:P6.25`, `db:P6.15`: a paged read is the matching slice of the whole
/// result, in the same order, with the true total.
///
/// The pages are compared with the unpaged read rather than with literals, so
/// an engine that pages in SQL and one that uses the default slice are held
/// to the same answer: every page boundary, an empty page past the end,
/// `count` and `offset` at their extremes, and a container the `EHR`
/// does not own.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_paging<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let other = second_ehr();
    store.create_ehr(&other)?;
    let contribution = "66666666-7777-8888-9999-000000000041";
    store.create_contribution(
        &ehr_id,
        &sample_contribution(contribution, &[1, 2, 3, 4, 5]),
    )?;
    // Version, its predecessor, and the hour it was committed at.
    for (n, preceding, hour) in [
        (1, None, 3),
        (2, Some(1), 6),
        (3, Some(2), 9),
        (4, Some(3), 12),
        (5, Some(4), 15),
    ] {
        store.commit_composition(
            &ehr_id,
            &in_contribution(&sample_version(n, preceding, hour), contribution),
            contribution,
        )?;
    }
    let container = HierObjectId::from_uid_str(RECORD).expect("literal");
    let archetype = "openEHR-EHR-COMPOSITION.encounter.v1";
    let all: Vec<String> = store
        .all_versions_in(&ehr_id, &container, "COMPOSITION")?
        .into_iter()
        .map(|row| row.uid)
        .collect();
    let found: Vec<String> = store
        .find_compositions_by_archetype(&ehr_id, archetype)?
        .into_iter()
        .map(|row| row.version_uid)
        .collect();
    assert_eq!(all.len(), 5, "{engine}: fixture");
    assert_eq!(found.len(), 5, "{engine}: fixture");

    for (offset, count) in [
        (0, 2),
        (2, 2),
        (4, 2),
        (5, 2),
        (9, 1),
        (0, 100),
        (1, 0),
        (0, usize::MAX),
        (usize::MAX, 3),
    ] {
        let expect = |whole: &[String]| -> Vec<String> {
            whole.iter().skip(offset).take(count).cloned().collect()
        };
        let page = store.versions_page_in(&ehr_id, &container, "COMPOSITION", offset, count)?;
        assert_eq!(page.total, 5, "{engine}: history total at {offset}/{count}");
        assert_eq!(
            page.rows.into_iter().map(|row| row.uid).collect::<Vec<_>>(),
            expect(&all),
            "{engine}: history page {offset}/{count}"
        );
        let page = store.find_compositions_by_archetype_page(&ehr_id, archetype, offset, count)?;
        assert_eq!(page.total, 5, "{engine}: search total at {offset}/{count}");
        assert_eq!(
            page.rows
                .into_iter()
                .map(|row| row.version_uid)
                .collect::<Vec<_>>(),
            expect(&found),
            "{engine}: search page {offset}/{count}"
        );
    }

    // Scoped as the unpaged read is (`db:H5.18`): another EHR gets NotFound,
    // not an empty page that reads as "no history".
    assert!(
        matches!(
            store.versions_page_in(other.ehr_id(), &container, "COMPOSITION", 0, 10),
            Err(crate::StoreError::NotFound { .. })
        ),
        "{engine}: a paged read of another EHR's container must be NotFound"
    );
    let none = store.find_compositions_by_archetype_page(other.ehr_id(), archetype, 0, 10)?;
    assert_eq!((none.rows.len(), none.total), (0, 0), "{engine}");
    Ok(())
}

/// `db:H5.22` (`db:D-26`): a version is committed only into a contribution
/// of the same `EHR` that declared it, on both write paths, and a refusal
/// writes nothing.
///
/// Cases: a contribution declaring two versions of two containers commits both
/// (one act, several versions). Then a version it did not declare, a
/// contribution that does not exist, and another record's contribution are
/// each refused as `NotInContribution`, and none of them leaves a row.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_contribution_membership<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let other = second_ehr();
    store.create_ehr(&other)?;

    // One act, two versions of two containers: a composition and the status.
    let act = "66666666-7777-8888-9999-000000000051";
    store.create_contribution(&ehr_id, &sample_contribution_of(act, &[1], &[1]))?;
    store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(1, None, 5), act),
        act,
    )?;
    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(&sample_ehr_status_version(1, None, 6, true), act),
        act,
    )?;

    // Another record's contribution, declaring the very version we try.
    let foreign = "66666666-7777-8888-9999-000000000052";
    store.create_contribution(other.ehr_id(), &sample_contribution(foreign, &[2]))?;

    let refused = |result: Result<crate::CommitOutcome>, what: &str| {
        assert!(
            matches!(result, Err(crate::StoreError::NotInContribution { .. })),
            "{engine}: {what} must be refused as NotInContribution, got {result:?}"
        );
    };
    // Not declared: the act named version 1 only.
    refused(
        store.commit_composition(
            &ehr_id,
            &in_contribution(&sample_version(2, Some(1), 7), act),
            act,
        ),
        "an undeclared version",
    );
    refused(
        store.commit_ehr_status(
            &ehr_id,
            &in_contribution(&sample_ehr_status_version(2, Some(1), 8, true), act),
            act,
        ),
        "an undeclared status version",
    );
    // No such contribution.
    refused(
        store.commit_composition(
            &ehr_id,
            &in_contribution(
                &sample_version(2, Some(1), 7),
                "66666666-7777-8888-9999-000000000059",
            ),
            "66666666-7777-8888-9999-000000000059",
        ),
        "an absent contribution",
    );
    // Another record's, although it declares the version.
    refused(
        store.commit_composition(
            &ehr_id,
            &in_contribution(&sample_version(2, Some(1), 7), foreign),
            foreign,
        ),
        "another record's contribution",
    );

    // Nothing was written by any refusal.
    let container = HierObjectId::from_uid_str(RECORD).expect("literal");
    let status = HierObjectId::from_uid_str(EHR_STATUS_RECORD).expect("literal");
    assert_eq!(
        store.all_versions(&container)?.len(),
        1,
        "{engine}: compositions"
    );
    assert_eq!(store.all_versions(&status)?.len(), 1, "{engine}: statuses");
    assert_eq!(
        store.latest_version(&container)?.contribution_uid,
        act,
        "{engine}: the version records its change set"
    );
    Ok(())
}

/// `db:H5.25`: a status version and the contribution declaring it are one
/// change.
///
/// Each part is made to refuse in turn: a contribution id already taken, a
/// version its contribution does not declare, and a version that does not
/// follow the head. After each the history is unchanged, and the contribution
/// id is still free, which the successful amendment at the end proves by
/// reusing it. A record that does not exist is `NotFound`.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_status_amendment<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    let status = HierObjectId::from_uid_str(EHR_STATUS_RECORD).expect("literal");
    let first = "66666666-7777-8888-9999-000000000071";
    let taken = "66666666-7777-8888-9999-000000000072";
    let act = "66666666-7777-8888-9999-000000000073";

    let amend = |store: &mut S, owner: &HierObjectId, uid: &str, declares: u32, n: u32| {
        let contribution = sample_contribution_of(uid, &[], &[declares]);
        let version = in_contribution(
            &sample_ehr_status_version(n, Some(n - 1), 31, false),
            &contribution.uid().to_string(),
        );
        store.commit_ehr_status_with_contribution(owner, &contribution, &version)
    };

    // Before the record exists.
    let result = amend(store, &ehr_id, act, 2, 2);
    assert!(
        matches!(result, Err(crate::StoreError::NotFound { .. })),
        "{engine}: amending an absent record must be NotFound, got {result:?}"
    );

    store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of(first, &[], &[1]),
        &in_contribution(
            &sample_ehr_status_version(1, None, 30, true),
            &sample_contribution_of(first, &[], &[1]).uid().to_string(),
        ),
    )?;
    let other = second_ehr();
    store.create_ehr(&other)?;
    store.create_contribution(other.ehr_id(), &sample_contribution_of(taken, &[], &[2]))?;

    let result = amend(store, &ehr_id, taken, 2, 2);
    assert!(
        matches!(result, Err(crate::StoreError::Conflict { .. })),
        "{engine}: a taken contribution id must be a Conflict, got {result:?}"
    );
    let result = amend(store, &ehr_id, act, 3, 2);
    assert!(
        matches!(result, Err(crate::StoreError::NotInContribution { .. })),
        "{engine}: an undeclared version must be NotInContribution, got {result:?}"
    );
    let result = amend(store, &ehr_id, act, 3, 3);
    assert!(
        matches!(result, Err(crate::StoreError::Commit(_))),
        "{engine}: a version that skips the head must be refused, got {result:?}"
    );
    assert_eq!(
        store.all_versions(&status)?.len(),
        1,
        "{engine}: a refusal wrote a version"
    );
    assert!(
        crate::ehr_is_modifiable(store, &store.get_ehr(&ehr_id)?)?,
        "{engine}"
    );

    // The same contribution id, now accepted: no refused attempt left it behind.
    amend(store, &ehr_id, act, 2, 2)?;
    let head = store.latest_version_in(&ehr_id, &status, "EHR_STATUS")?;
    assert_eq!(
        head.contribution_uid, act,
        "{engine}: the version names its act"
    );
    assert_eq!(store.all_versions(&status)?.len(), 2, "{engine}");
    assert!(
        !crate::ehr_is_modifiable(store, &store.get_ehr(&ehr_id)?)?,
        "{engine}: the amendment is the current status"
    );
    Ok(())
}

/// `db:H5.23` (`db:D-33`): creating an `EHR` with its first status is one
/// change.
///
/// Each of the three steps is made to refuse in turn: a contribution id
/// already taken (step two), a status its contribution does not declare and a
/// status naming a predecessor (step three). After each, the `EHR` is absent,
/// its status container holds nothing, and the contribution id is still free,
/// which the successful creation at the end proves by reusing it. A second
/// creation of the same record is then a conflict that changes nothing.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
#[allow(clippy::too_many_lines)]
pub fn run_atomic_creation<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    let status = HierObjectId::from_uid_str(EHR_STATUS_RECORD).expect("literal");
    let act = "66666666-7777-8888-9999-000000000061";

    // A contribution id another record already holds.
    let other = second_ehr();
    store.create_ehr(&other)?;
    let taken = "66666666-7777-8888-9999-000000000062";
    store.create_contribution(other.ehr_id(), &sample_contribution_of(taken, &[], &[1]))?;

    let left_nothing = |store: &S, what: &str| -> Result<()> {
        assert!(
            matches!(
                store.get_ehr(&ehr_id),
                Err(crate::StoreError::NotFound { .. })
            ),
            "{engine}: {what} left the EHR behind"
        );
        assert!(
            store.all_versions(&status)?.is_empty(),
            "{engine}: {what} left a status version behind"
        );
        Ok(())
    };

    // Step two refuses: the contribution id is taken.
    let result = store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of(taken, &[], &[1]),
        &in_contribution(
            &sample_ehr_status_version(1, None, 30, true),
            &sample_contribution_of(taken, &[], &[1]).uid().to_string(),
        ),
    );
    assert!(
        matches!(result, Err(crate::StoreError::Conflict { .. })),
        "{engine}: a taken contribution id must be a Conflict, got {result:?}"
    );
    left_nothing(store, "a refused contribution")?;

    // Step three refuses: the contribution does not declare this status.
    let result = store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of(act, &[], &[2]),
        &in_contribution(
            &sample_ehr_status_version(1, None, 30, true),
            &sample_contribution_of(act, &[], &[2]).uid().to_string(),
        ),
    );
    assert!(
        matches!(result, Err(crate::StoreError::NotInContribution { .. })),
        "{engine}: an undeclared status must be NotInContribution, got {result:?}"
    );
    left_nothing(store, "an undeclared status")?;

    // Step three refuses: a first status cannot name a predecessor.
    let result = store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of(act, &[], &[2]),
        &in_contribution(
            &sample_ehr_status_version(2, Some(1), 31, true),
            &sample_contribution_of(act, &[], &[2]).uid().to_string(),
        ),
    );
    assert!(
        matches!(result, Err(crate::StoreError::Commit(_))),
        "{engine}: a first status naming a predecessor must be refused, got {result:?}"
    );
    left_nothing(store, "a status with a predecessor")?;

    // The same contribution id, now accepted: nothing of the refused attempts
    // survived to conflict with it.
    let outcome = store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of(act, &[], &[1]),
        &in_contribution(
            &sample_ehr_status_version(1, None, 30, false),
            &sample_contribution_of(act, &[], &[1]).uid().to_string(),
        ),
    )?;
    assert!(
        outcome.created_container,
        "{engine}: the status container is new"
    );
    assert_eq!(store.get_ehr(&ehr_id)?.ehr_id(), &ehr_id, "{engine}");
    let head = store.latest_version_in(&ehr_id, &status, "EHR_STATUS")?;
    assert_eq!(
        head.contribution_uid, act,
        "{engine}: the status names its act"
    );
    assert!(
        !crate::ehr_is_modifiable(store, &store.get_ehr(&ehr_id)?)?,
        "{engine}: the status committed is the one supplied"
    );

    // Created once: a second creation is a conflict and changes nothing.
    let again = store.create_ehr_with_status(
        &ehr,
        &sample_contribution_of("66666666-7777-8888-9999-000000000063", &[], &[1]),
        &in_contribution(
            &sample_ehr_status_version(1, None, 32, true),
            &sample_contribution_of("66666666-7777-8888-9999-000000000063", &[], &[1])
                .uid()
                .to_string(),
        ),
    );
    assert!(
        matches!(again, Err(crate::StoreError::Conflict { .. })),
        "{engine}: a second creation must be a Conflict, got {again:?}"
    );
    assert_eq!(store.all_versions(&status)?.len(), 1, "{engine}");
    assert!(
        !crate::ehr_is_modifiable(store, &store.get_ehr(&ehr_id)?)?,
        "{engine}"
    );
    Ok(())
}

/// An `EHR` otherwise like [`sample_ehr`], with id `ehr_uid`, whose
/// `ehr_status` reference names `status`, which may be any identifier.
fn ehr_naming_status(ehr_uid: &str, status: ObjectId) -> Ehr {
    let uid = HierObjectId::from_uid_str(ehr_uid).expect("literal");
    Ehr::new(
        HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").expect("literal"),
        uid.clone(),
        ObjectRef::new("local", "VERSIONED_EHR_STATUS", status).expect("literal"),
        ObjectRef::new("local", "VERSIONED_EHR_ACCESS", ObjectId::HierObjectId(uid))
            .expect("literal"),
        DvDateTime::new("2026-08-01T09:00:00Z").expect("literal"),
    )
    .expect("literal")
}

/// `db:H5.20` (`db:D-23`): an `EHR`'s status is the container its
/// reference names **only if it owns that container and the container holds
/// `EHR_STATUS`**. The reference is submitted with the `EHR`, so naming
/// proves nothing.
///
/// 1. A record naming another chart's status container, or a composition
///    container, reads no status through the scoped lookups (current or as
///    of a time), exactly as an absent one, and its content commits are
///    refused as an inconsistent reference, writing nothing. Before
///    `db:H5.20`, the first case inherited the other chart's deactivation.
///    Read as "never committed", it would escape any deactivation of its own.
/// 2. The owner still reads its status, and its own deactivation still
///    holds.
/// 3. A record whose status container does not exist yet is open, as a
///    freshly created record is; so is one whose reference names no
///    `HIER_OBJECT_ID` at all.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
// Long on purpose, like `run_ehr_scope`: three numbered cases in the order a
// reader checks them, each a separate way for the fix to be wrong.
#[allow(clippy::too_many_lines)]
pub fn run_ehr_status_binding<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let owner = sample_ehr();
    let owner_id = owner.ehr_id().clone();
    store.create_ehr(&owner)?;
    let contribution = "66666666-7777-8888-9999-000000000011";
    store.create_contribution(&owner_id, &sample_contribution_of(contribution, &[1], &[1]))?;
    store.commit_composition(
        &owner_id,
        &in_contribution(&sample_version(1, None, 5), contribution),
        contribution,
    )?;
    store.commit_ehr_status(
        &owner_id,
        &in_contribution(&sample_ehr_status_version(1, None, 10, false), contribution),
        contribution,
    )?;
    let status_container = HierObjectId::from_uid_str(EHR_STATUS_RECORD).expect("literal");
    let at = DvDateTime::new("2026-08-01T09:30:00Z").expect("literal");

    // 1. Records naming a container they do not own.
    for (n, (ehr_uid, named)) in [
        ("20000000-0000-0000-0000-0000000000d1", EHR_STATUS_RECORD),
        ("20000000-0000-0000-0000-0000000000d2", RECORD),
    ]
    .into_iter()
    .enumerate()
    {
        let named = HierObjectId::from_uid_str(named).expect("literal");
        let ehr = ehr_naming_status(ehr_uid, ObjectId::HierObjectId(named.clone()));
        let ehr_id = ehr.ehr_id().clone();
        store.create_ehr(&ehr)?;
        assert!(
            matches!(
                store.latest_version_in(&ehr_id, &named, "EHR_STATUS"),
                Err(crate::StoreError::NotFound { .. })
            ),
            "{engine}: case {n}: a status this EHR does not own was served"
        );
        assert!(
            matches!(
                store.version_at_time_in(&ehr_id, &named, "EHR_STATUS", &at),
                Err(crate::StoreError::NotFound { .. })
            ),
            "{engine}: case {n}: an as-of status this EHR does not own was served"
        );
        assert!(
            matches!(
                crate::ehr_is_modifiable(store, &ehr),
                Err(crate::StoreError::Conflict {
                    kind: "ehr_status",
                    ..
                })
            ),
            "{engine}: case {n}: an inconsistent status reference must be a conflict"
        );
        let own = format!("66666666-7777-8888-9999-00000000002{n}");
        store.create_contribution(&ehr_id, &sample_contribution(&own, &[1]))?;
        let version: Version<Composition> = serde_json::from_str(
            &serde_json::to_string(&sample_version(1, None, 20))
                .expect("fixture serialises")
                .replace(RECORD, ehr_uid),
        )
        .expect("fixture deserialises");
        assert!(
            matches!(
                store.commit_composition(&ehr_id, &in_contribution(&version, &own), &own),
                Err(crate::StoreError::Conflict {
                    kind: "ehr_status",
                    ..
                })
            ),
            "{engine}: case {n}: content was accepted under an inconsistent status reference"
        );
        assert!(
            matches!(
                store.latest_version(&ehr_id),
                Err(crate::StoreError::NotFound { .. })
            ),
            "{engine}: case {n}: a refused commit wrote a version"
        );
    }

    // 2. The owner.
    assert_eq!(
        store
            .latest_version_in(&owner_id, &status_container, "EHR_STATUS")?
            .uid,
        format!("{EHR_STATUS_RECORD}::{SYSTEM}::1"),
        "{engine}: the owner must read its own status"
    );
    store.version_at_time_in(&owner_id, &status_container, "EHR_STATUS", &at)?;
    assert!(
        !crate::ehr_is_modifiable(store, &owner)?,
        "{engine}: the owner's deactivation must hold"
    );

    // 3. Never committed, and no container named at all.
    let fresh = ehr_naming_status(
        "20000000-0000-0000-0000-0000000000d3",
        ObjectId::HierObjectId(
            HierObjectId::from_uid_str("20000000-0000-0000-0000-0000000000d4").expect("literal"),
        ),
    );
    store.create_ehr(&fresh)?;
    assert!(
        crate::ehr_is_modifiable(store, &fresh)?,
        "{engine}: a status never committed leaves the record open"
    );
    let unnamed = ehr_naming_status(
        "20000000-0000-0000-0000-0000000000d5",
        ObjectId::GenericId(openehr::base::GenericId::new("status-1", "local").expect("literal")),
    );
    assert!(crate::ehr_status_container(&unnamed).is_none());
    assert!(crate::ehr_is_modifiable(store, &unnamed)?);

    // 4. `commit_ehr_status` refuses an orphan container that does not match
    //    `ehr.ehr_status()`.
    let orphan_container = "20000000-0000-0000-0000-0000000000d9";
    let orphan_version_uid = format!("{orphan_container}::{SYSTEM}::1");
    let orphan_contribution = "66666666-7777-8888-9999-000000000029";
    store.create_contribution(
        fresh.ehr_id(),
        &sample_contribution_declaring(orphan_contribution, &[orphan_version_uid]),
    )?;
    let orphan_status: Version<EhrStatus> = serde_json::from_str(
        &serde_json::to_string(&sample_ehr_status_version(1, None, 25, false))
            .expect("fixture serialises")
            .replace(EHR_STATUS_RECORD, orphan_container),
    )
    .expect("fixture deserialises");
    assert!(
        matches!(
            store.commit_ehr_status(
                fresh.ehr_id(),
                &in_contribution(&orphan_status, orphan_contribution),
                orphan_contribution
            ),
            Err(crate::StoreError::Conflict {
                kind: "ehr_status",
                ..
            })
        ),
        "{engine}: committing an EHR_STATUS to a container other than ehr.ehr_status() must fail"
    );
    let orphan_id = HierObjectId::from_uid_str(orphan_container).expect("literal");
    assert!(
        matches!(
            store.latest_version(&orphan_id),
            Err(crate::StoreError::NotFound { .. })
        ),
        "{engine}: a refused orphan EHR_STATUS commit must write nothing"
    );
    Ok(())
}

/// A second, unrelated `EHR`, for the cases that need two charts (`db:H5.18`,
/// `db:H5.19`).
///
/// # Panics
///
/// Never: every input is a literal known to parse.
#[must_use]
pub fn second_ehr() -> Ehr {
    let uid = HierObjectId::from_uid_str("20000000-0000-0000-0000-00000000000b").expect("literal");
    let status = ObjectRef::new(
        "local",
        "VERSIONED_EHR_STATUS",
        ObjectId::HierObjectId(
            HierObjectId::from_uid_str("20000000-0000-0000-0000-00000000000c").expect("literal"),
        ),
    )
    .expect("literal");
    let access = ObjectRef::new(
        "local",
        "VERSIONED_EHR_ACCESS",
        ObjectId::HierObjectId(uid.clone()),
    )
    .expect("literal");
    Ehr::new(
        HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").expect("literal"),
        uid,
        status,
        access,
        DvDateTime::new("2026-08-01T09:00:00Z").expect("literal"),
    )
    .expect("literal")
}

/// The store and the library answer "which version was current at this time"
/// alike (`db:H5.13`, `lib:V8.6`, `lib:A-89`): the greatest eligible instant, not
/// the last committed, and among equal instants the later tree position.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine or the library fails a conformance assertion.
pub fn run_historical_agreement<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    // Committed in this order; the times are not.
    let commits = [
        ("1", "2026-08-01T09:10:00Z"),
        ("2", "2026-08-01T09:05:00Z"),
        ("3", "2026-08-01T09:10:00Z"),
        ("3.1.1", "2026-08-01T09:10:00Z"),
        ("4", "2026-08-01T09:20:00.500Z"),
        // Backdated and committed last: the greatest instant, not this, answers.
        ("5", "2026-08-01T09:01:00Z"),
    ];
    let id = |tree: &str| format!("{RECORD}::{SYSTEM}::{tree}").parse::<ObjectVersionId>();
    let contribution = "99999999-2222-3333-4444-777777777777";
    let declared: Vec<String> = commits
        .iter()
        .map(|(tree, _)| format!("{RECORD}::{SYSTEM}::{tree}"))
        .collect();
    store.create_contribution(
        &ehr_id,
        &sample_contribution_declaring(contribution, &declared),
    )?;

    let container = HierObjectId::from_uid_str(RECORD)?;
    let mut in_memory: VersionedObject<Composition> = VersionedObject::new(
        container.clone(),
        sample_reference(),
        DvDateTime::new("2026-08-01T09:00:00Z")?,
    );
    let mut preceding = None;
    for (tree, committed) in commits {
        let model = sample_version(1, None, 0);
        let audit = AuditDetails::new(
            SYSTEM,
            DvDateTime::new(committed)?,
            if preceding.is_none() {
                audit_change_type::CREATION
            } else {
                audit_change_type::AMENDMENT
            },
            model.commit_audit().committer().clone(),
        )
        .expect("literal");
        let version: Version<Composition> = in_contribution(
            &OriginalVersion::new(
                id(tree)?,
                preceding.clone(),
                version_lifecycle_state::COMPLETE,
                model.data().cloned(),
                audit,
                sample_reference(),
            )
            .expect("literal")
            .into(),
            contribution,
        );
        store.commit_composition(&ehr_id, &version, contribution)?;
        in_memory.commit(version)?;
        preceding = Some(id(tree)?);
    }

    for (at, expected) in [
        ("2026-08-01T09:00:00Z", None),
        ("2026-08-01T09:02:00Z", Some("5")),
        ("2026-08-01T09:07:00Z", Some("2")),
        ("2026-08-01T09:15:00Z", Some("3.1.1")),
        ("2026-08-01T09:20:00.400Z", Some("3.1.1")),
        ("2026-08-01T09:20:00.500Z", Some("4")),
        ("2026-08-01T10:00:00Z", Some("4")),
        // Local time against times in UTC: nothing is established.
        ("2026-08-01T10:00:00", None),
    ] {
        let expected = expected.map(id).transpose()?;
        let time = DvDateTime::new(at)?;
        assert_eq!(
            in_memory.version_at_time(&time).map(Version::uid),
            expected.as_ref(),
            "the library at {at}"
        );
        let stored = match store.version_at_time(&container, &time) {
            Ok(row) => Some(row.uid),
            Err(crate::StoreError::NotFound { .. }) => None,
            Err(other) => return Err(other),
        };
        assert_eq!(
            stored,
            expected.map(|uid| uid.to_string()),
            "{engine} at {at}"
        );
    }
    Ok(())
}

/// An accepted `EHR` reads back as it was given (`db:H5.24`, `db:D-40`): a shape
/// the tables cannot hold is refused before anything is written, and the
/// identifier it asked for stays free.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_ehr_round_trip<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;

    let base = sample_ehr();
    let ehr_id = base.ehr_id().clone();
    let reference = |namespace: &str, type_name: &str, id: ObjectId| {
        ObjectRef::new(namespace, type_name, id).expect("a reference")
    };
    let generic = ObjectId::GenericId(GenericId::new("local status #4", "legacy")?);
    let record = |status: &ObjectRef, access: &ObjectRef, created: DvDateTime| {
        Ehr::new(
            base.system_id().clone(),
            ehr_id.clone(),
            status.clone(),
            access.clone(),
            created,
        )
    };
    let (status, access, created) = (base.ehr_status(), base.ehr_access(), base.time_created());
    let elsewhere = |r: &ObjectRef| reference("unknown", r.type_name(), r.id().clone());
    let other_kind = |r: &ObjectRef| reference("local", r.type_name(), generic.clone());
    let composition = reference(
        "local",
        "VERSIONED_COMPOSITION",
        ObjectId::HierObjectId(HierObjectId::from_uid_str(RECORD)?),
    );
    let contribution = reference(
        "local",
        "CONTRIBUTION",
        ObjectId::HierObjectId(HierObjectId::from_uid_str(CONTRIBUTION)?),
    );

    let refused = [
        (
            "a status namespace",
            record(&elsewhere(status), access, created.clone())?,
        ),
        (
            "an access namespace",
            record(status, &elsewhere(access), created.clone())?,
        ),
        (
            "a status identifier kind",
            record(&other_kind(status), access, created.clone())?,
        ),
        (
            "an access identifier kind",
            record(status, &other_kind(access), created.clone())?,
        ),
        (
            "a composition list",
            base.clone().with_composition(composition),
        ),
        (
            "a contribution list",
            base.clone().with_contribution(contribution.clone()),
        ),
        (
            "a folder list",
            base.clone().with_folders(vec![reference(
                "local",
                "VERSIONED_FOLDER",
                contribution.id().clone(),
            )])?,
        ),
        (
            "an attribute of time_created",
            record(
                status,
                access,
                created
                    .clone()
                    .with_magnitude_status(MagnitudeStatus::Approximate),
            )?,
        ),
    ];
    for (what, ehr) in &refused {
        assert!(
            matches!(
                store.create_ehr(ehr),
                Err(crate::StoreError::Unsupported { .. })
            ),
            "{engine}: an EHR with {what} was not refused"
        );
        assert!(
            matches!(
                store.get_ehr(&ehr_id),
                Err(crate::StoreError::NotFound { .. })
            ),
            "{engine}: a refused EHR with {what} was written"
        );
    }

    store.create_ehr(&base)?;
    assert_eq!(
        store.get_ehr(&ehr_id)?,
        base,
        "{engine}: an accepted EHR did not read back as given"
    );
    Ok(())
}

/// A version is committed into the contribution it names (`db:H5.22`,
/// `db:D-39`): one whose own reference names another contribution, or is not a
/// reference to a `CONTRIBUTION`, is refused before anything is written.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_contribution_identity<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let named = "66666666-7777-8888-9999-000000000071";
    let other = "66666666-7777-8888-9999-000000000072";
    // Both declare the versions, so only the version's own reference differs.
    for contribution in [named, other] {
        store.create_contribution(&ehr_id, &sample_contribution_of(contribution, &[1], &[1]))?;
    }

    let refused = |outcome: Result<crate::CommitOutcome>| {
        matches!(outcome, Err(crate::StoreError::NotInContribution { .. }))
    };
    let version = sample_version(1, None, 0);
    let status = sample_ehr_status_version(1, None, 10, true);
    for (reference, why) in [
        (("CONTRIBUTION", other), "another contribution"),
        (("EHR", named), "a reference that is not to a CONTRIBUTION"),
    ] {
        assert!(
            refused(store.commit_composition(
                &ehr_id,
                &referring_to(&version, reference.0, reference.1),
                named,
            )),
            "{engine}: a composition naming {why} was not refused"
        );
        assert!(
            refused(store.commit_ehr_status(
                &ehr_id,
                &referring_to(&status, reference.0, reference.1),
                named,
            )),
            "{engine}: an EHR_STATUS naming {why} was not refused"
        );
    }
    let container = HierObjectId::from_uid_str(RECORD)?;
    assert!(
        store
            .all_versions(&container)
            .map_or(true, |v| v.is_empty()),
        "{engine}: a refused commit wrote a version"
    );

    store.commit_composition(&ehr_id, &in_contribution(&version, named), named)?;
    store.commit_ehr_status(&ehr_id, &in_contribution(&status, named), named)?;
    assert_eq!(
        store.latest_version(&container)?.contribution_uid,
        named,
        "{engine}: the row does not record the named contribution"
    );
    Ok(())
}

/// `version` naming `contribution` as the change set it belongs to, which is
/// what a store requires of the version committed into it (`db:H5.22`).
///
/// # Panics
///
/// Panics if `contribution` is not a valid identifier.
#[must_use]
pub fn in_contribution<T>(version: &Version<T>, contribution: &str) -> Version<T>
where
    T: Clone + serde::Serialize + serde::de::DeserializeOwned,
{
    referring_to(version, "CONTRIBUTION", contribution)
}

/// `version` with its `contribution` reference replaced. There is no setter,
/// so it goes through canonical JSON, which keeps every other attribute.
fn referring_to<T>(version: &Version<T>, type_name: &str, id: &str) -> Version<T>
where
    T: Clone + serde::Serialize + serde::de::DeserializeOwned,
{
    let reference = ObjectRef::new(
        "local",
        type_name,
        ObjectId::HierObjectId(HierObjectId::from_uid_str(id).expect("a contribution identifier")),
    )
    .expect("a reference");
    let mut json = serde_json::to_value(version).expect("a version serializes");
    json["contribution"] = serde_json::to_value(reference).expect("a reference serializes");
    serde_json::from_value(json).expect("the version reads back")
}

/// An accepted successor is the new head (`db:H5.8`, `db:D-38`): one whose
/// tree position does not sort after the head's is refused before anything is
/// written, even though it names the head as its predecessor.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
#[allow(clippy::too_many_lines)]
pub fn run_append_order<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let contribution_uid = "99999999-2222-3333-4444-666666666666";
    let ids: Vec<String> = ["1", "2", "3", "3.1.1", "4"]
        .iter()
        .map(|tree| format!("{RECORD}::{SYSTEM}::{tree}"))
        .chain([1, 2, 3].iter().map(|n| status_version_uid(*n)))
        .collect();
    store.create_contribution(
        &ehr_id,
        &sample_contribution_declaring(contribution_uid, &ids),
    )?;

    let at = |tree: &str, preceding: &str| -> Result<Version<Composition>> {
        let id = |t: &str| format!("{RECORD}::{SYSTEM}::{t}").parse::<ObjectVersionId>();
        let model = sample_version(2, Some(1), 5);
        Ok(OriginalVersion::new(
            id(tree)?,
            Some(id(preceding)?),
            version_lifecycle_state::COMPLETE,
            model.data().cloned(),
            model.commit_audit().clone(),
            sample_reference(),
        )
        .expect("literal")
        .into())
    };
    let container = HierObjectId::from_uid_str(RECORD)?;
    let refused = |outcome: Result<crate::CommitOutcome>| {
        matches!(
            outcome,
            Err(crate::StoreError::Commit(CommitError::NotAfterLatest))
        )
    };

    store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(1, None, 0), contribution_uid),
        contribution_uid,
    )?;
    store.commit_composition(
        &ehr_id,
        &in_contribution(&at("3", "1")?, contribution_uid),
        contribution_uid,
    )?;
    assert!(
        refused(store.commit_composition(
            &ehr_id,
            &in_contribution(&at("2", "3")?, contribution_uid),
            contribution_uid
        )),
        "{engine}: a successor sorting behind its predecessor was not refused"
    );
    assert_eq!(
        store.all_versions(&container)?.len(),
        2,
        "{engine}: a refused successor was written"
    );

    // A branch off the head follows it, and the trunk continues past both.
    for (tree, preceding) in [("3.1.1", "3"), ("4", "3.1.1")] {
        store.commit_composition(
            &ehr_id,
            &in_contribution(&at(tree, preceding)?, contribution_uid),
            contribution_uid,
        )?;
        assert!(
            store
                .latest_version(&container)?
                .uid
                .ends_with(&format!("::{tree}")),
            "{engine}: an accepted successor is not the head"
        );
    }
    let history = store.all_versions(&container)?;
    assert!(
        crate::integrity::verify_versions(&history, &[]).is_intact(),
        "{engine}: an accepted history does not verify"
    );

    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(1, None, 10, true),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &sample_ehr_status_version(3, Some(1), 11, true),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert!(
        refused(store.commit_ehr_status(
            &ehr_id,
            &in_contribution(
                &sample_ehr_status_version(2, Some(3), 12, true),
                contribution_uid
            ),
            contribution_uid,
        )),
        "{engine}: an EHR_STATUS successor sorting behind its predecessor was not refused"
    );
    Ok(())
}

/// A deletion carries no content (`db:H5.2`, `db:D-37`): a version in the
/// deleted state that still holds content is refused before anything is
/// written, for compositions and for `EHR_STATUS`, and a deletion without
/// content leaves queries empty and history intact.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_deletion_content<S: Store>(store: &mut S) -> Result<()> {
    use openehr::aql::{AqlQuery, Literal};
    use std::collections::HashMap;

    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let contribution_uid = "99999999-2222-3333-4444-555555555555";
    store.create_contribution(
        &ehr_id,
        &sample_contribution_of(contribution_uid, &[1, 2], &[1, 2]),
    )?;

    let query: AqlQuery = "
        SELECT c/name/value AS name
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        LIMIT 10
    "
    .parse()?;
    let params = HashMap::from([("ehrUid".to_owned(), Literal::String(ehr_id.to_string()))]);

    let created = sample_version(1, None, 0);
    store.commit_composition(
        &ehr_id,
        &in_contribution(&created, contribution_uid),
        contribution_uid,
    )?;
    let container = HierObjectId::from_uid_str(RECORD)?;
    let refused = store.commit_composition(
        &ehr_id,
        &in_contribution(
            &deletion_of(
                &created,
                &sample_version(2, Some(1), 5),
                created.data().cloned(),
            )?,
            contribution_uid,
        ),
        contribution_uid,
    );
    assert!(
        matches!(refused, Err(crate::StoreError::Parse(_))),
        "{engine}: a deletion carrying a composition was not refused"
    );
    assert_eq!(
        store.all_versions(&container)?.len(),
        1,
        "{engine}: a refused deletion wrote a version"
    );
    assert_eq!(
        crate::aql::execute(store, &query, &params)?.rows.len(),
        1,
        "{engine}: a refused deletion changed what a query answers"
    );

    store.commit_composition(
        &ehr_id,
        &in_contribution(
            &deletion_of(&created, &sample_version(2, Some(1), 5), None)?,
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert!(
        crate::aql::execute(store, &query, &params)?.rows.is_empty(),
        "{engine}: a query answered with a deleted composition"
    );
    let history = store.all_versions(&container)?;
    assert!(
        history[0].data_json.is_some() && history[1].data_json.is_none(),
        "{engine}: a deletion altered history or kept content"
    );

    let status = sample_ehr_status_version(1, None, 10, true);
    store.commit_ehr_status(
        &ehr_id,
        &in_contribution(&status, contribution_uid),
        contribution_uid,
    )?;
    let refused = store.commit_ehr_status(
        &ehr_id,
        &in_contribution(
            &deletion_of(
                &status,
                &sample_ehr_status_version(2, Some(1), 20, true),
                status.data().cloned(),
            )?,
            contribution_uid,
        ),
        contribution_uid,
    );
    assert!(
        matches!(refused, Err(crate::StoreError::Parse(_))),
        "{engine}: a deletion carrying an EHR_STATUS was not refused"
    );
    assert_eq!(
        store
            .all_versions(&HierObjectId::from_uid_str(EHR_STATUS_RECORD)?)?
            .len(),
        1,
        "{engine}: a refused EHR_STATUS deletion wrote a version"
    );
    Ok(())
}

/// `successor`'s identity and audit, in the deleted state, holding `data`.
fn deletion_of<T: Clone + openehr::validation::Validate>(
    previous: &Version<T>,
    successor: &Version<T>,
    data: Option<T>,
) -> Result<Version<T>> {
    Ok(OriginalVersion::new(
        successor.uid().clone(),
        Some(previous.uid().clone()),
        version_lifecycle_state::DELETED,
        data,
        successor.commit_audit().clone(),
        sample_reference(),
    )?
    .into())
}

/// Chart ownership (`db:H5.18`, `db:H5.19`; `db:D-19`): two `EHR`s, one
/// composition in the first.
///
/// What it proves, each a separate way for the fix to be wrong:
///
/// 1. the owner reads it through all three scoped lookups;
/// 2. **another `EHR`** gets `NotFound` from each, of the same kind an absent
///    container gets, so a mismatch is indistinguishable from nothing there;
/// 3. the right `EHR` with the **wrong `rm_type`** is refused the same way;
/// 4. a commit addressed to the **wrong `EHR`** is refused and **writes no
///    row** -- before this, the `EHR` argument was read only when a container
///    was created, so the amendment went into the right container anyway;
/// 5. the owner's own amendment still goes through, so the refusal is not a
///    store that refuses everything.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
// Long on purpose, like `run_aql` above: five numbered cases in the order a
// reader checks them, each a separate way for the fix to be wrong.
#[allow(clippy::too_many_lines)]
pub fn run_ehr_scope<S: Store>(store: &mut S) -> Result<()> {
    let engine = store.engine();
    store.install()?;

    let owner = sample_ehr();
    let owner_id = owner.ehr_id().clone();
    store.create_ehr(&owner)?;
    let other = second_ehr();
    let other_id = other.ehr_id().clone();
    store.create_ehr(&other)?;

    let contribution = "66666666-7777-8888-9999-000000000001";
    store.create_contribution(&owner_id, &sample_contribution(contribution, &[1, 2]))?;
    let other_contribution = "66666666-7777-8888-9999-000000000002";
    store.create_contribution(&other_id, &sample_contribution(other_contribution, &[1, 2]))?;

    store.commit_composition(
        &owner_id,
        &in_contribution(&sample_version(1, None, 10), contribution),
        contribution,
    )?;
    let container = HierObjectId::from_uid_str(RECORD).expect("literal");
    let v1: ObjectVersionId = format!("{RECORD}::{SYSTEM}::1").parse().expect("literal");

    // 1. The owner reads it.
    assert_eq!(
        store
            .latest_version_in(&owner_id, &container, "COMPOSITION")?
            .uid,
        v1.to_string(),
        "{engine}: the owning EHR must read its own composition"
    );
    assert_eq!(
        store
            .all_versions_in(&owner_id, &container, "COMPOSITION")?
            .len(),
        1
    );
    assert_eq!(
        store.get_version_in(&owner_id, &v1, "COMPOSITION")?.uid,
        v1.to_string()
    );

    // What "absent" looks like, for comparison. Compared as the rendered error
    // (`no such <kind>: <id>`), which is also what a caller is shown; the part
    // before the colon is the kind.
    let absent =
        HierObjectId::from_uid_str("30000000-0000-0000-0000-000000000099").expect("literal");
    let shown = |result: Result<()>| result.err().map_or_else(String::new, |e| e.to_string());
    let kind_of = |text: &str| text.split(':').next().unwrap_or_default().to_owned();
    let absent_text = shown(
        store
            .latest_version_in(&owner_id, &absent, "COMPOSITION")
            .map(|_| ()),
    );
    assert!(
        absent_text.starts_with("no such versioned_object:"),
        "{engine}: an absent container must be NotFound, got {absent_text:?}"
    );

    // 2. Another EHR: NotFound, of the absent kind, from each lookup.
    let wrong_ehr = shown(
        store
            .latest_version_in(&other_id, &container, "COMPOSITION")
            .map(|_| ()),
    );
    assert_eq!(
        kind_of(&wrong_ehr),
        kind_of(&absent_text),
        "{engine}: a mismatch must look exactly like an absent container, got {wrong_ehr:?}"
    );
    let wrong_all = shown(
        store
            .all_versions_in(&other_id, &container, "COMPOSITION")
            .map(|_| ()),
    );
    assert!(
        wrong_all.starts_with("no such versioned_object:"),
        "{engine}: all_versions_in under another EHR must be NotFound, got {wrong_all:?}"
    );
    let wrong_version = shown(
        store
            .get_version_in(&other_id, &v1, "COMPOSITION")
            .map(|_| ()),
    );
    assert!(
        wrong_version.starts_with("no such version:"),
        "{engine}: an unreadable version is the kind an absent version is, got {wrong_version:?}"
    );

    // 3. The right EHR, the wrong kind of content.
    let wrong_type = shown(
        store
            .latest_version_in(&owner_id, &container, "EHR_STATUS")
            .map(|_| ()),
    );
    assert!(
        wrong_type.starts_with("no such versioned_object:"),
        "{engine}: the wrong rm_type must be NotFound, got {wrong_type:?}"
    );

    // 4. A commit to the wrong EHR is refused and writes nothing.
    let amendment = sample_version(2, Some(1), 11);
    let wrong_commit = shown(
        store
            .commit_composition(
                &other_id,
                &in_contribution(&amendment, other_contribution),
                other_contribution,
            )
            .map(|_| ()),
    );
    assert!(
        wrong_commit.starts_with("no such versioned_object:"),
        "{engine}: a commit to a container another EHR owns must be NotFound, got {wrong_commit:?}"
    );
    assert_eq!(
        store
            .all_versions_in(&owner_id, &container, "COMPOSITION")?
            .len(),
        1,
        "{engine}: the refused commit must not have written a version"
    );

    // 5. The owner's own amendment still goes through.
    store.commit_composition(
        &owner_id,
        &in_contribution(&amendment, contribution),
        contribution,
    )?;
    assert_eq!(
        store
            .all_versions_in(&owner_id, &container, "COMPOSITION")?
            .len(),
        2,
        "{engine}: the owner's amendment must be admitted"
    );

    Ok(())
}

/// The paths openEHR's AQL examples write resolve through a real engine
/// (`lib:Q12.7`): a committed composition, read back from the store, answers
/// `SELECT` and `WHERE` on its code phrases, identifiers and composer.
///
/// Each of `lib:A-136`–`lib:A-141` was such a path matching nothing, which a
/// query reports as no rows. `openehr/tests/common_paths.rs` asks the
/// navigation table; this asks the store, so a JSON round trip that dropped
/// or reshaped one of these attributes fails here too.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
pub fn run_aql_paths<S: Store>(store: &mut S) -> Result<()> {
    use crate::aql::Cell;
    use openehr::aql::{AqlQuery, Literal};
    use std::collections::HashMap;

    let engine = store.engine();
    store.install()?;
    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;
    let contribution_uid = "99999999-3333-4444-5555-666666666666";
    store.create_contribution(
        &ehr_id,
        &sample_contribution_of(contribution_uid, &[1], &[1]),
    )?;
    store.commit_composition(
        &ehr_id,
        &in_contribution(&sample_version(1, None, 0), contribution_uid),
        contribution_uid,
    )?;
    let params = HashMap::from([("ehrUid".to_owned(), Literal::String(ehr_id.to_string()))]);

    let selected: AqlQuery = "
        SELECT c/composer/name, c/language/code_string,
               c/territory/terminology_id/value, c/category/defining_code/code_string,
               c/archetype_details/archetype_id/value, c/archetype_details/rm_version
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        WHERE c/category/defining_code/code_string = '433'
        LIMIT 10
    "
    .parse()?;
    let result = crate::aql::execute(store, &selected, &params)?;
    let text = |s: &str| Cell::Str(s.to_owned());
    assert_eq!(
        result.rows,
        vec![vec![
            text("Dr A Nurse"),
            text("en"),
            text("ISO_3166-1"),
            text("433"),
            text("openEHR-EHR-COMPOSITION.encounter.v1"),
            text("1.1.0"),
        ]],
        "{engine}: the paths openEHR writes did not resolve on a stored composition"
    );

    // And a WHERE on the same path excludes: a filter that matched nothing
    // either way would pass the query above.
    let excluded: AqlQuery = "
        SELECT c/name/value
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        WHERE c/category/defining_code/code_string = '431'
        LIMIT 10
    "
    .parse()?;
    assert!(
        crate::aql::execute(store, &excluded, &params)?
            .rows
            .is_empty(),
        "{engine}: a WHERE on defining_code/code_string did not exclude"
    );
    Ok(())
}

/// The bounded AQL executor (`db:P6.20`–`P6.24`, `crate::aql`): one `EHR`
/// scope, one archetype-predicated containment, `WHERE`/`SELECT`/
/// `ORDER BY`/`LIMIT` over scalar leaves, and refusal by name for every
/// construct outside that.
///
/// # Errors
///
/// Returns the first unexpected engine error. A conformance failure panics.
///
/// # Panics
///
/// Panics when the engine fails a conformance assertion.
// Long on purpose, the same reason `run`/`run_ehr_status` already are: one
// narrative — seed three compositions, then run each query shape `db:P6.21`–
// `P6.24` distinguishes — and splitting it into helpers would hide which
// assertion belongs to which query.
#[allow(clippy::too_many_lines)]
pub fn run_aql<S: Store>(store: &mut S) -> Result<()> {
    // Three distinct COMPOSITION containers, not three versions of one —
    // `find_compositions_by_archetype` (`db:P6.11`, `P6.12`) is a query over
    // an EHR's compositions, and a query that only ever saw one container
    // could not tell "found the row" from "found the only row there is".
    const CONTAINERS: [&str; 3] = [
        "10000000-0000-0000-0000-000000000001",
        "10000000-0000-0000-0000-000000000002",
        "10000000-0000-0000-0000-000000000003",
    ];

    use openehr::aql::{AqlQuery, Literal};
    use openehr::rm::data_structures::{Element, ItemSingle};
    use openehr::rm::data_types::{DataValue, DvBoolean, DvText};
    use openehr::rm::ehr::{AdminEntry, EntryAttrs};
    use std::collections::HashMap;

    let engine = store.engine();
    store.install()?;

    let ehr = sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr)?;

    // Declares every version the story commits (`db:H5.22`): containers 1 to 4
    // and 6 and 7 at version 1, 4 at version 2 (its deletion), and 5 at
    // versions 1 to 3 (its amendments). A few declared versions are never
    // committed. `H5.22` requires every commit to be declared, not every
    // declaration to be committed.
    let contribution_uid = "55555555-6666-7777-8888-999999999999";
    // Containers 1 to 8, versions 1 to 4: container 5's withdrawal is its
    // fourth version, and container 8 changes archetype at its second.
    let declared: Vec<String> = (1..=8)
        .flat_map(|c| {
            (1..=4).map(move |v| format!("10000000-0000-0000-0000-00000000000{c}::{SYSTEM}::{v}"))
        })
        .collect();
    store.create_contribution(
        &ehr_id,
        &sample_contribution_declaring(contribution_uid, &declared),
    )?;

    let responses = [
        DataValue::Boolean(DvBoolean::new(true)),
        DataValue::Text(DvText::new("pending").expect("fixture")),
        DataValue::Boolean(DvBoolean::new(false)),
    ];
    for (i, (container, response)) in CONTAINERS.iter().zip(responses).enumerate() {
        let n = u32::try_from(i).expect("three fits");
        let id: ObjectVersionId = format!("{container}::{SYSTEM}::1")
            .parse()
            .expect("fixture");
        let owner = ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr_id.clone()))
            .expect("fixture");
        let audit = AuditDetails::new(
            SYSTEM,
            DvDateTime::new(&format!("2026-08-01T09:{:02}:00Z", 10 + n)).expect("fixture"),
            audit_change_type::CREATION,
            PartyIdentified::named("Dr A Nurse")
                .expect("fixture")
                .into(),
        )
        .expect("fixture");
        let archetype = "openEHR-EHR-ADMIN_ENTRY.admission.v1";
        let admission = AdminEntry::new(
            LocatableAttrs::named("Admission", archetype)?
                .with_archetype_details(Archetyped::new(archetype, "1.1.0")?),
            EntryAttrs::about_subject(
                CodePhrase::new("ISO_639-1", "en")?,
                CodePhrase::new("IANA_character-sets", "UTF-8")?,
            ),
            ItemSingle::new(
                LocatableAttrs::named("Data", "at0001")?,
                Element::new(LocatableAttrs::named("Response", "at0002")?, response),
            )
            .into(),
        );
        let version: Version<Composition> = OriginalVersion::new(
            id,
            None,
            version_lifecycle_state::COMPLETE,
            Some(sample_composition(&format!("Encounter {n}")).with_content(admission.into())),
            audit,
            owner,
        )
        .expect("fixture")
        .into();
        store.commit_composition(
            &ehr_id,
            &in_contribution(&version, contribution_uid),
            contribution_uid,
        )?;
    }

    // A fourth container, committed and then logically deleted (`db:H5.2`).
    // `openehr_composition_index` keeps the row from its first, content-
    // bearing commit forever — nothing rewrites or removes it when a later
    // version supersedes or deletes the container — so this is the case a
    // naive executor gets wrong: trusting the index's own indexed version
    // uid instead of asking the store for the container's *current* one
    // would answer with a composition this record no longer has. Found
    // exactly this way, via `openehr-axa`'s own HTTP fixture reusing
    // `Encounter 1` for two different containers, one of which was later
    // deleted — the shared suite gets its own direct case for it here
    // rather than relying on that coincidence to keep catching it.
    let deleted_container = "10000000-0000-0000-0000-000000000004";
    let v1: ObjectVersionId = format!("{deleted_container}::{SYSTEM}::1")
        .parse()
        .expect("fixture");
    let v2: ObjectVersionId = format!("{deleted_container}::{SYSTEM}::2")
        .parse()
        .expect("fixture");
    let owner =
        ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr_id.clone())).expect("fixture");
    let create: Version<Composition> = OriginalVersion::new(
        v1.clone(),
        None,
        version_lifecycle_state::COMPLETE,
        Some(sample_composition("Encounter 3")),
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new("2026-08-01T09:13:00Z").expect("fixture"),
            audit_change_type::CREATION,
            PartyIdentified::named("Dr A Nurse")
                .expect("fixture")
                .into(),
        )
        .expect("fixture"),
        owner.clone(),
    )
    .expect("fixture")
    .into();
    store.commit_composition(
        &ehr_id,
        &in_contribution(&create, contribution_uid),
        contribution_uid,
    )?;
    let delete: Version<Composition> = OriginalVersion::new(
        v2,
        Some(v1),
        version_lifecycle_state::DELETED,
        None,
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new("2026-08-01T09:14:00Z").expect("fixture"),
            audit_change_type::DELETED,
            PartyIdentified::named("Dr A Nurse")
                .expect("fixture")
                .into(),
        )
        .expect("fixture"),
        owner,
    )
    .expect("fixture")
    .into();
    store.commit_composition(
        &ehr_id,
        &in_contribution(&delete, contribution_uid),
        contribution_uid,
    )?;

    let params = |ehr: &str| -> HashMap<String, Literal> {
        let mut p = HashMap::new();
        p.insert("ehrUid".to_owned(), Literal::String(ehr.to_owned()));
        p
    };

    // The plain case: every composition of the archetype, in the record.
    let all: AqlQuery = "
        SELECT c/name/value AS name
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        ORDER BY c/name/value
        LIMIT 10
    "
    .parse()?;
    let result = crate::aql::execute(store, &all, &params(&ehr_id.to_string()))?;
    assert_eq!(
        result.columns,
        vec!["name"],
        "{engine}: SELECT AS alias not used as the column header"
    );
    assert_eq!(
        result.rows,
        vec![
            vec![crate::aql::Cell::Str("Encounter 0".to_owned())],
            vec![crate::aql::Cell::Str("Encounter 1".to_owned())],
            vec![crate::aql::Cell::Str("Encounter 2".to_owned())],
        ],
        "{engine}: three distinct compositions, ORDER BY c/name/value ascending \
         — 'Encounter 3' must not appear, its container having since been \
         deleted (above)"
    );

    // db:P6.23: the same path yields true, "pending", false in index order.
    // A cross-family tie used to leave the first and last booleans out of order.
    let response = "c/content/data/item/value/value";
    for (direction, expected) in [
        ("ASC", crate::aql::Cell::Boolean(false)),
        ("DESC", crate::aql::Cell::Str("pending".to_owned())),
    ] {
        let query: AqlQuery = format!(
            "SELECT {response} FROM EHR e[ehr_id/value=$ehrUid] \
             CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
             ORDER BY {response} {direction} LIMIT 1"
        )
        .parse()?;
        let result = crate::aql::execute(store, &query, &params(&ehr_id.to_string()))?;
        assert_eq!(result.rows, vec![vec![expected]], "{engine}: {direction}");
    }

    // `WHERE`, narrowing to one.
    let filtered: AqlQuery = "
        SELECT c/name/value AS name
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        WHERE c/name/value = 'Encounter 1'
        LIMIT 10
    "
    .parse()?;
    let result = crate::aql::execute(store, &filtered, &params(&ehr_id.to_string()))?;
    assert_eq!(
        result.rows.len(),
        1,
        "{engine}: WHERE c/name/value = 'Encounter 1' matched {} rows",
        result.rows.len()
    );

    // Every comparison operator `db:P6.22` covers, and `AND`/`OR`/`NOT` —
    // not merely `=`, which the test above already exercises alone.
    for (clause, expected) in [
        ("c/name/value != 'Encounter 1'", 2),
        ("c/name/value > 'Encounter 1'", 1),
        ("c/name/value >= 'Encounter 1'", 2),
        ("c/name/value < 'Encounter 1'", 1),
        ("c/name/value <= 'Encounter 1'", 2),
        (
            "c/name/value >= 'Encounter 1' AND c/name/value <= 'Encounter 1'",
            1,
        ),
        (
            "c/name/value = 'Encounter 0' OR c/name/value = 'Encounter 2'",
            2,
        ),
        ("NOT c/name/value = 'Encounter 1'", 2),
    ] {
        let q: AqlQuery = format!(
            "SELECT c/name/value AS name \
             FROM EHR e[ehr_id/value=$ehrUid] \
                 CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
             WHERE {clause} \
             LIMIT 10"
        )
        .parse()?;
        let result = crate::aql::execute(store, &q, &params(&ehr_id.to_string()))?;
        assert_eq!(
            result.rows.len(),
            expected,
            "{engine}: WHERE {clause} matched {} rows, expected {expected}",
            result.rows.len()
        );
    }

    // `LIMIT`/`OFFSET` together.
    let paged: AqlQuery = "
        SELECT c/name/value AS name
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        ORDER BY c/name/value
        LIMIT 1 OFFSET 1
    "
    .parse()?;
    let result = crate::aql::execute(store, &paged, &params(&ehr_id.to_string()))?;
    assert_eq!(
        result.rows,
        vec![vec![crate::aql::Cell::Str("Encounter 1".to_owned())]],
        "{engine}: LIMIT 1 OFFSET 1 did not skip exactly one row"
    );

    // A query with no `LIMIT` is refused, not silently capped (`db:P6.15`).
    let unbounded: AqlQuery = "
        SELECT c/name/value
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
    "
    .parse()?;
    assert!(
        matches!(
            crate::aql::execute(store, &unbounded, &params(&ehr_id.to_string())),
            Err(crate::StoreError::AqlUnsupported(_))
        ),
        "{engine}: a query with no LIMIT was executed rather than refused"
    );

    // A construct outside the bounded subset is refused by name, not
    // partially executed (`db:P6.24`) — a second containment level, here.
    let too_deep: AqlQuery = "
        SELECT o/value
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
                CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.blood_pressure.v2]
        LIMIT 10
    "
    .parse()?;
    assert!(
        matches!(
            crate::aql::execute(store, &too_deep, &params(&ehr_id.to_string())),
            Err(crate::StoreError::AqlUnsupported(_))
        ),
        "{engine}: a two-level CONTAINS tree was executed rather than refused"
    );

    // ---- amendment: one row per container, judged on its *current* content --
    //
    // `openehr_composition_index` gains a row per content-bearing version, so a
    // container amended twice has three index rows. `db:D-20`: the executor
    // answered once per row, so one encounter was counted three times. Added
    // last so the assertions above, which count rows, are untouched.
    //
    // Three cases in one place, because each guards against a different wrong
    // fix: (1) the amended container appears once, and as its latest content;
    // (2) its *earlier* content no longer matches; (3) two different containers
    // with the same display name stay two rows -- deduplicating on the value
    // would pass (1) and fail here.
    let amended = "10000000-0000-0000-0000-000000000005";
    for (n, name) in [(1_u32, "Amended 1"), (2, "Amended 2"), (3, "Amended 3")] {
        let id: ObjectVersionId = format!("{amended}::{SYSTEM}::{n}")
            .parse()
            .expect("fixture");
        let preceding: Option<ObjectVersionId> = (n > 1).then(|| {
            format!("{amended}::{SYSTEM}::{}", n - 1)
                .parse()
                .expect("fixture")
        });
        let version: Version<Composition> = OriginalVersion::new(
            id,
            preceding,
            version_lifecycle_state::COMPLETE,
            Some(sample_composition(name)),
            AuditDetails::new(
                SYSTEM,
                DvDateTime::new(&format!("2026-08-01T09:{:02}:00Z", 20 + n)).expect("fixture"),
                // Indexed, not branched on `n`: a comparison here is a mutant no
                // assertion can kill, because nothing reads the change type back.
                [
                    audit_change_type::CREATION,
                    audit_change_type::AMENDMENT,
                    audit_change_type::AMENDMENT,
                ][usize::try_from(n - 1).expect("one to three")],
                PartyIdentified::named("Dr A Nurse")
                    .expect("fixture")
                    .into(),
            )
            .expect("fixture"),
            ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr_id.clone()))
                .expect("fixture"),
        )
        .expect("fixture")
        .into();
        store.commit_composition(
            &ehr_id,
            &in_contribution(&version, contribution_uid),
            contribution_uid,
        )?;
    }
    for twin in [
        "10000000-0000-0000-0000-000000000006",
        "10000000-0000-0000-0000-000000000007",
    ] {
        let id: ObjectVersionId = format!("{twin}::{SYSTEM}::1").parse().expect("fixture");
        let version: Version<Composition> = OriginalVersion::new(
            id,
            None,
            version_lifecycle_state::COMPLETE,
            Some(sample_composition("Twin")),
            AuditDetails::new(
                SYSTEM,
                DvDateTime::new("2026-08-01T09:30:00Z").expect("fixture"),
                audit_change_type::CREATION,
                PartyIdentified::named("Dr A Nurse")
                    .expect("fixture")
                    .into(),
            )
            .expect("fixture"),
            ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr_id.clone()))
                .expect("fixture"),
        )
        .expect("fixture")
        .into();
        store.commit_composition(
            &ehr_id,
            &in_contribution(&version, contribution_uid),
            contribution_uid,
        )?;
    }

    let rows_where = |store: &S, name: &str| -> Result<usize> {
        let q: AqlQuery = format!(
            "SELECT c/name/value AS name FROM EHR e[ehr_id/value=$ehrUid] \
             CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] \
             WHERE c/name/value = '{name}' LIMIT 10"
        )
        .parse()?;
        Ok(
            crate::aql::execute(store, &q, &params(&ehr_id.to_string()))?
                .rows
                .len(),
        )
    };
    assert_eq!(
        rows_where(store, "Amended 3")?,
        1,
        "{engine}: a container amended twice must answer once, as its current content"
    );
    assert_eq!(
        rows_where(store, "Amended 1")?,
        0,
        "{engine}: an amended-away version's content must not match"
    );
    assert_eq!(
        rows_where(store, "Amended 2")?,
        0,
        "{engine}: an amended-away version's content must not match"
    );
    assert_eq!(
        rows_where(store, "Twin")?,
        2,
        "{engine}: two different containers sharing a display name are two rows"
    );

    // (4) Withdrawn after its amendments: a deletion is a new version with no
    // content (`db:H5.2`), so the container matches nothing, although three
    // of its index rows still name the archetype.
    store.commit_composition(
        &ehr_id,
        &in_contribution(&amendment(&ehr_id, amended, 4, None, 24), contribution_uid),
        contribution_uid,
    )?;
    assert_eq!(
        rows_where(store, "Amended 3")?,
        0,
        "{engine}: a withdrawn container must not answer as its last content"
    );

    // (5) An amendment that changes the archetype. The container's first index
    // row still says `encounter`, and its current content is a `report`: it
    // answers the `report` query once, and the `encounter` query not at all.
    let changed = "10000000-0000-0000-0000-000000000008";
    let report = "openEHR-EHR-COMPOSITION.report.v1";
    store.commit_composition(
        &ehr_id,
        &in_contribution(
            &amendment(&ehr_id, changed, 1, Some(sample_composition("Changed")), 25),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    store.commit_composition(
        &ehr_id,
        &in_contribution(
            &amendment(
                &ehr_id,
                changed,
                2,
                Some(composition_of("Changed", report)),
                26,
            ),
            contribution_uid,
        ),
        contribution_uid,
    )?;
    assert_eq!(
        rows_where(store, "Changed")?,
        0,
        "{engine}: a container amended to another archetype must not match its old one"
    );
    let as_report: AqlQuery = format!(
        "SELECT c/name/value AS name FROM EHR e[ehr_id/value=$ehrUid] \
         CONTAINS COMPOSITION c[{report}] LIMIT 10"
    )
    .parse()?;
    assert_eq!(
        crate::aql::execute(store, &as_report, &params(&ehr_id.to_string()))?
            .rows
            .len(),
        1,
        "{engine}: a container amended to another archetype answers as the new one, once"
    );

    Ok(())
}

/// Version `n` of `container`, carrying `composition` or, for `None`, a
/// deletion; the change type follows (creation, amendment, deletion).
fn amendment(
    ehr_id: &HierObjectId,
    container: &str,
    n: u32,
    composition: Option<Composition>,
    minute: u32,
) -> Version<Composition> {
    let id = |v: u32| -> ObjectVersionId {
        format!("{container}::{SYSTEM}::{v}")
            .parse()
            .expect("fixture")
    };
    let (lifecycle, change) = match (&composition, n) {
        (None, _) => (version_lifecycle_state::DELETED, audit_change_type::DELETED),
        (Some(_), 1) => (
            version_lifecycle_state::COMPLETE,
            audit_change_type::CREATION,
        ),
        (Some(_), _) => (
            version_lifecycle_state::COMPLETE,
            audit_change_type::AMENDMENT,
        ),
    };
    OriginalVersion::new(
        id(n),
        (n > 1).then(|| id(n - 1)),
        lifecycle,
        composition,
        AuditDetails::new(
            SYSTEM,
            DvDateTime::new(&format!("2026-08-01T09:{minute:02}:00Z")).expect("fixture"),
            change,
            PartyIdentified::named("Dr A Nurse")
                .expect("fixture")
                .into(),
        )
        .expect("fixture"),
        ObjectRef::new("local", "EHR", ObjectId::HierObjectId(ehr_id.clone())).expect("fixture"),
    )
    .expect("fixture")
    .into()
}

/// [`sample_composition`] under another archetype.
fn composition_of(name: &str, archetype: &str) -> Composition {
    Composition::new(
        LocatableAttrs::named(name, archetype)
            .expect("literal")
            .with_archetype_details(Archetyped::new(archetype, "1.1.0").expect("literal")),
        composition_category::EVENT,
        PartyIdentified::named("Dr A Nurse")
            .expect("literal")
            .into(),
        CodePhrase::new("ISO_639-1", "en").expect("literal"),
        CodePhrase::new("ISO_3166-1", "GB").expect("literal"),
    )
    .expect("literal")
}

/// The sum of statement counts, which come from the crate's own static tables
/// and not from input. RCA-AGG-1: a checked add, and a harness that panics on
/// failure by contract names the overflow instead of wrapping.
fn checked_total(mut counts: impl Iterator<Item = usize>) -> usize {
    let Some(total) = counts.try_fold(0_usize, usize::checked_add) else {
        panic!("conformance: the statement count does not fit usize");
    };
    total
}

/// Checks one dialect's DDL without a database.
///
/// # Panics
///
/// Panics on a conformance failure, naming what broke.
pub fn check_dialect(dialect: &dyn Dialect) {
    let name = dialect.name();
    let statements = dialect.ddl();
    let index_statements = if dialect.index_idempotence() == crate::Idempotence::Inline {
        0
    } else {
        checked_total(crate::TABLES.iter().map(|t| t.indexes.len()))
    };
    assert_eq!(
        statements.len(),
        crate::TABLES.len()
            + index_statements
            + checked_total(
                crate::TABLES
                    .iter()
                    .filter(|t| t.append_only)
                    .map(|t| dialect.append_only_sql(t).len()),
            ),
        "{name}: unexpected statement count"
    );

    // `M3.43`: canonical JSON must be held in a column that returns the bytes it
    // was given. The chain's content digest is SHA-256 over those bytes
    // (`M3.16`), so an engine that reorders keys or rewrites numbers makes the
    // digest unrecomputable from storage — and MySQL's `JSON` did worse than
    // that, rewriting a magnitude of `1.10` as `1.1` and losing the precision
    // the value asserts (`D-08`, `lib:J9.13`).
    //
    // **This is a denylist, and a denylist is only as wide as its list.** It
    // catches the two spellings that were actually wrong and any engine that
    // later adopts them; it cannot catch a normalizing type nobody here has
    // heard of. The check that does not depend on a list is the byte round-trip
    // in `scripts/verify-schema.sh`, which puts canonical JSON into a real
    // server and compares what comes back. This exists so the mistake is caught
    // at `cargo test` rather than only where a container runs.
    let json_column = dialect.col_sql(crate::ColTy::Json).to_ascii_lowercase();
    for normalizing in ["jsonb", "json"] {
        assert_ne!(
            json_column, normalizing,
            "{name}: ColTy::Json is `{json_column}`, a type whose contract permits \
             reordering keys or rewriting numbers; canonical JSON must round-trip \
             byte for byte (M3.43, D-08)"
        );
    }

    // A dialect that declares `Guard` must actually wrap the statement. The
    // default `guard` returns its input unchanged, so a dialect could declare a
    // guard, inherit the default, and emit bare non-idempotent DDL that reads as
    // protected — which is what SQL Server and Oracle did until a live MySQL run
    // exposed the shape. Documentation of a mechanism is not the mechanism.
    for (kind, idempotence) in [
        (crate::ObjectKind::Table, dialect.table_idempotence()),
        (crate::ObjectKind::Index, dialect.index_idempotence()),
    ] {
        if idempotence == crate::Idempotence::Guard {
            let bare = "CREATE SOMETHING x";
            assert_ne!(
                dialect.guard(kind, "x", bare),
                bare,
                "{name}: declares Guard for {kind:?} but guard() does not wrap"
            );
        }
    }

    // Every append-only table must be enforced in the schema. A guarantee kept
    // only in application code ends the first time somebody opens a SQL console,
    // and every engine this crate targets has triggers.
    for table in crate::TABLES.iter().filter(|t| t.append_only) {
        assert!(
            !dialect.append_only_sql(table).is_empty(),
            "{name}: {} is append-only but the dialect enforces nothing",
            table.name
        );
    }

    // Indexes must reach the script one way or the other. Inline or separate is
    // the dialect's choice; absent is not.
    let script_all = crate::ddl_script(dialect);
    for table in crate::TABLES {
        for index in table.indexes {
            assert!(
                script_all.contains(&dialect.quote(index.name)),
                "{name}: index {} never reaches the DDL",
                index.name
            );
        }
    }

    let script = crate::ddl_script(dialect);
    for table in crate::TABLES {
        assert!(
            script.contains(&dialect.quote(table.name)),
            "{name}: {} is missing from the DDL",
            table.name
        );
        for column in table.columns {
            assert!(
                script.contains(&dialect.quote(column.name)),
                "{name}: {}.{} is missing",
                table.name,
                column.name
            );
        }
    }

    // Every logical type must map to something non-empty, and a `_text` instant
    // must not map to the same type as its derived partner — if they did, the
    // dialect has collapsed the distinction the schema exists to keep.
    for ty in [
        crate::ColTy::Id(255),
        crate::ColTy::Text(255),
        crate::ColTy::LongText,
        crate::ColTy::Json,
        crate::ColTy::Instant,
        crate::ColTy::InstantUtc,
        crate::ColTy::Int,
        crate::ColTy::Bool,
    ] {
        assert!(
            !dialect.col_sql(ty).is_empty(),
            "{name}: {ty:?} maps to nothing"
        );
    }
    assert_ne!(
        dialect.col_sql(crate::ColTy::Instant),
        dialect.col_sql(crate::ColTy::InstantUtc),
        "{name}: the authoritative and derived instant columns have the same type, \
         so the lexical form is not being preserved (D3.10)"
    );
}

/// Asserts that no two dialects emit the same DDL.
///
/// This is finding **F-08** of the sibling FHIR monorepo, made impossible: that
/// port's Oracle DDL emitter silently emitted `MySQL` types for as long as the
/// fork existed, because nothing compared them.
///
/// # Panics
///
/// Panics naming the two dialects that agree.
pub fn dialects_are_distinct(dialects: &[&dyn Dialect]) {
    for (i, a) in dialects.iter().enumerate() {
        for b in dialects.iter().skip(i + 1) {
            assert_ne!(
                crate::ddl_script(*a),
                crate::ddl_script(*b),
                "{} and {} emit identical DDL — one of them is not its own engine",
                a.name(),
                b.name()
            );
        }
    }
}

/// Checks that quoting an identifier cannot break out of the quotes.
///
/// This is the property a fuzzer drives, and it is the one with a security
/// consequence: an archetype id arriving from a caller reaches a `WHERE` clause
/// (`P6.12`), and an identifier that escapes its delimiter is SQL injection.
///
/// The delimiters are discovered rather than hard-coded, by asking the dialect
/// to quote the empty string — so this works for `"…"`, `` `…` ``, and `[…]`
/// alike, and a dialect that invents a fourth style is covered without editing
/// this function.
///
/// The property, stated exactly: the quoted form is `open`, then a body, then
/// `close`; every `close` inside the body occurs as a doubled pair; and
/// undoubling those pairs recovers the original identifier. A dialect that
/// satisfies this cannot emit an identifier that terminates its own quoting.
///
/// Note that only `close` is escaped. `[` inside a T-SQL `[…]` needs no
/// escaping and is passed through, which is correct rather than an oversight.
///
/// # Panics
///
/// Panics naming the dialect and the input when the property fails.
pub fn check_quote<D: Dialect + ?Sized>(dialect: &D, identifier: &str) {
    let empty = dialect.quote("");
    let mut delim = empty.chars();
    let (Some(open), Some(close)) = (delim.next(), empty.chars().last()) else {
        panic!("{}: quote(\"\") produced no delimiters", dialect.name());
    };

    let quoted = dialect.quote(identifier);
    assert!(
        quoted.starts_with(open),
        "{}: quote({identifier:?}) does not open with {open:?}",
        dialect.name()
    );
    assert!(
        quoted.len() > open.len_utf8(),
        "{}: quote({identifier:?}) is shorter than its own delimiters",
        dialect.name()
    );
    assert!(
        quoted.ends_with(close),
        "{}: quote({identifier:?}) does not close with {close:?}",
        dialect.name()
    );

    let body = &quoted[open.len_utf8()..quoted.len() - close.len_utf8()];
    let mut chars = body.chars();
    let mut unescaped = String::with_capacity(body.len());
    while let Some(c) = chars.next() {
        if c == close {
            assert_eq!(
                chars.next(),
                Some(close),
                "{}: quote({identifier:?}) leaves an unescaped {close:?} in the body — \
                 the identifier terminates its own quoting",
                dialect.name()
            );
        }
        unescaped.push(c);
    }
    assert_eq!(
        unescaped,
        identifier,
        "{}: quote({identifier:?}) does not round-trip",
        dialect.name()
    );
}

/// Checks that a dialect maps every logical column type to something usable.
///
/// Total over its input by construction — `ColTy` is not `#[non_exhaustive]`
/// and dialects carry no wildcard arm (`M3.30`) — so this drives the arbitrary
/// lengths, which are where a `VARCHAR(0)` or an overflowing bound would come
/// from.
///
/// # Panics
///
/// Panics naming the dialect and the type when the mapping is unusable.
pub fn check_col_sql<D: Dialect + ?Sized>(dialect: &D, ty: crate::ColTy) {
    let sql = dialect.col_sql(ty);
    assert!(
        !sql.trim().is_empty(),
        "{}: {ty:?} maps to an empty SQL type",
        dialect.name()
    );
    assert!(
        !sql.contains('\n'),
        "{}: {ty:?} maps to a multi-line SQL type: {sql:?}",
        dialect.name()
    );
    // The two halves of an instant pair must stay distinguishable whatever the
    // bound (`M3.31`); a fuzzer varying `Id(n)`/`Text(n)` must not be able to
    // collapse them.
    if !matches!(ty, crate::ColTy::Instant) {
        return;
    }
    assert_ne!(
        sql,
        dialect.col_sql(crate::ColTy::InstantUtc),
        "{}: the authoritative and derived instant columns share a type",
        dialect.name()
    );
}

/// Drives the projection with a composition that passed no constructor.
///
/// This is the fuzz property for `openehr-store`, and it lives here rather
/// than in `openehr-store-fuzz` for the reason `W0.26` gives: a property in a
/// harness is a property one harness has.
///
/// The projection is where a `COMPOSITION` becomes rows, and a composition
/// read from JSON reached it having been checked by nothing (`V9.8`). Three
/// properties, and the third is the one with teeth:
///
/// 1. **Total.** `Ok` or `Err`, never a panic. `Err` is the correct answer for
///    a composition with no `archetype_details` — there is nothing to put in
///    `archetype_id`, and an invented one would not be a fact.
/// 2. **Deterministic.** Projected twice, the rows are equal. The row is what
///    a content digest is taken over downstream, so a projection that varied —
///    with map iteration order, say — would produce a record that failed its
///    own integrity check on the next read.
/// 3. **The derived instant column is a function of the authoritative one**
///    (`M3.31`). `…_text` is exact and authoritative; `…_utc` is derived and
///    nullable. Re-deriving the second from the first must give the same
///    answer, or SQL and Rust disagree about one record — and `2024-05` is a
///    date known to the month, not `2024-05-01`, so the derived half is `None`
///    and must stay `None`.
///
/// # Panics
///
/// Panics naming the property when one fails.
/// Returns whether the composition projected at all — `false` for one with no
/// `archetype_details`, which is a refusal and not a failure.
///
/// It returns anything because otherwise it could not fail. Mutation testing
/// replaced this whole function with `()` and nothing in this repository
/// noticed: it is called only from `openehr-store-fuzz`, `cargo test` does not
/// run fuzz targets, and a property that asserts nothing never crashes — so the
/// `fuzz` job would have stayed green over a deleted property (`db:D-10`).
/// Reporting what it checked is what makes that observable to a test.
#[must_use]
pub fn check_projection(version_uid: &str, ehr_id: &str, composition: &Composition) -> bool {
    let first = crate::record::CompositionIndexRow::project(version_uid, ehr_id, composition);
    let second = crate::record::CompositionIndexRow::project(version_uid, ehr_id, composition);

    projection_outcome(first, second)
}

fn projection_outcome(
    first: Result<crate::record::CompositionIndexRow>,
    second: Result<crate::record::CompositionIndexRow>,
) -> bool {
    match (first, second) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a, b, "projection is not deterministic");
            for (which, instant) in [
                ("context_start", &a.context_start),
                ("context_end", &a.context_end),
            ] {
                let Some(stored) = instant else { continue };
                check_stored_instant(which, stored);
            }
            true
        }
        (Err(_), Err(_)) => false,
        (a, b) => panic!(
            "projection is not deterministic: one call {} and the other {}",
            if a.is_ok() { "succeeded" } else { "failed" },
            if b.is_ok() { "succeeded" } else { "failed" },
        ),
    }
}

/// The two halves of a stored instant agree, and the derived half is derived.
///
/// # Panics
///
/// Panics naming the column when they do not.
pub fn check_stored_instant(column: &str, stored: &crate::record::StoredInstant) {
    let parsed: openehr::base::iso8601::DateTime = stored
        .text
        .parse()
        .unwrap_or_else(|e| panic!("{column}: the authoritative text does not re-parse: {e}"));
    assert_eq!(
        parsed.as_str(),
        stored.text,
        "{column}: the authoritative text is not lexically preserved (`D3.10`)"
    );
    let rederived = crate::record::StoredInstant::from_date_time(&parsed);
    assert_eq!(
        rederived.utc_seconds, stored.utc_seconds,
        "{column}: the derived UTC column is not a function of the authoritative text — \
         SQL and Rust would disagree about one record"
    );
}

/// Drives `verify_versions` with rows that passed no constructor.
///
/// `verify_versions` answers "has this record been tampered with", over rows
/// that came out of a database and may have been edited there — which is the
/// whole reason the function exists. Its input is therefore untrusted by
/// construction, and a panic in it is a denial of service against the integrity
/// check itself: the answer a reader needs most is exactly the one they stop
/// being able to get.
///
/// The property is totality, plus the one structural claim the function makes
/// unconditionally: an empty container is `Empty` and never `Verified`, because
/// nothing was checked. `C0.13` is that rule in general form.
///
/// # Panics
///
/// Panics when the property fails.
/// Returns how many versions had their tamper detection **provoked** — zero
/// for an empty container, and zero for a history that did not verify in the
/// first place, because there is nothing to prove about a chain already broken.
///
/// It returns a count for the reason [`check_projection`] returns a bool, and
/// the count is the more useful of the two: it distinguishes "verified a
/// hundred-version history and re-broke every one of them" from "returned
/// early", which the fuzz target could not otherwise tell apart (`db:D-10`).
#[must_use]
pub fn check_verify_versions(rows: &[crate::record::VersionRow]) -> usize {
    use crate::integrity::{Integrity, verify_versions};

    let verdict = verify_versions(rows, &[]);
    if rows.is_empty() {
        assert_eq!(
            verdict,
            Integrity::Empty,
            "an empty container must report Empty, never a verdict about nothing"
        );
    }
    // Running it twice is not redundant: it is the check that the verdict does
    // not depend on anything outside the rows.
    assert_eq!(
        verdict,
        verify_versions(rows, &[]),
        "verify_versions is not a function of its input"
    );

    // **The half that can fail.** Everything above holds for any input given a
    // correct `verify_versions`, which makes it unfalsifiable: the whole
    // function could be replaced with `()` and no test in this repository would
    // notice — which is precisely what mutation testing found (`W-18`,
    // `db:D-10`). `W0.28` requires a property to be shown to fail against a
    // broken implementation, and a property that cannot fail is a control that
    // always reports success.
    //
    // So the property now **provokes** the answer it is about. A history that
    // verifies must stop verifying when a byte of its content changes; that is
    // the entire purpose of the chain (`M3.16`), and it is falsifiable by
    // construction rather than by imagination.
    if !matches!(verdict, Integrity::Verified | Integrity::Unkeyed) {
        return 0;
    }
    let mut provoked = 0;
    {
        for i in 0..rows.len() {
            let mut tampered = rows.to_vec();
            let row = &mut tampered[i];
            row.data_json = Some(match row.data_json.take() {
                // A byte that changes the content without changing its length,
                // so nothing but the digest can notice.
                Some(json) => format!("{json} "),
                None => "null ".to_owned(),
            });
            assert_tamper_detected(verify_versions(&tampered, &[]), i);
            provoked += 1;
        }
    }
    provoked
}

fn assert_tamper_detected(verdict: crate::integrity::Integrity, expected_at: usize) {
    use crate::integrity::{Breach, Integrity};

    match verdict {
        Integrity::Broken { at, reason, .. } => {
            assert_eq!(at, expected_at, "the wrong version was named as altered");
            assert_eq!(
                reason,
                Breach::ContentAltered,
                "an edited version was reported as something other than altered"
            );
        }
        other => panic!(
            "editing version {expected_at}'s content left the history reporting {other:?} — \
             the chain does not detect the thing it exists to detect"
        ),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod store_tests {
    //! The shared suite must execute in its owner crate as well as in engine
    //! crates. This deliberately small in-memory adapter is test support, not
    //! another advertised store: it gives owner-crate coverage and mutation
    //! testing a faithful driver without creating a dependency cycle through
    //! `openehr-sqlite`.

    use super::{
        EHR_STATUS_RECORD, run, run_append_order, run_aql, run_aql_paths, run_aql_times,
        run_atomic_creation, run_contribution_membership, run_deletion_content, run_ehr_scope,
        run_ehr_status, run_ehr_status_binding, run_fractional_history, run_is_modifiable_gate,
        run_language_validation, run_paging, run_partial_history, run_status_amendment,
    };
    use super::{
        in_contribution, run_contribution_identity, run_ehr_round_trip, run_historical_agreement,
    };
    use crate::record::{CompositionIndexRow, VersionRow};
    use crate::{CommitOutcome, Result, Store, StoreError, check_commit_rules};
    use openehr::base::iso8601::DateTime;
    use openehr::base::{HierObjectId, ObjectVersionId};
    use openehr::rm::common::{Contribution, Version};
    use openehr::rm::data_types::DvDateTime;
    use openehr::rm::ehr::{Composition, Ehr, EhrStatus};
    use openehr::validation::Validate as _;
    use serde::Serialize;
    use std::cell::Cell;
    use std::cmp::Ordering;
    use std::collections::HashMap;

    // The bools are independent fault-injection switches, one per failure
    // path the owner suite must observe; a state machine would only hide that.
    #[allow(clippy::struct_excessive_bools)]
    #[derive(Default)]
    struct MemoryStore {
        ehrs: HashMap<String, Ehr>,
        versions: Vec<VersionRow>,
        indexes: Vec<CompositionIndexRow>,
        omit_indexed_content: bool,
        owners: HashMap<String, (String, String)>,
        fail_owner_lookup: bool,
        version_reads: Cell<usize>,
        fail_history_read: bool,
        refuse_reactivated_content: bool,
        refuse_creation: bool,
        compositions_before_failure: Option<usize>,
        contributions: HashMap<String, crate::record::ContributionRow>,
    }

    impl MemoryStore {
        fn missing(kind: &'static str, id: &str) -> StoreError {
            StoreError::NotFound {
                kind,
                id: id.to_owned(),
            }
        }

        fn rows(&self, container: &str) -> Vec<VersionRow> {
            let mut rows: Vec<_> = self
                .versions
                .iter()
                .filter(|row| row.versioned_object_uid == container)
                .cloned()
                .collect();
            rows.sort_by_key(|row| (row.trunk_version, row.branch_number, row.branch_version));
            rows
        }

        fn prepare<T: Serialize>(
            &self,
            ehr_id: &HierObjectId,
            rm_type: &str,
            version: &Version<T>,
            contribution_uid: &str,
        ) -> Result<(VersionRow, bool)> {
            let container = version.uid().object_id().to_string();
            let head = self.rows(&container).last().cloned();
            // `db:H5.19`: an existing container belongs to one `EHR`.
            if head.is_some() {
                let id = HierObjectId::new(version.uid().object_id().clone(), None)?;
                crate::require_owned(self, ehr_id, &id, rm_type, "versioned_object", &container)?;
            }
            let head_rule = head
                .as_ref()
                .map(|row| (row.uid.clone(), row.trunk_version));
            check_commit_rules(
                head_rule.as_ref(),
                self.versions
                    .iter()
                    .any(|row| row.uid == version.uid().to_string()),
                version.uid(),
                version.preceding_version_uid(),
            )?;
            // `db:H5.22`: after the commit rules, as every engine orders it.
            crate::check_membership(
                self.contributions
                    .get(contribution_uid)
                    .map(|c| (c.ehr_id.clone(), c.versions_json.clone())),
                &ehr_id.to_string(),
                contribution_uid,
                &version.uid().to_string(),
            )?;
            let previous = head.as_ref().map(|row| row.chain.digest);
            Ok((
                VersionRow::project(version, contribution_uid, previous, None)?,
                head.is_none(),
            ))
        }
    }

    impl Store for MemoryStore {
        fn engine(&self) -> &'static str {
            "owner-memory"
        }

        fn install(&mut self) -> Result<()> {
            Ok(())
        }

        fn create_ehr(&mut self, ehr: &Ehr) -> Result<()> {
            if self.refuse_creation {
                return Err(StoreError::Engine {
                    engine: "owner-memory",
                    message: "injected refusal to create".to_owned(),
                });
            }
            ehr.validate_ok()?;
            crate::require_storable_ehr(self.engine(), ehr)?;
            let id = ehr.ehr_id().to_string();
            if self.ehrs.contains_key(&id) {
                return Err(crate::StoreError::Conflict { kind: "ehr", id });
            }
            self.ehrs.insert(id, ehr.clone());
            Ok(())
        }

        fn get_ehr(&self, ehr_id: &HierObjectId) -> Result<Ehr> {
            let id = ehr_id.to_string();
            self.ehrs
                .get(&id)
                .cloned()
                .ok_or_else(|| Self::missing("ehr", &id))
        }

        fn create_contribution(
            &mut self,
            ehr_id: &HierObjectId,
            contribution: &Contribution,
        ) -> Result<()> {
            self.get_ehr(ehr_id)?;
            let uid = contribution.uid().to_string();
            if self.contributions.contains_key(&uid) {
                return Err(crate::StoreError::Conflict {
                    kind: "contribution",
                    id: uid,
                });
            }
            let row = crate::record::ContributionRow::project(&ehr_id.to_string(), contribution)?;
            self.contributions.insert(uid, row);
            Ok(())
        }

        fn commit_composition(
            &mut self,
            ehr_id: &HierObjectId,
            version: &Version<Composition>,
            contribution_uid: &str,
        ) -> Result<CommitOutcome> {
            if let Some(left) = self.compositions_before_failure.as_mut() {
                *left = left.checked_sub(1).ok_or_else(|| StoreError::Engine {
                    engine: "owner-memory",
                    message: "injected commit failure".to_owned(),
                })?;
            }
            version.validate_ok()?;
            let ehr = self.get_ehr(ehr_id)?;
            if !crate::ehr_is_modifiable(self, &ehr)? {
                return Err(crate::StoreError::NotModifiable {
                    ehr_id: ehr_id.to_string(),
                });
            }
            if self.refuse_reactivated_content && self.rows(EHR_STATUS_RECORD).len() >= 2 {
                return Err(crate::StoreError::Engine {
                    engine: "owner-memory",
                    message: "injected refusal after reactivation".to_owned(),
                });
            }
            let (row, created_container) =
                self.prepare(ehr_id, "COMPOSITION", version, contribution_uid)?;
            self.owners
                .entry(version.uid().object_id().to_string())
                .or_insert_with(|| (ehr_id.to_string(), "COMPOSITION".to_owned()));
            if let Some(composition) = version.data() {
                self.indexes.push(CompositionIndexRow::project(
                    &row.uid,
                    &ehr_id.to_string(),
                    composition,
                )?);
            }
            self.versions.push(row);
            Ok(CommitOutcome {
                version_uid: version.uid().clone(),
                created_container,
            })
        }

        fn commit_ehr_status(
            &mut self,
            ehr_id: &HierObjectId,
            version: &Version<EhrStatus>,
            contribution_uid: &str,
        ) -> Result<CommitOutcome> {
            version.validate_ok()?;
            let ehr = self.get_ehr(ehr_id)?;
            let container_uid = version.uid().object_id().to_string();
            crate::require_ehr_status_container(&ehr, &container_uid)?;
            let (row, created_container) =
                self.prepare(ehr_id, "EHR_STATUS", version, contribution_uid)?;
            self.owners
                .entry(version.uid().object_id().to_string())
                .or_insert_with(|| (ehr_id.to_string(), "EHR_STATUS".to_owned()));
            self.versions.push(row);
            Ok(CommitOutcome {
                version_uid: version.uid().clone(),
                created_container,
            })
        }

        // `db:H5.23`: each step is undone if a later one refuses. The status
        // commit writes nothing until its checks pass, so only the first two
        // steps' rows can need removing.
        fn create_ehr_with_status(
            &mut self,
            ehr: &Ehr,
            contribution: &Contribution,
            status: &Version<EhrStatus>,
        ) -> Result<CommitOutcome> {
            let ehr_id = ehr.ehr_id().clone();
            let contribution_uid = contribution.uid().to_string();
            self.create_ehr(ehr)?;
            let rest = self
                .create_contribution(&ehr_id, contribution)
                .map_err(|e| (e, false))
                .and_then(|()| {
                    self.commit_ehr_status(
                        &ehr_id,
                        &in_contribution(status, &contribution_uid),
                        &contribution_uid,
                    )
                    .map_err(|e| (e, true))
                });
            rest.map_err(|(error, contributed)| {
                if contributed {
                    self.contributions.remove(&contribution_uid);
                }
                self.ehrs.remove(&ehr_id.to_string());
                error
            })
        }

        // `db:H5.25`: the status commit writes nothing until its checks pass, so
        // only the contribution can need removing.
        fn commit_ehr_status_with_contribution(
            &mut self,
            ehr_id: &HierObjectId,
            contribution: &Contribution,
            status: &Version<EhrStatus>,
        ) -> Result<CommitOutcome> {
            let contribution_uid = contribution.uid().to_string();
            self.get_ehr(ehr_id)?;
            self.create_contribution(ehr_id, contribution)?;
            self.commit_ehr_status(
                ehr_id,
                &in_contribution(status, &contribution_uid),
                &contribution_uid,
            )
            .inspect_err(|_| {
                self.contributions.remove(&contribution_uid);
            })
        }

        fn get_version(&self, uid: &ObjectVersionId) -> Result<VersionRow> {
            let id = uid.to_string();
            let mut row = self
                .versions
                .iter()
                .find(|row| row.uid == id)
                .cloned()
                .ok_or_else(|| Self::missing("version", &id))?;
            let read = self.version_reads.get();
            self.version_reads.set(read + 1);
            if self.omit_indexed_content && read > 0 {
                row.data_json = None;
            }
            Ok(row)
        }

        fn versioned_object_owner(
            &self,
            versioned_object_uid: &HierObjectId,
        ) -> Result<(HierObjectId, String)> {
            if self.fail_owner_lookup {
                return Err(crate::StoreError::Engine {
                    engine: "owner-memory",
                    message: "injected owner lookup failure".to_owned(),
                });
            }
            let id = versioned_object_uid.to_string();
            let (ehr, rm_type) = self
                .owners
                .get(&id)
                .ok_or_else(|| Self::missing("versioned_object", &id))?;
            Ok((ehr.parse()?, rm_type.clone()))
        }

        fn latest_version(&self, versioned_object_uid: &HierObjectId) -> Result<VersionRow> {
            let id = versioned_object_uid.to_string();
            self.rows(&id)
                .pop()
                .ok_or_else(|| Self::missing("versioned_object", &id))
        }

        fn version_at_time(
            &self,
            versioned_object_uid: &HierObjectId,
            at: &DvDateTime,
        ) -> Result<VersionRow> {
            let id = versioned_object_uid.to_string();
            if self.fail_history_read {
                return Err(crate::StoreError::Engine {
                    engine: "owner-memory",
                    message: "injected historical read failure".to_owned(),
                });
            }
            if crate::record::StoredInstant::from_date_time(at.value())
                .utc_seconds
                .is_none()
            {
                return Err(Self::missing("versioned_object", &id));
            }
            self.rows(&id)
                .into_iter()
                .filter_map(|row| {
                    row.audit_time_committed.utc_seconds?;
                    let time: DateTime = row.audit_time_committed.text.parse().ok()?;
                    time.semantic_cmp(at.value())
                        .is_some_and(|ordering| ordering != Ordering::Greater)
                        .then_some((time, row))
                })
                .max_by(|(left_time, left), (right_time, right)| {
                    left_time
                        .earliest_cmp(right_time)
                        .unwrap_or(Ordering::Equal)
                        .then_with(|| left.trunk_version.cmp(&right.trunk_version))
                })
                .map(|(_, row)| row)
                .ok_or_else(|| Self::missing("versioned_object", &id))
        }

        fn all_versions(&self, versioned_object_uid: &HierObjectId) -> Result<Vec<VersionRow>> {
            Ok(self.rows(&versioned_object_uid.to_string()))
        }

        fn chain_checkpoint(&self, versioned_object_uid: &HierObjectId) -> Result<String> {
            let rows = self.rows(&versioned_object_uid.to_string());
            let head = rows.last().ok_or_else(|| {
                Self::missing("versioned_object", &versioned_object_uid.to_string())
            })?;
            Ok(format!(
                "entries={} head={:?} version={}",
                rows.len(),
                head.chain.digest,
                head.uid
            ))
        }

        fn find_compositions_by_archetype(
            &self,
            ehr_id: &HierObjectId,
            archetype_id: &str,
        ) -> Result<Vec<CompositionIndexRow>> {
            Ok(self
                .indexes
                .iter()
                .filter(|row| row.ehr_id == ehr_id.to_string() && row.archetype_id == archetype_id)
                .cloned()
                .collect())
        }
    }

    #[test]
    fn owner_crate_executes_every_store_conformance_story() {
        for story in [
            run::<MemoryStore>,
            run_fractional_history,
            run_partial_history,
            run_language_validation,
            run_ehr_status,
            run_is_modifiable_gate,
            run_aql,
            run_aql_paths,
            run_aql_times,
            run_ehr_scope,
            run_ehr_status_binding,
            run_paging,
            run_contribution_membership,
            run_atomic_creation,
            run_status_amendment,
            run_deletion_content,
            run_append_order,
            run_contribution_identity,
            run_ehr_round_trip,
            run_historical_agreement,
        ] {
            story(&mut MemoryStore::default()).expect("owner conformance story");
        }

        // Keep the status container constant tied to the fixture this adapter
        // reads when applying the `is_modifiable` gate.
        assert_eq!(
            super::sample_ehr().ehr_status().id().to_string(),
            EHR_STATUS_RECORD
        );
    }

    #[test]
    fn an_engine_failure_in_the_owner_lookup_is_not_disguised_as_not_found() {
        // `require_owned` turns "another EHR" and "no such container" into one
        // `NotFound`. A *broken* lookup is neither, and answering it with
        // `NotFound` would tell a caller a record is absent when the store
        // simply could not look.
        let mut store = MemoryStore::default();
        super::run_ehr_scope(&mut store).expect("owner scope story");
        store.fail_owner_lookup = true;
        let ehr = super::sample_ehr();
        let container = HierObjectId::from_uid_str(super::RECORD).expect("literal");
        let error = store
            .latest_version_in(ehr.ehr_id(), &container, "COMPOSITION")
            .unwrap_err();
        assert!(
            matches!(error, StoreError::Engine { .. }),
            "an engine failure must stay an engine failure: {error:?}"
        );
        // The write gate too (`db:H5.20`): a lookup that could not run is not
        // "never committed", which would open a deactivated record.
        let gate = crate::ehr_is_modifiable(&store, &ehr).unwrap_err();
        assert!(matches!(gate, StoreError::Engine { .. }), "{gate:?}");
    }

    #[test]
    fn a_logically_deleted_status_does_not_open_the_record() {
        // `db:H5.17`: a status version with no content is not evidence the
        // record is open. openEHR gives a status version no reason to take
        // that shape, so it is made here by hand.
        let mut store = MemoryStore::default();
        let ehr = super::sample_ehr();
        store.create_ehr(&ehr).expect("ehr");
        store
            .create_contribution(
                ehr.ehr_id(),
                &super::sample_contribution_of("66666666-7777-8888-9999-000000000031", &[1], &[1]),
            )
            .expect("contribution");
        store
            .commit_ehr_status(
                ehr.ehr_id(),
                &in_contribution(
                    &super::sample_ehr_status_version(1, None, 1, true),
                    "66666666-7777-8888-9999-000000000031",
                ),
                "66666666-7777-8888-9999-000000000031",
            )
            .expect("status");
        assert!(crate::ehr_is_modifiable(&store, &ehr).expect("gate"));
        store.versions.last_mut().expect("the status row").data_json = None;
        assert!(!crate::ehr_is_modifiable(&store, &ehr).expect("gate"));
    }

    #[test]
    fn a_story_does_not_pass_against_a_store_that_cannot_write() {
        // Only that each story reaches the store and reports its failure; what
        // each one discriminates is shown by the engines that run it.
        for story in [
            run_language_validation::<MemoryStore>,
            run_historical_agreement,
            run_contribution_identity,
            run_append_order,
            run_deletion_content,
            run_aql_paths,
        ] {
            let mut broken = MemoryStore {
                refuse_creation: true,
                ..MemoryStore::default()
            };
            assert!(matches!(story(&mut broken), Err(StoreError::Engine { .. })));
        }
        // This one first expects refusals, so the broken store fails it by
        // giving the wrong error.
        let mut broken = MemoryStore {
            refuse_creation: true,
            ..MemoryStore::default()
        };
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_ehr_round_trip(&mut broken)
            }))
            .is_err()
        );
    }

    #[test]
    fn a_story_passes_only_when_every_commit_it_makes_succeeds() {
        for story in [
            run_append_order::<MemoryStore>,
            run_deletion_content,
            run_aql_times,
        ] {
            let passed: Vec<bool> = (0..12)
                .map(|allowed| {
                    let mut store = MemoryStore {
                        compositions_before_failure: Some(allowed),
                        ..MemoryStore::default()
                    };
                    let run = std::panic::AssertUnwindSafe(|| story(&mut store));
                    matches!(std::panic::catch_unwind(run), Ok(Ok(())))
                })
                .collect();
            assert!(!passed[0] && passed[11], "{passed:?}");
            assert!(passed.is_sorted(), "{passed:?}");
        }

        let mut history_failure = MemoryStore {
            fail_history_read: true,
            ..MemoryStore::default()
        };
        assert!(matches!(
            run_historical_agreement(&mut history_failure),
            Err(StoreError::Engine { .. })
        ));
    }

    #[test]
    fn owner_suite_failure_paths_are_observable() {
        let mut missing_content = MemoryStore {
            omit_indexed_content: true,
            ..MemoryStore::default()
        };
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(&mut missing_content)
            }))
            .is_err()
        );

        let mut history_failure = MemoryStore {
            fail_history_read: true,
            ..MemoryStore::default()
        };
        assert!(matches!(
            run_fractional_history(&mut history_failure),
            Err(crate::StoreError::Engine { .. })
        ));
        let mut history_failure = MemoryStore {
            fail_history_read: true,
            ..MemoryStore::default()
        };
        assert!(matches!(
            run_partial_history(&mut history_failure),
            Err(crate::StoreError::Engine { .. })
        ));

        let mut reactivation_failure = MemoryStore {
            refuse_reactivated_content: true,
            ..MemoryStore::default()
        };
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_is_modifiable_gate(&mut reactivation_failure)
            }))
            .is_err()
        );
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod property_tests {
    //! Proof that the fuzz properties are not vacuous.
    //!
    //! `T11.10`: a check that cannot fail is indistinguishable from a control
    //! that works, and the distinction is the entire value of the control. Each
    //! test below defines a dialect with exactly the defect the property exists
    //! to catch, and asserts the property rejects it.

    use super::assert_tamper_detected;
    use super::checked_total;
    use super::in_contribution;
    use super::{
        CodePhrase, Composition, LocatableAttrs, PartyIdentified, RECORD, SYSTEM, check_col_sql,
        check_dialect, check_projection, check_quote, check_stored_instant, check_verify_versions,
        composition_category, dialects_are_distinct, projection_outcome, sample_composition,
        sample_ehr, sample_version,
    };
    #[test]
    fn a_statement_count_that_overflows_is_named_not_wrapped() {
        assert_eq!(checked_total([2_usize, 3].into_iter()), 5);
        let overflow = std::panic::catch_unwind(|| {
            checked_total([usize::MAX, 1].into_iter());
        });
        assert!(overflow.is_err(), "an overflowing sum wrapped silently");
    }

    use crate::{ColTy, Dialect, Idempotence, ObjectKind, Placeholder, Table};
    use openehr::base::iso8601;
    use openehr::rm::common::{OriginalVersion, Version};
    use openehr::rm::data_types::DvDateTime;
    use openehr::rm::ehr::EventContext;
    use openehr::terminology::{setting, version_lifecycle_state};

    /// Escapes nothing — the defect `check_quote` exists to catch.
    struct Unescaping;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Unescaping {
        fn name(&self) -> &'static str {
            "unescaping"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            "TEXT".to_owned()
        }
        fn quote(&self, identifier: &str) -> String {
            format!("\"{identifier}\"")
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
    }

    #[test]
    fn an_identifier_with_no_delimiter_is_accepted() {
        // The property must not reject everything, or it proves nothing.
        check_quote(&Unescaping, "openehr_version");
        check_quote(&Unescaping, "");
    }

    #[test]
    #[should_panic(expected = "unescaped")]
    fn an_identifier_that_escapes_its_own_quoting_is_caught() {
        check_quote(&Unescaping, "a\"; DROP TABLE openehr_version; --");
    }

    struct NoDelimiters;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for NoDelimiters {
        fn name(&self) -> &'static str {
            "no-delimiters"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            "TEXT".to_owned()
        }
        fn quote(&self, identifier: &str) -> String {
            identifier.to_owned()
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
    }

    #[test]
    #[should_panic(expected = "produced no delimiters")]
    fn quoting_with_no_delimiters_is_caught() {
        check_quote(&NoDelimiters, "anything");
    }

    /// Maps both halves of an instant pair to one type (`M3.31`).
    struct CollapsedInstants;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for CollapsedInstants {
        fn name(&self) -> &'static str {
            "collapsed"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            "TIMESTAMP".to_owned()
        }
        fn quote(&self, identifier: &str) -> String {
            format!("\"{}\"", identifier.replace('"', "\"\""))
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
    }

    #[test]
    #[should_panic(expected = "share a type")]
    fn collapsing_the_two_instant_columns_is_caught() {
        check_col_sql(&CollapsedInstants, ColTy::Instant);
    }

    /// Maps a logical type to nothing at all.
    struct EmptyType;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for EmptyType {
        fn name(&self) -> &'static str {
            "empty"
        }
        fn col_sql(&self, _ty: ColTy) -> String {
            String::new()
        }
        fn quote(&self, identifier: &str) -> String {
            format!("\"{}\"", identifier.replace('"', "\"\""))
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Question
        }
    }

    #[test]
    #[should_panic(expected = "empty SQL type")]
    fn a_type_that_maps_to_nothing_is_caught() {
        check_col_sql(&EmptyType, ColTy::Json);
    }

    #[test]
    fn every_real_dialect_quotes_the_adversarial_identifiers() {
        // The cases a fuzzer would take longest to reach, asserted directly so
        // they are covered even when nobody runs the fuzzer.
        for id in [
            "",
            "openehr_version",
            "\"",
            "``",
            "]",
            "[",
            "a\"; DROP TABLE openehr_version; --",
            "a`; DROP TABLE openehr_version; --",
            "a]; DROP TABLE openehr_version; --",
            "\u{0}",
            "\u{1F600}",
        ] {
            check_quote(&CollapsedInstants, id);
        }
    }

    struct Guarded;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Guarded {
        fn name(&self) -> &'static str {
            "guarded-test"
        }
        fn col_sql(&self, ty: ColTy) -> String {
            match ty {
                ColTy::Id(n) | ColTy::Text(n) => format!("VARCHAR({n})"),
                ColTy::LongText | ColTy::Json | ColTy::Instant => "TEXT".to_owned(),
                ColTy::InstantUtc | ColTy::Int => "BIGINT".to_owned(),
                ColTy::Bool => "BOOLEAN".to_owned(),
                ColTy::Digest => "BINARY(32)".to_owned(),
            }
        }
        fn quote(&self, identifier: &str) -> String {
            format!("\"{}\"", identifier.replace('"', "\"\""))
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::AtP
        }
        fn table_idempotence(&self) -> Idempotence {
            Idempotence::Guard
        }
        fn index_idempotence(&self) -> Idempotence {
            Idempotence::Guard
        }
        fn guard(&self, kind: ObjectKind, name: &str, statement: &str) -> String {
            format!("GUARD {kind:?} {name} BEGIN {statement} END")
        }
        fn append_only_sql(&self, table: &Table) -> Vec<String> {
            vec![format!("TRIGGER {}_append_only", table.name)]
        }
    }

    struct Inline;
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Inline {
        fn name(&self) -> &'static str {
            "inline-test"
        }
        fn col_sql(&self, ty: ColTy) -> String {
            Guarded.col_sql(ty).replace("BIGINT", "INTEGER")
        }
        fn quote(&self, identifier: &str) -> String {
            format!("`{}`", identifier.replace('`', "``"))
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Colon
        }
        fn index_idempotence(&self) -> Idempotence {
            Idempotence::Inline
        }
        fn append_only_sql(&self, table: &Table) -> Vec<String> {
            vec![format!("TRIGGER {}_append_only", table.name)]
        }
    }

    /// `Inline`'s spellings with one defect each. `check_dialect` and
    /// `dialects_are_distinct` were only ever shown to *pass*: replacing either
    /// body with `()` survived mutation, so nothing here showed they could
    /// fail. These do, one requirement at a time.
    struct Defective {
        json: &'static str,
        enforce_append_only: bool,
    }
    #[cfg_attr(coverage_nightly, coverage(off))]
    impl Dialect for Defective {
        fn name(&self) -> &'static str {
            "defective-test"
        }
        fn col_sql(&self, ty: ColTy) -> String {
            if ty == ColTy::Json {
                self.json.to_owned()
            } else {
                Inline.col_sql(ty)
            }
        }
        fn quote(&self, identifier: &str) -> String {
            Inline.quote(identifier)
        }
        fn placeholder(&self) -> Placeholder {
            Placeholder::Colon
        }
        fn index_idempotence(&self) -> Idempotence {
            Idempotence::Inline
        }
        fn append_only_sql(&self, table: &Table) -> Vec<String> {
            if self.enforce_append_only {
                Inline.append_only_sql(table)
            } else {
                Vec::new()
            }
        }
    }

    #[test]
    fn the_defective_dialect_is_sound_but_for_its_defects() {
        // Without this, the refusals below could pass for an unrelated reason.
        check_dialect(&Defective {
            json: "TEXT",
            enforce_append_only: true,
        });
    }

    #[test]
    #[should_panic(expected = "is append-only but the dialect enforces nothing")]
    fn a_dialect_that_leaves_append_only_unenforced_is_refused() {
        check_dialect(&Defective {
            json: "TEXT",
            enforce_append_only: false,
        });
    }

    #[test]
    #[should_panic(expected = "canonical JSON must round-trip")]
    fn a_normalizing_json_column_is_refused() {
        // `db:M3.43`, `db:D-08`: the spelling PostgreSQL and MySQL both offer.
        check_dialect(&Defective {
            json: "JSONB",
            enforce_append_only: true,
        });
    }

    #[test]
    #[should_panic(expected = "emit identical DDL")]
    fn two_dialects_with_the_same_ddl_are_refused() {
        dialects_are_distinct(&[&Guarded, &Inline, &Guarded]);
    }

    #[test]
    fn owner_crate_drives_the_complete_dialect_contract() {
        check_dialect(&Guarded);
        check_dialect(&Inline);
        dialects_are_distinct(&[&Guarded, &Inline]);
        check_col_sql(&Guarded, ColTy::Json);
        check_col_sql(&Guarded, ColTy::Instant);

        assert_eq!(Placeholder::Question.render(9), "?");
        assert_eq!(Placeholder::Dollar.render(9), "$9");
        assert_eq!(Placeholder::AtP.render(9), "@p9");
        assert_eq!(Placeholder::Colon.render(9), ":9");

        let required = crate::Column::required("r", ColTy::Int, "required");
        let optional = crate::Column::optional("o", ColTy::Bool, "optional");
        assert!(!required.nullable);
        assert!(optional.nullable);
    }

    /// The three properties the `openehr-store-fuzz` targets drive can fail.
    ///
    /// **Failure mode, and it was live.** Mutation testing replaced
    /// `check_projection`, `check_stored_instant`, and `check_verify_versions`
    /// each with `()` and **nothing in this repository failed** (`db:D-10`).
    /// They are called only from fuzz targets, which `cargo test` does not run,
    /// and a fuzz target whose property asserts nothing never crashes — so the
    /// `fuzz` job would have stayed green over three properties that had been
    /// deleted.
    ///
    /// `W0.28` requires a fuzz property to be **shown to fail** against a
    /// deliberately broken implementation. These are that demonstration, and
    /// they are what kills the mutants: a property that can only pass is
    /// indistinguishable from one that was removed.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn each_fuzz_property_accepts_what_is_right_and_rejects_what_is_not() {
        // ---- check_stored_instant ------------------------------------------
        let good = crate::record::StoredInstant::from_date_time(
            &"2026-08-01T09:00:00Z"
                .parse::<iso8601::DateTime>()
                .expect("literal"),
        );
        check_stored_instant("audit_time_committed", &good);

        // The derived column disagreeing with the authoritative text is the
        // defect `M3.31` is about: SQL and Rust would answer differently about
        // one record.
        let skewed = crate::record::StoredInstant {
            text: good.text.clone(),
            utc_seconds: Some(good.utc_seconds.expect("an established instant") + 1),
        };
        assert!(
            std::panic::catch_unwind(|| check_stored_instant("skewed", &skewed)).is_err(),
            "a derived UTC column that disagrees with its text was accepted"
        );

        // ---- check_projection ----------------------------------------------
        assert!(
            check_projection(
                &format!("{RECORD}::{SYSTEM}::1"),
                RECORD,
                &sample_composition("Encounter"),
            ),
            "the sample composition must project"
        );
        let contextual = sample_composition("Encounter")
            .with_context(
                EventContext::new(
                    DvDateTime::new("2026-08-01T09:00:00Z").expect("literal"),
                    setting::PRIMARY_MEDICAL_CARE,
                )
                .expect("literal")
                .with_end_time(DvDateTime::new("2026-08-01T09:45:00Z").expect("literal"))
                .expect("literal"),
            )
            .expect("literal");
        assert!(check_projection(
            &format!("{RECORD}::{SYSTEM}::1"),
            RECORD,
            &contextual,
        ));

        let malformed = crate::record::StoredInstant {
            text: "not-an-instant".to_owned(),
            utc_seconds: None,
        };
        assert!(
            std::panic::catch_unwind(|| check_stored_instant("malformed", &malformed)).is_err()
        );

        // And the other answer. A composition with no `archetype_details` has
        // nothing to put in `archetype_id` — the column `AQL` filters on — so
        // `CompositionIndexRow::project` refuses it rather than inventing one.
        // That refusal is a *result*, not a failure, and asserting only the
        // `true` case left `-> bool` replaceable with `true` (`db:D-10`).
        let unrooted = Composition::new(
            LocatableAttrs::named("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1")
                .expect("literal"),
            composition_category::EVENT,
            PartyIdentified::named("Dr A Nurse")
                .expect("literal")
                .into(),
            CodePhrase::new("ISO_639-1", "en").expect("literal"),
            CodePhrase::new("ISO_3166-1", "GB").expect("literal"),
        )
        .expect("literal");
        assert!(
            !check_projection(&format!("{RECORD}::{SYSTEM}::1"), RECORD, &unrooted),
            "a composition with no archetype_details must not project"
        );
        let projected = crate::record::CompositionIndexRow::project(
            &format!("{RECORD}::{SYSTEM}::1"),
            RECORD,
            &sample_composition("Encounter"),
        )
        .expect("fixture projects");
        assert!(
            std::panic::catch_unwind(|| {
                projection_outcome(
                    Ok(projected),
                    Err(crate::StoreError::Engine {
                        engine: "fixture",
                        message: "injected mismatch".to_owned(),
                    }),
                )
            })
            .is_err()
        );

        // ---- check_verify_versions -----------------------------------------
        assert_eq!(
            check_verify_versions(&[]),
            0,
            "an empty container has nothing to provoke"
        );

        let mut rows = Vec::new();
        for n in 1..=3u32 {
            let previous = rows
                .last()
                .map(|r: &crate::record::VersionRow| r.chain.digest);
            let version = sample_version(n, (n > 1).then(|| n - 1), n);
            rows.push(
                crate::record::VersionRow::project(
                    &in_contribution(&version, "ctrb-1"),
                    "ctrb-1",
                    previous,
                    None,
                )
                .expect("the sample projects"),
            );
        }
        // A sound history passes, and the count is the evidence that the
        // tamper provocation inside actually ran — one per version, not zero.
        assert_eq!(
            check_verify_versions(&rows),
            rows.len(),
            "the tamper provocation did not run for every version"
        );

        let deleted: Version<Composition> = OriginalVersion::new(
            format!("{RECORD}::{SYSTEM}::1").parse().expect("literal"),
            None,
            version_lifecycle_state::DELETED,
            None,
            sample_version(1, None, 1).commit_audit().clone(),
            sample_ehr().ehr_status().clone(),
        )
        .expect("deletion fixture")
        .into();
        let deleted_row = crate::record::VersionRow::project(
            &in_contribution(&deleted, "ctrb-2"),
            "ctrb-2",
            None,
            None,
        )
        .expect("deletion projects");
        assert_eq!(check_verify_versions(&[deleted_row]), 1);
        assert!(
            std::panic::catch_unwind(|| {
                assert_tamper_detected(crate::integrity::Integrity::Unkeyed, 0);
            })
            .is_err()
        );

        // And the provocation inside `check_verify_versions` is real rather than
        // decorative — asserted here directly, because the property itself can
        // only fail if `verify_versions` is broken, and a test cannot break it
        // from outside.
        for i in 0..rows.len() {
            let mut tampered = rows.clone();
            let edited = format!("{} ", tampered[i].data_json.clone().expect("content"));
            tampered[i].data_json = Some(edited);
            match crate::integrity::verify_versions(&tampered, &[]) {
                crate::integrity::Integrity::Broken { at, reason, .. } => {
                    assert_eq!(at, i, "the wrong version was named as altered");
                    assert_eq!(reason, crate::integrity::Breach::ContentAltered);
                }
                other => panic!("editing version {i} left the history reporting {other:?}"),
            }
        }
    }
}
