//! `hmap`: reads a repo map, markdown pages with diagrams that are linked to the code
//! they describe, in a zellij session of its own.

mod app;
mod diagram;
mod drift;
mod expand;
mod layout;
mod map;
mod page;
mod pick;
mod session;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::map::{INDEX, Map};
use crate::session::{Agent, Profile, Start};

const USAGE: &str = "\
usage:
  hmap [<dir>] --map <location> [--profile <hobby|work>] [--agent <claude|vibe>]
                                       explore <dir> (default: the current directory) with
                                       the map at <location>, in the zellij session
                                       hmap-<directory name>, creating it when absent;
                                       the agent is Claude on the hobby account unless
                                       told otherwise, or Vibe (hobby only), and writes
                                       the first page when the map has none
  hmap view [<dir>] --map <location>   the viewer itself, which that session runs
  hmap check [<dir>] --map <location>  list every link, diagram and page that does not
                                       hold, and every page that is behind the committed
                                       code; exits 1 when there is one

A map is a directory of markdown pages that starts with index.md.";

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Enter(Profile, Agent),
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
    let (mut mode, rest) = match args.split_first() {
        Some((first, rest)) if first == "view" => (Mode::View, rest),
        Some((first, rest)) if first == "check" => (Mode::Check, rest),
        _ => (Mode::Enter(Profile::Hobby, Agent::Claude), args),
    };
    let mut dir = None;
    let mut location = None;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        if arg == "--map" {
            location = rest.next().map(PathBuf::from);
        } else if let (Mode::Enter(profile, _), "--profile") = (&mut mode, arg.as_str()) {
            *profile = rest
                .next()
                .and_then(|name| Profile::from_name(name))
                .ok_or("--profile takes hobby or work")?;
        } else if let (Mode::Enter(_, agent), "--agent") = (&mut mode, arg.as_str()) {
            *agent = rest
                .next()
                .and_then(|name| Agent::from_name(name))
                .ok_or("--agent takes claude or vibe")?;
        } else if arg.starts_with('-') || dir.is_some() {
            return Err(format!("unexpected argument {arg}"));
        } else {
            dir = Some(PathBuf::from(arg));
        }
    }
    let location = location.ok_or("--map <location> is missing")?;
    if mode == Mode::Enter(Profile::Work, Agent::Vibe) {
        return Err("Vibe runs on the hobby account only".to_string());
    }
    Ok((mode, dir.unwrap_or_else(|| PathBuf::from(".")), location))
}

fn run(mode: &Mode, dir: &Path, location: &Path) -> Result<ExitCode, String> {
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let dir = real(dir)?;
    if matches!(mode, Mode::Enter(..)) {
        std::fs::create_dir_all(location).map_err(|e| format!("{}: {e}", location.display()))?;
    }
    let location = real(location)?;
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
        Mode::Enter(profile, agent) => {
            let program = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
            let checker = format!(
                "{} check {} --map {}",
                program.display(),
                dir.display(),
                location.display()
            );
            let guide = expand::guide(&dir, &location, &checker);
            let first_page = expand::first_page(&map);
            let start = Start {
                agent: *agent,
                profile: *profile,
                guide: &guide,
                prompt: (!map.pages.contains_key(INDEX)).then_some(first_page.as_str()),
            };
            session::enter(&dir, &location, &start)?;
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
        let hobby = Mode::Enter(Profile::Hobby, Agent::Claude);
        let here = (hobby, PathBuf::from("."), PathBuf::from("m"));
        assert_eq!(parsed(&["--map", "m"]), Ok(here));
        let there = (Mode::Check, PathBuf::from("d"), PathBuf::from("m"));
        assert_eq!(parsed(&["check", "d", "--map", "m"]), Ok(there));
        assert!(parsed(&["d"]).is_err());
        assert!(parsed(&["d", "e", "--map", "m"]).is_err());
    }

    #[test]
    fn an_account_is_chosen_only_where_claude_is_started() {
        let work = (
            Mode::Enter(Profile::Work, Agent::Claude),
            PathBuf::from("."),
            PathBuf::from("m"),
        );
        assert_eq!(parsed(&["--profile", "work", "--map", "m"]), Ok(work));
        assert!(parsed(&["--map", "m", "--profile", "other"]).is_err());
        assert!(parsed(&["--map", "m", "--profile"]).is_err());
        assert!(parsed(&["view", "--map", "m", "--profile", "work"]).is_err());
    }

    #[test]
    fn vibe_is_chosen_only_where_the_agent_is_started_and_only_for_hobby() {
        let vibe = (
            Mode::Enter(Profile::Hobby, Agent::Vibe),
            PathBuf::from("."),
            PathBuf::from("m"),
        );
        assert_eq!(parsed(&["--agent", "vibe", "--map", "m"]), Ok(vibe));
        assert!(parsed(&["--map", "m", "--agent", "other"]).is_err());
        assert!(parsed(&["--map", "m", "--agent", "vibe", "--profile", "work"]).is_err());
        assert!(parsed(&["check", "--map", "m", "--agent", "vibe"]).is_err());
    }
}
