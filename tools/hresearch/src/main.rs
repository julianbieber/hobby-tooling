//! `hresearch`: the command `/research` writes a task's research files with, and the
//! shell searches them with.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hresearch::card::{self, Context, Model, Shape, Source};
use hresearch::focus::{self, File};
use hresearch::layout::{EXT, card_paths};
use hresearch::store::{self, Store, is_pinned};
use hresearch::{Error, Filter, Index, Layout, lock};
use lexopt::ValueExt;

const USAGE: &str = "\
usage: hresearch <command>
  focus
  new \"<question>\" [--shape card|matrix|figure] [--seed <card>]
  fetch <dir> <url>
  render <dir> [-]
  check <card.hresearch> [--live] [--require <slot>]...
  search [<term>...] [--crate <name>[@<ver>]] [--shape <s>] [--project <p>] [--tag <t>]...
         [--links-to <card>]
  tag <card> <tag>... [--remove]
  tags
  refresh
  stale [--lock <Cargo.lock>]
  retract <card.hresearch> \"<reason>\"";

const MAX_GUESSES: usize = 5;

const STOPWORDS: [&str; 25] = [
    "how",
    "do",
    "i",
    "to",
    "the",
    "a",
    "an",
    "with",
    "in",
    "of",
    "for",
    "is",
    "what",
    "which",
    "techniques",
    "technique",
    "exist",
    "exists",
    "approaches",
    "ways",
    "are",
    "there",
    "does",
    "work",
    "works",
];

struct Fail {
    code: u8,
    message: String,
}

impl Fail {
    fn new(code: u8, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        let code = match e {
            Error::Invalid(_) => 2,
            Error::NotFound(_) | Error::Failed(_) => 1,
        };
        Self::new(code, e.to_string())
    }
}

impl From<lexopt::Error> for Fail {
    fn from(e: lexopt::Error) -> Self {
        Self::new(2, format!("hresearch: {e}\n{USAGE}"))
    }
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Self::new(1, format!("hresearch: {e}"))
    }
}

type Run = Result<u8, Fail>;

fn main() -> ExitCode {
    let layout = Layout::from_env();
    match run(&layout) {
        Ok(code) => ExitCode::from(code),
        Err(f) => {
            if !f.message.is_empty() {
                eprintln!("{}", f.message);
            }
            ExitCode::from(f.code)
        }
    }
}

fn run(layout: &Layout) -> Run {
    let mut parser = lexopt::Parser::from_env();
    let Some(lexopt::Arg::Value(cmd)) = parser.next()? else {
        return Err(Fail::new(2, USAGE));
    };
    let cmd = cmd.string()?;
    match cmd.as_str() {
        "focus" => {
            let [] = values::<0>(&mut parser)?;
            cmd_focus()
        }
        "new" => cmd_new(layout, &mut parser),
        "fetch" => {
            let [dir, url] = values::<2>(&mut parser)?;
            cmd_fetch(layout, &dir, &url)
        }
        "render" => {
            let args = rest(&mut parser)?;
            let dir = args.first().ok_or_else(|| Fail::new(2, USAGE))?;
            cmd_render(layout, dir, args.get(1).is_some_and(|a| a == "-"))
        }
        "check" => cmd_check(layout, &mut parser),
        "search" => cmd_search(layout, &mut parser),
        "tag" => cmd_tag(&mut parser),
        "tags" => cmd_tags(layout),
        "refresh" => Index::open(layout).map(|_| 0).map_err(Fail::from),
        "stale" => cmd_stale(layout, &mut parser),
        "retract" => {
            let [card, reason] = values::<2>(&mut parser)?;
            hresearch::retract(Path::new(&card), &reason, &now_rfc3339())?;
            println!(
                "retracted {}: {reason}",
                card_paths(Path::new(&card)).1.display()
            );
            Ok(0)
        }
        _ => Err(Fail::new(
            2,
            format!("hresearch: unknown command {cmd}\n{USAGE}"),
        )),
    }
}

fn rest(parser: &mut lexopt::Parser) -> Result<Vec<String>, Fail> {
    let mut out = Vec::new();
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Value(v) => out.push(v.string()?),
            lexopt::Arg::Short('-') | lexopt::Arg::Long("") => out.push("-".into()),
            other => return Err(other.unexpected().into()),
        }
    }
    Ok(out)
}

fn values<const N: usize>(parser: &mut lexopt::Parser) -> Result<[String; N], Fail> {
    rest(parser)?.try_into().map_err(|_| Fail::new(2, USAGE))
}

