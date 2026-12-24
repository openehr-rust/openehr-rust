//! The built binary, run as a user would run it (`FC2`): the exit status and
//! the output for a clean file, a finding, and a usage error.

use std::process::Command;

use crate::fixtures::{ADL2_OK, Scratch, adl2_default_value};

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_openehr-archetype"))
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn a_clean_file_exits_0() {
    let s = Scratch::new("bin-clean");
    let ok = s.file("ok.adls", ADL2_OK);
    let (code, out, err) = run(&["check", ok.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.ends_with("1 files: 1 parsed, 0 built, 0 refused by name, 0 failed, 0 unreadable\n"),
        "{out}"
    );
}

#[test]
fn a_refusal_exits_1() {
    let s = Scratch::new("bin-refused");
    let refused = s.file("refused.adls", adl2_default_value());
    let (code, out, _) = run(&["check", "--json", refused.to_str().unwrap()]);
    assert_eq!(code, Some(1), "{out}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["files"][0]["verdict"], "refused");
}

#[test]
fn a_usage_error_exits_2() {
    let (code, out, err) = run(&["check", "--nope", "x"]);
    assert_eq!(code, Some(2));
    assert_eq!(out, "");
    assert!(
        err.starts_with("openehr-archetype: unknown option `--nope`\n\nusage:"),
        "{err}"
    );
}
