//! Runs `openehr::am::parse_definition` over an external corpus of real
//! archetypes and reports, per file, whether the `definition` section
//! parsed, was refused by name (`K15.6`), or failed for a reason this crate
//! does not yet state.
//!
//! Run directly to discover results for a local checkout. The repository's
//! `scripts/check-corpora.py` runs the ignored suites on pinned external
//! inputs and checks the per-file reports against the baseline (`W0.45`).
//! Fixtures stay outside this tree. See `openehr/spec/corpus.md`.
//!
//! ```sh
//! OPENEHR_ADL_CORPUS=/path/to/adl-archetypes \
//!   cargo test --test main adl_corpus:: -- --ignored --nocapture
//! # optionally, a per-file TSV:
//! OPENEHR_ADL_CORPUS_REPORT=/tmp/corpus.tsv ...
//! ```
//!
//! For the definition verdict, only that section is read: `parse_definition` reads
//! `c_complex_object` and nothing else (`am::cadl`'s own module
//! documentation), and the header readers are exercised separately. The
//! section is cut by the top-level keyword lines ADL 2 and ADL 1.4 both use
//! at column zero, so a file is never partially parsed by accident — an
//! extraction that misses the boundary is a refusal, not a pass (`K15.7`).

use openehr::am::{
    Archetype, ArchetypeRepository, FlattenError, Flattened, LineageError, RepositoryError,
    RepositoryOptions, Resolved, convert_adl14, flatten_with_repository, parse_adl2_header,
    parse_definition, parse_language, parse_terminology,
};
use openehr::base::ArchetypeId;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Every top-level section that can follow `definition` in either ADL
/// dialect. Anything else at column zero is the definition's own text.
const SECTION_AFTER_DEFINITION: &[&str] = &[
    "rules",
    "terminology",
    "annotations",
    "component_terminologies",
    "invariant",
    "ontology",
];

fn definition_section(source: &str) -> Option<String> {
    let mut lines = source.lines();
    lines.by_ref().find(|l| l.trim_end() == "definition")?;
    let body: Vec<&str> = lines
        .take_while(|l| !SECTION_AFTER_DEFINITION.contains(&l.trim_end()))
        .collect();
    Some(body.join("\n"))
}

/// Every top-level section of an ADL 2 file, the header's end included.
const SECTIONS: &[&str] = &[
    "language",
    "description",
    "definition",
    "rules",
    "terminology",
    "annotations",
    "component_terminologies",
    "invariant",
    "ontology",
];

/// The text of one section, or `None` if the file has no such line at column
/// zero. `None` as the name asks for the header: everything before the first.
fn section(source: &str, name: Option<&str>) -> Option<String> {
    let mut lines = source.lines();
    if let Some(name) = name {
        lines.by_ref().find(|l| l.trim_end() == name)?;
    }
    let body: Vec<&str> = lines
        .take_while(|l| !SECTIONS.contains(&l.trim_end()))
        .collect();
    Some(body.join("\n"))
}

/// Builds an [`Archetype`] from an ADL 2 file's header, `language`,
/// `definition` and `terminology` (`K15.35`), or names the stage that
/// refused and why. The sections with no reader are not looked at, so
/// "built" says nothing about them.
fn build(source: &str) -> Result<Archetype, String> {
    // A template file holds several artefacts; its overlays are archetypes of
    // their own, which nothing here separates.
    if source.lines().any(|l| l.trim_end() == "template_overlay") {
        return Err("template: overlays in one file are not read".to_owned());
    }
    let cut = |name| section(source, Some(name)).ok_or(format!("{name}: no such section"));
    let header = section(source, None).unwrap_or_default();
    let header = parse_adl2_header(&header).map_err(|e| format!("header: {}", e.reason))?;
    let languages =
        parse_language(&cut("language")?).map_err(|e| format!("language: {}", e.reason))?;
    let definition =
        parse_definition(&cut("definition")?).map_err(|e| format!("definition: {}", e.reason))?;
    let terminology = parse_terminology(
        &cut("terminology")?,
        languages.original_language().code_string(),
    )
    .map_err(|e| format!("terminology: {}", e.reason))?;
    let archetype = Archetype::new(header.archetype_id, definition, terminology)
        .map_err(|e| format!("archetype: {} {}", e.reason, e.input))?;
    Ok(match header.specializes {
        Some(parent) => archetype.specialising(parent),
        None => archetype,
    })
}

