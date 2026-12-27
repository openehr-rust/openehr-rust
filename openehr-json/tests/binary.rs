//! The built binary itself: its exit status and output for a clean input, a
//! finding, and a usage error (`FC2`). Everything else is reached through
//! `cli::run` in `tests/cli.rs`; this checks that `src/main.rs` hands the
//! status back to the shell.

use crate::fixture;
use std::io::Write as _;
use std::process::{Command, Stdio};

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openehr-json"))
}

#[test]
fn a_clean_input_exits_zero() {
    let output = binary()
        .arg("check")
        .arg(fixture("ehr.json"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.ends_with("1 file: 1 clean, 0 with findings, 0 refused, 0 unreadable\n"),
        "{stdout}"
    );
}

#[test]
fn a_finding_exits_one() {
    let output = binary()
        .args(["check", "--json"])
        .arg(fixture("ehr_status_extra_member.json"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["files"][0]["verdict"], "findings");
}

#[test]
fn rejected_values_never_reach_either_output_stream() {
    use serde_json::json;

    for (pointer, value) in [
        ("/is_queryable", json!("a\"MARKER")),
        ("/is_queryable", json!("a`MARKER")),
        ("/is_queryable", json!(918_273_645)),
        ("/name/_type", json!("MARKER")),
    ] {
        let mut doc: serde_json::Value =
            serde_json::from_str(&crate::fixture_text("ehr_status.json")).unwrap();
        *doc.pointer_mut(pointer).unwrap() = value;
        for args in [
            &["check", "-"][..],
            &["check", "--json", "-"],
            &["canonical", "-"],
        ] {
            let mut child = binary()
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            serde_json::to_writer(child.stdin.take().unwrap(), &doc).unwrap();
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(1));
            let stdout = String::from_utf8(output.stdout).unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();
            let message = format!("{stdout}{stderr}");
            assert!(message.contains("not a readable EHR_STATUS"), "{message}");
            assert!(!message.contains("MARKER"), "{args:?}: {message}");
            assert!(!message.contains("918273645"), "{args:?}: {message}");
        }
    }
}

#[test]
fn a_usage_error_exits_two() {
    let output = binary().arg("check").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("openehr-json: check needs at least one FILE")
    );
}

#[test]
fn standard_input_reaches_the_binary() {
    let mut child = binary()
        .args(["canonical", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&std::fs::read(fixture("contribution.json")).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("{\n  \"_type\": \"CONTRIBUTION\"")
    );
}
