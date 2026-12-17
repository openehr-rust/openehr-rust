//! The `openehr-json` command line (`FC2`, `FC3`).
//!
//! All of it is here, behind injected readers and writers, so that tests reach
//! every branch; `src/main.rs` is one call to [`run`].
//!
//! The arguments are parsed by hand. Two subcommands and one flag do not need
//! a parsing crate, and every crate here is a dependency a user of this one
//! inherits.

use crate::document::{ReadError, WriteError, write};
use crate::verdict::{Verdict, check};
use serde_json::{Value, json};
use std::ffi::OsString;
// `writeln!` into a `String` cannot fail (only a `Display` impl that errors
// could make it), so its `fmt::Result` is discarded with `let _`.
use std::fmt::Write as _;
use std::io::{Read, Write};

/// Exit status: every input clean (`FC2`).
pub const EXIT_CLEAN: i32 = 0;
/// Exit status: an input was refused or has findings.
pub const EXIT_FINDINGS: i32 = 1;
/// Exit status: a usage error, or an input that could not be read.
pub const EXIT_USAGE: i32 = 2;

/// The usage text, printed for `--help` and after a usage error.
pub const USAGE: &str = "\
usage: openehr-json check [--json] FILE...
       openehr-json canonical FILE
       openehr-json --help

check      read each FILE as a canonical openEHR JSON document, validate it,
           and report every member that writing it back does not reproduce
canonical  print FILE as this crate writes it
FILE       a path, or - for standard input; -- ends the options

exit status: 0 every input clean, 1 an input refused or with findings,
             2 a usage error or an input that could not be read
";

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `check [--json] FILE...`.
    Check {
        /// `--json`: machine-readable output.
        json: bool,
        /// The inputs, in the order given.
        files: Vec<OsString>,
    },
    /// `canonical FILE`.
    Canonical {
        /// The one input.
        file: OsString,
    },
    /// `--help`, `-h` or `help`.
    Help,
}

/// What was wrong with the command line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UsageError {
    /// No subcommand at all.
    #[error("no command given")]
    NoCommand,
    /// A subcommand this binary does not have.
    #[error("unknown command {0:?}")]
    UnknownCommand(String),
    /// An option the subcommand does not take.
    #[error("unknown option {0:?} for {1}")]
    UnknownOption(String, &'static str),
    /// `check` with no file.
    #[error("check needs at least one FILE")]
    NoFiles,
    /// `canonical` with other than one file.
    #[error("canonical takes exactly one FILE")]
    NotOneFile,
}

/// Parses the arguments after the program name.
///
/// An argument starting with `-` is an option, except `-` itself, which is
/// standard input, and anything after `--`, which is a file however it is
/// spelt.
///
/// # Errors
///
/// [`UsageError`] naming what is wrong.
pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Err(UsageError::NoCommand);
    };
    let name: &'static str = match command.to_str() {
        Some("check") => "check",
        Some("canonical") => "canonical",
        Some("--help" | "-h" | "help") => return Ok(Command::Help),
        _ => {
            return Err(UsageError::UnknownCommand(
                command.to_string_lossy().into_owned(),
            ));
        }
    };
    let mut json = false;
    let mut files = Vec::new();
    let mut options_ended = false;
    for arg in args {
        let text = arg.to_string_lossy();
        if options_ended || text == "-" || !text.starts_with('-') {
            files.push(arg);
        } else if text == "--" {
            options_ended = true;
        } else if text == "--json" && name == "check" {
            json = true;
        } else {
            return Err(UsageError::UnknownOption(text.into_owned(), name));
        }
    }
    if name == "check" {
        if files.is_empty() {
            return Err(UsageError::NoFiles);
        }
        return Ok(Command::Check { json, files });
    }
    let mut files = files.into_iter();
    match (files.next(), files.next()) {
        (Some(file), None) => Ok(Command::Canonical { file }),
        _ => Err(UsageError::NotOneFile),
    }
}

/// One input's outcome: a verdict, or why it could not be read at all.
#[derive(Debug)]
enum Outcome {
    Verdict(Verdict),
    /// The file could not be opened or read. Never counted as clean (`FC3`).
    Unreadable(String),
}

