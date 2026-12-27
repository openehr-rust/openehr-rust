//! The `openehr-aql` command line (`FC2`, `FC3`).
//!
//! It lives in the library, behind injected readers and writers, so the
//! tests that measure coverage reach all of it; `src/main.rs` is one call
//! to [`run`].
//!
//! ```text
//! openehr-aql check [--json] FILE...
//! openehr-aql fmt [--json] FILE
//! openehr-aql inspect [--json] FILE
//! openehr-aql bind [--json] FILE --param NAME=JSON...
//! ```
//!
//! `FILE` may be `-`, standard input, once.
//!
//! # Exit status (`FC2`)
//!
//! - **0** every input was read and is clean;
//! - **1** an input was read and refused: it does not parse, `check` refused
//!   it, or binding refused it;
//! - **2** a usage error, or an input that could not be read. An unreadable
//!   input outranks a refused one, so a script never reads "the data is
//!   wrong" when part of the data was never seen. Failing to write the
//!   report is also 2: the command could not do what it was asked.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::PathBuf;

use openehr::aql::{AqlQuery, Literal};
use serde_json::json;

use crate::{analyse, bind, format, literal_from_json};

/// Every input was read and is clean.
pub const EXIT_CLEAN: i32 = 0;
/// An input was read and refused, or has findings.
pub const EXIT_FINDINGS: i32 = 1;
/// A usage error, or an input that could not be read.
pub const EXIT_USAGE: i32 = 2;

/// The usage text, printed by `--help` and after a usage error.
pub const USAGE: &str = "\
usage: openehr-aql check [--json] FILE...
       openehr-aql fmt [--json] FILE
       openehr-aql inspect [--json] FILE
       openehr-aql bind [--json] FILE --param NAME=JSON...
       openehr-aql --help | --version

  check    parse and check each query; one verdict per file
  fmt      print the canonical form of a query
  inspect  print what a query touches: classes, archetypes, parameters, paths
  bind     substitute parameters in the query's tree and print the result;
           each JSON value must be a string, number, or boolean

FILE may be - for standard input.
Exit status: 0 clean, 1 refused, 2 usage error or unreadable input.
";

/// Where a query is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Standard input, written `-`.
    Stdin,
    /// A file.
    File(PathBuf),
}

impl Input {
    /// The name a report gives this input: `-` or the path as written.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Stdin => "-".to_owned(),
            Self::File(path) => path.display().to_string(),
        }
    }
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `--help`, `-h` or `help`.
    Help,
    /// `--version` or `-V`.
    Version,
    /// `check [--json] FILE...`
    Check {
        /// The queries to check, in the order given.
        inputs: Vec<Input>,
        /// `--json` was given.
        json: bool,
    },
    /// `fmt [--json] FILE`
    Fmt {
        /// The query to format.
        input: Input,
        /// `--json` was given.
        json: bool,
    },
    /// `inspect [--json] FILE`
    Inspect {
        /// The query to inspect.
        input: Input,
        /// `--json` was given.
        json: bool,
    },
    /// `bind [--json] FILE --param NAME=JSON...`
    Bind {
        /// The query to bind.
        input: Input,
        /// Each `--param`, already converted to a literal.
        params: BTreeMap<String, Literal>,
        /// `--json` was given.
        json: bool,
    },
}

/// Parses the arguments after the program name.
///
/// Hand-written rather than a dependency: four subcommands and two options do
/// not need one, and every crate here keeps its tree small.
///
/// # Errors
///
/// Returns the usage error's message: no or an unknown subcommand, an unknown
/// option, the wrong number of files, `-` given twice (standard input can be
/// read once), and a `--param` that is missing, not `NAME=JSON`, not JSON,
/// not a literal ([`literal_from_json`]), or repeated.
pub fn parse_args(args: &[String]) -> Result<Command, String> {
    parse_os(args)
}

