//! The `openehr-archetype` command:
//! `check [--build] [--json] [--tsv FILE] PATH...`.
//!
//! Everything the binary does is [`run`], which takes its arguments and its
//! two output streams as parameters, so tests drive the whole command without
//! a process; `src/main.rs` only connects it to the real ones.
//!
//! Arguments are parsed by hand ([`parse_args`]) rather than with a
//! command-line library: one command and three options do not justify a
//! dependency tree.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

use openehr::am::ArchetypeHrid;

use crate::check::{Summary, Totals, Verdict, build_paths, check_paths};
use crate::read::{Dialect, ReadError};

/// The usage text, printed for `--help` and after a usage error.
pub const USAGE: &str = "\
usage: openehr-archetype check [--build] [--json] [--tsv FILE] PATH...

Reads every file named, and every .adls and .adl file under every directory
named, and gives each a verdict: parsed, refused (by name, by an openehr
reader), failed, or unreadable.

  --build     go on to build an archetype from each ADL 2 file: read its
              language and terminology too, check them against the
              definition, and say which sections were not read and
              why any description or annotations were refused
  --json      write the verdicts as JSON instead of text
  --tsv FILE  also write one tab-separated row per file to FILE
  -h, --help  print this text

exit status: 0 every file parsed (or, with --build, was built); 1 a file was refused or failed;
2 a usage error, or a path or file that could not be read
";

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `--help`, `-h`, or `help`.
    Help,
    /// `check`, with its options.
    Check(CheckArgs),
}

/// `check`'s options and paths.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckArgs {
    /// `--build`.
    pub build: bool,
    /// `--json`.
    pub json: bool,
    /// `--tsv FILE`.
    pub tsv: Option<PathBuf>,
    /// The paths, in the order given.
    pub paths: Vec<PathBuf>,
}

/// A command line that could not be understood (exit 2, `FC2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl core::fmt::Display for UsageError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

fn usage(message: impl Into<String>) -> UsageError {
    UsageError(message.into())
}

/// Parses the arguments after the program name.
///
/// Options may come before or among the paths; `--` ends them, so a path
/// that starts with `-` can still be named. A lone `-` is a path, not an
/// option. Paths are kept as the platform gives them, so a name that is not
/// UTF-8 is still checked.
///
/// # Errors
///
/// [`UsageError`] for no command, an unknown command or option, `--tsv`
/// without its file, an option given twice, or no path.
///
/// # Examples
///
/// ```
/// use openehr_archetype::cli::{Command, parse_args};
///
/// let Ok(Command::Check(args)) = parse_args(["check", "--json", "a.adls"].map(Into::into)) else {
///     panic!("a valid command line");
/// };
/// assert!(args.json);
/// assert!(parse_args(["check"].map(Into::into)).is_err());
/// ```
pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let command = args.next().ok_or_else(|| usage("no command given"))?;
    match command.to_str() {
        Some("check") => {}
        Some("help" | "-h" | "--help") => return Ok(Command::Help),
        _ => {
            return Err(usage(format!(
                "unknown command `{}`",
                command.to_string_lossy()
            )));
        }
    }
    let mut check = CheckArgs::default();
    let mut options_ended = false;
    while let Some(arg) = args.next() {
        if options_ended {
            check.paths.push(arg.into());
            continue;
        }
        match arg.to_str() {
            Some("--") => options_ended = true,
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--build") => {
                if check.build {
                    return Err(usage("`--build` given twice"));
                }
                check.build = true;
            }
            Some("--json") => {
                if check.json {
                    return Err(usage("`--json` given twice"));
                }
                check.json = true;
            }
            Some("--tsv") => {
                let file = args.next().ok_or_else(|| usage("`--tsv` needs a FILE"))?;
                if check.tsv.replace(file.into()).is_some() {
                    return Err(usage("`--tsv` given twice"));
                }
            }
            Some(option) if option.starts_with('-') && option != "-" => {
                return Err(usage(format!("unknown option `{option}`")));
            }
            _ => check.paths.push(arg.into()),
        }
    }
    if check.paths.is_empty() {
        return Err(usage("no PATH given"));
    }
    Ok(Command::Check(check))
}

