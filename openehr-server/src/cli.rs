//! The command line, parsed by hand (no `clap`: the dependency tree stays the
//! service's own) and run against injected writers, so that every branch is
//! reached by a test and `main` is a few lines.
//!
//! # The boundary with Axa's command line
//!
//! Axa's `Cli` already owns `start`, `task`, `db`, `check` and `health`,
//! and `openehr-axa`'s `main` hands it to [`openehr_axa::app::run`]. This
//! crate does not reimplement any of them (`FC7`):
//!
//! - `serve`, or no subcommand: the service, as `openehr-axa start` runs it,
//!   with no options. Options to `start` (`--port`, `--binding`, …) are
//!   Axa's, so `openehr-server start --port 9000` is the way to give them,
//!   parsed by Axa.
//! - `check`: this crate's preflight ([`crate::preflight_os`]). It replaces
//!   Axa's `check` in this binary because it contains Axa's report as one of
//!   its items.
//! - `help`, `--help`, `--version`: this binary's own.
//! - anything else: delegated, unread, to [`axa::cli::parse`], which reads
//!   the process's own arguments, refuses a command that destroys data, and
//!   answers a bad argument with `clap`'s usage error and exit `2`.

use std::ffi::OsString;
use std::io::Write;

use axa::cli::{Cli, Command};

/// The usage text, for `help` and after a usage error.
pub const USAGE: &str = "\
usage: openehr-server [serve]
       openehr-server check [--json] [-e|--environment NAME]
       openehr-server start|task|health|db ...   (Axa's commands; see `start --help`)
       openehr-server help | --version

serve   run the openEHR HTTP service (openehr-axa), as `openehr-axa start` does
check   read every setting the service reads at boot and report every problem;
        exit 0 when clean, 1 with findings, 2 on a usage error
";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// Run the service.
    Serve,
    /// Run the preflight.
    Check {
        /// `--json`: machine-readable output (`FC3`).
        json: bool,
        /// `--environment`: overrides `APP_ENV`, as Axa's flag does.
        environment: Option<String>,
    },
    /// Print [`USAGE`].
    Help,
    /// Print the version.
    Version,
    /// Hand the command line to Axa's parser.
    Delegate,
}

/// What `main` does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Exit with this status: the command was answered here.
    Exit(u8),
    /// Run the service with [`serve_cli`].
    Serve,
    /// Run the service with [`axa::cli::parse`]'s reading of the arguments.
    Delegate,
}

/// Reads the arguments after the program name.
///
/// # Errors
///
/// A usage message: an argument that is not Unicode, `serve` given an
/// argument, or an option `check` does not take.
///
/// # Examples
///
/// ```
/// use openehr_server::cli::{Invocation, parse};
///
/// assert_eq!(parse(&[]), Ok(Invocation::Serve));
/// assert_eq!(
///     parse(&["check".into(), "--json".into()]),
///     Ok(Invocation::Check { json: true, environment: None })
/// );
/// assert!(parse(&["check".into(), "--jsn".into()]).is_err());
/// ```
pub fn parse(args: &[OsString]) -> Result<Invocation, String> {
    let mut words = Vec::with_capacity(args.len());
    for arg in args {
        words.push(
            arg.to_str()
                .ok_or_else(|| format!("{} is not valid Unicode", arg.display()))?,
        );
    }
    // Axa's global environment flag may precede the command. Route both
    // orders through the same check parser without touching delegated tasks.
    match words.as_slice() {
        ["-e" | "--environment", _, "check", ..] => words[..3].rotate_right(1),
        [flag, "check", ..]
            if flag.starts_with("--environment=") || (flag.starts_with("-e") && flag.len() > 2) =>
        {
            words.swap(0, 1);
        }
        _ => {}
    }
    let mut words = words.into_iter();
    match words.next() {
        None => Ok(Invocation::Serve),
        Some("serve") => match words.next() {
            None => Ok(Invocation::Serve),
            Some(extra) => Err(format!(
                "serve takes no arguments, and got {extra}; give start's options to \
                 `openehr-server start`, which Axa parses"
            )),
        },
        Some("check") => check(words),
        Some("help" | "-h" | "--help") => Ok(Invocation::Help),
        Some("-V" | "--version") => Ok(Invocation::Version),
        Some(_) => Ok(Invocation::Delegate),
    }
}

