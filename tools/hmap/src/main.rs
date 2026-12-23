//! `hmap`: reads a repo map, markdown pages with diagrams that are linked to the code
//! they describe, in a zellij session of its own.

mod app;
mod board;
mod catalog;
mod diagram;
mod diff;
mod drift;
mod expand;
mod job;
mod layout;
mod list;
mod map;
mod notes;
mod offer;
mod page;
mod pick;
mod record;
mod session;
mod tasks;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::diff::{NOTES, Pointer, Subject};
use crate::job::Job;
use crate::map::{INDEX, Map};
use crate::record::Record;
use crate::session::{Account, Start};

const USAGE: &str = "\
usage:
  hmap [<dir>] --map <location> [--profile <hobby|work>] [--agent <claude|vibe>]
                                       explore <dir> (default: the current directory) with
                                       the map at <location>, in the zellij session
                                       hmap-<directory name>, creating it when absent;
                                       the agent is the one recorded in the map, else
                                       Claude on the hobby account; Vibe is hobby only.
                                       It writes the first page when the map has none
       [--diff <worktree|branch|number>]
                                       read the map against that worktree, branch or pull
                                       request: main's pages with notes on what it changes.
                                       The pages stay as they are; also for view and check
  hmap view [<dir>] --map <location>   the viewer itself, which that session runs
  hmap check [<dir>] --map <location>  list every link, diagram and page that does not
                                       hold, and every page that is behind the committed
                                       code; exits 1 when there is one
  hmap list <maps> [--projects <dir>]...
                                       every map in the directory <maps>, one directory
                                       each: open, refresh and make maps from there, and
                                       point them at a branch; new ones are offered for
                                       the directories in <dir>

A map is a directory of markdown pages that starts with index.md.";

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Enter(Option<Account>),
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
    if let Some((_, rest)) = args.split_first().filter(|(first, _)| *first == "list") {
        let done = match parse_list(rest) {
            Ok((maps, projects)) => list_maps(&maps, &projects),
            Err(message) => {
                tracing::error!("{message}\n{USAGE}");
                return ExitCode::from(2);
            }
        };
        return match done {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                tracing::error!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    let asked = match parse(&args) {
        Ok(parsed) => parsed,
        Err(message) => {
            tracing::error!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&asked) {
        Ok(code) => code,
        Err(message) => {
            tracing::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Asked {
    mode: Mode,
    dir: PathBuf,
    location: PathBuf,
    diff: Option<String>,
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let (mode, rest) = match args.split_first() {
        Some((first, rest)) if first == "view" => (Mode::View, rest),
        Some((first, rest)) if first == "check" => (Mode::Check, rest),
        _ => (Mode::Enter(None), args),
    };
    let is_entered = mode == Mode::Enter(None);
    let mut dir = None;
    let mut location = None;
    let mut diff = None;
    let (mut profile, mut agent) = (None, None);
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--map" => location = rest.next().map(PathBuf::from),
            "--diff" => {
                let named = rest.next().filter(|name| !name.starts_with('-'));
                diff = Some(named.ok_or("--diff takes a worktree, a branch or a number")?);
            }
            "--profile" if is_entered => {
                let named = rest.next().and_then(|name| Account::from_name(name));
                profile = Some(
                    named
                        .filter(|a| *a != Account::Vibe)
                        .ok_or("--profile takes hobby or work")?,
                );
            }
            "--agent" if is_entered => match rest.next().map(String::as_str) {
                Some("claude") => agent = Some(Account::Hobby),
                Some("vibe") => agent = Some(Account::Vibe),
                _ => return Err("--agent takes claude or vibe".to_string()),
            },
            _ if arg.starts_with('-') || dir.is_some() => {
                return Err(format!("unexpected argument {arg}"));
            }
            _ => dir = Some(PathBuf::from(arg)),
        }
    }
    let location = location.ok_or("--map <location> is missing")?;
    let account = match (profile, agent) {
        (Some(Account::Work), Some(Account::Vibe)) => {
            return Err("Vibe runs on the hobby account only".to_string());
        }
        (_, Some(Account::Vibe)) => Some(Account::Vibe),
        (profile, agent) => profile.or(agent),
    };
    let mode = if is_entered {
        Mode::Enter(account)
    } else {
        mode
    };
    Ok(Asked {
        mode,
        dir: dir.unwrap_or_else(|| PathBuf::from(".")),
        location,
        diff: diff.cloned(),
    })
}

fn parse_list(args: &[String]) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let mut maps = None;
    let mut projects = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--projects" {
            let dir = rest.next().ok_or("--projects takes a directory")?;
            projects.push(PathBuf::from(dir));
        } else if arg.starts_with('-') || maps.is_some() {
            return Err(format!("unexpected argument {arg}"));
        } else {
            maps = Some(PathBuf::from(arg));
        }
    }
    Ok((
        maps.ok_or("the directory of the maps is missing")?,
        projects,
    ))
}