/// Reads one input: `-` from `stdin`, anything else from the file system.
fn load<R: Read>(file: &OsString, stdin: &mut R) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = if file == "-" {
        stdin.read_to_end(&mut bytes).map(|_| ())
    } else {
        std::fs::File::open(file).and_then(|mut f| f.read_to_end(&mut bytes).map(|_| ()))
    };
    read.map(|()| bytes).map_err(|e| e.to_string())
}

/// Bytes to text; JSON is UTF-8 (RFC 8259 §8.1), so anything else is refused
/// as not JSON — the data is wrong, not the command.
fn text(bytes: Vec<u8>) -> Result<String, ReadError> {
    String::from_utf8(bytes).map_err(|e| ReadError::NotUtf8 {
        valid_up_to: e.utf8_error().valid_up_to(),
    })
}

fn outcome<R: Read>(file: &OsString, stdin: &mut R) -> Outcome {
    match load(file, stdin) {
        Err(error) => Outcome::Unreadable(error),
        Ok(bytes) => Outcome::Verdict(match text(bytes) {
            Err(error) => Verdict::Refused(error),
            Ok(text) => check(&text),
        }),
    }
}

/// The class as a reader wants it: `ORIGINAL_VERSION of COMPOSITION` for a version.
fn class_of(class: &str, data_class: Option<&str>) -> String {
    match data_class {
        Some(data) => format!("{class} of {data}"),
        None => class.to_owned(),
    }
}

/// `1 violation`, `2 violations`; `1 loss`, `2 losses`.
fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

fn human_line(name: &str, outcome: &Outcome, out: &mut String) {
    match outcome {
        Outcome::Unreadable(error) => {
            let _ = writeln!(out, "{name}: unreadable, {error}");
        }
        Outcome::Verdict(Verdict::Refused(error)) => {
            let _ = writeln!(out, "{name}: refused, {error}");
        }
        Outcome::Verdict(Verdict::Read(report)) => {
            let class = class_of(report.class, report.data_class);
            // Implicit `_type`s are counted here and listed only under
            // `--json`: there are hundreds in a real document, and listing
            // them would bury the findings they are not.
            let implicit = report
                .losses
                .iter()
                .filter(|l| !l.kind.is_finding())
                .count();
            let implicit = if implicit == 0 {
                String::new()
            } else {
                format!(" ({} left implicit)", plural(implicit, "_type", "_types"))
            };
            if report.is_clean() {
                let _ = writeln!(out, "{name}: clean, {class}{implicit}");
                return;
            }
            let _ = writeln!(
                out,
                "{name}: findings, {class}, {}, {}{implicit}",
                plural(report.violations.len(), "violation", "violations"),
                plural(report.findings().count(), "loss", "losses"),
            );
            for violation in report.violations.violations() {
                let _ = writeln!(out, "  violation {violation}");
            }
            for loss in report.findings() {
                let _ = writeln!(out, "  {loss}");
            }
        }
    }
}

fn json_entry(name: &str, outcome: &Outcome) -> Value {
    match outcome {
        Outcome::Unreadable(error) => {
            json!({"file": name, "verdict": "unreadable", "error": error})
        }
        Outcome::Verdict(Verdict::Refused(error)) => {
            json!({"file": name, "verdict": "refused", "error": error.to_string()})
        }
        Outcome::Verdict(Verdict::Read(report)) => {
            let violations: Vec<Value> = report
                .violations
                .violations()
                .iter()
                .map(|v| {
                    json!({"path": v.path, "class": v.class,
                           "invariant": v.invariant, "detail": v.detail})
                })
                .collect();
            let losses: Vec<Value> = report
                .losses
                .iter()
                .map(|l| json!({"pointer": l.pointer, "kind": l.kind.as_str()}))
                .collect();
            json!({
                "file": name,
                "verdict": if report.is_clean() { "clean" } else { "findings" },
                "class": report.class,
                "data_class": report.data_class,
                "violations": violations,
                "losses": losses,
            })
        }
    }
}

/// The tallies. Counted, not summed, so there is no arithmetic to overflow
/// (`RCA-AGG-1`); a file is in exactly one of the four.
struct Tally {
    files: usize,
    clean: usize,
    findings: usize,
    refused: usize,
    unreadable: usize,
}

