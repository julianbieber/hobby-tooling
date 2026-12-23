//! The board a branch is picked from: one card per task with its aspects, filtered the way
//! `hdash` filters its cards.

use std::time::SystemTime;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::diff::Pointer;
use crate::offer::{Card, Row};
use crate::tasks::{State, Task};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Closed,
    Picked(Pointer),
    /// What is selected cannot be picked, and why.
    Refused(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chip {
    Ready,
    Blocked,
    NotBlocked,
    Busy,
    Idle,
    NoSession,
}

impl Chip {
    const STATE: [Chip; 3] = [Chip::Ready, Chip::Blocked, Chip::NotBlocked];
    const SESSION: [Chip; 3] = [Chip::Busy, Chip::Idle, Chip::NoSession];

    fn name(self) -> &'static str {
        match self {
            Chip::Ready => "ready",
            Chip::Blocked => "blocked",
            Chip::NotBlocked => "not blocked",
            Chip::Busy => "busy",
            Chip::Idle => "idle",
            Chip::NoSession => "no session",
        }
    }

    fn lets_through(self, task: &Task) -> bool {
        let session = task.any_session().map(|s| s.is_idle);
        match self {
            Chip::Ready => task.is_ready,
            Chip::Blocked => task.state == State::Blocked,
            Chip::NotBlocked => task.state != State::Blocked,
            Chip::Busy => session == Some(false),
            Chip::Idle => session == Some(true),
            Chip::NoSession => session.is_none(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Done,
    Backlog,
    Chip(Chip),
    Row(usize),
}

#[derive(Debug, Clone, Default)]
struct Filter {
    shows_done: bool,
    shows_backlog: bool,
    chips: Vec<Chip>,
    typed: String,
}

impl Filter {
    fn with(&self, chip: Chip) -> Self {
        let mut other = self.clone();
        if !other.chips.contains(&chip) {
            other.chips.push(chip);
        }
        other
    }

    fn lets_through(&self, card: &Card) -> bool {
        let Some(task) = &card.task else {
            return self.chips.is_empty() && !self.shows_backlog;
        };
        let is_listed = match task.state {
            State::Done => self.shows_done && !self.shows_backlog,
            State::Backlog => self.shows_backlog,
            State::Open | State::Blocked => !self.shows_backlog,
        };
        let passes = |group: [Chip; 3]| {
            let mut on = group.into_iter().filter(|c| self.chips.contains(c));
            let is_off = on.clone().next().is_none();
            is_off || on.any(|chip| chip.lets_through(task))
        };
        is_listed && passes(Chip::STATE) && passes(Chip::SESSION)
    }

    fn cards(&self, cards: &[Card]) -> Vec<Card> {
        let typed = self.typed.to_lowercase();
        let has = |text: &str| {
            let text = text.to_lowercase();
            typed.split_whitespace().all(|word| text.contains(word))
        };
        let shown = cards.iter().filter(|card| self.lets_through(card));
        shown
            .filter_map(|card| {
                let task = card.task.as_ref();
                let about = task.map(|t| format!("{} {} {}", t.name, t.title, t.topic));
                let about = about.unwrap_or_default();
                if has(&about) {
                    return Some(card.clone());
                }
                let of_row = |row: &Row| {
                    let goal = row.goal.as_deref().unwrap_or_default();
                    has(&format!(
                        "{about} {} {} {goal}",
                        row.name,
                        row.facts.join(" ")
                    ))
                };
                let rows: Vec<Row> = card.rows.iter().filter(|r| of_row(r)).cloned().collect();
                let task = card.task.clone();
                (!rows.is_empty()).then_some(Card { task, rows })
            })
            .collect()
    }
}

pub struct Board {
    title: String,
    all: Vec<Card>,
    shown: Vec<Card>,
    filter: Filter,
    is_typing: bool,
    is_looking: bool,
    problem: Option<String>,
    at: usize,
    scroll: usize,
    buttons: Vec<(Rect, Button)>,
}

const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const YELLOW: Style = Style::new().fg(Color::Yellow);
const NAME: usize = 24;

type Drawn = (Option<usize>, Line<'static>);

impl Board {
    /// A board without cards that is still being filled.
    pub fn new(title: String) -> Self {
        Board {
            title,
            all: Vec::new(),
            shown: Vec::new(),
            filter: Filter::default(),
            is_typing: false,
            is_looking: true,
            problem: None,
            at: 0,
            scroll: 0,
            buttons: Vec::new(),
        }
    }

    /// Replaces the cards and keeps what is selected and filtered.
    pub fn take(&mut self, cards: Vec<Card>, problem: Option<String>, is_looking: bool) {
        self.all = cards;
        self.problem = problem;
        self.is_looking = is_looking;
        self.sift();
    }

    fn rows(&self) -> impl Iterator<Item = (&Card, &Row)> {
        let rows = self.shown.iter();
        rows.flat_map(|card| card.rows.iter().map(move |row| (card, row)))
    }

    fn sift(&mut self) {
        let name = |(card, row): (&Card, &Row)| {
            let task = card
                .task
                .as_ref()
                .map(|t| (t.topic.clone(), t.name.clone()));
            (task, row.name.clone())
        };
        let before = self.rows().nth(self.at).map(name);
        self.shown = self.filter.cards(&self.all);
        let same = self.rows().position(|r| Some(name(r)) == before);
        let first = self.rows().position(|(_, row)| row.offer.is_some());
        self.at = same.or(first).unwrap_or(0);
    }

    /// Adds pasted text to the filter while it is typed in.
    pub fn add(&mut self, text: &str) {
        if self.is_typing {
            let text = text.chars().filter(|c| !c.is_control());
            self.filter.typed.extend(text);
            self.sift();
        }
    }

    fn step(&mut self, by: isize) {
        let last = self.rows().count().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
    }

    fn press(&mut self, button: Button) -> Outcome {
        match button {
            Button::Done => self.filter.shows_done = !self.filter.shows_done,
            Button::Backlog => self.filter.shows_backlog = !self.filter.shows_backlog,
            Button::Chip(chip) if self.filter.chips.contains(&chip) => {
                self.filter.chips.retain(|c| *c != chip);
            }
            Button::Chip(chip) => self.filter.chips.push(chip),
            Button::Row(row) if row == self.at => return self.pick(),
            Button::Row(row) => {
                self.at = row;
                return Outcome::Open;
            }
        }
        self.sift();
        Outcome::Open
    }

    fn pick(&self) -> Outcome {
        let Some((card, row)) = self.rows().nth(self.at) else {
            return Outcome::Open;
        };
        match (&row.offer, &card.task) {
            (Some(offer), _) => Outcome::Picked(offer.pointer.clone()),
            (None, Some(task)) if row.name == WHOLE => Outcome::Refused(format!(
                "{} is not checked out here: hwt restore {} checks it out",
                task.name, task.name
            )),
            (None, _) => Outcome::Refused(format!("{} is not checked out here", row.name)),
        }
    }

    pub fn key(&mut self, code: KeyCode, control: bool) -> Outcome {
        if self.is_typing {
            match code {
                KeyCode::Esc => {
                    self.is_typing = false;
                    self.filter.typed.clear();
                }
                KeyCode::Enter => self.is_typing = false,
                KeyCode::Down => self.step(1),
                KeyCode::Up => self.step(-1),
                KeyCode::Backspace => {
                    self.filter.typed.pop();
                }
                KeyCode::Char('u') if control => self.filter.typed.clear(),
                KeyCode::Char(c) if !control => self.filter.typed.push(c),
                _ => {}
            }
            if !matches!(code, KeyCode::Up | KeyCode::Down) {
                self.sift();
            }
            return Outcome::Open;
        }
        match code {
            KeyCode::Esc | KeyCode::Char('q' | 'ö') | KeyCode::Left => return Outcome::Closed,
            KeyCode::Enter | KeyCode::Char('#') | KeyCode::Right => return self.pick(),
            KeyCode::Char('ä') | KeyCode::Down => self.step(1),
            KeyCode::Char('ü') | KeyCode::Up => self.step(-1),
            KeyCode::PageDown | KeyCode::Char('Ä' | ' ') => self.step(8),
            KeyCode::PageUp | KeyCode::Char('Ü') => self.step(-8),
            KeyCode::Home | KeyCode::Char('g') => self.at = 0,
            KeyCode::End | KeyCode::Char('G') => self.step(isize::MAX),
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char('d') => return self.press(Button::Done),
            KeyCode::Char('b') => return self.press(Button::Backlog),
            _ => {}
        }
        Outcome::Open
    }

    pub fn mouse(&mut self, mouse: MouseEvent) -> Outcome {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(1),
            MouseEventKind::ScrollUp => self.step(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                let at = Position::new(mouse.column, mouse.row);
                let hit = self.buttons.iter().find(|(area, _)| area.contains(at));
                if let Some((_, button)) = hit.copied() {
                    return self.press(button);
                }
            }
            _ => {}
        }
        Outcome::Open
    }

    /// What the keys do now, in one line.
    pub fn keys(&self) -> &'static str {
        if self.is_typing {
            " type to filter · ↑/↓ move · enter keep · esc clear"
        } else {
            " ü/ä move · enter read against · / filter · d done · b backlog · click a chip · esc close"
        }
    }

    fn bar(&self) -> Vec<Vec<(String, Style, Option<Button>)>> {
        let number = |state| {
            let of = |c: &&Card| c.task.as_ref().is_some_and(|t| t.state == state);
            self.all.iter().filter(of).count()
        };
        let toggle = |is_on: bool| {
            if is_on {
                YELLOW.add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            }
        };
        let mut rows = Vec::new();
        let typed = if self.is_typing {
            (format!("/{}█", self.filter.typed), YELLOW, None)
        } else if self.filter.typed.is_empty() {
            ("/ to filter".to_string(), DIM, None)
        } else {
            (format!("/{}", self.filter.typed), YELLOW, None)
        };
        rows.push(vec![typed]);
        let done = format!("[Show done {}]", number(State::Done));
        let backlog = format!("[Show backlog {}]", number(State::Backlog));
        rows.push(vec![
            (done, toggle(self.filter.shows_done), Some(Button::Done)),
            (" ".to_string(), DIM, None),
            (
                backlog,
                toggle(self.filter.shows_backlog),
                Some(Button::Backlog),
            ),
        ]);
        let mut chips = Vec::new();
        for (name, group) in [("State:", Chip::STATE), ("Session:", Chip::SESSION)] {
            let mut found = Vec::new();
            for chip in group {
                let is_on = self.filter.chips.contains(&chip);
                let mut alone = self.filter.clone();
                alone.chips.retain(|c| !group.contains(c));
                let matching = alone.with(chip).cards(&self.all).len();
                if matching == 0 && !is_on {
                    continue;
                }
                let label = format!("[{} {matching}]", chip.name());
                found.push((label, toggle(is_on), Some(Button::Chip(chip))));
                found.push((" ".to_string(), DIM, None));
            }
            if !found.is_empty() {
                chips.push((format!("{name} "), DIM, None));
                chips.extend(found);
                chips.push(("  ".to_string(), DIM, None));
            }
        }
        rows.push(chips);
        rows
    }

    pub fn draw(&mut self, frame: &mut Frame, body: Rect) {
        let width = body.width.saturating_sub(4).min(110);
        let area = Rect {
            x: body.x + (body.width - width) / 2,
            y: body.y,
            width,
            height: body.height,
        };
        let mut title = self.title.clone();
        if self.is_looking {
            title.push_str(" · looking…");
        }
        if let Some(problem) = &self.problem {
            title.push_str(&format!(" · {problem}"));
        }
        let block = Block::bordered()
            .title(format!(" {title} "))
            .border_style(YELLOW);
        let inside = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        self.buttons.clear();

        let mut y = inside.y;
        for parts in self.bar() {
            let mut x = inside.x;
            for (text, style, button) in parts {
                let length = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
                if x > inside.x && x.saturating_add(length) > inside.right() && button.is_some() {
                    x = inside.x;
                    y += 1;
                }
                let place = Rect::new(x, y, length, 1).intersection(inside);
                frame.render_widget(Line::styled(text, style), place);
                self.buttons.extend(button.map(|b| (place, b)));
                x = x.saturating_add(length);
            }
            y += 1;
        }
        let rest = Rect::new(inside.x, y, inside.width, inside.bottom().saturating_sub(y))
            .intersection(inside);

        let lines = self.lines(usize::from(rest.width));
        let height = usize::from(rest.height).max(1);
        let is_at = |(row, _): &Drawn| *row == Some(self.at);
        let first = lines.iter().position(is_at).unwrap_or(0);
        let last = lines.iter().rposition(is_at).unwrap_or(0);
        let top = if self.at == 0 {
            0
        } else {
            first.saturating_sub(1)
        };
        self.scroll = self
            .scroll
            .max((last + 2).saturating_sub(height))
            .min(top)
            .min(lines.len().saturating_sub(height));
        let visible = lines.into_iter().skip(self.scroll).take(height);
        for (y, (row, line)) in (rest.y..).zip(visible) {
            let place = Rect::new(rest.x, y, rest.width, 1);
            frame.render_widget(Paragraph::new(line), place);
            self.buttons
                .extend(row.map(|row| (place, Button::Row(row))));
        }
    }

    fn lines(&self, width: usize) -> Vec<Drawn> {
        let mut lines: Vec<Drawn> = Vec::new();
        let mut index = 0;
        let room = width.saturating_sub(4);
        let framed = |line: Vec<Span<'static>>| {
            let used: usize = line.iter().map(|s| s.content.chars().count()).sum();
            let mut spans = vec![Span::styled("│ ", DIM)];
            spans.extend(line);
            spans.push(Span::raw(" ".repeat(room.saturating_sub(used))));
            spans.push(Span::styled(" │", DIM));
            Line::from(spans)
        };
        let edge = |left: &str, right: &str| {
            let bar = "─".repeat(width.saturating_sub(2));
            Line::styled(format!("{left}{bar}{right}"), DIM)
        };
        let has_tasks = self.shown.iter().any(|c| c.task.is_some());
        for card in &self.shown {
            lines.push((None, edge("┌", "┐")));
            match &card.task {
                Some(task) => {
                    lines.push((None, framed(head(task, card, room))));
                    if let Some(waiting) = &task.waiting {
                        let text = cut(&format!("  waiting: {waiting}"), room);
                        lines.push((None, framed(vec![Span::styled(text, YELLOW)])));
                    }
                }
                None => {
                    let name = if has_tasks {
                        "Not a task"
                    } else {
                        "Worktrees and pull requests"
                    };
                    lines.push((None, framed(vec![Span::styled(name, BOLD)])));
                }
            }
            for row in &card.rows {
                for line in row_lines(row, index == self.at, room) {
                    lines.push((Some(index), framed(line)));
                }
                index += 1;
            }
            lines.push((None, edge("└", "┘")));
        }
        if lines.is_empty() {
            let nothing = if self.is_looking {
                "reading the tasks…"
            } else if self.all.is_empty() {
                "no task, no other worktree and no open pull request"
            } else {
                "nothing passes the filters"
            };
            lines.push((None, Line::styled(nothing, DIM)));
        }
        lines
    }
}

const WHOLE: &str = "whole task";

fn head(task: &Task, card: &Card, room: usize) -> Vec<Span<'static>> {
    let session = task.any_session();
    let is_here = card.rows.iter().any(|r| r.offer.is_some());
    let dot = match task.state {
        State::Done | State::Backlog => DIM,
        State::Blocked => Style::new().fg(Color::Red),
        State::Open if !is_here => DIM,
        State::Open => Style::new().fg(Color::Green),
    };
    let mut facts = vec![task.topic.clone()];
    if task.is_ready {
        facts.push("ready".to_string());
    } else if task.state != State::Open {
        facts.push(task.state.name().to_string());
    }
    facts.extend(task.active.map(day));
    facts.extend(session.map(|s| stands(s.is_idle, s.since)));
    let facts = facts.join(" · ");
    let name = if task.title == task.name {
        task.title.clone()
    } else {
        format!("{}  {}", task.title, task.name)
    };
    let left = room.saturating_sub(facts.chars().count() + 3);
    let name = cut(&name, left);
    let gap = left.saturating_sub(name.chars().count()) + 1;
    vec![
        Span::styled("● ", dot),
        Span::styled(name, if is_here { BOLD } else { DIM }),
        Span::raw(" ".repeat(gap)),
        Span::styled(
            facts,
            if session.is_some_and(|s| s.is_idle) {
                YELLOW
            } else {
                DIM
            },
        ),
    ]
}

