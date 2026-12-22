//! The list of maps: every map of a directory with how it stands to its code, and what can
//! be done about it from there.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::catalog::{self, Catalog, Entry, State};
use crate::diagram::wrap;
use crate::job;
use crate::map::INDEX;
use crate::pick::{Choice, Outcome, Picker};
use crate::record::{Record, from_shown, shown};
use crate::session::Account;

const RESCAN: Duration = Duration::from_secs(2);
const LOG_LINES: usize = 8;
const NARROW: u16 = 80;

const DIM: Style = Style::new().fg(Color::DarkGray);
const YELLOW: Style = Style::new().fg(Color::Yellow);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Open(PathBuf),
    Refresh(Vec<PathBuf>),
    Create(Record),
    Assign(PathBuf, Record),
}

#[derive(Debug)]
struct Asking {
    map: Option<PathBuf>,
    account: Account,
    picker: Picker<PathBuf>,
}

type Scan = Result<Vec<Entry>, String>;

struct App {
    root: PathBuf,
    projects: Vec<PathBuf>,
    entries: Option<Vec<Entry>>,
    at: Option<PathBuf>,
    scroll: usize,
    asking: Option<Asking>,
    status: Option<String>,
    rows: Rect,
    first: usize,
    quit: bool,
}

/// Shows the maps in `root` in this terminal until it is closed. A new map can be made for
/// any directory; those directly in one of `projects` are offered.
pub fn run(root: PathBuf, projects: Vec<PathBuf>) -> Result<(), String> {
    let (wake, woken) = channel();
    let (out, scans) = channel();
    let catalog = Catalog::new(root.clone());
    std::thread::spawn(move || watch(catalog, &woken, &out));
    let mut app = App::new(root, projects);
    let mut terminal = take_terminal().map_err(|e| format!("terminal: {e}"))?;
    let result = app.event_loop(&mut terminal, &wake, &scans);
    leave_terminal();
    result.map_err(|e| format!("terminal: {e}"))
}

fn take_terminal() -> std::io::Result<DefaultTerminal> {
    let terminal = ratatui::init();
    let taken = execute!(std::io::stdout(), EnableMouseCapture, EnableBracketedPaste);
    if taken.is_err() {
        leave_terminal();
    }
    taken.map(|()| terminal)
}

fn leave_terminal() {
    let _ = execute!(
        std::io::stdout(),
        DisableMouseCapture,
        DisableBracketedPaste
    );
    ratatui::restore();
}

fn watch(mut catalog: Catalog, woken: &Receiver<()>, out: &Sender<Scan>) {
    use std::sync::mpsc::RecvTimeoutError;
    while out.send(catalog.scan()).is_ok() {
        if let Err(RecvTimeoutError::Disconnected) = woken.recv_timeout(RESCAN) {
            return;
        }
    }
}

fn open(entry: &Entry) -> Result<(), String> {
    let dir = &entry.map.dir;
    let program = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
    let done = Command::new(program)
        .arg(dir)
        .arg("--map")
        .arg(&entry.map.location)
        .stderr(Stdio::piped())
        .spawn()
        .and_then(Child::wait_with_output)
        .map_err(|e| format!("hmap: {e}"))?;
    if done.status.success() {
        return Ok(());
    }
    let errors = String::from_utf8_lossy(&done.stderr);
    let last = errors.lines().rfind(|l| !l.trim().is_empty());
    let last = last.unwrap_or("hmap could not open the map").trim();
    Err(last.trim_start_matches("ERROR ").to_string())
}

impl App {
    fn new(root: PathBuf, projects: Vec<PathBuf>) -> Self {
        App {
            root,
            projects,
            entries: None,
            at: None,
            scroll: 0,
            asking: None,
            status: None,
            rows: Rect::default(),
            first: 0,
            quit: false,
        }
    }

