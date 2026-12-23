//! Archetype Query Language tooling over [`openehr::aql`].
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
//! Three jobs a caller holding AQL text would otherwise assemble by hand
//! (`spec/focused-crates/index.md`):
//!
//! - [`analyse`] parses a query, runs [`AqlQuery::check`], and returns an
//!   [`Analysis`]: the canonical text, each `FROM` class with its alias and
//!   archetype id, the parameters, the identified paths grouped by alias, and
//!   `DISTINCT` / `TOP` / `LIMIT` / `OFFSET` (`FC4`). It is what an
//!   authorisation check or a query catalogue reads before a query runs.
//! - [`format()`] returns the canonical text, which parses back to an equal
//!   tree (`FC4`).
//! - [`bind()`] substitutes `$parameters` with literals **in the tree**, and
//!   refuses, by name, a parameter left unbound and a binding the query does
//!   not use (`FC4a`). [`literal_from_json`] turns a JSON scalar into the
//!   [`Literal`] to bind.
//!
//! The [`cli`] module is the `openehr-aql` binary, kept in the library so
//! that its tests measure it (`FC2`, `FC3`).
//!
//! # What it deliberately does not do
//!
//! It does not parse AQL, and it adds no AQL rule of its own (`FC1`). Every
//! verdict — a syntax error, an unbound alias — is `openehr::aql`'s. A rule
//! enforced here and not there would stop applying the moment somebody called
//! `openehr` directly. The one refusal this crate owns is about binding, not
//! about AQL: which names were supplied against which names the query uses.
//!
//! It does not execute queries. `openehr::aql` is a front end, and so is this.
//!
//! It never splices text. A bound value replaces an [`Operand::Parameter`]
//! node with an [`Operand::Literal`] node, and rendering escapes it, so a
//! string value such as `x' OR '1'='1` stays one string literal (`FC4a`).
//!
//! ```
//! use std::collections::BTreeMap;
//! use openehr::aql::{AqlQuery, Literal};
//!
//! let query: AqlQuery = "SELECT c/uid/value FROM EHR e[ehr_id/value = $ehr] \
//!                        CONTAINS COMPOSITION c".parse().unwrap();
//! let values = BTreeMap::from([("ehr".to_owned(), Literal::String("x' OR '1'='1".into()))]);
//! let bound = openehr_aql::bind(&query, &values).unwrap();
//! assert_eq!(
//!     bound.to_string(),
//!     r"SELECT c/uid/value FROM EHR e[ehr_id/value = 'x\' OR \'1\'=\'1'] CONTAINS COMPOSITION c",
//! );
//! ```

#![forbid(unsafe_code)]
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
// Current nightly requires the feature gate but also reports it as unused.
// Keep coverage output warning-free without weakening ordinary builds.
#![cfg_attr(coverage_nightly, allow(unused_features))]

mod analysis;
mod bind;
pub mod cli;

pub use analysis::{AliasPaths, Analysis, FromClass, analyse, format};
pub use bind::{BindError, LiteralError, bind, literal_from_json};
pub use openehr::aql::{AqlError, AqlQuery, Literal, Operand};
