//! Recording who read what.
//!
//! # The gap this closes
//!
//! A version history records what **changed**. An access investigation asks who
//! **looked**, and those are different questions — a clinician who opened a
//! colleague's record and closed it again leaves no trace in a history of
//! commits (`db:PR12.5`, `db:D-04`).
//!
//! Verification made the omission worse rather than better. This service
//! establishes who is calling, on every request, and until now discarded it
//! (`db:PR12.20`). The information existed and was thrown away.
//!
//! # Where this belongs, and why it is not in the store
//!
//! `db:PR12.5` says a deployment needing read auditing must provide it **above**
//! the storage layer. This crate is that layer, and it is also the only one that
//! could: a principal exists here and nowhere below. A store used directly has
//! no caller to record, so an access log inside it would be a column that is
//! always null for every embedded user.
//!
//! # Durability: recorded *before* the data is returned
//!
//! `db:PR12.6` required this to be stated rather than left to be discovered, so:
//! **the access record is written and flushed before any clinical content
//! reaches the caller, and a read whose record cannot be written is refused.**
//!
//! The alternative — return first, record after — never blocks a read, and
//! loses exactly the records an attacker most wants lost: a crash, a full disk,
//! or a revoked file handle between the response and the write leaves the access
//! unlogged and the data delivered. For an EHR the guarantee worth having is
//! *no unaudited access*, and that costs a synchronous append per read.
//!
//! It is a real cost, and a deployment that cannot pay it turns the log off
//! rather than getting a quiet best-effort version.
//!
//! # What a record may contain
//!
//! Identifiers, never content (`db:M3.38`, `lib:X11.7a`). An access log is
//! shipped to a collector, indexed, retained on a schedule nobody chose for PHI,
//! and read by people who are not treating the patient. A record naming *which*
//! record was read is what an investigation needs; a record quoting what it said
//! is a second copy of the data with weaker protection than the first.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::auth::Principal;

/// Environment variable naming the access log.
///
/// Unset means no read auditing, which the service reports in its metadata
/// rather than leaving to be discovered.
pub const LOG_VAR: &str = "OPENEHR_ACCESS_LOG";

/// The recorder, shared across requests.
pub type SharedAccessLog = Arc<AccessLog>;

/// One access, as written.
///
/// Field order is the order a reader wants it: when, who, what, and how it
/// ended.
#[derive(Debug, Serialize)]
pub struct Access<'a> {
    /// When the read was served, RFC 3339.
    pub at: String,
    /// The verified subject.
    pub subject: &'a str,
    /// The issuer that vouched for them, if the token named one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<&'a str>,
    /// The token identifier, if it carried one. What ties several accesses to
    /// one session without naming the session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_id: Option<&'a str>,
    /// Which endpoint.
    pub action: &'a str,
    /// The record.
    pub ehr: &'a str,
    /// What within it — a container, a version, or a search filter.
    pub target: &'a str,
    /// How it ended: `ok`, `not_found`, `gone`, `denied`, `error`, or `refused`.
    ///
    /// A failed lookup is recorded too, and deliberately. Someone probing for
    /// records they cannot see is exactly what an investigation is looking for,
    /// and a log of successes only would omit it.
    pub outcome: &'a str,
}

/// Appends access records, or refuses.
pub struct AccessLog {
    /// `None` when auditing is off.
    ///
    /// The path is deliberately **not** kept. It was, behind an accessor with
    /// no caller and a doc comment describing a use that did not exist —
    /// mutation testing found it by replacing the accessor with `None` and
    /// nothing failing (`lib:A-09`). A log's location is the deployment's to
    /// know; this type's business is whether it is recording and whether the
    /// write succeeded.
    file: Option<Mutex<Box<dyn Write + Send>>>,
}

impl std::fmt::Debug for AccessLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessLog")
            .field("recording", &self.is_recording())
            .finish()
    }
}

