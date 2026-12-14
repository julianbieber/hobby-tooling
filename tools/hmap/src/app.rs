//! The viewer: one page on the screen, moving through what can be selected on it, and
//! the field that asks Claude for a further page.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::diagram::wrap;
use crate::expand::Request;
use crate::layout::{Item, Kind, Layout, Look, lay_out};
use crate::map::{INDEX, Map};
use crate::page::Target;
use crate::session;

const RELOAD: Duration = Duration::from_secs(1);
const MARGIN: u16 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Spot {
    page: String,
    selected: Option<usize>,
    scroll: usize,
}

type Fingerprint = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

struct App {
    map: Map,
    seen: Fingerprint,
    checked: Instant,
    at: Spot,
    back: Vec<Spot>,
    pending: Vec<Request>,
    ready: Option<String>,
    field: Option<(String, String)>,
    status: Option<String>,
    layout: Layout,
    area: Rect,
    quit: bool,
}

/// Shows `map` in this terminal until it is closed. Pages written meanwhile appear by
/// themselves.
pub fn run(map: Map) -> Result<(), String> {
    let mut terminal = ratatui::init();
    let mut result = execute!(std::io::stdout(), EnableMouseCapture, EnableBracketedPaste);
    if result.is_ok() {
        result = App::new(map).event_loop(&mut terminal);
    }
    let _ = execute!(
        std::io::stdout(),
        DisableMouseCapture,
        DisableBracketedPaste
    );
    ratatui::restore();
    result.map_err(|e| format!("terminal: {e}"))
}

impl App {
    fn new(map: Map) -> Self {
        let mut app = App {
            seen: Fingerprint::new(),
            map,
            checked: Instant::now(),
            at: Spot {
                page: INDEX.to_string(),
                ..Spot::default()
            },
            back: Vec::new(),
            pending: Vec::new(),
            ready: None,
            field: None,
            status: None,
            layout: Layout::default(),
            area: Rect::default(),
            quit: false,
        };
        app.seen = app.fingerprint();
        app
    }

    fn event_loop(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.quit {
            terminal.draw(|frame| self.draw(frame))?;
            if event::poll(Duration::from_millis(250))? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
                    Event::Paste(text) => {
                        if let Some((_, typed)) = &mut self.field {
                            typed.push_str(&text);
                        }
                    }
                    Event::Mouse(mouse) => match mouse.kind {
                        MouseEventKind::ScrollDown => self.scroll(3),
                        MouseEventKind::ScrollUp => self.scroll(-3),
                        MouseEventKind::Down(MouseButton::Left) => {
                            self.click(mouse.column, mouse.row);
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            if self.checked.elapsed() >= RELOAD {
                self.reload();
            }
        }
        Ok(())
    }

    fn fingerprint(&self) -> Fingerprint {
        std::fs::read_dir(&self.map.location)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                Some((entry.path(), (meta.modified().ok(), meta.len())))
            })
            .collect()
    }

    fn reload(&mut self) {
        self.checked = Instant::now();
        let now = self.fingerprint();
        if now == self.seen {
            return;
        }
        match Map::load(&self.map.dir, &self.map.location) {
            Ok(map) => {
                self.map = map;
                self.seen = now;
                self.take_ready();
            }
            Err(message) => self.status = Some(message),
        }
    }

    fn take_ready(&mut self) {
        let written = |r: &Request| self.map.pages.contains_key(&r.name);
        if let Some(request) = self.pending.iter().rfind(|r| written(r)) {
            self.ready = Some(request.name.clone());
            self.status = None;
        }
        let pages = &self.map.pages;
        self.pending.retain(|r| !pages.contains_key(&r.name));
    }

