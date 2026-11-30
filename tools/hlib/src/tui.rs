//! The interactive library screen: browsing the research index and acting on a card
//! from it.

use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::session;
use hresearch::card::Shape;
use hresearch::{Card, Filter, Index, Related};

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

struct App {
    index: Option<Index>,
    filter: Filter,
    cards: Vec<Card>,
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

const HELP: &str = "/ search  t tags  s shape  d dates  c clear  a/x add/remove tag  \
                    tab related/linked  enter open  J/K scroll  R reload  q quit";

impl App {
    fn new() -> Self {
        let mut app = Self {
            index: None,
            filter: Filter::default(),
            cards: Vec::new(),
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
        let selected = self.selected().map(|c| c.dir.clone());
        match Index::open(&hresearch::Layout::from_env()) {
            Ok(index) => {
                self.vocab = index.tags().unwrap_or_default();
                self.index = Some(index);
                self.status.clear();
            }
            Err(e) => {
                self.index = None;
                self.vocab.clear();
                self.status = e.to_string();
            }
        }
        self.requery();
        if let Some(dir) = selected {
            self.select_dir(&dir);
        }
    }

    fn requery(&mut self) {
        self.cards = match &self.index {
            Some(index) => index.cards(&self.filter).unwrap_or_else(|e| {
                self.status = e.to_string();
                Vec::new()
            }),
            None => Vec::new(),
        };
        self.list
            .select(if self.cards.is_empty() { None } else { Some(0) });
        self.on_select();
    }

    fn selected(&self) -> Option<&Card> {
        self.list.selected().and_then(|i| self.cards.get(i))
    }

    fn select_dir(&mut self, dir: &str) {
        if let Some(i) = self.cards.iter().position(|c| c.dir == dir) {
            self.list.select(Some(i));
            self.on_select();
        }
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
        let Some(last) = self.cards.len().checked_sub(1) else {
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
            KeyCode::Char('j') | KeyCode::Down => self.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Char('g') | KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('J') => self.preview_scroll = self.preview_scroll.saturating_add(5),
            KeyCode::Char('K') => self.preview_scroll = self.preview_scroll.saturating_sub(5),
            KeyCode::Enter => {
                if let Some(card) = self.selected().cloned() {
                    self.open(&card);
                }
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
            KeyCode::Esc => self.mode = Mode::Browse,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('j') | KeyCode::Down if at + 1 < cards.len() => {
                state.select(Some(at + 1))
            }
            KeyCode::Char('k') | KeyCode::Up if at > 0 => state.select(Some(at - 1)),
            KeyCode::Enter => {
                if let Some(card) = cards.get(at) {
                    self.open(card);
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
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
            KeyCode::Char('j') | KeyCode::Down if self.tag_cursor + 1 < len => self.tag_cursor += 1,
            KeyCode::Char('k') | KeyCode::Up => self.tag_cursor = self.tag_cursor.saturating_sub(1),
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
            Mode::Dates => match parse_range(&self.input) {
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
            Constraint::Min(5),
            Constraint::Length(10),
            Constraint::Length(6),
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
            .cards
            .iter()
            .map(|c| {
                let mut spans = vec![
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
                        "YYYY-MM-DD or a prefix, either side empty  enter done  esc cancel".into()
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
                        "j/k move  enter open in hx  l go to card  tab next list"
                    }
                    Mode::TagFilter => "j/k move  space toggle  enter done",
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

fn parse_range(input: &str) -> Result<(Option<String>, Option<String>), String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok((None, None));
    }
    let (from, to) = input
        .split_once("..")
        .ok_or_else(|| format!("dates: expected FROM..TO, got {input}"))?;
    let side = |s: &str, pad: bool| -> Result<Option<String>, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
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
    while !app.quit {
        terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
        if event::poll(Duration::from_millis(500)).map_err(|e| e.to_string())?
            && let Event::Key(key) = event::read().map_err(|e| e.to_string())?
            && key.kind == KeyEventKind::Press
        {
            app.key(key);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_takes_either_side_empty() {
        assert_eq!(
            parse_range("2026-10-01..").unwrap(),
            (Some("2026-10-01".into()), None)
        );
        assert_eq!(
            parse_range("..2026-10-31").unwrap(),
            (None, Some("2026-10-31".into()))
        );
        assert_eq!(parse_range("").unwrap(), (None, None));
    }

    #[test]
    fn a_prefix_upper_bound_includes_the_whole_month() {
        let (_, to) = parse_range("2026-10..2026-10").unwrap();
        let to = to.unwrap();
        assert!("2026-10-31" <= to.as_str());
        assert!("2026-11-01" > to.as_str());
    }

    #[test]
    fn a_range_rejects_text_that_is_not_a_date() {
        assert!(parse_range("october").is_err());
        assert!(parse_range("2026-1x..").is_err());
    }

    #[test]
    fn completion_replaces_only_the_word_being_typed() {
        assert_eq!(current_word("tilemap gr"), "gr");
        assert_eq!(current_word("tilemap "), "");
    }
}
