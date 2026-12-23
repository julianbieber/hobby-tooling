//! What the agent is told: the rules for writing a page of a map, and the requests for
//! writing pages and for bringing them up to date.

use std::collections::BTreeMap;
use std::path::Path;

use crate::diff::{Diff, NOTES, OWN};
use crate::drift::Change;
use crate::map::{INDEX, Map};

/// A page that was asked for and is not written yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The page to write, without `.md`.
    pub name: String,
    pub from: String,
    pub concept: String,
    /// What was typed along with the request; may be empty.
    pub details: String,
}

impl Request {
    /// A request whose page name is not taken by a page of `map` or by one in `pending`.
    /// While the notes of a diff are shown it is for a page of that diff.
    pub fn new(map: &Map, pending: &[Request], from: &str, concept: &str, details: &str) -> Self {
        let own = map.noted().map(|_| OWN.to_string()).unwrap_or_default();
        let base = format!("{own}{}", slug(concept));
        let taken =
            |name: &String| map.pages.contains_key(name) || pending.iter().any(|p| p.name == *name);
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}-{n}")))
            .find(|name| !taken(name))
            .unwrap_or(base);
        Request {
            name,
            from: from.to_string(),
            concept: concept.to_string(),
            details: details.trim().to_string(),
        }
    }

    pub fn message(&self, map: &Map) -> String {
        let quoted = |text: &str| serde_json::Value::from(text).to_string();
        let asked = if self.details.is_empty() {
            "No further details were given: explain how it works."
        } else {
            self.details.as_str()
        };
        let own = map.diff.as_ref().filter(|_| self.name.starts_with(OWN));
        let (about, location, commit) = match own {
            Some(diff) => (
                format!(
                    "\nThis page is about the difference: say how the concept works on the branch \
                     and what the branch changes about it, compared with main. Read notes.md in \
                     {location} too when it is there, and `{command}` for the code. Links to code \
                     are relative to {code}.\n",
                    location = diff.location.display(),
                    command = diff.command(&map.dir),
                    code = diff.code.display(),
                ),
                &diff.location,
                Some(&diff.digest),
            ),
            None => (String::new(), &map.location, map.head.as_ref()),
        };
        format!(
            "Write a new page of the repo map that expands the concept \"{concept}\" of the \
             page {from}.md. Read that page first, then the code.\n\
             {about}\
             \n\
             What I want to know:\n{asked}\n\
             \n\
             Write it to {file} in one go, with exactly this front matter, plus a `title` of a \
             few words and today's date as `created`:\n\
             \n\
             expands: {expands}\n\
             request: {request}\n\
             {commit}\
             \n\
             Change no other page.",
            concept = self.concept,
            from = self.from,
            file = location.join(format!("{}.md", self.name)).display(),
            expands = quoted(&format!("{}.md#{}", self.from, self.concept)),
            request = quoted(&self.details),
            commit = commit
                .map(|commit| format!("commit: {commit}\n"))
                .unwrap_or_default(),
        )
    }
}

fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "page".to_string()
    } else {
        words.join("-")
    }
}

/// The request for the first page of a map that has none.
pub fn first_page(map: &Map) -> String {
    format!(
        "This map has no pages yet. Write its first one, the page a person starts from who has \
never seen this code. Read enough of the code first to say what its parts are and what happens \
when it runs; README, AGENTS.md and CLAUDE.md files help, but where they disagree with the code, the code is \
right.

It covers, in this order:
- One paragraph, without a heading: what this is, what it does for whom, and what it does not do.
- `## The parts`: a diagram of at most 8 parts and how they work on each other, and the one split \
worth remembering. Then a `### ` section for every box, named exactly like the box: two to four \
sentences on what the part does, with links to where it starts in the code.
- What happens when it runs, from start to the state it settles in, or from a request to its \
answer: a diagram of the steps, and the functions to follow.
- One section for each of the two or three mechanisms that are hardest to guess from outside.
- `## Where to start for a change`: a table from what one may want to change to the code to open.
- `## Worth knowing`: what surprised you in the code, and where its documents are out of date.
- `## Not on this map`: what you left out, what you only skimmed, and whether you ran anything.

Leave out a section that has nothing to say here. This page may be longer than the others: up to \
five screens. Each part can be expanded later, so stay at the level of the whole.

Write it to {file} in one go, with front matter of a `title`, the name of the project, and \
today's date as `created`{commit}. The person is looking at an empty viewer until that file exists.",
        file = map.location.join(format!("{INDEX}.md")).display(),
        commit = map
            .head
            .as_ref()
            .map(|head| format!(" and `commit: {head}`"))
            .unwrap_or_default(),
    )
}

