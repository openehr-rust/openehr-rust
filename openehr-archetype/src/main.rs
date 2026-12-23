//! The `openehr-archetype` command.
//!
//! Every decision is in [`openehr_archetype::cli::run`], behind injectable
//! writers, so the tests reach all of it; this file only connects that
//! function to the process (`FC2`).

#![forbid(unsafe_code)]

fn main() {
    let code = openehr_archetype::cli::run(
        std::env::args_os().skip(1),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    std::process::exit(code);
}
