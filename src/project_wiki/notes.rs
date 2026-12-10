//! Notes: what an agent adds to a garden. A note is never one of the operator's pages: it lives in
//! the garden's `notes` folder, so Ask, Think, Shape and Tend, which read only `thinks`, never take
//! it as the operator's words or as a reason for a goal.
//!
//! Promises: a note names who wrote it (never the operator) and what kind it is, and keeps its
//! exact words. The same note added again changes nothing. A note `about` a page names only
//! pages listed in that garden. A note the operator already adopted or dismissed is never added again. Adopting a note is the operator's act: its words are kept as one
//! of the operator's thoughts, through the same writer `save` uses, and the note moves to
//! `notes-adopted`. Dismissing moves it to `notes-dismissed`. Nothing is deleted, so the two
//! folders are the operator's verdicts on what agents added.
//! Refuses: a writer named `operator` or not 1 to 40 lowercase letters, digits or dashes, an
//! unknown kind, words a thought could not hold, an `about` page that is not in the garden, and
//! adopting or dismissing a note that is not open in that garden.

use super::{ProjectWiki, SAVED, WikiEntry, storage, undated};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const NOTE: &str = "# Note\n\n";
const HEADER: &str = "<!-- tinkery-note-v1 ";
const OPEN: &str = "notes";
const ADOPTED: &str = "notes-adopted";
const DISMISSED: &str = "notes-dismissed";
/// What an agent may add: a resource it found, a finding about the pages, a question for the
/// operator, or a goal it guesses the operator's own words point to.
pub(crate) const KINDS: [&str; 4] = ["resource", "finding", "question", "goal-guess"];

/// Who wrote a note, what kind it is and which of the operator's pages it is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct About {
    pub(crate) by: String,
    pub(crate) kind: String,
    pub(crate) about: Vec<String>,
}

/// One note as it is kept: its file name, when it was kept, who wrote it and its exact words.
#[derive(Clone, Debug)]
pub(crate) struct Note {
    pub(crate) page: String,
    pub(crate) saved: Option<time::OffsetDateTime>,
    pub(crate) about: About,
    pub(crate) words: String,
}

impl About {
    fn check(&self) -> Result<(), String> {
        let name = &self.by;
        if name == "operator"
            || name.is_empty()
            || name.len() > 40
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("Name the agent that wrote the note in 1 to 40 lowercase letters, digits or dashes, and never as the operator. Nothing was kept.".into());
        }
        if !KINDS.contains(&self.kind.as_str()) {
            return Err(format!(
                "A note is one of: {}. Nothing was kept.",
                KINDS.join(", ")
            ));
        }
        Ok(())
    }

    /// The note's file name: the same writer, kind, pages and words always give the same name.
    fn filename(&self, words: &str) -> String {
        let key = format!(
            "{}\0{}\0{}\0{words}",
            self.by,
            self.kind,
            self.about.join("\0")
        );
        format!("note-{:x}.md", Sha256::digest(key.as_bytes()))
    }
}

impl ProjectWiki {
    /// Keep a note in `garden`. Answers whether this call created it: the same note again keeps the first.
    pub(crate) fn add_agent_note(
        &self,
        garden: &str,
        about: &About,
        words: &str,
    ) -> Result<(String, bool), String> {
        about.check()?;
        crate::thought::validate_words(words)?;
        let pages = self.existing(garden)?;
        let listed = storage::names(&pages, false).map_err(|e| e.to_string())?;
        if let Some(missing) = about.about.iter().find(|page| !listed.items.contains(page)) {
            return Err(format!(
                "{} is not a page in this garden. Nothing was kept.",
                crate::shown_line(missing)
            ));
        }
        let name = about.filename(words);
        for closed in [ADOPTED, DISMISSED] {
            if self
                .notes_in(garden, closed)?
                .iter()
                .any(|note| note.page == name)
            {
                return Ok((name, false));
            }
        }
        let folder = self
            .folder(garden, OPEN, true)?
            .ok_or("The garden is unavailable.")?;
        let header = serde_json::to_string(about).map_err(|e| e.to_string())?;
        let (stamp, nanos) = crate::calendar::utc(std::time::SystemTime::now(), ':');
        let text =
            format!("{NOTE}{SAVED}{stamp}.{nanos:09}+00:00 -->\n\n{HEADER}{header} -->\n\n{words}");
        let created = storage::publish(&folder, &name, &text)
            .map_err(|e| format!("Cannot keep the note: {e}. Nothing was kept."))?;
        Ok((name, created))
    }

