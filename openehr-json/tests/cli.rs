//! [`openehr_json::cli::run`], with its streams injected: every path the binary
//! can take, without a process per case.

use crate::fixture;
use openehr_json::cli::{EXIT_CLEAN, EXIT_FINDINGS, EXIT_USAGE, USAGE, run};
use std::ffi::OsString;
use std::io::Cursor;

/// Runs the command line and returns (status, stdout, stderr).
fn cli(args: &[&str], stdin: &[u8]) -> (i32, String, String) {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(args, &mut out, &mut err, &mut Cursor::new(stdin.to_vec()));
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn path(name: &str) -> String {
    fixture(name).to_string_lossy().into_owned()
}

#[test]
fn every_clean_input_exits_zero_with_a_line_each_and_a_summary() {
    let (a, b) = (path("ehr.json"), path("contribution.json"));
    let (code, out, err) = cli(&["check", &a, &b], b"");
    assert_eq!(code, EXIT_CLEAN, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "{a}: clean, EHR (1 _type left implicit)\n{b}: clean, CONTRIBUTION\n\
             2 files: 2 clean, 0 with findings, 0 refused, 0 unreadable\n"
        )
    );
    assert_eq!(err, "");
}

#[test]
fn a_finding_exits_one_and_is_listed() {
    let extra = path("ehr_status_extra_member.json");
    let invalid = path("ehr_status_not_root.json");
    let (code, out, _) = cli(&["check", &extra, &invalid], b"");
    assert_eq!(code, EXIT_FINDINGS);
    assert_eq!(
        out,
        format!(
            "{extra}: findings, EHR_STATUS, 0 violations, 1 loss (2 _types left implicit)\n  \
             missing /favourite_colour\n\
             {invalid}: findings, EHR_STATUS, 1 violation, 0 losses (1 _type left implicit)\n  \
             violation /: EHR_STATUS.Is_archetype_root — an EHR_STATUS has no archetype_details, \
             so it is not an archetype root\n\
             2 files: 0 clean, 2 with findings, 0 refused, 0 unreadable\n"
        )
    );
}

#[test]
fn several_losses_are_counted_in_the_plural() {
    let lenient = path("composition_lenient.json");
    let (code, out, _) = cli(&["check", &lenient], b"");
    assert_eq!(code, EXIT_FINDINGS);
    assert!(
        out.starts_with(&format!(
            "{lenient}: findings, COMPOSITION, 0 violations, 5 losses\n"
        )),
        "{out}"
    );
    assert!(out.contains("1 file: 0 clean"), "{out}");
}

#[test]
fn standard_input_is_read_for_a_dash() {
    let text = std::fs::read(fixture("folder.json")).unwrap();
    let (code, out, _) = cli(&["check", "-"], &text);
    assert_eq!(code, EXIT_CLEAN);
    assert!(out.starts_with("-: clean, FOLDER\n"), "{out}");
}

#[test]
fn a_refused_input_exits_one_and_says_why() {
    let (code, out, _) = cli(&["check", "-"], b"[1]");
    assert_eq!(code, EXIT_FINDINGS);
    assert!(
        out.starts_with("-: refused, not a JSON object: the document is an array\n"),
        "{out}"
    );
    assert!(out.ends_with("1 file: 0 clean, 0 with findings, 1 refused, 0 unreadable\n"));
}

#[test]
fn bytes_that_are_not_utf8_are_refused_as_not_json() {
    let (code, out, _) = cli(&["check", "-"], b"{\"_type\": \"\xff\"}");
    assert_eq!(code, EXIT_FINDINGS);
    assert!(
        out.contains("refused, not UTF-8, so not JSON (the first invalid byte is at offset 11)"),
        "{out}"
    );
}