fn row_lines(row: &Row, is_at: bool, room: usize) -> Vec<Vec<Span<'static>>> {
    let bar = || Span::styled(if is_at { "▌ " } else { "  " }, YELLOW);
    let mut size = match &row.offer {
        Some(offer) => offer.size.clone(),
        None => "not checked out".to_string(),
    };
    if let Some(number) = row.offer.as_ref().and_then(|o| o.pr) {
        size.push_str(&format!(" · PR #{number}"));
    }
    let mut facts = row.facts.clone();
    facts.extend(row.session.map(|s| stands(s.is_idle, s.since)));
    let facts = facts.join(" · ");
    let left = room.saturating_sub(size.chars().count() + 3);
    let name_room = if facts.is_empty() {
        left
    } else {
        NAME.min(left)
    };
    let name = cut(&row.name, name_room);
    let pad = if facts.is_empty() {
        0
    } else {
        NAME.min(left).saturating_sub(name.chars().count())
    };
    let facts = cut(&facts, left.saturating_sub(name.chars().count() + pad + 1));
    let used = name.chars().count() + pad + 1 + facts.chars().count();
    let style = match (&row.offer, is_at) {
        (None, true) => DIM.add_modifier(Modifier::REVERSED),
        (None, false) => DIM,
        (Some(_), true) => BOLD.add_modifier(Modifier::REVERSED),
        (Some(_), false) => Style::new(),
    };
    let mut lines = vec![vec![
        bar(),
        Span::styled(name, style),
        Span::raw(" ".repeat(pad + 1)),
        Span::styled(facts, DIM),
        Span::raw(" ".repeat((left + 1).saturating_sub(used))),
        Span::styled(
            size,
            if row.offer.is_some() {
                Style::new().fg(Color::Cyan)
            } else {
                DIM
            },
        ),
    ]];
    if let Some(goal) = &row.goal {
        let text = cut(&format!("  {goal}"), room.saturating_sub(2));
        lines.push(vec![bar(), Span::styled(text, DIM)]);
    }
    if let Some(waiting) = &row.waiting {
        let text = cut(&format!("  waiting: {waiting}"), room.saturating_sub(2));
        lines.push(vec![bar(), Span::styled(text, YELLOW)]);
    }
    lines
}