fn now_rfc3339() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

fn cwd() -> Result<PathBuf, Fail> {
    Ok(std::env::current_dir()?)
}

fn require_notes_dir(layout: &Layout) -> Result<PathBuf, Fail> {
    let cwd = cwd()?;
    layout.notes_dir_of(&cwd).ok_or_else(|| {
        Fail::new(
            2,
            format!(
                "hresearch: not in a hobby task (no notes dir for {})",
                cwd.display()
            ),
        )
    })
}

fn require_own_sources_dir(layout: &Layout, arg: &str) -> Result<PathBuf, Fail> {
    let notes = require_notes_dir(layout)?;
    let root = notes.join("research/sources");
    let root = root.canonicalize().unwrap_or(root);
    let dir = Path::new(arg);
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    if dir.parent() != Some(root.as_path()) {
        return Err(Fail::new(
            2,
            format!(
                "hresearch: {arg} is not a sources dir of this task ({})",
                notes.display()
            ),
        ));
    }
    Ok(dir)
}

fn slug(question: &str) -> String {
    let lower = question.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|w| !w.is_empty() && !STOPWORDS.contains(w))
        .take(5)
        .collect();
    if words.is_empty() {
        "question".into()
    } else {
        words.join("-")
    }
}

fn load_sources(dir: &Path) -> Result<Vec<Source>, Fail> {
    match std::fs::read_to_string(dir.join("sources.json")) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| Fail::new(1, format!("sources.json: {e}")))
        }
        Err(_) => Ok(Vec::new()),
    }
}

fn cmd_focus() -> Run {
    for shown in focus::on_screen()? {
        let at = format!("{}:{}", shown.line, shown.column);
        let mark = if shown.focused { "  (cursor)" } else { "" };
        match shown.file {
            File::Known(path) => println!("{}:{at}{mark}", path.display()),
            File::Unclear {
                shown: name,
                candidates,
            } => {
                println!("{name}…:{at}{mark}  (name cut off or not on disk)");
                if candidates.len() > MAX_GUESSES {
                    println!("  {} files fit", candidates.len());
                } else {
                    for path in candidates {
                        println!("  maybe {}", path.display());
                    }
                }
            }
        }
    }
    Ok(0)
}

fn cmd_new(layout: &Layout, parser: &mut lexopt::Parser) -> Run {
    let (mut question, mut shape, mut seed) = (None, None, None);
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Long("shape") => {
                let v = parser.value()?.string()?;
                shape = Some(
                    Shape::parse(&v)
                        .ok_or_else(|| Fail::new(2, format!("new: --shape: not a shape: {v}")))?,
                );
            }
            lexopt::Arg::Long("seed") => seed = Some(parser.value()?.string()?),
            lexopt::Arg::Value(v) if question.is_none() => question = Some(v.string()?),
            other => return Err(other.unexpected().into()),
        }
    }
    let question = question.ok_or_else(|| Fail::new(2, USAGE))?;
    let seed_dir = match &seed {
        Some(s) => {
            let (d, _) = card_paths(Path::new(s));
            if !d.join("card.json").exists() {
                return Err(Fail::new(1, format!("new: no card at {s}")));
            }
            Some(d)
        }
        None => None,
    };
    let notes = require_notes_dir(layout)?;
    let research = notes.join("research");
    let sources_root = research.join("sources");
    let base = format!("{}-{}", today(), slug(&question));
    let mut stem = base.clone();
    let mut n = 1;
    while research.join(format!("{stem}.{EXT}")).exists() || sources_root.join(&stem).exists() {
        n += 1;
        stem = format!("{base}-{n}");
    }
    let dir = sources_root.join(&stem);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("question.txt"), format!("{}\n", question.trim()))?;
    let (shape, origin) = match shape {
        Some(s) => (s, "override"),
        None => (Shape::of_question(&question), "from question"),
    };
    std::fs::write(dir.join("shape.txt"), format!("{}\n", shape.as_str()))?;
    eprintln!("shape: {} ({origin})", shape.as_str());
    if let (Some(seed_dir), Some(seed)) = (seed_dir, seed) {
        let store = Store::new(layout);
        for s in load_sources(&seed_dir)? {
            let txt = seed_dir.join(format!("{}.txt", s.id));
            if !is_pinned(&s.url) {
                eprintln!("seed: fetch again {}", s.url);
            } else if let Ok(text) = std::fs::read_to_string(&txt) {
                store.put(&s.url, &text)?;
                eprintln!("seed: cached {}", s.url);
            } else {
                eprintln!("seed: no stored text {}", s.url);
            }
        }
        std::fs::write(dir.join("seed.txt"), format!("{seed}\n"))?;
    }
    println!("{}", dir.display());
    Ok(0)
}

fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.matches('\n').count() + usize::from(!text.ends_with('\n'))
    }
}

fn cmd_fetch(layout: &Layout, dir_arg: &str, url: &str) -> Run {
    let dir = require_own_sources_dir(layout, dir_arg)?;
    if !dir.is_dir() {
        return Err(Fail::new(2, format!("hresearch: {dir_arg} does not exist")));
    }
    let mut sources = load_sources(&dir)?;
    if let Some(s) = sources.iter().find(|s| s.url == url) {
        let path = dir.join(format!("{}.txt", s.id));
        let lines = std::fs::read_to_string(&path)
            .map(|t| count_lines(&t))
            .unwrap_or(0);
        println!("[{}] {} ({lines} lines)", s.id, path.display());
        return Ok(0);
    }
    let store = Store::new(layout);
    let (text, cached) = match store.get(url) {
        Some(t) => (t, true),
        None => {
            let t = store::fetch_text(url)
                .map_err(|e| Fail::new(1, format!("hresearch: fetch failed for {url}: {e}")))?;
            store.put(url, &t)?;
            (t, false)
        }
    };
    let id = 1 + sources.iter().map(|s| s.id).max().unwrap_or(0);
    let path = dir.join(format!("{id}.txt"));
    std::fs::write(&path, &text)?;
    sources.push(Source {
        id,
        url: url.to_string(),
        fetched: now_rfc3339(),
        cached,
    });
    let json = serde_json::to_string_pretty(&sources).map_err(|e| Fail::new(1, e.to_string()))?;
    std::fs::write(dir.join("sources.json"), json + "\n")?;
    let suffix = if cached { " (cached)" } else { "" };
    println!(
        "[{id}] {} ({} lines){suffix}",
        path.display(),
        count_lines(&text)
    );
    Ok(0)
}

fn source_map(sources: &[Source]) -> BTreeMap<i64, String> {
    sources.iter().map(|s| (s.id, s.url.clone())).collect()
}

fn stored_text(dir: &Path) -> impl Fn(i64) -> Result<String, String> + '_ {
    move |id| {
        std::fs::read_to_string(dir.join(format!("{id}.txt")))
            .map_err(|_| format!("source [{id}] has no stored text"))
    }
}

