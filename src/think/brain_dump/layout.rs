//! Where things go on think's screen, and the words around them: the panes, header, help and
//! "how it works", the key bar, the leave prompt and the status notices. It draws what the
//! conversation and screen state say; it decides nothing about the goal.

use super::*;
use ratatui::style::Modifier;

/// The refused edit. Short enough for one row of the narrowest (80-column) right-hand pane.
pub(super) const LIMIT_TEXT: &str = "Edit not accepted; words unchanged.";
/// Staging refuses a skipped scope question before sending or committing words.
pub(super) const SCOPE_REFUSAL: &str =
    "Answer the skipped scope question first: F1 brings it back.";
/// Empty sends need one next step, without a permanent warning on the blank screen.
pub(super) const EMPTY_SEND_TEXT: &str = "Write something, then Enter sends it.";
/// A review invitation, not a claim that the reading captured every requirement.
const READY_FOR_REVIEW: &str = "Ready for your review.";
/// What the last action did, kept until the next one replaces it. The kind decides where it
/// shows: a refusal where the person is looking, a receipt on the status row, and every
/// notice as the last result in How it works and Why. [`BrainDump::notice`] words them all.
pub(super) enum Notice {
    /// Why the last action did nothing. It shows until the next input, then turns quiet.
    Refused(Refusal),
    /// A finished action, kept on the status row until replaced.
    Receipt(Receipt),
    /// A send is out; the status row says what it is doing.
    Thinking,
    /// Esc or Ctrl-C cancelled the send; nothing was lost.
    Cancelled,
    /// The goal saved, with its think record when one was asked for.
    Saved,
    /// The goal saved but its think record did not.
    RecordFailed,
    /// The goal save did not finish, with the reason and any recovery location.
    SaveFailed(String),
    /// Anything else: only the last result.
    Quiet(String),
}

/// Why an action did nothing.
pub(super) enum Refusal {
    /// The words to send are over the request cap; a shorter draft can go.
    DraftTooLong,
    /// The earlier words alone are over the cap; shortening the draft cannot help.
    EarlierWordsTooLong,
    /// Any other refusal, in its own words.
    Because(String),
}

/// A finished action the status row keeps until the next notice.
pub(super) enum Receipt {
    /// The copy reached the terminal (`sent`), after the goal saved (`saved`) or before.
    Copy {
        sent: bool,
        saved: bool,
    },
    /// Exact words filed in a named project garden.
    FiledThought {
        garden: String,
        fresh: bool,
        /// Filed as a decision rather than a thought.
        decision: bool,
        /// Moved or reclassified from the save just before it.
        moved: bool,
        /// The same words were already a page there, so nothing new was written.
        already: bool,
    },
    QuestionSkipped,
    SkipUndone,
    AddedWords,
    /// Fresh words kept as a thought. It belongs to the empty box the save left, so new words
    /// end it.
    FreshThought {
        duplicate: bool,
    },
    /// The original on the left kept as a thought; the conversation is unchanged.
    OriginalThought {
        duplicate: bool,
    },
}

impl Notice {
    /// After the next input a refusal is only the last result.
    pub(super) fn settle(&mut self) {
        if let Notice::Refused(refusal) = self {
            *self = Notice::Quiet(refusal.text().to_owned());
        }
    }
}

impl Refusal {
    fn text(&self) -> &str {
        match self {
            Refusal::DraftTooLong => {
                "Too long to send. Words kept.\nCtrl-A/C copy; replace, Enter."
            }
            Refusal::EarlierWordsTooLong => {
                "Earlier words are too long.\nWords kept. F1: copy elsewhere."
            }
            Refusal::Because(why) => why,
        }
    }
}