    fn key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.field.is_some() {
            self.field_key(key.code, control);
            return;
        }
        self.status = None;
        let page = isize::from(i16::try_from(self.area.height).unwrap_or(20)) - 2;
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('ä') | KeyCode::Down => self.step(true),
            KeyCode::Char('ü') | KeyCode::Up => self.step(false),
            KeyCode::Char('#') | KeyCode::Right | KeyCode::Enter => self.follow(),
            KeyCode::Char('ö') | KeyCode::Left | KeyCode::Backspace => self.go_back(),
            KeyCode::Char('Ä') => self.scroll(5),
            KeyCode::Char('Ü') => self.scroll(-5),
            KeyCode::Char(' ') | KeyCode::PageDown => self.scroll(page),
            KeyCode::PageUp => self.scroll(-page),
            KeyCode::Char('g') | KeyCode::Home => self.scroll(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.scroll(isize::MAX / 2),
            KeyCode::Char('e') => self.begin_field(),
            KeyCode::Char('n') => {
                if let Some(name) = self.ready.take() {
                    self.go_to(&name);
                }
            }
            _ => {}
        }
    }

    fn field_key(&mut self, code: KeyCode, control: bool) {
        let Some((concept, typed)) = &mut self.field else {
            return;
        };
        match code {
            KeyCode::Esc => self.field = None,
            KeyCode::Enter => {
                let (concept, typed) = (concept.clone(), typed.clone());
                self.ask(&concept, &typed);
            }
            KeyCode::Backspace => {
                typed.pop();
            }
            KeyCode::Char('u') if control => typed.clear(),
            KeyCode::Char(c) if !control => typed.push(c),
            _ => {}
        }
    }

    fn ask(&mut self, concept: &str, details: &str) {
        let request = Request::new(&self.map, &self.pending, &self.at.page, concept, details);
        match session::ask_claude(&request.message(&self.map)) {
            Ok(()) => {
                self.field = None;
                self.status = Some(format!("asked Claude for {}.md", request.name));
                self.pending.push(request);
            }
            Err(message) => self.status = Some(message),
        }
    }

    fn selected(&self) -> Option<&Item> {
        self.layout.items.get(self.at.selected?)
    }

    fn begin_field(&mut self) {
        match self.selected().and_then(|i| i.concept.clone()) {
            Some(concept) => self.field = Some((concept, String::new())),
            None => self.status = Some("select a heading or a box to expand".to_string()),
        }
    }

    fn visible(&self, item: &Item) -> bool {
        let height = usize::from(self.area.height);
        item.first_row >= self.at.scroll && item.first_row < self.at.scroll + height
    }

    fn step(&mut self, down: bool) {
        let items = self.layout.items.iter().enumerate();
        let current = self.at.selected.filter(|_| {
            let item = self.selected();
            item.is_some_and(|i| self.visible(i))
        });
        let next = match (current, down) {
            (Some(i), true) => Some(i + 1).filter(|i| *i < self.layout.items.len()),
            (Some(i), false) => i.checked_sub(1),
            (None, true) => items
                .clone()
                .find(|(_, i)| i.first_row >= self.at.scroll)
                .map(|(i, _)| i),
            (None, false) => items
                .clone()
                .rfind(|(_, i)| i.first_row < self.at.scroll + usize::from(self.area.height))
                .map(|(i, _)| i),
        };
        let half = isize::from(i16::try_from(self.area.height / 2).unwrap_or(10)).max(1);
        let Some((index, item)) = next.and_then(|i| Some((i, self.layout.items.get(i)?))) else {
            self.scroll(if down { half } else { -half });
            return;
        };
        let bottom = self.at.scroll + usize::from(self.area.height);
        if down && item.last_row >= bottom {
            let need = item.last_row + 3 - bottom;
            if need > half.unsigned_abs() && item.first_row >= bottom {
                self.scroll(half);
                if !self
                    .layout
                    .items
                    .get(index)
                    .is_some_and(|i| self.visible(i))
                {
                    return;
                }
            } else {
                self.at.scroll += need;
            }
        } else if !down && item.first_row < self.at.scroll {
            let need = self.at.scroll - item.first_row.saturating_sub(2);
            if need > half.unsigned_abs() {
                self.scroll(-half);
                if !self
                    .layout
                    .items
                    .get(index)
                    .is_some_and(|i| self.visible(i))
                {
                    return;
                }
            } else {
                self.at.scroll -= need;
            }
        }
        self.at.selected = Some(index);
    }

    fn scroll(&mut self, by: isize) {
        let last = self
            .layout
            .rows
            .len()
            .saturating_sub(usize::from(self.area.height));
        self.at.scroll = self.at.scroll.saturating_add_signed(by).min(last);
    }

    fn click(&mut self, column: u16, row: u16) {
        if self.field.is_some() {
            return;
        }
        let Some(y) = row.checked_sub(self.area.y).map(usize::from) else {
            return;
        };
        let Some(x) = column.checked_sub(self.area.x).map(usize::from) else {
            return;
        };
        if row >= self.area.bottom() {
            return;
        }
        let mut end = 0;
        let hit = self
            .layout
            .rows
            .get(self.at.scroll + y)
            .and_then(|r| {
                r.iter().find(|p| {
                    end += p.text.chars().count();
                    x < end
                })
            })
            .and_then(|p| p.item);
        let Some(index) = hit else {
            return;
        };
        self.status = None;
        let again = self.at.selected == Some(index);
        self.at.selected = Some(index);
        let is_link = self
            .selected()
            .is_some_and(|i| matches!(i.kind, Kind::Link(_)));
        if is_link || again {
            self.follow();
        }
    }

    fn follow(&mut self) {
        let Some(item) = self.selected().cloned() else {
            return;
        };
        match item.kind {
            Kind::Heading => self.status = Some("e expands this heading".to_string()),
            Kind::Node => {
                let name = item.concept.unwrap_or_default();
                let heading = self.layout.items.iter().position(|i| {
                    i.kind == Kind::Heading && i.concept.as_deref() == Some(name.as_str())
                });
                match heading.and_then(|h| Some((h, self.layout.items.get(h)?.first_row))) {
                    Some((index, row)) => {
                        self.back.push(self.at.clone());
                        self.at.selected = Some(index);
                        self.at.scroll = 0;
                        self.scroll(isize::try_from(row.saturating_sub(1)).unwrap_or(0));
                    }
                    None => self.status = Some(format!("no section on {name} yet; e expands it")),
                }
            }
            Kind::Link(Target::Page(name)) => self.go_to(&name),
            Kind::Link(Target::Code { path, name }) => {
                let opened = self
                    .map
                    .locate(&path, name.as_deref())
                    .and_then(|place| session::open_in_hx(&place));
                self.status = opened.err();
            }
            Kind::Link(Target::Url(url)) => {
                let opened = std::process::Command::new("xdg-open")
                    .arg(&url)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                self.status = opened.err().map(|e| format!("xdg-open: {e}"));
            }
        }
    }

    fn go_to(&mut self, page: &str) {
        if !self.map.pages.contains_key(page) {
            self.status = Some(format!("{page}.md does not exist"));
            return;
        }
        if self.ready.as_deref() == Some(page) {
            self.ready = None;
        }
        let next = Spot {
            page: page.to_string(),
            ..Spot::default()
        };
        self.back.push(std::mem::replace(&mut self.at, next));
    }

    fn go_back(&mut self) {
        if let Some(spot) = self.back.pop() {
            self.at = spot;
        } else if self.at.page != INDEX {
            self.at = Spot {
                page: INDEX.to_string(),
                ..Spot::default()
            };
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let typed = self.field.as_ref().map(|(_, typed)| typed.clone());
        let inner = usize::from(frame.area().width.saturating_sub(4)).max(1);
        let lines = typed.map(|t| wrap(&format!("{t}█"), inner));
        let field_height = lines.as_ref().map_or(0, |l| l.len().clamp(3, 10) + 2);
        let [body, field, footer] = frame.area().layout(&ratatui::layout::Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(u16::try_from(field_height).unwrap_or(5)),
            Constraint::Length(1),
        ]));
        self.area = Rect {
            x: body.x + MARGIN,
            width: body.width.saturating_sub(2 * MARGIN),
            ..body
        };
        self.lay_out();
        let rows: Vec<Line> = self
            .layout
            .rows
            .iter()
            .skip(self.at.scroll)
            .take(usize::from(self.area.height))
            .map(|row| {
                let spans = row.iter().map(|p| {
                    let selected = self.at.selected.is_some() && p.item == self.at.selected;
                    let joined = p.joins.is_some_and(|(a, b)| {
                        self.at.selected == Some(a) || self.at.selected == Some(b)
                    });
                    Span::styled(p.text.as_str(), style(p.look, selected, joined))
                });
                Line::from(spans.collect::<Vec<_>>())
            })
            .collect();
        frame.render_widget(Paragraph::new(rows), self.area);
        if let (Some(lines), Some((concept, _))) = (lines, &self.field) {
            let shown = lines.len().saturating_sub(10);
            let text: Vec<Line> = lines.into_iter().skip(shown).map(Line::from).collect();
            let block = Block::bordered()
                .title(format!(" Expand “{concept}”: what do you want to know? "))
                .border_style(Style::new().fg(Color::Yellow));
            frame.render_widget(Clear, field);
            frame.render_widget(Paragraph::new(text).block(block), field);
        }
        frame.render_widget(self.footer(), footer);
    }

    fn lay_out(&mut self) {
        let width = usize::from(self.area.width);
        self.layout = lay_out(&self.map, &self.at.page, &self.pending, width);
        self.at.selected = self.at.selected.filter(|i| *i < self.layout.items.len());
        self.scroll(0);
    }

    fn footer(&self) -> Line<'static> {
        let dim = Style::new().fg(Color::DarkGray);
        if let Some(status) = &self.status {
            return Line::styled(format!(" {status}"), Style::new().fg(Color::Yellow));
        }
        if self.field.is_some() {
            return Line::styled(" enter ask Claude · esc cancel · ctrl-u clear", dim);
        }
        let keys = " ü/ä move · # follow · ö back · e expand · space/Ä/Ü scroll · q quit";
        match &self.ready {
            Some(name) => Line::from(vec![
                Span::styled(
                    format!(" {name}.md is ready: n opens it "),
                    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
                ),
                Span::styled(keys, dim),
            ]),
            None => Line::styled(keys, dim),
        }
    }
}

