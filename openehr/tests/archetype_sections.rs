//! `K15.35`, `K15.37`, `K15.47`, `K15.48`, and `K15.49`: ADL 2's metadata,
//! terminology, and whole-file readers, through the public API. Every archetype
//! here is written for the purpose.

use openehr::am::{
    Archetype, OdinError, ResourceAnnotations, ResourceLanguages, TermDefinition, parse_adl2,
    parse_adl2_header, parse_annotations, parse_component_terminologies, parse_definition,
    parse_description, parse_language, parse_terminology,
};

const LANGUAGE: &str = r#"
    original_language = <[ISO_639-1::en]>  -- the author's
    translations = <
        ["de"] = <
            language = <[ISO_639-1(2002)::de]>
            author = <
                ["name"] = <"A. Translator">
                ["organisation"] = <"Example">
            >
            accreditation = <"none">
            version_last_translated = <"1.0.0">
            other_contributors = <"B. Reader", "C. Reader">
            other_details = <["note"] = <"draft">>
        >
    >
"#;

const TERMINOLOGY: &str = r#"
    term_definitions = <
        ["en"] = <
            ["id1"] = <
                text = <"Posture">
                description = <"How the patient \"sat\",
over two lines.\u00e9">
                comment = <"carried">
            >
            ["ac1"] = <text = <"Positions">; description = <"">;>
            ["at1"] = <text = <"Sitting">>
            ["at2"] = <text = <"Standing">>
        >
        ["de"] = <
            ["id1"] = <text = <"Haltung">>
            ["ac1"] = <text = <"Positionen">>
            ["at1"] = <text = <"Sitzend">>
            ["at2"] = <text = <"Stehend">>
        >
    >
    term_bindings = <
        ["SNOMED-CT"] = <
            ["at1"] = <http://snomed.info/id/33586001>
            ["/value[id2]"] = < http://snomed.info/id/1?a=b#c >
        >
    >
    value_sets = <
        ["ac1"] = <
            id = <"ac1">
            members = <"at1", "at2">
        >
    >
"#;

/// Asserts that `source` is refused at `at`, for a reason containing `why`.
#[track_caller]
fn refused(error: &OdinError, source: &str, at: &str, why: &str) {
    assert!(
        source[error.offset..].starts_with(at) && error.reason.contains(why),
        "{source}\nexpected {why:?} at {at:?}, got {error} at {:?}",
        &source[error.offset..]
    );
    assert!(error.to_string().contains(&error.offset.to_string()));
}

#[track_caller]
fn terms_refused(source: &str, at: &str, why: &str) {
    refused(
        &parse_terminology(source, "en").unwrap_err(),
        source,
        at,
        why,
    );
}

#[track_caller]
fn language_refused(source: &str, at: &str, why: &str) {
    refused(&parse_language(source).unwrap_err(), source, at, why);
}

#[test]
fn a_language_section_is_read_whole() {
    let languages = parse_language(LANGUAGE).unwrap();
    assert_eq!(languages.original_language().terminology_id(), "ISO_639-1");
    assert_eq!(languages.original_language().code_string(), "en");
    assert_eq!(languages.original_language().terminology_version(), None);

    let german = &languages.translations()["de"];
    assert_eq!(german.language().code_string(), "de");
    assert_eq!(german.language().terminology_version(), Some("2002"));
    assert_eq!(german.author()["name"], "A. Translator");
    assert_eq!(german.author()["organisation"], "Example");
    assert_eq!(german.accreditation(), Some("none"));
    assert_eq!(german.version_last_translated(), Some("1.0.0"));
    assert_eq!(german.other_contributors(), ["B. Reader", "C. Reader"]);
    assert_eq!(german.other_details()["note"], "draft");

    // `K15.3`: what was read survives the JSON form.
    let json = serde_json::to_string(&languages).unwrap();
    let back: ResourceLanguages = serde_json::from_str(&json).unwrap();
    assert_eq!(back, languages);
    let bare = parse_language("original_language = <[ISO_639-1::en]>").unwrap();
    assert!(bare.translations().is_empty());
    assert!(
        !serde_json::to_string(&bare)
            .unwrap()
            .contains("translations")
    );
}

