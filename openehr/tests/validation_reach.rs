//! Every public accessor that returns something `validate()` can check is
//! read by `src/validation.rs` (`lib:A-132`, `lib:L10.22`).
//!
//! Six findings in one day (`A-127` to `A-131`, then `A-132`) were the same
//! defect: a field holding a checkable value — a structure, a coded text, a
//! multimedia value, an interval — that `validate()` never visited, so a
//! document carrying a broken one validated clean. Each was found by listing
//! such accessors and looking for their names in `validation.rs`. This test is
//! that listing, run on every build.
//!
//! It matches by accessor name, so it is coarse in one direction only: a name
//! `validation.rs` reads for one type will hide the same name on another. It
//! cannot pass a field nothing reads.

use std::fmt::Write as _;
use std::path::Path;

/// Return types `validate()` has a check for.
const CHECKABLE: &[&str] = &[
    "ItemStructure",
    "DvParsable",
    "DvMultimedia",
    "DataValue",
    "Text",
    "DvText",
    "DvCodedText",
    "CodePhrase",
    "DvIdentifier",
    "DvUri",
    "DvEhrUri",
    "DvDateTime",
    "DvDuration",
    "PartyProxy",
    "PartyIdentified",
    "Interval",
    "DateValidity",
    "Folder",
    "Element",
    "Item",
    "Event",
    "History",
    "ContentItem",
    "Section",
    "Entry",
    "EventContext",
    "Participation",
    "Attestation",
    "AuditDetails",
    "FeederAudit",
    "FeederAuditDetails",
    "Activity",
    "IsmTransition",
    "InstructionDetails",
    "Address",
    "Contact",
    "PartyIdentity",
    "PartyRelationship",
    "Capability",
    "Link",
    "ReferenceRange",
    "Archetyped",
];

/// Accessors deliberately not read, each with the reason.
const NOT_READ: &[(&str, &str)] = &[(
    "most_recent_version_time_committed",
    "derived from the last item's audits, which `Validate for RevisionHistory` checks",
)];

fn returns_checkable(signature: &str) -> bool {
    let Some(ret) = signature.split("-> ").nth(1) else {
        return false;
    };
    let ret = ret
        .trim_start_matches("Option<")
        .trim_start_matches('&')
        .trim_start_matches('[')
        .trim_start_matches("Box<");
    CHECKABLE.iter().any(|t| {
        ret.strip_prefix(t)
            .is_some_and(|rest| rest.is_empty() || !rest.starts_with(|c: char| c.is_alphanumeric()))
    })
}

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("src is readable") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            // The Archetype Model has its own gate, `Archetype::check`.
            if path.file_name().is_some_and(|n| n != "am") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("a source file");
            let body = text
                .split("#[cfg(test)]")
                .next()
                .unwrap_or_default()
                .to_owned();
            out.push((path.display().to_string(), body));
        }
    }
}

#[test]
fn every_checkable_accessor_is_read_by_validate() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let validation = std::fs::read_to_string(src.join("validation.rs")).expect("validation.rs");
    let mut files = Vec::new();
    sources(&src, &mut files);

    let mut unread = String::new();
    let mut allowed_and_seen = Vec::new();
    for (path, body) in &files {
        if path.ends_with("validation.rs") {
            continue;
        }
        for line in body.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("pub fn ") else {
                continue;
            };
            let Some((name, signature)) = rest.split_once('(') else {
                continue;
            };
            if !signature.starts_with("&self)") || !returns_checkable(signature) {
                continue;
            }
            if validation.contains(&format!(".{name}()")) {
                continue;
            }
            if NOT_READ.iter().any(|(n, _)| *n == name) {
                allowed_and_seen.push(name.to_owned());
                continue;
            }
            writeln!(unread, "  {name}  ({path})").expect("a String");
        }
    }
    assert!(
        unread.is_empty(),
        "accessors returning a checkable value that validation.rs never reads:\n{unread}\
         check each in validate(), or add it to NOT_READ with the reason"
    );
    // An allowance that matches nothing has outlived what it excused.
    for (name, _) in NOT_READ {
        assert!(
            allowed_and_seen.iter().any(|n| n == name),
            "NOT_READ names {name}, which is now read or gone; remove it"
        );
    }
}

