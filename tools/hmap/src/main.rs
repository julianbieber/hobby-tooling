//! `hmap`: reads a repo map, markdown pages with diagrams that are linked to the code
//! they describe, in a zellij session of its own.

mod app;
mod diagram;
mod expand;
mod layout;
mod map;
mod page;
mod session;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::map::Map;

const USAGE: &str = "\
usage:
  hmap [<dir>] --map <location>        explore <dir> (default: the current directory) with
                                       the map at <location>, in the zellij session
                                       hmap-<directory name>, creating it when absent
  hmap view [<dir>] --map <location>   the viewer itself, which that session runs
  hmap check [<dir>] --map <location>  list every link, diagram and page that does not
                                       hold; exits 1 when there is one

A map is a directory of markdown pages that starts with index.md.";

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Enter,
    View,
    Check,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .without_time()
        .with_target(false)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "-h" | "--help" | "help"))
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let (mode, dir, location) = match parse(&args) {
        Ok(parsed) => parsed,
        Err(message) => {
            tracing::error!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&mode, &dir, &location) {
        Ok(code) => code,
        Err(message) => {
            tracing::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn parse(args: &[String]) -> Result<(Mode, PathBuf, PathBuf), String> {
    let (mode, rest) = match args.split_first() {
        Some((first, rest)) if first == "view" => (Mode::View, rest),
        Some((first, rest)) if first == "check" => (Mode::Check, rest),
        _ => (Mode::Enter, args),
    };
    let mut dir = None;
    let mut location = None;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        if arg == "--map" {
            location = rest.next().map(PathBuf::from);
        } else if arg.starts_with('-') || dir.is_some() {
            return Err(format!("unexpected argument {arg}"));
        } else {
            dir = Some(PathBuf::from(arg));
        }
    }
    let location = location.ok_or("--map <location> is missing")?;
    Ok((mode, dir.unwrap_or_else(|| PathBuf::from(".")), location))
}

fn run(mode: &Mode, dir: &Path, location: &Path) -> Result<ExitCode, String> {
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let (dir, location) = (real(dir)?, real(location)?);
    let map = Map::load(&dir, &location)?;
    match mode {
        Mode::View => app::run(map)?,
        Mode::Check => {
            let found = map.check();
            for line in &found {
                println!("{line}");
            }
            if !found.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Mode::Enter => {
            let program = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
            let checker = format!(
                "{} check {} --map {}",
                program.display(),
                dir.display(),
                location.display()
            );
            let guide = expand::guide(&dir, &location, &checker);
            session::enter(&dir, &location, &guide)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<(Mode, PathBuf, PathBuf), String> {
        parse(&args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_map_location_is_required_and_the_directory_is_not() {
        let here = (Mode::Enter, PathBuf::from("."), PathBuf::from("m"));
        assert_eq!(parsed(&["--map", "m"]), Ok(here));
        let there = (Mode::Check, PathBuf::from("d"), PathBuf::from("m"));
        assert_eq!(parsed(&["check", "d", "--map", "m"]), Ok(there));
        assert!(parsed(&["d"]).is_err());
        assert!(parsed(&["d", "e", "--map", "m"]).is_err());
    }
}
