//! [`openehr_archetype::check_paths`] over scratch trees (`FC6a`).

use std::path::PathBuf;

use openehr_archetype::{
    Dialect, Position, Stage, Totals, Verdict, VerdictKind, check_bytes, check_paths, check_source,
};

use crate::fixtures::{ADL2_OK, ADL14_OK, HEADER_ONLY, Scratch, TEMPLATE, adl2_default_value};

fn kinds(summary: &openehr_archetype::Summary) -> Vec<(String, VerdictKind)> {
    summary
        .files
        .iter()
        .map(|f| (f.path.display().to_string(), f.verdict.kind()))
        .collect()
}

#[test]
fn each_verdict_from_text() {
    assert!(matches!(
        check_source(ADL2_OK),
        Verdict::Parsed {
            dialect: Dialect::Adl2,
            ..
        }
    ));
    assert!(matches!(
        check_source(ADL14_OK),
        Verdict::Parsed {
            dialect: Dialect::Adl14,
            ..
        }
    ));
    let Verdict::Refused { error, position } = check_source(&adl2_default_value()) else {
        panic!("expected a refusal");
    };
    assert_eq!(error.stage(), Stage::Definition);
    assert_eq!(
        position,
        Some(Position {
            line: 13,
            column: 35
        })
    );
    assert!(matches!(check_source(TEMPLATE), Verdict::Refused { .. }));
    assert_eq!(
        check_source(HEADER_ONLY),
        Verdict::Failed {
            stage: Stage::DefinitionSection,
            reason:
                "no `definition` line at column zero, so there is no definition section to read"
                    .to_owned(),
        }
    );
}

#[test]
fn bytes_that_are_not_utf8_fail_at_encoding_and_are_not_decoded() {
    let mut bytes = ADL2_OK.as_bytes().to_vec();
    bytes.extend_from_slice(b"-- \xa9\n");
    let Verdict::Failed { stage, reason } = check_bytes(&bytes) else {
        panic!("expected a failure");
    };
    assert_eq!(stage, Stage::Encoding);
    assert!(reason.starts_with("not UTF-8: "), "{reason}");
    assert_eq!(check_bytes(ADL2_OK.as_bytes()).kind(), VerdictKind::Parsed);
}

#[test]
fn a_tree_gives_every_adl_file_a_verdict_in_sorted_order() {
    let s = Scratch::new("tree");
    s.file("b/ok.adls", ADL2_OK);
    s.file("a/deep/er/old.adl", ADL14_OK);
    s.file("a/refused.adls", adl2_default_value());
    s.file("a/none.adls", HEADER_ONLY);
    s.file("a/notes.txt", "not an archetype");
    s.file("a/upper.ADLS", ADL2_OK);
    let summary = check_paths(&[s.path()]);
    let root = s.path().display().to_string();
    assert_eq!(
        kinds(&summary),
        [
            (format!("{root}/a/deep/er/old.adl"), VerdictKind::Parsed),
            (format!("{root}/a/none.adls"), VerdictKind::Failed),
            (format!("{root}/a/refused.adls"), VerdictKind::Refused),
            (format!("{root}/b/ok.adls"), VerdictKind::Parsed),
        ]
    );
    assert_eq!(
        summary.totals(),
        Totals {
            files: 4,
            parsed: 2,
            built: 0,
            refused: 1,
            failed: 1,
            unreadable: 0
        }
    );
}

#[test]
fn a_file_named_directly_is_read_whatever_its_extension() {
    let s = Scratch::new("direct");
    let path = s.file("archetype.txt", ADL2_OK);
    let summary = check_paths(&[&path]);
    assert_eq!(
        kinds(&summary),
        [(path.display().to_string(), VerdictKind::Parsed)]
    );
}

#[test]
fn a_missing_path_is_unreadable_never_absent() {
    let summary = check_paths(&["/no/such/path/x.adls"]);
    assert_eq!(summary.totals().unreadable, 1);
    assert!(matches!(
        &summary.files[0].verdict,
        Verdict::Unreadable { .. }
    ));
}

