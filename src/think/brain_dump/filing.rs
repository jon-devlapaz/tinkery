//! Explicit filing in a project garden. Choosing a destination never changes the words.
//! A failed wiki write can reuse the saved goal's ledger receipt during this visit.
//! Leaving preserves the ledger and Think record. Its pending garden destination expires.

use super::*;
use crate::project_wiki::ProjectWiki;
use crate::think::garden_picker::{GardenPicker, Pick};

/// The active garden choice and its receipt for this Think visit.
#[derive(Default)]
pub(super) struct Filing {
    pub(super) wiki: Option<ProjectWiki>,
    pub(super) picker: Option<(GardenPicker, Item)>,
    goal_garden: Option<String>,
    pub(super) error: Option<String>,
}

/// What the operator asked to file. Only a confirmed goal can start the ledger save.
pub(super) enum Item {
    FreshThought,
    /// The fresh words, filed as a decision. Only a project garden can hold one.
    FreshDecision,
    Original(usize),
    Goal,
}

impl Filing {
    /// Report the destination or why filing in it failed.
    pub(super) fn goal_notice(&self) -> Option<String> {
        let garden = crate::shown_line(self.goal_garden.as_ref()?);
        Some(match &self.error {
            Some(reason) => format!(
                "Goal saved. Filing in {garden} failed: {}",
                crate::shown_line(reason)
            ),
            None => format!("Filed in {garden}."),
        })
    }
}

impl BrainDump {
    /// Use the wiki resolved for this launch, or retain the existing private save route.
    pub(crate) fn with_project_wiki(mut self, wiki: Option<ProjectWiki>) -> Self {
        self.handoff.gardens.wiki = wiki;
        self
    }

    /// List available destinations without filing anything.
    pub(super) fn choose_garden(&mut self, item: Item) {
        if matches!(item, Item::FreshThought | Item::FreshDecision) && self.input.text.is_empty() {
            self.screen.show(Overlay::None);
            self.refuse("Write something first. Nothing saved.");
            return;
        }
        let wiki = self
            .handoff
            .gardens
            .wiki
            .as_ref()
            .expect("project filing enabled");
        self.screen.show(Overlay::None);
        match wiki.gardens() {
            Ok(list) => {
                self.handoff.gardens.picker =
                    Some((GardenPicker::new(list.items, list.unreadable), item))
            }
            Err(reason) => self.refuse(format!(
                "Could not open gardens: {}",
                crate::shown_line(&reason)
            )),
        }
    }

    /// Commit the pending item only after a destination is chosen.
    pub(super) fn garden_key(&mut self, key: KeyEvent) {
        let Some((picker, _)) = self.handoff.gardens.picker.as_mut() else {
            return;
        };
        let name = match picker.key(key) {
            Pick::Stay => return,
            Pick::Cancel => {
                self.handoff.gardens.picker = None;
                return;
            }
            Pick::Chosen(name) => name,
        };
        let (_, item) = self
            .handoff
            .gardens
            .picker
            .take()
            .expect("active garden picker");
        let words = match item {
            Item::Goal => {
                self.handoff.gardens.goal_garden = Some(name);
                if self.handoff.receipt().is_some() {
                    self.file_saved_goal();
                } else {
                    self.start_goal_save();
                }
                return;
            }
            Item::FreshThought | Item::FreshDecision => &self.input.text,
            Item::Original(index) => &self.conversation.sources()[index].text,
        };
        let wiki = self
            .handoff
            .gardens
            .wiki
            .as_ref()
            .expect("project filing enabled");
        let decision = matches!(item, Item::FreshDecision);
        let filed = if decision {
            wiki.file_decision(&name, words)
        } else {
            wiki.file_thought(&name, words)
        };
        match filed {
            Ok(()) => {
                let fresh = matches!(item, Item::FreshThought | Item::FreshDecision);
                if fresh {
                    self.input = Note::new("");
                    self.shaping.encoded_bytes = None;
                }
                self.notice = Notice::Receipt(layout::Receipt::FiledThought {
                    garden: name,
                    fresh,
                    decision,
                });
            }
            Err(reason) => self.refuse(format!(
                "Could not file {} in {}: {}",
                if decision { "decision" } else { "thought" },
                crate::shown_line(&name),
                crate::shown_line(&reason)
            )),
        }
    }

    /// File the saved ledger identity. Retrying this step never calls the goal confirmer.
    pub(super) fn file_saved_goal(&mut self) {
        let (Some(wiki), Some(name), Some(receipt)) = (
            &self.handoff.gardens.wiki,
            &self.handoff.gardens.goal_garden,
            self.handoff.receipt(),
        ) else {
            return;
        };
        let originals = self
            .conversation
            .sources()
            .iter()
            .map(|source| source.text.clone())
            .collect::<Vec<_>>();
        let readings = self.conversation.reading_context().presented_texts();
        self.handoff.gardens.error = wiki
            .file_goal(name, &receipt.session, &receipt.goal, &originals, &readings)
            .err();
    }
}
