//! A repo map: the pages of one directory, read against the code they describe.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::diff::{self, Diff};
use crate::drift;
use crate::notes::Mark;
use crate::page::{Page, Target};

/// The name of the page a map opens with.
pub const INDEX: &str = "index";

#[derive(Debug, Clone, Default)]
pub struct Map {
    /// The mapped directory, which code links are relative to.
    pub dir: PathBuf,
    pub location: PathBuf,
    /// Every page by its file name without `.md`.
    pub pages: BTreeMap<String, Page>,
    /// The commit checked out in `dir` when the map was read, if there is one.
    pub head: Option<String>,
    /// The pages whose code was changed by a commit since they were checked, with why.
    pub drift: BTreeMap<String, Vec<String>>,
    /// The difference the map is read against. Its own pages are among `pages`.
    pub diff: Option<Diff>,
    /// Whether the map is shown as if it had no `diff`.
    pub hides_notes: bool,
}

/// The version of the code a link leads into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Main,
    Branch,
}

/// A position in a file, line and column counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

/// Every page at `location` by its name, without looking at the code they describe.
pub fn pages(location: &Path) -> Result<BTreeMap<String, Page>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", location.display());
    let mut pages = BTreeMap::new();
    for entry in std::fs::read_dir(location).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let source =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        pages.insert(name.to_string(), Page::parse(name, &source));
    }
    Ok(pages)
}

impl Map {
    /// Reads every page at `location`, which may have none yet.
    pub fn load(dir: &Path, location: &Path) -> Result<Self, String> {
        let pages = pages(location)?;
        let head = drift::head(dir);
        let drift = head
            .as_deref()
            .map(|head| drift::reasons(dir, location, head, &pages))
            .unwrap_or_default();
        Ok(Map {
            dir: dir.to_path_buf(),
            location: location.to_path_buf(),
            pages,
            head,
            drift,
            diff: None,
            hides_notes: false,
        })
    }

    /// Reads the map together with its diff at `diff`.
    pub fn load_with(dir: &Path, location: &Path, diff: Option<&Path>) -> Result<Self, String> {
        let mut map = Self::load(dir, location)?;
        if let Some(diff) = diff {
            let diff = Diff::load(dir, diff, &map.pages)?;
            let own = diff.pages.iter().filter(|(n, _)| n.starts_with(diff::OWN));
            map.pages.extend(own.map(|(n, p)| (n.clone(), p.clone())));
            map.diff = Some(diff);
        }
        Ok(map)
    }

    /// The diff, unless its notes are hidden.
    pub fn noted(&self) -> Option<&Diff> {
        self.diff.as_ref().filter(|_| !self.hides_notes)
    }

    pub fn mark(&self, page: &str, concept: &str) -> Option<Mark> {
        self.noted()?.mark(page, concept)
    }

    /// How many notes are on the page `name`, or while none are written, how many of its
    /// concepts link to changed code.
    pub fn changes(&self, name: &str) -> usize {
        let Some(diff) = self.noted() else {
            return 0;
        };
        if diff.pages.contains_key(diff::NOTES) {
            let notes = diff.notes.notes.iter();
            notes.filter(|n| n.page.as_deref() == Some(name)).count()
        } else {
            diff.touched().filter(|(page, ..)| *page == name).count()
        }
    }

    /// A page of the map or of its diff.
    pub fn page(&self, name: &str) -> Option<&Page> {
        let own = || self.diff.as_ref()?.pages.get(name);
        self.pages.get(name).or_else(own)
    }

    /// The code the links on the page `name` lead into.
    pub fn side(name: &str) -> Side {
        if name.starts_with(diff::OWN) || name == diff::NOTES {
            Side::Branch
        } else {
            Side::Main
        }
    }

