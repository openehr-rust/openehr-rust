//! The committed fuzz seed corpus still means what it claimed to mean.
//!
//! `W0.30` requires a fuzz target over a **structured** input to carry a seed
//! corpus of real instances, because random bytes are never a valid
//! `COMPOSITION` and an unseeded target exercises the JSON lexer and stops —
//! reporting the same green as one that works.
//!
//! A committed seed that no longer parses fails the same way, and more quietly:
//! the target still runs, the corpus is still there, and the file contributes
//! nothing. Nobody would notice, because a fuzz run's output does not
//! distinguish "22 seeds" from "22 files, 3 of which the deserializer rejects".
//! So the seeds are checked here, by the crate whose types they are seeds for.
//!
//! This is `C0.13` one level down: a check whose subject is absent reports the
//! silence as success.

use openehr::rm::data_types::DataValue;
use openehr::rm::ehr::Composition;
use std::path::{Path, PathBuf};

/// The sibling fuzz crate, or `None` when this crate is being tested from a
/// package rather than from the repository.
///
/// Distinguished deliberately. A packaged `openehr` on docs.rs has no sibling
/// and this test has nothing to check; a repository checkout that has lost the
/// corpus is a defect. Returning `None` for the first and a present-but-empty
/// directory for the second keeps those apart, instead of skipping on both.
fn fuzz_crate() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openehr-fuzz");
    dir.join("Cargo.toml").is_file().then_some(dir)
}

/// Every `seed-*` in one target's corpus, sorted so failures name a stable file.
fn seeds(target: &str) -> Vec<(String, Vec<u8>)> {
    let Some(root) = fuzz_crate() else {
        return Vec::new();
    };
    let dir = root.join("corpus").join(target);
    let mut found: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{} is not readable: {e}", dir.display()))
        .map(|entry| entry.expect("a readable directory entry").path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("seed-"))
        })
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&p).expect("a readable seed"))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        !found.is_empty(),
        "{} has no seed-* files; `W0.30` requires a seeded corpus for a \
         structured target, and an empty one is the case it exists to prevent",
        dir.display()
    );
    found
}

/// Counts how many of a target's seeds the deserializer accepts.
fn split<T: serde::de::DeserializeOwned>(target: &str) -> (Vec<String>, Vec<String>) {
    let (mut parsed, mut rejected) = (Vec::new(), Vec::new());
    for (name, bytes) in seeds(target) {
        if serde_json::from_slice::<T>(&bytes).is_ok() {
            parsed.push(name);
        } else {
            rejected.push(name);
        }
    }
    (parsed, rejected)
}

/// The corpus spans both answers: instances, and inputs the parser refuses.
///
/// **Not** "every seed parses". A parser fuzzer wants malformed input too, and
/// this corpus has it deliberately — `null`, `{}`, `[]`, and a `COMPOSITION`
/// with only a `_type` are committed on purpose, and they drive the error
/// paths. Requiring all of them to parse would delete the half of the corpus
/// that exercises rejection.
///
/// What `W0.30` actually asks is that the target gets **past the lexer at
/// least sometimes**: "random bytes are never a valid `COMPOSITION`, so an
/// unseeded target exercises the lexer and stops". A corpus with no instance in
/// it is an unseeded target wearing a corpus. So: at least one of each.
#[test]
fn the_data_value_seeds_span_instances_and_refusals() {
    let Some(_) = fuzz_crate() else { return };
    let (parsed, rejected) = split::<DataValue>("data_value");
    assert!(
        !parsed.is_empty(),
        "no data_value seed deserializes; the target cannot reach validate()"
    );
    // Every hand-authored seed here is meant to be a real instance, so a
    // rejection is a typo rather than a design. This target's malformed inputs
    // come from mutation; the seeds are the shapes mutation is slow to build.
    assert!(
        rejected.is_empty(),
        "these data_value seeds no longer parse, so they contribute nothing: {rejected:?}"
    );
}

