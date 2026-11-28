//! Read-only text shared by Tend's garden and history readers. Screen coordinates stay
//! local to the visible rows, so navigation can reach any part of a saved original.

use crate::Palette;
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, text::Line, widgets::Paragraph};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Keep original words, context and guesses visually distinct.
#[derive(Clone, Copy)]
pub(super) enum Tone {
    Ink,
    Muted,
    Guess,
}

/// Wrapped rows use usize, and only the visible rows reach the terminal renderer.
pub(super) struct Page {
    source: Vec<(String, Tone)>,
    rows: Vec<(String, Tone)>,
    width: u16,
    /// Rows on screen at the last draw, for PgUp/PgDn.
    height: u16,
    offset: usize,
}

impl Page {
    /// Keep the supplied text in one read-only page.
    pub(super) fn plain(text: &str) -> Self {
        Self::new(vec![(text.into(), Tone::Ink)])
    }

    /// Keep each block in its supplied style.
    pub(super) fn new(source: Vec<(String, Tone)>) -> Self {
        Self {
            source: source
                .into_iter()
                .map(|(s, tone)| (crate::shown(&s), tone))
                .collect(),
            rows: vec![],
            width: 0,
            height: 1,
            offset: 0,
        }
    }

    fn layout(&mut self, width: u16) {
        self.width = width;
        self.rows.clear();
        for (text, tone) in &self.source {
            for line in text.split('\n') {
                let mut row = String::new();
                let mut used = 0;
                let mut word_start = true;
                for (index, grapheme) in line.grapheme_indices(true) {
                    let whitespace = grapheme.chars().all(char::is_whitespace);
                    if word_start && !whitespace {
                        let word_width: usize = line[index..]
                            .graphemes(true)
                            .take_while(|part| !part.chars().all(char::is_whitespace))
                            .map(|part| part.width())
                            .sum();
                        if word_width <= usize::from(width)
                            && used + word_width > usize::from(width)
                            && !row.is_empty()
                        {
                            self.rows.push((std::mem::take(&mut row), *tone));
                            used = 0;
                        }
                    }
                    word_start = whitespace;
                    let cells = grapheme.width();
                    if used + cells > usize::from(width) && !row.is_empty() {
                        self.rows.push((std::mem::take(&mut row), *tone));
                        used = 0;
                    }
                    row.push_str(grapheme);
                    used += cells;
                }
                self.rows.push((row, *tone));
            }
        }
    }

    /// Move by a row, a visible page, or to an end. Clamp after the next layout.
    pub(super) fn scroll(&mut self, key: KeyCode) {
        self.offset = match key {
            KeyCode::Down | KeyCode::Char('j') => self.offset.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => self.offset.saturating_sub(1),
            KeyCode::PageDown => self
                .offset
                .saturating_add(usize::from(crate::page(self.height))),
            KeyCode::PageUp => self
                .offset
                .saturating_sub(usize::from(crate::page(self.height))),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => self.offset,
        };
    }

    /// Draw the visible rows and report whether more text is available by scrolling.
    pub(super) fn render(&mut self, frame: &mut Frame, area: Rect, palette: Palette) -> bool {
        if area.is_empty() {
            return false;
        }
        if self.width != area.width {
            self.layout(area.width);
        }
        self.height = area.height;
        self.offset = self
            .offset
            .min(self.rows.len().saturating_sub(usize::from(area.height)));
        let lines: Vec<_> = self
            .rows
            .iter()
            .skip(self.offset)
            .take(usize::from(area.height))
            .map(|(text, tone)| {
                Line::styled(
                    text.as_str(),
                    match tone {
                        Tone::Ink => palette.ink,
                        Tone::Muted => palette.muted,
                        Tone::Guess => palette.ink.add_modifier(ratatui::style::Modifier::ITALIC),
                    },
                )
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
        self.rows.len() > usize::from(area.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping_keeps_every_grapheme_and_newline_without_changing_sources() {
        let raw = format!("  {}\n\nsecond\n", "界👩‍💻 café ".repeat(300));
        let mut page = Page::plain(&raw);
        page.layout(76);
        assert_eq!(page.source[0].0, raw);
        assert_eq!(
            page.rows.iter().map(|r| r.0.as_str()).collect::<String>(),
            raw.replace('\n', "")
        );
        assert!(page.rows.iter().all(|r| r.0.width() <= 76));
        assert!(page.rows.last().unwrap().0.is_empty());
    }
}