fn stands(is_idle: bool, since: SystemTime) -> String {
    let state = if is_idle { "idle" } else { "busy" };
    let minutes = since.elapsed().unwrap_or_default().as_secs() / 60;
    match (minutes / (24 * 60), minutes / 60) {
        (0, 0) => format!("{state} {minutes}m"),
        (0, hours) => format!("{state} {hours}h"),
        (days, _) => format!("{state} {days}d"),
    }
}

fn day(at: SystemTime) -> String {
    match at.elapsed().unwrap_or_default().as_secs() / 86_400 {
        0 => "today".to_string(),
        days => format!("{days}d ago"),
    }
}

fn cut(text: &str, width: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    if text.chars().count() <= width {
        return text;
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offer::cards;
    use crate::offer::tests::{aspect, offer, task};
    use crate::tasks::Session;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn board() -> Board {
        let mut trams = task("trams", State::Open);
        trams.waiting = Some("an answer".to_string());
        trams.aspects = vec![aspect("trams", "bell", "active")];
        trams.session = Some(Session {
            is_idle: true,
            since: SystemTime::now(),
        });
        let tasks = [
            trams,
            task("roads", State::Blocked),
            task("parks", State::Backlog),
            task("docks", State::Done),
        ];
        let offers = vec![
            offer("trams", "/w/trams"),
            offer("trams@bell", "/a/trams/bell"),
            offer("docks", "/w/docks"),
            offer("spike", "/x/spike"),
        ];
        let mut board = Board::new("Read city against".to_string());
        board.take(cards(&tasks, offers), None, false);
        board
    }

    fn screen(board: &mut Board, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal.draw(|f| board.draw(f, f.area())).unwrap();
        terminal.backend().to_string()
    }

    fn press(board: &mut Board, keys: &str) {
        for key in keys.chars() {
            board.key(KeyCode::Char(key), false);
        }
    }

    fn tasks(board: &Board) -> Vec<&str> {
        let name = |c: &'static str| c;
        let cards = board.shown.iter();
        cards
            .map(|c| c.task.as_ref().map_or(name("-"), |t| t.name.as_str()))
            .collect()
    }

    #[test]
    fn a_card_shows_the_task_with_what_can_be_read_in_it() {
        let shown = screen(&mut board(), 30);
        for text in [
            "Read city against",
            "● trams",
            "t · idle 0m",
            "waiting: an answer",
            "▌ whole task",
            "code · active",
            "the goal of bell",
            "not checked out",
            "Not a task",
            "[Show done 1] [Show backlog 1]",
            "State: [blocked 1] [not blocked 1]",
            "Session: [idle 1] [no session 1]",
        ] {
            assert!(shown.contains(text), "{text} is missing in\n{shown}");
        }
    }

    #[test]
    fn done_and_backlog_are_switched_and_text_is_typed_only_after_a_slash() {
        let mut board = board();
        assert_eq!(tasks(&board), ["trams", "roads", "-"]);
        press(&mut board, "d");
        assert_eq!(tasks(&board), ["trams", "roads", "docks", "-"]);
        press(&mut board, "b");
        assert_eq!(tasks(&board), ["parks"]);
        press(&mut board, "bd/bell");
        assert_eq!(tasks(&board), ["trams"]);
        assert_eq!(board.rows().count(), 1);
        board.key(KeyCode::Esc, false);
        assert_eq!(tasks(&board), ["trams", "roads", "-"]);
        assert_eq!(board.key(KeyCode::Esc, false), Outcome::Closed);
    }

    #[test]
    fn a_click_on_a_chip_narrows_the_board_and_one_on_a_row_selects_then_picks_it() {
        let mut board = board();
        screen(&mut board, 30);
        let click = |board: &mut Board, button: Button| {
            let hit = board.buttons.iter().find(|(_, b)| *b == button);
            let area = hit.map(|(area, _)| *area).unwrap();
            board.mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: area.x,
                row: area.y,
                modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
            })
        };
        assert_eq!(click(&mut board, Button::Row(1)), Outcome::Open);
        let bell = offer("trams@bell", "/a/trams/bell").pointer;
        assert_eq!(click(&mut board, Button::Row(1)), Outcome::Picked(bell));
        click(&mut board, Button::Chip(Chip::Blocked));
        assert_eq!(tasks(&board), ["roads"]);
        assert!(matches!(board.pick(), Outcome::Refused(_)));
    }

    #[test]
    fn the_selection_stays_in_sight() {
        let mut board = board();
        press(&mut board, "d");
        for _ in 0..8 {
            press(&mut board, "ä");
            let shown = screen(&mut board, 12);
            assert!(shown.contains('▌'), "nothing is selected in\n{shown}");
        }
        press(&mut board, "g");
        assert!(screen(&mut board, 12).contains("● trams"));
    }
}