impl Receipt {
    fn text(&self) -> String {
        match self {
            Receipt::FiledThought {
                garden,
                fresh,
                decision,
                moved,
                already,
            } => {
                let kind = if *decision { "Decision" } else { "Thought" };
                let garden = crate::shown_line(garden);
                let saved = if *already { "already in" } else { "saved in" };
                return match (fresh, moved) {
                    (_, true) => format!("{kind} now in {garden}. F1: move, decision, clarify."),
                    (true, false) => format!("{kind} {saved} {garden}. F1: move, decision, clarify."),
                    (false, false) => format!("{kind} {saved} {garden}."),
                };
            }
            Receipt::Copy {
                sent: true,
                saved: true,
            } => "Copied.",
            Receipt::Copy {
                sent: true,
                saved: false,
            } => "Copy sent; host may require clipboard permission.",
            Receipt::Copy {
                sent: false,
                saved: true,
            } => "Clipboard send failed; goal retained.",
            Receipt::Copy {
                sent: false,
                saved: false,
            } => "Clipboard send failed; board retained.",
            Receipt::QuestionSkipped => "Question skipped. F1 can bring it back.",
            Receipt::SkipUndone => "Skip undone; question restored.",
            Receipt::AddedWords => {
                "Added words kept unresolved, outside the reading, until you answer their scope question."
            }
            Receipt::FreshThought { duplicate: false } => "Thought saved · find it in Tend",
            Receipt::FreshThought { duplicate: true } => "Thought already saved · find it in Tend",
            Receipt::OriginalThought { duplicate: false } => {
                "Thought saved. Your conversation is unchanged."
            }
            Receipt::OriginalThought { duplicate: true } => {
                "Thought already saved. Your conversation is unchanged."
            }
        }.into()
    }
}

impl BrainDump {
    /// The status line: what just happened, in plain words.
    pub fn notice(&self) -> String {
        match &self.notice {
            Notice::Refused(refusal) => refusal.text().to_owned(),
            Notice::Receipt(r) => r.text(),
            Notice::Thinking => {
                "Thinking after submit… Esc cancels. New typing stays local.".into()
            }
            Notice::Cancelled => {
                "Cancelled; original and previous board retained. Enter retries.".into()
            }
            Notice::Saved => self
                .handoff
                .record
                .as_ref()
                .and_then(|record| record.as_ref().ok())
                .and_then(crate::think_record::WrittenRecord::notice)
                .unwrap_or("Saved.")
                .into(),
            Notice::RecordFailed => "The think record wasn't written; F1 then h shows why.".into(),
            Notice::SaveFailed(reason) => format!("Handoff not complete: {reason}"),
            Notice::Quiet(text) => text.clone(),
        }
    }
}

/// Where fresh words go when think has no thought store.
pub(super) const NO_THOUGHT_STORE: &str = "Open --home to save a thought in Tend.";
/// Why practice, or real mode without a sessions folder, can't review or save a goal.
pub(super) const SAVE_NEEDS_REAL: &str = "Saving a goal needs real mode and a sessions folder.";
/// The status while practice prepares its simulated reading: no model runs.
pub(super) const PRACTICE_STATUS: &str = "Simulating… (practice: no model)";
/// Rows a refusal may take: every fixed refusal fits in two at the narrowest pane.
pub(super) const STATUS_ROWS: u16 = 2;

/// What a send in flight is doing. Practice says it simulates, so it never reads as a model call.
fn thinking_status(app: &BrainDump) -> String {
    if !app.real {
        return PRACTICE_STATUS.into();
    }
    let Some(request) = app.host.call_in_flight() else {
        return "Thinking…".into();
    };
    let doing = match request {
        Request::Shaping => "Thinking…",
        Request::DecisionReview => "Reviewing decisions…",
    };
    let at = Request::ALL.iter().position(|r| *r == request).unwrap_or(0) + 1;
    format!(
        "{doing} ({} {at} of up to {})",
        crate::pi::RESPONSE,
        Request::ALL.len()
    )
}

/// The one status line under the writing box: why the last action did nothing, else whether
/// a reading is coming, else what the last action did. A refusal always wins, so a blocked
/// key is never silent.
fn status(app: &BrainDump) -> Option<String> {
    let board = app.conversation.board().is_some();
    match app.notice {
        Notice::Refused(_) => Some(app.notice()),
        _ if app.running() && board => Some(thinking_status(app)),
        Notice::Receipt(_) => Some(app.notice()),
        _ if !app.running()
            && !app.conversation.caught_up()
            && board
            && app.conversation.scope_pending().is_none() =>
        {
            Some(
                if app.shaping.ready.is_some() {
                    "Reply ready."
                } else {
                    "Reading couldn't be updated."
                }
                .into(),
            )
        }
        _ => None,
    }
}

