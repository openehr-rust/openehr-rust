//! The one integration-test binary: each module is a suite, and linking them
//! once is much faster than linking one binary per file. `autotests = false`
//! in Cargo.toml keeps cargo from also building each file on its own, so a new
//! suite needs a `mod` line here to run at all.
//!
//! Run one suite with `cargo test --test main <module>::`.

mod adl_corpus;
mod archetype_adl14;
mod archetype_bounds;
mod archetype_containers;
mod archetype_existence;
mod archetype_flattening;
mod archetype_lineage;
mod archetype_matching;
mod archetype_model;
mod archetype_opt14;
mod archetype_rules;
mod archetype_sections;
mod archetype_sibling_order;
mod archetype_slots;
mod archetype_templates;
mod archetype_templates_agree;
mod cadl_contract;
mod canonical_json;
mod common_paths;
mod corpus;
mod fuzz_seeds;
mod guarantees;
mod invariants;
mod json_corpus;
mod navigation_reach;
mod opt14_corpus;
mod properties;
mod range_position;
mod readme;
mod subclass_slots;
mod validation_reach;
mod workflow_paths;
