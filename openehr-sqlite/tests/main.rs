//! The one integration-test binary: each module is a suite, and linking them
//! once is much faster than linking one binary per file. `autotests = false`
//! in Cargo.toml keeps cargo from also building each file on its own, so a new
//! suite needs a `mod` line here to run at all.
//!
//! Run one suite with `cargo test --test main <module>::`.

mod attribution;
mod concurrency;
mod conformance;
mod cross_engine;
mod dialects;
mod faults;
mod read_only;
mod readme;
mod restore_drill;
mod root_readme;
mod schema_probe;
mod tamper;
mod uncovered_paths;