    fn event_loop(
        &mut self,
        terminal: &mut DefaultTerminal,
        wake: &Sender<()>,
        scans: &Receiver<Scan>,
    ) -> std::io::Result<()> {
        let mut children: Vec<Child> = Vec::new();
        while !self.quit {
            if let Some(scan) = scans.try_iter().last() {
                self.take(scan);
            }
            children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
            terminal.draw(|frame| self.draw(frame))?;
            if !event::poll(Duration::from_millis(250))? {
                continue;
            }
            let action = match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
                Event::Mouse(mouse) => self.mouse(mouse),
                Event::Paste(text) => {
                    if let Some(asking) = &mut self.asking {
                        asking.picker.add(&text);
                    }
                    None
                }
                _ => None,
            };
            match action {
                None => continue,
                Some(Action::Open(location)) => {
                    if let Some(entry) = self.entry(&location).cloned() {
                        leave_terminal();
                        let opened = open(&entry);
                        *terminal = take_terminal()?;
                        self.status = opened.err();
                    }
                }
                Some(action) => match self.act(action) {
                    Ok(started) => children.extend(started),
                    Err(message) => self.status = Some(message),
                },
            }
            let _ = wake.send(());
        }
        Ok(())
    }

    fn act(&mut self, action: Action) -> Result<Vec<Child>, String> {
        match action {
            Action::Open(_) => Ok(Vec::new()),
            Action::Assign(location, record) => {
                record.write(&location)?;
                Ok(Vec::new())
            }
            Action::Create(record) => {
                let location = catalog::create(&self.root, &record)?;
                self.at = Some(location.clone());
                let map = crate::map::Map::load(&record.dir, &location)?;
                Ok(vec![job::start(&map, &map.behind(), record.account)?])
            }
            Action::Refresh(locations) => {
                let mut started = Vec::new();
                for location in locations {
                    let Some(entry) = self.entry(&location) else {
                        continue;
                    };
                    let account = entry.record.as_ref().map(|r| r.account);
                    let account = account.unwrap_or_default();
                    match job::start(&entry.map, &entry.behind, account) {
                        Ok(child) => started.push(child),
                        Err(message) => {
                            self.status = Some(format!("{}: {message}", entry.name));
                        }
                    }
                }
                Ok(started)
            }
        }
    }

    fn take(&mut self, scan: Scan) {
        match scan {
            Ok(entries) => {
                let is_there = |at: &PathBuf| entries.iter().any(|e| e.map.location == *at);
                if self.at.is_none() || (self.entries.is_some() && !self.at.iter().any(is_there)) {
                    let beside = entries.get(self.index()).or(entries.last());
                    self.at = beside.map(|e| e.map.location.clone());
                }
                self.entries = Some(entries);
            }
            Err(message) => self.status = Some(message),
        }
    }

    fn listed(&self) -> &[Entry] {
        self.entries.as_deref().unwrap_or_default()
    }

    fn entry(&self, location: &Path) -> Option<&Entry> {
        self.listed().iter().find(|e| e.map.location == location)
    }

    fn selected(&self) -> Option<&Entry> {
        self.entry(self.at.as_deref()?)
    }

    fn index(&self) -> usize {
        let at = self.at.as_deref();
        self.listed()
            .iter()
            .position(|e| Some(e.map.location.as_path()) == at)
            .unwrap_or(0)
    }

    fn select(&mut self, index: usize) {
        let last = self.listed().len().saturating_sub(1);
        if let Some(entry) = self.listed().get(index.min(last)) {
            self.at = Some(entry.map.location.clone());
            self.scroll = 0;
        }
    }

    fn key(&mut self, key: KeyEvent) -> Option<Action> {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            self.quit = true;
            return None;
        }
        self.status = None;
        if self.asking.is_some() {
            return self.asking_key(key.code, control);
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('ä') | KeyCode::Down => self.select(self.index() + 1),
            KeyCode::Char('ü') | KeyCode::Up => self.select(self.index().saturating_sub(1)),
            KeyCode::Char('g') | KeyCode::Home => self.select(0),
            KeyCode::Char('G') | KeyCode::End => self.select(usize::MAX),
            KeyCode::Char('Ä' | ' ') | KeyCode::PageDown => self.scroll += 5,
            KeyCode::Char('Ü') | KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(5),
            KeyCode::Char('#') | KeyCode::Right | KeyCode::Enter => return self.open_selected(),
            KeyCode::Char('r') => return self.refresh_selected(),
            KeyCode::Char('R') => return self.refresh_all(),
            KeyCode::Char('n') => self.ask(None),
            KeyCode::Char('c') => {
                if let Some(entry) = self.selected() {
                    self.ask(Some(entry.map.location.clone()));
                }
            }
            _ => {}
        }
        None
    }

    fn open_selected(&mut self) -> Option<Action> {
        let entry = self.selected()?;
        let location = entry.map.location.clone();
        match entry.state() {
            State::Unknown => self.ask(Some(location)),
            State::Gone => self.status = Some(gone(entry)),
            State::Running if !entry.map.pages.contains_key(INDEX) => {
                self.status = Some("the agent is still writing the first page".to_string());
            }
            _ => return Some(Action::Open(location)),
        }
        None
    }

    fn refresh_selected(&mut self) -> Option<Action> {
        let entry = self.selected()?;
        let location = entry.map.location.clone();
        match entry.state() {
            State::Unknown => self.ask(Some(location)),
            State::Gone => self.status = Some(gone(entry)),
            State::Running => {
                self.status = Some("the agent already works on this map".to_string());
            }
            State::Current => self.status = Some("no page is behind the code".to_string()),
            State::Stopped | State::Empty | State::Behind => {
                return Some(Action::Refresh(vec![location]));
            }
        }
        None
    }

    fn refresh_all(&mut self) -> Option<Action> {
        let behind: Vec<PathBuf> = self
            .listed()
            .iter()
            .filter(|e| match e.state() {
                State::Behind => true,
                State::Stopped => !e.behind.is_empty(),
                _ => false,
            })
            .map(|e| e.map.location.clone())
            .collect();
        if behind.is_empty() {
            self.status = Some("no map is behind its code".to_string());
            return None;
        }
        Some(Action::Refresh(behind))
    }

    fn ask(&mut self, map: Option<PathBuf>) {
        let mapped: BTreeSet<&PathBuf> = self
            .listed()
            .iter()
            .filter_map(|e| Some(&e.record.as_ref()?.dir))
            .collect();
        let entry = map.as_deref().and_then(|m| self.entry(m));
        let record = entry.and_then(|e| e.record.clone());
        let name = entry.map(|e| e.name.clone());
        let mut dirs: Vec<PathBuf> = self
            .projects
            .iter()
            .filter_map(|projects| catalog::directories(projects).ok())
            .flat_map(|found| found.into_values())
            .filter(|dir| map.is_some() || !mapped.contains(dir))
            .collect();
        let named = |dir: &PathBuf| dir.file_name().and_then(|n| n.to_str()) == name.as_deref();
        dirs.sort_by_key(|dir| !named(dir));
        if let Some(record) = &record {
            dirs.retain(|dir| *dir != record.dir);
            dirs.insert(0, record.dir.clone());
        }
        let choices = dirs.into_iter().map(|dir| Choice {
            label: dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            detail: shown(&dir),
            to: dir,
        });
        self.asking = Some(Asking {
            map,
            account: record.map(|r| r.account).unwrap_or_default(),
            picker: Picker::new(choices.collect()),
        });
    }

    fn asking_key(&mut self, code: KeyCode, control: bool) -> Option<Action> {
        let asking = self.asking.as_mut()?;
        if code == KeyCode::Tab {
            let mut accounts = Account::ALL.into_iter().cycle();
            accounts.find(|a| *a == asking.account);
            asking.account = accounts.next().unwrap_or_default();
            return None;
        }
        let typed = asking.picker.typed().trim();
        let is_path = typed.starts_with(['/', '~', '.']);
        let dir = if code == KeyCode::Enter && is_path {
            let dir = from_shown(typed);
            match dir.canonicalize() {
                Ok(dir) if dir.is_dir() => dir,
                _ => {
                    self.status = Some(format!("{} is not a directory", shown(&dir)));
                    return None;
                }
            }
        } else {
            match asking.picker.key(code, control) {
                Outcome::Open => return None,
                Outcome::Closed => {
                    self.asking = None;
                    return None;
                }
                Outcome::Picked(dir) => dir,
            }
        };
        let account = asking.account;
        let record = Record { dir, account };
        let map = asking.map.clone();
        self.asking = None;
        if let Some(location) = map {
            return Some(Action::Assign(location, record));
        }
        let is_same = |e: &&Entry| e.record.as_ref().is_some_and(|r| r.dir == record.dir);
        if let Some(entry) = self.listed().iter().find(is_same) {
            let note = format!("{} already maps that directory", entry.name);
            self.at = Some(entry.map.location.clone());
            self.status = Some(note);
            return None;
        }
        Some(Action::Create(record))
    }

    fn mouse(&mut self, mouse: MouseEvent) -> Option<Action> {
        let on_rows = self.rows.contains(Position::new(mouse.column, mouse.row));
        if let Some(asking) = &mut self.asking {
            match mouse.kind {
                MouseEventKind::ScrollDown => asking.picker.step(true),
                MouseEventKind::ScrollUp => asking.picker.step(false),
                _ => {}
            }
            return None;
        }
        match mouse.kind {
            MouseEventKind::ScrollDown if on_rows => self.select(self.index() + 1),
            MouseEventKind::ScrollUp if on_rows => self.select(self.index().saturating_sub(1)),
            MouseEventKind::ScrollDown => self.scroll += 3,
            MouseEventKind::ScrollUp => self.scroll = self.scroll.saturating_sub(3),
            MouseEventKind::Down(MouseButton::Left) if on_rows => {
                self.status = None;
                let index = self.first + usize::from(mouse.row - self.rows.y);
                if index < self.listed().len() {
                    if index == self.index() {
                        return self.open_selected();
                    }
                    self.select(index);
                }
            }
            _ => {}
        }
        None
    }

    fn draw(&mut self, frame: &mut Frame) {
        let [head, body, foot] = frame.area().layout(&Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ]));
        let [left, right] = if body.width < NARROW {
            let maps = u16::try_from(self.listed().len()).unwrap_or(u16::MAX);
            let height = maps.saturating_add(2).clamp(3, (body.height / 2).max(3));
            body.layout(&Layout::vertical([
                Constraint::Length(height),
                Constraint::Min(0),
            ]))
        } else {
            body.layout(&Layout::horizontal([
                Constraint::Percentage(40),
                Constraint::Percentage(60),
            ]))
        };
        let summary = self.summary();
        let room = usize::from(head.width).saturating_sub(summary.chars().count() + 1);
        let title = format!(" hmap · {}", shown(&self.root));
        frame.render_widget(Line::styled(cut(&title, room), BOLD), head);
        frame.render_widget(Line::from(summary).right_aligned(), head);

        let block = Block::bordered().border_style(DIM);
        self.rows = block.inner(left);
        frame.render_widget(block, left);
        self.draw_maps(frame);

        let block = Block::bordered().border_style(DIM);
        let area = block.inner(right);
        frame.render_widget(block, right);
        let details = self
            .selected()
            .map(|entry| details(entry, usize::from(area.width)))
            .unwrap_or_default();
        let most = details.len().saturating_sub(usize::from(area.height));
        self.scroll = self.scroll.min(most);
        let shown: Vec<Line> = details.into_iter().skip(self.scroll).collect();
        frame.render_widget(Paragraph::new(shown), area);

        if let Some(asking) = &self.asking {
            let account = asking.account.name();
            let title = match asking.map.as_deref().and_then(|m| self.entry(m)) {
                Some(entry) => format!("What {} maps · account {account}", entry.name),
                None => format!("New map · account {account}"),
            };
            asking.picker.draw(frame, body, &title, false);
        }
        frame.render_widget(self.footer(), foot);
    }

    fn summary(&self) -> String {
        let count = |state| self.listed().iter().filter(|e| e.state() == state).count();
        let number = self.listed().len();
        let maps = if number == 1 { "map" } else { "maps" };
        let mut parts = vec![format!("{number} {maps}")];
        for (number, what) in [
            (count(State::Behind), "behind"),
            (count(State::Running), "in work"),
        ] {
            if number > 0 {
                parts.push(format!("{number} {what}"));
            }
        }
        format!("{} ", parts.join(" · "))
    }

    fn draw_maps(&mut self, frame: &mut Frame) {
        let height = usize::from(self.rows.height).max(1);
        let width = usize::from(self.rows.width);
        let index = self.index();
        self.first = self
            .first
            .min(index)
            .max((index + 1).saturating_sub(height));
        let mut lines: Vec<Line> = Vec::new();
        for (row, entry) in self.listed().iter().enumerate().skip(self.first) {
            let (label, style) = standing(entry);
            let room = width.saturating_sub(label.chars().count() + 4);
            let name = cut(&entry.name, room);
            let is_at = row == index;
            lines.push(Line::from(vec![
                Span::styled(if is_at { "▌ " } else { "  " }, YELLOW),
                Span::styled(
                    format!("{name:<room$} "),
                    if is_at { BOLD } else { Style::new() },
                ),
                Span::styled(label, style),
            ]));
        }
        if lines.is_empty() {
            let empty = match self.entries {
                None => " reading the maps…",
                Some(_) => " no maps here yet: n makes one",
            };
            lines.push(Line::styled(empty, DIM));
        }
        frame.render_widget(Paragraph::new(lines), self.rows);
    }

    fn footer(&self) -> Line<'static> {
        if let Some(status) = &self.status {
            return Line::styled(format!(" {status}"), YELLOW);
        }
        let keys = if self.asking.is_some() {
            " type a name, or a path from / or ~ · ↑/↓ move · tab account · enter take · esc close"
        } else {
            " ü/ä move · enter open · r refresh · R refresh all · n new · c code dir · q quit"
        };
        Line::styled(keys, DIM)
    }
}

