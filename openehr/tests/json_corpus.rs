//! Runs `serde_json → Composition → Validate` over an external corpus of
//! real canonical JSON compositions and reports, per file, whether it
//! deserialized, and — if it did — whether [`Validate::validate`] found it
//! clean or listed what it found wrong.
//!
//! Run directly to discover results for a local checkout. The repository's
//! `scripts/check-corpora.py` runs the ignored suites on pinned external
//! inputs and checks the per-file reports against the baseline (`W0.45`).
//! Fixtures stay outside this tree. See `openehr/spec/json_corpus.md`.
//!
//! ```sh
//! git clone --depth 1 https://github.com/ehrbase/openEHR_SDK /some/where
//! OPENEHR_JSON_CORPUS=/some/where/test-data/src/main/resources/composition/canonical_json \
//!   cargo test --test main json_corpus:: -- --ignored --nocapture
//! # optionally, a per-file TSV:
//! OPENEHR_JSON_CORPUS_REPORT=/tmp/json_corpus.tsv ...
//! ```
//!
//! Each JSON file is offered to the composition reader. Other shapes in
//! the directory receive that reader's verdict too.

use openehr::rm::ehr::Composition;
use openehr::validation::Validate;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Collapses a `serde_json` parse error into a category: the line, column,
/// and any quoted token vary per file, the construct it names does not —
/// the same reasoning [`adl_corpus`](../tests/adl_corpus.rs)'s own
/// `category` applies to a `CadlError`'s reason.
fn parse_error_category(reason: &str) -> String {
    let head = reason.split(" at line ").next().unwrap_or(reason);
    let mut out = String::new();
    let mut in_quote = false;
    for c in head.chars() {
        match c {
            '`' | '"' => {
                in_quote = !in_quote;
                if !in_quote {
                    out.push('…');
                }
            }
            _ if in_quote => {}
            c => out.push(c),
        }
    }
    out.trim().chars().take(120).collect()
}

fn run(corpus: &Path, report: Option<&mut fs::File>) -> (usize, usize, usize) {
    let files = super::corpus::files(corpus, "json");
    let mut parsed_clean = 0;
    let mut parsed_with_violations = 0;
    let mut parse_errors: BTreeMap<String, usize> = BTreeMap::new();
    let mut violation_kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut report = report;
    for path in &files {
        let rel = path
            .strip_prefix(corpus)
            .unwrap_or(path)
            .display()
            .to_string();
        let source = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let verdict = match serde_json::from_str::<Composition>(&source) {
            Err(e) => {
                let cat = parse_error_category(&e.to_string());
                *parse_errors.entry(cat.clone()).or_default() += 1;
                format!("parse-error\t{cat}")
            }
            Ok(composition) => {
                let report = composition.validate();
                if report.is_empty() {
                    parsed_clean += 1;
                    "valid".to_owned()
                } else {
                    parsed_with_violations += 1;
                    let mut names: Vec<&str> =
                        report.violations().iter().map(|v| v.invariant).collect();
                    names.sort_unstable();
                    names.dedup();
                    for name in &names {
                        *violation_kinds.entry((*name).to_owned()).or_default() += 1;
                    }
                    format!(
                        "invalid\t{} violations\t{}",
                        report.violations().len(),
                        names.join(",")
                    )
                }
            }
        };
        if let Some(r) = report.as_deref_mut() {
            writeln!(r, "{rel}\t{verdict}").expect("report write");
        }
    }
    println!(
        "\n== {} files, {} parsed clean, {} parsed with violations, {} did not parse ==",
        files.len(),
        parsed_clean,
        parsed_with_violations,
        parse_errors
            .values()
            .try_fold(0_usize, |total, n| total.checked_add(*n))
            .unwrap()
    );
    if !parse_errors.is_empty() {
        println!("-- parse errors --");
        let mut by_count: Vec<_> = parse_errors.iter().collect();
        by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (cat, n) in by_count {
            println!("{n:>6}  {cat}");
        }
    }
    if !violation_kinds.is_empty() {
        println!("-- invariants that fired, by file count --");
        let mut by_count: Vec<_> = violation_kinds.iter().collect();
        by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (name, n) in by_count {
            println!("{n:>6}  {name}");
        }
    }
    (files.len(), parsed_clean, parsed_with_violations)
}

#[test]
#[ignore = "needs OPENEHR_JSON_CORPUS=<directory of canonical COMPOSITION .json files>; see the module documentation"]
fn every_corpus_file_gets_a_verdict() {
    let corpus = PathBuf::from(
        std::env::var("OPENEHR_JSON_CORPUS")
            .expect("OPENEHR_JSON_CORPUS must name the corpus directory"),
    );
    let mut report = std::env::var("OPENEHR_JSON_CORPUS_REPORT")
        .ok()
        .map(|p| fs::File::create(p).expect("report file"));
    let (n, _, _) = run(&corpus, report.as_mut());
    assert!(n > 0, "no .json files under {}", corpus.display());
}
