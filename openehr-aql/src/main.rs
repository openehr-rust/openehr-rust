//! The `openehr-aql` binary: one call into [`openehr_aql::cli::run`], where
//! all of its behaviour lives and is tested (`FC2`).

#![forbid(unsafe_code)]

fn main() {
    let status = openehr_aql::cli::run(
        std::env::args_os().skip(1),
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    std::process::exit(status);
}
