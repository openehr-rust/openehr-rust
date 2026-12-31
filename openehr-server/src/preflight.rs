//! The preflight: every setting the service reads at boot, read the way the
//! service reads it, every problem reported at once (`FC7`).
//!
//! # Why each check calls the service's own function
//!
//! `FC1`: a verdict here that the service does not share is a verdict that
//! is wrong in one of the two places. So each item below is the answer of the
//! function [`openehr_axa::app::prepare`] or Axa's configuration reader calls,
//! given the same environment. Where one of those functions stops at its first
//! error, it is called once per setting with the others hidden, so that one
//! bad setting cannot hide another — the one-restart-per-problem loop the
//! preflight exists to end.
//!
//! # Why nothing is written
//!
//! A preflight that created the store it was asked about would turn a mistyped
//! path into a new empty database, which is `db:D-27` again. The store is
//! opened through [`app::open_store_read_only`] and only when it exists, and
//! the access log is opened for appending, which writes nothing, only when it
//! exists. A file that does not exist is judged by whether its directory does:
//! that is what decides whether the service can create it at boot.

use std::ffi::OsString;
use std::path::Path;

use axa::environment::Environment;
use openehr_axa::{access, app, auth, controllers::ehr, settings, templates};
use serde::Serialize;

/// The environment, as every check reads it.
type Lookup<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// The verdict on one setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The service would accept it.
    Ok,
    /// The service would refuse to start on it.
    Finding,
}

/// One setting, what was found, and the verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// What was read: an environment variable, or `axa` for Axa's own
    /// settings, which it reads as a group.
    pub setting: String,
    /// The verdict.
    pub status: Status,
    /// What was found, or why it would be refused. Never a secret's value:
    /// the messages are the service's own, which name a setting and do not
    /// quote it (`db:PR12.24`).
    pub detail: String,
    /// Lines of detail, when there are several: Axa's settings, with secrets
    /// redacted by Axa.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
}

impl Item {
    fn ok(setting: &str, detail: String) -> Self {
        Self {
            setting: setting.to_owned(),
            status: Status::Ok,
            detail,
            values: Vec::new(),
        }
    }

    fn finding(setting: &str, detail: String) -> Self {
        Self {
            setting: setting.to_owned(),
            status: Status::Finding,
            detail,
            values: Vec::new(),
        }
    }
}

/// Every setting read, with its verdict.
///
/// The counts are computed once, from the items, when the report is built, and
/// the fields are private, so a report cannot say `clean` over an item that is
/// a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    clean: bool,
    checked: usize,
    findings: usize,
    items: Vec<Item>,
}

impl Report {
    /// A report over `items`.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        // `filter().count()`: a count of a vector's own elements, which cannot
        // exceed its length, so no arithmetic here can overflow (RCA).
        let findings = items
            .iter()
            .filter(|item| item.status == Status::Finding)
            .count();
        Self {
            // `FC3`: an empty report read nothing, and nothing read is not
            // clean.
            clean: findings == 0 && !items.is_empty(),
            checked: items.len(),
            findings,
            items,
        }
    }

    /// Whether the service would accept every setting read, and at least one
    /// was.
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.clean
    }

    /// How many settings were read.
    #[must_use]
    pub const fn checked(&self) -> usize {
        self.checked
    }

    /// How many the service would refuse.
    #[must_use]
    pub const fn findings(&self) -> usize {
        self.findings
    }

    /// Every item, in the order the service reads them at boot.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The report as an operator reads it: one line per setting, then a
    /// verdict line.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut lines = Vec::new();
        for item in &self.items {
            let status = match item.status {
                Status::Ok => "ok     ",
                Status::Finding => "FINDING",
            };
            lines.push(format!("{status}  {}: {}", item.setting, item.detail));
            lines.extend(
                item.values
                    .iter()
                    .map(|value| format!("           {value}")),
            );
        }
        let verdict = if self.clean {
            "clean: the service would accept this configuration"
        } else {
            "refused: the service would not start with this configuration"
        };
        lines.push(format!(
            "{} settings read, {} findings; {verdict}",
            self.checked, self.findings
        ));
        lines.join("\n") + "\n"
    }
}

/// [`preflight_os`], for an environment of Unicode strings: the form a test
/// or an embedding program usually holds.
///
/// A value that is not Unicode cannot be written in this form; the binary
/// reads the process environment through [`preflight_os`] so that one is
/// reported rather than read as absent.
///
/// # Examples
///
/// ```
/// use openehr_server::{Status, preflight};
///
/// let report = preflight(|_| None);
/// // With no verification key the service refuses to start (`db:PR12.16`).
/// let keys = report.items().iter().find(|item| item.setting == "OPENEHR_PASETO_PUBLIC_KEYS");
/// assert_eq!(keys.map(|item| item.status), Some(Status::Finding));
/// ```
#[must_use]
pub fn preflight(lookup: impl Fn(&str) -> Option<String>) -> Report {
    preflight_os(move |name| lookup(name).map(OsString::from))
}

