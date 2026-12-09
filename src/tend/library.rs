//! The project garden index and its filed originals. Only an exact ledger ID and goal
//! match opens private history or Shape. Reading a garden never starts a worker.

use super::{Identities, Next, Session, page::Page};
use crate::{
    Palette,
    project_wiki::{Listing, ProjectWiki, WikiEntry},
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::path::PathBuf;

/// The project index and the open garden. The earlier graph has its own state.
pub(super) struct Library {
    wiki: ProjectWiki,
    names: Result<Listing<String>, String>,
    selected: usize,
    view: View,
    help: bool,
    page: u16,
    /// The project has no `tink-wiki` folder yet, so `w` offers to make one.
    missing: bool,
    /// What `w` did, shown until the next key.
    note: Option<String>,
}

enum View {
    Index,
    Garden {
        name: String,
        entries: Result<Listing<WikiEntry>, String>,
        selected: usize,
        reader: Option<Page>,
    },
    Earlier,
    Receipt,
}

/// An explicit action from the project view. Only a matched goal can have private history.
pub(super) enum Action {
    Next(Next),
    History(PathBuf, String),
}

/// A filed goal names private state only by its unique ledger identity and exact goal.
pub(crate) fn filed_session<'a>(entry: &WikiEntry, ids: &'a Identities) -> Option<&'a Session> {
    let WikiEntry::Goal { session_id, goal } = entry else {
        return None;
    };
    ids.session(session_id)
        .filter(|session| session.goal == *goal)
}

impl Library {
    /// Open on the project index. A read failure stays visible.
    pub(super) fn open(wiki: ProjectWiki) -> Self {
        Self {
            names: wiki.gardens(),
            missing: wiki.exists() == Ok(false),
            wiki,
            selected: 0,
            view: View::Index,
            help: false,
            page: 1,
            note: None,
        }
    }

    /// Whether the index or one of its named gardens owns the screen.
    pub(super) fn showing(&self) -> bool {
        matches!(self.view, View::Index | View::Garden { .. })
    }

    /// A Think receipt opens its exact session directly. Escape returns to the index.
    pub(super) fn receipt(&mut self) {
        self.view = View::Receipt;
    }

    /// Whether backing out of the direct goal reader returns to the index.
    pub(super) fn leaving_receipt(&self) -> bool {
        matches!(self.view, View::Receipt)
    }

    /// Return to the index and list current garden names.
    pub(super) fn index(&mut self) {
        self.view = View::Index;
        self.help = false;
        self.names = self.wiki.gardens();
        self.missing = self.wiki.exists() == Ok(false);
        self.selected = self
            .selected
            .min(self.names.as_ref().map_or(0, |list| list.items.len()));
    }

    /// If another visit wrote to the wiki, keep the same original selected when it still exists.
    pub(super) fn refresh(&mut self) {
        if let View::Garden {
            name,
            entries,
            selected,
            reader,
        } = &mut self.view
        {
            let updated = self.wiki.entries(name);
            let position = entries
                .as_ref()
                .ok()
                .and_then(|e| e.items.get(*selected))
                .and_then(|old| {
                    updated
                        .as_ref()
                        .ok()?
                        .items
                        .iter()
                        .position(|new| new == old)
                });
            *selected = position.unwrap_or(0);
            if position.is_none() {
                *reader = None;
            }
            *entries = updated;
        } else if matches!(self.view, View::Index) {
            self.index();
        }
    }

