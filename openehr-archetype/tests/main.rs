//! The one integration-test binary: each module is a suite, and linking them
//! once is much faster than linking one binary per file. `autotests = false`
//! in Cargo.toml keeps cargo from also building each file on its own, so a new
//! suite needs a `mod` line here to run at all.
//!
//! Run one suite with `cargo test --test main <module>::`.
//!
//! Every archetype here was written for these tests (`FC6a`): the
//! `openEHR/adl-archetypes` corpus has no licence file and is never copied
//! into this tree.

mod binary;
mod build;
mod check;
mod cli;
mod fixtures;
mod read;
mod readme;
