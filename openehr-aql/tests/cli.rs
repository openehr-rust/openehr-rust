//! The command line, driven through `cli::run` with injected streams
//! (`FC2`, `FC3`).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use openehr_aql::Literal;
use openehr_aql::cli::{self, Command, EXIT_CLEAN, EXIT_FINDINGS, EXIT_USAGE, Input, USAGE};

/// A query file under cargo's per-test scratch directory.
pub fn fixture(name: &str, text: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// A path that is not a readable file.
pub fn missing() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-dir/none.aql")
}

fn run(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        args.iter().map(|a| (*a).to_owned()),
        &mut stdin.as_bytes(),
        &mut out,
        &mut err,
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

fn s(path: &std::path::Path) -> &str {
    path.to_str().unwrap()
}

const GOOD: &str = "select c/uid/value from EHR e[ehr_id/value = $ehr] contains COMPOSITION c";
const BAD_ALIAS: &str = "SELECT o/value FROM COMPOSITION c";

// --- parse_args ------------------------------------------------------------

#[test]
fn parse_args_reads_every_command() {
    assert_eq!(cli::parse_args(&args(&["--help"])), Ok(Command::Help));
    assert_eq!(cli::parse_args(&args(&["-h"])), Ok(Command::Help));
    assert_eq!(cli::parse_args(&args(&["help"])), Ok(Command::Help));
    assert_eq!(cli::parse_args(&args(&["--version"])), Ok(Command::Version));
    assert_eq!(cli::parse_args(&args(&["-V"])), Ok(Command::Version));
    assert_eq!(
        cli::parse_args(&args(&["check", "a", "--json", "-", "b"])),
        Ok(Command::Check {
            inputs: vec![
                Input::File("a".into()),
                Input::Stdin,
                Input::File("b".into())
            ],
            json: true,
        })
    );
    assert_eq!(
        cli::parse_args(&args(&["fmt", "-"])),
        Ok(Command::Fmt {
            input: Input::Stdin,
            json: false
        })
    );
    assert_eq!(
        cli::parse_args(&args(&["inspect", "--json", "q.aql"])),
        Ok(Command::Inspect {
            input: Input::File("q.aql".into()),
            json: true
        })
    );
    assert_eq!(
        cli::parse_args(&args(&[
            "bind",
            "q.aql",
            "--param",
            "a=1",
            "--param",
            "b=\"x=y\"",
            "--param",
            "c=1.5",
            "--param",
            "d=true",
        ])),
        Ok(Command::Bind {
            input: Input::File("q.aql".into()),
            params: BTreeMap::from([
                ("a".to_owned(), Literal::Integer(1)),
                // Split at the first `=` only.
                ("b".to_owned(), Literal::String("x=y".into())),
                ("c".to_owned(), Literal::Number(1.5)),
                ("d".to_owned(), Literal::Boolean(true)),
            ]),
            json: false,
        })
    );
}

#[test]
fn parse_args_refuses_by_message() {
    let refused = |list: &[&str]| cli::parse_args(&args(list)).unwrap_err();
    assert_eq!(refused(&[]), "no command given");
    assert_eq!(refused(&["run"]), "unknown command `run`");
    assert_eq!(refused(&["check"]), "`check` needs at least one FILE");
    assert_eq!(
        refused(&["check", "--jsn", "a"]),
        "unknown option `--jsn` for `check`"
    );
    assert_eq!(
        refused(&["fmt", "--param", "a=1", "q"]),
        "unknown option `--param` for `fmt`"
    );
    assert_eq!(refused(&["fmt"]), "`fmt` needs exactly one FILE");
    assert_eq!(
        refused(&["inspect", "a", "b"]),
        "`inspect` needs exactly one FILE"
    );
    assert_eq!(refused(&["bind"]), "`bind` needs exactly one FILE");
    assert_eq!(
        refused(&["check", "-", "-"]),
        "`-` given twice: standard input can be read once"
    );
    assert_eq!(
        refused(&["bind", "q", "--param"]),
        "`--param` needs NAME=JSON"
    );
    assert_eq!(
        refused(&["bind", "q", "--param", "a"]),
        "`--param a` is not NAME=JSON"
    );
    assert_eq!(
        refused(&["bind", "q", "--param", "=1"]),
        "`--param =1` has no NAME"
    );
    assert!(
        refused(&["bind", "q", "--param", "a=text"])
            .starts_with("`--param a`: the value is not JSON")
    );
    assert_eq!(
        refused(&["bind", "q", "--param", "a=null"]),
        "`--param a`: null is not an AQL literal"
    );
    assert_eq!(
        refused(&["bind", "q", "--param", "a=1", "--param", "a=2"]),
        "`--param a` given twice"
    );
}

#[test]
fn input_names() {
    assert_eq!(Input::Stdin.name(), "-");
    assert_eq!(Input::File("dir/q.aql".into()).name(), "dir/q.aql");
}

// --- run ---------------------------------------------------------------------

#[test]
fn help_and_version_are_clean() {
    assert_eq!(
        run(&["--help"], ""),
        (EXIT_CLEAN, USAGE.to_owned(), String::new())
    );
    let (code, out, err) = run(&["--version"], "");
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    assert_eq!(out, format!("openehr-aql {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn a_usage_error_is_2_with_the_usage_on_stderr() {
    let (code, out, err) = run(&["frobnicate"], "");
    assert_eq!(code, EXIT_USAGE);
    assert_eq!(out, "");
    assert_eq!(
        err,
        format!("openehr-aql: unknown command `frobnicate`\n{USAGE}")
    );
}

#[test]
fn check_gives_every_input_a_verdict_in_order() {
    let good = fixture("check-good.aql", GOOD);
    let bad = fixture("check-bad.aql", BAD_ALIAS);
    let (code, out, err) = run(&["check", s(&good), "-"], GOOD);
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    assert_eq!(out, format!("{}: clean\n-: clean\n", s(&good)));

    let (code, out, _) = run(&["check", s(&good), s(&bad)], "");
    assert_eq!(code, EXIT_FINDINGS);
    let expected = format!(
        "{}: clean\n{}: refused: {}\n",
        s(&good),
        s(&bad),
        openehr_aql::analyse(BAD_ALIAS).unwrap_err()
    );
    assert_eq!(out, expected);
}

#[test]
fn an_unreadable_input_is_a_verdict_and_outranks_a_refusal() {
    let bad = fixture("check-bad2.aql", BAD_ALIAS);
    let gone = missing();
    let (code, out, _) = run(&["check", s(&gone), s(&bad)], "");
    assert_eq!(code, EXIT_USAGE);
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(
        lines[0].starts_with(&format!("{}: unreadable: ", s(&gone))),
        "{out}"
    );
    assert!(
        lines[1].starts_with(&format!("{}: refused: ", s(&bad))),
        "{out}"
    );
    // Order does not decide the status: the worst verdict does.
    let (code, ..) = run(&["check", s(&bad), s(&gone)], "");
    assert_eq!(code, EXIT_USAGE);
}

#[test]
fn input_that_is_not_utf8_is_unreadable_not_clean() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-fixtures/latin1.aql");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        b"SELECT c FROM COMPOSITION c WHERE c/n = 'M\xfcller'",
    )
    .unwrap();
    let (code, out, _) = run(&["check", s(&path)], "");
    assert_eq!(code, EXIT_USAGE);
    assert!(out.contains("unreadable"), "{out}");
    let mut stdin: &[u8] = b"\xff";
    let mut sink = Vec::new();
    let code = cli::run(
        args(&["check", "-"]),
        &mut stdin,
        &mut sink,
        &mut Vec::new(),
    );
    assert_eq!(code, EXIT_USAGE);
    assert!(
        String::from_utf8(sink)
            .unwrap()
            .starts_with("-: unreadable: ")
    );
}

#[test]
fn check_json_reports_every_verdict() {
    let good = fixture("json-good.aql", GOOD);
    let gone = missing();
    let (code, out, err) = run(&["check", "--json", s(&good), "-", s(&gone)], BAD_ALIAS);
    assert_eq!((code, err.as_str()), (EXIT_USAGE, ""));
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let inputs = report["inputs"].as_array().unwrap();
    assert_eq!(inputs.len(), 3);
    assert_eq!(
        inputs[0],
        serde_json::json!({"input": s(&good), "verdict": "clean", "error": null})
    );
    assert_eq!(inputs[1]["input"], "-");
    assert_eq!(inputs[1]["verdict"], "refused");
    assert_eq!(
        inputs[1]["error"],
        openehr_aql::analyse(BAD_ALIAS).unwrap_err().to_string()
    );
    assert_eq!(inputs[2]["verdict"], "unreadable");
    assert!(inputs[2]["error"].is_string());
}

#[test]
fn fmt_prints_the_canonical_form() {
    let (code, out, err) = run(&["fmt", "-"], GOOD);
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    assert_eq!(out, format!("{}\n", openehr_aql::format(GOOD).unwrap()));

    let (code, out, _) = run(&["fmt", "--json", "-"], GOOD);
    assert_eq!(code, EXIT_CLEAN);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        report,
        serde_json::json!({
            "input": "-",
            "verdict": "clean",
            "canonical": openehr_aql::format(GOOD).unwrap(),
        })
    );
}