/// The request to bring the pages in `behind` up to date in place, given why each needs it.
pub fn refresh(map: &Map, behind: &BTreeMap<String, Vec<String>>) -> String {
    let mut names: Vec<&String> = behind.keys().collect();
    names.sort_by_key(|name| *name != INDEX);
    let list: Vec<String> = names
        .into_iter()
        .map(|name| {
            let commit = map.pages.get(name).and_then(|p| p.commit.as_deref());
            let since = commit.map_or("no commit recorded".to_string(), |c| format!("commit {c}"));
            let reasons = behind
                .get(name)
                .map(|r| shortened(r, 12))
                .unwrap_or_default();
            format!("- {name}.md ({since}): {reasons}")
        })
        .collect();
    let (compare, stamp) = match &map.head {
        Some(head) => (
            format!(
                "`git -C {dir} diff <its commit> {head} -- <the files it links to>` shows what \
changed under a page. Where its commit is missing or unknown, check the whole page against the \
code.",
                dir = map.dir.display()
            ),
            format!(
                "\n- Set `commit: {head}` in the front matter of every page listed, also when \
nothing else in it had to change."
            ),
        ),
        None => (
            "Check each page against the code.".to_string(),
            String::new(),
        ),
    };
    format!(
        "The code moved on since these pages of the repo map were written. Bring them up to date, \
in this order, each in its own file in {location}:

{list}

{compare}

- Correct what is no longer true, in the text, the diagrams, the tables and the links. Leave \
every sentence that still holds as it is; do not rewrite a page to improve it.
- A page describes the code as it is now: never say what changed.
- index.md also covers what was added: a new part of the program gets its box and its section, a \
part that is gone loses them. A new file inside a known part usually changes nothing.
- Keep `title`, `created`, `expands` and `request`. When you rename a heading or a box, change the \
`expands` of the pages that expand it.
- Never delete a page. When what it is about is no longer in the code, say so in its first \
sentence.{stamp}

Create no new page and change no page that is not listed, except for its `expands`. Finish when \
the checker prints nothing for the pages listed.",
        location = map.location.display(),
        list = list.join("\n"),
    )
}