fn recorded_shape(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join("shape.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_question(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("question.txt"))
        .map(|q| q.trim().to_string())
        .unwrap_or_default()
}

fn stem_of(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn cmd_render(layout: &Layout, dir_arg: &str, from_stdin: bool) -> Run {
    let dir = require_own_sources_dir(layout, dir_arg)?;
    let raw = if from_stdin {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    } else {
        std::fs::read_to_string(dir.join("card.json"))?
    };
    let card: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| Fail::new(1, format!("render: card: invalid JSON: {e}")))?;
    let Some(shape) = card::shape_of(&card) else {
        return Err(Fail::new(1, "render: shape: unknown"));
    };
    if let Some(recorded) = recorded_shape(&dir).filter(|r| r != shape.as_str()) {
        return Err(Fail::new(
            1,
            format!(
                "render: shape: the question called for {recorded}, got {}",
                shape.as_str()
            ),
        ));
    }
    let pretty = serde_json::to_string_pretty(&card).map_err(|e| Fail::new(1, e.to_string()))?;
    std::fs::write(dir.join("card.json"), pretty + "\n")?;
    let sources = source_map(&load_sources(&dir)?);
    let question = read_question(&dir);
    let stem = stem_of(&dir);
    let date: String = stem.chars().take(10).collect();
    let text_of = stored_text(&dir);
    let ctx = Context {
        question: &question,
        date: &date,
        sources: &sources,
        source_text: &text_of,
        link_exists: &|t: &str| layout.link_exists(t),
    };
    let model = card::validate(&card, &ctx).map_err(|problems| {
        Fail::new(
            1,
            problems
                .iter()
                .map(|p| format!("render: {p}"))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })?;
    let research = dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("."));
    let path = research.join(format!("{stem}.{EXT}"));
    std::fs::write(&path, card::render(&model, &ctx))?;
    println!("{}", path.display());
    Ok(0)
}

fn cmd_check(layout: &Layout, parser: &mut lexopt::Parser) -> Run {
    let (mut file, mut live, mut require) = (None, false, Vec::new());
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Long("live") => live = true,
            lexopt::Arg::Long("require") => require.push(parser.value()?.string()?),
            lexopt::Arg::Value(v) if file.is_none() => file = Some(PathBuf::from(v)),
            other => return Err(other.unexpected().into()),
        }
    }
    let file = file.ok_or_else(|| Fail::new(2, USAGE))?;
    let (dir, _) = card_paths(&file);
    let Ok(raw) = std::fs::read_to_string(dir.join("card.json")) else {
        return Err(Fail::new(
            1,
            format!("check: no card.json for {}", file.display()),
        ));
    };
    let card: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| Fail::new(1, format!("check: card.json: {e}")))?;
    let sources = source_map(&load_sources(&dir)?);
    let question = read_question(&dir);
    let date: String = stem_of(&dir).chars().take(10).collect();
    let stored = stored_text(&dir);
    let live_text = |id: i64| {
        let url = sources
            .get(&id)
            .ok_or_else(|| format!("source [{id}] not in sources.json"))?;
        store::fetch_text(url).map_err(|e| format!("--live fetch failed for [{id}] {url}: {e}"))
    };
    let text_of: &dyn Fn(i64) -> Result<String, String> = if live { &live_text } else { &stored };
    let ctx = Context {
        question: &question,
        date: &date,
        sources: &sources,
        source_text: text_of,
        link_exists: &|t: &str| layout.link_exists(t),
    };
    let shape = card::shape_of(&card).map_or("card", Shape::as_str);
    println!("shape: {shape}");
    let mut problems = Vec::new();
    match card::validate(&card, &ctx) {
        Err(p) => problems.extend(p),
        Ok(model) => {
            report(&model, &sources, &require, &mut problems);
            if live && !matches!(model, Model::Card(_)) {
                for id in card::cited(&model) {
                    if let Err(e) = live_text(id) {
                        problems.push(e);
                    }
                }
            }
            if std::fs::read_to_string(&file).ok() != Some(card::render(&model, &ctx)) {
                problems.push(format!("{} differs from its card.json", file.display()));
            }
        }
    }
    if let Some(recorded) = recorded_shape(&dir).filter(|r| r != shape) {
        problems.push(format!(
            "shape {shape} but the question called for {recorded}"
        ));
    }
    if problems.is_empty() {
        return Ok(0);
    }
    Err(Fail::new(
        1,
        problems
            .iter()
            .map(|p| format!("check: {p}"))
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

fn report(
    model: &Model,
    sources: &BTreeMap<i64, String>,
    require: &[String],
    problems: &mut Vec<String>,
) {
    let url = |id: &i64| sources.get(id).cloned().unwrap_or_default();
    match model {
        Model::Card(c) => {
            let present: Vec<&str> = [
                ("verdict", c.verdict.is_some()),
                ("how", c.how.is_some()),
                ("snippet", c.snippet.is_some()),
                ("breaks", c.breaks.is_some()),
            ]
            .into_iter()
            .filter_map(|(s, p)| p.then_some(s))
            .collect();
            println!("slots: {}", present.join(" "));
            if let Some(s) = &c.snippet {
                match &s.link {
                    Some(link) => println!("snippet: verbatim in {link}"),
                    None => println!("snippet: composed"),
                }
            }
            for q in c.breaks.iter().flatten() {
                println!("breaks: verbatim in {}", q.url);
            }
            let items: Vec<_> = [&c.verdict, &c.how]
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            let sourced = items.iter().filter(|i| i.src.is_some()).count();
            println!(
                "claims: {sourced} sourced, {} unsourced",
                items.len() - sourced
            );
            for slot in require {
                if !card::SLOTS.contains(&slot.as_str()) {
                    problems.push(format!("--require {slot}: unknown slot"));
                } else if !present.contains(&slot.as_str()) {
                    problems.push(format!("--require {slot}: slot is missing"));
                }
            }
        }
        Model::Matrix(m) => {
            println!("criteria: {}", m.criteria.join(", "));
            println!("options: {}", m.options.len());
            println!("verdict: {}", m.verdict_option);
            for opt in &m.options {
                if let Some(card::Cell::Precedent(Some(id))) = opt.cells.get(card::PRECEDENT) {
                    println!("precedent: [{id}] {}", url(id));
                }
            }
            if !require.is_empty() {
                problems.push("--require: not applicable to a matrix".into());
            }
        }
        Model::Figure(f) => {
            let width = f.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            println!("figure: {} lines, {width} cols", f.lines.len());
            println!("caption: [{}] {}", f.src, url(&f.src));
            if !require.is_empty() {
                problems.push("--require: not applicable to a figure".into());
            }
        }
    }
}

fn cmd_search(layout: &Layout, parser: &mut lexopt::Parser) -> Run {
    let mut filter = Filter::default();
    let mut terms = Vec::new();
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Long("crate") => filter.krate = Some(parser.value()?.string()?),
            lexopt::Arg::Long("shape") => {
                let v = parser.value()?.string()?;
                if Shape::parse(&v).is_none() {
                    return Err(Fail::new(2, format!("search: --shape: not a shape: {v}")));
                }
                filter.shape = Some(v);
            }
            lexopt::Arg::Long("project") => filter.project = Some(parser.value()?.string()?),
            lexopt::Arg::Long("tag") => filter.tags.push(parser.value()?.string()?),
            lexopt::Arg::Long("links-to") => {
                filter.links_to = Some(link_target(layout, &parser.value()?.string()?));
            }
            lexopt::Arg::Value(v) => terms.push(v.string()?),
            other => return Err(other.unexpected().into()),
        }
    }
    filter.terms = terms.join(" ");
    let cards = Index::open(layout)?.cards(&filter)?;
    if cards.is_empty() {
        return Ok(1);
    }
    let cwd = cwd()?;
    let held = lock::find(layout, &cwd).and_then(|l| lock::versions(&l));
    for c in cards {
        let krate = match (&c.krate, &c.version) {
            (Some(k), Some(v)) => format!("{k}@{v}"),
            _ => "-".into(),
        };
        let tag = lock::version_tag(c.krate.as_deref(), c.version.as_deref(), held.as_ref());
        println!(
            "{} {} {krate} {tag} {}  {}",
            c.date,
            c.shape,
            c.question,
            c.path.display()
        );
    }
    Ok(0)
}

