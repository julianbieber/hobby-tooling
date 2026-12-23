//! The notes on a difference: a summary, and one note for each concept of the map that the
//! branch changes.

use crate::page::{Block, Page, plain};

/// What a branch does to a concept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    New,
    Changed,
    Removed,
}

impl Mark {
    pub fn sign(self) -> char {
        match self {
            Mark::New => '+',
            Mark::Changed => '~',
            Mark::Removed => '-',
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Mark::New => "new",
            Mark::Changed => "changed",
            Mark::Removed => "removed",
        }
    }

    fn from_sign(sign: &str) -> Option<Self> {
        match sign {
            "+" => Some(Mark::New),
            "~" => Some(Mark::Changed),
            "-" | "−" | "–" => Some(Mark::Removed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub mark: Mark,
    /// The page the note is on; none for what the map does not cover.
    pub page: Option<String>,
    pub concept: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    pub summary: Vec<Block>,
    pub notes: Vec<Note>,
    /// The headings that do not say what they are about.
    pub faults: Vec<String>,
}

impl Notes {
    /// Reads a page whose text up to the first section is the summary, and whose sections
    /// are called `<sign> <page>.md#<concept>`, or `<sign> <name>` when no concept fits.
    pub fn read(page: &Page) -> Self {
        let mut notes = Notes::default();
        for block in &page.blocks {
            if let Block::Heading { level, spans } = block
                && *level <= 2
            {
                let text = plain(spans);
                let (sign, about) = text.split_once(' ').unwrap_or((text.as_str(), ""));
                let mark = Mark::from_sign(sign).filter(|_| !about.trim().is_empty());
                if mark.is_none() {
                    notes.faults.push(text.clone());
                }
                let about = if mark.is_some() { about } else { &text };
                let (page, concept) = match about.split_once(".md#") {
                    Some((page, concept)) => (Some(page.trim().to_string()), concept),
                    None => (None, about),
                };
                notes.notes.push(Note {
                    mark: mark.unwrap_or(Mark::Changed),
                    page,
                    concept: concept.trim().to_string(),
                    blocks: Vec::new(),
                });
                continue;
            }
            match notes.notes.last_mut() {
                Some(note) => note.blocks.push(block.clone()),
                None => notes.summary.push(block.clone()),
            }
        }
        notes
    }

    pub fn on(&self, page: &str, concept: &str) -> impl Iterator<Item = &Note> {
        let is_on = move |n: &&Note| n.page.as_deref() == Some(page) && n.concept == concept;
        self.notes.iter().filter(is_on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_says_what_it_is_about_and_what_happens_to_it() {
        let source = "All of it.\n\n## ~ index.md#The `list`\ntext\n\n### More\n\n## + Diffs\n\n\
                      ## - a.md#Old\n\n## Sessions";
        let notes = Notes::read(&Page::parse("notes", source));
        assert_eq!(notes.summary.len(), 1);
        let read: Vec<_> = notes
            .notes
            .iter()
            .map(|n| {
                (
                    n.mark,
                    n.page.as_deref(),
                    n.concept.as_str(),
                    n.blocks.len(),
                )
            })
            .collect();
        let expected = [
            (Mark::Changed, Some("index"), "The list", 2),
            (Mark::New, None, "Diffs", 0),
            (Mark::Removed, Some("a"), "Old", 0),
            (Mark::Changed, None, "Sessions", 0),
        ];
        assert_eq!(read, expected);
        assert_eq!(notes.faults, ["Sessions"]);
    }
}
