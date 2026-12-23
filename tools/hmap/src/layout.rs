//! A page laid out as rows of text for a given width, with everything on it that can be
//! selected.

use crate::diagram::{Diagram, Glyph, Part, wrap};
use crate::diff::{Access, Diff, NOTES, OWN};
use crate::expand::{Request, shortened};
use crate::map::{INDEX, Map, Side};
use crate::notes::{Mark, Note};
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
    /// What says that the branch changes something: signs, bars and the borders of boxes.
    Mark(Mark),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub look: Look,
    /// The item this piece belongs to, as an index into `Layout::items`.
    pub item: Option<usize>,
    /// For an arrow or its label, the items of the two boxes it joins.
    pub joins: Option<(usize, usize)>,
    /// The note this piece is part of, by what the note says happens.
    pub tint: Option<Mark>,
}

pub type Row = Vec<Piece>;

/// Something on the page that can be selected, and what following it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Heading,
    /// A diagram box; following it goes to the heading of the same name.
    Node,
    Link(Target),
    /// The first line of a note.
    Note,
    /// Following it goes to a heading or box of a page.
    Concept {
        page: String,
        concept: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    /// The heading or box that expanding this item is about.
    pub concept: Option<String>,
    /// The code a link leads into.
    pub side: Side,
    /// Whether going from change to change stops here.
    pub is_change: bool,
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
        noted: Vec::new(),
        side: Map::side(name),
        in_note: false,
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
    noted: Vec<String>,
    side: Side,
    in_note: bool,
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
        let diff = self.map.noted();
        if let Some(diff) = diff.filter(|_| self.name.starts_with(OWN))
            && page.commit.as_ref() != Some(&diff.digest)
        {
            self.line("The branch moved on since this was written", Look::Pending);
        }
        if let Some(diff) = diff.filter(|_| self.name == INDEX) {
            self.summary(diff);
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
            if matches!(block, Block::Heading { .. }) {
                self.notes_of_section();
            }
            self.block(block, &headings);
        }
        self.notes_of_section();
        if let Some(diff) = diff.filter(|_| self.name == INDEX) {
            self.not_on_the_map(diff);
        }
        if self.name == INDEX {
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

    fn summary(&mut self, diff: &Diff) {
        self.gap();
        let title = format!("What {} changes", diff.pointer.label);
        self.line(&title, Look::Bold);
        let own = diff.pages.get(NOTES);
        let state = match (diff.access, own.map(|p| p.commit.as_ref())) {
            (Access::Gone, _) => Some("The worktree is gone"),
            (Access::NotFetched, _) => Some("The code of the pull request is not here"),
            (Access::Here, None) if diff.files.is_empty() => {
                Some("The branch is the same as main so far")
            }
            (Access::Here, None) => Some("Not written yet; marked is what links to changed code"),
            (Access::Here, Some(commit)) if commit != Some(&diff.digest) => {
                Some("The branch moved on since the notes were written")
            }
            _ => None,
        };
        if let Some(state) = state {
            self.line(state, Look::Pending);
        }
        self.section = None;
        self.within(None, |writer| {
            for block in &diff.notes.summary {
                writer.block(block, &[]);
            }
        });
        let on_pages = |note: &&Note| note.page.is_some() && self.is_placed(note);
        let mut touched: Vec<(String, String, Mark)> = if own.is_some() {
            let notes = diff.notes.notes.iter().filter(on_pages);
            let about = |n: &Note| {
                (
                    n.page.clone().unwrap_or_default(),
                    n.concept.clone(),
                    n.mark,
                )
            };
            notes.map(about).collect()
        } else {
            let touched = diff.touched();
            touched
                .map(|(p, c, m)| (p.to_string(), c.to_string(), m))
                .collect()
        };
        touched.sort_by_key(|(page, ..)| page != INDEX);
        for (page, concept, mark) in touched {
            let title = self.map.pages.get(&page).filter(|_| page != INDEX);
            let place = title.map(|p| format!("  {}", p.title)).unwrap_or_default();
            let label = concept.clone();
            let item = self.item(Kind::Concept { page, concept }, None);
            self.out.rows.push(vec![
                piece(&format!("{} ", mark.sign()), Look::Mark(mark), None),
                piece(&label, Look::Link, Some(item)),
                piece(&place, Look::Dim, None),
            ]);
        }
        self.gap();
        self.line(&"─".repeat(self.prose), Look::Dim);
    }

    fn is_placed(&self, note: &Note) -> bool {
        let page = note.page.as_deref().unwrap_or_default();
        self.map.has_concept(page, &note.concept)
    }

    fn not_on_the_map(&mut self, diff: &Diff) {
        let notes: Vec<&Note> = diff
            .notes
            .notes
            .iter()
            .filter(|n| !self.is_placed(n))
            .collect();
        if notes.is_empty() {
            return;
        }
        self.gap();
        self.line("■ Not on the map", Look::Heading);
        for note in notes {
            self.gap();
            self.section = Some(note.concept.clone());
            self.note(note, true);
        }
    }

    fn notes_of_section(&mut self) {
        if let Some(section) = self.section.clone() {
            self.notes_on(&section, false);
        }
    }

    fn notes_on(&mut self, concept: &str, name_it: bool) {
        let Some(diff) = self.map.noted() else {
            return;
        };
        if self.noted.iter().any(|c| c == concept) {
            return;
        }
        self.noted.push(concept.to_string());
        let section = self.section.replace(concept.to_string());
        for note in diff.notes.on(self.name, concept) {
            self.gap();
            self.note(note, name_it);
        }
        self.section = section;
    }

    fn note(&mut self, note: &Note, name_it: bool) {
        self.within(Some(note.mark), |writer| {
            let item = writer.item(Kind::Note, writer.section.clone());
            if let Some(item) = writer.out.items.get_mut(item) {
                item.is_change = true;
            }
            let (sign, word) = (note.mark.sign(), note.mark.word());
            let name = name_it.then(|| format!(" · {}", note.concept));
            let head = format!("{sign} {word}{}", name.unwrap_or_default());
            for line in wrap(&head, writer.prose) {
                let row = vec![piece(&line, Look::Mark(note.mark), Some(item))];
                writer.out.rows.push(row);
            }
            let first = writer.out.rows.len();
            for block in &note.blocks {
                writer.block(block, &[]);
            }
            if writer.out.rows.get(first).is_some_and(Vec::is_empty) {
                writer.out.rows.remove(first);
            }
        });
        self.gap();
    }

    fn within(&mut self, mark: Option<Mark>, write: impl FnOnce(&mut Self)) {
        const BAR: &str = "┃ ";
        let first = self.out.rows.len();
        let (width, prose) = (self.width, self.prose);
        if mark.is_some() {
            self.width = width.saturating_sub(3).max(1);
            self.prose = prose.saturating_sub(3).max(1);
        }
        self.in_note = true;
        write(self);
        self.in_note = false;
        (self.width, self.prose) = (width, prose);
        let Some(mark) = mark else {
            return;
        };
        while self.out.rows.len() > first && self.out.rows.last().is_some_and(Vec::is_empty) {
            self.out.rows.pop();
        }
        for row in self.out.rows.iter_mut().skip(first) {
            row.insert(0, piece(BAR, Look::Mark(mark), None));
            let used: usize = row.iter().map(|p| p.text.chars().count()).sum();
            row.push(piece(
                &" ".repeat(prose.saturating_sub(used)),
                Look::Plain,
                None,
            ));
            for piece in row {
                piece.tint = Some(mark);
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
            side: self.side,
            is_change: false,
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
            Block::Heading { spans, .. } if self.in_note => {
                self.gap();
                self.line(&plain(spans), Look::Bold);
            }
            Block::Heading { level, spans } => {
                let name = plain(spans);
                self.section = Some(name.clone());
                let item = self.item(Kind::Heading, self.section.clone());
                self.gap();
                let lead = if *level > 2 { "▸ " } else { "■ " };
                let mark = self.map.mark(self.name, &name);
                self.stop_at_unwritten(item, mark);
                let sign = mark.map(|m| format!("{} ", m.sign())).unwrap_or_default();
                let look = mark.map_or(Look::Heading, Look::Mark);
                let text = format!("{lead}{sign}{name}");
                for line in wrap(&text, self.prose) {
                    self.out.rows.push(vec![piece(&line, look, Some(item))]);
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

    fn stop_at_unwritten(&mut self, item: usize, mark: Option<Mark>) {
        let is_noted = |d: &Diff| d.pages.contains_key(NOTES);
        if let Some(item) = self.out.items.get_mut(item) {
            item.is_change = mark.is_some() && !self.map.noted().is_some_and(is_noted);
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
            let is_own = name.starts_with(OWN);
            if is_own && self.map.noted().is_none() {
                continue;
            }
            let lead = if is_own || self.map.changes(name) > 0 {
                format!("{lead}~ ")
            } else {
                lead.clone()
            };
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

    fn side_of(&self, path: &str, name: Option<&str>) -> Side {
        if self.in_note {
            self.map.note_side(path, name)
        } else {
            self.side
        }
    }

    fn look(&self, span: &Span) -> Look {
        match (&span.link, span.style) {
            (Some(Target::Code { path, name }), _)
                if self
                    .map
                    .locate(self.side_of(path, name.as_deref()), path, name.as_deref())
                    .is_err() =>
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
                    if let Target::Code { path, name } = target {
                        let side = self.side_of(path, name.as_deref());
                        if let Some(item) = self.out.items.get_mut(item) {
                            item.side = side;
                        }
                    }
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
        let mut diagram = diagram.clone();
        let marks: Vec<Option<Mark>> = diagram
            .nodes
            .iter()
            .map(|n| self.map.mark(self.name, &n.name).filter(|_| !self.in_note))
            .collect();
        for (node, mark) in diagram.nodes.iter_mut().zip(&marks) {
            node.sign = mark.map(Mark::sign);
        }
        let picture = diagram.draw(self.width);
        let mut order: Vec<usize> = (0..diagram.nodes.len()).collect();
        order.sort_by_key(|i| picture.boxes.get(*i).map(|b| (b.y, b.x)));
        let mut items = vec![0; diagram.nodes.len()];
        for index in order {
            if let (Some(node), Some(slot)) = (diagram.nodes.get(index), items.get_mut(index)) {
                *slot = self.item(Kind::Node, Some(node.name.clone()));
                if !headings.contains(&node.name) {
                    self.stop_at_unwritten(*slot, marks.get(index).copied().flatten());
                }
            }
        }
        for row in &picture.rows {
            self.out.rows.push(pieces(row, &items, &marks));
        }
        for line in wrap(&diagram.caption, self.prose) {
            self.line(&line, Look::Dim);
        }
        for node in &diagram.nodes {
            if !headings.contains(&node.name) && !self.in_note {
                self.expansions(&node.name, true);
                self.notes_on(&node.name, true);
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
        tint: None,
    }
}

fn pieces(row: &[Glyph], items: &[usize], marks: &[Option<Mark>]) -> Row {
    let marked = |node: usize, look| {
        let mark = marks.get(node).copied().flatten();
        mark.map_or(look, Look::Mark)
    };
    let item = |node: usize| items.get(node).copied();
    let joins = |from, to| item(from).zip(item(to));
    let mut out = Row::new();
    for (c, part) in row {
        let (look, item, joins) = match *part {
            Part::Blank => (Look::Plain, None, None),
            Part::Border(n) => (marked(n, Look::Border), item(n), None),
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
                tint: None,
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

    fn noted(notes: &str) -> Map {
        let mut map = map(&[(
            "index",
            "```diagram\nWind | Rain\n```\n## Wind\ntext\n## Rain\nmore",
        )]);
        let diff = Diff::of_pages(std::path::Path::new("/d"), "t", &[(NOTES, notes)]);
        map.diff = Some(diff);
        map
    }

    #[test]
    fn a_note_stands_out_under_the_text_of_its_section() {
        let map =
            noted("---\ncommit: now\n---\nSum.\n## ~ index.md#Wind\nIt turns.\n## + Hail\nNew.");
        let layout = lay_out(&map, "index", &[], 40);
        let lines = text(&layout);
        let at = |s: &str| lines.iter().position(|l| l.trim_end() == s).unwrap();
        assert!(at("Sum.") < at("~ Wind") && at("~ Wind") < at("■ ~ Wind"));
        assert!(at("■ ~ Wind") < at("text") && at("text") < at("┃ ~ changed"));
        assert!(at("┃ It turns.") < at("■ Rain") && at("■ Rain") < at("┃ + new · Hail"));
        let row = &layout.rows[at("┃ It turns.")];
        assert!(row.iter().all(|p| p.tint == Some(Mark::Changed)));
        assert_eq!(
            row.iter().map(|p| p.text.chars().count()).sum::<usize>(),
            40
        );
        assert!(layout.rows[at("text")].iter().all(|p| p.tint.is_none()));
        assert!(lines.iter().any(|l| l.contains("│ ~ Wind │")));
        assert_eq!(layout.items.iter().filter(|i| i.is_change).count(), 2);
    }

    #[test]
    fn hidden_notes_leave_the_page_as_it_is_on_main() {
        let mut map = noted("Sum.\n## ~ index.md#Wind\nIt turns.");
        map.hides_notes = true;
        let hidden = lay_out(&map, "index", &[], 40);
        map.diff = None;
        assert_eq!(hidden.rows, lay_out(&map, "index", &[], 40).rows);
    }
}
