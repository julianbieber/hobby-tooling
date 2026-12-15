//! A list one place of the map is picked from, narrowed by typing.

use ratatui::crossterm::event::KeyCode;

/// A place on a page that can be picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    /// What tells this place apart from others; typing searches it too.
    pub detail: String,
    pub page: String,
    /// An index into the items of the page's `Layout`; the top of the page without one.
    pub item: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Closed,
    Picked(Choice),
}

#[derive(Debug, Default)]
pub struct Picker {
    choices: Vec<Choice>,
    typed: String,
    at: usize,
}

impl Picker {
    pub fn new(choices: Vec<Choice>) -> Self {
        Picker {
            choices,
            ..Picker::default()
        }
    }

    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// Replaces what can be picked and keeps what was typed.
    pub fn refresh(&mut self, choices: Vec<Choice>) {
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

    pub fn key(&mut self, code: KeyCode, control: bool) -> Outcome {
        match code {
            KeyCode::Esc => return Outcome::Closed,
            KeyCode::Enter => {
                if let Some(choice) = self.matches().get(self.at) {
                    return Outcome::Picked((*choice).clone());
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
    pub fn matches(&self) -> Vec<&Choice> {
        let typed = self.typed.trim().to_lowercase();
        let mut found: Vec<(u8, &Choice)> = self
            .choices
            .iter()
            .filter_map(|c| Some((distance(&typed, c)?, c)))
            .collect();
        found.sort_by_key(|(distance, _)| *distance);
        found.into_iter().map(|(_, choice)| choice).collect()
    }

    /// The matches that fit into `height` rows, and which of them is selected.
    pub fn window(&self, height: usize) -> (Vec<&Choice>, usize) {
        let first = (self.at + 1).saturating_sub(height);
        let shown = self.matches().into_iter().skip(first).take(height);
        (shown.collect(), self.at - first)
    }
}

fn distance(typed: &str, choice: &Choice) -> Option<u8> {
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

    fn picker(labels: &[(&str, &str)]) -> Picker {
        let choice = |(label, detail): &(&str, &str)| Choice {
            label: (*label).to_string(),
            detail: (*detail).to_string(),
            page: "index".to_string(),
            item: None,
        };
        Picker::new(labels.iter().map(choice).collect())
    }

    fn labels(picker: &Picker) -> Vec<&str> {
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
        assert!(matches!(picked, Outcome::Picked(c) if c.label == "über"));
    }

    #[test]
    fn enter_without_a_match_keeps_the_list_open() {
        let mut picker = picker(&[("Road", "")]);
        picker.add("zzz");
        assert_eq!(picker.key(KeyCode::Enter, false), Outcome::Open);
        assert_eq!(picker.key(KeyCode::Esc, false), Outcome::Closed);
    }
}
