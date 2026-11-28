//! One requested history at a time, and its read-only page. Late reads cannot reopen a view.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
};

use super::{
    Overlay,
    page::{Page, Tone},
};
use crate::{
    Palette,
    think_record::{self, DraftSuggestion, Event, History, MadeIn, Unavailable},
};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, widgets::Paragraph};

type Outcome = Result<History, Unavailable>;
type Source = Arc<dyn Fn(&Request) -> Outcome + Send + Sync>;

struct Request {
    root: PathBuf,
    session: PathBuf,
    goal: String,
}

/// One worker survives visits. Requests coalesce; cancelling never starts another read.
pub(crate) struct Reader {
    source: Source,
    epoch: u64,
    wanted: Option<Request>,
    running: Option<(u64, Receiver<Outcome>)>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            source: Arc::new(|r| crate::seed_me::connection::history(&r.root, &r.session, &r.goal)),
            epoch: 0,
            wanted: None,
            running: None,
        }
    }
}

impl Reader {
    /// Ask only after an explicit history key. A pending read is never duplicated.
    pub(crate) fn request(&mut self, root: PathBuf, session: PathBuf, goal: String) {
        self.epoch += 1;
        self.wanted = Some(Request {
            root,
            session,
            goal,
        });
        self.start();
    }

    /// Forget the requested view; its worker may finish, but its result cannot be shown.
    pub(crate) fn cancel(&mut self) {
        self.epoch += 1;
        self.wanted = None;
    }

    fn start(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(request) = self.wanted.take() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let source = self.source.clone();
        let _ = std::thread::Builder::new()
            .name("think-history".into())
            .spawn(move || {
                let _ = tx.send(source(&request));
            });
        self.running = Some((self.epoch, rx));
    }

    /// Poll without waiting. Only the newest requested result can land.
    pub(crate) fn poll(&mut self) -> Option<Outcome> {
        let (epoch, rx) = self.running.as_ref()?;
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(Unavailable {
                message: "The history read stopped unexpectedly.".into(),
                details: "Close history and open it again to retry.".into(),
            }),
        };
        let current = *epoch == self.epoch;
        self.running = None;
        self.start();
        current.then_some(result)
    }
}

/// A frozen reading, with separate scroll positions for history and its two help layers.
pub(crate) struct View {
    failed: bool,
    body: Page,
    help: Page,
    details: Page,
}

impl View {
    pub(crate) fn waiting() -> Self {
        Self {
            failed: false,
            body: Page::plain("Reading Think history…"),
            help: Page::plain(concat!(
                "Read how this goal took shape.\n\n↑↓ / j k or PgUp/PgDn scroll.\n",
                "Home / End moves to the start or end.\nF10 returns to the menu.\n\n",
                "Opening history changes nothing and starts no agents."
            )),
            details: Page::plain("The local history read is still pending."),
        }
    }

    pub(crate) fn finish(&mut self, result: Outcome) {
        self.failed = result.is_err();
        match result {
            Ok(history) => {
                let mut blocks = vec![(history.sequence, Tone::Muted)];
                for turn in history.turns {
                    let label = turn.event.source_label();
                    match turn.event {
                        Event::DraftSuggested(DraftSuggestion { text, provenance }) => add(
                            &mut blocks,
                            "Tinkery's draft guess (not submitted words)",
                            format!("{text}\nSource: {provenance}"),
                        ),
                        Event::Suggested { answer, reason, .. } => {
                            add(
                                &mut blocks,
                                "Tinkery suggested (not an answer)",
                                format!("{answer}\nWhy: {reason}"),
                            );
                        }
                        Event::Words { text, .. } => add(
                            &mut blocks,
                            &label.expect("source event has a heading"),
                            text,
                        ),
                        Event::Asked { question, .. } | Event::ScopeAsked { question, .. } => {
                            add(&mut blocks, "Question", question)
                        }
                        Event::Answered { answer, .. } | Event::ScopeAnswered { answer, .. } => {
                            add(
                                &mut blocks,
                                &label.expect("source event has a heading"),
                                answer,
                            )
                        }
                        Event::Skipped { question, .. } => {
                            add(&mut blocks, "Skipped question", question)
                        }
                        Event::Restored { question, .. } => {
                            add(&mut blocks, "Question restored", question)
                        }
                    }
                }
                if !history.readings.is_empty() {
                    blocks.push((String::new(), Tone::Ink));
                    blocks.push(("Readings · Tinkery's guesses".into(), Tone::Muted));
                    for reading in history.readings {
                        add_reading(&mut blocks, reading);
                    }
                }
                add(&mut blocks, "Confirmed goal", history.goal);
                // Only a known repository earns a line; none or unknown stays in How it works.
                if let MadeIn::Repo(root) = &history.made_in {
                    add(&mut blocks, "Made in", folder(root));
                }
                self.body = Page::new(blocks);
                self.details = Page::plain(&history.details);
            }
            Err(error) => {
                self.body = Page::plain(&error.message);
                self.details = Page::plain(&error.details);
            }
        }
    }