fn parse_os<S: AsRef<OsStr>>(args: &[S]) -> Result<Command, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("no command given".to_owned());
    };
    let sub = sub.as_ref().to_str().ok_or("command must be Unicode")?;
    match sub {
        "--help" | "-h" | "help" => return Ok(Command::Help),
        "--version" | "-V" => return Ok(Command::Version),
        "check" | "fmt" | "inspect" | "bind" => {}
        other => return Err(format!("unknown command `{other}`")),
    }
    let mut json = false;
    let mut files: Vec<Input> = Vec::new();
    let mut params: BTreeMap<String, Literal> = BTreeMap::new();
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let arg = arg.as_ref();
        let Some(word) = arg.to_str() else {
            files.push(Input::File(PathBuf::from(arg)));
            continue;
        };
        match word {
            "--json" => json = true,
            "--param" if sub == "bind" => {
                let Some(binding) = rest.next() else {
                    return Err("`--param` needs NAME=JSON".to_owned());
                };
                let binding = binding.as_ref().to_str().ok_or("binding must be Unicode")?;
                let (name, value) = parse_param(binding)?;
                if params.insert(name.clone(), value).is_some() {
                    return Err(format!("`--param {name}` given twice"));
                }
            }
            "-" => {
                if files.contains(&Input::Stdin) {
                    return Err("`-` given twice: standard input can be read once".to_owned());
                }
                files.push(Input::Stdin);
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown option `{option}` for `{sub}`"));
            }
            path => files.push(Input::File(PathBuf::from(path))),
        }
    }
    if sub == "check" {
        if files.is_empty() {
            return Err("`check` needs at least one FILE".to_owned());
        }
        return Ok(Command::Check {
            inputs: files,
            json,
        });
    }
    let mut files = files.into_iter();
    let (Some(input), None) = (files.next(), files.next()) else {
        return Err(format!("`{sub}` needs exactly one FILE"));
    };
    Ok(match sub {
        "fmt" => Command::Fmt { input, json },
        "inspect" => Command::Inspect { input, json },
        _ => Command::Bind {
            input,
            params,
            json,
        },
    })
}

/// Reads one `NAME=JSON` binding.
fn parse_param(binding: &str) -> Result<(String, Literal), String> {
    let Some((name, text)) = binding.split_once('=') else {
        return Err(format!("`--param {binding}` is not NAME=JSON"));
    };
    if name.is_empty() {
        return Err(format!("`--param {binding}` has no NAME"));
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        format!("`--param {name}`: the value is not JSON ({e}); a string needs quotes, as in {name}='\"text\"'")
    })?;
    let literal = literal_from_json(&value).map_err(|e| format!("`--param {name}`: {e}"))?;
    Ok((name.to_owned(), literal))
}

/// Runs the command line `args` (without the program name) and returns the
/// exit status. Nothing here panics or exits: `main` passes the status on.
pub fn run<I>(args: I, stdin: &mut dyn Read, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let outcome = match parse_os(&args) {
        Ok(command) => execute(&command, stdin),
        Err(message) => Outcome {
            code: EXIT_USAGE,
            out: String::new(),
            err: format!("openehr-aql: {message}\n{USAGE}"),
        },
    };
    // Written whole, at the end: a report that could not be written is not a
    // report, and the status says so rather than claiming the inputs' verdict.
    let written = stdout
        .write_all(outcome.out.as_bytes())
        .and_then(|()| stdout.flush())
        .and_then(|()| stderr.write_all(outcome.err.as_bytes()));
    match written {
        Ok(()) => outcome.code,
        Err(_) => EXIT_USAGE,
    }
}

/// What a command produced: its status and the text for each stream.
struct Outcome {
    code: i32,
    out: String,
    err: String,
}

impl Outcome {
    fn clean(out: String) -> Self {
        Self {
            code: EXIT_CLEAN,
            out,
            err: String::new(),
        }
    }