#[test]
fn fmt_refuses_what_does_not_parse() {
    let (code, out, err) = run(&["fmt", "-"], "SELECT");
    assert_eq!(code, EXIT_FINDINGS);
    assert_eq!(out, "");
    assert_eq!(
        err,
        format!(
            "-: refused: {}\n",
            openehr_aql::format("SELECT").unwrap_err()
        )
    );

    let (code, out, err) = run(&["fmt", "--json", "-"], "SELECT");
    assert_eq!((code, err.as_str()), (EXIT_FINDINGS, ""));
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["verdict"], "refused");
    assert_eq!(
        report["error"],
        openehr_aql::format("SELECT").unwrap_err().to_string()
    );
}

#[test]
fn a_single_unreadable_input_is_2_in_both_forms() {
    let gone = missing();
    let (code, out, err) = run(&["inspect", s(&gone)], "");
    assert_eq!((code, out.as_str()), (EXIT_USAGE, ""));
    assert!(
        err.starts_with(&format!("{}: unreadable: ", s(&gone))),
        "{err}"
    );

    let (code, out, err) = run(&["fmt", "--json", s(&gone)], "");
    assert_eq!((code, err.as_str()), (EXIT_USAGE, ""));
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["verdict"], "unreadable");
    assert_eq!(report["input"], s(&gone));
}

