//! [`openehr_archetype::cli`], in process (`FC2`, `FC3`).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use openehr_archetype::cli::{
    CheckArgs, Command, USAGE, UsageError, exit_code, parse_args, run, to_json, write_tsv,
};
use openehr_archetype::{Totals, build_paths, check_paths};

use crate::fixtures::{ADL2_BUILDS, ADL2_OK, ADL14_OK, HEADER_ONLY, Scratch, adl2_default_value};

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(Into::into).collect()
}

fn run_with(list: &[&str]) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(args(list), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn usage_error(list: &[&str]) -> String {
    match parse_args(args(list)) {
        Err(UsageError(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_parser_reads_options_anywhere_and_paths_after_double_dash() {
    assert_eq!(
        parse_args(args(&[
            "check", "a", "--json", "--build", "--tsv", "t.tsv", "-", "--", "--json", "-x"
        ])),
        Ok(Command::Check(CheckArgs {
            build: true,
            json: true,
            tsv: Some(PathBuf::from("t.tsv")),
            paths: ["a", "-", "--json", "-x"].map(PathBuf::from).to_vec(),
        }))
    );
    assert_eq!(
        parse_args(args(&["check", "a"])),
        Ok(Command::Check(CheckArgs {
            paths: vec![PathBuf::from("a")],
            ..CheckArgs::default()
        }))
    );
}

#[test]
fn the_parser_recognises_help() {
    for list in [
        &["help"][..],
        &["-h"],
        &["--help"],
        &["check", "a", "-h"],
        &["check", "--help"],
    ] {
        assert_eq!(parse_args(args(list)), Ok(Command::Help), "{list:?}");
    }
}

#[test]
fn the_parser_names_each_usage_error() {
    assert_eq!(usage_error(&[]), "no command given");
    assert_eq!(usage_error(&["lint"]), "unknown command `lint`");
    assert_eq!(usage_error(&["check"]), "no PATH given");
    assert_eq!(usage_error(&["check", "--json"]), "no PATH given");
    assert_eq!(
        usage_error(&["check", "--json", "--json", "a"]),
        "`--json` given twice"
    );
    assert_eq!(
        usage_error(&["check", "--build", "a", "--build"]),
        "`--build` given twice"
    );
    assert_eq!(
        usage_error(&["check", "a", "--tsv"]),
        "`--tsv` needs a FILE"
    );
    assert_eq!(
        usage_error(&["check", "--tsv", "x", "--tsv", "y", "a"]),
        "`--tsv` given twice"
    );
    assert_eq!(
        usage_error(&["check", "--yaml", "a"]),
        "unknown option `--yaml`"
    );
    assert_eq!(UsageError("m".to_owned()).to_string(), "m");
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_still_a_path() {
    use std::os::unix::ffi::OsStringExt as _;
    let odd = OsString::from_vec(b"-\xff".to_vec());
    let parsed = parse_args(vec!["check".into(), odd.clone()]);
    assert_eq!(
        parsed,
        Ok(Command::Check(CheckArgs {
            paths: vec![PathBuf::from(odd)],
            ..CheckArgs::default()
        }))
    );
    let command = OsString::from_vec(b"\xff".to_vec());
    assert!(parse_args(vec![command]).is_err());
}

#[test]
fn exit_codes_follow_fc2() {
    let t = |refused, failed, unreadable| Totals {
        files: 9,
        parsed: 1,
        built: 1,
        refused,
        failed,
        unreadable,
    };
    assert_eq!(exit_code(&t(0, 0, 0)), 0);
    assert_eq!(exit_code(&t(1, 0, 0)), 1);
    assert_eq!(exit_code(&t(0, 1, 0)), 1);
    assert_eq!(exit_code(&t(1, 1, 1)), 2);
    assert_eq!(exit_code(&t(0, 0, 1)), 2);
}

#[test]
fn help_prints_the_usage_and_succeeds() {
    assert_eq!(run_with(&["--help"]), (0, USAGE.to_owned(), String::new()));
}

#[test]
fn a_usage_error_exits_2_with_the_usage_on_stderr() {
    let (code, out, err) = run_with(&["check"]);
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert_eq!(err, format!("openehr-archetype: no PATH given\n\n{USAGE}"));
}

#[test]
fn the_text_report_has_one_line_per_file_and_the_totals() {
    let s = Scratch::new("text");
    s.file("a.adls", ADL2_OK);
    s.file("b.adls", adl2_default_value());
    s.file("c.adls", HEADER_ONLY);
    let missing = s.path().join("d.adls");
    let root = s.path().display().to_string();
    let (code, out, err) = run_with(&["check", &root, missing.to_str().unwrap()]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(err, "");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        format!("parsed      {root}/a.adls  openEHR-EHR-CLUSTER.device.v1.0.0 (ADL 2)")
    );
    assert!(
        lines[1].starts_with(&format!(
            "refused     {root}/b.adls:13:35  definition (ADL 2): default_value"
        )),
        "{}",
        lines[1]
    );
    assert_eq!(
        lines[2],
        format!(
            "failed      {root}/c.adls  definition-section: no `definition` line at column zero, so there is no definition section to read"
        )
    );
    assert!(
        lines[3].starts_with(&format!("unreadable  {root}/d.adls  ")),
        "{}",
        lines[3]
    );
    assert_eq!(lines[4], "");
    assert_eq!(
        lines[5],
        "4 files: 1 parsed, 0 built, 1 refused by name, 1 failed, 1 unreadable"
    );
}

#[test]
fn clean_input_exits_0_and_a_refusal_exits_1() {
    let s = Scratch::new("codes");
    let ok = s.file("ok.adls", ADL2_OK);
    let refused = s.file("refused.adls", adl2_default_value());
    assert_eq!(run_with(&["check", ok.to_str().unwrap()]).0, 0);
    assert_eq!(
        run_with(&["check", ok.to_str().unwrap(), refused.to_str().unwrap()]).0,
        1
    );
}

/// `FC6b`: a built file says what a reader must not assume of it.
#[test]
fn build_reports_what_was_left_undefined_and_unread() {
    let s = Scratch::new("build");
    let plain = ADL2_BUILDS
        .replace(
            "description\n    original_author = <[\"name\"] = <\"A. Author\">>\n    lifecycle_state = <\"unmanaged\">\n",
            "",
        )
        .replace("rules\n    x\n", "")
        .replace("value matches { DV_TEXT[id3] }", "");
    s.file("a.adls", ADL2_BUILDS);
    s.file("b.adls", &plain);
    s.file("c.adls", ADL2_BUILDS.replace("[\"id2\"]", "[\"id9\"]"));
    s.file("d.adl", ADL14_OK);
    let no_state = ADL2_BUILDS.replace("lifecycle_state", "state");
    let no_state = format!("{no_state}annotations\n    items = <>\n");
    let at = no_state.find("state =").unwrap();
    let second = no_state.rfind("items =").unwrap();
    s.file("e.adls", &no_state);
    let root = s.path().display().to_string();
    let (code, out, err) = run_with(&["check", "--build", &root]);
    assert_eq!((code, err.as_str()), (1, ""));
    let id = "openEHR-EHR-CLUSTER.device.v1.0.0";
    assert_eq!(
        out,
        format!(
            "built       {root}/a.adls  {id}; undefined here: id3; not read: rules (ADL 2)\n\
             built       {root}/b.adls  {id} (ADL 2)\n\
             refused     {root}/c.adls  archetype (ADL 2): invalid ARCHETYPE: VATID (got \"id2\")\n\
             failed      {root}/d.adl  dialect: an ADL 1.4 file is not converted to an ADL 2 archetype (lib:K15.8)\n\
             built       {root}/e.adls  {id}; undefined here: id3; refused description (ADL 2) at offset {at}: `state` is not an attribute of RESOURCE_DESCRIPTION; refused annotations (ADL 2) at offset {second}: `items` is not an attribute of RESOURCE_ANNOTATIONS; not read: rules (ADL 2)\n\
             \n5 files: 0 parsed, 3 built, 1 refused by name, 1 failed, 0 unreadable\n"
        )
    );
    let ok = s.path().join("b.adls");
    let (code, out, _) = run_with(&["check", "--build", "--json", ok.to_str().unwrap()]);
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["files"][0]["verdict"], "built");
    assert_eq!(value["totals"]["built"], 1);
    assert_eq!(to_json(&build_paths(&[&ok])), value);
}

#[test]
fn json_carries_every_field_and_the_totals() {
    let s = Scratch::new("json");
    let ok = s.file("a.adls", ADL2_OK);
    let refused = s.file("b.adls", adl2_default_value());
    let (code, out, _) = run_with(&["check", "--json", s.path().to_str().unwrap()]);
    assert_eq!(code, 1);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        value["files"][0],
        serde_json::json!({
            "path": ok.to_str().unwrap(), "verdict": "parsed", "dialect": "ADL 2",
            "stage": null, "offset": null, "line": null, "column": null,
            "detail": "openEHR-EHR-CLUSTER.device.v1.0.0",
        })
    );
    let second = &value["files"][1];
    assert_eq!(second["path"], refused.to_str().unwrap());
    assert_eq!(second["verdict"], "refused");
    assert_eq!(second["stage"], "definition");
    assert_eq!(second["line"], 13);
    assert_eq!(second["column"], 35);
    assert!(second["offset"].is_u64());
    assert_eq!(
        value["totals"],
        serde_json::json!({"files": 2, "parsed": 1, "built": 0, "refused": 1, "failed": 0, "unreadable": 0})
    );
    assert_eq!(to_json(&check_paths(&[s.path()])), value);
}

#[test]
fn tsv_writes_a_row_per_file_with_free_text_on_one_line() {
    let s = Scratch::new("tsv");
    s.file("a.adls", ADL2_OK);
    s.file("b.adls", HEADER_ONLY);
    let tsv = s.path().join("out.tsv");
    let (code, _, err) = run_with(&[
        "check",
        "--tsv",
        tsv.to_str().unwrap(),
        s.path().to_str().unwrap(),
    ]);
    assert_eq!((code, err.as_str()), (1, ""));
    let text = std::fs::read_to_string(&tsv).unwrap();
    let root = s.path().display();
    assert_eq!(
        text,
        format!(
            "path\tverdict\tdialect\tstage\toffset\tline\tcolumn\tdetail\n\
             {root}/a.adls\tparsed\tADL 2\t\t\t\t\topenEHR-EHR-CLUSTER.device.v1.0.0\n\
             {root}/b.adls\tfailed\t\tdefinition-section\t\t\t\tno `definition` line at column zero, so there is no definition section to read\n"
        )
    );
}

#[test]
fn tsv_cells_never_contain_a_tab_or_a_line_break() {
    let s = Scratch::new("tsvcell");
    let odd = s.file("a\tb\nc.adls", "archetype\n\tx\ty\n");
    let mut out = Vec::new();
    write_tsv(&check_paths(&[&odd]), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let row = text.lines().nth(1).unwrap();
    assert_eq!(row.split('\t').count(), 8, "{row}");
    assert!(
        row.starts_with(&format!(
            "{}/a b c.adls\trefused\tADL 2\theader\t",
            s.path().display()
        )),
        "{row}"
    );
    assert_eq!(text.lines().count(), 2);
}

#[test]
fn a_tsv_file_that_cannot_be_written_exits_2() {
    let s = Scratch::new("tsvfail");
    let ok = s.file("a.adls", ADL2_OK);
    let tsv = s.path().join("no/such/dir/out.tsv");
    let (code, out, err) = run_with(&[
        "check",
        "--tsv",
        tsv.to_str().unwrap(),
        ok.to_str().unwrap(),
    ]);
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert!(
        err.starts_with(&format!(
            "openehr-archetype: cannot write {}: ",
            tsv.display()
        )),
        "{err}"
    );
}

/// A writer that refuses every write, or (with `flush_only`) only the flush.
struct Broken {
    flush_only: bool,
}

impl Write for Broken {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.flush_only {
            Ok(buf.len())
        } else {
            Err(io::Error::other("closed"))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("closed"))
    }
}

#[test]
fn a_report_that_cannot_be_written_or_flushed_exits_2() {
    let s = Scratch::new("broken");
    let ok = s.file("a.adls", ADL2_OK);
    let path = ok.to_str().unwrap();
    for (list, flush_only) in [
        (vec!["check", path], false),
        (vec!["check", "--json", path], false),
        (vec!["check", path], true),
        (vec!["--help"], false),
    ] {
        let mut err = Vec::new();
        let code = run(args(&list), &mut Broken { flush_only }, &mut err);
        assert_eq!(code, 2, "{list:?}");
        assert_eq!(
            String::from_utf8(err).unwrap(),
            "openehr-archetype: cannot write the report: closed\n"
        );
    }
}

/// A writer that accepts `left` bytes and then refuses.
struct Short {
    left: usize,
}

impl Write for Short {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.left {
            return Err(io::Error::other("full"));
        }
        self.left -= buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_tsv_that_cannot_be_written_is_an_error_at_the_header_or_a_row() {
    let summary = check_paths(&["/no/such/file.adls"]);
    assert!(write_tsv(&summary, &mut Short { left: 0 }).is_err());
    assert!(write_tsv(&summary, &mut Short { left: 60 }).is_err());
    assert!(write_tsv(&summary, &mut Short { left: 1000 }).is_ok());
}
