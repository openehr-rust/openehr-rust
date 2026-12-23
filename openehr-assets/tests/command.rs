//! The command as CI runs it: what it prints, and the exit code a job reads.

use std::process::{Command, Output};

fn run(mode: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openehr-assets"))
        .arg(mode)
        .output()
        .expect("run openehr-assets")
}

#[test]
fn check_succeeds_on_the_committed_assets() {
    let output = run("check");
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("assets are current"));
}

/// Without a failing exit code, the CI job would pass on a stale asset.
#[test]
fn an_unknown_mode_fails_and_says_how_to_call_it() {
    let output = run("chekc");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("[write|check]"));
}
