//! The operator's binary for the openEHR HTTP service: run it, or check its
//! configuration before it boots.
//!
//! # Trademarks
//!
//! openEHR® is the registered trademark of the openEHR Foundation and is used
//! with the permission of openEHR International. Use of the trademark does not
//! constitute endorsement of this product by openEHR International or openEHR
//! Foundation.
//!
//! # What this crate does
//!
//! The service is [`openehr_axa`]. This crate runs it **unchanged** and adds
//! no route (`FC7`): `openehr-server serve`, or no subcommand at all, hands
//! [`openehr_axa::app::run`] the same `start` command `openehr-axa`'s own
//! binary would parse, and every other Axa subcommand (`start`, `task`,
//! `health`, `db`) is delegated to [`axa::cli::parse`] as it stands.
//!
//! Its own work is the preflight, [`preflight()`] and `openehr-server
//! check`. The service refuses to start on a bad setting, and names one per
//! attempt: an operator fixing a deployment one restart at a time is the
//! failure the preflight removes (`FC7`). It reads every setting
//! [`openehr_axa::app::prepare`] and Axa's configuration read at boot,
//! through `openehr-axa`'s and Axa's **own** parsing functions, and reports
//! every problem at once.
//!
//! ```
//! use openehr_server::preflight;
//!
//! // The environment as a function, so nothing global is read or changed.
//! let report = preflight(|name| match name {
//!     "OPENEHR_PASETO_PUBLIC_KEYS" => Some("k4.public.not-a-key".to_owned()),
//!     _ => None,
//! });
//! assert!(!report.is_clean());
//! ```
//!
//! # What it deliberately does not do
//!
//! - **No verdict of its own** (`FC1`). Each verdict is the answer of the
//!   function the service itself calls at boot: [`openehr_axa::auth::PasetoVerifier::from_lookup`],
//!   [`openehr_axa::settings::claim`] and [`openehr_axa::settings::path`],
//!   [`openehr_axa::controllers::ehr::system_id_from`],
//!   [`openehr_axa::app::RateLimit::from_lookup`],
//!   [`openehr_axa::app::configured_path_from`],
//!   [`openehr_axa::app::open_store_read_only`], and [`axa::cli::check_report`].
//!   A copy of any of them here would be a second rule that could drift from
//!   the one the service enforces. The one judgement it adds is operational,
//!   not clinical: a file that does not exist yet is checked by whether its
//!   directory does, because that is what decides whether the service can
//!   create it.
//! - **No listener, and no write** (`FC7`). The store is opened only through
//!   [`openehr_axa::app::open_store_read_only`], and only when it exists; the
//!   access log is opened for appending only when it exists, which writes
//!   nothing. A file that does not exist is reported as one the service will
//!   create, and is not created.
//! - **Not a second `check`.** Axa's own `check` prints Axa's settings and
//!   says that a service's own settings are the service's to check. This
//!   crate's `check` is that: it contains Axa's report as one item, and adds
//!   every `OPENEHR_*` setting beside it, so it replaces Axa's `check` in
//!   this binary rather than sitting beside it under another name.
//!
//! # Exit status and output
//!
//! `check` exits `0` when every setting is clean, `1` when any has a finding,
//! and `2` on a usage error (`FC2`). It writes text by default and JSON under
//! `--json` (`FC3`), and a report lists every setting it read, so a setting
//! it did not read cannot be mistaken for a clean one.
//!
//! # Publication
//!
//! Not published (`FC8`). It **cannot** be published before `openehr-axa`
//! is, because a published crate cannot depend on an unpublished one
//! (`FC7a`); that ordering is the owner's decision.

#![forbid(unsafe_code)]
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
// Current nightly requires the feature gate but also reports it as unused.
// Keep coverage output warning-free without weakening ordinary builds.
#![cfg_attr(coverage_nightly, allow(unused_features))]

pub mod cli;
pub mod preflight;

pub use preflight::{Item, Report, Status, preflight, preflight_os};