/// Collapses a refusal into a category: quoted tokens and offsets vary per
/// file, the construct or rule named does not.
fn category(reason: &str) -> String {
    let mut out = String::new();
    let mut in_tick = false;
    for c in reason.chars() {
        match c {
            '`' => {
                in_tick = !in_tick;
                if !in_tick {
                    out.push('…');
                }
            }
            _ if in_tick => {}
            d if d.is_ascii_digit() => {}
            c => out.push(c),
        }
    }
    let out = out.split(" — ").next().unwrap_or(&out).trim().to_owned();
    out.chars().take(110).collect()
}

fn run(
    corpus: &Path,
    ext: &str,
    report: Option<&mut fs::File>,
) -> (usize, usize, BTreeMap<String, usize>) {
    let files = super::corpus::files(corpus, ext);
    let mut parsed = 0;
    let mut no_definition = 0;
    let mut not_utf8 = 0;
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    let mut report = report;
    for path in &files {
        let rel = path
            .strip_prefix(corpus)
            .unwrap_or(path)
            .display()
            .to_string();
        // A few corpus files are Latin-1 (a `©` in the description). ADL 2
        // is UTF-8 by specification, so that is a corpus fact worth its own
        // count, but it is not a fact about the `definition` section: decode
        // lossily and still give the definition a verdict.
        let bytes = super::corpus::read(path);
        let source = String::from_utf8_lossy(&bytes);
        let lossy = std::str::from_utf8(&bytes).is_err();
        if lossy {
            not_utf8 += 1;
        }
        let verdict = match definition_section(&source) {
            None => {
                no_definition += 1;
                "no-definition-section".to_owned()
            }
            Some(def) => match parse_definition(&def) {
                Ok(_) => {
                    parsed += 1;
                    "parsed".to_owned()
                }
                Err(e) => {
                    let cat = category(&e.reason);
                    *refusals.entry(cat.clone()).or_default() += 1;
                    // The category for the summary, the raw reason and offset
                    // for the per-file report — the raw text is what a reader
                    // drilling into a category actually needs.
                    format!("refused: {cat}\t{}\t{}", e.offset, e.reason)
                }
            },
        };
        if let Some(r) = report.as_deref_mut() {
            let encoding = if lossy { "not-utf8" } else { "utf8" };
            writeln!(r, "{ext}\t{rel}\t{encoding}\t{verdict}").expect("report write");
        }
    }
    println!(
        "\n== .{ext}: {} files, {} parsed, {} refused, {} with no definition section, {} not UTF-8 ==",
        files.len(),
        parsed,
        files.len() - parsed - no_definition,
        no_definition,
        not_utf8
    );
    let mut by_count: Vec<_> = refusals.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (cat, n) in by_count {
        println!("{n:>6}  {cat}");
    }
    (files.len(), parsed, refusals)
}

#[test]
#[ignore = "needs OPENEHR_ADL_CORPUS=<directory of .adls/.adl files>; see the module documentation"]
fn every_corpus_file_gets_a_verdict() {
    let corpus = PathBuf::from(
        std::env::var("OPENEHR_ADL_CORPUS")
            .expect("OPENEHR_ADL_CORPUS must name the corpus directory"),
    );
    let mut report = std::env::var("OPENEHR_ADL_CORPUS_REPORT")
        .ok()
        .map(|p| fs::File::create(p).expect("report file"));
    let (n2, _, _) = run(&corpus, "adls", report.as_mut());
    let (n14, _, _) = run(&corpus, "adl", report.as_mut());
    assert!(
        n2 + n14 > 0,
        "no .adls or .adl files under {}",
        corpus.display()
    );
}

