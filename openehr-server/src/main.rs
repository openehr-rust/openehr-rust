//! The `openehr-server` binary: every decision is [`openehr_server::cli::run`]'s,
//! which the tests reach; this file only connects it to the process and, for
//! `serve` and Axa's own commands, to [`openehr_axa::app::run`], exactly as
//! `openehr-axa`'s `main` does (`FC7`).

#![forbid(unsafe_code)]

use std::process::ExitCode;

use openehr_server::cli::{self, Next};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let command = match cli::run(&args, &|name| std::env::var_os(name), &mut out, &mut err) {
        Next::Exit(status) => return ExitCode::from(status),
        Next::Serve => cli::serve_cli(),
        // Axa reads the process's own arguments, names this binary in `--help`,
        // and refuses a command that destroys data outside development.
        Next::Delegate => axa::cli::parse(
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION"),
            env!("CARGO_PKG_DESCRIPTION"),
        ),
    };
    match openehr_axa::app::run(command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("openehr-server: {error}");
            ExitCode::FAILURE
        }
    }
}
