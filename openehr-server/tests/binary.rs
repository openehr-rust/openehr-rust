//! The built binary: exit status and output for clean, finding, and usage
//! error (`FC2`, `FC3`). The server is never started here.

use std::process::Command;

use crate::common::{good, scratch};

fn server() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_openehr-server"));
    // Only what a test gives it: the developer's own OPENEHR_* settings must
    // not decide a verdict here.
    command.env_clear();
    // Except where a coverage run asks the binary to write its profile: without
    // it, the profile lands in the working directory as `default.profraw`.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command
}

#[test]
fn check_always_checks_the_service_key() {
    for args in [
        &["check", "-e", "test"][..],
        &["-e", "test", "check"],
        &["--environment=test", "check"],
        &["-etest", "check", "--json"],
    ] {
        let output = server().args(args).output().unwrap();
        let out = String::from_utf8(output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {out}");
        assert!(out.contains("OPENEHR_PASETO_PUBLIC_KEYS"), "{out}");
    }
}

#[test]
fn check_exits_0_on_a_clean_configuration() {
    let dir = scratch("bin-clean");
    let output = server()
        .arg("check")
        .envs(good(&dir))
        .current_dir(&dir)
        .output()
        .expect("runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("0 findings; clean"), "{stdout}");
    assert_eq!(
        std::fs::read_dir(&dir).expect("dir").count(),
        0,
        "check wrote a file"
    );
}

#[test]
fn check_refuses_sqlite_uris_without_opening_a_store() {
    let dir = scratch("bin-uri");
    for uri in ["file::memory:", "file:audit?mode=memory", "file:db.sqlite"] {
        let output = server()
            .arg("check")
            .envs(good(&dir))
            .env("OPENEHR_SQLITE_PATH", uri)
            .current_dir(&dir)
            .output()
            .expect("runs");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{uri}: {stdout}");
        assert!(stdout.contains("OPENEHR_SQLITE_PATH"), "{stdout}");
        assert!(!stdout.contains(uri), "{stdout}");
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn check_exits_1_on_findings_with_json_on_request() {
    let dir = scratch("bin-finding");
    let output = server()
        .args(["check", "--json"])
        .env("APP_ENV", "test")
        .env("OPENEHR_RATE_LIMIT_BURST", "0")
        .current_dir(&dir)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(json["clean"], false);
    assert_eq!(json["findings"], 2, "no key, and a zero burst: {json:#}");
}

#[test]
fn a_usage_error_exits_2() {
    for words in [&["check", "--nope"][..], &["serve", "--port", "1"]] {
        let output = server().args(words).output().expect("runs");
        assert_eq!(output.status.code(), Some(2), "{words:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("usage:"));
    }
}

#[test]
fn help_version_and_axas_own_parser() {
    let output = server().arg("--help").output().expect("runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("openehr-server check"));
    // Delegated to Axa's parser, which answers a bad command as `clap` does.
    let output = server().arg("no-such-command").output().expect("runs");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such-command"));
    // Axa's `start --help` speaks for this binary.
    let output = server().args(["start", "--help"]).output().expect("runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("openehr-server"));
}

#[test]
fn serve_runs_the_service_which_refuses_to_start_without_a_key() {
    // The service's own fail-closed start (`db:PR12.16`), reached through
    // `serve`: it stops before opening the store or a listener, so this
    // starts nothing and writes nothing.
    let dir = scratch("bin-serve");
    let output = server()
        .arg("serve")
        .current_dir(&dir)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("OPENEHR_PASETO_PUBLIC_KEYS"), "{stderr}");
    assert_eq!(
        std::fs::read_dir(&dir).expect("dir").count(),
        0,
        "serve wrote a file"
    );
}

#[test]
fn axas_commands_run_through_the_service() {
    let dir = scratch("bin-task");
    // With no name, `task` lists the service's tasks and opens nothing.
    let output = server()
        .arg("task")
        .current_dir(&dir)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("verify"));
    // The service has no database of Axa's, and says so (`db:O10.14`).
    let output = server()
        .args(["db", "status"])
        .current_dir(&dir)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no database of Axa's"));
}