#[test]
fn a_directory_with_no_adl_file_is_unreadable_not_clean() {
    let s = Scratch::new("empty");
    s.file("readme.txt", "x");
    s.dir("sub");
    let summary = check_paths(&[s.path()]);
    let [file] = summary.files.as_slice() else {
        panic!("{summary:?}")
    };
    assert_eq!(file.path, s.path());
    assert_eq!(
        file.verdict,
        Verdict::Unreadable {
            reason: "no .adls or .adl file under this directory".to_owned()
        }
    );
}

#[test]
fn a_path_named_twice_is_reported_once() {
    let s = Scratch::new("twice");
    let file = s.file("x.adls", ADL2_OK);
    let summary = check_paths(&[s.path(), s.path(), file.as_path()]);
    assert_eq!(summary.totals().files, 1);
    // A directory reached again under another spelling is not "empty".
    let other: PathBuf = s.path().join(".");
    let summary = check_paths(&[s.path(), other.as_path()]);
    assert_eq!(
        summary.totals(),
        Totals {
            files: 1,
            parsed: 1,
            ..Totals::default()
        }
    );
}

#[cfg(unix)]
#[test]
fn a_cycle_alone_is_empty_and_one_file_is_counted_once() {
    let s = Scratch::new("cycle");
    std::os::unix::fs::symlink(".", s.path().join("back")).unwrap();
    assert_eq!(check_paths(&[s.path()]).totals().unreadable, 1);
    s.file("one.adls", ADL2_OK);
    let totals = check_paths(&[s.path()]).totals();
    assert_eq!((totals.files, totals.parsed), (1, 1));
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_followed_once_and_a_broken_one_is_reported() {
    use std::os::unix::fs::symlink;
    let s = Scratch::new("links");
    let target = s.file("real/x.adls", ADL2_OK);
    symlink(s.path().join("real"), s.path().join("real/loop")).unwrap();
    symlink(&target, s.path().join("linked.adls")).unwrap();
    symlink(s.path().join("gone.adls"), s.path().join("broken.adls")).unwrap();
    symlink(s.path().join("gone.txt"), s.path().join("broken.txt")).unwrap();
    let summary = check_paths(&[s.path()]);
    let root = s.path().display().to_string();
    assert_eq!(
        kinds(&summary),
        [
            (format!("{root}/broken.adls"), VerdictKind::Unreadable),
            (format!("{root}/linked.adls"), VerdictKind::Parsed),
            (format!("{root}/real/x.adls"), VerdictKind::Parsed),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_directory_or_file_that_cannot_be_read_is_unreadable() {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let s = Scratch::new("perms");
    let locked_dir = s.dir("locked");
    s.file("locked/x.adls", ADL2_OK);
    let locked_file = s.file("y.adls", ADL2_OK);
    set_permissions(&locked_dir, Permissions::from_mode(0o000)).unwrap();
    set_permissions(&locked_file, Permissions::from_mode(0o000)).unwrap();
    let summary = check_paths(&[s.path()]);
    let root = s.path().display().to_string();
    assert_eq!(
        kinds(&summary),
        [
            (format!("{root}/locked"), VerdictKind::Unreadable),
            (format!("{root}/y.adls"), VerdictKind::Unreadable),
        ]
    );
    let Verdict::Unreadable { reason } = &summary.files[0].verdict else {
        unreachable!()
    };
    assert!(reason.starts_with("cannot list directory: "), "{reason}");
}

#[test]
fn a_leading_byte_order_mark_is_decoding_not_text() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice(ADL2_OK.as_bytes());
    assert_eq!(check_bytes(&bytes).kind(), VerdictKind::Parsed);
    // Only a leading one: elsewhere it is text, and the reader decides.
    let mut late = ADL2_OK.as_bytes().to_vec();
    late.splice(0..0, b"\n\xEF\xBB\xBF".iter().copied());
    assert_eq!(check_bytes(&late).kind(), VerdictKind::Refused);
    // `read` takes text and removes nothing: `openehr`'s header reader skips
    // the mark (`lib:A-172`), and an offset past it counts it.
    let marked = format!("\u{feff}{}", adl2_default_value());
    let at = |source: &str| openehr_archetype::read(source).unwrap_err().offset();
    assert_eq!(at(&marked), at(&marked[3..]).map(|offset| offset + 3));
}
