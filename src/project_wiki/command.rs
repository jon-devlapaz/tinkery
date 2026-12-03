//! `tinkery garden`: the project's gardens as JSON, for a surface other than the terminal.
//!
//! Promises: `list` and `read` write nothing. `save` files the exact bytes read from standard
//! input as one thought, through the same writer the terminal uses, so a repeated save keeps the
//! first page and the words are never changed.
//! Refuses: words that are not UTF-8, empty or over the thought limit, a bad garden name, and a
//! folder that is not a checkout of a Git project.

use super::{ProjectWiki, WikiEntry};
use crate::repo::Repo;
use serde_json::{Value, json};
use std::{io::Read, path::Path};

/// The usage line for every `garden` command.
pub const USAGE: &str = "usage: tinkery garden list DIR | tinkery garden read DIR GARDEN | tinkery garden save DIR GARDEN < WORDS";

/// Run one `garden` command. `words` is read only by `save`.
pub fn run(args: &[String], words: &mut dyn Read) -> Result<Value, String> {
    let wiki = |directory: &str| {
        let start = Path::new(directory)
            .canonicalize()
            .map_err(|e| format!("Cannot open {directory}: {e}"))?;
        let repo = Repo::enclosing(&start).ok_or("This folder is not inside a Git project.")?;
        ProjectWiki::from_repo(&repo)
    };
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["list", directory] => {
            let wiki = wiki(directory)?;
            let listing = wiki.gardens()?;
            Ok(json!({
                "gardens": listing.items,
                "unreadable": listing.unreadable,
                "last": wiki.last_garden()?,
            }))
        }
        ["read", directory, garden] => {
            let dated = wiki(directory)?.dated(garden)?;
            let pages = dated
                .items
                .into_iter()
                .map(|(saved, entry)| {
                    let saved = saved.map(|at| {
                        format!("{}Z", crate::calendar::utc(std::time::SystemTime::from(at), ':').0)
                    });
                    match entry {
                        WikiEntry::Thought(words) => json!({"kind": "thought", "saved": saved, "words": words}),
                        WikiEntry::Decision(words) => json!({"kind": "decision", "saved": saved, "words": words}),
                        WikiEntry::Goal { session_id, goal } => {
                            json!({"kind": "goal", "saved": saved, "goal": goal, "session_id": session_id})
                        }
                    }
                })
                .collect::<Vec<_>>();
            Ok(json!({"garden": garden, "pages": pages, "unreadable": dated.unreadable}))
        }
        ["save", directory, garden] => {
            let mut bytes = Vec::new();
            // One byte past the thought limit is enough to refuse an oversized thought.
            words
                .take(128 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("Cannot read the words: {e}. Nothing was saved."))?;
            let words = String::from_utf8(bytes)
                .map_err(|_| "The words are not UTF-8 text. Nothing was saved.")?;
            let created = wiki(directory)?.file_thought(garden, &words)?;
            Ok(json!({
                "garden": garden,
                "page": WikiEntry::Thought(words).filename(),
                "created": created,
            }))
        }
        _ => Err(USAGE.into()),
    }
}
