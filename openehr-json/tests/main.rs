//! The one integration-test binary (`autotests = false` in Cargo.toml): one
//! link instead of one per file, which is most of the time a test run takes.

mod binary;
mod cli;
mod library;
mod readme;

use std::path::PathBuf;

/// A fixture under `tests/fixtures/`. Each was written for this crate's
/// tests; none is copied from an external corpus.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A fixture's text.
fn fixture_text(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).unwrap()
}