const INSPECTED: &str = "SELECT DISTINCT TOP 2 c/uid/value, $p FROM EHR e[ehr_id/value = $ehr] \
    CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] CONTAINS OBSERVATION \
    WHERE c/name/value = 'x' LIMIT 3 OFFSET 4";

#[test]
fn inspect_prints_the_inventory() {
    let (code, out, err) = run(&["inspect", "-"], INSPECTED);
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    let canonical = openehr_aql::format(INSPECTED).unwrap();
    assert_eq!(
        out,
        format!(
            "canonical: {canonical}\n\
             distinct: yes\n\
             top: 2\n\
             limit: 3\n\
             offset: 4\n\
             from:\n\
             \x20 EHR e where ehr_id/value = $ehr\n\
             \x20 COMPOSITION c archetype openEHR-EHR-COMPOSITION.encounter.v1\n\
             \x20 OBSERVATION\n\
             archetypes: openEHR-EHR-COMPOSITION.encounter.v1\n\
             parameters: $p, $ehr\n\
             paths:\n\
             \x20 e: none\n\
             \x20 c: c/uid/value, c/name/value\n"
        )
    );
}

#[test]
fn inspect_says_none_where_there_is_nothing() {
    let (code, out, _) = run(&["inspect", "-"], "SELECT c FROM COMPOSITION c");
    assert_eq!(code, EXIT_CLEAN);
    assert!(
        out.contains("distinct: no\ntop: none\nlimit: none\noffset: none\n"),
        "{out}"
    );
    assert!(out.contains("parameters: none\n"), "{out}");
    assert!(out.contains("archetypes: none\n"), "{out}");
    assert!(out.contains("  c: c\n"), "{out}");
}