    fn page(&mut self, overlay: Overlay) -> &mut Page {
        match overlay {
            Overlay::Closed => &mut self.body,
            Overlay::How => &mut self.details,
            Overlay::Help => &mut self.help,
        }
    }

    pub(crate) fn reset_help(&mut self) {
        self.help.scroll(KeyCode::Home);
        self.details.scroll(KeyCode::Home);
    }

    pub(crate) fn scroll(&mut self, key: KeyCode, overlay: Overlay) {
        self.page(overlay).scroll(key);
    }

    pub(crate) fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        palette: Palette,
        overlay: Overlay,
    ) {
        let (help, how) = (overlay != Overlay::Closed, overlay == Overlay::How);
        let title = if !help {
            if self.failed {
                "Think history unavailable"
            } else {
                "Think history"
            }
        } else if how {
            "How it works"
        } else {
            "Right now"
        };
        frame.render_widget(
            Paragraph::new(title).style(palette.jade),
            Rect {
                height: 1.min(area.height),
                ..area
            },
        );
        let content = Rect::new(
            area.x,
            area.y.saturating_add(2),
            area.width,
            area.height.saturating_sub(2),
        );
        let scrolls = self.page(overlay).render(frame, content, palette);
        let keys = if !help {
            if scrolls {
                "↑↓ scroll   esc back   ? help"
            } else {
                "esc back   ? help"
            }
        } else if how {
            "esc help   ?/F1 close"
        } else {
            "esc close   h how it works"
        };
        frame.render_widget(
            Paragraph::new(keys).style(palette.muted),
            Rect::new(area.x, frame.area().height.saturating_sub(1), area.width, 1),
        );
    }
}

/// The repository's folder name; the full path stays in How it works.
fn folder(root: &std::path::Path) -> String {
    root.file_name().map_or_else(
        || root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
fn add(blocks: &mut Vec<(String, Tone)>, label: &str, text: String) {
    if !blocks.is_empty() {
        blocks.push((String::new(), Tone::Ink));
    }
    blocks.push((label.into(), Tone::Muted));
    blocks.push((text, Tone::Ink));
}

fn add_reading(blocks: &mut Vec<(String, Tone)>, reading: think_record::RecordedReading) {
    blocks.push((String::new(), Tone::Ink));
    blocks.push((reading.heading, Tone::Muted));
    // Preserve whitespace strings below while making an otherwise blank main text explicit.
    if reading.main.iter().all(|text| text.trim().is_empty()) {
        blocks.push((
            "No goal text recorded for this reading.".into(),
            Tone::Muted,
        ));
    }
    for text in reading.main {
        blocks.push((String::new(), Tone::Ink));
        blocks.push((text, Tone::Guess));
    }
    for (label, items) in [
        ("Also in your dump", reading.other_goals),
        ("For the Tink", reading.deferred),
    ] {
        if !items.is_empty() {
            blocks.push((String::new(), Tone::Ink));
            blocks.push((label.into(), Tone::Muted));
            for text in items {
                blocks.push((String::new(), Tone::Ink));
                blocks.push((text, Tone::Guess));
            }
        }
    }
}

#[cfg(test)]
mod tests;
