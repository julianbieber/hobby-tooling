//! A list one thing is picked from, narrowed by typing.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<T> {
    pub label: String,
    /// What tells this choice apart from others; typing searches it too.
    pub detail: String,
    pub to: T,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<T> {
    Open,
    Closed,
    Picked(T),
}

#[derive(Debug)]
pub struct Picker<T> {
    choices: Vec<Choice<T>>,
    typed: String,
    at: usize,
}

impl<T: Clone> Picker<T> {
    pub fn new(choices: Vec<Choice<T>>) -> Self {
        Picker {
            choices,
            typed: String::new(),
            at: 0,
        }
    }

    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// Replaces what can be picked and keeps what was typed.
    pub fn refresh(&mut self, choices: Vec<Choice<T>>) {
        self.choices = choices;
        self.at = self.at.min(self.matches().len().saturating_sub(1));
    }

    pub fn add(&mut self, text: &str) {
        self.typed.extend(text.chars().filter(|c| !c.is_control()));
        self.at = 0;
    }

    pub fn step(&mut self, down: bool) {
        let last = self.matches().len().saturating_sub(1);
        self.at = if down {
            (self.at + 1).min(last)
        } else {
            self.at.saturating_sub(1)
        };
    }

    pub fn key(&mut self, code: KeyCode, control: bool) -> Outcome<T> {
        match code {
            KeyCode::Esc => return Outcome::Closed,
            KeyCode::Enter => {
                if let Some(choice) = self.matches().get(self.at) {
                    return Outcome::Picked(choice.to.clone());
                }
            }
            KeyCode::Down => self.step(true),
            KeyCode::Up => self.step(false),
            KeyCode::Backspace => {
                self.typed.pop();
                self.at = 0;
            }
            KeyCode::Char('u') if control => {
                self.typed.clear();
                self.at = 0;
            }
            KeyCode::Char(c) if !control => self.add(c.encode_utf8(&mut [0; 4])),
            _ => {}
        }
        Outcome::Open
    }

    /// The choices that match what was typed, the closest first.
    pub fn matches(&self) -> Vec<&Choice<T>> {
        let typed = self.typed.trim().to_lowercase();
        let mut found: Vec<(u8, &Choice<T>)> = self
            .choices
            .iter()
            .filter_map(|c| Some((distance(&typed, c)?, c)))
            .collect();
        found.sort_by_key(|(distance, _)| *distance);
        found.into_iter().map(|(_, choice)| choice).collect()
    }

    /// The matches that fit into `height` rows, and which of them is selected.
    pub fn window(&self, height: usize) -> (Vec<&Choice<T>>, usize) {
        let first = (self.at + 1).saturating_sub(height);
        let shown = self.matches().into_iter().skip(first).take(height);
        (shown.collect(), self.at - first)
    }

    /// Draws the list over the middle of `body`. `tree` puts the detail in front of the
    /// label as its marker, and indents the choices marked `▸`.
    pub fn draw(&self, frame: &mut Frame, body: Rect, title: &str, tree: bool) {
        let width = body.width.saturating_sub(4).min(100);
        let height = body.height.saturating_sub(2).min(24);
        let area = Rect {
            x: body.x + (body.width - width) / 2,
            y: body.y + (body.height - height) / 2,
            width,
            height,
        };
        let yellow = Style::new().fg(Color::Yellow);
        let dim = Style::new().fg(Color::Gray).add_modifier(Modifier::DIM);
        let (shown, selected) = self.window(usize::from(height.saturating_sub(3)).max(1));
        let widest = shown.iter().map(|c| c.label.chars().count()).max();
        let mut lines = vec![Line::styled(format!("{}█", self.typed), yellow)];
        if shown.is_empty() {
            lines.push(Line::styled("nothing matches", dim));
        }
        for (row, choice) in shown.into_iter().enumerate() {
            let mut bold = Style::new().add_modifier(Modifier::BOLD);
            if row == selected {
                bold = bold.add_modifier(Modifier::REVERSED);
            }
            let label = Span::styled(choice.label.clone(), bold);
            let detail = Span::styled(choice.detail.clone(), dim);
            let pad = widest.unwrap_or(0) - choice.label.chars().count() + 2;
            lines.push(Line::from(if tree {
                let indent = if choice.detail == "▸" { "  " } else { "" };
                vec![Span::raw(indent), detail, Span::raw(" "), label]
            } else {
                vec![label, Span::raw(" ".repeat(pad)), detail]
            }));
        }
        let block = Block::bordered()
            .title(format!(" {title} "))
            .border_style(yellow);
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }
}

fn distance<T>(typed: &str, choice: &Choice<T>) -> Option<u8> {
    let label = choice.label.to_lowercase();
    let mut left = label.chars();
    if label.starts_with(typed) {
        Some(0)
    } else if label.contains(typed) {
        Some(1)
    } else if typed.chars().all(|c| left.any(|l| l == c)) {
        Some(2)
    } else {
        choice.detail.to_lowercase().contains(typed).then_some(3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(labels: &[(&str, &str)]) -> Picker<String> {
        let choice = |(label, detail): &(&str, &str)| Choice {
            label: (*label).to_string(),
            detail: (*detail).to_string(),
            to: (*label).to_string(),
        };
        Picker::new(labels.iter().map(choice).collect())
    }

    fn labels(picker: &Picker<String>) -> Vec<&str> {
        picker.matches().iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn the_closest_match_comes_first_and_the_detail_counts_last() {
        let mut picker = picker(&[
            ("Wind", "src/map.rs"),
            ("my_app", ""),
            ("WorldMap", ""),
            ("MapView", ""),
            ("Road", ""),
        ]);
        picker.add("map");
        assert_eq!(labels(&picker), ["MapView", "WorldMap", "my_app", "Wind"]);
    }

    #[test]
    fn navigation_letters_are_text_and_arrows_stop_at_the_ends() {
        let mut picker = picker(&[("über", ""), ("öl", "")]);
        picker.key(KeyCode::Up, false);
        picker.key(KeyCode::Down, false);
        picker.key(KeyCode::Down, false);
        assert_eq!(picker.window(1).0.len(), 1);
        assert_eq!(picker.window(5).1, 1);
        picker.key(KeyCode::Char('ü'), false);
        assert_eq!(picker.typed(), "ü");
        let picked = picker.key(KeyCode::Enter, false);
        assert!(matches!(picked, Outcome::Picked(label) if label == "über"));
    }

    #[test]
    fn enter_without_a_match_keeps_the_list_open() {
        let mut picker = picker(&[("Road", "")]);
        picker.add("zzz");
        assert_eq!(picker.key(KeyCode::Enter, false), Outcome::Open);
        assert_eq!(picker.key(KeyCode::Esc, false), Outcome::Closed);
    }
}