fn style(look: Look, selected: bool, joined: bool) -> Style {
    let plain = Style::new();
    let style = match look {
        Look::Plain => plain,
        Look::Dim => plain.fg(Color::Gray).add_modifier(Modifier::DIM),
        Look::Bold => plain.add_modifier(Modifier::BOLD),
        Look::Italic => plain.add_modifier(Modifier::ITALIC),
        Look::Code => plain.fg(Color::Green),
        Look::Link => plain.fg(Color::Blue).add_modifier(Modifier::UNDERLINED),
        Look::DeadLink => plain.fg(Color::Red).add_modifier(Modifier::CROSSED_OUT),
        Look::Title => plain
            .fg(Color::Magenta)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        Look::Heading => plain.fg(Color::Magenta).add_modifier(Modifier::BOLD),
        Look::Border => plain.fg(Color::Cyan),
        Look::Line => plain.fg(Color::Gray),
        Look::Fault => plain.fg(Color::Red),
        Look::Pending => plain.fg(Color::Yellow),
    };
    match look {
        Look::Border if selected => plain.fg(Color::Yellow).add_modifier(Modifier::BOLD),
        Look::Bold | Look::Plain if selected => style.fg(Color::Yellow),
        Look::Line | Look::Dim if joined => plain.fg(Color::Yellow),
        _ if selected => style.add_modifier(Modifier::REVERSED),
        _ => style,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Page;

    const PAGE: &str = "\
## Parts
```diagram
Cities | Roads

Cities -> Roads
```
## Cities
see [[more]]
";

    fn app(source: &str) -> App {
        let pages = [("index", source), ("more", "# More")];
        let mut app = App::new(Map {
            pages: pages
                .iter()
                .map(|(n, s)| ((*n).to_string(), Page::parse(n, s)))
                .collect(),
            ..Map::default()
        });
        app.area = Rect::new(0, 0, 60, 12);
        app.lay_out();
        app
    }

    fn press(app: &mut App, keys: &str) {
        for key in keys.chars() {
            app.key(KeyEvent::from(KeyCode::Char(key)));
            app.lay_out();
        }
    }

    fn concept(app: &App) -> Option<&str> {
        app.selected()?.concept.as_deref()
    }

    #[test]
    fn a_box_leads_to_its_section_and_back() {
        let mut app = app(PAGE);
        press(&mut app, "ää#");
        assert_eq!(concept(&app), Some("Cities"));
        assert_eq!(app.selected().map(|i| &i.kind), Some(&Kind::Heading));
        press(&mut app, "ö");
        assert_eq!(app.selected().map(|i| &i.kind), Some(&Kind::Node));
    }

    #[test]
    fn a_page_link_is_followed_and_left_again() {
        let mut app = app(PAGE);
        press(&mut app, "äääää#");
        assert_eq!(app.at.page, "more");
        press(&mut app, "ö");
        assert_eq!(app.at.page, "index");
        assert_eq!(app.at.selected, Some(4));
    }

    #[test]
    fn text_without_anything_to_select_is_scrolled_through_not_skipped() {
        let filler = "word\n\n".repeat(40);
        let mut app = app(&format!("## Top\n{filler}## End"));
        press(&mut app, "ä");
        let mut furthest = 0;
        while concept(&app) != Some("End") && furthest < 100 {
            let before = app.at.scroll;
            press(&mut app, "ä");
            assert!(app.at.scroll - before <= 6, "skipped text");
            furthest += 1;
        }
        assert_eq!(concept(&app), Some("End"));
    }

    #[test]
    fn a_request_that_cannot_be_sent_keeps_what_was_typed() {
        let mut app = app(PAGE);
        press(&mut app, "äeq1");
        app.status = Some("no Claude".to_string());
        assert_eq!(app.field, Some(("Parts".to_string(), "q1".to_string())));
        assert!(!app.quit);
    }

    #[test]
    fn a_page_that_was_asked_for_is_announced_once_written() {
        let mut app = app(PAGE);
        let mut request = Request::new(&app.map, &[], "index", "Cities", "");
        request.name = "more".to_string();
        app.pending.push(request);
        app.take_ready();
        assert!(app.pending.is_empty());
        press(&mut app, "n");
        assert_eq!(app.at.page, "more");
    }
}