#[test]
fn a_terminology_section_is_read_whole() {
    let terminology = parse_terminology(TERMINOLOGY, "en").unwrap();
    assert_eq!(terminology.original_language(), "en");
    assert_eq!(terminology.languages().collect::<Vec<_>>(), ["de", "en"]);

    let root = terminology.definition("id1").unwrap();
    assert_eq!(root.text(), "Posture");
    assert_eq!(
        root.description(),
        Some("How the patient \"sat\",\nover two lines.é")
    );
    assert_eq!(root.other_items()["comment"], "carried");
    // An empty description is what the author wrote; an absent one is absent.
    assert_eq!(
        terminology.definition("ac1").unwrap().description(),
        Some("")
    );
    assert_eq!(terminology.definition("at1").unwrap().description(), None);
    let german = terminology.definition_in("de", "at2").unwrap();
    assert_eq!(german.text(), "Stehend");

    let members: Vec<_> = terminology.value_set("ac1").unwrap().iter().collect();
    assert_eq!(members, ["at1", "at2"]);
    let bindings = &terminology.bindings()["SNOMED-CT"];
    assert_eq!(bindings["at1"], "http://snomed.info/id/33586001");
    assert_eq!(bindings["/value[id2]"], "http://snomed.info/id/1?a=b#c");
}

/// The four readers together supply what `Archetype::new` takes, a leading
/// byte-order mark included (`A-172`).
#[test]
fn the_sections_of_one_file_build_an_archetype() {
    for mark in ["", "\u{feff}"] {
        let header = format!(
            "{mark}archetype (adl_version=2.0.6)\n    openEHR-EHR-ELEMENT.posture.v1.0.0\n"
        );
        let header = parse_adl2_header(&header).unwrap();
        let languages = parse_language(LANGUAGE).unwrap();
        let definition = parse_definition(
            "ELEMENT[id1] matches {
                value matches {
                    DV_CODED_TEXT[id2] matches { defining_code matches {[ac1]} }
                }
            }",
        )
        .unwrap();
        let terminology =
            parse_terminology(TERMINOLOGY, languages.original_language().code_string()).unwrap();
        let archetype = Archetype::new(header.archetype_id, definition, terminology).unwrap();
        assert_eq!(archetype.undefined_codes(), ["id2"]);
    }
}

/// `VATID` reaches a container that states no `cardinality` (`K15.36`, `K15.39`).
#[test]
fn a_node_under_a_container_with_no_cardinality_needs_a_term() {
    let build = |definition: &str| {
        let header = parse_adl2_header(
            "archetype (adl_version=2.0.6)\n    openEHR-EHR-CLUSTER.posture.v1.0.0\n",
        )
        .unwrap();
        Archetype::new(
            header.archetype_id,
            parse_definition(definition).unwrap(),
            parse_terminology(TERMINOLOGY, "en").unwrap(),
        )
    };
    let refusal = build("CLUSTER[id1] matches { items matches { ELEMENT[id9] } }").unwrap_err();
    assert_eq!((refusal.reason, refusal.input.as_str()), ("VATID", "id9"));
    let single = build("CLUSTER[id1] matches { name matches { DV_TEXT[id9] } }").unwrap();
    assert_eq!(single.undefined_codes(), ["id9"]);
}

/// An offset counts from the start of the text given, its mark included.
#[test]
fn a_byte_order_mark_is_counted_in_an_offset_and_read_only_at_the_start() {
    let marked = "\u{feff}archetype [";
    let error = parse_adl2_header(marked).unwrap_err();
    assert_eq!(&marked[error.offset..], "[");
    let error = parse_adl2_header("archetype \u{feff}openEHR-EHR-ELEMENT.x.v1").unwrap_err();
    assert!(error.reason.contains("ARCHETYPE_HRID"), "{error}");
}

/// `K15.6`: ODIN these sections cannot hold is refused by name, where it is.
#[test]
fn odin_with_nothing_to_hold_it_is_refused_by_name() {
    for (value, at, why) in [
        ("<1>", "1", "a number, date, time or duration"),
        ("<+1>", "+", "a number, date, time or duration"),
        ("<-1>", "-1", "a number, date, time or duration"),
        ("<|1..2|>", "|", "an interval"),
        ("</a/b>", "/", "a path reference"),
        ("<'c'>", "'", "a character"),
        ("<True>", "True", "a Boolean value"),
        ("<false>", "false", "a Boolean value"),
        ("(TERM) <\"x\">", "(TERM)", "a typed object"),
        ("<[1] = <\"x\">>", "[1]", "a term code"),
        ("<[a::b], [a::c]>", "[a::b]", "a list of term codes"),
        (
            "<[\"a\"] = <\"x\"> [1] = <\"x\">>",
            "1]",
            "a key that is not a string",
        ),
    ] {
        language_refused(&format!("original_language = {value}"), at, why);
    }
}

