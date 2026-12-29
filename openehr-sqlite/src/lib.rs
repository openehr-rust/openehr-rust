//! openEHR persistence for **`SQLite` 3**, with a complete embedded store.
//!
//! # Trademarks
//!
//! openEHR® is the registered trademark of the openEHR Foundation and is used
//! with the permission of openEHR International. Use of the trademark does not
//! constitute endorsement of this product by openEHR International or openEHR
//! Foundation.
//!
//! # Conformance level: **Verified**
//!
//! The shared store suite runs against bundled `SQLite` in CI. PostgreSQL
//! runs the same suite against live servers. Each engine earns its own
//! level from its own tests (`db:C0.8`).
//!
//! This crate also hosts the cross-dialect comparison in `tests/dialects.rs`,
//! because that comparison needs to see every dialect and `openehr-store`
//! cannot — they depend on it.
//!
//! ```
//! use openehr_sqlite::SqliteStore;
//! use openehr_store::{Store, conformance};
//!
//! let mut store = SqliteStore::in_memory().unwrap();
//! store.install().unwrap();
//!
//! let ehr = conformance::sample_ehr();
//! store.create_ehr(&ehr).unwrap();
//! assert_eq!(
//!     store.get_ehr(ehr.ehr_id()).unwrap().ehr_id().to_string(),
//!     ehr.ehr_id().to_string()
//! );
//! ```
//!
//! # Checking ownership and modifiability
//!
//! The same EHR can still own its status after it stops accepting content.
//! The store checks the current status again inside a content commit.
//!
//! ```
//! use openehr_sqlite::SqliteStore;
//! use openehr_store::{Store, StoreError, ehr_is_modifiable, ehr_status_container, require_owned};
//! use openehr_store::conformance::{
//!     CONTRIBUTION, sample_contribution_of, sample_ehr, sample_ehr_status_version, second_ehr,
//! };
//!
//! let mut store = SqliteStore::in_memory()?;
//! store.install()?;
//! let ehr = sample_ehr();
//! let other = second_ehr();
//! store.create_ehr(&ehr)?;
//! store.create_ehr(&other)?;
//! assert!(ehr_is_modifiable(&store, &ehr)?);
//!
//! let change = sample_contribution_of(CONTRIBUTION, &[], &[1]);
//! store.create_contribution(ehr.ehr_id(), &change)?;
//! let inactive = sample_ehr_status_version(1, None, 0, false);
//! store.commit_ehr_status(ehr.ehr_id(), &inactive, CONTRIBUTION)?;
//! assert!(!ehr_is_modifiable(&store, &ehr)?);
//!
//! let status = ehr_status_container(&ehr).unwrap();
//! let check = |owner| require_owned(
//!     &store, owner, &status, "EHR_STATUS", "ehr_status", &status.to_string(),
//! );
//! check(ehr.ehr_id())?;
//! assert!(matches!(check(other.ehr_id()), Err(StoreError::NotFound { .. })));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]

mod dialect;
mod store;

pub use dialect::SqliteDialect;
pub use store::SqliteStore;

/// The driver this crate is built on, re-exported.
///
/// `libsqlite3-sys` declares `links = "sqlite3"`, so exactly one version of it
/// may exist in a dependency graph. A dependent that named `rusqlite` itself
/// would have to keep its version constraint in step with this crate's or fail
/// to resolve — a coupling that is invisible until it breaks, and that breaks
/// at the next bump rather than at the change that caused it.
///
/// Re-exporting removes the choice. A caller needing raw SQL — to verify a
/// backup, or to demonstrate that tampering is detected — reaches it through
/// here and cannot mismatch.
pub use rusqlite;
