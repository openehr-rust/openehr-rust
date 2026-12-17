//! The one integration-test binary: each module is a suite, and linking them
//! once is much faster than linking one binary per file. `autotests = false`
//! in Cargo.toml keeps cargo from also building each file on its own, so a new
//! suite needs a `mod` line here to run at all.
//!
//! Run one suite with `cargo test --test main <module>::`.

mod binary;
mod cli;
mod common;
mod preflight;
mod readme;