#[test]
fn malformed_odin_is_refused_where_it_goes_wrong() {
    for (value, at, why) in [
        (
            "",
            "",
            "expected `<` to open a value, found the end of input",
        ),
        ("\"x\"", "\"x\"", "expected `<` to open a value"),
        ("<", "", "a value is not closed"),
        ("<]", "]", "expected a value"),
        ("<\"x\" y>", "y>", "expected `>` to close a value"),
        ("<\"x", "\"x", "a string is not closed"),
        ("<\"x\\", "\\", "not an escape"),
        ("<\"x\", y>", "y>", "expected a string after `,`"),
        ("<\"x\",", "", "expected a string after `,`"),
        ("<\"x\", ..>", "..", "a list of one"),
        ("<\"x\", \"y\", ...>", "...", "a list of one"),
        ("<\"x\", ... , \"y\">", ", \"y\"", "to close a value"),
        ("<[\"en\" = <>>", "= <>", "expected `]` after a key"),
        ("<[\"en\"] <>>", "<>>", "expected `=` after the key `en`"),
        ("<> >", ">", "expected an attribute name"),
        (
            "<> ; term_definitions = <>",
            "term_definitions = <>",
            "VOKU",
        ),
        ("<[\"en\"] = <> [\"en\"] = <>>", "\"en\"] = <>>", "VOKU"),
        ("<http://é>", "é", "expected `>` to close a value"),
    ] {
        terms_refused(&format!("term_definitions = {value}"), at, why);
    }
    terms_refused(
        "term_definitions",
        "",
        "expected `=` after the attribute name",
    );
    for code in [
        "[]", "[a:b]", "[a::]", "[::b]", "[a::b", "[a()::b]", "[a(1::b]", "[a::b c]",
    ] {
        language_refused(&format!("original_language = <{code}>"), "[", "a term code");
    }
}

