//! Where to file one finished Think. Browsing and editing a garden name make no writes.
//! The picker is a strip under the words it files, so they stay in view while it asks.

use crate::{Palette, project_wiki, shown_line};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Frame, layout::Rect, text::Line, widgets::Paragraph};

/// A destination chosen by one ordinary keypress, or continued editing.
pub(crate) enum Pick {
    /// Keep this picker open.
    Stay,
    /// Return to the unfinished save.
    Cancel,
    /// File the selected Think here.
    Chosen(String),
}

/// A list of existing destinations and a single new-garden name field.
pub(crate) struct GardenPicker {
    gardens: Vec<String>,
    selected: usize,
    unreadable: usize,
    name: Option<String>,
    error: Option<String>,
}

impl GardenPicker {
    /// Start with existing gardens or the action to create the first one.
    pub(crate) fn new(gardens: Vec<String>, unreadable: usize) -> Self {
        Self {
            gardens,
            selected: 0,
            unreadable,
            name: None,
            error: None,
        }
    }

    /// A paste edits only the name. It cannot choose a destination.
    pub(crate) fn paste(&mut self, text: &str) {
        if let Some(name) = &mut self.name {
            name.push_str(text);
            self.error = None;
        }
    }

    /// Pick a destination explicitly. Escape preserves the Think that led here.
    pub(crate) fn key(&mut self, key: KeyEvent) -> Pick {
        if key.kind == KeyEventKind::Release {
            return Pick::Stay;
        }
        if let Some(name) = &mut self.name {
            match key.code {
                KeyCode::Esc => {
                    self.name = None;
                    self.error = None;
                }
                KeyCode::Backspace => {
                    name.pop();
                    self.error = None;
                }
                KeyCode::Char(c) if key.modifiers.difference(KeyModifiers::SHIFT).is_empty() => {
                    name.push(c);
                    self.error = None;
                }
                KeyCode::Enter if key.kind == KeyEventKind::Press && key.modifiers.is_empty() => {
                    match project_wiki::validate_garden(name) {
                        Ok(()) => return Pick::Chosen(name.clone()),
                        Err(error) => self.error = Some(error),
                    }
                }
                _ => {}
            }
            return Pick::Stay;
        }
        if !key.modifiers.is_empty() {
            return Pick::Stay;
        }
        match key.code {
            KeyCode::Esc => return Pick::Cancel,
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.gardens.len())
            }
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.gardens.len(),
            KeyCode::Char('n') if key.kind == KeyEventKind::Press => {
                self.name = Some(String::new())
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                if let Some(garden) = self.gardens.get(self.selected) {
                    return Pick::Chosen(garden.clone());
                }
                self.name = Some(String::new());
            }
            _ => {}
        }
        Pick::Stay
    }

    /// The strip's height on a screen `height` rows tall: its rows, at least 6, at most a third.
    pub(crate) fn strip_height(&self, height: u16) -> u16 {
        self.rows().clamp(6, (height / 3).max(6)).min(height)
    }

    /// The rows this picker wants, before it scrolls: title, blank, choices or name, footer.
    fn rows(&self) -> u16 {
        let body = match &self.name {
            Some(_) => 2 + usize::from(self.error.is_some()),
            None => self.gardens.len() + 1 + usize::from(self.unreadable > 0),
        };
        u16::try_from(body + 3).unwrap_or(u16::MAX)
    }

    /// Show the destination and next action, keeping the current row visible in long lists.
    pub(crate) fn draw(&self, frame: &mut Frame, area: Rect, palette: Palette) {
        let mut lines = vec![
            Line::styled("Save this Think to a goal garden", palette.ink),
            Line::default(),
        ];
        let footer = if let Some(name) = &self.name {
            lines.push(Line::styled("New garden name", palette.muted));
            lines.push(Line::styled(
                format!("› {}▏", shown_line(name)),
                palette.jade,
            ));
            if let Some(error) = &self.error {
                lines.push(Line::styled(shown_line(error), palette.rust));
            }
            "enter create and save   esc back"
        } else {
            if self.unreadable > 0 {
                lines.push(Line::styled(
                    format!("Unreadable gardens: {}", self.unreadable),
                    palette.rust,
                ));
            }
            let available = usize::from(area.height.saturating_sub(lines.len() as u16 + 1)).max(1);
            let start = self.selected.saturating_sub(available - 1);
            for i in start..(start + available).min(self.gardens.len() + 1) {
                let label = self
                    .gardens
                    .get(i)
                    .map_or_else(|| "New garden…".to_owned(), |g| shown_line(g));
                lines.push(if i == self.selected {
                    Line::styled(format!("› {label}"), palette.jade)
                } else {
                    Line::styled(format!("  {label}"), palette.ink)
                });
            }
            if self.selected == self.gardens.len() {
                "↑↓ choose   enter name new garden   esc cancel"
            } else {
                "↑↓ choose   enter save here   n new garden   esc cancel"
            }
        };
        let body = Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1));
        frame.render_widget(Paragraph::new(lines), body);
        if area.height != 0 {
            frame.render_widget(
                Paragraph::new(footer).style(palette.muted),
                Rect::new(area.x, area.bottom() - 1, area.width, 1),
            );
        }
    }
}