    /// The paths that the section or box `concept` of `page` and the notes on it link to.
    pub fn linked(&self, page: &str, concept: &str) -> Vec<String> {
        let of = |page: &Page| diff::linked(page).into_iter();
        let mut paths: Vec<String> = self
            .page(page)
            .into_iter()
            .flat_map(of)
            .filter(|(section, ..)| section == concept)
            .map(|(_, path, _)| path)
            .collect();
        let Some(diff) = &self.diff else {
            return paths;
        };
        let at = format!("{page}.md#{concept}");
        for (section, path, _) in diff.pages.get(diff::NOTES).into_iter().flat_map(of) {
            let about = section.split_once(' ').map_or("", |(_, about)| about);
            if about == at || (about == concept && !about.contains(".md#")) {
                paths.push(path);
            }
        }
        paths
    }

    /// The code a link in a note leads into: the branch, or main for what is only there.
    pub fn note_side(&self, path: &str, name: Option<&str>) -> Side {
        let is_on = |side| self.locate(side, path, name).is_ok();
        if !is_on(Side::Branch) && is_on(Side::Main) {
            Side::Main
        } else {
            Side::Branch
        }
    }

    /// Finds where a code link points now. Fails when the file does not
    /// exist or does not declare the name.
    pub fn locate(&self, side: Side, path: &str, name: Option<&str>) -> Result<Place, String> {
        let dir = match (side, &self.diff) {
            (Side::Branch, Some(diff)) => &diff.code,
            _ => &self.dir,
        };
        let file = dir.join(path);
        if !file.exists() {
            return Err(format!("{path} does not exist"));
        }
        let (line, column) = match name {
            None => (1, 1),
            Some(name) => {
                let source = std::fs::read_to_string(&file).map_err(|e| format!("{path}: {e}"))?;
                declaration(&source, name)
                    .ok_or_else(|| format!("{path} does not declare `{name}`"))?
            }
        };
        Ok(Place {
            path: file,
            line,
            column,
        })
    }

    /// The pages that expand `concept` of `page`, by name.
    pub fn expansions(&self, page: &str, concept: &str) -> Vec<(&String, &Page)> {
        self.pages
            .iter()
            .filter(|(_, p)| {
                p.expands
                    .as_ref()
                    .is_some_and(|e| e.page == page && e.concept == concept)
            })
            .collect()
    }

    /// The pages that claim to expand a concept their page does not have.
    pub fn strays(&self) -> Vec<(&String, &Page)> {
        self.pages
            .iter()
            .filter(|(_, page)| {
                page.expands.as_ref().is_some_and(|e| {
                    self.pages
                        .get(&e.page)
                        .is_none_or(|p| !p.concepts().contains(&e.concept))
                })
            })
            .collect()
    }

    /// The pages a refresh is for, with why: those in `drift`, and those with a code link
    /// that leads nowhere. With a diff, the pages of that diff only.
    pub fn behind(&self) -> BTreeMap<String, Vec<String>> {
        let (mut behind, pages) = match &self.diff {
            Some(diff) => (diff.behind(), &diff.pages),
            None => (self.drift.clone(), &self.pages),
        };
        for (name, page) in pages.iter().filter(|(n, _)| *n != diff::NOTES) {
            for (_, target) in &page.links {
                let Target::Code { path, name: to } = target else {
                    continue;
                };
                if let Err(message) = self.locate(Self::side(name), path, to.as_deref()) {
                    let reasons = behind.entry(name.clone()).or_default();
                    if !reasons.contains(&message) {
                        reasons.push(message);
                    }
                }
            }
        }
        behind
    }

