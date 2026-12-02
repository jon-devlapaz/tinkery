//! Think's F1 list: every action allowed right now besides F2 sending, in plain words. Picking
//! a row closes help and runs exactly that action, with the same refusals it always had. Nothing
//! here sends words or saves a goal: reviewing still needs a typed `confirm`.
use super::*;
use crate::actions::Row;

/// An action F1 can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Review,
    UseSuggestion,
    Skip,
    UndoSkip,
    NewDump,
    SaveWords,
    Originals,
    Why,
    Cards,
    Copy,
    Model,
    /// Move the last fresh save to another garden.
    Move,
    /// File the last fresh save as the other kind.
    Retype,
    /// Clarify the last fresh save into a goal.
    Clarify,
}

impl BrainDump {
    /// The actions allowed now, most likely first. Empty while saving, reviewing, after saving,
    /// while asking whether to leave, or during a voice take.
    pub(super) fn rows(&self) -> Vec<Row<Act>> {
        if matches!(self.screen.overlay, Overlay::Leave)
            || self.handoff.started()
            || self.voice_active()
        {
            return vec![];
        }
        let mut rows = vec![];
        if let Some(last) = &self.handoff.gardens.last
            && self.input.text.is_empty()
            && self.conversation.sources().is_empty()
            && !self.running()
            && !self.below_minimum()
        {
            rows.push(Row::new("Move it to another garden", Act::Move));
            rows.push(Row::new(
                if last.decision() {
                    "Make it a thought"
                } else {
                    "Make it a decision"
                },
                Act::Retype,
            ));
            rows.push(Row::new("Clarify it into a goal", Act::Clarify));
        }
        let board = self.conversation.board();
        if self.can_review() {
            rows.push(Row::new("Review the goal", Act::Review));
        }
        if self.can_use_suggestion() {
            rows.push(Row::new("Use the suggested answer", Act::UseSuggestion));
        }
        if board.is_some() && self.conversation.focused_question().is_some() {
            rows.push(Row::new("Skip this question", Act::Skip));
        }
        if !self.conversation.skipped().is_empty() {
            rows.push(Row::new("Bring back the skipped question", Act::UndoSkip));
        }
        if !self.conversation.sources().is_empty() {
            rows.push(Row::new(
                if self.add_more {
                    "Answer the question instead"
                } else {
                    "Add a dump to this conversation"
                },
                Act::NewDump,
            ));
            rows.push(Row::new("Show your originals", Act::Originals));
            rows.push(Row::new("Why: attempts and checks", Act::Why));
            if !self.conversation.fragments().is_empty() {
                rows.push(Row::new(
                    if self.screen.show_extractions {
                        "Hide the extracted cards"
                    } else {
                        "Show the extracted cards"
                    },
                    Act::Cards,
                ));
            }
            if board.is_some() {
                rows.push(Row::new("Copy the reading", Act::Copy));
            }
            if !self.running() && !self.below_minimum() && self.exit == Exit::Stay {
                rows.push(Row::new("Save my words as a thought", Act::SaveWords));
            }
        }
        if self.host.calls_left().is_some() {
            rows.push(Row::new("Model and responses", Act::Model));
        }
        rows
    }

    /// Close help, then run `act`.
    pub(super) fn run(&mut self, act: Act) {
        self.screen.show(Overlay::None);
        match act {
            Act::Review => self.review_goal(),
            Act::UseSuggestion => self.use_suggestion(),
            Act::Skip => self.skip_question(),
            Act::UndoSkip => self.undo_skip(),
            Act::NewDump => self.new_dump(),
            Act::SaveWords if self.handoff.gardens.wiki.is_some() => {
                self.choose_garden(filing::Item::Original(self.screen.source_view));
            }
            Act::SaveWords => {
                let words = &self.conversation.sources()[self.screen.source_view].text;
                match self.write_thought(words) {
                    Ok(saved @ (crate::thought::Saved::New | crate::thought::Saved::Duplicate)) => {
                        self.notice = Notice::Receipt(layout::Receipt::OriginalThought {
                            duplicate: matches!(saved, crate::thought::Saved::Duplicate),
                        });
                    }
                    Ok(crate::thought::Saved::Uncertain(reason)) | Err(reason) => {
                        self.refuse(reason);
                    }
                }
            }
            Act::Originals => self.screen.show(Overlay::Originals),
            Act::Why => {
                self.screen.show(Overlay::Why);
                self.screen.paper_scroll = 0;
            }
            Act::Cards => self.toggle_cards(),
            Act::Copy => self.copy_board(),
            Act::Model => self.screen.model = true,
            Act::Move => self.choose_garden(filing::Item::Move),
            Act::Retype => self.retype_last(),
            Act::Clarify => self.clarify_last(),
        }
    }
}