    /// Browse filed originals. Forward a private action only after matching its identity.
    pub(super) fn key(&mut self, key: KeyEvent, ids: &Identities) -> Action {
        let stay = Action::Next(Next::Stay);
        if key.modifiers != KeyModifiers::NONE || key.kind != KeyEventKind::Press {
            return stay;
        }
        match key.code {
            KeyCode::F(10) => return Action::Next(Next::Menu),
            KeyCode::F(1) | KeyCode::Char('?') => {
                self.help = !self.help;
                return stay;
            }
            KeyCode::Esc if self.help => {
                self.help = false;
                return stay;
            }
            _ if self.help => return stay,
            _ => {}
        }
        self.note = None;
        match &mut self.view {
            View::Index if key.code == KeyCode::Char('w') && self.missing => {
                self.note = Some(match self.wiki.create() {
                    Ok(()) => {
                        self.missing = false;
                        "Made tink-wiki in this project. Your first save adds a garden.".into()
                    }
                    Err(error) => format!("Could not make tink-wiki: {error}"),
                });
            }
            View::Index => {
                let names = self
                    .names
                    .as_ref()
                    .map(|list| list.items.as_slice())
                    .unwrap_or_default();
                match key.code {
                    KeyCode::Enter => {
                        self.view = match names.get(self.selected) {
                            Some(name) => View::Garden {
                                entries: self.wiki.entries(name),
                                name: name.clone(),
                                selected: 0,
                                reader: None,
                            },
                            None => View::Earlier,
                        };
                    }
                    KeyCode::Esc => return Action::Next(Next::Menu),
                    KeyCode::Char('t') => return Action::Next(Next::Think(None)),
                    key => move_row(&mut self.selected, names.len(), self.page, key),
                }
            }
            View::Garden {
                entries,
                selected,
                reader,
                ..
            } => {
                let rows = entries
                    .as_ref()
                    .map(|list| list.items.as_slice())
                    .unwrap_or_default();
                let entry = rows.get(*selected);
                if let Some(page) = reader {
                    match key.code {
                        KeyCode::Esc => *reader = None,
                        KeyCode::Char('g') => {
                            if let Some(WikiEntry::Thought(words) | WikiEntry::Decision(words)) =
                                entry
                            {
                                return Action::Next(Next::Think(Some(words.clone())));
                            }
                        }
                        KeyCode::Char('s' | 'r') => {
                            if let Some(session) = entry.and_then(|e| filed_session(e, ids)) {
                                if key.code == KeyCode::Char('r') {
                                    return Action::History(
                                        session.path.clone(),
                                        session.goal.clone(),
                                    );
                                }
                                if session.stage.can_shape() {
                                    return Action::Next(Next::Shape(session.path.clone()));
                                }
                            }
                        }
                        key => page.scroll(key),
                    }
                } else {
                    match key.code {
                        KeyCode::Esc => self.index(),
                        KeyCode::Enter => {
                            *reader = entry.map(|entry| {
                                Page::plain(match entry {
                                    WikiEntry::Thought(words) | WikiEntry::Decision(words) => words,
                                    WikiEntry::Goal { goal, .. } => goal,
                                })
                            });
                        }
                        KeyCode::Char('t') => return Action::Next(Next::Think(None)),
                        key => move_row(selected, rows.len().saturating_sub(1), self.page, key),
                    }
                }
            }
            View::Earlier | View::Receipt => {}
        }
        stay
    }

