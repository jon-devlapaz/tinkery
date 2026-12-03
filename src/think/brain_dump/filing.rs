//! Filing in a project garden. Choosing a destination never changes the words.
//! Fresh words and a confirmed goal go straight to the garden saved in last; review names it. Until new words arrive, F1 can move
//! that save, change its kind or clarify it; each change replaces only the page it created.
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
    /// The fresh words this visit filed last. New words end it.
    pub(super) last: Option<Last>,
}

/// One fresh save that F1 can still move, reclassify or clarify.
pub(super) struct Last {
    garden: String,
    words: String,
    decision: bool,
    /// Whether that save made the page. A page that already existed is never removed.
    created: bool,
}

impl Last {
    pub(super) fn decision(&self) -> bool {
        self.decision
    }
}

/// What the operator asked to file. Only a confirmed goal can start the ledger save.
pub(super) enum Item {
    FreshThought,
    Original(usize),
    Goal,
    /// Where the goal under review files. Choosing saves nothing.
    GoalDestination,
    /// The last fresh save, to another garden.
    Move,
}

impl Filing {
    /// Propose the garden saved in last for the goal about to be reviewed. Reads, never writes.
    pub(super) fn propose_goal_garden(&mut self) {
        self.goal_garden = self
            .wiki
            .as_ref()
            .and_then(|wiki| wiki.last_garden().ok().flatten());
    }

    /// The garden the reviewed goal files in, once one is known.
    pub(super) fn goal_garden(&self) -> Option<&str> {
        self.goal_garden.as_deref()
    }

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

    /// Save fresh words as a thought in the garden saved in last. With no garden yet, ask for one.
    pub(super) fn save_fresh(&mut self) {
        if self.input.text.is_empty() {
            self.refuse("Write something first. Nothing saved.");
            return;
        }
        let wiki = self
            .handoff
            .gardens
            .wiki
            .as_ref()
            .expect("project filing enabled");
        match wiki.last_garden() {
            Ok(Some(garden)) => {
                let words = self.input.text.clone();
                self.file_words(garden, words, false, false);
            }
            Ok(None) => self.choose_garden(Item::FreshThought),
            Err(reason) => self.refuse(format!(
                "Could not open gardens: {}",
                crate::shown_line(&reason)
            )),
        }
    }

    /// File the last fresh save as the other kind, in the same garden.
    pub(super) fn retype_last(&mut self) {
        let Some(last) = &self.handoff.gardens.last else {
            return;
        };
        let (garden, words, decision) = (last.garden.clone(), last.words.clone(), !last.decision);
        self.file_words(garden, words, decision, true);
    }

    /// Clarify the last fresh save into a goal. Its page stays in the garden.
    pub(super) fn clarify_last(&mut self) {
        let Some(last) = self.handoff.gardens.last.take() else {
            return;
        };
        self.input = Note::new(&last.words);
        self.submit();
    }

    /// File `words`, then, when `replace` is set, remove the page the last save created.
    fn file_words(&mut self, garden: String, words: String, decision: bool, replace: bool) {
        let wiki = self
            .handoff
            .gardens
            .wiki
            .as_ref()
            .expect("project filing enabled");
        let filed = if decision {
            wiki.file_decision(&garden, &words)
        } else {
            wiki.file_thought(&garden, &words)
        };
        let created = match filed {
            Ok(created) => created,
            Err(reason) => {
                self.refuse(format!(
                    "Could not file {} in {}: {}",
                    if decision { "decision" } else { "thought" },
                    crate::shown_line(&garden),
                    crate::shown_line(&reason)
                ));
                return;
            }
        };
        let already = !created;
        let old = if replace {
            self.handoff.gardens.last.take()
        } else {
            None
        };
        // The same page saved again is still the page this visit made.
        let created = created
            || old
                .as_ref()
                .is_some_and(|o| o.created && o.garden == garden && o.decision == decision);
        let kept = old
            .filter(|old| old.created && (old.garden != garden || old.decision != decision))
            .and_then(|old| {
                let entry = if old.decision {
                    crate::project_wiki::WikiEntry::Decision(old.words)
                } else {
                    crate::project_wiki::WikiEntry::Thought(old.words)
                };
                wiki.unfile(&old.garden, &entry)
                    .err()
                    .map(|reason| (old.garden, reason))
            });
        self.input = Note::new("");
        self.shaping.encoded_bytes = None;
        self.handoff.gardens.last = Some(Last {
            garden: garden.clone(),
            words,
            decision,
            created,
        });
        self.notice = Notice::Receipt(layout::Receipt::FiledThought {
            garden: garden.clone(),
            fresh: true,
            decision,
            moved: replace,
            already,
        });
        if let Some((old, reason)) = kept {
            self.refuse(format!(
                "Saved in {}. The page in {} stayed: {}",
                crate::shown_line(&garden),
                crate::shown_line(&old),
                crate::shown_line(&reason)
            ));
        }
    }

    /// List available destinations without filing anything.
    pub(super) fn choose_garden(&mut self, item: Item) {
        if matches!(item, Item::FreshThought) && self.input.text.is_empty() {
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
            Item::GoalDestination => {
                self.handoff.gardens.goal_garden = Some(name);
                return;
            }
            Item::FreshThought => {
                let words = self.input.text.clone();
                self.file_words(name, words, false, false);
                return;
            }
            Item::Move => {
                let Some(last) = &self.handoff.gardens.last else {
                    return;
                };
                let (words, decision) = (last.words.clone(), last.decision);
                self.file_words(name, words, decision, true);
                return;
            }
            Item::Original(index) => &self.conversation.sources()[index].text,
        };
        let wiki = self
            .handoff
            .gardens
            .wiki
            .as_ref()
            .expect("project filing enabled");
        match wiki.file_thought(&name, words) {
            Ok(created) => {
                self.notice = Notice::Receipt(layout::Receipt::FiledThought {
                    garden: name,
                    fresh: false,
                    decision: false,
                    moved: false,
                    already: !created,
                });
            }
            Err(reason) => self.refuse(format!(
                "Could not file thought in {}: {}",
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
