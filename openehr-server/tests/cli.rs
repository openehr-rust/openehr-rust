//! `cli::run` against injected writers: every answer, its output and status.

use std::ffi::OsString;
use std::io::{self, Write};

use openehr_server::cli::{Next, run, serve_cli};

use crate::common::{env, good, scratch};

fn args(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn os(lookup: impl Fn(&str) -> Option<String>) -> impl Fn(&str) -> Option<OsString> {
    move |name| lookup(name).map(OsString::from)
}

fn answer(words: &[&str], lookup: impl Fn(&str) -> Option<OsString>) -> (Next, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let next = run(&args(words), &lookup, &mut out, &mut err);
    (
        next,
        String::from_utf8(out).expect("utf-8"),
        String::from_utf8(err).expect("utf-8"),
    )
}

#[test]
fn a_clean_check_exits_0_and_a_finding_1() {
    let dir = scratch("cli");
    let (next, out, err) = answer(&["check"], os(env(good(&dir))));
    assert_eq!(next, Next::Exit(0), "{out}");
    assert!(out.contains("11 settings read, 0 findings; clean"), "{out}");
    assert_eq!(err, "");

    let (next, out, _) = answer(&["check"], os(env(vec![])));
    assert_eq!(next, Next::Exit(1));
    assert!(out.contains("FINDING  OPENEHR_PASETO_PUBLIC_KEYS"), "{out}");
}

#[test]
fn check_json_is_the_report() {
    let dir = scratch("cli-json");
    let (next, out, _) = answer(&["check", "--json"], os(env(good(&dir))));
    assert_eq!(next, Next::Exit(0));
    let json: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(json["clean"], true);
    assert_eq!(json["checked"], 11);
}

#[test]
fn the_environment_flag_overrides_app_env() {
    let dir = scratch("cli-env");
    let (_, out, _) = answer(&["check", "-e", "staging"], os(env(good(&dir))));
    assert!(out.contains("APP_ENV: staging (from APP_ENV)"), "{out}");
}

#[test]
fn a_usage_error_exits_2_with_the_usage_on_stderr() {
    let (next, out, err) = answer(&["check", "--bogus"], |_| None);
    assert_eq!(next, Next::Exit(2));
    assert_eq!(out, "");
    assert!(
        err.starts_with("openehr-server: check does not take --bogus"),
        "{err}"
    );
    assert!(err.contains("usage: openehr-server"), "{err}");
}

#[test]
fn help_and_version_are_answered_here() {
    let (next, out, _) = answer(&["--help"], |_| None);
    assert_eq!(next, Next::Exit(0));
    assert_eq!(out, openehr_server::cli::USAGE);
    let (next, out, _) = answer(&["--version"], |_| None);
    assert_eq!(next, Next::Exit(0));
    assert_eq!(
        out,
        format!("openehr-server {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn serve_and_axas_commands_are_handed_back_to_main() {
    assert_eq!(answer(&[], |_| None).0, Next::Serve);
    assert_eq!(answer(&["serve"], |_| None).0, Next::Serve);
    assert_eq!(answer(&["task"], |_| None).0, Next::Delegate);
    let cli = serve_cli();
    assert!(cli.environment.is_none());
    assert!(matches!(
        cli.command,
        axa::cli::Command::Start {
            worker: false,
            all: false,
            binding: None,
            port: None
        }
    ));
}

struct Broken;
impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("closed"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("closed"))
    }
}

#[test]
fn a_report_that_cannot_be_written_does_not_exit_0() {
    let dir = scratch("cli-broken");
    let next = run(
        &args(&["check"]),
        &os(env(good(&dir))),
        &mut Broken,
        &mut Vec::new(),
    );
    assert_eq!(next, Next::Exit(2));
    // A usage error with stderr gone still exits 2.
    let next = run(
        &args(&["check", "-x"]),
        &|_| None,
        &mut Vec::new(),
        &mut Broken,
    );
    assert_eq!(next, Next::Exit(2));
}