fn gone(entry: &Entry) -> String {
    let dir = entry.record.as_ref().map(|r| shown(&r.dir));
    format!(
        "{} does not exist here: c names another directory",
        dir.unwrap_or_default()
    )
}

fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn pages(number: usize) -> String {
    if number == 1 {
        "1 page".to_string()
    } else {
        format!("{number} pages")
    }
}

fn standing(entry: &Entry) -> (String, Style) {
    let red = Style::new().fg(Color::Red);
    match entry.state() {
        State::Running => {
            let job = entry.job.as_ref();
            let doing = if job.is_some_and(|j| j.first_page) {
                "writing…"
            } else {
                "refreshing…"
            };
            let minutes = job
                .and_then(|j| j.started.elapsed().ok())
                .unwrap_or_default();
            let minutes = minutes.as_secs() / 60;
            let label = if minutes == 0 {
                doing.to_string()
            } else {
                format!("{doing} {minutes}m")
            };
            (label, Style::new().fg(Color::Cyan))
        }
        State::Unknown => ("no code dir".to_string(), DIM),
        State::Gone => ("code dir gone".to_string(), red),
        State::Stopped => ("agent stopped".to_string(), red),
        State::Empty => ("no pages".to_string(), DIM),
        State::Behind => (format!("{} behind", entry.behind.len()), YELLOW),
        State::Current => ("up to date".to_string(), Style::new().fg(Color::Green)),
    }
}