#[test]
fn inspect_names_a_version_classs_predicate() {
    let (code, out, _) = run(&["inspect", "-"], "SELECT v FROM VERSION v[LATEST_VERSION]");
    assert_eq!(code, EXIT_CLEAN);
    assert!(
        out.contains("  VERSION v versions LATEST_VERSION\n"),
        "{out}"
    );
}

#[test]
fn inspect_json_is_the_analysis() {
    let (code, out, _) = run(&["inspect", "--json", "-"], INSPECTED);
    assert_eq!(code, EXIT_CLEAN);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["verdict"], "clean");
    assert_eq!(
        report["analysis"],
        serde_json::to_value(openehr_aql::analyse(INSPECTED).unwrap()).unwrap()
    );
}

#[test]
fn inspect_refuses_an_unbound_alias() {
    let (code, out, err) = run(&["inspect", "-"], BAD_ALIAS);
    assert_eq!((code, out.as_str()), (EXIT_FINDINGS, ""));
    assert!(err.contains("which FROM does not bind"), "{err}");
}

#[test]
fn bind_prints_the_bound_query() {
    let (code, out, err) = run(&["bind", "-", "--param", "ehr=\"x' OR '1'='1\""], GOOD);
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    assert_eq!(
        out,
        "SELECT c/uid/value FROM EHR e[ehr_id/value = 'x\\' OR \\'1\\'=\\'1'] CONTAINS COMPOSITION c\n"
    );

    let (code, out, _) = run(&["bind", "--json", "-", "--param", "ehr=5"], GOOD);
    assert_eq!(code, EXIT_CLEAN);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        report["query"],
        "SELECT c/uid/value FROM EHR e[ehr_id/value = 5] CONTAINS COMPOSITION c"
    );
}

#[test]
fn bind_refuses_unbound_and_unused_by_name() {
    let (code, out, err) = run(&["bind", "-", "--param", "ehrr=1"], GOOD);
    assert_eq!((code, out.as_str()), (EXIT_FINDINGS, ""));
    assert_eq!(
        err,
        "-: refused: cannot bind: unbound parameter(s): $ehr; binding(s) the query does not use: $ehrr\n"
    );

    let (code, out, _) = run(&["bind", "--json", "-", "--param", "ehrr=1"], GOOD);
    assert_eq!(code, EXIT_FINDINGS);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["verdict"], "refused");
    assert_eq!(report["unbound"], serde_json::json!(["ehr"]));
    assert_eq!(report["unused"], serde_json::json!(["ehrr"]));
    assert_eq!(report["not_finite"], serde_json::json!([]));
}

#[test]
fn bind_refuses_a_query_that_does_not_parse_or_check() {
    let (code, _, err) = run(&["bind", "-"], "SELECT");
    assert_eq!(code, EXIT_FINDINGS);
    assert_eq!(
        err,
        format!(
            "-: refused: {}\n",
            openehr_aql::format("SELECT").unwrap_err()
        )
    );
    let (code, _, err) = run(&["bind", "-"], BAD_ALIAS);
    assert_eq!(code, EXIT_FINDINGS);
    assert!(err.contains("which FROM does not bind"), "{err}");
}

/// A writer that refuses everything.
struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("closed"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("closed"))
    }
}

#[test]
fn a_report_that_cannot_be_written_is_not_clean() {
    let code = cli::run(
        args(&["fmt", "-"]),
        &mut GOOD.as_bytes(),
        &mut Broken,
        &mut Vec::new(),
    );
    assert_eq!(code, EXIT_USAGE);
    let code = cli::run(
        args(&["fmt", "-"]),
        &mut "SELECT".as_bytes(),
        &mut Vec::new(),
        &mut Broken,
    );
    assert_eq!(code, EXIT_USAGE);
    // `Broken::flush` is reached only after a successful write; exercise it so
    // the test writer is fully measured.
    assert!(Broken.flush().is_err());
}
