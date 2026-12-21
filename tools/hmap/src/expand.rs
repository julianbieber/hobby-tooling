//! What Claude is told: the rules for writing a page of a map, and the requests for a
//! first page and for one more about a concept.

use std::path::Path;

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
    pub fn new(map: &Map, pending: &[Request], from: &str, concept: &str, details: &str) -> Self {
        let base = slug(concept);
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
        format!(
            "Write a new page of the repo map that expands the concept \"{concept}\" of the \
             page {from}.md. Read that page first, then the code.\n\
             \n\
             What I want to know:\n{asked}\n\
             \n\
             Write it to {file} in one go, with exactly this front matter, plus a `title` of a \
             few words and today's date as `created`:\n\
             \n\
             expands: {expands}\n\
             request: {request}\n\
             \n\
             Change no other page.",
            concept = self.concept,
            from = self.from,
            file = map.location.join(format!("{}.md", self.name)).display(),
            expands = quoted(&format!("{}.md#{}", self.from, self.concept)),
            request = quoted(&self.details),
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
today's date as `created`. The person is looking at an empty viewer until that file exists.",
        file = map.location.join(format!("{INDEX}.md")).display(),
    )
}

/// The standing instructions for the Claude of the map at `location` of `dir`.
/// `checker` is the command line that checks the map.
pub fn guide(dir: &Path, location: &Path, checker: &str) -> String {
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
