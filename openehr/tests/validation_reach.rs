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