fn details(entry: &Entry, width: usize) -> Vec<Line<'static>> {
    let index = entry.map.pages.get(INDEX);
    let title = index.map_or(entry.name.clone(), |p| p.title.clone());
    let heading = |text: &str| Line::styled(text.to_string(), BOLD.fg(Color::Magenta));
    let mut lines = vec![heading(&title)];
    let wrapped = |text: &str, style: Style| -> Vec<Line<'static>> {
        let lines = wrap(text, width).into_iter();
        lines.map(|l| Line::styled(l, style)).collect()
    };
    lines.extend(match &entry.record {
        Some(record) => wrapped(
            &format!("{} · {}", shown(&record.dir), record.account.name()),
            Style::new(),
        ),
        None => wrapped("c names the code directory it maps", YELLOW),
    });
    let mut facts = vec![pages(entry.map.pages.len())];
    facts.extend(
        index
            .and_then(|p| p.created.as_ref())
            .map(|c| format!("created {c}")),
    );
    if entry.is_open {
        facts.push("session open".to_string());
    }
    lines.extend(wrapped(&facts.join(" · "), Style::new()));
    let commit = index.and_then(|p| p.commit.as_ref());
    let checked = match (commit, entry.age) {
        (Some(commit), Some(0)) => Some(format!("checked at {commit}, the latest commit")),
        (Some(commit), Some(1)) => Some(format!("checked at {commit}, 1 commit ago")),
        (Some(commit), Some(age)) => Some(format!("checked at {commit}, {age} commits ago")),
        (Some(commit), None) => Some(format!("checked at {commit}")),
        (None, _) => None,
    };
    lines.extend(checked.iter().flat_map(|c| wrapped(c, Style::new())));
    if entry.map.dir.is_dir() && entry.map.head.is_none() {
        let note = "not in a git repository: only dead links are noticed";
        lines.extend(wrapped(note, DIM));
    }
    if entry.state() == State::Stopped {
        lines.extend([
            Line::default(),
            heading("The agent stopped before it was done"),
        ]);
        let log = job::log(&entry.map.location);
        let said: Vec<String> = log.lines().flat_map(|l| wrap(l, width)).collect();
        let skipped = said.len().saturating_sub(LOG_LINES);
        lines.extend(said.into_iter().skip(skipped).map(Line::raw));
    }
    if !entry.behind.is_empty() {
        lines.extend([Line::default(), heading("Behind")]);
        for (name, reasons) in &entry.behind {
            lines.push(Line::styled(format!("{name}.md"), YELLOW));
            for reason in reasons
                .iter()
                .flat_map(|r| wrap(r, width.saturating_sub(2)))
            {
                lines.push(Line::raw(format!("  {reason}")));
            }
        }
    }
    if !entry.map.pages.is_empty() {
        lines.extend([Line::default(), heading("Pages")]);
        lines.extend(tree(entry).into_iter().map(|(depth, name)| {
            let page = entry.map.pages.get(&name);
            let title = page.map_or(name.clone(), |p| p.title.clone());
            let style = if entry.behind.contains_key(&name) {
                YELLOW
            } else {
                Style::new()
            };
            let text = format!("{}{title}", "  ".repeat(depth));
            Line::styled(cut(&text, width), style)
        }));
    }
    lines
}