pub(super) fn render(frame: &mut Frame, app: &mut BrainDump, palette: Palette) {
    let area = frame.area();
    app.screen.area = area;
    frame.render_widget(Block::default().style(palette.ink), area);
    if app.below_minimum() {
        frame.render_widget(
            Paragraph::new(if app.screen.overlay.help() {
                "Help\nF1 or Esc returns. Esc again goes back to the menu.\nResize to 80×24. Words retained."
            } else {
                "Need 80×24. Words retained."
            })
            .style(palette.ink),
            Rect::new(0, 3, area.width, area.height.saturating_sub(3)).intersection(area),
        );
        return;
    }
    app.screen.goal_button = Rect::default();
    app.screen.back_button = Rect::default();
    // An open garden picker takes the bottom strip; the panes end above it, so the newest
    // words stay in view (agent review on #1195).
    let strip = app
        .handoff
        .gardens
        .picker
        .as_ref()
        .map_or(0, |(picker, _)| picker.strip_height(area.height));
    if app.conversation.sources().is_empty() {
        // Before the first send, help sits beside the draft; the draft never leaves view.
        let choice = matches!(app.screen.overlay, Overlay::Choice);
        let width = if app.screen.overlay.help() {
            area.width * 48 / 100 - 4
        } else {
            area.width - 8
        };
        frame.render_widget(
            Paragraph::new(if app.conversation.has_draft_suggestion() {
                "Tinkery's guess · edit freely · Enter chooses"
            } else {
                "What's on your mind?"
            })
            .style(palette.muted),
            Rect::new(4, 5, width, 1),
        );
        app.screen.input_area = Rect::new(
            4,
            8,
            width,
            area.height
                .saturating_sub((if choice { 16 } else { 12 }).max(9 + strip)),
        );
        render_input(frame, app, palette);
        if choice {
            let unavailable = match (&app.handoff.gardens.wiki, &app.handoff.thoughts) {
                (Some(_), _) | (_, Some(Ok(_))) => String::new(),
                (_, Some(Err(reason))) => format!("Unavailable: {reason}"),
                (_, None) => format!("Unavailable: {NO_THOUGHT_STORE}"),
            };
            frame.render_widget(
                Paragraph::new(format!(
                    "1  Clarify into a goal · a model reads your words\n2  Save as a thought · nothing reads them\n{unavailable}"
                )).style(palette.ink).wrap(Wrap { trim: false }),
                Rect::new(2, area.height - 6, area.width - 4, 4),
            );
        }
        if let Some(notice) = status(app)
            && (!choice || matches!(app.notice, Notice::Refused(_)))
        {
            frame.render_widget(
                Paragraph::new(notice)
                    .style(palette.muted)
                    .wrap(Wrap { trim: false }),
                Rect::new(4, area.height - 4, width, 2),
            );
        }
        return;
    }
    let pane = area.height.saturating_sub(6.max(5 + strip));
    let left = Rect::new(2, 4, area.width * 48 / 100 - 4, pane);
    let right = Rect::new(
        area.width * 48 / 100 + 2,
        4,
        area.width - area.width * 48 / 100 - 4,
        pane,
    );
    app.screen.agent_area = right;
    app.screen.canvas.area = left;
    if app.screen.show_extractions {
        draw_fragments(frame, app, left, palette);
    } else {
        if let Some(label) = app.source_label() {
            frame.render_widget(
                Paragraph::new(label).style(palette.muted),
                Rect::new(left.x, 3, left.width, 1),
            );
        }
        intact_view::render_source(frame, app, left, palette);
    }
    if matches!(app.screen.overlay, Overlay::Originals | Overlay::Why) {
        let text = if matches!(app.screen.overlay, Overlay::Originals) {
            app.originals()
        } else {
            format!(
                "Why\nh How it works\n\n{}\n\n{}\n\n{}",
                app.details_text(),
                app.notice(),
                checks::why(&app.diagnostics())
            )
        };
        let text = ratatui::text::Text::styled(Note::display(&text), palette.ink);
        let p = Paragraph::new(text)
            .style(palette.ink)
            .wrap(Wrap { trim: false });
        let max = p
            .line_count(right.width)
            .saturating_sub(right.height as usize) as u16;
        app.screen.original_scroll = app.screen.original_scroll.min(max);
        frame.render_widget(p.scroll((app.screen.original_scroll, 0)), right);
        return;
    }
    if app.handoff.review().is_some() || app.handoff.receipt().is_some() {
        goal_view::render_goal(frame, app, palette);
        return;
    }
    let question = match app.conversation.focused_question() {
        Some(q) => {
            let mut lines = vec![
                ratatui::text::Line::styled("One thing I'm not sure about", palette.muted),
                ratatui::text::Line::styled(q.text.clone(), palette.jade),
            ];
            for line in suggestion::description(q).lines() {
                lines.push(ratatui::text::Line::styled(
                    line.to_owned(),
                    palette.muted.add_modifier(ratatui::style::Modifier::ITALIC),
                ));
            }
            ratatui::text::Text::from(lines)
        }
        None => match (open_intent(app), app.conversation.board()) {
            (Some(line), Some(g)) if !app.running() => ratatui::text::Text::styled(
                if line == READY_FOR_REVIEW && app.can_review() {
                    format!("{line} F1, then 1: Review the goal.")
                } else if g.goal().is_none() || line == READY_FOR_REVIEW {
                    line
                } else {
                    format!("{line} Review when you're ready.")
                },
                palette.muted,
            ),
            _ => ratatui::text::Text::default(),
        },
    };
    let question = Paragraph::new(question).wrap(Wrap { trim: false });
    let question_lines = question.line_count(right.width);
    // Keep ordinary questions in view; larger ones share the reading's scroll route.
    let question_height = question_lines.clamp(6, usize::from(right.height - 11)) as u16;
    let rows = Layout::vertical([
        Constraint::Min(5),
        Constraint::Length(question_height),
        Constraint::Length(4),
        Constraint::Length(2),
    ])
    .split(right);
    app.screen.agent_area = rows[0].union(rows[1]);
    let failure = app.conversation.last_failure().filter(|_| !app.running());
    let retained = failure
        .and_then(|_| app.conversation.board()?.goal())
        .map(agent_text)
        .unwrap_or_default();
    let content = if let Some(error) = failure {
        let left = app
            .host
            .calls_left()
            .map_or_else(String::new, |left| format!(" {left}"));
        format!(
            "Reading failed: {error}{left}\n\nOriginals retained. Retry, inspect Why, or add clarification.\n\n{retained}"
        )
    } else if app.conversation.board().is_some() {
        String::new()
    } else if app.running() {
        thinking_status(app)
    } else if app.shaping.ready.is_some() {
        "Reply ready.".into()
    } else if !app.conversation.caught_up() {
        "I couldn't form a faithful reading.".into()
    } else {
        String::new()
    };
    let mut text = ratatui::text::Text::from(content);
    if let (Some(g), None) = (app.conversation.board(), failure) {
        // One voice, one reading: "I think you mean…".
        let mut lines = vec![];
        lines.push(ratatui::text::Line::styled(
            "I think you mean…",
            palette.muted,
        ));
        for line in g.goal().unwrap_or("").lines() {
            lines.push(ratatui::text::Line::styled(
                line.to_owned(),
                app.reading_line_style(line, palette)
                    .add_modifier(Modifier::ITALIC),
            ));
        }
        if !g.other_goals.is_empty() {
            lines.push(ratatui::text::Line::styled(
                format!("also in your dump: {}", g.other_goals.join("; ")),
                palette.muted,
            ));
        }
        // Round 33 dogfood: "for the Tink:" read as included after the operator excluded it.
        if !g.deferred.is_empty() {
            lines.push(ratatui::text::Line::styled(
                format!("deferred: {}", g.deferred.join("; ")),
                palette.muted,
            ));
        }
        text = ratatui::text::Text::from(lines);
    }
    if failure.is_some() {
        let known = text.lines.len().saturating_sub(retained.lines().count());
        for line in text.lines.iter_mut().take(known) {
            line.style = palette.ink.remove_modifier(Modifier::ITALIC);
        }
    }
    let p = Paragraph::new(text)
        .style(palette.ink.add_modifier(Modifier::ITALIC))
        .wrap(Wrap { trim: false });
    let mut reading = rows[0];
    let line_count = p.line_count(reading.width);
    if line_count > usize::from(reading.height) {
        reading.height -= 1;
        frame.render_widget(
            Paragraph::new("PgUp/PgDn scroll reading").style(palette.muted),
            Rect::new(reading.x, reading.bottom(), reading.width, 1),
        );
    }
    let mut question_area = rows[1];
    if question_lines > usize::from(question_area.height) {
        question_area.height -= 1;
        frame.render_widget(
            Paragraph::new("PgUp/PgDn scroll question").style(palette.muted),
            Rect::new(
                question_area.x,
                question_area.bottom(),
                question_area.width,
                1,
            ),
        );
    }
    let reading_max = line_count.saturating_sub(usize::from(reading.height));
    let question_max = question_lines.saturating_sub(usize::from(question_area.height));
    let max = reading_max.max(question_max).min(usize::from(u16::MAX)) as u16;
    app.screen.paper_scroll = app.screen.paper_scroll.min(max);
    frame.render_widget(
        p.scroll((
            usize::from(app.screen.paper_scroll).min(reading_max) as u16,
            0,
        )),
        reading,
    );
    // Inspect the clipped output, excluding the heading when it is in the viewport.
    let heading = u16::from(usize::from(app.screen.paper_scroll).min(reading_max) == 0);
    let content = Rect::new(
        reading.x,
        reading.y + heading,
        reading.width,
        reading.height.saturating_sub(heading),
    );
    app.screen.reading_visible =
        failure.is_none() && app.conversation.board().is_some() && visible_content(frame, content);
    frame.render_widget(
        question.scroll((
            usize::from(app.screen.paper_scroll).min(question_max) as u16,
            0,
        )),
        question_area,
    );
    let input = Block::default()
        .title(if app.add_more {
            "add more"
        } else if app.conversation.focused_question().is_none()
            && app.conversation.board().is_some()
        {
            "anything to add or change?"
        } else {
            "your answer"
        })
        .style(palette.ink);
    app.screen.input_area = input.inner(rows[2]);
    frame.render_widget(input, rows[2]);
    render_input(frame, app, palette);
    // A one-row status keeps its old row; a longer refusal takes both rows of the status area.
    let encoded_bytes = app.encoded_bytes();
    let status = status(app).map(|text| {
        let p = Paragraph::new(text)
            .style(palette.muted)
            .wrap(Wrap { trim: false });
        let lines = (p.line_count(rows[3].width) as u16).clamp(1, STATUS_ROWS);
        (p, lines)
    });
    if let Some(bytes) = encoded_bytes
        .filter(|b| *b >= 28 * 1024 && status.as_ref().is_none_or(|(_, n)| *n < STATUS_ROWS))
    {
        let offset = if app.screen.goal_button.width > 0 {
            14
        } else {
            0
        };
        frame.render_widget(
            Paragraph::new(format!("{bytes} / {REQUEST_LIMIT} bytes")).style(palette.muted),
            Rect::new(
                rows[3].x + offset,
                rows[3].y,
                rows[3].width.saturating_sub(offset),
                1,
            ),
        );
    }
    if let Some((p, lines)) = status {
        frame.render_widget(
            p,
            Rect::new(rows[3].x, rows[3].bottom() - lines, rows[3].width, lines),
        );
    }
}
/// With no question in focus: no goal yet, quiet unnamed Who, readiness, or open intent.
/// Only goal content decides, including submitted words not yet applied; transient
/// states such as voice or unsent text do not.
/// Review preserves every open item; this names the first and counts the rest.
pub(super) fn open_intent(app: &BrainDump) -> Option<String> {
    let g = app.conversation.board()?;
    Some(if g.goal().is_none() {
        "No goal yet.".into()
    } else if goal_view::quiet_who(&g.parts, &app.conversation.unresolved(), &g.decisions) {
        "For: not named.".into()
    } else if let Some(part) = g.parts.missing().next() {
        format!("Still missing: {}.", part.label())
    } else if app.conversation.nothing_open() && app.shaping.ready.is_none() {
        READY_FOR_REVIEW.into()
    } else {
        // Round 4 dogfood: the bare sentence left the operator to open review to learn what.
        // The same items, in the same order, that review lists under Still open.
        let (questions, notes) = app.conversation.review_context();
        let open: Vec<String> = questions
            .into_iter()
            .map(|q| q.text)
            .chain(notes)
            .map(|text| super::board::agent_text(&text))
            .collect();
        // Long items are cut at a word, so the status line keeps its place on small screens.
        let end = |t: &str| {
            // Round 8 and 11 dogfood: "Open for the Tink: Open decision: ..." said its label twice.
            let t = t.trim();
            let t = t.strip_prefix("Open decision: ").unwrap_or(t);
            if t.chars().count() > 90 {
                let cut: String = t.chars().take(90).collect();
                return format!(
                    "{}…",
                    cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head)
                );
            }
            if t.ends_with(['.', '?', '!']) {
                t.to_owned()
            } else {
                format!("{t}.")
            }
        };
        match open.as_slice() {
            [] => "Some parts remain open for the Tink.".into(),
            [one] => format!("Open for the Tink: {}", end(one)),
            [first, rest @ ..] => format!(
                "Open for the Tink: {} {} more in review.",
                end(first),
                rest.len()
            ),
        }
    })
}
pub(super) fn help_text(app: &BrainDump) -> String {
    if app.handoff.receipt().is_some() {
        return "Right now\nYour goal is saved. Next: shape it into a Tink in Shape.\ns open in tend · Esc back to the menu\n\nF1 close".into();
    }
    let open_now;
    let now = if matches!(
        app.notice,
        Notice::Refused(Refusal::DraftTooLong | Refusal::EarlierWordsTooLong)
    ) {
        if matches!(app.notice, Notice::Refused(Refusal::EarlierWordsTooLong)) {
            concat!(
                "Earlier words are too long to send. Nothing was sent; all words stay here. Shortening new words cannot help.\n",
                "Ctrl-A then Ctrl-C copies local words. Tab selects originals; Ctrl-PgUp/PgDn switches them. ",
                "Ctrl-A then Ctrl-C copies each to take elsewhere. Copying starts nothing."
            )
        } else {
            concat!(
                "Nothing was sent; all words stay here.\n",
                "Ctrl-A then Ctrl-C copies the full draft. Deliberately replace it with fewer words, then Enter sends once. ",
                "The model may still refuse."
            )
        }
    } else if app.handoff.saving() {
        "Saving your goal. Wait a moment."
    } else if app
        .handoff
        .review()
        .is_some_and(|review| review.scroll < review.max)
    {
        "Esc closes help; then PgDn reads the rest.\nNothing is saved yet."
    } else if app.handoff.review().is_some() && app.records() {
        "Type confirm, then Enter, to save this goal and its think record.\nEsc goes back without saving."
    } else if app.handoff.review().is_some() {
        "Type confirm, then Enter, to save this goal.\nEsc goes back without saving."
    } else if app.running() {
        "Reading your words. Keep writing if you like.\nEsc cancels."
    } else if app.conversation.sources().is_empty()
        && app.handoff.gardens.wiki.is_some()
        && !app.conversation.has_draft_suggestion()
    {
        "Type, then Enter saves it in your last garden."
    } else if app.conversation.sources().is_empty() {
        "Type, then Enter opens a choice."
    } else if app.shaping.ready.is_some() {
        "A new reading is ready.\nEnter when you want it."
    } else if app
        .conversation
        .scope_pending()
        .is_some_and(|(_, q)| app.conversation.available(q))
    {
        "Answer the question about your added words.\nEnter sends."
    } else if app.conversation.last_failure().is_some() {
        "The reading failed; your words are safe.\nEnter tries again."
    } else if app.add_more {
        "Type a new dump.\nEnter sends it."
    } else if app.conversation.board().is_none()
        && app.conversation.applied() < app.conversation.sources().len()
    {
        "Your words haven't been read yet.\nEnter tries again."
    } else if app.conversation.focused_question().is_none() {
        let composed = app.conversation.board().is_some_and(|g| g.goal().is_some());
        open_now = format!(
            "{}\n{}",
            open_intent(app).unwrap_or_else(|| "No question left.".into()),
            if app.can_review() {
                "1: Review the goal."
            } else if composed && !app.can_save() {
                SAVE_NEEDS_REAL
            } else {
                "You can add words, then Enter sends."
            }
        );
        open_now.as_str()
    } else {
        "Type your answer.\nEnter sends."
    };
    let left = app.host.calls_left().map_or_else(String::new, |left| {
        format!(
            "\n{left}\nOne send may use two {}s: reading and decision review.",
            crate::pi::RESPONSE
        )
    });
    let voice = if app.voice_available() {
        "\nF6 or Ctrl+Alt+Z (⌃⌥Z) speaks; your voice stays on this machine."
    } else {
        ""
    };
    // The numbered actions come first, so even a short panel shows them without scrolling.
    let first = crate::actions::Page::default();
    let page = match &app.screen.overlay {
        Overlay::Help { page, .. } => page,
        _ => &first,
    };
    let rows = page.text(&app.rows());
    let rows = if rows.is_empty() {
        rows
    } else {
        format!("{rows}\n\n")
    };
    format!("Right now\n{rows}{now}{left}{voice}\n\nF1 close")
}
pub(super) fn how_text(app: &BrainDump) -> String {
    if let Some(receipt) = app.handoff.receipt() {
        return format!(
            "How it works\nh or Esc returns to Help · PgUp/PgDn scroll\n\n{}{}\n\nCopy puts the prompt on your clipboard; your terminal may ask permission. Paste it into Claude, Codex or Pi yourself. Nothing starts on its own.",
            receipt.text(),
            app.record_line()
                .map_or(String::new(), |line| format!("\n{line}"))
        );
    }
    let diagnostics = app
        .diagnostics()
        .iter()
        .map(|d| serde_json::to_string(d).expect("decision serializes"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let destination = if app.handoff.gardens.wiki.is_some() {
        " Choose a project garden to finish either save."
    } else {
        ""
    };
    let gardened = app.handoff.gardens.wiki.is_some() && !app.conversation.has_draft_suggestion();
    let before = if gardened {
        "Before sending, Enter or Ctrl-S saves exact words as a thought instead. "
    } else {
        "Before sending, 2 in the choice or Ctrl-S saves exact words as a thought instead. "
    };
    let saving = format!(
        "Only typing confirm saves a goal and its conversation record. It starts no work. {before}\
         After sending, F1's Save my words as a thought saves the original shown on the left, \
         without changing the conversation."
    );
    let enter = if gardened {
        "Before the first send, Enter saves your words as a thought in the garden you saved in last. Then F1 can move it, make it a decision, or clarify it into a goal (a model reads your words)."
    } else {
        "Enter opens a choice before the first send: 1 clarifies into a goal (a model reads your words), 2 saves as a thought (nothing reads them). Esc returns to writing."
    };
    format!(
        "How it works\nh or Esc returns to Help · PgUp/PgDn scroll\n\nSending\n{}\nNothing runs on its own and nothing retries. Ctrl-C cancels a send.\n\nSaving\n{saving}{destination}\n\nAfter saving\nOpen Shape from Tend.\n\nWords\nItalic is my guess at what you meant; upright is exactly what you typed.\n\nKeys\n{enter} After the first send, Enter sends. F1 lists everything else you can do now; press its number. Esc goes back, or leaves and asks first if words would be lost. Ctrl-J or Shift-Enter starts a new line. Ctrl-S keeps a fresh input as a thought; nothing reads it. Tab switches between writing and your original. Shift-arrows or drag select, Ctrl-A selects all, Ctrl-C copies, Ctrl-E extracts a selection to a card. PgUp/PgDn scroll the reading; Ctrl-PgUp/PgDn switch originals. b in help hides the key bar. Ctrl-T switches dark or light. Ctrl-L repaints. Mac F-keys may need fn.{}\n\nLast result\n{}",
        if app.real {
            "Real: your words go to the model you chose and may cost money."
        } else {
            "Practice: replies are simulated and nothing leaves your machine."
        },
        if diagnostics.is_empty() {
            String::new()
        } else {
            format!("\n\n{diagnostics}")
        },
        app.notice()
    )
}
/// Only what's possible right now (C1): key in ink, word muted.
pub(super) fn key_bar_items(app: &BrainDump) -> Vec<(&'static str, &'static str)> {
    if matches!(app.screen.overlay, Overlay::Leave) || app.handoff.saving() {
        vec![]
    } else if app.handoff.receipt().is_some() && app.handoff.gardens.error.is_some() {
        vec![
            ("enter", "retry filing"),
            ("g", "choose another garden"),
            ("esc", "menu"),
        ]
    } else if app.handoff.receipt().is_some() {
        vec![("s", "open in tend"), ("esc", "menu")]
    } else if let Some(review) = app.handoff.review() {
        if review.scroll < review.max {
            return vec![("PgDn", "read to end"), ("esc", "back")];
        }
        let save = if app.handoff.gardens.wiki.is_some() {
            "choose garden"
        } else if app.records() {
            "save goal and record"
        } else {
            "save"
        };
        vec![("type confirm", save), ("esc", "back")]
    } else if matches!(app.screen.overlay, Overlay::Choice) {
        vec![("1/2", "choose"), ("esc", "back")]
    } else if app.voice_active() {
        vec![
            (crate::voice::key_label(std::env::consts::OS), "stop"),
            ("esc", "cancel"),
        ]
    } else {
        let mut items = if app.running() {
            vec![("esc", "cancel")]
        } else if app.conversation.sources().is_empty() && app.handoff.gardens.wiki.is_some() {
            vec![("enter", "save")]
        } else if app.conversation.sources().is_empty() {
            vec![("enter", "choose")]
        } else {
            vec![("enter", "send")]
        };
        if !app.running() {
            items.push((
                if app.screen.shift_enter {
                    "shift+enter"
                } else {
                    "^J"
                },
                "newline",
            ));
        }
        if !app.rows().is_empty() {
            items.push(("F1", "more"));
        }
        if app.voice_available() {
            items.push((crate::voice::key_label(std::env::consts::OS), "speak"));
        }
        if !app.running() {
            items.push(("esc", "menu"));
        }
        items
    }
}
pub(super) fn render_key_bar(frame: &mut Frame, app: &BrainDump, palette: Palette) {
    let area = frame.area();
    if app.screen.overlay.help()
        || (!app.screen.key_bar
            && app.handoff.receipt().is_none()
            && !matches!(app.screen.overlay, Overlay::Choice))
        || area.width < MIN_WIDTH
        || area.height < MIN_HEIGHT
    {
        return;
    }
    let mut items = key_bar_items(app);
    // The new-line hint is the first to go when a narrow bar would cut off Esc; `?` names it.
    let width = |items: &[(&str, &str)]| {
        items
            .iter()
            .map(|(key, label)| key.chars().count() + label.chars().count() + 4)
            .sum::<usize>()
    };
    if width(&items) > area.width.saturating_sub(4) as usize + 3 {
        items.retain(|(_, label)| *label != "newline");
    }
    let mut spans = vec![];
    for (i, (key, label)) in items.into_iter().enumerate() {
        if i > 0 {
            spans.push(ratatui::text::Span::raw("   "));
        }
        spans.push(ratatui::text::Span::styled(key, palette.ink));
        spans.push(ratatui::text::Span::styled(
            format!(" {label}"),
            palette.muted,
        ));
    }
    frame.render_widget(
        Paragraph::new(ratatui::text::Line::from(spans)).style(palette.ink),
        Rect::new(2, area.height - 1, area.width - 4, 1),
    );
}
/// Paints the header and returns the column after its name, where the declaration may start.
pub(super) fn render_header(frame: &mut Frame, app: &BrainDump, palette: Palette) -> u16 {
    let area = frame.area();
    let name = match app.repo().and_then(|repo| repo.root().file_name()) {
        Some(repo) => format!("tinkery · {}", repo.to_string_lossy()),
        None => "tinkery".into(),
    };
    let name = crate::clipped(&name, 30);
    let width = unicode_width::UnicodeWidthStr::width(name.as_str()) as u16;
    frame.render_widget(
        Paragraph::new(name).style(palette.muted),
        Rect::new(2, 1, width, 1).intersection(area),
    );
    crate::render_theme_switch(frame, palette);
    frame.render_widget(
        Paragraph::new("?").style(palette.muted),
        Rect::new(area.width.saturating_sub(3), 1, 1, 1).intersection(area),
    );
    2 + width + 2
}
pub(super) fn render_leave_prompt(frame: &mut Frame, app: &BrainDump, palette: Palette) {
    if !matches!(app.screen.overlay, Overlay::Leave) {
        return;
    }
    let area = frame.area();
    let rect = Rect::new(
        2,
        area.height.saturating_sub(2),
        area.width.saturating_sub(4),
        1,
    )
    .intersection(area);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(ratatui::text::Line::from(vec![
            ratatui::text::Span::styled("! ", palette.rust),
            ratatui::text::Span::styled("Back to menu and lose this draft? y / n", palette.ink),
        ]))
        .style(palette.ink),
        rect,
    );
}

/// Whether `area`'s on-screen cells paint anything; offscreen text never counts.
pub(super) fn visible_content(frame: &mut Frame, area: Rect) -> bool {
    let area = area.intersection(frame.area());
    let buffer = frame.buffer_mut();
    (area.y..area.bottom())
        .any(|y| (area.x..area.right()).any(|x| !buffer[(x, y)].symbol().trim().is_empty()))
}

#[cfg(test)]
mod presentation_viewport_tests {
    use super::*;
    #[test]
    fn blank_scrolled_viewport_does_not_qualify_offscreen_reading_text() {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 4)).unwrap();
        for (scroll, expected) in [(0, true), (1, false), (5, true)] {
            terminal
                .draw(|frame| {
                    let area = frame.area();
                    frame.render_widget(
                        Paragraph::new("TEST first\n\n\n\n\nTEST last").scroll((scroll, 0)),
                        area,
                    );
                    assert_eq!(visible_content(frame, area), expected);
                })
                .unwrap();
        }
    }
}