/// FC3: a file that cannot be read is a verdict of its own and is never
/// counted clean, and FC2 makes it exit 2 even beside clean files.
#[test]
fn an_unreadable_input_is_its_own_verdict_and_exits_two() {
    let clean = path("ehr.json");
    let missing = path("no such file.json");
    let (code, out, _) = cli(&["check", &clean, &missing], b"");
    assert_eq!(code, EXIT_USAGE);
    assert!(out.contains(&format!("{missing}: unreadable, ")), "{out}");
    assert!(
        out.ends_with("2 files: 1 clean, 0 with findings, 0 refused, 1 unreadable\n"),
        "{out}"
    );
}

#[test]
fn json_output_has_one_entry_per_input_and_a_summary() {
    let files = [
        path("ehr.json"),
        path("ehr_status_extra_member.json"),
        path("ehr_status_not_root.json"),
        "-".to_owned(),
        path("absent.json"),
        path("composition.json"),
    ];
    let mut args = vec!["check", "--json"];
    args.extend(files.iter().map(String::as_str));
    let (code, out, _) = cli(&args, b"nonsense");
    assert_eq!(code, EXIT_USAGE);
    assert!(out.ends_with('\n') && out.lines().count() == 1, "{out}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let verdicts: Vec<&str> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["verdict"].as_str().unwrap())
        .collect();
    assert_eq!(
        verdicts,
        [
            "clean",
            "findings",
            "findings",
            "refused",
            "unreadable",
            "clean"
        ]
    );
    assert_eq!(
        report["summary"],
        serde_json::json!({"files": 6, "clean": 2, "findings": 2, "refused": 1, "unreadable": 1})
    );
    let files_out = &report["files"];
    assert_eq!(files_out[0]["file"], files[0].as_str());
    assert_eq!(files_out[0]["class"], "EHR");
    assert_eq!(files_out[0]["data_class"], serde_json::Value::Null);
    assert_eq!(
        files_out[0]["losses"],
        serde_json::json!([{"pointer": "/time_created/_type", "kind": "implicit-type"}])
    );
    assert_eq!(
        files_out[1]["losses"][2],
        serde_json::json!({"pointer": "/favourite_colour", "kind": "missing"})
    );
    assert_eq!(
        files_out[2]["violations"],
        serde_json::json!([{
            "path": "", "class": "EHR_STATUS", "invariant": "Is_archetype_root",
            "detail": "an EHR_STATUS has no archetype_details, so it is not an archetype root"
        }])
    );
    assert!(
        files_out[3]["error"]
            .as_str()
            .unwrap()
            .starts_with("not JSON: ")
    );
    assert!(files_out[4]["error"].is_string());
}

#[test]
fn a_version_is_named_with_the_class_of_its_data() {
    let data: serde_json::Value =
        serde_json::from_str(&crate::fixture_text("ehr_status.json")).unwrap();
    let version = serde_json::json!({
        "_type": "ORIGINAL_VERSION",
        "uid": {"value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b::example.org::1"},
        "lifecycle_state": {"value": "complete", "defining_code":
            {"terminology_id": {"value": "openehr"}, "code_string": "532"}},
        "data": data,
        "commit_audit": {"system_id": "example.org",
            "time_committed": {"value": "2026-07-31T09:10:00Z"},
            "change_type": {"value": "creation", "defining_code":
                {"terminology_id": {"value": "openehr"}, "code_string": "249"}},
            "committer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A Nurse"}},
        "contribution": {"namespace": "local", "type": "CONTRIBUTION",
            "id": {"_type": "HIER_OBJECT_ID", "value": "22222222-3333-4444-5555-666666666666"}}
    });
    let (code, out, _) = cli(&["check", "-"], version.to_string().as_bytes());
    assert!(
        out.starts_with("-: clean, ORIGINAL_VERSION of EHR_STATUS"),
        "{out}"
    );
    assert_eq!(code, EXIT_CLEAN);
}

#[test]
fn canonical_prints_the_written_form() {
    let (code, out, err) = cli(&["canonical", &path("ehr.json")], b"");
    assert_eq!((code, err.as_str()), (EXIT_CLEAN, ""));
    assert!(
        out.starts_with("{\n  \"_type\": \"EHR\",\n  \"system_id\": {\n"),
        "{out}"
    );
    assert!(out.ends_with("}\n"));
    // And it is what the library writes.
    let document = openehr_json::read(&crate::fixture_text("ehr.json")).unwrap();
    assert_eq!(out, openehr_json::write(&document).unwrap() + "\n");
}