/// Every escape ODIN defines, and none it does not (`A-157` was AQL's).
#[test]
fn string_escapes_are_decoded() {
    let before = "term_definitions = <[\"en\"] = <[\"id1\"] = <text = <\"ab";
    let text = |written: &str| {
        parse_terminology(&format!("{before}{written}\">>>>"), "en")
            .map(|t| t.definition("id1").unwrap().text().to_owned())
    };
    assert_eq!(
        text(r#"\'\"\?\\\a\b\f\n\r\t\v\u20AC\u00e9."#).unwrap(),
        "ab'\"?\\\u{7}\u{8}\u{c}\n\r\t\u{b}€é."
    );
    // A surrogate is not a character, and four digits are four digits.
    for bad in [
        r"\x", r"\0", r"\uD83D", r"\u12", r"\u12G4", r"\u+123", r"\u12é4",
    ] {
        let error = text(bad).unwrap_err();
        assert!(error.reason.contains("not an escape"), "{bad}: {error}");
        assert_eq!(error.offset, before.len(), "{bad}");
    }
}

/// `K15.34`: nesting is bounded, by the block that goes too deep.
#[test]
fn nesting_is_bounded() {
    let nested = |depth: usize| format!("{}{}", "a = <".repeat(depth), ">".repeat(depth));
    terms_refused(&nested(64), "a = <", "not an attribute");
    let source = nested(65);
    let error = parse_terminology(&source, "en").unwrap_err();
    assert!(error.reason.contains("K15.34"), "{error}");
    assert_eq!(error.offset, "a = <".len() * 65 - 1);
    let error = parse_terminology(&"a = <".repeat(100_000), "en").unwrap_err();
    assert!(error.reason.contains("K15.34"), "{error}");
}

/// Each rule of `ARCHETYPE_TERMINOLOGY`, at the entry that broke it.
#[test]
fn a_value_set_or_binding_rule_is_reported_at_its_entry() {
    let terms = "term_definitions = <[\"en\"] = <
        [\"ac1\"] = <text = <\"a\">> [\"at1\"] = <text = <\"b\">>>>\n";
    for (set, at, why) in [
        (
            "[\"ac2\"] = <id = <\"ac2\"> members = <\"at1\">>",
            "\"ac2\"]",
            "VTVSID",
        ),
        (
            "[\"ac1\"] = <id = <\"ac1\"> members = <\"at9\", ...>>",
            "\"ac1\"]",
            "VTVSMD",
        ),
        (
            "[\"ac1\"] = <id = <\"ac1\"> members = <\"at1\", \"at1\">>",
            "<\"at1\", \"at1\"",
            "VTVSUQ",
        ),
        (
            "[\"ac1\"] = <id = <\"ac9\"> members = <\"at1\">>",
            "\"ac1\"]",
            "has the id `ac9`",
        ),
        (
            "[\"ac1\"] = <members = <\"at1\">>",
            "\"ac1\"]",
            "has no `id`",
        ),
        (
            "[\"ac1\"] = <id = <\"ac1\">>",
            "\"ac1\"]",
            "has no `members`",
        ),
        (
            "[\"ac1\"] = <id = <\"ac1\"> size = <\"1\">>",
            "size",
            "not an attribute of VALUE_SET",
        ),
        (
            "[\"ac1\"] = <id = <\"ac1\"> members = <>>",
            "<>",
            "expected a list of strings, found an empty block",
        ),
    ] {
        terms_refused(&format!("{terms}value_sets = <{set}>"), at, why);
    }
    for (rest, at, why) in [
        (
            "term_bindings = <[\"SNOMED-CT\"] = <[\"at1\"] = <[SNOMED-CT::1]>>>",
            "<[SNOMED-CT::1]",
            "expected the URI a binding points to, found a term code",
        ),
        ("terminology_extracts = <>", "terminology_extracts", "K15.6"),
        (
            "constraint_definitions = <>",
            "constraint_definitions",
            "not an attribute of ARCHETYPE_TERMINOLOGY",
        ),
    ] {
        terms_refused(&format!("{terms}{rest}"), at, why);
    }
}

#[test]
fn a_term_rule_is_reported_at_its_entry() {
    terms_refused("", "", "no term_definitions");
    for (value, at, why) in [
        ("<>", "term_definitions", "VOLT"),
        ("<[\"de\"] = <>>", "term_definitions", "VOLT"),
        ("<[\"en\"] = <>>", "\"en\"", "no term definitions"),
        (
            "<[\"en\"] = <[\"id1\"] = <text = <\"\">>>>",
            "\"id1\"",
            "empty text",
        ),
        (
            "<[\"en\"] = <[\"id1\"] = <description = <\"x\">>>>",
            "\"id1\"",
            "the term `id1` has no `text`",
        ),
        (
            "<[\"en\"] = <[\"id1\"] = <text = <http://x>>>>",
            "<http",
            "expected a string, found a URI",
        ),
        (
            "<[\"en\"] = <[\"id1\"] = <\"x\", \"y\">>>",
            "<\"x\", \"y\"",
            "found a list of strings",
        ),
        (
            "<text = <\"x\">>",
            "<text",
            "found an object with attributes",
        ),
        (
            "<[\"en\"] = <[\"id1\"] = <[\"a\"] = <\"x\">>>>",
            "<[\"a\"]",
            "found a keyed list",
        ),
        (
            "<[\"en\"] = <[\"id1\"] = <text = <\"a\">>> [\"de\"] = <[\"id2\"] = <text = <\"b\">>>>",
            "\"de\"",
            "VTLC",
        ),
    ] {
        terms_refused(&format!("term_definitions = {value}"), at, why);
    }
}

#[test]
fn a_language_rule_is_reported_at_its_entry() {
    language_refused("", "", "VDEOL");
    language_refused("original_language = <\"en\">", "<\"en\"", "found a string");
    for (rest, at, why) in [
        (
            "revision = <\"1\">",
            "revision",
            "not an attribute of language",
        ),
        (
            "translations = <[\"de\"] = <language = <[ISO_639-1::fr]> author = <>>>",
            "\"de\"",
            "is into `fr`",
        ),
        (
            "translations = <[\"de\"] = <author = <>>>",
            "\"de\"",
            "a translation has no `language`",
        ),
        (
            "translations = <[\"de\"] = <language = <[ISO_639-1::de]>>>",
            "\"de\"",
            "a translation has no `author`",
        ),
        (
            "translations = <[\"de\"] = <licence = <\"x\">>>",
            "licence",
            "not an attribute of TRANSLATION_DETAILS",
        ),
    ] {
        let source = format!("original_language = <[ISO_639-1::en]>\n{rest}");
        language_refused(&source, at, why);
    }
}

const DESCRIPTION: &str = r#"
    title = <"Device, long form">
    original_author = <
        ["name"] = <"A. Author">
        ["date"] = <"2026-12-24">
    >
    original_namespace = <"org.example">
    original_publisher = <"Example">
    other_contributors = <"B. Reader", "C. Reader">
    lifecycle_state = <"in_development">
    custodian_namespace = <"org.example.now">
    custodian_organisation = <"Example Now">
    copyright = <"(c) Example">
    licence = <"A licence">
    ip_acknowledgements = <["loinc"] = <"LOINC text">>
    references = <["1"] = <"A paper">>
    resource_package_uri = <"Example <http://example.org/package>">
    conversion_details = <["tool"] = <"a converter">>
    details = <
        ["en"] = <
            language = <[ISO_639-1::en]>
            purpose = <"To record a device.">
            keywords = <"device", "equipment">
            use = <"Anywhere.">
            misuse = <"Nowhere.">
            original_resource_uri = <["form"] = <"http://example.org/form">>
            other_details = <["copyright"] = <"(c) A. Translator">>
        >
        ["de"] = <
            language = <[ISO_639-1::de]>
            purpose = <"">
        >
    >
    other_details = <["note"] = <"carried">>
"#;

/// Every attribute of both classes, read by its accessor and written by
/// `serde` under its own name.
#[test]
fn a_description_section_is_read_whole() {
    let read = parse_description(DESCRIPTION).unwrap();
    assert_eq!(read.title(), Some("Device, long form"));
    assert_eq!(read.original_author()["name"], "A. Author");
    assert_eq!(read.original_author()["date"], "2026-12-24");
    assert_eq!(read.original_namespace(), Some("org.example"));
    assert_eq!(read.original_publisher(), Some("Example"));
    assert_eq!(read.other_contributors(), ["B. Reader", "C. Reader"]);
    assert_eq!(read.lifecycle_state(), "in_development");
    assert_eq!(read.custodian_namespace(), Some("org.example.now"));
    assert_eq!(read.custodian_organisation(), Some("Example Now"));
    assert_eq!(read.copyright(), Some("(c) Example"));
    assert_eq!(read.licence(), Some("A licence"));
    assert_eq!(read.ip_acknowledgements()["loinc"], "LOINC text");
    assert_eq!(read.references()["1"], "A paper");
    assert_eq!(
        read.resource_package_uri(),
        Some("Example <http://example.org/package>")
    );
    assert_eq!(read.conversion_details()["tool"], "a converter");
    assert_eq!(read.other_details()["note"], "carried");

    let en = &read.details()["en"];
    assert_eq!(en.language().code_string(), "en");
    assert_eq!(en.purpose(), "To record a device.");
    assert_eq!(en.keywords(), ["device", "equipment"]);
    assert_eq!(en.usage(), Some("Anywhere."));
    assert_eq!(en.misuse(), Some("Nowhere."));
    assert_eq!(
        en.original_resource_uri()["form"],
        "http://example.org/form"
    );
    assert_eq!(en.other_details()["copyright"], "(c) A. Translator");
    let de = &read.details()["de"];
    assert_eq!((de.purpose(), de.usage(), de.misuse()), ("", None, None));

    let json = serde_json::to_value(&read).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 16);
    assert_eq!(json["details"]["en"].as_object().unwrap().len(), 7);
    assert_eq!(json["details"]["en"]["use"], "Anywhere.");
    assert_eq!(json["details"]["de"].as_object().unwrap().len(), 2);
}

/// The least the class allows; what is not stated is absent, not invented.
#[test]
fn a_description_states_only_what_was_written() {
    let source = "original_author = <[\"name\"] = <\"A\">> lifecycle_state = <\"x\">";
    let least = parse_description(source).unwrap();
    assert_eq!(
        serde_json::to_value(&least).unwrap(),
        serde_json::json!({"original_author": {"name": "A"}, "lifecycle_state": "x"})
    );
    assert_eq!((least.title(), least.original_namespace()), (None, None));

    // openEHR writes this one both ways.
    let uri = format!("{source} resource_package_uri = <http://example.org/p>");
    assert_eq!(
        parse_description(&uri).unwrap().resource_package_uri(),
        Some("http://example.org/p")
    );
}

#[test]
fn a_description_rule_is_reported_at_its_entry() {
    let both = "original_author = <[\"name\"] = <\"A\">>\nlifecycle_state = <\"x\">\n";
    for (source, at, why) in [
        (String::new(), "", "no original_author"),
        (
            "original_author = <[\"name\"] = <\"A\">>".to_owned(),
            "",
            "no lifecycle_state",
        ),
        (both.replace("\"x\"", "\"\""), "", "no lifecycle_state"),
        (
            "original_author = <> lifecycle_state = <\"x\">".to_owned(),
            "",
            "no original_author",
        ),
        (
            format!("{both}revision = <\"1\">"),
            "revision",
            "not an attribute of RESOURCE_DESCRIPTION",
        ),
        (
            format!("{both}resource_package_uri = <[a::b]>"),
            "<[a::b]>",
            "expected a string or a URI",
        ),
        // ADL 2's own example writes a date here; the class says text.
        (both.replace("\"A\"", "2003-08-03"), "2003", "date"),
    ] {
        refused(&parse_description(&source).unwrap_err(), &source, at, why);
    }
    for (item, at, why) in [
        ("purpose = <\"p\">", "\"en\"", "has no `language`"),
        ("language = <[ISO_639-1::en]>", "\"en\"", "has no `purpose`"),
        (
            "language = <[ISO_639-1::fr]> purpose = <\"p\">",
            "\"en\"",
            "is in `fr`",
        ),
        ("copyright = <\"c\">", "copyright", "ADL 2 states it once"),
        (
            "licence = <\"c\">",
            "licence",
            "not an attribute of RESOURCE_DESCRIPTION_ITEM",
        ),
    ] {
        let source = format!("{both}details = <[\"en\"] = <{item}>>");
        refused(&parse_description(&source).unwrap_err(), &source, at, why);
    }
}

#[test]
fn annotations_keep_languages_paths_and_tags() {
    let source = r#"
        documentation = <
            ["en"] = <
                ["/items[id2]"] = <["note"] = <"First\nline"> ["label"] = <"Serial">>
                ["/subject"] = <["note"] = <"Unconstrained">>
            >
            ["fr"] = <["/items[id2]"] = <["label"] = <"S\u00e9rie">>>
            ["de"] = <["/"] = <>>
            ["it"] = <>
        >
    "#;
    let annotations = parse_annotations(source).unwrap();
    let json = serde_json::json!({"documentation": {
        "en": {"/items[id2]": {"note": "First\nline", "label": "Serial"},
               "/subject": {"note": "Unconstrained"}},
        "fr": {"/items[id2]": {"label": "Série"}},
        "de": {"/": {}},
        "it": {}
    }});
    assert_eq!(serde_json::to_value(&annotations).unwrap(), json);
    assert_eq!(
        serde_json::from_value::<ResourceAnnotations>(json).unwrap(),
        annotations
    );
    assert_eq!(
        parse_annotations("documentation = <>").unwrap(),
        ResourceAnnotations {
            documentation: std::collections::BTreeMap::new()
        }
    );
}

#[test]
fn annotations_refuse_unknown_groups_and_wrong_shapes() {
    let empty = "-- no group\n";
    let missing = parse_annotations(empty).unwrap_err();
    assert_eq!(missing.offset, empty.len());
    assert!(missing.reason.contains("documentation"));
    for (source, at, why) in [
        ("items = <>", "items", "items"),
        ("documentation = <>; other = <>", "other", "other"),
        ("documentation = <> !", "!", "attribute name"),
        (r#"documentation = <"en">"#, r#"<"en">"#, "language"),
        (r#"documentation = <["en"] = <path = <>>>"#, "<path", "path"),
        (
            r#"documentation = <["en"] = <["/"] = <note = <>>>>"#,
            "<note",
            "keyed",
        ),
        (
            r#"documentation = <["fr"] = <["/"] = <["é"] = <"a","b">>>>"#,
            r#"<"a""#,
            "a string",
        ),
    ] {
        refused(&parse_annotations(source).unwrap_err(), source, at, why);
    }
}

#[test]
fn annotation_keys_are_unique_at_every_level() {
    for (source, repeated) in [
        ("documentation = <> documentation = <>", "documentation"),
        (r#"documentation = <["en"] = <> ["en"] = <>>"#, r#""en""#),
        (
            r#"documentation = <["en"] = <["/"] = <> ["/"] = <>>>"#,
            r#""/""#,
        ),
        (
            r#"documentation = <["en"] = <["/"] = <["é"] = <"a"> ["é"] = <"b">>>>"#,
            r#""é""#,
        ),
    ] {
        let error = parse_annotations(source).unwrap_err();
        assert_eq!(error.offset, source.rfind(repeated).unwrap());
        assert!(error.reason.contains("VOKU"));
    }
    for json in [
        r#"{"documentation":{},"documentation":{}}"#,
        r#"{"documentation":{"en":{},"en":{}}}"#,
        r#"{"documentation":{"en":{"/":{},"/":{}}}}"#,
        r#"{"documentation":{"en":{"/":{"label":"one","label":"two"}}}}"#,
        "{}",
    ] {
        assert!(
            serde_json::from_str::<ResourceAnnotations>(json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn annotations_ignore_unmodelled_json_members_but_require_documentation() {
    let json = r#"{"_type":"RESOURCE_ANNOTATIONS","documentation":{},"extra":1,"extra":2}"#;
    let annotations: ResourceAnnotations = serde_json::from_str(json).unwrap();
    assert_eq!(
        serde_json::to_string(&annotations).unwrap(),
        r#"{"documentation":{}}"#
    );
    assert!(serde_json::from_str::<ResourceAnnotations>(r#"{"items":{}}"#).is_err());
}

#[test]
fn component_terminologies_are_read_by_archetype_id() {
    let source = r#"
        component_terminologies = <
            ["openEHR-EHR-CLUSTER.device.v1.0.0"] = <
                term_definitions = <
                    ["en"] = <
                        ["id1"] = <text = <"Device">>
                        ["at2"] = <text = <"Pump">>
                        ["ac1"] = <text = <"Devices">>
                    >
                    ["de"] = <
                        ["id1"] = <text = <"Gerät">>
                        ["at2"] = <text = <"Pumpe">>
                        ["ac1"] = <text = <"Geräte">>
                    >
                >
                value_sets = <
                    ["ac1"] = <id = <"ac1"> members = <"at2">>
                >
                term_bindings = <
                    ["SNOMED-CT"] = <["at2"] = <http://snomed.info/id/462894001>>
                >
            >
            ["openEHR-EHR-CLUSTER.note.v1.0.0"] = <
                term_definitions = <
                    ["en"] = <
                        ["id1"] = <text = <"Note">>
                    >
                >
            >
        >
    "#;
    let components = parse_component_terminologies(source, "en").unwrap();
    assert_eq!(components.len(), 2);
    let device = &components["openEHR-EHR-CLUSTER.device.v1.0.0"];
    assert_eq!(
        device.definition("id1").map(TermDefinition::text),
        Some("Device")
    );
    assert_eq!(
        device.definition_in("de", "at2").map(TermDefinition::text),
        Some("Pumpe")
    );
    assert!(device.value_set("ac1").unwrap().contains("at2"));
    assert_eq!(
        device.bindings()["SNOMED-CT"]["at2"],
        "http://snomed.info/id/462894001"
    );
    assert_eq!(
        components["openEHR-EHR-CLUSTER.note.v1.0.0"]
            .definition("id1")
            .map(TermDefinition::text),
        Some("Note")
    );
    assert!(
        parse_component_terminologies("component_terminologies = <>", "en")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn component_terminologies_refuse_unknown_groups_empty_keys_and_invalid_entries() {
    let empty = "-- no group\n";
    let missing = parse_component_terminologies(empty, "en").unwrap_err();
    assert_eq!(missing.offset, empty.len());
    assert!(missing.reason.contains("component_terminologies"));

    for (source, at, why) in [
        (
            "terminology_extracts = <>",
            "terminology_extracts",
            "not implemented",
        ),
        ("other = <>", "other", "OPERATIONAL_TEMPLATE"),
        (
            r#"component_terminologies = <"x">"#,
            r#"<"x">"#,
            "archetype id",
        ),
        (
            r#"component_terminologies = <[""] = <term_definitions = <["en"] = <["id1"] = <text = <"X">>>>>>"#,
            r#""""#,
            "must not be empty",
        ),
        (
            r#"component_terminologies = <["openEHR-EHR-CLUSTER.a.v1"] = <"bad">>"#,
            r#"<"bad">"#,
            "ARCHETYPE_TERMINOLOGY",
        ),
        (
            r#"component_terminologies = <["openEHR-EHR-CLUSTER.a.v1"] = <term_bindings = <>>>"#,
            r#""openEHR-EHR-CLUSTER.a.v1""#,
            "no term_definitions",
        ),
        (
            r#"component_terminologies = <["openEHR-EHR-CLUSTER.a.v1"] = <term_definitions = <["de"] = <["id1"] = <text = <"X">>>>>>"#,
            "term_definitions",
            "VOLT",
        ),
        (
            r#"component_terminologies = <["openEHR-EHR-CLUSTER.a.v1"] = <> ["openEHR-EHR-CLUSTER.a.v1"] = <>>"#,
            r#"["openEHR-EHR-CLUSTER.a.v1"] = <>"#,
            "VOKU",
        ),
    ] {
        let error = parse_component_terminologies(source, "en").unwrap_err();
        if why == "VOKU" {
            assert_eq!(
                error.offset,
                source.rfind(r#""openEHR-EHR-CLUSTER.a.v1""#).unwrap()
            );
            assert!(error.reason.contains("VOKU"), "{error}");
        } else {
            refused(&error, source, at, why);
        }
    }
}

#[test]
fn a_whole_adl2_document_is_read() {
    let full = r#"archetype (adl_version=2.0.6; rm_release=1.1.0)
    openEHR-EHR-CLUSTER.device-pump.v1.0.0

specialize
    openEHR-EHR-CLUSTER.device.v1

language
    original_language = <[ISO_639-1::en]>

description
    original_author = <["name"] = <"A. Author">>
    lifecycle_state = <"unmanaged">

definition
    CLUSTER[id1.1]

terminology
    term_definitions = <
        ["en"] = <
            ["id1.1"] = <text = <"Pump">>
        >
    >

annotations
    documentation = <
        ["en"] = <
            ["/"] = <["note"] = <"Infusion pump">>
        >
    >

component_terminologies
    component_terminologies = <
        ["openEHR-EHR-CLUSTER.sub.v1.0.0"] = <
            term_definitions = <
                ["en"] = <
                    ["id1"] = <text = <"Sub">>
                >
            >
        >
    >
"#;
    let doc = parse_adl2(full).unwrap();
    assert_eq!(
        doc.archetype.archetype_id().to_string(),
        "openEHR-EHR-CLUSTER.device-pump.v1.0.0"
    );
    assert_eq!(
        doc.archetype.parent_archetype_id().unwrap().to_string(),
        "openEHR-EHR-CLUSTER.device.v1"
    );
    assert_eq!(doc.languages.original_language().code_string(), "en");
    assert_eq!(
        doc.description.as_ref().unwrap().lifecycle_state(),
        "unmanaged"
    );
    assert_eq!(
        doc.annotations.as_ref().unwrap().documentation["en"]["/"]["note"],
        "Infusion pump"
    );
    assert_eq!(
        doc.component_terminologies.as_ref().unwrap()["openEHR-EHR-CLUSTER.sub.v1.0.0"]
            .definition("id1")
            .map(TermDefinition::text),
        Some("Sub")
    );

    // Minimal document with only required sections.
    let minimal = "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\n\
        language\n    original_language = <[ISO_639-1::en]>\n\
        definition\n    CLUSTER[id1]\n\
        terminology\n    term_definitions = <[\"en\"] = <[\"id1\"] = <text = <\"Device\">>>>\n";
    let doc = parse_adl2(minimal).unwrap();
    assert!(doc.archetype.parent_archetype_id().is_none());
    assert!(doc.description.is_none());
    assert!(doc.annotations.is_none());
    assert!(doc.component_terminologies.is_none());
}

/// Metadata that is refused constrains no record. The archetype is read, and the
/// refusal is there to see (`K15.49`).
#[test]
fn refused_metadata_is_reported_and_the_archetype_kept() {
    let good = "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\n\
        language\n    original_language = <[ISO_639-1::en]>\n\
        description\n    original_author = <[\"name\"] = <\"A\">>\n    lifecycle_state = <\"draft\">\n\
        definition\n    CLUSTER[id1]\n\
        terminology\n    term_definitions = <[\"en\"] = <[\"id1\"] = <text = <\"Device\">>>>\n\
        annotations\n    documentation = <[\"en\"] = <[\"/\"] = <[\"a\"] = <\"b\">>>>\n";
    let whole = parse_adl2(good).unwrap();
    assert_eq!(whole.refused_metadata, []);
    let (no_description, no_annotations) = ("lifecycle_state", "documentation");
    for (bad, description, annotations) in [
        (vec![no_description], false, true),
        (vec![no_annotations], true, false),
        (vec![no_description, no_annotations], false, false),
    ] {
        let source = bad.iter().fold(good.to_owned(), |source, name| {
            source.replace(name, &format!("bad_{name}"))
        });
        let read = parse_adl2(&source).unwrap();
        assert_eq!(read.archetype, whole.archetype);
        assert_eq!(read.description.is_some(), description, "{source}");
        assert_eq!(read.annotations.is_some(), annotations, "{source}");
        let places: Vec<_> = read.refused_metadata.iter().map(|e| e.offset).collect();
        let expected: Vec<_> = bad
            .iter()
            .map(|name| source.find(&format!("bad_{name}")).unwrap())
            .collect();
        assert_eq!(places, expected, "{source}");
    }
}

#[test]
fn parse_adl2_refuses_rules_repeated_and_missing_sections() {
    let base = "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\n\
        language\n    original_language = <[ISO_639-1::en]>\n\
        definition\n    CLUSTER[id1]\n\
        terminology\n    term_definitions = <[\"en\"] = <[\"id1\"] = <text = <\"Device\">>>>\n";

    // Unimplemented rule construct (`matches`) is refused by name at its file-relative offset (`K15.10`).
    let with_rules = format!("{base}rules\n    /items[id1] matches {{1..5}}\n");
    let err = parse_adl2(&with_rules).unwrap_err();
    assert_eq!(err.offset, with_rules.find("matches").unwrap());
    assert!(err.reason.contains("matches"), "{err}");

    // Repeated section is refused at the second keyword's offset.
    let repeated = format!("{base}language\n    original_language = <[ISO_639-1::en]>\n");
    let err = parse_adl2(&repeated).unwrap_err();
    assert_eq!(err.offset, base.len());
    assert!(err.reason.contains("repeated `language`"), "{err}");

    // Missing required sections.
    for (doc, missing) in [
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\n",
            "language",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\nlanguage\n    original_language = <[ISO_639-1::en]>\n",
            "definition",
        ),
        (
            "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\nlanguage\n    original_language = <[ISO_639-1::en]>\ndefinition\n    CLUSTER[id1]\n",
            "terminology",
        ),
    ] {
        let err = parse_adl2(doc).unwrap_err();
        assert_eq!(err.offset, doc.len());
        assert!(err.reason.contains(missing), "{err}");
    }

    // Section errors keep file-relative byte offsets.
    for (source, marker) in [
        (base.replace("original_language", "bad_lang"), "bad_lang"),
        (base.replace("CLUSTER[id1]", "CLUSTER[bad]"), "bad]"),
        (base.replace("term_definitions", "bad_term"), "bad_term"),
        (
            format!("{base}component_terminologies\n    bad_comp = <>\n"),
            "bad_comp",
        ),
    ] {
        let err = parse_adl2(&source).unwrap_err();
        assert_eq!(err.offset, source.find(marker).unwrap(), "{source}");
    }

    // Archetype-wide error (root RM class does not match HRID).
    let wrong_class = base.replace("CLUSTER[id1]", "ELEMENT[id1]");
    let err = parse_adl2(&wrong_class).unwrap_err();
    assert_eq!(err.offset, 0);
    assert!(err.reason.contains("VARDT"), "{err}");
}
