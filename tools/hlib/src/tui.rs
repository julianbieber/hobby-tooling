//! The interactive library screen: browsing the research index and acting on a card
//! from it.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::session;
use hresearch::card::Shape;
use hresearch::{Card, Filter, Index, Related};

const REFRESH_EVERY: Duration = Duration::from_secs(2);
const PREVIEW_LINES: u16 = 8;
const NO_CRATE: &str = "(no crate)";
const UNTAGGED: &str = "(untagged)";
const KEY_SEP: char = '\u{1f}';

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Search,
    Dates,
    AddTags,
    RemoveTags,
    TagFilter,
    Related,
    LinkedFrom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grouping {
    Flat,
    Task,
    Crate,
    Tag,
}

impl Grouping {
    fn next(self) -> Self {
        match self {
            Self::Flat => Self::Task,
            Self::Task => Self::Crate,
            Self::Crate => Self::Tag,
            Self::Tag => Self::Flat,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Task => "task",
            Self::Crate => "crate",
            Self::Tag => "tag",
        }
    }

    fn paths(self, card: &Card) -> Vec<Vec<String>> {
        match self {
            Self::Flat => vec![Vec::new()],
            Self::Task => vec![vec![
                card.project.clone(),
                card.topic.clone(),
                card.task.clone(),
            ]],
            Self::Crate => vec![vec![
                card.krate.clone().unwrap_or_else(|| NO_CRATE.to_string()),
            ]],
            Self::Tag if card.tags.is_empty() => vec![vec![UNTAGGED.to_string()]],
            Self::Tag => card.tags.iter().map(|t| vec![t.clone()]).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Group {
        key: String,
        label: String,
        depth: usize,
        count: usize,
        open: bool,
    },
    Card {
        index: usize,
        depth: usize,
    },
}

impl Row {
    fn depth(&self) -> usize {
        match self {
            Row::Group { depth, .. } | Row::Card { depth, .. } => *depth,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Selection {
    Group(String),
    Card(String),
}

#[derive(Default)]
struct Node {
    children: BTreeMap<(bool, String), Node>,
    cards: Vec<usize>,
    total: BTreeSet<usize>,
}

fn group_key(parent: &str, label: &str) -> String {
    format!("{parent}{KEY_SEP}{label}")
}

fn build_rows(cards: &[Card], grouping: Grouping, open: &BTreeSet<String>) -> Vec<Row> {
    if grouping == Grouping::Flat {
        return (0..cards.len())
            .map(|index| Row::Card { index, depth: 0 })
            .collect();
    }
    let mut root = Node::default();
    for (index, card) in cards.iter().enumerate() {
        for path in grouping.paths(card) {
            let mut node = &mut root;
            for label in path {
                let placeholder = label == NO_CRATE || label == UNTAGGED;
                node = node.children.entry((placeholder, label)).or_default();
                node.total.insert(index);
            }
            node.cards.push(index);
        }
    }
    let mut rows = Vec::new();
    emit(&root, grouping.label(), 0, open, &mut rows);
    rows
}

fn emit(node: &Node, key: &str, depth: usize, open: &BTreeSet<String>, rows: &mut Vec<Row>) {
    for ((_, label), child) in &node.children {
        let key = group_key(key, label);
        let is_open = open.contains(&key);
        rows.push(Row::Group {
            key: key.clone(),
            label: label.clone(),
            depth,
            count: child.total.len(),
            open: is_open,
        });
        if is_open {
            emit(child, &key, depth + 1, open, rows);
        }
    }
    rows.extend(node.cards.iter().map(|&index| Row::Card { index, depth }));
}

fn ancestor_keys(card: &Card, grouping: Grouping) -> Vec<String> {
    let mut keys = Vec::new();
    for path in grouping.paths(card) {
        let mut key = grouping.label().to_string();
        for label in path {
            key = group_key(&key, &label);
            keys.push(key.clone());
        }
    }
    keys
}

struct App {
    index: Option<Index>,
    filter: Filter,
    cards: Vec<Card>,
    grouping: Grouping,
    open: BTreeSet<String>,
    rows: Vec<Row>,
    list: ListState,
    vocab: Vec<(String, usize)>,
    related: Vec<Related>,
    related_list: ListState,
    linked_from: Vec<Card>,
    linked_list: ListState,
    preview: Vec<String>,
    preview_scroll: u16,
    mode: Mode,
    input: String,
    tag_cursor: usize,
    status: String,
    quit: bool,
}

const HELP: &str = "ü/ä move  ö/# fold/unfold  v group  / search  t tags  s shape  d dates  \
                    c clear  a/x add/remove tag  tab related/linked  enter open  Ä/Ü scroll  \
                    R reload  q quit";

impl App {
    fn new() -> Self {
        let mut app = Self {
            index: None,
            filter: Filter::default(),
            cards: Vec::new(),
            grouping: Grouping::Flat,
            open: BTreeSet::new(),
            rows: Vec::new(),
            list: ListState::default(),
            vocab: Vec::new(),
            related: Vec::new(),
            related_list: ListState::default(),
            linked_from: Vec::new(),
            linked_list: ListState::default(),
            preview: Vec::new(),
            preview_scroll: 0,
            mode: Mode::Browse,
            input: String::new(),
            tag_cursor: 0,
            status: String::new(),
            quit: false,
        };
        app.reload();
        app
    }

    fn reload(&mut self) {
        let index = match Index::open(&hresearch::Layout::from_env()) {
            Ok(index) => index,
            Err(e) => {
                self.index = None;
                self.vocab.clear();
                self.status = e.to_string();
                self.cards.clear();
                self.rebuild(None);
                return;
            }
        };
        let cards = match index.cards(&self.filter) {
            Ok(cards) => cards,
            Err(e) => {
                self.status = e.to_string();
                Vec::new()
            }
        };
        let vocab = index.tags().unwrap_or_default();
        let was_down = self.index.is_none();
        self.index = Some(index);
        if was_down {
            self.status.clear();
        }
        if !was_down && cards == self.cards && vocab == self.vocab {
            return;
        }
        self.vocab = vocab;
        self.tag_cursor = self.tag_cursor.min(self.vocab.len().saturating_sub(1));
        self.cards = cards;
        let keep = self.selection();
        self.rebuild(keep);
    }

    fn requery(&mut self) {
        self.cards = match &self.index {
            Some(index) => index.cards(&self.filter).unwrap_or_else(|e| {
                self.status = e.to_string();
                Vec::new()
            }),
            None => Vec::new(),
        };
        self.rows = build_rows(&self.cards, self.grouping, &self.open);
        self.list
            .select(if self.rows.is_empty() { None } else { Some(0) });
        self.on_select();
    }

    fn rebuild(&mut self, keep: Option<Selection>) {
        let at = self.list.selected().unwrap_or(0);
        self.rows = build_rows(&self.cards, self.grouping, &self.open);
        let found = keep.and_then(|sel| self.rows.iter().position(|r| self.is(r, &sel)));
        self.list
            .select(match (found, self.rows.len().checked_sub(1)) {
                (Some(i), _) => Some(i),
                (None, Some(last)) => Some(at.min(last)),
                (None, None) => None,
            });
        self.on_select();
    }

    fn is(&self, row: &Row, sel: &Selection) -> bool {
        match (row, sel) {
            (Row::Group { key, .. }, Selection::Group(want)) => key == want,
            (Row::Card { index, .. }, Selection::Card(dir)) => {
                self.cards.get(*index).is_some_and(|c| c.dir == *dir)
            }
            _ => false,
        }
    }

    fn row(&self) -> Option<&Row> {
        self.list.selected().and_then(|i| self.rows.get(i))
    }

    fn selection(&self) -> Option<Selection> {
        match self.row()? {
            Row::Group { key, .. } => Some(Selection::Group(key.clone())),
            Row::Card { index, .. } => Some(Selection::Card(self.cards.get(*index)?.dir.clone())),
        }
    }

    fn selected(&self) -> Option<&Card> {
        match self.row()? {
            Row::Card { index, .. } => self.cards.get(*index),
            Row::Group { .. } => None,
        }
    }

    fn select_dir(&mut self, dir: &str) {
        let Some(card) = self.cards.iter().find(|c| c.dir == dir) else {
            return;
        };
        self.open.extend(ancestor_keys(card, self.grouping));
        self.rebuild(Some(Selection::Card(dir.to_string())));
    }

    fn on_select(&mut self) {
        self.preview_scroll = 0;
        let Some(card) = self.selected().cloned() else {
            self.preview.clear();
            self.related.clear();
            self.linked_from.clear();
            return;
        };
        self.preview = std::fs::read_to_string(&card.path)
            .map(|t| t.lines().map(String::from).collect())
            .unwrap_or_else(|e| vec![format!("{}: {e}", card.path.display())]);
        self.related = self
            .index
            .as_ref()
            .and_then(|i| i.related(&card).ok())
            .unwrap_or_default();
        self.related_list.select(if self.related.is_empty() {
            None
        } else {
            Some(0)
        });
        self.linked_from = self
            .index
            .as_ref()
            .and_then(|i| i.linked_from(&card).ok())
            .unwrap_or_default();
        self.linked_list.select(if self.linked_from.is_empty() {
            None
        } else {
            Some(0)
        });
    }

    fn step(&mut self, delta: isize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let at = self.list.selected().unwrap_or(0);
        let next = if delta < 0 {
            at.saturating_sub(delta.unsigned_abs())
        } else {
            at.saturating_add(delta.unsigned_abs())
        };
        self.list.select(Some(next.min(last)));
        self.on_select();
    }

    fn set_open(&mut self, key: &str, open: bool) {
        if open {
            self.open.insert(key.to_string());
        } else {
            self.open.remove(key);
        }
        self.rebuild(Some(Selection::Group(key.to_string())));
    }

    fn fold(&mut self) {
        match self.row().cloned() {
            Some(Row::Group {
                key, open: true, ..
            }) => self.set_open(&key, false),
            Some(row) => self.select_parent(row.depth()),
            None => {}
        }
    }

    fn select_parent(&mut self, depth: usize) {
        let at = self.list.selected().unwrap_or(0);
        let parent = self
            .rows
            .iter()
            .take(at)
            .rposition(|r| matches!(r, Row::Group { .. }) && r.depth() < depth);
        if let Some(i) = parent {
            self.list.select(Some(i));
            self.on_select();
        }
    }

    fn unfold(&mut self) {
        if let Some(Row::Group {
            key, open: false, ..
        }) = self.row().cloned()
        {
            self.set_open(&key, true);
        }
    }

    fn activate(&mut self) {
        match self.row().cloned() {
            Some(Row::Group { key, open, .. }) => self.set_open(&key, !open),
            Some(Row::Card { .. }) => {
                if let Some(card) = self.selected().cloned() {
                    self.open(&card);
                }
            }
            None => {}
        }
    }

    fn open(&mut self, card: &Card) {
        self.status = match session::open_in_hx(&card.path) {
            Ok(()) => format!("opened {}", card.path.display()),
            Err(e) => e,
        };
    }

    fn begin(&mut self, mode: Mode, input: String) {
        self.mode = mode;
        self.input = input;
        self.status.clear();
    }

    fn key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.mode {
            Mode::Browse => self.browse_key(key.code),
            Mode::Related | Mode::LinkedFrom => self.side_key(key.code),
            Mode::TagFilter => self.tag_filter_key(key.code),
            Mode::Search | Mode::Dates | Mode::AddTags | Mode::RemoveTags => {
                self.input_key(key.code)
            }
        }
    }

    fn browse_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('ä') | KeyCode::Down => self.step(1),
            KeyCode::Char('ü') | KeyCode::Up => self.step(-1),
            KeyCode::Char('ö') | KeyCode::Left => self.fold(),
            KeyCode::Char('#') | KeyCode::Right => self.unfold(),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Char('g') | KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('Ä') => self.preview_scroll = self.preview_scroll.saturating_add(5),
            KeyCode::Char('Ü') => self.preview_scroll = self.preview_scroll.saturating_sub(5),
            KeyCode::Enter => self.activate(),
            KeyCode::Char('v') => {
                let keep = self.selection();
                self.grouping = self.grouping.next();
                self.rebuild(keep);
            }
            KeyCode::Char('/') => self.begin(Mode::Search, self.filter.terms.clone()),
            KeyCode::Char('d') => {
                let range = format!(
                    "{}..{}",
                    self.filter.from.as_deref().unwrap_or(""),
                    self.filter
                        .to
                        .as_deref()
                        .unwrap_or("")
                        .trim_end_matches('~')
                );
                self.begin(
                    Mode::Dates,
                    if range == ".." { String::new() } else { range },
                );
            }
            KeyCode::Char('a') if self.selected().is_some() => {
                self.begin(Mode::AddTags, String::new())
            }
            KeyCode::Char('x') if self.selected().is_some() => {
                self.begin(Mode::RemoveTags, String::new())
            }
            KeyCode::Char('t') => {
                self.tag_cursor = 0;
                self.begin(Mode::TagFilter, String::new());
            }
            KeyCode::Char('s') => {
                let shapes = Shape::ALL.map(Shape::as_str);
                self.filter.shape = match self.filter.shape.as_deref() {
                    None => shapes.first().map(|x| x.to_string()),
                    Some(s) => shapes
                        .iter()
                        .position(|x| *x == s)
                        .and_then(|i| shapes.get(i + 1))
                        .map(|x| x.to_string()),
                };
                self.requery();
            }
            KeyCode::Char('c') => {
                self.filter = Filter::default();
                self.requery();
            }
            KeyCode::Char('R') => self.reload(),
            KeyCode::Tab => self.mode = self.next_side(Mode::Browse),
            _ => {}
        }
    }

    fn next_side(&self, from: Mode) -> Mode {
        let order = [
            (Mode::Related, !self.related.is_empty()),
            (Mode::LinkedFrom, !self.linked_from.is_empty()),
        ];
        let after = order
            .iter()
            .position(|(m, _)| *m == from)
            .map_or(0, |i| i + 1);
        order
            .iter()
            .skip(after)
            .find(|(_, any)| *any)
            .map_or(Mode::Browse, |(m, _)| *m)
    }

    fn side(&mut self) -> (Vec<Card>, &mut ListState) {
        if self.mode == Mode::LinkedFrom {
            (self.linked_from.clone(), &mut self.linked_list)
        } else {
            (
                self.related.iter().map(|r| r.card.clone()).collect(),
                &mut self.related_list,
            )
        }
    }

    fn side_key(&mut self, code: KeyCode) {
        let (cards, state) = self.side();
        let at = state.selected().unwrap_or(0);
        match code {
            KeyCode::Tab => self.mode = self.next_side(self.mode),
            KeyCode::Esc | KeyCode::Char('ö') | KeyCode::Left => self.mode = Mode::Browse,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('ä') | KeyCode::Down if at + 1 < cards.len() => {
                state.select(Some(at + 1))
            }
            KeyCode::Char('ü') | KeyCode::Up if at > 0 => state.select(Some(at - 1)),
            KeyCode::Enter => {
                if let Some(card) = cards.get(at) {
                    self.open(card);
                }
            }
            KeyCode::Char('#') | KeyCode::Right => {
                let Some(dir) = cards.get(at).map(|c| c.dir.clone()) else {
                    return;
                };
                if !self.cards.iter().any(|c| c.dir == dir) {
                    self.filter = Filter::default();
                    self.requery();
                }
                self.select_dir(&dir);
                self.mode = Mode::Browse;
            }
            _ => {}
        }
    }

    fn tag_filter_key(&mut self, code: KeyCode) {
        let len = self.vocab.len();
        match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('t') => self.mode = Mode::Browse,
            KeyCode::Char('ä') | KeyCode::Down if self.tag_cursor + 1 < len => {
                self.tag_cursor += 1
            }
            KeyCode::Char('ü') | KeyCode::Up => {
                self.tag_cursor = self.tag_cursor.saturating_sub(1)
            }
            KeyCode::Char(' ') => {
                let Some((tag, _)) = self.vocab.get(self.tag_cursor) else {
                    return;
                };
                let tag = tag.clone();
                if let Some(i) = self.filter.tags.iter().position(|t| *t == tag) {
                    self.filter.tags.remove(i);
                } else {
                    self.filter.tags.push(tag);
                }
                self.requery();
            }
            _ => {}
        }
    }

    fn input_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                if self.mode == Mode::Search {
                    self.filter.terms.clear();
                    self.requery();
                }
                self.mode = Mode::Browse;
            }
            KeyCode::Enter => {
                let mode = self.mode;
                self.mode = Mode::Browse;
                self.submit(mode);
            }
            KeyCode::Tab => {
                if let Some(first) = self.suggestions().into_iter().next() {
                    let keep = self.input.len() - current_word(&self.input).len();
                    self.input.truncate(keep);
                    self.input.push_str(&first);
                    self.input.push(' ');
                }
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.live();
            }
            KeyCode::Char(ch) => {
                self.input.push(ch);
                self.live();
            }
            _ => {}
        }
    }

    fn live(&mut self) {
        if self.mode == Mode::Search {
            self.filter.terms = self.input.clone();
            self.requery();
        }
    }

    fn submit(&mut self, mode: Mode) {
        match mode {
            Mode::Dates => match parse_range(&self.input, jiff::Zoned::now().date()) {
                Ok((from, to)) => {
                    self.filter.from = from;
                    self.filter.to = to;
                    self.requery();
                }
                Err(e) => self.status = e,
            },
            Mode::AddTags | Mode::RemoveTags => {
                let Some(card) = self.selected().cloned() else {
                    return;
                };
                let tags: Vec<String> = self.input.split_whitespace().map(String::from).collect();
                if tags.is_empty() {
                    return;
                }
                match hresearch::set_tags(&card.path, &tags, mode == Mode::RemoveTags) {
                    Ok(now) => {
                        self.reload();
                        self.status = format!("tags: {}", now.join(" "));
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
            _ => {}
        }
    }

    fn suggestions(&self) -> Vec<String> {
        let word = current_word(&self.input);
        let typed: Vec<&str> = self.input.split_whitespace().collect();
        let on_card = self.selected().map(|c| c.tags.clone()).unwrap_or_default();
        let pool: Vec<String> = match self.mode {
            Mode::AddTags => self
                .vocab
                .iter()
                .map(|(t, _)| t.clone())
                .filter(|t| !on_card.contains(t))
                .collect(),
            Mode::RemoveTags => on_card,
            _ => Vec::new(),
        };
        pool.into_iter()
            .filter(|t| t.starts_with(word) && !typed.contains(&t.as_str()))
            .take(8)
            .collect()
    }

    fn draw(&mut self, frame: &mut Frame) {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .areas(frame.area());
        frame.render_widget(Paragraph::new(self.header_line()), header);

        let [left, right] =
            Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)])
                .areas(body);
        self.draw_list(frame, left);
        let [preview, related, linked] = Layout::vertical([
            Constraint::Length(PREVIEW_LINES + 2),
            Constraint::Fill(2),
            Constraint::Fill(1),
        ])
        .areas(right);
        self.draw_preview(frame, preview);
        self.draw_related(frame, related);
        self.draw_linked_from(frame, linked);
        self.draw_footer(frame, footer);
        if self.mode == Mode::TagFilter {
            self.draw_tag_filter(frame, left);
        }
    }

    fn header_line(&self) -> Line<'static> {
        let mut spans = vec![
            Span::styled("hlib", Style::new().bold()),
            Span::raw(format!("  {} cards", self.cards.len())),
        ];
        if self.grouping != Grouping::Flat {
            spans.push(Span::raw(format!("  by {}", self.grouping.label())));
        }
        let f = &self.filter;
        if !f.terms.is_empty() {
            spans.push(Span::raw(format!("  search \"{}\"", f.terms)));
        }
        if !f.tags.is_empty() {
            spans.push(Span::raw(format!("  tags {}", f.tags.join("+"))));
        }
        if let Some(shape) = &f.shape {
            spans.push(Span::raw(format!("  shape {shape}")));
        }
        if f.from.is_some() || f.to.is_some() {
            spans.push(Span::raw(format!(
                "  dates {}..{}",
                f.from.as_deref().unwrap_or(""),
                f.to.as_deref().unwrap_or("").trim_end_matches('~')
            )));
        }
        Line::from(spans)
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .rows
            .iter()
            .map(|row| match row {
                Row::Group {
                    label,
                    depth,
                    count,
                    open,
                    ..
                } => ListItem::new(Line::from(vec![
                    Span::raw("  ".repeat(*depth)),
                    Span::styled(
                        format!("{} {label}", if *open { "▾" } else { "▸" }),
                        Style::new().bold(),
                    ),
                    Span::styled(format!(" ({count})"), Style::new().fg(Color::DarkGray)),
                ])),
                Row::Card { index, depth } => {
                    let Some(c) = self.cards.get(*index) else {
                        return ListItem::new("");
                    };
                    let mut spans = vec![
                        Span::raw("  ".repeat(*depth)),
                        Span::styled(format!("{} ", c.date), Style::new().fg(Color::DarkGray)),
                        Span::styled(format!("{:<6} ", c.shape), Style::new().fg(Color::Cyan)),
                        Span::raw(c.question.clone()),
                    ];
                    for t in &c.tags {
                        spans.push(Span::styled(
                            format!(" #{t}"),
                            Style::new().fg(Color::Yellow),
                        ));
                    }
                    ListItem::new(Line::from(spans))
                }
            })
            .collect();
        let focused = !matches!(self.mode, Mode::Related | Mode::LinkedFrom);
        let list = List::new(items)
            .block(pane_block("cards", focused))
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(list, area, &mut self.list);
    }

    fn draw_preview(&self, frame: &mut Frame, area: Rect) {
        let title = self
            .selected()
            .map(|c| format!("{}  {}", c.location(), crate_label(c)))
            .unwrap_or_default();
        let lines: Vec<Line> = self.preview.iter().map(|l| Line::raw(l.clone())).collect();
        frame.render_widget(
            Paragraph::new(lines)
                .block(pane_block(&title, false))
                .scroll((self.preview_scroll, 0)),
            area,
        );
    }

    fn draw_related(&mut self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .related
            .iter()
            .map(|r| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{}  ", r.reasons()), Style::new().fg(Color::Green)),
                    Span::raw(r.card.question.clone()),
                ]))
            })
            .collect();
        let focused = self.mode == Mode::Related;
        let list = List::new(items)
            .block(pane_block(
                &format!("related ({})", self.related.len()),
                focused,
            ))
            .highlight_style(if focused {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            });
        frame.render_stateful_widget(list, area, &mut self.related_list);
    }

    fn draw_linked_from(&mut self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .linked_from
            .iter()
            .map(|c| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{}  ", c.location()), Style::new().fg(Color::Green)),
                    Span::raw(c.question.clone()),
                ]))
            })
            .collect();
        let focused = self.mode == Mode::LinkedFrom;
        let list = List::new(items)
            .block(pane_block(
                &format!("linked from ({})", self.linked_from.len()),
                focused,
            ))
            .highlight_style(if focused {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            });
        frame.render_stateful_widget(list, area, &mut self.linked_list);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let prompt = match self.mode {
            Mode::Search => Some("search: "),
            Mode::Dates => Some("dates FROM..TO: "),
            Mode::AddTags => Some("add tags: "),
            Mode::RemoveTags => Some("remove tags: "),
            _ => None,
        };
        let [first, second] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
        match prompt {
            Some(prompt) => {
                frame.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(prompt, Style::new().bold()),
                        Span::raw(self.input.clone()),
                        Span::styled("▏", Style::new().fg(Color::Yellow)),
                    ])),
                    first,
                );
                let hint = self.suggestions().join("  ");
                frame.render_widget(
                    Paragraph::new(if !hint.is_empty() {
                        format!("tab: {hint}")
                    } else if self.mode == Mode::Dates {
                        "YYYY-MM-DD, a prefix, or 3d / 2w ago; either side empty; 3d alone is \
                         3d..  enter done  esc cancel"
                            .into()
                    } else {
                        "enter done  esc cancel".into()
                    })
                    .fg(Color::DarkGray),
                    second,
                );
            }
            None => {
                let help = match self.mode {
                    Mode::Related | Mode::LinkedFrom => {
                        "ü/ä move  enter open in hx  # go to card  ö back  tab next list"
                    }
                    Mode::TagFilter => "ü/ä move  space toggle  enter done",
                    _ => HELP,
                };
                frame.render_widget(Paragraph::new(help).fg(Color::DarkGray), first);
                frame.render_widget(
                    Paragraph::new(self.status.clone()).fg(Color::Yellow),
                    second,
                );
            }
        }
    }

    fn draw_tag_filter(&self, frame: &mut Frame, over: Rect) {
        let height = u16::try_from(self.vocab.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .min(over.height);
        let width = over.width.min(40);
        let area = Rect {
            x: over.x + 2,
            y: over.y + 1,
            width: width.saturating_sub(4),
            height,
        };
        let items: Vec<ListItem> = self
            .vocab
            .iter()
            .map(|(tag, count)| {
                let mark = if self.filter.tags.contains(tag) {
                    "[x]"
                } else {
                    "[ ]"
                };
                ListItem::new(format!("{mark} {tag} ({count})"))
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(self.tag_cursor));
        frame.render_widget(Clear, area);
        let empty = items.is_empty();
        let list = List::new(items)
            .block(pane_block(
                if empty {
                    "no tags yet"
                } else {
                    "filter by tags"
                },
                true,
            ))
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(list, area, &mut state);
    }
}

fn pane_block(title: &str, focused: bool) -> Block<'static> {
    let style = if focused {
        Style::new().fg(Color::Cyan)
    } else {
        Style::new().fg(Color::DarkGray)
    };
    Block::new()
        .borders(Borders::ALL)
        .border_style(style)
        .title(title.to_string())
}