/// The exit status for a summary (`FC2`): 2 when anything was unreadable,
/// since then the check did not do what it was asked; 1 when any file was
/// refused or failed; 0 only when every file parsed or was built.
#[must_use]
pub const fn exit_code(totals: &Totals) -> i32 {
    if totals.unreadable > 0 {
        2
    } else if totals.refused > 0 || totals.failed > 0 {
        1
    } else {
        0
    }
}

/// One line of a free-text field, safe for a TSV cell or a text line: tabs
/// and line breaks become spaces. The text is otherwise unchanged.
fn one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// The fields every output shares, per file: verdict, dialect, stage,
/// offset, position, and detail (the archetype id, or the reason).
struct Row {
    dialect: Option<&'static str>,
    stage: Option<&'static str>,
    offset: Option<usize>,
    line: Option<usize>,
    column: Option<usize>,
    detail: String,
}

/// A built archetype on one line: its id, then what a reader must not assume.
fn built(
    archetype_id: &ArchetypeHrid,
    undefined: &[String],
    metadata_errors: [Option<&ReadError>; 2],
    unread: &[&str],
) -> String {
    let mut detail = archetype_id.to_string();
    if !undefined.is_empty() {
        detail = format!("{detail}; undefined here: {}", undefined.join(" "));
    }
    for error in metadata_errors.into_iter().flatten() {
        detail = format!("{detail}; refused {error}");
    }
    if !unread.is_empty() {
        detail = format!("{detail}; not read: {}", unread.join(" "));
    }
    detail
}

fn row(verdict: &Verdict) -> Row {
    match verdict {
        Verdict::Built {
            archetype_id,
            undefined_codes,
            description_refused,
            annotations_refused,
            unread,
        } => Row {
            dialect: Some(Dialect::Adl2.as_str()),
            stage: None,
            offset: None,
            line: None,
            column: None,
            detail: built(
                archetype_id,
                undefined_codes,
                [description_refused.as_ref(), annotations_refused.as_ref()],
                unread,
            ),
        },
        Verdict::Parsed {
            dialect,
            archetype_id,
        } => Row {
            dialect: Some(dialect.as_str()),
            stage: None,
            offset: None,
            line: None,
            column: None,
            detail: archetype_id.to_string(),
        },
        Verdict::Refused { error, position } => Row {
            dialect: Some(error.dialect().as_str()),
            stage: Some(error.stage().as_str()),
            offset: error.offset(),
            line: position.map(|p| p.line),
            column: position.map(|p| p.column),
            // An archetype-wide refusal has no position, so the code that broke
            // the rule is the only way to find it.
            detail: match error {
                ReadError::Archetype(error) => error.to_string(),
                _ => error.reason().to_owned(),
            },
        },
        Verdict::Failed { stage, reason } => Row {
            dialect: None,
            stage: Some(stage.as_str()),
            offset: None,
            line: None,
            column: None,
            detail: reason.clone(),
        },
        Verdict::Unreadable { reason } => Row {
            dialect: None,
            stage: None,
            offset: None,
            line: None,
            column: None,
            detail: reason.clone(),
        },
    }
}

/// The text report: one line per file, then the totals.
///
/// # Errors
///
/// Any error writing to `out`.
pub fn write_text(summary: &Summary, out: &mut dyn Write) -> io::Result<()> {
    for file in &summary.files {
        let r = row(&file.verdict);
        let mut place = file.path.display().to_string();
        if let (Some(line), Some(column)) = (r.line, r.column) {
            place = format!("{place}:{line}:{column}");
        }
        let kind = file.verdict.kind().as_str();
        let detail = one_line(&r.detail);
        match (r.stage, r.dialect) {
            (Some(stage), Some(dialect)) => {
                writeln!(out, "{kind:<10}  {place}  {stage} ({dialect}): {detail}")?;
            }
            (Some(stage), None) => writeln!(out, "{kind:<10}  {place}  {stage}: {detail}")?,
            (None, Some(dialect)) => writeln!(out, "{kind:<10}  {place}  {detail} ({dialect})")?,
            (None, None) => writeln!(out, "{kind:<10}  {place}  {detail}")?,
        }
    }
    let t = summary.totals();
    writeln!(
        out,
        "\n{} {}: {} parsed, {} built, {} refused by name, {} failed, {} unreadable",
        t.files,
        if t.files == 1 { "file" } else { "files" },
        t.parsed,
        t.built,
        t.refused,
        t.failed,
        t.unreadable
    )
}

