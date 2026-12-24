#![no_main]
//! Archetype text: the cADL definition parser, both ADL header readers, and
//! ADL 2's `language`, `description` and `terminology` sections (`db:T11.9`, `db:D-51`).
//!
//! Archetypes are files from outside the process. The first obligation is that
//! none of them can end it: `lib:A-98` was a stack overflow here.

#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use openehr::am::{
    ArchetypeHrid, parse_adl2_header, parse_adl14_header, parse_definition, parse_description,
    parse_language, parse_terminology,
};

fuzz_target!(|text: &str| {
    // An error names a place in the text it was given, and the same text gives
    // the same answer.
    let definition = parse_definition(text);
    if let Err(error) = &definition {
        assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        );
    }
    assert_eq!(parse_definition(text).is_ok(), definition.is_ok());

    if let Err(error) = parse_adl2_header(text) {
        assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        );
    }
    if let Err(error) = parse_adl14_header(text) {
        assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        );
    }

    if let Err(error) = parse_language(text) {
        assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        );
    }
    if let Err(error) = parse_description(text) {
        assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        );
    }
    match parse_terminology(text, "en") {
        Err(error) => assert!(
            error.offset <= text.len(),
            "offset past the end of the source"
        ),
        // Every code listed has its definition, in every language.
        Ok(terminology) => {
            for language in terminology.languages() {
                for code in terminology.codes() {
                    assert!(terminology.definition_in(language, code).is_some());
                }
            }
        }
    }

    // The human-readable identifier on a header's first line.
    if let Ok(id) = text.parse::<ArchetypeHrid>() {
        assert_eq!(id.to_string().parse::<ArchetypeHrid>().ok(), Some(id));
    }
});
