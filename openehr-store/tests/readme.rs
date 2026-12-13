//! `README.md`'s fragment, compiled (`lib:A-124`). `scripts/check-docs.py`
//! fails if the fragment and the function below differ other than in
//! whitespace.
//!
//! Compiled, not run: running it needs a `Store`, and every implementation
//! lives in an engine crate this one may not depend on. `openehr-sqlite`'s
//! own tests run the executor against a real database.

#![allow(dead_code)]

fn run_it(store: &impl openehr_store::Store, ehr_id: &str) -> openehr_store::Result<()> {
    use openehr_store::aql::execute;
    use std::collections::HashMap;

    let query = "
        SELECT c/name/value AS name
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
        LIMIT 10
    "
    .parse()?;
    let mut params = HashMap::new();
    params.insert(
        "ehrUid".to_owned(),
        openehr::aql::Literal::String(ehr_id.to_owned()),
    );
    let result = execute(store, &query, &params)?;
    println!("{} row(s)", result.rows.len());
    Ok(())
}