#[test]
fn the_canonical_json_seeds_span_instances_and_refusals() {
    let Some(_) = fuzz_crate() else { return };
    let (parsed, rejected) = split::<Composition>("canonical_json");
    assert!(
        !parsed.is_empty(),
        "no canonical_json seed deserializes as a COMPOSITION, so the target \
         exercises the JSON lexer and stops — which is exactly what the seed \
         corpus exists to prevent (`W0.30`)"
    );
    assert!(
        !rejected.is_empty(),
        "no canonical_json seed is refused; the deserializer's error paths are \
         reached only by mutation"
    );
}

/// Every committed `aql` seed is a query the parser accepts.
///
/// Unlike `canonical_json`, this corpus is entirely hand-authored: each seed is
/// a *shape* mutation is slow to build — a containment tree, a value set, a
/// signed literal beside an archetype id. A seed the parser rejects is
/// therefore a typo, not a deliberate malformation, and it contributes nothing
/// (`W0.30`).
#[test]
fn every_aql_seed_still_parses() {
    let Some(_) = fuzz_crate() else { return };
    for (name, bytes) in seeds("aql") {
        let text = std::str::from_utf8(&bytes)
            .unwrap_or_else(|e| panic!("corpus/aql/{name} is not UTF-8: {e}"));
        text.parse::<openehr::aql::AqlQuery>()
            .unwrap_or_else(|e| panic!("corpus/aql/{name} no longer parses: {e}\n  {text}"));
    }
}