/// The request to write the notes of `diff` on `map`, or to write again what is in `behind`.
pub fn notes(map: &Map, diff: &Diff, behind: &BTreeMap<String, Vec<String>>) -> String {
    let sign = |change| match change {
        Change::Added => '+',
        Change::Removed => '-',
        Change::Edited => '~',
    };
    let files = diff.files.iter().map(|f| {
        let (sign, path) = (sign(f.change), &f.path);
        format!("{sign} {path} (+{} -{})", f.added, f.removed)
    });
    let mut files: Vec<String> = files.take(MOST_FILES).collect();
    if diff.files.len() > MOST_FILES {
        files.push(format!("and {} more", diff.files.len() - MOST_FILES));
    }
    let touched: Vec<String> = diff
        .touched()
        .map(|(page, concept, _)| format!("- {page}.md#{concept}"))
        .collect();
    let touched = if touched.is_empty() {
        "No section of the map links to code that changed.".to_string()
    } else {
        format!(
            "These sections of the map link to code that changed, which does not mean that what \
they say changed:\n{}",
            touched.join("\n")
        )
    };
    let others: Vec<String> = behind
        .keys()
        .filter(|name| *name != NOTES)
        .map(|name| format!("- {name}.md"))
        .collect();
    let others = if others.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nThen bring these pages about the difference, in the same directory, up to date in \
place, and set `commit: {}` in their front matter also when nothing else had to change:\n{}",
            diff.digest,
            others.join("\n")
        )
    };
    format!(
        "Write the notes on what the branch \"{label}\" changes compared with main. The person reads \
the pages of the map in {map}, which describe main, and sees each note right under the section it \
is about. So a note says only what is different on the branch.

Read every page of the map first, then the difference:

`{command}`

Untracked files are not in its output; read them in {code}. The changed files:

{files}

{touched}

Write {file}, replacing what is there, in one go, with this front matter and then the notes:

---
title: Notes
commit: {digest}
---

One paragraph: what the branch does, for whom, and how far it is.

## ~ index.md#The parts
One to four sentences on what is different here, with links to the code.

## + A name for it
What is new and fits under no section of the map.

- Every heading is a sign, a blank and `<page>.md#<heading or box>`, spelled exactly as on that \
page. The sign is `+` for new, `~` for changed, `-` for removed.
- Use the most specific section that covers a change, and one note per section. Only what no \
section covers gets a heading of its own without a page.
- Note what a reader of the map would now get wrong or miss: behaviour, structure, interfaces. \
Leave out renames, formatting, tests and moved lines, unless they are what the branch is about. A \
section whose code changed without its text being affected gets no note.
- Say what it does now and what it did before, not which lines changed.
- Links to code are relative to {code}; what the branch removed is linked as it is on main.
- When the difference is empty or changes nothing the map is about, the paragraph says so.{others}

Change no page of the map itself and no code. Finish when the checker prints nothing.",
        label = diff.pointer.label,
        map = map.location.display(),
        command = diff.command(&map.dir),
        code = diff.code.display(),
        files = files.join("\n"),
        file = diff.location.join(format!("{NOTES}.md")).display(),
        digest = diff.digest,
    )
}

const MOST_FILES: usize = 200;

fn diff_guide(map: &Map, diff: &Diff) -> String {
    format!(
        "\n\nThis time the map is read against a branch, \"{label}\". The pages in {map} describe main \
and stay as they are: never change them. Everything you write goes into {own}: `{NOTES}.md` with \
the notes on the difference, and further pages about it, whose names start with `{OWN}`. In those, \
code links are relative to {code}, the branch's version of the code, and `commit` is the text the \
request gives you, not a git commit. `{command}` shows the difference.",
        label = diff.pointer.label,
        map = map.location.display(),
        own = diff.location.display(),
        code = diff.code.display(),
        command = diff.command(&map.dir),
    )
}

/// The first `most` of `reasons` in one line, and how many more there are.
pub fn shortened(reasons: &[String], most: usize) -> String {
    let shown: Vec<&str> = reasons.iter().take(most).map(String::as_str).collect();
    let line = shown.join(", ");
    match reasons.len() - shown.len() {
        0 => line,
        more => format!("{line} and {more} more"),
    }
}

fn checker(dir: &Path, location: &Path, diff: Option<&str>) -> Result<String, String> {
    let program = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
    Ok(format!(
        "{} check {} --map {}{}",
        program.display(),
        dir.display(),
        location.display(),
        diff.map(|name| format!(" --diff {name}"))
            .unwrap_or_default()
    ))
}

/// The standing instructions for the agent of `map`, and of its diff when it has one, and
/// the command line that checks what it writes.
pub fn standing(map: &Map) -> Result<(String, String), String> {
    let diff = map.diff.as_ref();
    let checker = checker(&map.dir, &map.location, diff.map(Diff::name))?;
    let mut text = guide(&map.dir, &map.location, &checker);
    if let Some(diff) = diff {
        text.push_str(&diff_guide(map, diff));
    }
    Ok((text, checker))
}