fn check<'a>(mut words: impl Iterator<Item = &'a str>) -> Result<Invocation, String> {
    let mut json = false;
    let mut environment = None;
    while let Some(word) = words.next() {
        match word {
            "--json" => json = true,
            "-h" | "--help" => return Ok(Invocation::Help),
            "-e" | "--environment" => {
                let value = words
                    .next()
                    .ok_or_else(|| format!("{word} needs an environment name"))?;
                environment = Some(value.to_owned());
            }
            other => match other
                .strip_prefix("--environment=")
                .or_else(|| other.strip_prefix("-e="))
                .or_else(|| other.strip_prefix("-e"))
            {
                Some(value) => environment = Some(value.to_owned()),
                None => return Err(format!("check does not take {other}")),
            },
        }
    }
    Ok(Invocation::Check { json, environment })
}

/// The command `serve` runs: Axa's `start` with no options, which is what
/// `openehr-axa start` parses to.
///
/// Built directly rather than by parsing a rewritten command line, so that
/// `serve` needs no parser of Axa's other than the one `Delegate` uses on
/// the real arguments.
#[must_use]
pub const fn serve_cli() -> Cli {
    Cli {
        command: Command::Start {
            worker: false,
            all: false,
            binding: None,
            port: None,
        },
        environment: None,
    }
}