/// The `uri` seeds are text rather than JSON, so "parses" is not the property.
///
/// What matters is that the corpus still spans **both** answers: a seed set in
/// which every string is well formed drives one branch of the constructor and
/// leaves the other to random mutation, which is slow to produce a colon in the
/// right place. The target's whole subject is the disagreement between the two
/// gates (`A-36`), so it needs both kinds.
#[test]
fn the_uri_seeds_still_span_accepted_and_rejected() {
    let Some(_) = fuzz_crate() else { return };
    let (mut accepted, mut rejected) = (0, 0);
    for (_, bytes) in seeds("uri") {
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        if openehr::rm::data_types::DvUri::new(text).is_ok() {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    assert!(
        accepted > 0 && rejected > 0,
        "the uri corpus must contain both well-formed and malformed seeds, \
         got {accepted} accepted and {rejected} rejected"
    );
}

/// The `path` target's subject, read from the target itself so the two cannot
/// drift apart: a seed is only meaningful against the record it is run on.
fn path_subject() -> Option<Composition> {
    let source = std::fs::read_to_string(fuzz_crate()?.join("fuzz_targets/path.rs"))
        .expect("the path fuzz target is readable");
    let start = source
        .find("r#\"")
        .expect("the target holds its subject as a raw string")
        + 3;
    let end = start + source[start..].find("\"#;").expect("the raw string ends");
    Some(serde_json::from_str(&source[start..end]).expect("the path target's subject parses"))
}

/// Seeds of the `path` corpus that parse and are meant to match nothing.
///
/// A path matching nothing is `Ok` with no nodes, not an error (`lib:Q12.6`),
/// so it is the one outcome a seed can drift into silently: delete a
/// navigation arm, or edit the subject, and the seed that reached it still
/// parses, still runs, and stops exercising anything past the parser. Each
/// name here is a deliberate miss; any other seed that matches nothing fails.
const PATH_SEEDS_MEANT_TO_MISS: &[&str] = &[
    // A node id the subject's content does not carry.
    "seed-6",
];

/// Every `path` seed still reaches what it was committed to reach.
///
/// Since 2026-12-14 the target navigates a full record so that the arms
/// `lib:A-136`–`lib:A-147` added can be reached, and `seed-7` onward are
/// paths into exactly those arms. A seed resolving to nothing would leave the
/// fuzzer starting from the parser again, which is the state that change
/// fixed. The corpus must also keep all three answers: one node, no node, and
/// a malformed path.
#[test]
fn every_path_seed_resolves_against_the_fuzz_subject() {
    use openehr::path::Pathable;
    let Some(subject) = path_subject() else {
        return;
    };
    let (mut matched, mut missed, mut malformed) = (0, 0, 0);
    for (name, bytes) in seeds("path") {
        let text = std::str::from_utf8(&bytes)
            .unwrap_or_else(|e| panic!("corpus/path/{name} is not UTF-8: {e}"));
        match subject.items_at_path(text) {
            Err(_) => malformed += 1,
            Ok(nodes) if nodes.is_empty() => {
                assert!(
                    PATH_SEEDS_MEANT_TO_MISS.contains(&name.as_str()),
                    "corpus/path/{name} ({text}) no longer matches anything in the \
                     target's subject, so it reaches no navigation arm"
                );
                missed += 1;
            }
            Ok(_) => matched += 1,
        }
    }
    assert!(
        matched > 0 && missed > 0 && malformed > 0,
        "the path corpus must span a match, a miss and a malformed path; got \
         {matched}, {missed} and {malformed}"
    );
}

/// Each `template` seed converts, so the fuzzer starts from files that reach the
/// check of a record and not only the reader.
#[test]
fn every_template_seed_converts() {
    for (name, bytes) in seeds("template") {
        let text = std::str::from_utf8(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let read = if name.starts_with("seed-opt-") {
            openehr::am::parse_opt14_xml(text)
                .map(drop)
                .map_err(|e| e.to_string())
        } else {
            openehr::am::convert_adl14(text)
                .map(drop)
                .map_err(|e| e.to_string())
        };
        if let Err(why) = read {
            panic!("corpus/template/{name}: {why}");
        }
    }
}

/// Each `adl` seed is what its name says, so the fuzzer starts from text that
/// reaches the reader it was written for: `seed-definition*`,
/// `seed-archetype-slot`, `seed-tuple` and `seed-any` parse as a `definition`,
/// `seed-refused*` is refused, and each header seed's header is read.
/// The definition seeds since 2026-12-17 hold the constructs `lib:A-148`–`A-150`
/// added; a seed that stopped parsing would leave the target starting from
/// the refusal path instead. A seed under no prefix here fails, so a new one
/// has to say what it is.
#[test]
fn every_adl_seed_is_what_its_name_says() {
    use openehr::am::{
        parse_adl2_header, parse_adl14_header, parse_annotations, parse_component_terminologies,
        parse_definition, parse_description, parse_language, parse_terminology,
    };
    for (name, bytes) in seeds("adl") {
        let text = std::str::from_utf8(&bytes)
            .unwrap_or_else(|e| panic!("corpus/adl/{name} is not UTF-8: {e}"));
        let ok = if name.starts_with("seed-definition")
            || name == "seed-archetype-slot"
            || name == "seed-tuple"
            || name == "seed-any"
        {
            parse_definition(text).map(drop).map_err(|e| e.to_string())
        } else if name == "seed-language" {
            parse_language(text).map(drop).map_err(|e| e.to_string())
        } else if name == "seed-annotations" {
            parse_annotations(text).map(drop).map_err(|e| e.to_string())
        } else if name == "seed-description" {
            parse_description(text).map(drop).map_err(|e| e.to_string())
        } else if name == "seed-terminology" {
            parse_terminology(text, "en")
                .map(drop)
                .map_err(|e| e.to_string())
        } else if name == "seed-component-terminologies" {
            parse_component_terminologies(text, "en")
                .map(drop)
                .map_err(|e| e.to_string())
        } else if name.starts_with("seed-refused") {
            match parse_definition(text) {
                Ok(_) => Err("parses, though it is named as refused".to_owned()),
                Err(_) => Ok(()),
            }
        } else if name == "seed-adl2-header" || name == "seed-adl14-header" {
            // A header reader stops at the first section after the header
            // (`K15.5`). Reaching it is the pass: an error before it means
            // the header itself was refused.
            let header_end = text.find("\nlanguage").or_else(|| text.find("\nconcept"));
            let offset = if name == "seed-adl2-header" {
                parse_adl2_header(text).err().map(|e| e.offset)
            } else {
                parse_adl14_header(text).err().map(|e| e.offset)
            };
            match (offset, header_end) {
                (None, _) => Ok(()),
                (Some(at), Some(end)) if at >= end => Ok(()),
                (Some(at), _) => Err(format!("the header is refused at offset {at}")),
            }
        } else if name == "seed-hrid" {
            text.trim()
                .parse::<openehr::am::ArchetypeHrid>()
                .map(drop)
                .map_err(|e| e.to_string())
        } else {
            Err("no rule says what this seed is".to_owned())
        };
        if let Err(why) = ok {
            panic!("corpus/adl/{name}: {why}");
        }
    }
}