/// The whole-file run: how many `.adls` files become an [`Archetype`], and
/// what stops the others. A discovery run like the one above.
#[test]
#[ignore = "needs OPENEHR_ADL_CORPUS=<directory of .adls/.adl files>; see the module documentation"]
fn every_adl2_corpus_file_is_built_or_refused_by_stage() {
    let corpus = PathBuf::from(
        std::env::var("OPENEHR_ADL_CORPUS")
            .expect("OPENEHR_ADL_CORPUS must name the corpus directory"),
    );
    let mut report = std::env::var("OPENEHR_ADL_CORPUS_BUILD_REPORT")
        .ok()
        .map(|p| fs::File::create(p).expect("report file"));
    let files = super::corpus::files(&corpus, "adls");
    let (mut built, mut with_undefined) = (0, 0);
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    for path in &files {
        let bytes = super::corpus::read(path);
        let verdict = match build(&String::from_utf8_lossy(&bytes)) {
            Ok(archetype) => {
                built += 1;
                let undefined = archetype.undefined_codes().len();
                with_undefined += usize::from(undefined > 0);
                let form = if archetype.is_flat() {
                    "flat"
                } else {
                    "specialised"
                };
                format!("built\t{undefined} undefined\t{form}")
            }
            Err(why) => {
                *refusals.entry(category(&why)).or_default() += 1;
                format!("refused\t{why}")
            }
        };
        if let Some(r) = report.as_mut() {
            let rel = path.strip_prefix(&corpus).unwrap_or(path).display();
            writeln!(r, "{rel}\t{verdict}").expect("report write");
        }
    }
    println!(
        "\n== .adls: {} files, {built} built, {} refused; {with_undefined} built with codes left undefined ==",
        files.len(),
        files.len() - built
    );
    let mut by_count: Vec<_> = refusals.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (cat, n) in by_count {
        println!("{n:>6}  {cat}");
    }
    assert!(
        !files.is_empty(),
        "no .adls files under {}",
        corpus.display()
    );
}

/// The same for ADL 1.4: how many `.adl` files are converted (`K15.52`), and what
/// stops the others.
#[test]
#[ignore = "needs OPENEHR_ADL_CORPUS=<directory of .adls/.adl files>; see the module documentation"]
fn every_adl14_corpus_file_is_converted_or_refused() {
    let corpus = PathBuf::from(
        std::env::var("OPENEHR_ADL_CORPUS")
            .expect("OPENEHR_ADL_CORPUS must name the corpus directory"),
    );
    let mut report = std::env::var("OPENEHR_ADL_CORPUS_CONVERT_REPORT")
        .ok()
        .map(|p| fs::File::create(p).expect("report file"));
    let files = super::corpus::files(&corpus, "adl");
    let mut converted = 0;
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    for path in &files {
        let bytes = super::corpus::read(path);
        let verdict = match convert_adl14(&String::from_utf8_lossy(&bytes)) {
            Ok(_) => {
                converted += 1;
                "converted".to_owned()
            }
            Err(why) => {
                *refusals.entry(category(&why.reason)).or_default() += 1;
                format!("refused\t{why}")
            }
        };
        if let Some(r) = report.as_mut() {
            let rel = path.strip_prefix(&corpus).unwrap_or(path).display();
            writeln!(r, "{rel}\t{verdict}").expect("report write");
        }
    }
    println!(
        "\n== .adl: {} files, {converted} converted, {} refused ==",
        files.len(),
        files.len() - converted
    );
    for (cat, n) in refusals {
        println!("{n:>6}  {cat}");
    }
    assert!(
        !files.is_empty(),
        "no .adl files under {}",
        corpus.display()
    );
}

/// The key a parent is looked up by: the identifier without its namespace, minor
/// and patch versions.
fn key(id: &str) -> String {
    let bare = id.rsplit_once("::").map_or(id, |(_, bare)| bare);
    let parts: Vec<&str> = bare.splitn(4, '.').take(3).collect();
    parts.join(".").to_lowercase()
}

/// The archetype `id` names. The corpus holds copies of some under one name, so
/// it is the copy nearest to the file that names it.
fn nearest<'a>(
    built: &'a [(PathBuf, Archetype)],
    id: &str,
    near: &Path,
) -> Option<&'a (PathBuf, Archetype)> {
    let shared = |path: &Path| {
        let steps = path.components().zip(near.components());
        steps.take_while(|(a, b)| a == b).count()
    };
    built
        .iter()
        .filter(|(_, archetype)| key(&archetype.archetype_id().to_string()) == key(id))
        .max_by_key(|(path, _)| shared(path))
}

/// The corpus as a repository, for the lineage of the archetype at `path`.
struct Corpus<'a> {
    built: &'a [(PathBuf, Archetype)],
    path: &'a Path,
}

impl ArchetypeRepository for Corpus<'_> {
    fn resolve(&self, id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        nearest(self.built, &id.to_string(), self.path)
            .map(|(_, found)| Resolved::without_provenance(found.clone()))
            .ok_or_else(|| RepositoryError::NotFound { id: id.clone() })
    }
}

