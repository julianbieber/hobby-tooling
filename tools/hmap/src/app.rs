//! The viewer: one page on the screen, moving through what can be selected on it, the
//! lists to jump from, and what is asked of the agent: a further page, or a refresh.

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
use crate::diff::{File, NOTES, OWN};
use crate::drift;
use crate::expand::{self, Request};
use crate::job::Job;
use crate::layout::{Item, Kind, Layout, Look, lay_out};
use crate::map::{INDEX, Map};
use crate::notes::Mark;
use crate::page::{Block as PageBlock, Target};
use crate::pick::{Choice, Outcome, Picker};
use crate::session;

const RELOAD: Duration = Duration::from_secs(1);
const COMPARE: Duration = Duration::from_secs(4);
const MARGIN: u16 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Spot {
    page: String,
    selected: Option<usize>,
    scroll: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum List {
    Sections,
    Pages,
    Names,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Jump {
    page: String,
    item: Option<usize>,
}

type Refreshing = BTreeMap<String, Option<String>>;
type Fingerprint = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

struct App {
    map: Map,
    seen: Fingerprint,
    checked: Instant,
    compared: Instant,
    is_written_elsewhere: bool,
    at: Spot,
    back: Vec<Spot>,
    pending: Vec<Request>,
    ready: Option<String>,
    behind: BTreeMap<String, Vec<String>>,
    refreshing: Refreshing,
    field: Option<(String, String)>,
    list: Option<(List, Picker<Jump>)>,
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
            behind: map.behind(),
            map,
            checked: Instant::now(),
            compared: Instant::now(),
            is_written_elsewhere: false,
            at: Spot {
                page: INDEX.to_string(),
                ..Spot::default()
            },
            back: Vec::new(),
            pending: Vec::new(),
            ready: None,
            refreshing: Refreshing::new(),
            field: None,
            list: None,
            status: None,
            layout: Layout::default(),
            area: Rect::default(),
            quit: false,
        };
        app.seen = app.fingerprint();
        app.is_written_elsewhere = app.runs_in_background();
        let has_notes = |d: &crate::diff::Diff| d.files.is_empty() || d.pages.contains_key(NOTES);
        if app.map.diff.as_ref().is_some_and(|d| !has_notes(d)) && !app.is_written_elsewhere {
            app.refreshing.insert(NOTES.to_string(), None);
        }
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
                        } else if let Some((_, picker)) = &mut self.list {
                            picker.add(&text);
                        }
                    }
                    Event::Mouse(mouse) => match mouse.kind {
                        MouseEventKind::ScrollDown => self.wheel(true),
                        MouseEventKind::ScrollUp => self.wheel(false),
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

    fn runs_in_background(&self) -> bool {
        let diff = self.map.diff.as_ref();
        diff.is_some_and(|d| Job::read(&d.location).is_some_and(|job| job.running))
    }

    fn fingerprint(&self) -> Fingerprint {
        let diff = self.map.diff.as_ref().map(|d| &d.location);
        std::iter::once(&self.map.location)
            .chain(diff)
            .filter_map(|dir| std::fs::read_dir(dir).ok())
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
        self.is_written_elsewhere = self.runs_in_background();
        let now = self.fingerprint();
        let is_due = self.map.diff.is_some() && self.compared.elapsed() >= COMPARE;
        if !is_due && now == self.seen && drift::head(&self.map.dir) == self.map.head {
            return;
        }
        let diff = self.map.diff.as_ref().map(|d| d.location.clone());
        let loaded = Map::load_with(&self.map.dir, &self.map.location, diff.as_deref());
        self.compared = Instant::now();
        match loaded {
            Ok(map) => {
                let hides_notes = self.map.hides_notes;
                self.map = Map { hides_notes, ..map };
                self.seen = now;
                self.take_ready();
                self.take_refreshed();
                self.refresh_list();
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

    fn take_refreshed(&mut self) {
        self.behind = self.map.behind();
        let (map, behind) = (&self.map, &self.behind);
        self.refreshing.retain(|name, asked_at| {
            behind.contains_key(name) && map.page(name).and_then(|p| p.commit.clone()) == *asked_at
        });
    }

    fn unasked(&self) -> BTreeMap<String, Vec<String>> {
        self.behind
            .iter()
            .filter(|(name, _)| !self.refreshing.contains_key(*name))
            .map(|(name, reasons)| (name.clone(), reasons.clone()))
            .collect()
    }

    fn refresh(&mut self) {
        if self.is_written_elsewhere {
            self.status = Some("the agent already writes the notes".to_string());
            return;
        }
        let behind = self.unasked();
        if behind.is_empty() {
            let nothing = if self.map.pages.is_empty() {
                "this map has no pages yet"
            } else if self.refreshing.is_empty() && self.map.diff.is_some() {
                "the notes are up to date with the branch"
            } else if self.refreshing.is_empty() {
                "no page is behind the code"
            } else {
                "the agent was already asked for every page that is behind"
            };
            self.status = Some(nothing.to_string());
            return;
        }
        let request = match &self.map.diff {
            Some(diff) => expand::notes(&self.map, diff, &behind),
            None => expand::refresh(&self.map, &behind),
        };
        match session::ask_agent(&request) {
            Ok(()) => {
                let commit = |name: &str| self.map.page(name).and_then(|p| p.commit.clone());
                let asked = behind.keys().map(|name| (name.clone(), commit(name)));
                self.refreshing.extend(asked);
            }
            Err(message) => self.status = Some(message),
        }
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
        if let Some((_, picker)) = &mut self.list {
            match picker.key(key.code, control) {
                Outcome::Open => {}
                Outcome::Closed => self.list = None,
                Outcome::Picked(to) => {
                    self.list = None;
                    self.jump(&to.page, to.item);
                }
            }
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
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Char('c') => self.next_change(true),
            KeyCode::Char('C') => self.next_change(false),
            KeyCode::Char('a') => self.toggle_notes(),
            KeyCode::Char('d') => self.show_difference(),
            KeyCode::Char('s') => self.open_list(List::Sections),
            KeyCode::Char('p') => self.open_list(List::Pages),
            KeyCode::Char('S') => self.open_list(List::Names),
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

    fn toggle_notes(&mut self) {
        if self.map.diff.is_none() {
            self.status = Some("this map is not read against a branch".to_string());
            return;
        }
        let concept = self.selected().and_then(|i| i.concept.clone());
        let above = self
            .selected()
            .map(|i| i.first_row.saturating_sub(self.at.scroll));
        self.map.hides_notes = !self.map.hides_notes;
        self.lay_out();
        let same = |i: &Item| i.concept == concept && matches!(i.kind, Kind::Heading | Kind::Node);
        self.at.selected = concept
            .as_ref()
            .and_then(|_| self.layout.items.iter().rposition(same));
        if let (Some(item), Some(above)) = (self.selected(), above) {
            self.at.scroll = item.first_row.saturating_sub(above);
            self.scroll(0);
        }
    }

    fn next_change(&mut self, forward: bool) {
        if self.map.noted().is_none() {
            self.status = Some("no notes are shown".to_string());
            return;
        }
        let stops = |layout: &Layout| -> Vec<(usize, usize)> {
            let items = layout.items.iter().enumerate();
            let changes = items.filter(|(_, item)| item.is_change);
            changes
                .map(|(index, item)| (index, item.first_row))
                .collect()
        };
        let here = stops(&self.layout);
        let next = match (self.at.selected, forward) {
            (Some(at), true) => here.iter().find(|(i, _)| *i > at),
            (Some(at), false) => here.iter().rfind(|(i, _)| *i < at),
            (None, true) => here.iter().find(|(_, row)| *row >= self.at.scroll),
            (None, false) => here.iter().rfind(|(_, row)| *row < self.at.scroll),
        };
        if let Some((index, _)) = next {
            self.jump(&self.at.page.clone(), Some(*index));
            return;
        }
        let pages: Vec<String> = self.pages().into_iter().map(|c| c.to.page).collect();
        let at = pages.iter().position(|p| *p == self.at.page).unwrap_or(0);
        let others: Vec<&String> = if forward {
            pages.iter().skip(at + 1).collect()
        } else {
            pages.iter().take(at).rev().collect()
        };
        let found = others.into_iter().find_map(|page| {
            let stops = stops(&self.laid_out(page));
            let stop = if forward { stops.first() } else { stops.last() };
            Some((page.clone(), stop?.0))
        });
        match found {
            Some((page, index)) => self.jump(&page, Some(index)),
            None if forward => self.status = Some("no further change".to_string()),
            None => self.status = Some("no earlier change".to_string()),
        }
    }

    fn show_difference(&mut self) {
        let Some(diff) = &self.map.diff else {
            self.status = Some("this map is not read against a branch".to_string());
            return;
        };
        let concept = self.selected().and_then(|i| i.concept.as_ref());
        let files: Vec<&File> = match concept {
            Some(concept) => diff.changed(&self.map.linked(&self.at.page, concept)),
            None => diff.files.iter().collect(),
        };
        if files.is_empty() {
            let nothing = match concept {
                Some(concept) => format!("nothing that {concept} links to changed"),
                None => "the branch does not differ from main".to_string(),
            };
            self.status = Some(nothing);
            return;
        }
        let shown = if concept.is_some() { files } else { Vec::new() };
        let (words, dir) = diff.viewer(&self.map.dir, &shown);
        self.status = session::open_floating("difference", &words, &dir).err();
    }

    fn ask(&mut self, concept: &str, details: &str) {
        let request = Request::new(&self.map, &self.pending, &self.at.page, concept, details);
        match session::ask_agent(&request.message(&self.map)) {
            Ok(()) => {
                self.field = None;
                self.status = Some(format!("asked the agent for {}.md", request.name));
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

    fn open_list(&mut self, list: List) {
        let choices = self.choices(list);
        if choices.is_empty() {
            let nothing = match list {
                List::Sections => "this page has no sections",
                List::Pages => "this map has no pages yet",
                List::Names => "no page links to a name in the code",
            };
            self.status = Some(nothing.to_string());
        } else {
            self.list = Some((list, Picker::new(choices)));
        }
    }

    fn refresh_list(&mut self) {
        if let Some((list, mut picker)) = self.list.take() {
            picker.refresh(self.choices(list));
            self.list = Some((list, picker));
        }
    }

    fn choices(&self, list: List) -> Vec<Choice<Jump>> {
        match list {
            List::Sections => self.sections(),
            List::Pages => self.pages(),
            List::Names => self.names(),
        }
    }

    fn sections(&self) -> Vec<Choice<Jump>> {
        let page = self.map.pages.get(&self.at.page);
        let levels = page
            .into_iter()
            .flat_map(|p| &p.blocks)
            .filter_map(|b| match b {
                PageBlock::Heading { level, .. } => Some(*level),
                _ => None,
            });
        let layout = self.laid_out(&self.at.page);
        let items = layout.items.iter().enumerate();
        items
            .filter(|(_, item)| item.kind == Kind::Heading)
            .zip(levels)
            .map(|((index, item), level)| Choice {
                label: item.concept.clone().unwrap_or_default(),
                detail: if level > 2 { "▸" } else { "■" }.to_string(),
                to: Jump {
                    page: self.at.page.clone(),
                    item: Some(index),
                },
            })
            .collect()
    }

    fn pages(&self) -> Vec<Choice<Jump>> {
        let is_shown = |name: &&String| self.map.noted().is_some() || !name.starts_with(OWN);
        let mut choices: Vec<Choice<Jump>> = self
            .map
            .pages
            .iter()
            .filter(|(name, _)| is_shown(name))
            .map(|(name, page)| Choice {
                label: page.title.clone(),
                detail: {
                    let expands = page.expands.as_ref();
                    let expands = expands.map(|e| format!(", expands {}", e.concept));
                    let behind = self
                        .behind
                        .contains_key(name)
                        .then_some(", behind the code");
                    let changes = match self.map.changes(name) {
                        0 => String::new(),
                        1 => ", 1 change".to_string(),
                        number => format!(", {number} changes"),
                    };
                    format!(
                        "{name}.md{}{}{changes}",
                        expands.unwrap_or_default(),
                        behind.unwrap_or_default()
                    )
                },
                to: Jump {
                    page: name.clone(),
                    item: None,
                },
            })
            .collect();
        choices.sort_by_key(|c| (c.to.page != INDEX, c.label.to_lowercase()));
        choices
    }

    fn names(&self) -> Vec<Choice<Jump>> {
        let mut choices: Vec<Choice<Jump>> = Vec::new();
        for (name, page) in &self.map.pages {
            for (index, item) in self.laid_out(name).items.into_iter().enumerate() {
                let Kind::Link(Target::Code {
                    path,
                    name: Some(label),
                }) = item.kind
                else {
                    continue;
                };
                let section = item.concept.map(|c| format!(" › {c}")).unwrap_or_default();
                let detail = format!("{path}, {}{section}", page.title);
                let known =
                    |c: &Choice<Jump>| c.to.page == *name && c.label == label && c.detail == detail;
                if !choices.iter().any(known) {
                    choices.push(Choice {
                        label,
                        detail,
                        to: Jump {
                            page: name.clone(),
                            item: Some(index),
                        },
                    });
                }
            }
        }
        choices.sort_by_key(|c| c.label.to_lowercase());
        choices
    }

    fn jump(&mut self, page: &str, item: Option<usize>) {
        if page != self.at.page {
            self.go_to(page);
            if self.at.page != page {
                return;
            }
            self.lay_out();
        } else if item.is_some() {
            self.back.push(self.at.clone());
        }
        let Some((index, target)) = item.and_then(|i| Some((i, self.layout.items.get(i)?))) else {
            return;
        };
        let above = match target.kind {
            Kind::Heading => 1,
            _ => usize::from(self.area.height) / 3,
        };
        let row = target.first_row.saturating_sub(above);
        self.at.selected = Some(index);
        self.at.scroll = 0;
        self.scroll(isize::try_from(row).unwrap_or(0));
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

    fn wheel(&mut self, down: bool) {
        match &mut self.list {
            Some((_, picker)) => picker.step(down),
            None => self.scroll(if down { 3 } else { -3 }),
        }
    }

    fn click(&mut self, column: u16, row: u16) {
        if self.field.is_some() || self.list.is_some() {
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
            Kind::Note => {
                self.status = Some("d shows the difference, e asks about it".to_string());
            }
            Kind::Concept { page, concept } => {
                let items = self.laid_out(&page).items;
                let is_it = |kind: Kind| {
                    let is_it = |i: &Item| i.kind == kind && i.concept.as_ref() == Some(&concept);
                    items.iter().position(is_it)
                };
                let to = is_it(Kind::Heading).or_else(|| is_it(Kind::Node));
                self.jump(&page, to);
            }
            Kind::Node => {
                let name = item.concept.unwrap_or_default();
                let heading = self.layout.items.iter().position(|i| {
                    i.kind == Kind::Heading && i.concept.as_deref() == Some(name.as_str())
                });
                match heading {
                    Some(_) => self.jump(&self.at.page.clone(), heading),
                    None => self.status = Some(format!("no section on {name} yet; e expands it")),
                }
            }
            Kind::Link(Target::Page(name)) => self.go_to(&name),
            Kind::Link(Target::Code { path, name }) => {
                let opened = self
                    .map
                    .locate(item.side, &path, name.as_deref())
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
        let head_height = u16::from(self.map.diff.is_some());
        let [head, body, field, footer] =
            frame.area().layout(&ratatui::layout::Layout::vertical([
                Constraint::Length(head_height),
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
                    let look = style(p.look, selected, joined);
                    let tint = p.tint.map_or(Style::new(), |m| Style::new().bg(band(m)));
                    Span::styled(p.text.as_str(), tint.patch(look))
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
        if let Some((list, picker)) = &self.list {
            let title = match list {
                List::Sections => "Sections",
                List::Pages => "Pages",
                List::Names => "Names in the code",
            };
            picker.draw(frame, body, title, *list == List::Sections);
        }
        if let Some(line) = self.header() {
            let bar = Style::new().bg(Color::Indexed(236));
            frame.render_widget(Paragraph::new(line).style(bar), head);
        }
        frame.render_widget(self.footer(), footer);
    }

    fn header(&self) -> Option<Line<'static>> {
        let diff = self.map.diff.as_ref()?;
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let notes = if self.map.hides_notes {
            "main alone: a shows the notes"
        } else if self.is_written_elsewhere || self.refreshing.contains_key(NOTES) {
            "the agent is writing the notes…"
        } else {
            "c/C changes · a notes off · d difference"
        };
        Some(Line::from(vec![
            Span::styled(format!(" {} → main ", diff.pointer.label), bold),
            Span::styled(notes, Style::new().fg(Color::Gray)),
        ]))
    }

    fn laid_out(&self, page: &str) -> Layout {
        let width = usize::from(self.area.width);
        lay_out(&self.map, page, &self.pending, width)
    }

    fn lay_out(&mut self) {
        self.layout = self.laid_out(&self.at.page);
        self.at.selected = self.at.selected.filter(|i| *i < self.layout.items.len());
        self.scroll(0);
    }

    fn footer(&self) -> Line<'static> {
        let dim = Style::new().fg(Color::DarkGray);
        if let Some(status) = &self.status {
            return Line::styled(format!(" {status}"), Style::new().fg(Color::Yellow));
        }
        if self.field.is_some() {
            return Line::styled(" enter ask the agent · esc cancel · ctrl-u clear", dim);
        }
        if self.list.is_some() {
            return Line::styled(" type to filter · ↑/↓ move · enter jump · esc close", dim);
        }
        if !self.map.pages.contains_key(&self.at.page) {
            let missing = format!(
                " {}.md is not written yet; the agent works on it, or waits for your answer, in its tab · q quit",
                self.at.page
            );
            return Line::styled(missing, dim);
        }
        let keys = " ü/ä move · # follow · ö back · e expand · s sections · p pages · S names · \
                    space scroll · q quit";
        let mut spans = Vec::new();
        if let Some(name) = &self.ready {
            spans.push(Span::styled(
                format!(" {name}.md is ready: n opens it "),
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
            ));
        }
        let yellow = Style::new().fg(Color::Yellow);
        let pages = |n: usize| {
            if n == 1 {
                "1 page".to_string()
            } else {
                format!("{n} pages")
            }
        };
        let behind = self.behind.len() - self.refreshing.len();
        if behind > 0 {
            let note = match &self.map.diff {
                Some(_) if self.is_written_elsewhere => String::new(),
                Some(_) if !self.behind.contains_key(NOTES) => {
                    format!(
                        " {} about the branch behind it: r refreshes ",
                        pages(behind)
                    )
                }
                Some(diff) if diff.pages.contains_key(NOTES) => {
                    " the branch moved on: r writes the notes again ".to_string()
                }
                Some(_) => " no notes yet: r has them written ".to_string(),
                None => format!(" {} behind the code: r refreshes ", pages(behind)),
            };
            spans.push(Span::styled(note, yellow));
        }
        if !self.refreshing.is_empty() {
            let note = format!(" refreshing {} ", pages(self.refreshing.len()));
            spans.push(Span::styled(note, yellow));
        }
        spans.push(Span::styled(keys, dim));
        Line::from(spans)
    }
}

fn band(mark: Mark) -> Color {
    match mark {
        Mark::New => Color::Rgb(16, 44, 24),
        Mark::Changed => Color::Rgb(46, 40, 12),
        Mark::Removed => Color::Rgb(54, 20, 22),
    }
}

fn accent(mark: Mark) -> Color {
    match mark {
        Mark::New => Color::LightGreen,
        Mark::Changed => Color::LightYellow,
        Mark::Removed => Color::LightRed,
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
        Look::Mark(mark) => plain.fg(accent(mark)).add_modifier(Modifier::BOLD),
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

    fn pick(app: &mut App, keys: &str) {
        press(app, keys);
        app.key(KeyEvent::from(KeyCode::Enter));
        app.lay_out();
    }

    #[test]
    fn a_section_is_jumped_to_from_the_list_and_left_again() {
        let mut app = app(PAGE);
        pick(&mut app, "scit");
        assert_eq!(app.selected().map(|i| &i.kind), Some(&Kind::Heading));
        assert_eq!(concept(&app), Some("Cities"));
        press(&mut app, "ö");
        assert_eq!(app.at.selected, None);
    }

    #[test]
    fn a_name_leads_to_its_link_on_another_page() {
        let mut app = app(PAGE);
        let source = "## Wind\n[a](src/a.rs) [b](src/a.rs#Gust) [again](src/a.rs#Gust)";
        let page = Page::parse("more", source);
        app.map.pages.insert("more".to_string(), page);
        assert_eq!(app.names().len(), 1);
        pick(&mut app, "Sgust");
        assert_eq!(app.at.page, "more");
        assert_eq!(app.at.selected, Some(2));
        press(&mut app, "ö");
        assert_eq!(app.at.page, "index");
    }

    #[test]
    fn the_first_page_leads_the_list_of_pages() {
        let mut app = app(PAGE);
        app.map
            .pages
            .insert("a".to_string(), Page::parse("a", "## A"));
        let pages: Vec<String> = app.pages().into_iter().map(|c| c.to.page).collect();
        assert_eq!(pages, ["index", "a", "more"]);
        pick(&mut app, "pmore");
        assert_eq!(app.at.page, "more");
    }

    #[test]
    fn a_map_without_pages_is_empty_until_the_first_one_is_there() {
        let mut app = App::new(Map::default());
        press(&mut app, "äe#spS");
        assert!(app.layout.rows.is_empty() && app.list.is_none());
        let page = Page::parse(INDEX, PAGE);
        app.map.pages.insert(INDEX.to_string(), page);
        app.lay_out();
        assert!(!app.layout.rows.is_empty());
    }

    #[test]
    fn a_page_stays_marked_as_refreshing_until_it_is_checked_against_another_commit() {
        let mut app = app("---\ncommit: abc\n---\n[a](gone.rs)");
        app.take_refreshed();
        assert!(
            app.footer()
                .to_string()
                .contains("1 page behind the code: r")
        );
        app.refreshing
            .insert(INDEX.to_string(), Some("abc".to_string()));
        app.take_refreshed();
        assert!(app.unasked().is_empty());
        assert!(app.footer().to_string().contains("refreshing 1 page"));
        let page = Page::parse(INDEX, "---\ncommit: def\n---\n[a](gone.rs)");
        app.map.pages.insert(INDEX.to_string(), page);
        app.take_refreshed();
        assert_eq!(app.unasked().len(), 1);
        app.map
            .pages
            .insert(INDEX.to_string(), Page::parse(INDEX, "text"));
        app.take_refreshed();
        assert!(app.behind.is_empty() && app.refreshing.is_empty());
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

    fn compared(notes: &[(&str, &str)]) -> App {
        let mut app = app(PAGE);
        let diff = crate::diff::Diff::of_pages(std::path::Path::new("/d"), "t", notes);
        app.map.diff = Some(diff.with_mark("index", "Cities", Mark::Changed));
        app.behind = app.map.behind();
        app.lay_out();
        app
    }

    #[test]
    fn changes_are_visited_across_pages_and_back() {
        let notes = "---\ncommit: now\n---\n## ~ index.md#Cities\na\n## ~ more.md#More\nb";
        let mut app = compared(&[(NOTES, notes)]);
        press(&mut app, "c");
        assert_eq!(
            (app.at.page.as_str(), concept(&app)),
            ("index", Some("Cities"))
        );
        press(&mut app, "c");
        assert_eq!(
            (app.at.page.as_str(), concept(&app)),
            ("more", Some("More"))
        );
        press(&mut app, "c");
        assert_eq!(app.status.as_deref(), Some("no further change"));
        press(&mut app, "C");
        assert_eq!(
            (app.at.page.as_str(), concept(&app)),
            ("index", Some("Cities"))
        );
        press(&mut app, "a");
        assert_eq!(app.selected().map(|i| &i.kind), Some(&Kind::Heading));
        press(&mut app, "c");
        assert_eq!(app.status.as_deref(), Some("no notes are shown"));
    }

    #[test]
    fn before_there_are_notes_the_sections_with_changed_code_are_visited() {
        let mut app = compared(&[]);
        press(&mut app, "c");
        assert_eq!(app.selected().map(|i| &i.kind), Some(&Kind::Heading));
        assert_eq!(concept(&app), Some("Cities"));
        assert!(app.footer().to_string().contains("no notes yet"));
    }

    #[test]
    fn a_question_about_a_difference_is_answered_beside_the_map() {
        let app = compared(&[]);
        let request = Request::new(&app.map, &[], "index", "Cities", "");
        assert_eq!(request.name, "+cities");
        let message = request.message(&app.map);
        assert!(message.contains("/d/+cities.md") && message.contains("\ncommit: now\n"));
    }
}