fn tally(outcomes: &[(String, Outcome)]) -> Tally {
    let count = |p: fn(&Outcome) -> bool| outcomes.iter().filter(|(_, o)| p(o)).count();
    Tally {
        files: outcomes.len(),
        clean: count(|o| matches!(o, Outcome::Verdict(v) if v.is_clean())),
        findings: count(|o| matches!(o, Outcome::Verdict(Verdict::Read(r)) if !r.is_clean())),
        refused: count(|o| matches!(o, Outcome::Verdict(Verdict::Refused(_)))),
        unreadable: count(|o| matches!(o, Outcome::Unreadable(_))),
    }
}

/// `FC2`: an unreadable input is a failure of the command's inputs, not a
/// verdict on data, so it outranks a finding.
fn exit_code(tally: &Tally) -> i32 {
    if tally.unreadable > 0 {
        EXIT_USAGE
    } else if tally.clean == tally.files {
        EXIT_CLEAN
    } else {
        EXIT_FINDINGS
    }
}

fn run_check<R: Read>(json: bool, files: &[OsString], stdin: &mut R, out: &mut String) -> i32 {
    let outcomes: Vec<(String, Outcome)> = files
        .iter()
        .map(|f| (f.to_string_lossy().into_owned(), outcome(f, stdin)))
        .collect();
    let tally = tally(&outcomes);
    if json {
        let entries: Vec<Value> = outcomes.iter().map(|(n, o)| json_entry(n, o)).collect();
        let report = json!({
            "files": entries,
            "summary": {
                "files": tally.files, "clean": tally.clean, "findings": tally.findings,
                "refused": tally.refused, "unreadable": tally.unreadable,
            },
        });
        let _ = writeln!(out, "{report}");
    } else {
        for (name, outcome) in &outcomes {
            human_line(name, outcome, out);
        }
        let _ = writeln!(
            out,
            "{}: {} clean, {} with findings, {} refused, {} unreadable",
            plural(tally.files, "file", "files"),
            tally.clean,
            tally.findings,
            tally.refused,
            tally.unreadable,
        );
    }
    exit_code(&tally)
}

/// Prints the written form, or says why there is none.
fn emit_written(written: Result<String, WriteError>, out: &mut String, err: &mut String) -> i32 {
    match written {
        Ok(text) => {
            out.push_str(&text);
            out.push('\n');
            EXIT_CLEAN
        }
        Err(error) => {
            let _ = writeln!(err, "openehr-json: {error}");
            EXIT_FINDINGS
        }
    }
}

/// `canonical` prints what [`write()`] makes of the document. It does not
/// validate and does not compare: that is `check`. A refused input exits 1, an
/// unreadable one 2.
fn run_canonical<R: Read>(
    file: &OsString,
    stdin: &mut R,
    out: &mut String,
    err: &mut String,
) -> i32 {
    let name = file.to_string_lossy();
    let bytes = match load(file, stdin) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = writeln!(err, "openehr-json: {name}: unreadable, {error}");
            return EXIT_USAGE;
        }
    };
    match text(bytes).and_then(|t| crate::read(&t)) {
        Ok(document) => emit_written(write(&document), out, err),
        Err(error) => {
            let _ = writeln!(err, "openehr-json: {name}: refused, {error}");
            EXIT_FINDINGS
        }
    }
}

/// Writes all of `text`; `false` if the stream refused it.
fn emit<W: Write>(stream: &mut W, text: &str) -> bool {
    stream
        .write_all(text.as_bytes())
        .and_then(|()| stream.flush())
        .is_ok()
}