    /// Everything that does not hold: a missing index page, links that lead nowhere,
    /// diagrams that cannot be drawn, expansions of a concept that is not there, and pages
    /// in `drift`. One line each, led by the page and, where there is one, the line.
    /// With a diff, only what is in the diff is looked at.
    pub fn check(&self) -> Vec<String> {
        if let Some(diff) = &self.diff {
            return self.check_diff(diff);
        }
        let mut found = Vec::new();
        if !self.pages.contains_key(INDEX) {
            found.push(format!("{INDEX}.md: does not exist"));
        }
        for (name, page) in &self.pages {
            self.check_page(name, page, &mut found);
        }
        for (name, page) in self.strays() {
            if let Some(e) = &page.expands {
                found.push(format!(
                    "{name}.md: {}.md has no heading or box `{}`",
                    e.page, e.concept
                ));
            }
        }
        for (name, reasons) in &self.drift {
            found.push(format!(
                "{name}.md: behind the code: {}",
                reasons.join(", ")
            ));
        }
        found
    }

    fn check_page(&self, name: &str, page: &Page, found: &mut Vec<String>) {
        for (line, message) in &page.faults {
            found.push(format!("{name}.md:{line}: {message}"));
        }
        for (line, target) in &page.links {
            let wrong = match target {
                Target::Code { path, name: to } => {
                    let to = to.as_deref();
                    let side = if name == diff::NOTES {
                        self.note_side(path, to)
                    } else {
                        Self::side(name)
                    };
                    self.locate(side, path, to).err()
                }
                Target::Page(to) => (!self.pages.contains_key(to))
                    .then(|| format!("the page {to}.md does not exist")),
                Target::Url(_) => None,
            };
            if let Some(message) = wrong {
                found.push(format!("{name}.md:{line}: {message}"));
            }
        }
    }

    fn check_diff(&self, diff: &Diff) -> Vec<String> {
        let mut found = Vec::new();
        for (name, page) in &diff.pages {
            self.check_page(name, page, &mut found);
        }
        for text in &diff.notes.faults {
            found.push(format!(
                "notes.md: the heading `{text}` does not start with `+ `, `~ ` or `- `"
            ));
        }
        for note in &diff.notes.notes {
            let Some(page) = &note.page else {
                continue;
            };
            if !self.has_concept(page, &note.concept) {
                let concept = &note.concept;
                found.push(format!(
                    "notes.md: {page}.md has no heading or box `{concept}`"
                ));
            }
        }
        for (name, page) in self.strays() {
            if let Some(e) = page
                .expands
                .as_ref()
                .filter(|_| diff.pages.contains_key(name))
            {
                found.push(format!(
                    "{name}.md: {}.md has no heading or box `{}`",
                    e.page, e.concept
                ));
            }
        }
        for (name, reasons) in diff.behind() {
            found.push(format!("{name}.md: {}", reasons.join(", ")));
        }
        found
    }

    pub fn has_concept(&self, page: &str, concept: &str) -> bool {
        let page = self.pages.get(page);
        page.is_some_and(|p| p.concepts().iter().any(|c| c == concept))
    }
}

/// The lines, counted from 1, on which `source` declares `name`, each to the end of its
/// body. The `impl` blocks of a type count as well.
pub fn declared(source: &str, name: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = source.lines().collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let first = declaration(source, name).map(|(line, _)| line);
    let blocks = lines.iter().zip(1..).filter_map(|(line, number)| {
        let is_impl = line.starts_with("impl") && line.split(|c| !word(c)).any(|w| w == name);
        is_impl.then_some(number)
    });
    let mut found = Vec::new();
    for start in first.into_iter().chain(blocks) {
        let own = lines.get(start - 1).map_or(0, |l| indent(l));
        let mut end = start;
        for (line, number) in lines.iter().zip(1..).skip(start) {
            let text = line.trim_start();
            let closes = text.starts_with(['}', ')', ']', '{']) || text.starts_with("where");
            if !text.is_empty() && indent(line) <= own && !closes {
                break;
            }
            if !text.is_empty() {
                end = number;
            }
            if text.starts_with('}') && indent(line) <= own {
                break;
            }
        }
        found.push((start, end));
    }
    found
}