fn link_target(layout: &Layout, arg: &str) -> String {
    let path = Path::new(arg);
    if !path.exists() {
        return arg.to_string();
    }
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (dir, _) = card_paths(&path);
    let notes = std::fs::canonicalize(layout.notes()).unwrap_or_else(|_| layout.notes());
    let parts: Vec<String> = dir
        .strip_prefix(&notes)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    match parts.as_slice() {
        [p, t, task, research, sources, stem] if research == "research" && sources == "sources" => {
            format!("{p}/{t}/{task}/{stem}")
        }
        _ => arg.to_string(),
    }
}

fn cmd_tag(parser: &mut lexopt::Parser) -> Run {
    let (mut remove, mut args) = (false, Vec::new());
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Long("remove") => remove = true,
            lexopt::Arg::Value(v) => args.push(v.string()?),
            other => return Err(other.unexpected().into()),
        }
    }
    let Some((card, tags)) = args.split_first().filter(|(_, t)| !t.is_empty()) else {
        return Err(Fail::new(2, USAGE));
    };
    let now = hresearch::set_tags(Path::new(card), tags, remove)?;
    println!("{}", now.join(" "));
    Ok(0)
}

fn cmd_tags(layout: &Layout) -> Run {
    for (tag, count) in Index::open(layout)?.tags()? {
        println!("{count}\t{tag}");
    }
    Ok(0)
}

fn cmd_stale(layout: &Layout, parser: &mut lexopt::Parser) -> Run {
    let mut lock_arg = None;
    while let Some(arg) = parser.next()? {
        match arg {
            lexopt::Arg::Long("lock") => lock_arg = Some(PathBuf::from(parser.value()?)),
            other => return Err(other.unexpected().into()),
        }
    }
    let path = match lock_arg {
        Some(p) => Some(p),
        None => lock::find(layout, &cwd()?),
    };
    let Some(held) = path
        .and_then(|p| lock::versions(&p))
        .filter(|v| !v.is_empty())
    else {
        return Err(Fail::new(
            2,
            "stale: no Cargo.lock (run inside a worktree or pass --lock)",
        ));
    };
    let stale = Index::open(layout)?.stale(&held)?;
    for s in &stale {
        println!(
            "{} {} {}@{} -> {} {}  {}",
            s.card.date,
            s.card.shape,
            s.krate,
            s.pinned,
            s.locked,
            s.card.question,
            s.card.path.display()
        );
    }
    Ok(u8::from(stale.is_empty()))
}