/// Runs the command line and returns the exit status (`FC2`).
///
/// `args` are the arguments after the program name. Output is collected and
/// written once at the end; if either stream refuses it, the status is
/// [`EXIT_USAGE`], because a caller reading a truncated report must not be
/// told the inputs were clean.
pub fn run<I, O, E, R>(args: I, stdout: &mut O, stderr: &mut E, stdin: &mut R) -> i32
where
    I: IntoIterator<Item = OsString>,
    O: Write,
    E: Write,
    R: Read,
{
    let mut out = String::new();
    let mut err = String::new();
    let code = match parse_args(args) {
        Err(error) => {
            let _ = write!(err, "openehr-json: {error}\n\n{USAGE}");
            EXIT_USAGE
        }
        Ok(Command::Help) => {
            out.push_str(USAGE);
            EXIT_CLEAN
        }
        Ok(Command::Check { json, files }) => run_check(json, &files, stdin, &mut out),
        Ok(Command::Canonical { file }) => run_canonical(&file, stdin, &mut out, &mut err),
    };
    // `&`, not `&&`: stderr is written even when stdout failed.
    if emit(stdout, &out) & emit(stderr, &err) {
        code
    } else {
        EXIT_USAGE
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().map(OsString::from))
    }

    fn files(names: &[&str]) -> Vec<OsString> {
        names.iter().map(OsString::from).collect()
    }

    #[test]
    fn check_takes_json_anywhere_and_files_in_order() {
        assert_eq!(
            parse(&["check", "a", "--json", "b"]),
            Ok(Command::Check {
                json: true,
                files: files(&["a", "b"])
            })
        );
        assert_eq!(
            parse(&["check", "a"]),
            Ok(Command::Check {
                json: false,
                files: files(&["a"])
            })
        );
    }

    #[test]
    fn a_dash_is_standard_input_and_a_double_dash_ends_the_options() {
        assert_eq!(
            parse(&["check", "-", "--", "--json", "-x"]),
            Ok(Command::Check {
                json: false,
                files: files(&["-", "--json", "-x"])
            })
        );
        assert_eq!(
            parse(&["canonical", "--", "-"]),
            Ok(Command::Canonical {
                file: OsString::from("-")
            })
        );
    }

    #[test]
    fn canonical_takes_one_file_and_no_option() {
        assert_eq!(
            parse(&["canonical", "a"]),
            Ok(Command::Canonical {
                file: OsString::from("a")
            })
        );
        assert_eq!(parse(&["canonical"]), Err(UsageError::NotOneFile));
        assert_eq!(parse(&["canonical", "a", "b"]), Err(UsageError::NotOneFile));
        assert_eq!(
            parse(&["canonical", "--json", "a"]),
            Err(UsageError::UnknownOption("--json".to_owned(), "canonical"))
        );
    }

    #[test]
    fn usage_errors_are_named() {
        assert_eq!(parse(&[]), Err(UsageError::NoCommand));
        assert_eq!(
            parse(&["x"]),
            Err(UsageError::UnknownCommand("x".to_owned()))
        );
        assert_eq!(parse(&["check"]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["check", "--",]), Err(UsageError::NoFiles));
        assert_eq!(
            parse(&["check", "-j", "a"]),
            Err(UsageError::UnknownOption("-j".to_owned(), "check"))
        );
        for help in ["--help", "-h", "help"] {
            assert_eq!(parse(&[help, "ignored"]), Ok(Command::Help));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_name_that_is_not_utf8_is_kept_as_given() {
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(vec![b'a', 0xff]);
        let parsed = parse_args([OsString::from("check"), name.clone()]);
        assert_eq!(
            parsed,
            Ok(Command::Check {
                json: false,
                files: vec![name]
            })
        );
        let parsed = parse_args([OsString::from_vec(vec![0xff])]);
        assert_eq!(
            parsed,
            Err(UsageError::UnknownCommand("\u{fffd}".to_owned()))
        );
    }

    #[test]
    fn a_write_error_prints_nothing_and_exits_one() {
        let error = serde_json::to_value(std::collections::BTreeMap::from([((1, 2), 3)]))
            .map_err(WriteError::from)
            .unwrap_err();
        let (mut out, mut err) = (String::new(), String::new());
        assert_eq!(emit_written(Err(error), &mut out, &mut err), EXIT_FINDINGS);
        assert_eq!(out, "");
        assert!(
            err.starts_with("openehr-json: the document could not be written: "),
            "{err}"
        );
    }

    #[test]
    fn plurals_and_class_names() {
        assert_eq!(plural(0, "loss", "losses"), "0 losses");
        assert_eq!(plural(1, "loss", "losses"), "1 loss");
        assert_eq!(plural(2, "loss", "losses"), "2 losses");
        assert_eq!(class_of("EHR", None), "EHR");
        assert_eq!(
            class_of("ORIGINAL_VERSION", Some("FOLDER")),
            "ORIGINAL_VERSION of FOLDER"
        );
    }

    #[test]
    fn the_exit_status_ranks_unreadable_over_findings_over_clean() {
        let t = |files, clean, unreadable| Tally {
            files,
            clean,
            findings: 0,
            refused: 0,
            unreadable,
        };
        assert_eq!(exit_code(&t(2, 2, 0)), EXIT_CLEAN);
        assert_eq!(exit_code(&t(2, 1, 0)), EXIT_FINDINGS);
        assert_eq!(exit_code(&t(2, 1, 1)), EXIT_USAGE);
    }
}