#[test]
fn canonical_reads_standard_input() {
    let text = std::fs::read(fixture("folder.json")).unwrap();
    let (code, out, _) = cli(&["canonical", "-"], &text);
    assert_eq!(code, EXIT_CLEAN);
    assert!(out.starts_with("{\n  \"_type\": \"FOLDER\""));
}

#[test]
fn canonical_of_a_refused_input_exits_one_and_prints_nothing() {
    let (code, out, err) = cli(&["canonical", "-"], b"{}");
    assert_eq!((code, out.as_str()), (EXIT_FINDINGS, ""));
    assert_eq!(
        err,
        "openehr-json: -: refused, no _type at the document root\n"
    );
    let (code, _, err) = cli(&["canonical", "-"], b"\xff");
    assert_eq!(code, EXIT_FINDINGS);
    assert!(err.contains("not UTF-8"), "{err}");
}

#[test]
fn canonical_of_an_unreadable_input_exits_two() {
    let missing = path("absent.json");
    let (code, out, err) = cli(&["canonical", &missing], b"");
    assert_eq!((code, out.as_str()), (EXIT_USAGE, ""));
    assert!(
        err.starts_with(&format!("openehr-json: {missing}: unreadable, ")),
        "{err}"
    );
}

#[test]
fn help_prints_the_usage_and_exits_zero() {
    for flag in ["--help", "-h", "help"] {
        let (code, out, err) = cli(&[flag], b"");
        assert_eq!((code, out.as_str(), err.as_str()), (EXIT_CLEAN, USAGE, ""));
    }
}

#[test]
fn a_usage_error_exits_two_and_prints_the_usage_to_stderr() {
    for (args, message) in [
        (&[][..], "no command given"),
        (&["frobnicate"][..], "unknown command \"frobnicate\""),
        (&["check"][..], "check needs at least one FILE"),
        (
            &["check", "--yaml", "x"][..],
            "unknown option \"--yaml\" for check",
        ),
        (
            &["canonical", "--json", "x"][..],
            "unknown option \"--json\" for canonical",
        ),
        (&["canonical"][..], "canonical takes exactly one FILE"),
        (
            &["canonical", "a", "b"][..],
            "canonical takes exactly one FILE",
        ),
    ] {
        let (code, out, err) = cli(args, b"");
        assert_eq!(code, EXIT_USAGE, "{args:?}");
        assert_eq!(out, "", "{args:?}");
        assert_eq!(
            err,
            format!("openehr-json: {message}\n\n{USAGE}"),
            "{args:?}"
        );
    }
}

/// A stream that refuses every write.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("closed"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A clean run whose report could not be delivered does not exit 0: the
/// caller would otherwise take a truncated report for a clean one (FC3).
#[test]
fn an_output_stream_that_refuses_the_report_exits_two() {
    let args = vec![OsString::from("check"), OsString::from(path("ehr.json"))];
    let code = run(
        args.clone(),
        &mut Broken,
        &mut Vec::new(),
        &mut Cursor::new(Vec::new()),
    );
    assert_eq!(code, EXIT_USAGE);
    let args = vec![
        OsString::from("canonical"),
        OsString::from(path("absent.json")),
    ];
    let code = run(
        args,
        &mut Vec::new(),
        &mut Broken,
        &mut Cursor::new(Vec::new()),
    );
    assert_eq!(code, EXIT_USAGE);
    // And a working pair of streams gives the run's own status.
    let mut sink = Vec::new();
    let code = run(
        vec![OsString::from("--help")],
        &mut sink,
        &mut Broken,
        &mut Cursor::new(Vec::new()),
    );
    // An empty stderr asks nothing of the stream, so its refusal never shows.
    assert_eq!(code, EXIT_CLEAN);
}