fn tree(entry: &Entry) -> Vec<(usize, String)> {
    let pages = &entry.map.pages;
    let parent = |name: &String| {
        let expands = pages.get(name)?.expands.as_ref()?;
        pages.contains_key(&expands.page).then_some(&expands.page)
    };
    let mut roots: Vec<&String> = pages.keys().filter(|n| parent(n).is_none()).collect();
    roots.sort_by_key(|name| *name != INDEX);
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut open: Vec<(usize, &String)> = roots.into_iter().rev().map(|n| (0, n)).collect();
    while let Some((depth, name)) = open.pop() {
        found.push((depth, name.clone()));
        let below = pages.keys().rev().filter(|n| parent(n) == Some(name));
        open.extend(below.map(|n| (depth + 1, n)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Map;
    use crate::page::Page;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn entry(name: &str, dir: Option<&str>, sources: &[(&str, &str)]) -> Entry {
        let pages = sources
            .iter()
            .map(|(n, s)| ((*n).to_string(), Page::parse(n, s)))
            .collect();
        Entry {
            name: name.to_string(),
            record: dir.map(|dir| Record {
                dir: PathBuf::from(dir),
                account: Account::Hobby,
            }),
            map: Map {
                location: PathBuf::from("/maps").join(name),
                pages,
                ..Map::default()
            },
            ..Entry::default()
        }
    }

    fn behind(mut entry: Entry) -> Entry {
        let why = vec!["src/a.rs changed".to_string()];
        entry.behind.insert(INDEX.to_string(), why);
        entry
    }

    fn app(entries: Vec<Entry>) -> App {
        let mut app = App::new(PathBuf::from("/maps"), Vec::new());
        app.take(Ok(entries));
        app
    }

    fn press(app: &mut App, code: KeyCode) -> Option<Action> {
        app.key(KeyEvent::from(code))
    }

    fn screen(app: &mut App, width: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    fn three() -> Vec<Entry> {
        let page = [(INDEX, "---\ntitle: The City\ncreated: 2026-12-01\n---\n")];
        vec![
            behind(entry("city", Some("/"), &page)),
            entry("other", None, &page),
            entry("wind", Some("/"), &page),
        ]
    }

    #[test]
    fn the_list_says_how_each_map_stands_and_the_details_say_why() {
        for (width, text) in [
            (100, "src/a.rs changed"),
            (50, "src/a.rs changed"),
            (50, &format!("city{:33}1 behind", "")),
        ] {
            let shown = screen(&mut app(three()), width);
            assert!(shown.contains(text), "{text} is missing in\n{shown}");
        }
        let shown = screen(&mut app(three()), 100);
        for text in [
            "3 maps · 1 behind",
            "1 behind",
            "no code dir",
            "up to date",
            "The City",
            "1 page · created 2026-12-01",
            "src/a.rs changed",
        ] {
            assert!(shown.contains(text), "{text} is missing in\n{shown}");
        }
    }

    #[test]
    fn a_refresh_is_asked_for_only_where_there_is_something_to_do() {
        let mut app = app(three());
        let city = Action::Refresh(vec![PathBuf::from("/maps/city")]);
        assert_eq!(press(&mut app, KeyCode::Char('r')), Some(city.clone()));
        assert_eq!(press(&mut app, KeyCode::Char('R')), Some(city));
        press(&mut app, KeyCode::Char('G'));
        assert_eq!(press(&mut app, KeyCode::Char('r')), None);
        assert!(app.status.is_some());
    }

    #[test]
    fn a_map_without_a_code_directory_is_asked_for_it_before_it_opens() {
        let mut app = app(three());
        press(&mut app, KeyCode::Char('ä'));
        assert_eq!(press(&mut app, KeyCode::Enter), None);
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Char('/'));
        let record = Record {
            dir: PathBuf::from("/"),
            account: Account::Work,
        };
        let assigned = Action::Assign(PathBuf::from("/maps/other"), record);
        assert_eq!(press(&mut app, KeyCode::Enter), Some(assigned));
        assert!(app.asking.is_none());
    }

    #[test]
    fn a_second_map_of_the_same_directory_is_not_made() {
        let mut app = app(three());
        press(&mut app, KeyCode::Char('n'));
        for key in "/no/such/dir".chars() {
            press(&mut app, KeyCode::Char(key));
        }
        assert_eq!(press(&mut app, KeyCode::Enter), None);
        assert!(app.asking.is_some() && app.status.is_some());
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('n'));
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(press(&mut app, KeyCode::Enter), None);
        assert!(app.asking.is_none() && app.status.is_some());
    }

    #[test]
    fn the_selection_stays_on_its_map_when_others_come_and_go() {
        let mut app = app(three());
        press(&mut app, KeyCode::Char('G'));
        let mut entries = three();
        entries.remove(0);
        app.take(Ok(entries));
        assert_eq!(app.selected().map(|e| e.name.as_str()), Some("wind"));
        app.take(Ok(three().into_iter().take(1).collect()));
        assert_eq!(app.selected().map(|e| e.name.as_str()), Some("city"));
    }

    #[test]
    fn pages_are_listed_under_the_page_they_expand() {
        let entry = entry(
            "city",
            None,
            &[
                (INDEX, ""),
                ("a", "---\nexpands: \"b.md#X\"\n---\n"),
                ("b", "---\nexpands: \"index.md#Y\"\n---\n"),
                ("c", "---\nexpands: \"gone.md#Z\"\n---\n"),
            ],
        );
        let names: Vec<(usize, String)> = tree(&entry);
        let expected = [(0, INDEX), (1, "b"), (2, "a"), (0, "c")];
        assert_eq!(names, expected.map(|(d, n)| (d, n.to_string())));
    }
}