    /// A failure: under `--json` the report goes to standard output, so a
    /// consumer reads one document; otherwise the message goes to standard
    /// error, so standard output holds only a usable result.
    fn failure(code: i32, json: bool, report: &serde_json::Value, message: String) -> Self {
        if json {
            Self {
                code,
                out: json_line(report),
                err: String::new(),
            }
        } else {
            Self {
                code,
                out: String::new(),
                err: message,
            }
        }
    }
}

fn json_line(value: &serde_json::Value) -> String {
    format!("{value:#}\n")
}

/// Reads one input whole. An error is the input's verdict, never a skip
/// (`FC3`).
fn read_input(input: &Input, stdin: &mut dyn Read) -> Result<String, String> {
    let mut text = String::new();
    let read = match input {
        Input::Stdin => stdin.read_to_string(&mut text).map(|_| ()),
        Input::File(path) => std::fs::read_to_string(path).map(|t| text = t),
    };
    read.map(|()| text).map_err(|e| e.to_string())
}

fn execute(command: &Command, stdin: &mut dyn Read) -> Outcome {
    match command {
        Command::Help => Outcome::clean(USAGE.to_owned()),
        Command::Version => Outcome::clean(format!("openehr-aql {}\n", env!("CARGO_PKG_VERSION"))),
        Command::Check { inputs, json } => check(inputs, *json, stdin),
        Command::Fmt { input, json } => single(input, *json, stdin, |text| {
            format(text)
                .map(|canonical| {
                    (
                        field("canonical", json!(canonical)),
                        format!("{canonical}\n"),
                    )
                })
                .map_err(|e| (Fields::new(), e.to_string()))
        }),
        Command::Inspect { input, json } => single(input, *json, stdin, |text| {
            analyse(text)
                .map(|a| (field("analysis", json!(a)), human_analysis(&a)))
                .map_err(|e| (Fields::new(), e.to_string()))
        }),
        Command::Bind {
            input,
            params,
            json,
        } => single(input, *json, stdin, |text| {
            let query: AqlQuery = text.parse().map_err(|e| (Fields::new(), format!("{e}")))?;
            query.check().map_err(|e| (Fields::new(), e.to_string()))?;
            bind(&query, params)
                .map(|bound| {
                    (
                        field("query", json!(bound.to_string())),
                        format!("{bound}\n"),
                    )
                })
                .map_err(|e| {
                    let mut lists = field("unbound", json!(e.unbound));
                    lists.insert("unused".to_owned(), json!(e.unused));
                    lists.insert("not_finite".to_owned(), json!(e.not_finite));
                    (lists, e.to_string())
                })
        }),
    }
}

/// The verdict on one input, as `check` reports it.
enum Verdict {
    Clean,
    Refused(String),
    Unreadable(String),
}

/// `check`: every input gets a verdict, in the order given (`FC3`).
fn check(inputs: &[Input], json: bool, stdin: &mut dyn Read) -> Outcome {
    let mut code = EXIT_CLEAN;
    let mut human: Vec<String> = Vec::new();
    let mut reports = Vec::new();
    for input in inputs {
        let verdict = match read_input(input, stdin) {
            Err(e) => Verdict::Unreadable(e),
            Ok(text) => match analyse(&text) {
                Ok(_) => Verdict::Clean,
                Err(e) => Verdict::Refused(e.to_string()),
            },
        };
        let name = input.name();
        let (label, error, severity) = match verdict {
            Verdict::Clean => ("clean", None, EXIT_CLEAN),
            Verdict::Refused(e) => ("refused", Some(e), EXIT_FINDINGS),
            Verdict::Unreadable(e) => ("unreadable", Some(e), EXIT_USAGE),
        };
        code = code.max(severity);
        human.push(match &error {
            Some(e) => format!("{name}: {label}: {e}\n"),
            None => format!("{name}: {label}\n"),
        });
        reports.push(json!({ "input": name, "verdict": label, "error": error }));
    }
    let out = if json {
        json_line(&json!({ "inputs": reports }))
    } else {
        human.concat()
    };
    Outcome {
        code,
        out,
        err: String::new(),
    }
}

