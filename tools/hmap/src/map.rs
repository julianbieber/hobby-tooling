//! A repo map: the pages of one directory, read against the code they describe.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
}

/// A position in a file, line and column counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

impl Map {
    /// Reads every page at `location`, which may have none yet.
    pub fn load(dir: &Path, location: &Path) -> Result<Self, String> {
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
        Ok(Map {
            dir: dir.to_path_buf(),
            location: location.to_path_buf(),
            pages,
        })
    }

    /// Finds where a code link points now. Fails when the file does not
    /// exist or does not declare the name.
    pub fn locate(&self, path: &str, name: Option<&str>) -> Result<Place, String> {
        let file = self.dir.join(path);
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

    /// Everything that does not hold: a missing index page, links that lead nowhere,
    /// diagrams that cannot be drawn, and expansions of a concept that is not there. One
    /// line each, led by the page and, where there is one, the line.
    pub fn check(&self) -> Vec<String> {
        let mut found = Vec::new();
        if !self.pages.contains_key(INDEX) {
            found.push(format!("{INDEX}.md: does not exist"));
        }
        for (name, page) in &self.pages {
            for (line, message) in &page.faults {
                found.push(format!("{name}.md:{line}: {message}"));
            }
            for (line, target) in &page.links {
                let wrong = match target {
                    Target::Code { path, name } => self.locate(path, name.as_deref()).err(),
                    Target::Page(to) => (!self.pages.contains_key(to))
                        .then(|| format!("the page {to}.md does not exist")),
                    Target::Url(_) => None,
                };
                if let Some(message) = wrong {
                    found.push(format!("{name}.md:{line}: {message}"));
                }
            }
        }
        for (name, page) in self.strays() {
            if let Some(e) = &page.expands {
                found.push(format!(
                    "{name}.md: {}.md has no heading or box `{}`",
                    e.page, e.concept
                ));
            }
        }
        found
    }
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
}