    /// The open notes in `garden`, oldest first. Reading writes nothing; an unreadable note is skipped.
    pub(crate) fn agent_notes(&self, garden: &str) -> Result<Vec<Note>, String> {
        self.notes_in(garden, OPEN)
    }

    /// How many notes the operator adopted and dismissed in `garden`, by writer.
    pub(crate) fn verdicts(&self, garden: &str) -> Result<Vec<(String, usize, usize)>, String> {
        let mut by: Vec<(String, usize, usize)> = Vec::new();
        for (folder, adopted) in [(ADOPTED, true), (DISMISSED, false)] {
            for note in self.notes_in(garden, folder)? {
                let at = match by.iter().position(|(name, ..)| *name == note.about.by) {
                    Some(at) => at,
                    None => {
                        by.push((note.about.by.clone(), 0, 0));
                        by.len() - 1
                    }
                };
                if adopted {
                    by[at].1 += 1
                } else {
                    by[at].2 += 1
                }
            }
        }
        by.sort();
        Ok(by)
    }

    /// The operator adopts an open note: its words become one of their thoughts. Answers that thought's page.
    pub(crate) fn adopt(&self, garden: &str, page: &str) -> Result<String, String> {
        let note = self.open_note(garden, page)?;
        self.file_thought(garden, &note.words)?;
        self.close_note(garden, page, ADOPTED)?;
        Ok(WikiEntry::Thought(note.words).filename())
    }

    /// The operator dismisses an open note. It moves aside and is kept.
    pub(crate) fn dismiss(&self, garden: &str, page: &str) -> Result<(), String> {
        self.open_note(garden, page)?;
        self.close_note(garden, page, DISMISSED)
    }

    fn open_note(&self, garden: &str, page: &str) -> Result<Note, String> {
        self.agent_notes(garden)?
            .into_iter()
            .find(|note| note.page == page)
            .ok_or_else(|| "That note is not open in this garden. Nothing changed.".into())
    }

    fn close_note(&self, garden: &str, page: &str, to: &str) -> Result<(), String> {
        let from = self
            .folder(garden, OPEN, false)?
            .ok_or("The garden is unavailable.")?;
        let target = self
            .folder(garden, to, true)?
            .ok_or("The garden is unavailable.")?;
        storage::rename(&from, page, &target, page)
            .map_err(|e| format!("Cannot move the note: {e}. Nothing changed."))
    }

    fn notes_in(&self, garden: &str, folder: &str) -> Result<Vec<Note>, String> {
        let Some(directory) = self.folder(garden, folder, false)? else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for page in storage::starting(&directory, "note-").map_err(|e| e.to_string())? {
            let Ok(text) = storage::read_page(&directory, &page) else {
                continue;
            };
            let (saved, body) = undated(&text);
            let Some((header, words)) = body
                .strip_prefix(NOTE)
                .and_then(|rest| rest.strip_prefix(HEADER))
                .and_then(|rest| rest.split_once(" -->\n\n"))
            else {
                continue;
            };
            let Ok(about) = serde_json::from_str::<About>(header) else {
                continue;
            };
            // A note whose words or header changed no longer matches its name, and is not shown.
            if about.check().is_err() || about.filename(words) != page {
                continue;
            }
            found.push(Note {
                page,
                saved: saved.and_then(crate::calendar::parse),
                about,
                words: words.to_owned(),
            });
        }
        found.sort_by(|a, b| a.saved.cmp(&b.saved).then(a.page.cmp(&b.page)));
        Ok(found)
    }
}