/// One archetype merged with its whole lineage, each parent looked up by name.
fn flat(
    (path, archetype): &(PathBuf, Archetype),
    built: &[(PathBuf, Archetype)],
) -> Result<Archetype, String> {
    let options = RepositoryOptions::default().allow_unestablished_provenance();
    flatten_with_repository(archetype, &Corpus { built, path }, options)
        .map(Flattened::into_archetype)
        .map_err(|error| match error {
            LineageError::Retrieval { .. } => "no parent: not in the corpus, or not built".into(),
            LineageError::Merge {
                archetype: at,
                error,
            } => {
                let parent = if at == archetype.archetype_id().to_string() {
                    ""
                } else {
                    "parent: "
                };
                match error {
                    FlattenError::Invalid { rule, path } => {
                        format!("{parent}invalid: {rule}\t{path}")
                    }
                    FlattenError::Unsupported { reason, path } => {
                        format!("{parent}not supported: {reason}\t{path}")
                    }
                    other => format!("{parent}other: {other}"),
                }
            }
            other => format!("other: {other}"),
        })
}

/// The rule a corpus file says it breaks, or `PASS`.
fn expected(path: &Path) -> String {
    let bytes = super::corpus::read(path);
    String::from_utf8_lossy(&bytes)
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("[\"regression\"] = <\"")?
                .split('"')
                .next()
        })
        .unwrap_or_default()
        .to_owned()
}

/// How many specialised archetypes merge with their parents, and what stops the
/// others. A discovery run like those above.
#[test]
#[ignore = "needs OPENEHR_ADL_CORPUS=<directory of .adls/.adl files>; see the module documentation"]
fn every_specialised_corpus_archetype_is_merged_or_refused_by_reason() {
    let corpus = PathBuf::from(
        std::env::var("OPENEHR_ADL_CORPUS")
            .expect("OPENEHR_ADL_CORPUS must name the corpus directory"),
    );
    let mut report = std::env::var("OPENEHR_ADL_CORPUS_FLAT_REPORT")
        .ok()
        .map(|p| fs::File::create(p).expect("report file"));
    let files = super::corpus::files(&corpus, "adls");
    let built: Vec<(PathBuf, Archetype)> = files
        .iter()
        .filter_map(|path| {
            let bytes = super::corpus::read(path);
            let archetype = build(&String::from_utf8_lossy(&bytes)).ok()?;
            Some((path.clone(), archetype))
        })
        .collect();
    let (mut specialised, mut merged) = (0, 0);
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    for one in built.iter().filter(|(_, archetype)| !archetype.is_flat()) {
        specialised += 1;
        let path = &one.0;
        let verdict = match flat(one, &built) {
            Ok(_) => {
                merged += 1;
                "merged".to_owned()
            }
            Err(why) => {
                let reason = why.split('\t').next().unwrap_or_default().to_owned();
                *refusals.entry(reason).or_default() += 1;
                format!("refused\t{why}")
            }
        };
        if let Some(r) = report.as_mut() {
            let rel = path.strip_prefix(&corpus).unwrap_or(path).display();
            writeln!(r, "{rel}\t{}\t{verdict}", expected(path)).expect("report write");
        }
    }
    println!("\n== {specialised} specialised archetypes built, {merged} merged ==");
    let mut by_count: Vec<_> = refusals.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (reason, n) in by_count {
        println!("{n:>6}  {reason}");
    }
    assert!(specialised > 0, "no specialised archetype was built");
}

#[test]
fn the_definition_section_is_cut_at_the_next_top_level_keyword() {
    let source = "archetype (adl_version=2.0.6)\n\tx\n\nlanguage\n\toriginal_language = <[ISO_639-1::en]>\n\ndefinition\n\tCLUSTER[id1] matches {\n\t\titems matches {\n\t\t\tELEMENT[id2] occurrences matches {0..1}\n\t\t}\n\t}\n\nterminology\n\tterm_definitions = <...>\n";
    let def = definition_section(source).expect("has a definition");
    assert!(def.trim_start().starts_with("CLUSTER[id1]"));
    assert!(!def.contains("terminology"));
    assert!(parse_definition(&def).is_ok());
    assert_eq!(definition_section("archetype\n\tx\nterminology\n"), None);
}