/// Field types whose holder must expose them: the checkable types above, and
/// the attribute groups that hold them.
const FIELD_TYPES: &[&str] = &[
    "CareEntryAttrs",
    "EntryAttrs",
    "LocatableAttrs",
    "PartyAttrs",
    "ActorAttrs",
    "ObjectRef",
    "PartyRef",
    "LocatableRef",
];

/// `struct.field`s reached through something other than an accessor of the
/// field's own name, each with how. A field called `locatable` is always
/// reached through the `Locatable` trait and is not listed.
const REACHED_OTHERWISE: &[(&str, &str)] = &[
    ("LocatableAttrs.links", "the Locatable trait's links()"),
    (
        "LocatableAttrs.archetype_details",
        "the Locatable trait's archetype_details()",
    ),
    (
        "LocatableAttrs.feeder_audit",
        "the Locatable trait's feeder_audit()",
    ),
    ("PartyRelated.identified", "as_identified()"),
    (
        "OriginalVersion.lifecycle_state",
        "lifecycle_state_code() and the Version accessors",
    ),
    ("DvCodedText.text", "as_text()"),
    ("DvEhrUri.uri", "value() and the DvUri it wraps"),
];

/// `lib:A-135`: every field holding a checkable value has a public accessor
/// of the same name in its own file.
///
/// `every_checkable_accessor_is_read_by_validate` sees only accessors that
/// exist. Three times in one day a field had none — `INSTRUCTION_DETAILS.wf_details`,
/// the care-entry attributes of three entry classes, a feeder audit's parties
/// — so it was read and written back, unreachable by any caller, and never
/// validated, and that test could not see it.
#[test]
fn every_checkable_field_has_an_accessor() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);

    let mut missing = String::new();
    let mut excused = Vec::new();
    for (path, body) in &files {
        let accessors: Vec<&str> = body
            .lines()
            .filter_map(|l| {
                let l = l.trim().strip_prefix("pub ")?;
                let l = l.strip_prefix("const ").unwrap_or(l);
                let (name, rest) = l.strip_prefix("fn ")?.split_once('(')?;
                rest.starts_with("&self").then_some(name)
            })
            .collect();
        let mut rest = body.as_str();
        while let Some(at) = rest.find("pub struct ") {
            rest = &rest[at + "pub struct ".len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let (Some(open), Some(close)) = (rest.find('{'), rest.find("\n}")) else {
                break;
            };
            if open > close || rest[..open].contains(';') {
                continue;
            }
            for line in rest[open + 1..close].lines() {
                let Some((field, ty)) = line.trim().split_once(": ") else {
                    continue;
                };
                if field.starts_with("//") || field.starts_with('#') || field == "locatable" {
                    continue;
                }
                let ty = ty.trim_end_matches(',');
                let base = ty
                    .trim_start_matches("Option<")
                    .trim_start_matches("Vec<")
                    .trim_start_matches("Box<");
                let base = base.split(['<', '>', ',']).next().unwrap_or_default();
                if !(CHECKABLE.contains(&base) || FIELD_TYPES.contains(&base)) {
                    continue;
                }
                let key = format!("{name}.{field}");
                if accessors.contains(&field) {
                    continue;
                }
                if REACHED_OTHERWISE.iter().any(|(k, _)| *k == key) {
                    excused.push(key);
                    continue;
                }
                writeln!(missing, "  {key}: {ty}  ({path})").expect("a String");
            }
        }
    }
    assert!(
        missing.is_empty(),
        "fields holding a checkable value with no accessor of their name:\n{missing}\
         add one (and check it in validate()), or list how it is reached in REACHED_OTHERWISE"
    );
    for (key, _) in REACHED_OTHERWISE {
        assert!(
            excused.iter().any(|k| k == key),
            "REACHED_OTHERWISE names {key}, which now has an accessor or is gone; remove it"
        );
    }
}
