//! Runs `openehr::am::parse_opt14_xml` over real OPT 1.4 templates, and checks
//! real compositions against the template each one names (`K15.53`).
//!
//! ```sh
//! OPENEHR_OPT14_CORPUS=/path/to/openEHR_SDK \
//!   cargo test --test main opt14_corpus:: -- --ignored --nocapture
//! ```
//!
//! It prints a verdict for every file and asserts only that it found some: the
//! files are other people's, and stay where they are. Results are recorded in
//! `openehr/spec/corpus.md`.

use openehr::am::{IngestedOpt14, parse_opt14_xml, validate_against_opt};
use openehr::path::Pathable;
use openehr::rm::common::Locatable as _;
use openehr::rm::ehr::Composition;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// What the SDK writes where a test is to put a version's identifier.
const PLACEHOLDER: &str = "__THIS_SHOULD_BE_MODIFIED_BY_THE_TEST_";

fn templates(corpus: &std::path::Path) -> BTreeMap<String, IngestedOpt14> {
    let mut read = BTreeMap::new();
    let mut refused = 0;
    for path in super::corpus::files(corpus, "opt") {
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        match parse_opt14_xml(&source) {
            Ok(ingested) => {
                println!("read      {}", path.display());
                read.insert(ingested.template_id.clone(), ingested);
            }
            Err(error) => {
                refused += 1;
                println!("refused   {}: {error}", path.display());
            }
        }
    }
    println!("{} templates by id, {refused} files refused", read.len());
    read
}

#[test]
#[ignore = "needs a checkout of real templates: set OPENEHR_OPT14_CORPUS"]
fn real_templates_are_read_and_their_records_checked() {
    let corpus = PathBuf::from(std::env::var("OPENEHR_OPT14_CORPUS").unwrap());
    let templates = templates(&corpus);
    assert!(
        !templates.is_empty(),
        "no template under {}",
        corpus.display()
    );

    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    for path in super::corpus::files(&corpus, "json") {
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let source = source.replace(PLACEHOLDER, "8849182c-82ad-4088-a07f-48ead4180515");
        let Ok(record) = serde_json::from_str::<Composition>(&source) else {
            continue;
        };
        let named = record
            .archetype_details()
            .and_then(|details| details.template_id())
            .and_then(|id| templates.get(id.as_str()));
        let Some(template) = named else {
            continue;
        };
        let report = validate_against_opt(&template.opt, record.as_node());
        let verdict = match (report.violations(), report.unchecked()) {
            ([], []) => "conforms",
            ([], _) => "unchecked",
            _ => "violates",
        };
        *tally.entry(verdict).or_default() += 1;
        println!("{verdict:9} {}", path.display());
        for violation in report.violations() {
            println!(
                "  {} at {}",
                violation.constraint(),
                violation.archetype_path()
            );
        }
        for unchecked in report.unchecked() {
            println!("  {} at {}", unchecked.reason(), unchecked.archetype_path());
        }
    }
    println!("{tally:?}");
}