impl AccessLog {
    /// Builds a recorder from the environment.
    ///
    /// # Errors
    ///
    /// Returns the reason the log could not be opened. Fatal at startup: a
    /// service configured to audit reads and unable to must not serve them.
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(&|name| std::env::var_os(name))
    }

    /// [`AccessLog::from_env`], reading through `lookup` (`db:PR12.24`).
    ///
    /// Absent turns auditing off. Empty is refused, and so is a path that cannot
    /// be appended to. Any operating-system path is accepted, Unicode or not.
    /// Every read error used to mean "auditing off", invalid Unicode
    /// included, so a configured log could silently become none (`db:D-30`).
    ///
    /// # Errors
    ///
    /// As [`AccessLog::from_env`], and for an empty value.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::ffi::OsString;
    ///
    /// use openehr_axa::access::{AccessLog, LOG_VAR};
    ///
    /// // Unset turns read auditing off, and says so.
    /// assert!(!AccessLog::from_lookup(&|_: &str| None)?.is_recording());
    /// // Empty is refused: a deployment that set the variable meant to audit.
    /// let empty = |name: &str| (name == LOG_VAR).then(OsString::new);
    /// assert!(AccessLog::from_lookup(&empty).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_lookup(
        lookup: &impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Self, String> {
        match crate::settings::path(LOG_VAR, lookup)? {
            None => Ok(Self { file: None }),
            Some(path) => Self::at(&path),
        }
    }

    /// A recorder that records nothing.
    ///
    /// The honest name for "read auditing is off". Constructed explicitly
    /// rather than reached by leaving an environment variable unset, so that a
    /// caller — a test, an embedded use — has to state the choice rather than
    /// arrive at it.
    #[must_use]
    pub const fn off() -> Self {
        Self { file: None }
    }

    /// Opens an access log at a path.
    ///
    /// Append-only by open mode. That is not tamper evidence and must not be
    /// described as such (`db:PR12.11`) — it stops this process overwriting its
    /// own history and says nothing about someone with file access. A
    /// deployment that needs more ships the lines somewhere append-only.
    ///
    /// # Errors
    ///
    /// Returns the reason the file could not be opened for appending.
    pub fn at(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("{LOG_VAR} at {} cannot be appended to: {e}", path.display()))?;
        Ok(Self {
            file: Some(Mutex::new(Box::new(file))),
        })
    }

    #[cfg(test)]
    pub(crate) fn from_writer(writer: impl Write + Send + 'static) -> Self {
        Self {
            file: Some(Mutex::new(Box::new(writer))),
        }
    }

    /// Whether reads are being recorded.
    #[must_use]
    pub const fn is_recording(&self) -> bool {
        self.file.is_some()
    }

    /// Records one access, flushing before it returns.
    ///
    /// # Errors
    ///
    /// Returns the reason the record could not be written. A caller **must**
    /// treat that as fatal to the request: the whole guarantee is that no
    /// clinical content is returned for an access that was not recorded.
    pub fn record(&self, access: &Access<'_>) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut line = recorded("encoded", serde_json::to_string(access))?;
        line.push('\n');

        let mut handle = file
            .lock()
            .map_err(|_| "the access log lock is poisoned".to_owned())?;
        recorded("written", handle.write_all(line.as_bytes()))?;
        // Flushed, not buffered. A record still in a buffer when the process is
        // killed is a record that did not survive the event most likely to be
        // under investigation.
        recorded("flushed", handle.flush())
    }
}

/// What a step of recording an access gave, or why the record was not `step`.
///
/// One function for the three steps: encoding strings as JSON does not fail, and
/// a refusal of its own would be a line no test could run (`W-23`).
fn recorded<T, E: std::fmt::Display>(step: &str, result: Result<T, E>) -> Result<T, String> {
    match result {
        Ok(value) => Ok(value),
        Err(e) => Err(format!("the access record could not be {step}: {e}")),
    }
}

/// Builds a record for one access, stamped now.
///
/// # Panics
///
/// Never: `Rfc3339` formatting of a well-formed `OffsetDateTime` cannot fail,
/// and the fallback is an empty string rather than a panic in a code path that
/// exists to make an audit record.
#[must_use]
pub fn access<'a>(
    principal: &'a Principal,
    action: &'a str,
    ehr: &'a str,
    target: &'a str,
    outcome: &'a str,
) -> Access<'a> {
    Access {
        at: now_rfc3339(),
        subject: &principal.subject,
        issuer: principal.issuer.as_deref(),
        token_id: principal.token_id.as_deref(),
        action,
        ehr,
        target,
        outcome,
    }
}

/// The current instant, RFC 3339 in UTC: an access record's `at`, and the
/// commit time of a record the service creates (`db:S1.22`). Empty only if
/// formatting a well-formed `OffsetDateTime` failed, which it cannot.
#[must_use]
pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{AccessLog, access};
    use crate::auth::Principal;
    use crate::authz::Grants;
    use std::io::{self, Write};
    use std::sync::Arc;

    struct FailWrite;
    impl Write for FailWrite {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailFlush;
    impl Write for FailFlush {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("sync failed"))
        }
    }

    struct PanicOnWrite;
    impl Write for PanicOnWrite {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            panic!("writer panicked while holding the mutex");
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn sample_principal() -> Principal {
        Principal {
            subject: "clinician-1".to_owned(),
            name: None,
            issuer: None,
            token_id: None,
            grants: Grants::default(),
            may_add_templates: false,
        }
    }

    #[test]
    fn record_reports_write_flush_and_poisoned_lock_failures() {
        let p = sample_principal();
        let entry = access(&p, "read", "ehr-1", "comp-1", "ok");

        let write_err = AccessLog::from_writer(FailWrite)
            .record(&entry)
            .expect_err("write error");
        assert!(write_err.contains("could not be written"), "{write_err}");

        let flush_err = AccessLog::from_writer(FailFlush)
            .record(&entry)
            .expect_err("flush error");
        assert!(flush_err.contains("could not be flushed"), "{flush_err}");

        let log = Arc::new(AccessLog::from_writer(PanicOnWrite));
        assert!(format!("{log:?}").contains("recording: true"));
        let log_for_thread = Arc::clone(&log);
        let _ = std::thread::spawn(move || {
            let p2 = sample_principal();
            let e2 = access(&p2, "read", "ehr-1", "comp-1", "ok");
            let _ = log_for_thread.record(&e2);
        })
        .join();
        let poison_err = log.record(&entry).expect_err("poisoned");
        assert!(poison_err.contains("poisoned"), "{poison_err}");
    }
}