/// The JSON report (`FC3`): `{"files": [...], "totals": {...}}`, files in
/// the summary's sorted order. Paths that are not UTF-8 are written lossily.
#[must_use]
pub fn to_json(summary: &Summary) -> Value {
    let files: Vec<Value> = summary
        .files
        .iter()
        .map(|file| {
            let r = row(&file.verdict);
            json!({
                "path": file.path.to_string_lossy(),
                "verdict": file.verdict.kind().as_str(),
                "dialect": r.dialect,
                "stage": r.stage,
                "offset": r.offset,
                "line": r.line,
                "column": r.column,
                "detail": r.detail,
            })
        })
        .collect();
    let t = summary.totals();
    json!({
        "files": files,
        "totals": {
            "files": t.files,
            "parsed": t.parsed,
            "built": t.built,
            "refused": t.refused,
            "failed": t.failed,
            "unreadable": t.unreadable,
        },
    })
}

/// The TSV report: a header row, then one row per file with the same fields
/// as the JSON. An absent field is an empty cell.
///
/// # Errors
///
/// Any error writing to `out`.
pub fn write_tsv(summary: &Summary, out: &mut dyn Write) -> io::Result<()> {
    fn cell<T: ToString>(value: Option<T>) -> String {
        value.map_or_else(String::new, |v| v.to_string())
    }
    writeln!(
        out,
        "path\tverdict\tdialect\tstage\toffset\tline\tcolumn\tdetail"
    )?;
    for file in &summary.files {
        let r = row(&file.verdict);
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            one_line(&file.path.display().to_string()),
            file.verdict.kind().as_str(),
            cell(r.dialect),
            cell(r.stage),
            cell(r.offset),
            cell(r.line),
            cell(r.column),
            one_line(&r.detail),
        )?;
    }
    Ok(())
}

fn write_tsv_file(summary: &Summary, path: &std::path::Path) -> io::Result<()> {
    let mut file = io::BufWriter::new(File::create(path)?);
    write_tsv(summary, &mut file)?;
    file.flush()
}

/// Runs the command line `args` (without the program name), writing the
/// report to `out` and diagnostics to `err`, and returns the exit status
/// (`FC2`): 0 clean, 1 a file refused or failed, 2 a usage error, an
/// unreadable path, or output that could not be written.
///
/// # Examples
///
/// ```
/// let (mut out, mut err) = (Vec::new(), Vec::new());
/// let status = openehr_archetype::cli::run(["check".into()], &mut out, &mut err);
/// assert_eq!(status, 2);
/// assert!(String::from_utf8(err).unwrap().contains("no PATH given"));
/// ```
pub fn run<I: IntoIterator<Item = OsString>>(
    args: I,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let check = match parse_args(args) {
        Ok(Command::Help) => return finish(out.write_all(USAGE.as_bytes()), 0, out, err),
        Ok(Command::Check(check)) => check,
        Err(error) => {
            // Nothing more can be reported if stderr itself fails; the status
            // still says what happened.
            let _ = write!(err, "openehr-archetype: {error}\n\n{USAGE}");
            return 2;
        }
    };
    let summary = if check.build {
        build_paths(&check.paths)
    } else {
        check_paths(&check.paths)
    };
    if let Some(path) = &check.tsv
        && let Err(error) = write_tsv_file(&summary, path)
    {
        let _ = writeln!(
            err,
            "openehr-archetype: cannot write {}: {error}",
            path.display()
        );
        return 2;
    }
    let written = if check.json {
        writeln!(out, "{:#}", to_json(&summary))
    } else {
        write_text(&summary, out)
    };
    finish(written, exit_code(&summary.totals()), out, err)
}

/// The status `code`, unless writing or flushing the report failed: then 2,
/// because a report that did not arrive cannot be read as clean (`FC3`). The
/// flush is here because `std::process::exit` does not flush `stdout`.
fn finish(written: io::Result<()>, code: i32, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match written.and_then(|()| out.flush()) {
        Ok(()) => code,
        Err(error) => {
            let _ = writeln!(err, "openehr-archetype: cannot write the report: {error}");
            2
        }
    }
}