fn crate_label(card: &Card) -> String {
    match (&card.krate, &card.version) {
        (Some(k), Some(v)) => format!("{k}@{v}"),
        _ => String::new(),
    }
}

fn current_word(input: &str) -> &str {
    if input.ends_with(' ') {
        ""
    } else {
        input.rsplit(' ').next().unwrap_or("")
    }
}

fn days_ago(s: &str, today: jiff::civil::Date) -> Option<Result<String, String>> {
    let (number, unit) = s.split_at_checked(s.len().checked_sub(1)?)?;
    let per = match unit {
        "d" => 1,
        "w" => 7,
        _ => return None,
    };
    let n: i64 = number.parse().ok()?;
    let date = n
        .checked_mul(per)
        .and_then(|days| jiff::Span::new().try_days(days).ok())
        .and_then(|span| today.checked_sub(span).ok());
    Some(
        date.map(|d| d.to_string())
            .ok_or_else(|| format!("dates: too far back: {s}")),
    )
}

fn parse_range(
    input: &str,
    today: jiff::civil::Date,
) -> Result<(Option<String>, Option<String>), String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok((None, None));
    }
    let side = |s: &str, pad: bool| -> Result<Option<String>, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        if let Some(date) = days_ago(s, today) {
            return date.map(Some);
        }
        if s.len() > 10 || !s.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return Err(format!("dates: not a date: {s}"));
        }
        Ok(Some(if pad && s.len() < 10 {
            format!("{s}~")
        } else {
            s.to_string()
        }))
    };
    let Some((from, to)) = input.split_once("..") else {
        return match days_ago(input, today) {
            Some(date) => Ok((Some(date?), None)),
            None => Err(format!("dates: expected FROM..TO or 3d / 2w, got {input}")),
        };
    };
    Ok((side(from, false)?, side(to, true)?))
}

