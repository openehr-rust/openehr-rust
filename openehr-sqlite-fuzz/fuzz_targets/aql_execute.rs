#![no_main]
//! The bounded AQL executor over a real store (`db:T11.9`, `db:D-51`).
//!
//! A query is a caller's text. Executing any that parses must not panic, must
//! answer in the shape it announced, and a refusal must not repeat a parameter's
//! value (`lib:X11.7`, `db:D-50`).
//!
//! It is in this crate because the executor needs a store to run over, and the
//! property is driven from nowhere else (`W0.26`).

#![forbid(unsafe_code)]

use std::collections::HashMap;

use libfuzzer_sys::fuzz_target;
use openehr::aql::{AqlQuery, Literal};
use openehr_sqlite::SqliteStore;
use openehr_store::{Store as _, aql, conformance};

const CANARY: &str = "Zyxwv-Canary-Patient";
const CONTRIBUTION: &str = "22222222-3333-4444-5555-666666666666";

/// One record with a created and an amended composition.
fn store() -> SqliteStore {
    let mut store = SqliteStore::in_memory().expect("open");
    store.install().expect("install");
    let ehr = conformance::sample_ehr();
    let ehr_id = ehr.ehr_id().clone();
    store.create_ehr(&ehr).expect("ehr");
    store
        .create_contribution(
            &ehr_id,
            &conformance::sample_contribution(CONTRIBUTION, &[1, 2]),
        )
        .expect("contribution");
    for (n, preceding) in [(1, None), (2, Some(1))] {
        let version = conformance::sample_version(n, preceding, n * 5);
        store
            .commit_composition(
                &ehr_id,
                &conformance::in_contribution(&version, CONTRIBUTION),
                CONTRIBUTION,
            )
            .expect("composition");
    }
    store
}

thread_local! {
    // Built once: queries only read it.
    static STORE: SqliteStore = store();
}

fuzz_target!(|text: &str| {
    let Ok(query) = text.parse::<AqlQuery>() else {
        return;
    };
    let ehr_id = conformance::sample_ehr().ehr_id().to_string();
    let params: HashMap<String, Literal> = query
        .parameters()
        .into_iter()
        .map(|name| {
            let name = name.to_string();
            let value = if name == "ehrUid" {
                ehr_id.clone()
            } else {
                CANARY.to_owned()
            };
            (name, Literal::String(value))
        })
        .collect();

    STORE.with(|store| match aql::execute(store, &query, &params) {
        Ok(result) => {
            for row in &result.rows {
                assert_eq!(row.len(), result.columns.len(), "a row of the wrong width");
            }
            if let Some(limit) = query.limit {
                assert!(
                    u64::try_from(result.rows.len()).is_ok_and(|rows| rows <= limit),
                    "more rows than LIMIT"
                );
            }
        }
        // A query that spells the canary out itself is naming an identifier.
        Err(error) => assert!(
            text.contains(CANARY) || !error.to_string().contains(CANARY),
            "a refusal repeated a parameter value: {error}"
        ),
    });
});
