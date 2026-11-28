//! `hlib`: the research library, a view over every project's research cards that runs
//! in a zellij session of its own.

mod index;
mod session;
mod tui;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
  hlib        attach to the `hlib` zellij session, creating it when absent
  hlib tui    the library screen itself (the pane that session runs)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => session::enter(),
        ["tui"] => tui::run(),
        ["-h" | "--help" | "help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hlib: {e}");
            ExitCode::FAILURE
        }
    }
}