/// Runs the library screen until `q`.
pub fn run() -> Result<(), String> {
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal) -> Result<(), String> {
    let mut app = App::new();
    let mut refreshed = Instant::now();
    while !app.quit {
        terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
        if event::poll(Duration::from_millis(500)).map_err(|e| e.to_string())?
            && let Event::Key(key) = event::read().map_err(|e| e.to_string())?
            && key.kind == KeyEventKind::Press
        {
            app.key(key);
        }
        if refreshed.elapsed() >= REFRESH_EVERY {
            app.reload();
            refreshed = Instant::now();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn today() -> jiff::civil::Date {
        jiff::civil::date(2026, 12, 3)
    }

    fn card(dir: &str, project: &str, task: &str, krate: Option<&str>, tags: &[&str]) -> Card {
        Card {
            dir: dir.into(),
            path: PathBuf::from(dir),
            project: project.into(),
            topic: "t".into(),
            task: task.into(),
            date: "2026-12-01".into(),
            shape: "card".into(),
            question: dir.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            krate: krate.map(String::from),
            version: None,
        }
    }

    fn labels(rows: &[Row], cards: &[Card]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Group {
                    label,
                    depth,
                    count,
                    ..
                } => format!("{depth}:{label}({count})"),
                Row::Card { index, depth } => format!("{depth}:{}", cards[*index].dir),
            })
            .collect()
    }

    fn cards() -> Vec<Card> {
        vec![
            card("a", "p1", "x", Some("bevy"), &["ui", "ecs"]),
            card("b", "p2", "y", None, &[]),
            card("c", "p1", "x", Some("bevy"), &["ui"]),
        ]
    }

    #[test]
    fn a_range_takes_either_side_empty() {
        assert_eq!(
            parse_range("2026-10-01..", today()).unwrap(),
            (Some("2026-10-01".into()), None)
        );
        assert_eq!(
            parse_range("..2026-10-31", today()).unwrap(),
            (None, Some("2026-10-31".into()))
        );
        assert_eq!(parse_range("", today()).unwrap(), (None, None));
    }

    #[test]
    fn a_prefix_upper_bound_includes_the_whole_month() {
        let (_, to) = parse_range("2026-10..2026-10", today()).unwrap();
        let to = to.unwrap();
        assert!("2026-10-31" <= to.as_str());
        assert!("2026-11-01" > to.as_str());
    }

    #[test]
    fn a_range_rejects_text_that_is_not_a_date() {
        assert!(parse_range("october", today()).is_err());
        assert!(parse_range("2026-1x..", today()).is_err());
        assert!(parse_range("3m", today()).is_err());
    }

    #[test]
    fn days_and_weeks_count_back_from_today() {
        assert_eq!(
            parse_range("3d..", today()).unwrap(),
            (Some("2026-11-30".into()), None)
        );
        assert_eq!(
            parse_range("2w..1d", today()).unwrap(),
            (Some("2026-11-19".into()), Some("2026-12-02".into()))
        );
    }

    #[test]
    fn a_relative_date_alone_means_from_then_on() {
        assert_eq!(
            parse_range("7d", today()).unwrap(),
            (Some("2026-11-26".into()), None)
        );
    }

    #[test]
    fn completion_replaces_only_the_word_being_typed() {
        assert_eq!(current_word("tilemap gr"), "gr");
        assert_eq!(current_word("tilemap "), "");
    }

    #[test]
    fn flat_lists_every_card_without_groups() {
        let cards = cards();
        let rows = build_rows(&cards, Grouping::Flat, &BTreeSet::new());
        assert_eq!(labels(&rows, &cards), ["0:a", "0:b", "0:c"]);
    }

    #[test]
    fn groups_start_folded_with_their_card_counts() {
        let cards = cards();
        let rows = build_rows(&cards, Grouping::Task, &BTreeSet::new());
        assert_eq!(labels(&rows, &cards), ["0:p1(2)", "0:p2(1)"]);
    }

    #[test]
    fn task_grouping_nests_project_topic_and_task() {
        let cards = cards();
        let open: BTreeSet<String> = ancestor_keys(&cards[0], Grouping::Task)
            .into_iter()
            .collect();
        let rows = build_rows(&cards, Grouping::Task, &open);
        assert_eq!(
            labels(&rows, &cards),
            ["0:p1(2)", "1:t(2)", "2:x(2)", "3:a", "3:c", "0:p2(1)"]
        );
    }

    #[test]
    fn a_card_is_listed_under_each_of_its_tags() {
        let cards = cards();
        let open: BTreeSet<String> = ["ecs", "ui", UNTAGGED]
            .iter()
            .map(|t| group_key("tag", t))
            .collect();
        let rows = build_rows(&cards, Grouping::Tag, &open);
        assert_eq!(
            labels(&rows, &cards),
            [
                "0:ecs(1)",
                "1:a",
                "0:ui(2)",
                "1:a",
                "1:c",
                "0:(untagged)(1)",
                "1:b"
            ]
        );
    }

    #[test]
    fn cards_without_a_crate_are_grouped_last() {
        let cards = cards();
        let rows = build_rows(&cards, Grouping::Crate, &BTreeSet::new());
        assert_eq!(labels(&rows, &cards), ["0:bevy(2)", "0:(no crate)(1)"]);
    }
}