    /// Draw just the visible rows or the original, without reading files.
    pub(super) fn render(
        &mut self,
        frame: &mut Frame,
        body: Rect,
        palette: Palette,
        ids: &Identities,
    ) {
        let (heading, keys, selected, count, message) = match &mut self.view {
            View::Index => (
                "Goal gardens",
                if self.missing {
                    "↑↓ select   enter open   w make wiki   t think   esc back"
                } else {
                    "↑↓ select   enter open   t think   esc back"
                },
                self.selected,
                self.names.as_ref().map_or(1, |list| list.items.len() + 1),
                self.note.clone().or_else(|| {
                    if self.missing {
                        Some(
                            "No tink-wiki yet. w makes it here; your first save also makes it."
                                .into(),
                        )
                    } else {
                        list_notice(&self.names, "Finish a Think to create the first garden.")
                    }
                }),
            ),
            View::Garden {
                name,
                entries,
                selected,
                reader,
            } => {
                let rows = entries
                    .as_ref()
                    .map(|list| list.items.as_slice())
                    .unwrap_or_default();
                if let Some(page) = reader
                    && let Some(entry) = rows.get(*selected)
                {
                    let session = filed_session(entry, ids);
                    let keys = match entry {
                        WikiEntry::Thought(_) | WikiEntry::Decision(_) => {
                            "g open in Think   esc back"
                        }
                        WikiEntry::Goal { .. } => match session {
                            Some(s) if s.stage.can_shape() => "s shape   r history   esc back",
                            Some(_) => "r history   esc back",
                            None => "esc back",
                        },
                    };
                    if self.help {
                        let keys = format!(
                            "{keys}\n↑↓ or PgUp/PgDn scroll. Home / End goes to the first or last page."
                        );
                        help(frame, body, palette, &keys);
                    } else {
                        let mut content = body;
                        if let Some(next) = session.and_then(|s| s.stage.next()) {
                            let hint = Paragraph::new(next)
                                .wrap(Wrap { trim: false })
                                .style(palette.ink);
                            let lines = hint
                                .line_count(body.width)
                                .min(usize::from(body.height.saturating_sub(1)))
                                as u16;
                            content.height -= lines;
                            frame.render_widget(
                                hint,
                                Rect::new(body.x, content.bottom(), body.width, lines),
                            );
                        }
                        if page.render(frame, content, palette) {
                            footer(frame, palette, &format!("↑↓ scroll   {keys}"));
                        } else {
                            footer(frame, palette, keys);
                        }
                    }
                    return;
                }
                let message = list_notice(entries, "Nothing filed in this garden yet.");
                (
                    name.as_str(),
                    "↑↓ select   enter read   t think   esc back",
                    *selected,
                    rows.len(),
                    message,
                )
            }
            _ => return,
        };
        if self.help {
            help(frame, body, palette, keys);
            return;
        }
        let mut lines = vec![Line::styled(crate::shown_line(heading), palette.ink)];
        if let Some(message) = message {
            lines.push(Line::styled(crate::shown_line(&message), palette.muted));
        }
        self.page = body.height.saturating_sub(lines.len() as u16).max(1);
        let start = selected.saturating_sub(usize::from(self.page) - 1);
        for i in start..count.min(start + usize::from(self.page)) {
            let (label, style) = match &self.view {
                View::Index => (
                    self.names
                        .as_ref()
                        .ok()
                        .and_then(|rows| rows.items.get(i))
                        .map(String::as_str)
                        .unwrap_or("Earlier project view · repository graph and all goals")
                        .to_owned(),
                    palette.ink,
                ),
                View::Garden {
                    entries: Ok(rows), ..
                } => {
                    let (kind, words, style) = match &rows.items[i] {
                        WikiEntry::Goal { goal, .. } => ("Goal", goal, palette.ink),
                        WikiEntry::Thought(words) => ("Thought", words, palette.violet),
                        WikiEntry::Decision(words) => ("Decision", words, palette.ink),
                    };
                    (
                        format!("{kind} · {}", words.lines().next().unwrap_or("")),
                        style,
                    )
                }
                _ => continue,
            };
            let (mark, style) = if i == selected {
                ("›", palette.jade)
            } else {
                (" ", style)
            };
            lines.push(Line::styled(
                format!("{mark} {}", crate::shown_line(&label)),
                style,
            ));
        }
        frame.render_widget(Paragraph::new(lines), body);
        footer(frame, palette, keys);
    }
}

fn list_notice<T>(listing: &Result<Listing<T>, String>, empty: &str) -> Option<String> {
    match listing {
        Err(error) => Some(error.clone()),
        Ok(list) if list.unreadable > 0 => Some(format!("Unreadable items: {}", list.unreadable)),
        Ok(list) if list.items.is_empty() => Some(empty.to_owned()),
        _ => None,
    }
}

fn move_row(selected: &mut usize, last: usize, page: u16, key: KeyCode) {
    *selected = match key {
        KeyCode::Up | KeyCode::Char('k') => selected.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => selected.saturating_add(1).min(last),
        KeyCode::PageUp => selected.saturating_sub(crate::page(page).into()),
        KeyCode::PageDown => selected.saturating_add(crate::page(page).into()).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => *selected,
    };
}

fn footer(frame: &mut Frame, palette: Palette, keys: &str) {
    let area = frame.area();
    let bar = Rect::new(
        2,
        area.bottom().saturating_sub(1),
        area.width.saturating_sub(4),
        1,
    );
    frame.render_widget(Paragraph::new(keys).style(palette.muted), bar);
}

fn help(frame: &mut Frame, area: Rect, palette: Palette, keys: &str) {
    let help = format!("Right now\n{keys}\nF1 or Esc closes help. F10 opens the menu.");
    frame.render_widget(Paragraph::new(help).style(palette.ink), area);
}
