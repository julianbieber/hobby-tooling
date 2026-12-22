//! A page laid out as rows of text for a given width, with everything on it that can be
//! selected.

use crate::diagram::{Diagram, Glyph, Part, wrap};
use crate::expand::{Request, shortened};
use crate::map::Map;
use crate::page::{Block, Page, Span, Style, Target, plain};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    Dim,
    Bold,
    Italic,
    Code,
    Link,
    DeadLink,
    Title,
    Heading,
    Border,
    Line,
    Fault,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub look: Look,
    /// The item this piece belongs to, as an index into `Layout::items`.
    pub item: Option<usize>,
    /// For an arrow or its label, the items of the two boxes it joins.
    pub joins: Option<(usize, usize)>,
}

pub type Row = Vec<Piece>;

/// Something on the page that can be selected, and what following it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Heading,
    /// A diagram box; following it goes to the heading of the same name.
    Node,
    Link(Target),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    /// The heading or box that expanding this item is about.
    pub concept: Option<String>,
    pub first_row: usize,
    pub last_row: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub rows: Vec<Row>,
    /// In reading order.
    pub items: Vec<Item>,
}

const PROSE_WIDTH: usize = 96;

/// Lays out the page `name` of `map`, listing under each concept the pages that expand
/// it and those still `pending`.
pub fn lay_out(map: &Map, name: &str, pending: &[Request], width: usize) -> Layout {
    let Some(page) = map.pages.get(name) else {
        return Layout::default();
    };
    let mut writer = Writer {
        map,
        name,
        pending,
        width,
        prose: width.min(PROSE_WIDTH),
        section: None,
        listed: Vec::new(),
        out: Layout::default(),
    };
    writer.page(page);
    writer.finish()
}

struct Writer<'a> {
    map: &'a Map,
    name: &'a str,
    pending: &'a [Request],
    width: usize,
    prose: usize,
    section: Option<String>,
    listed: Vec<String>,
    out: Layout,
}

struct Word {
    text: String,
    look: Look,
    item: Option<usize>,
    glued: bool,
}