fn real(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn list_maps(maps: &Path, projects: &[PathBuf]) -> Result<(), String> {
    let projects: Result<Vec<PathBuf>, String> = projects.iter().map(|p| real(p)).collect();
    list::run(real(maps)?, projects?)
}

fn find_diff(dir: &Path, location: &Path, named: &str, make: bool) -> Result<PathBuf, String> {
    if let Some(known) = diff::locations(location).remove(named) {
        return Ok(known);
    }
    if !make {
        return Err(format!("the map has no diff called {named}"));
    }
    let pointer = if let Ok(number) = named.trim_start_matches('#').parse() {
        diff::pr(dir, number)?.pointer()
    } else {
        let worktrees = offer::worktrees(dir)?;
        let path = Path::new(named).canonicalize().ok();
        let found = worktrees.into_iter().find(|w| {
            w.branch.as_deref() == Some(named)
                || path.as_ref().is_some_and(|p| p.starts_with(&w.root))
        });
        let found = found.ok_or_else(|| {
            format!(
                "{named} is no worktree of {} and no branch checked out in one",
                dir.display()
            )
        })?;
        Pointer {
            label: found.label(),
            subject: Subject::Checkout(found.root),
        }
    };
    let at = diff::create(location, &pointer)?;
    diff::fetch(dir, &at)?;
    Ok(at)
}

fn enter(map: &Map, account: Option<Account>) -> Result<(), String> {
    let recorded = Record::read(&map.location);
    let account = account
        .or(recorded.as_ref().map(|r| r.account))
        .unwrap_or_default();
    if recorded.is_none() {
        let dir = map.dir.clone();
        Record { dir, account }.write(&map.location)?;
    }
    let (guide, _) = expand::standing(map)?;
    let prompt = match &map.diff {
        Some(diff) => {
            let is_written = diff.files.is_empty()
                || diff.pages.contains_key(NOTES)
                || Job::read(&diff.location).is_some_and(|job| job.running);
            (!is_written).then(|| expand::notes(map, diff, &map.behind()))
        }
        None => (!map.pages.contains_key(INDEX)).then(|| expand::first_page(map)),
    };
    let start = Start {
        account,
        guide: &guide,
        prompt: prompt.as_deref(),
        diff: map.diff.as_ref(),
    };
    session::enter(&map.dir, &map.location, &start)
}

fn run(asked: &Asked) -> Result<ExitCode, String> {
    let (mode, location) = (&asked.mode, &asked.location);
    let dir = real(&asked.dir)?;
    let is_entered = matches!(mode, Mode::Enter(..));
    if is_entered {
        std::fs::create_dir_all(location).map_err(|e| format!("{}: {e}", location.display()))?;
    }
    let location = real(location)?;
    let diff = asked.diff.as_deref();
    let diff = diff.map(|named| find_diff(&dir, &location, named, is_entered));
    let map = Map::load_with(&dir, &location, diff.transpose()?.as_deref())?;
    if map.diff.is_some() && !map.pages.contains_key(INDEX) {
        return Err("the map has no pages yet that a difference could be read on".to_string());
    }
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
        Mode::Enter(account) => enter(&map, *account)?,
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<(Mode, PathBuf, PathBuf), String> {
        let asked = parse(&args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>())?;
        Ok((asked.mode, asked.dir, asked.location))
    }

    #[test]
    fn a_diff_can_be_named_wherever_a_map_is() {
        let diff = |args: &[&str]| {
            parse(&args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>()).map(|a| a.diff)
        };
        let named = Ok(Some("161".to_string()));
        assert_eq!(diff(&["--map", "m", "--diff", "161"]), named);
        assert_eq!(diff(&["check", "--diff", "161", "--map", "m"]), named);
        assert_eq!(diff(&["--map", "m"]), Ok(None));
        assert!(diff(&["--map", "m", "--diff"]).is_err());
        assert!(diff(&["--diff", "--map", "m"]).is_err());
    }

    #[test]
    fn the_map_location_is_required_and_the_directory_is_not() {
        let hobby = Mode::Enter(None);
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
            Mode::Enter(Some(Account::Work)),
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
            Mode::Enter(Some(Account::Vibe)),
            PathBuf::from("."),
            PathBuf::from("m"),
        );
        assert_eq!(parsed(&["--agent", "vibe", "--map", "m"]), Ok(vibe));
        assert!(parsed(&["--map", "m", "--agent", "other"]).is_err());
        assert!(parsed(&["--map", "m", "--agent", "vibe", "--profile", "work"]).is_err());
        assert!(parsed(&["check", "--map", "m", "--agent", "vibe"]).is_err());
    }

    #[test]
    fn the_list_takes_one_directory_of_maps_and_any_number_of_project_directories() {
        let parsed =
            |args: &[&str]| parse_list(&args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>());
        assert_eq!(parsed(&["m"]), Ok((PathBuf::from("m"), Vec::new())));
        let projects = vec![PathBuf::from("a"), PathBuf::from("b")];
        assert_eq!(
            parsed(&["--projects", "a", "m", "--projects", "b"]),
            Ok((PathBuf::from("m"), projects))
        );
        assert!(parsed(&[]).is_err());
        assert!(parsed(&["m", "n"]).is_err());
        assert!(parsed(&["m", "--projects"]).is_err());
    }
}