/// A one-input command: read it, run `job`, and report. `job` returns the
/// JSON fields and the human text of a success, or the JSON fields and the
/// message of a refusal.
fn single(
    input: &Input,
    json: bool,
    stdin: &mut dyn Read,
    job: impl FnOnce(&str) -> Result<(Fields, String), (Fields, String)>,
) -> Outcome {
    let name = input.name();
    let text = match read_input(input, stdin) {
        Ok(text) => text,
        Err(e) => {
            let report = report(&name, "unreadable", Some(e.clone()), Fields::new());
            return Outcome::failure(
                EXIT_USAGE,
                json,
                &report,
                format!("{name}: unreadable: {e}\n"),
            );
        }
    };
    match job(&text) {
        Ok((fields, human)) => {
            if json {
                Outcome::clean(json_line(&report(&name, "clean", None, fields)))
            } else {
                Outcome::clean(human)
            }
        }
        Err((fields, message)) => {
            let report = report(&name, "refused", Some(message.clone()), fields);
            Outcome::failure(
                EXIT_FINDINGS,
                json,
                &report,
                format!("{name}: refused: {message}\n"),
            )
        }
    }
}

/// The members a command adds to its JSON report.
type Fields = serde_json::Map<String, serde_json::Value>;

fn field(key: &str, value: serde_json::Value) -> Fields {
    Fields::from_iter([(key.to_owned(), value)])
}

/// One input's JSON report: its name, its verdict, the error of a verdict
/// that is not clean, and what the command adds.
fn report(name: &str, verdict: &str, error: Option<String>, fields: Fields) -> serde_json::Value {
    let mut report = field("input", json!(name));
    report.insert("verdict".to_owned(), json!(verdict));
    if let Some(error) = error {
        report.insert("error".to_owned(), json!(error));
    }
    report.extend(fields);
    serde_json::Value::Object(report)
}

/// The human form of an [`crate::Analysis`].
fn human_analysis(a: &crate::Analysis) -> String {
    let count = |n: Option<u64>| n.map_or_else(|| "none".to_owned(), |n| n.to_string());
    let mut lines = vec![
        format!("canonical: {}", a.canonical),
        format!("distinct: {}", if a.distinct { "yes" } else { "no" }),
        format!("top: {}", count(a.top)),
        format!("limit: {}", count(a.limit)),
        format!("offset: {}", count(a.offset)),
        "from:".to_owned(),
    ];
    for class in &a.from {
        let mut words = vec![class.rm_type.clone()];
        words.extend(class.alias.clone());
        if let Some(id) = &class.archetype_id {
            words.push(format!("archetype {id}"));
        }
        if let Some(condition) = &class.condition {
            words.push(format!("where {condition}"));
        }
        if let Some(versions) = &class.versions {
            words.push(format!("versions {versions}"));
        }
        lines.push(format!("  {}", words.join(" ")));
    }
    lines.push(if a.archetype_ids.is_empty() {
        "archetypes: none".to_owned()
    } else {
        format!("archetypes: {}", a.archetype_ids.join(", "))
    });
    lines.push(if a.parameters.is_empty() {
        "parameters: none".to_owned()
    } else {
        let names: Vec<String> = a.parameters.iter().map(|p| format!("${p}")).collect();
        format!("parameters: {}", names.join(", "))
    });
    lines.push("paths:".to_owned());
    for group in &a.paths {
        let paths = if group.paths.is_empty() {
            "none".to_owned()
        } else {
            group.paths.join(", ")
        };
        lines.push(format!("  {}: {paths}", group.alias));
    }
    lines.push(String::new());
    lines.join("\n")
}