fn declaration(source: &str, name: &str) -> Option<(usize, usize)> {
    const KEYWORDS: [&str; 14] = [
        "struct",
        "enum",
        "union",
        "trait",
        "type",
        "fn",
        "const",
        "static",
        "mod",
        "class",
        "def",
        "func",
        "function",
        "interface",
    ];
    source.lines().zip(1..).find_map(|(line, number)| {
        if line.trim_start().starts_with("//") {
            return None;
        }
        let words: Vec<&str> = line
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|word| !word.is_empty())
            .collect();
        let declares = words.windows(2).any(
            |pair| matches!(pair, [keyword, word] if KEYWORDS.contains(keyword) && *word == name),
        );
        let (before, _) = line.split_once(name).filter(|_| declares)?;
        Some((number, before.chars().count() + 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pages: &[(&str, &str)]) -> Map {
        Map {
            dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            location: PathBuf::new(),
            pages: pages
                .iter()
                .map(|(n, s)| ((*n).to_string(), Page::parse(n, s)))
                .collect(),
            ..Map::default()
        }
    }

    #[test]
    fn check_names_every_dead_link_and_stray_page() {
        let map = map(&[
            (
                "index",
                "# Cities\n[a](src/map.rs#Map) [b](src/map.rs#Gone)\n[c](gone.rs) [[nowhere]]",
            ),
            ("good", "---\nexpands: index.md#Cities\n---\n"),
            ("stray", "---\nexpands: index.md#Roads\n---\n"),
        ]);
        let expected = [
            "index.md:2: src/map.rs does not declare `Gone`",
            "index.md:3: gone.rs does not exist",
            "index.md:3: the page nowhere.md does not exist",
            "stray.md: index.md has no heading or box `Roads`",
        ];
        assert_eq!(map.check(), expected);
        assert_eq!(map.expansions("index", "Cities").len(), 1);
    }

    #[test]
    fn a_page_with_a_dead_code_link_is_behind_without_a_commit_saying_so() {
        let mut map = map(&[
            ("index", "[a](gone.rs) [b](gone.rs) [[nowhere]]"),
            ("b", ""),
        ]);
        let dead = "gone.rs does not exist".to_string();
        let expected = BTreeMap::from([("index".to_string(), vec![dead.clone()])]);
        assert_eq!(map.behind(), expected);
        let changed = "gone.rs changed".to_string();
        map.drift = BTreeMap::from([("index".to_string(), vec![changed.clone()])]);
        let expected = BTreeMap::from([("index".to_string(), vec![changed, dead])]);
        assert_eq!(map.behind(), expected);
        let last = map.check().pop();
        assert_eq!(
            last.as_deref(),
            Some("index.md: behind the code: gone.rs changed")
        );
    }

    #[test]
    fn a_map_without_an_index_page_loads_and_does_not_check() {
        let nothing = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let loaded = Map::load(&nothing, &nothing).map(|m| m.check());
        assert_eq!(loaded, Ok(vec!["index.md: does not exist".to_string()]));
    }

    #[test]
    fn a_name_is_found_where_it_is_declared_not_where_it_is_used() {
        let source = "use a::Wind;\n// struct Wind\nlet w = Wind::new();\npub(crate) struct Wind;";
        assert_eq!(declaration(source, "Wind"), Some((4, 19)));
        assert_eq!(declaration(source, "Win"), None);
    }

    #[test]
    fn a_declaration_reaches_to_the_end_of_its_body_and_a_type_to_its_impls() {
        let source = "struct A {\n    b: u8,\n}\n\nfn long(\n    a: A,\n) -> u8 {\n    1\n}\n\n\
                      impl A {\n    fn b() {}\n\n    fn c() {}\n}\nconst D: u8 = 1;\nmod e;";
        assert_eq!(declared(source, "A"), [(1, 3), (11, 15)]);
        assert_eq!(declared(source, "long"), [(5, 9)]);
        assert_eq!(declared(source, "b"), [(12, 12)]);
        assert_eq!(declared(source, "D"), [(16, 16)]);
        assert_eq!(declared(source, "Z"), []);
    }
}