/// Reads every setting the service reads at boot through `lookup`, and
/// reports each (`FC7`).
///
/// In the order [`openehr_axa::app::run`] and [`openehr_axa::app::prepare`]
/// read them: the environment and Axa's settings, the verification key and
/// its claim constraints, the access log, the system id, the templates, the
/// rate limit, and the store.
#[must_use]
pub fn preflight_os(lookup: impl Fn(&str) -> Option<OsString>) -> Report {
    preflight_dyn(&lookup)
}

/// [`preflight_os`]'s body, compiled once rather than once per caller's
/// closure: a generic body is measured per instantiation, and no single
/// caller reaches every branch (`W0.41`).
fn preflight_dyn(lookup: Lookup<'_>) -> Report {
    let mut items = Vec::new();
    axa_settings(&lookup, &mut items);
    verifier(&lookup, &mut items);
    items.push(access_log(&lookup));
    items.push(match ehr::system_id_from(&lookup) {
        Ok(id) => Item::ok(ehr::SYSTEM_ID_VAR, id.0),
        Err(error) => Item::finding(ehr::SYSTEM_ID_VAR, error),
    });
    items.push(match templates::from_lookup(&lookup) {
        Ok(Some(held)) => Item::ok(
            templates::TEMPLATES_VAR,
            format!("{} templates read", held.files().len()),
        ),
        Ok(None) => Item::ok(
            templates::TEMPLATES_VAR,
            "unset: compositions are not checked against a template (db:S1.26)".to_owned(),
        ),
        Err(error) => Item::finding(templates::TEMPLATES_VAR, error),
    });
    rate_limit(&lookup, &mut items);
    items.push(store(&lookup));
    Report::new(items)
}

/// `APP_ENV` and Axa's own settings, through [`axa::cli::check_report`]: the
/// report Axa's `check` prints, and the reader a start runs.
fn axa_settings(lookup: &Lookup<'_>, items: &mut Vec<Item>) {
    // Axa reads its settings with `std::env::var(..).ok()`, so a value that is
    // not Unicode is unset to Axa. Mirrored, so this reads what Axa reads.
    let text = |name: &str| lookup(name).and_then(|value| value.into_string().ok());
    // `Environment::from_env`, through `lookup`: its own two functions, with
    // the build's own default, so a release build defaults to production here
    // exactly as it does at boot.
    let name = Environment::name_from(text);
    let environment = Environment::resolve(name.as_deref(), cfg!(debug_assertions));
    let source = if name.is_some() {
        "from APP_ENV"
    } else {
        "APP_ENV unset: this build's default"
    };
    items.push(Item::ok("APP_ENV", format!("{environment} ({source})")));
    items.push(
        match axa::cli::check_report(&environment, &app::defaults(), text) {
            Ok(report) => Item {
                values: report.lines().map(ToOwned::to_owned).collect(),
                ..Item::ok(
                    "axa",
                    "Axa's settings, as a start reads them (secrets redacted by Axa)".to_owned(),
                )
            },
            Err(error) => Item::finding("axa", error.to_string()),
        },
    );
}

/// The verification key, and each optional claim constraint, as its own item.
///
/// [`auth::PasetoVerifier::from_lookup`] stops at its first error, so the key
/// is checked with the three constraints hidden, and each constraint is read
/// with [`settings::claim`], the reader `from_lookup` uses for it.
fn verifier(lookup: &Lookup<'_>, items: &mut Vec<Item>) {
    let keys_only = |name: &str| (name == auth::KEYS_VAR).then(|| lookup(name)).flatten();
    items.push(match auth::PasetoVerifier::from_lookup(&keys_only) {
        Ok(_) => Item::ok(
            auth::KEYS_VAR,
            "every entry is a PASERK k4.public key".to_owned(),
        ),
        Err(error) => Item::finding(auth::KEYS_VAR, error.to_string()),
    });
    for (name, unset) in [
        (auth::ISSUER_VAR, "unset: any issuer's tokens are accepted"),
        (
            auth::AUDIENCE_VAR,
            "unset: a token minted for another service is accepted here \
             (see openehr_axa::auth::PasetoVerifier::new)",
        ),
        (auth::IMPLICIT_VAR, "unset: no implicit assertion is bound"),
    ] {
        items.push(match settings::claim(name, lookup) {
            Ok(Some(_)) => Item::ok(name, "set".to_owned()),
            Ok(None) => Item::ok(name, unset.to_owned()),
            Err(error) => Item::finding(name, error),
        });
    }
}