/// Answers the command line, or says what `main` should run.
///
/// `lookup` is the environment: `main` passes [`std::env::var_os`], and a
/// test passes a function, so no test sets a process variable.
#[must_use]
pub fn run(
    args: &[OsString],
    lookup: &dyn Fn(&str) -> Option<OsString>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Next {
    match parse(args) {
        Err(message) => {
            // Nothing else can be said if stderr is gone; the status still
            // carries the usage error (`FC2`).
            let _ = write!(err, "openehr-server: {message}\n\n{USAGE}");
            Next::Exit(2)
        }
        Ok(Invocation::Help) => answered(out, USAGE, 0),
        Ok(Invocation::Version) => answered(
            out,
            &format!("openehr-server {}\n", env!("CARGO_PKG_VERSION")),
            0,
        ),
        Ok(Invocation::Serve) => Next::Serve,
        Ok(Invocation::Delegate) => Next::Delegate,
        Ok(Invocation::Check { json, environment }) => {
            let report = crate::preflight_os(|name| match (&environment, name) {
                (Some(chosen), "APP_ENV") => Some(OsString::from(chosen)),
                _ => lookup(name),
            });
            let rendered = if json {
                render_json(&report)
            } else {
                Ok(report.to_text())
            };
            check_answer(&report, rendered, out, err)
        }
    }
}

/// The answer to `check`: the rendered report and the report's status, or
/// `2` if the report could not be rendered — a report nobody received must
/// not exit `0` (`FC3`).
///
/// Apart from [`run`] so that the second arm is reached by a test: a report
/// of strings and counts always serializes, so no input reaches it.
fn check_answer(
    report: &crate::Report,
    rendered: serde_json::Result<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Next {
    match rendered {
        Ok(text) => answered(out, &text, u8::from(!report.is_clean())),
        Err(error) => {
            let _ = writeln!(
                err,
                "openehr-server: the report could not be written as JSON: {error}"
            );
            Next::Exit(2)
        }
    }
}

/// The report as pretty JSON and a newline: what `check --json` prints.
///
/// # Errors
///
/// The serializer's message. None is expected: every field is a string, a
/// count, a flag or a unit enum.
pub fn render_json(report: &crate::Report) -> serde_json::Result<String> {
    serde_json::to_string_pretty(report).map(|json| json + "\n")
}

/// Writes `text` and exits with `status`, or with `2` if it could not be
/// written: a report nobody received must not exit `0` (`FC3`).
fn answered(out: &mut dyn Write, text: &str, status: u8) -> Next {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => Next::Exit(status),
        Err(_) => Next::Exit(2),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{Invocation, Next, check_answer, parse};

    #[test]
    fn a_report_that_cannot_be_rendered_exits_2_and_says_why() {
        let report = crate::Report::new(Vec::new());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let broken = serde_json::from_str::<u8>("x").expect_err("not JSON");
        let next = check_answer(&report, Err(broken), &mut out, &mut err);
        assert_eq!(next, Next::Exit(2));
        assert_eq!(out, b"");
        let err = String::from_utf8(err).expect("utf-8");
        assert!(
            err.starts_with("openehr-server: the report could not be written as JSON: "),
            "{err}"
        );
    }
    use std::ffi::OsString;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_subcommand_and_serve_alone_serve() {
        assert_eq!(parse(&args(&[])), Ok(Invocation::Serve));
        assert_eq!(parse(&args(&["serve"])), Ok(Invocation::Serve));
        let error = parse(&args(&["serve", "--port", "1"])).expect_err("serve takes nothing");
        assert!(error.contains("openehr-server start"), "{error}");
    }

    #[test]
    fn check_takes_json_and_an_environment_in_every_spelling() {
        let check = |json, environment: Option<&str>| Invocation::Check {
            json,
            environment: environment.map(ToOwned::to_owned),
        };
        assert_eq!(parse(&args(&["check"])), Ok(check(false, None)));
        assert_eq!(parse(&args(&["check", "--json"])), Ok(check(true, None)));
        for spelling in [
            &["check", "-e", "test"][..],
            &["check", "--environment", "test"],
            &["check", "--environment=test"],
            &["-e", "test", "check"],
            &["--environment", "test", "check"],
            &["--environment=test", "check"],
            &["-etest", "check"],
            &["-e=test", "check"],
        ] {
            assert_eq!(parse(&args(spelling)), Ok(check(false, Some("test"))));
        }
        assert_eq!(
            parse(&args(&["check", "-e", "prod", "--json"])),
            Ok(check(true, Some("prod")))
        );
        assert_eq!(parse(&args(&["check", "--help"])), Ok(Invocation::Help));
        assert_eq!(parse(&args(&["check", "-h"])), Ok(Invocation::Help));
    }

    #[test]
    fn check_refuses_what_it_does_not_take() {
        let error = parse(&args(&["check", "--jsn"])).expect_err("unknown");
        assert_eq!(error, "check does not take --jsn");
        let error = parse(&args(&["check", "-e"])).expect_err("no value");
        assert_eq!(error, "-e needs an environment name");
        let error = parse(&args(&["check", "--environment"])).expect_err("no value");
        assert_eq!(error, "--environment needs an environment name");
    }

    #[test]
    fn help_version_and_everything_else() {
        for help in ["help", "-h", "--help"] {
            assert_eq!(parse(&args(&[help])), Ok(Invocation::Help));
        }
        for version in ["-V", "--version"] {
            assert_eq!(parse(&args(&[version])), Ok(Invocation::Version));
        }
        // A task named check and an environment named check still belong to Axa.
        for prefix in ["task", "-e", "--environment"] {
            assert_eq!(parse(&args(&[prefix, "check"])), Ok(Invocation::Delegate));
        }
        for axa in ["start", "task", "db", "health", "-e", "nonsense"] {
            assert_eq!(parse(&args(&[axa, "x"])), Ok(Invocation::Delegate));
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_not_unicode_is_a_usage_error() {
        use std::os::unix::ffi::OsStringExt as _;
        let bad = OsString::from_vec(vec![0x66, 0xff]);
        let error = parse(&[OsString::from("check"), bad]).expect_err("not Unicode");
        assert!(error.ends_with("is not valid Unicode"), "{error}");
    }
}