impl Writer<'_> {
    fn page(&mut self, page: &Page) {
        self.line(&page.title, Look::Title);
        if let Some(e) = &page.expands {
            let title = self.map.pages.get(&e.page).map_or(&e.page, |p| &p.title);
            let label = format!("{title} › {}", e.concept);
            self.link_row("expands ", &label, Target::Page(e.page.clone()));
        }
        if !page.request.is_empty() {
            for line in wrap(&format!("“{}”", page.request), self.prose) {
                self.line(&line, Look::Dim);
            }
        }
        if let Some(reasons) = self.map.drift.get(self.name) {
            let note = format!("Behind the code: {}", shortened(reasons, 3));
            for line in wrap(&note, self.prose) {
                self.line(&line, Look::Pending);
            }
        }
        self.gap();
        let headings: Vec<String> = page
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Heading { spans, .. } => Some(plain(spans)),
                _ => None,
            })
            .collect();
        for block in &page.blocks {
            self.block(block, &headings);
        }
        if self.name == crate::map::INDEX {
            let strays = self.map.strays();
            if !strays.is_empty() {
                self.gap();
                self.line("Pages whose concept is gone", Look::Dim);
            }
            for (name, page) in strays {
                self.link_row("↳ ", &page.title, Target::Page(name.clone()));
            }
        }
    }

    fn finish(self) -> Layout {
        let mut layout = self.out;
        while layout.rows.last().is_some_and(Vec::is_empty) {
            layout.rows.pop();
        }
        for (y, row) in layout.rows.iter().enumerate() {
            for item in row.iter().filter_map(|p| p.item) {
                if let Some(item) = layout.items.get_mut(item) {
                    item.first_row = item.first_row.min(y);
                    item.last_row = item.last_row.max(y);
                }
            }
        }
        layout
    }

    fn item(&mut self, kind: Kind, concept: Option<String>) -> usize {
        self.out.items.push(Item {
            kind,
            concept,
            first_row: usize::MAX,
            last_row: 0,
        });
        self.out.items.len() - 1
    }

    fn line(&mut self, text: &str, look: Look) {
        self.out.rows.push(vec![piece(text, look, None)]);
    }

    fn gap(&mut self) {
        if self.out.rows.last().is_some_and(|r| !r.is_empty()) {
            self.out.rows.push(Vec::new());
        }
    }

    fn link_row(&mut self, lead: &str, label: &str, target: Target) {
        let item = self.item(Kind::Link(target), self.section.clone());
        self.out.rows.push(vec![
            piece(lead, Look::Dim, None),
            piece(label, Look::Link, Some(item)),
        ]);
    }

    fn block(&mut self, block: &Block, headings: &[String]) {
        match block {
            Block::Heading { level, spans } => {
                let name = plain(spans);
                self.section = Some(name.clone());
                let item = self.item(Kind::Heading, self.section.clone());
                self.gap();
                let lead = if *level > 2 { "▸ " } else { "■ " };
                let text = format!("{lead}{name}");
                for line in wrap(&text, self.prose) {
                    self.out
                        .rows
                        .push(vec![piece(&line, Look::Heading, Some(item))]);
                }
                self.expansions(&name, false);
            }
            Block::Text {
                depth,
                marker,
                spans,
            } => {
                if marker.is_empty() {
                    self.gap();
                }
                let words = self.words(spans);
                let margin = " ".repeat(2 * depth);
                let hang = margin.chars().count() + marker.chars().count();
                let lines = fill(&words, self.prose.saturating_sub(hang));
                for (i, mut line) in lines.into_iter().enumerate() {
                    let lead = if i == 0 {
                        format!("{margin}{marker}")
                    } else {
                        " ".repeat(hang)
                    };
                    if !lead.is_empty() {
                        line.insert(0, piece(&lead, Look::Dim, None));
                    }
                    self.out.rows.push(line);
                }
                if marker.is_empty() {
                    self.gap();
                }
            }
            Block::Table(rows) => self.table(rows),
            Block::Verbatim(lines) => {
                self.gap();
                for line in lines {
                    self.line(&format!("  {line}"), Look::Code);
                }
                self.gap();
            }
            Block::Diagram(Ok(diagram)) => self.diagram(diagram, headings),
            Block::Diagram(Err(message)) => {
                self.gap();
                self.line(
                    &format!("This diagram cannot be drawn: {message}"),
                    Look::Fault,
                );
                self.gap();
            }
            Block::Rule => {
                self.gap();
                self.line(&"─".repeat(self.prose), Look::Dim);
                self.gap();
            }
        }
    }

    fn expansions(&mut self, concept: &str, name_it: bool) {
        if self.listed.iter().any(|c| c == concept) {
            return;
        }
        self.listed.push(concept.to_string());
        let lead = if name_it {
            format!("↳ {concept}: ")
        } else {
            "↳ ".to_string()
        };
        for (name, page) in self.map.expansions(self.name, concept) {
            self.link_row(&lead, &page.title, Target::Page(name.clone()));
        }
        let (pending, from) = (self.pending, self.name);
        let waiting = pending
            .iter()
            .filter(|p| p.from == from && p.concept == concept);
        for request in waiting {
            self.line(
                &format!("{lead}Claude is writing {}.md …", request.name),
                Look::Pending,
            );
        }
    }

    fn look(&self, span: &Span) -> Look {
        match (&span.link, span.style) {
            (Some(Target::Code { path, name }), _)
                if self.map.locate(path, name.as_deref()).is_err() =>
            {
                Look::DeadLink
            }
            (Some(Target::Page(to)), _) if !self.map.pages.contains_key(to) => Look::DeadLink,
            (Some(_), _) => Look::Link,
            (None, Style::Plain) => Look::Plain,
            (None, Style::Bold) => Look::Bold,
            (None, Style::Italic) => Look::Italic,
            (None, Style::Code) => Look::Code,
        }
    }

    fn words(&mut self, spans: &[Span]) -> Vec<Word> {
        let mut words = Vec::new();
        let mut spaced = true;
        let mut open: Option<(Target, usize)> = None;
        for span in spans {
            let look = self.look(span);
            let item = match (&span.link, &open) {
                (Some(target), Some((same, item))) if target == same => Some(*item),
                (Some(target), _) => {
                    let item = self.item(Kind::Link(target.clone()), self.section.clone());
                    open = Some((target.clone(), item));
                    Some(item)
                }
                (None, _) => {
                    open = None;
                    None
                }
            };
            spaced |= span.text.starts_with(char::is_whitespace);
            for word in span.text.split_whitespace() {
                words.push(Word {
                    text: word.to_string(),
                    look,
                    item,
                    glued: !spaced,
                });
                spaced = true;
            }
            spaced =
                span.text.ends_with(char::is_whitespace) || (spaced && span.text.trim().is_empty());
        }
        words
    }

    fn table(&mut self, table: &[Vec<Vec<Span>>]) {
        self.gap();
        let columns = table.iter().map(Vec::len).max().unwrap_or(0);
        let widest: Vec<usize> = (0..columns)
            .map(|c| {
                let cells = table.iter().filter_map(|row| row.get(c));
                cells
                    .map(|cell| plain(cell).chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let room = self.prose.saturating_sub(2 * columns);
        let widths = share(&widest, room);
        for (y, row) in table.iter().enumerate() {
            let cells: Vec<Vec<Row>> = row
                .iter()
                .zip(&widths)
                .map(|(cell, w)| {
                    let mut words = self.words(cell);
                    if y == 0 {
                        for word in &mut words {
                            word.look = Look::Bold;
                        }
                    }
                    fill(&words, *w)
                })
                .collect();
            let height = cells.iter().map(Vec::len).max().unwrap_or(0);
            for line in 0..height {
                let mut out = Row::new();
                for (cell, w) in cells.iter().zip(&widths) {
                    let part = cell.get(line).cloned().unwrap_or_default();
                    let used: usize = part.iter().map(|p| p.text.chars().count()).sum();
                    out.extend(part);
                    let pad = " ".repeat((w + 2).saturating_sub(used));
                    out.push(piece(&pad, Look::Plain, None));
                }
                self.out.rows.push(out);
            }
        }
        self.gap();
    }

    fn diagram(&mut self, diagram: &Diagram, headings: &[String]) {
        self.gap();
        let picture = diagram.draw(self.width);
        let mut order: Vec<usize> = (0..diagram.nodes.len()).collect();
        order.sort_by_key(|i| picture.boxes.get(*i).map(|b| (b.y, b.x)));
        let mut items = vec![0; diagram.nodes.len()];
        for index in order {
            if let (Some(node), Some(slot)) = (diagram.nodes.get(index), items.get_mut(index)) {
                *slot = self.item(Kind::Node, Some(node.name.clone()));
            }
        }
        for row in &picture.rows {
            self.out.rows.push(pieces(row, &items));
        }
        for line in wrap(&diagram.caption, self.prose) {
            self.line(&line, Look::Dim);
        }
        for node in &diagram.nodes {
            if !headings.contains(&node.name) {
                self.expansions(&node.name, true);
            }
        }
        self.gap();
    }
}

fn share(wanted: &[usize], room: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|i| wanted.get(*i));
    let mut widths = vec![0; wanted.len()];
    let mut left = room;
    for (done, index) in order.into_iter().enumerate() {
        let fair = left / (wanted.len() - done);
        if let (Some(want), Some(width)) = (wanted.get(index), widths.get_mut(index)) {
            *width = (*want).min(fair).max(1);
            left = left.saturating_sub(*width);
        }
    }
    widths
}

fn piece(text: &str, look: Look, item: Option<usize>) -> Piece {
    Piece {
        text: text.to_string(),
        look,
        item,
        joins: None,
    }
}

fn pieces(row: &[Glyph], items: &[usize]) -> Row {
    let item = |node: usize| items.get(node).copied();
    let joins = |from, to| item(from).zip(item(to));
    let mut out = Row::new();
    for (c, part) in row {
        let (look, item, joins) = match *part {
            Part::Blank => (Look::Plain, None, None),
            Part::Border(n) => (Look::Border, item(n), None),
            Part::Name(n) => (Look::Bold, item(n), None),
            Part::Note(n) => (Look::Plain, item(n), None),
            Part::Line { from, to } => (Look::Line, None, joins(from, to)),
            Part::Label { from, to } => (Look::Dim, None, joins(from, to)),
        };
        match out.last_mut() {
            Some(last) if last.look == look && last.item == item && last.joins == joins => {
                last.text.push(*c);
            }
            _ => out.push(Piece {
                text: c.to_string(),
                look,
                item,
                joins,
            }),
        }
    }
    out
}

fn fill(words: &[Word], width: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut used = 0;
    let mut rest = words;
    while let Some((first, after)) = rest.split_first() {
        let tail = after.iter().take_while(|w| w.glued).count();
        let (glued, next) = after.split_at(tail);
        let length: usize = std::iter::once(first)
            .chain(glued)
            .map(|w| w.text.chars().count())
            .sum();
        let continues = !rows.is_empty() && used + 1 + length <= width;
        if !continues {
            rows.push(Row::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            if continues {
                let inside = row.last().and_then(|p| p.item);
                let shared = inside.filter(|_| inside == first.item);
                let look = if shared.is_some() {
                    first.look
                } else {
                    Look::Plain
                };
                row.push(piece(" ", look, shared));
                used += 1;
            }
            for word in std::iter::once(first).chain(glued) {
                row.push(piece(&word.text, word.look, word.item));
            }
            used += length;
        }
        rest = next;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pages: &[(&str, &str)]) -> Map {
        Map {
            pages: pages
                .iter()
                .map(|(n, s)| ((*n).to_string(), Page::parse(n, s)))
                .collect(),
            ..Map::default()
        }
    }

    fn text(layout: &Layout) -> Vec<String> {
        let row = |r: &Row| r.iter().map(|p| p.text.as_str()).collect::<String>();
        layout.rows.iter().map(row).collect()
    }

    #[test]
    fn a_narrow_column_keeps_its_width_beside_wide_ones() {
        assert_eq!(share(&[1, 10, 80, 90], 91), [1, 10, 40, 40]);
        assert_eq!(share(&[5, 6], 40), [5, 6]);
    }

    #[test]
    fn prose_wraps_without_splitting_a_link_from_its_punctuation() {
        let map = map(&[("index", "one two [three four](a.rs), five")]);
        let layout = lay_out(&map, "index", &[], 14);
        assert_eq!(text(&layout), ["index", "", "one two three", "four, five"]);
        assert_eq!(layout.items.len(), 1);
        let rows = layout.items.first().map(|i| (i.first_row, i.last_row));
        assert_eq!(rows, Some((2, 3)));
    }

    #[test]
    fn expansions_and_pending_pages_are_listed_under_their_concept() {
        let map = map(&[
            (
                "index",
                "## Cities\ntext\n```diagram\nCities | Traders\n```\n",
            ),
            ("a", "---\ntitle: Placing\nexpands: index.md#Cities\n---\n"),
            ("b", "---\ntitle: Prices\nexpands: index.md#Traders\n---\n"),
        ]);
        let pending = [Request::new(&map, &[], "index", "Cities", "")];
        let lines = text(&lay_out(&map, "index", &pending, 60));
        let at = |s: &str| lines.iter().position(|l| l == s);
        assert_eq!(at("■ Cities"), Some(2));
        assert_eq!(at("↳ Placing"), Some(3));
        assert_eq!(at("↳ Claude is writing cities.md …"), Some(4));
        assert!(at("↳ Traders: Prices").is_some());
        assert_eq!(lines.iter().filter(|l| l.contains("Placing")).count(), 1);
    }

    #[test]
    fn a_page_whose_concept_is_gone_is_still_reachable_from_the_index() {
        let map = map(&[
            ("index", "## Cities"),
            ("a", "---\ntitle: Lost\nexpands: index.md#Roads\n---\n"),
        ]);
        let lines = text(&lay_out(&map, "index", &[], 60));
        assert_eq!(lines.last().map(String::as_str), Some("↳ Lost"));
    }
}