/// The access log: [`settings::path`], then, if the file exists,
/// [`access::AccessLog::at`], which opens it for appending and writes nothing.
fn access_log(lookup: &Lookup<'_>) -> Item {
    let name = access::LOG_VAR;
    match settings::path(name, lookup) {
        Err(error) => Item::finding(name, error),
        Ok(None) => Item::ok(name, "unset: reads are not audited (db:PR12.20)".to_owned()),
        Ok(Some(path)) if path.exists() => match access::AccessLog::at(&path) {
            Ok(_) => Item::ok(
                name,
                format!("{} exists and opens for appending", path.display()),
            ),
            Err(error) => Item::finding(name, error),
        },
        Ok(Some(path)) => to_be_created(name, &path),
    }
}

/// The two rate-limit settings, each read alone through
/// [`app::RateLimit::from_lookup`], which stops at its first error.
fn rate_limit(lookup: &Lookup<'_>, items: &mut Vec<Item>) {
    for name in [app::RATE_LIMIT_BURST_VAR, app::RATE_LIMIT_PER_SECOND_VAR] {
        let only = |asked: &str| (asked == name).then(|| lookup(asked)).flatten();
        items.push(match app::RateLimit::from_lookup(&only) {
            Ok(limit) => {
                let value = if name == app::RATE_LIMIT_BURST_VAR {
                    limit.burst
                } else {
                    limit.per_second
                };
                let source = match settings::claim(name, &only) {
                    Ok(Some(_)) => "",
                    _ => " (unset: the default)",
                };
                Item::ok(name, format!("{value}{source}"))
            }
            Err(error) => Item::finding(name, error),
        });
    }
}

/// The store: [`app::configured_path_from`], then, if the file exists,
/// [`app::open_store_read_only`], which refuses a file that is not a store of
/// this build's schema version (`db:O10.15`) and writes nothing.
fn store(lookup: &Lookup<'_>) -> Item {
    let name = "OPENEHR_SQLITE_PATH";
    match app::configured_path_from(lookup) {
        Err(error) => Item::finding(name, error),
        Ok(path) if path.exists() => match app::open_store_read_only(Some(&path)) {
            Ok(_) => Item::ok(
                name,
                format!(
                    "{} opens read-only and holds this build's schema",
                    path.display()
                ),
            ),
            Err(error) => Item::finding(name, error.to_string()),
        },
        Ok(path) => to_be_created(name, &path),
    }
}

/// A file the service creates at boot: fine if its directory exists, a finding
/// if not, since nothing the service does at boot creates a directory.
///
/// Created by nothing here (`FC7`).
fn to_be_created(name: &str, path: &Path) -> Item {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if directory.is_dir() {
        Item::ok(
            name,
            format!(
                "{} does not exist yet; the service creates it at boot (check created nothing)",
                path.display()
            ),
        )
    } else {
        Item::finding(
            name,
            format!(
                "{} does not exist, and neither does its directory {}, so the service cannot create it",
                path.display(),
                directory.display()
            ),
        )
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{Item, Report, Status};

    #[test]
    fn an_empty_report_is_not_clean() {
        let report = Report::new(Vec::new());
        assert!(!report.is_clean());
        assert_eq!(report.checked(), 0);
        assert!(report.to_text().contains("refused"));
    }

    #[test]
    fn one_finding_makes_a_report_unclean_and_is_counted() {
        let report = Report::new(vec![
            Item::ok("A", "fine".to_owned()),
            Item::finding("B", "bad".to_owned()),
        ]);
        assert!(!report.is_clean());
        assert_eq!((report.checked(), report.findings()), (2, 1));
        assert_eq!(report.items()[1].status, Status::Finding);
        let text = report.to_text();
        assert!(text.contains("ok       A: fine\n"), "{text}");
        assert!(text.contains("FINDING  B: bad\n"), "{text}");
        assert!(text.ends_with("2 settings read, 1 findings; refused: the service would not start with this configuration\n"), "{text}");
    }

    #[test]
    fn values_are_printed_under_their_item() {
        let report = Report::new(vec![Item {
            values: vec!["PORT=5150".to_owned()],
            ..Item::ok("axa", "settings".to_owned())
        }]);
        assert!(report.is_clean());
        let text = report.to_text();
        assert!(
            text.contains("axa: settings\n           PORT=5150\n"),
            "{text}"
        );
        assert!(text.contains("clean: the service"), "{text}");
    }
}