fn guide(dir: &Path, location: &Path, checker: &str) -> String {
    format!(
        "You keep a repo map: markdown pages that give a person a high level understanding of \
the code in {dir}. The pages are in {location}; index.md is the first. You are asked for further \
pages, each going into one concept of an existing page. The person reads them in a terminal \
viewer and comes back to them later without you, so a page has to stand on its own.

How a page reads:
- Plain sentences, for someone who does not know this part of the code. Say what happens and \
why it matters before naming any function. Short: what fits on one or two screens.
- Claim only what you read in the code. Say so where you are unsure, or did not look.
- Where a picture carries it better than a paragraph, draw a diagram of at most 8 boxes.

How a page is written:
- `## Heading` starts a section. Every heading can itself be expanded, so name the concept.
- A link to code is [label](path/to/file.rs#Name), the path relative to {dir}. Name is a \
function, type, constant or module the file declares, never a line number, a method path or a \
field. Without #Name the link opens the top of the file.
- `commit` in the front matter is the commit of the code the page was checked against. Take it \
from the request; the viewer uses it to tell when the page has fallen behind.
- A link to another page is [[page-name]] or [[page-name|label]].
- Tables, lists, **bold** and `code` work. HTML does not.
- A diagram is a fenced block. Each line is a row of boxes, split by `|`; `-` is an empty cell; \
`Name: small text` is a box; `*` in front marks the box that matters most. After a blank line come \
the arrows. The person sees the boxes where you put them, so place boxes that are joined next to \
each other, use at most 4 in a row, and keep arrow labels to a few words:

```diagram
caption: A city grows until its land stops keeping up.
Land: fields, woods, seams | *Stores: six resources | People: eat, build
- | Traders: buy cheap, sell dear | -

Land -> Stores: workers
Stores -> People: food, goods
Stores -> Traders: surplus
Traders -> Stores: shortage
```

After writing a page run `{checker}`. It lists every link and diagram that does not hold; fix \
those in your page until it prints none for it. Never change the code in {dir}.",
        dir = dir.display(),
        location = location.display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Page;

    #[test]
    fn a_page_name_already_taken_gets_a_number() {
        let mut map = Map::default();
        map.pages
            .insert("world-map".to_string(), Page::parse("world-map", ""));
        let first = Request::new(&map, &[], "index", "World map", "");
        assert_eq!(first.name, "world-map-2");
        let second = Request::new(&map, &[first], "index", "World map", "");
        assert_eq!(second.name, "world-map-3");
    }

    #[test]
    fn a_refresh_lists_the_index_first_and_names_the_commit_to_record() {
        let page = Page::parse("a", "---\ncommit: abc\n---\n");
        let map = Map {
            pages: BTreeMap::from([("a".to_string(), page)]),
            head: Some("def".to_string()),
            ..Map::default()
        };
        let why = |reason: &str| vec![reason.to_string()];
        let behind = BTreeMap::from([
            ("a".to_string(), why("x.rs changed")),
            (INDEX.to_string(), why("1 file added")),
        ]);
        let message = refresh(&map, &behind);
        let listed = "- index.md (no commit recorded): 1 file added\n\
                      - a.md (commit abc): x.rs changed\n";
        assert!(message.contains(listed));
        assert!(message.contains("`commit: def`"));
        assert!(!refresh(&Map::default(), &behind).contains("`commit:"));
    }

    #[test]
    fn a_new_page_records_the_commit_it_was_asked_for_at() {
        let map = Map {
            head: Some("def".to_string()),
            ..Map::default()
        };
        let message = Request::new(&map, &[], "index", "Cities", "").message(&map);
        assert!(message.contains("\nrequest: \"\"\ncommit: def\n\n"));
        assert!(first_page(&map).contains("`commit: def`"));
        assert!(!first_page(&Map::default()).contains("commit"));
    }

    #[test]
    fn the_front_matter_asked_for_reads_back_as_the_request() {
        let details = "why \"here\"?\nand: how";
        let request = Request::new(&Map::default(), &[], "index", "Cities", details);
        let message = request.message(&Map::default());
        let fields: Vec<&str> = message
            .lines()
            .filter(|l| l.starts_with("expands:") || l.starts_with("request:"))
            .collect();
        let page = Page::parse("cities", &format!("---\n{}\n---\n", fields.join("\n")));
        assert_eq!(page.request, details);
        assert_eq!(page.expands.map(|e| e.concept), Some("Cities".to_string()));
    }
}
