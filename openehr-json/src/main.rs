//! The `openehr-json` command line. Everything it does is
//! [`openehr_json::cli::run`], where tests can reach it; this file is not
//! measured by coverage, so it holds nothing to measure.

fn main() {
    std::process::exit(openehr_json::cli::run(
        std::env::args_os().skip(1),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        &mut std::io::stdin().lock(),
    ));
}
