//! `tinkery garden`: the project's gardens as JSON, for a surface other than the terminal.
//!
//! Promises: `list` and `read` write nothing. `save` files the exact bytes read from standard
//! input as one thought, through the same writer the terminal uses, so a repeated save keeps the
//! first page and the words are never changed. `move` and `retype` keep a page's words and
//! first-saved stamp byte for byte, and a repeat finishes an interrupted one.
//! Refuses: words that are not UTF-8, empty or over the thought limit, a bad garden name, a folder
//! that is not a checkout of a Git project, moving or turning a goal, a page not listed by that
//! exact name, a garden that does not exist yet, and a target that keeps the words from another save.
//! `read` attaches to each thought with an X or YouTube link its fetched text, if one is kept.
//! `fetch` is the only command that reaches the network, and only for the link in one thought; see
//! [`super::source`]. `fetchers` says which fetchers answer, and sends nothing. `research` sends
//! one thought and the operator's research prompt to Claude Code; see [`super::research`]. `read`
//! attaches to each thought its research, if one is kept or running.

use super::{ProjectWiki, WikiEntry};
use crate::repo::Repo;
use serde_json::{Value, json};
use std::{io::Read, path::Path};

/// The usage line for every `garden` command.
pub const USAGE: &str = concat!(
    "usage: tinkery garden list DIR | tinkery garden read DIR GARDEN | ",
    "tinkery garden save DIR GARDEN < WORDS | tinkery garden move DIR FROM PAGE TO | ",
    "tinkery garden retype DIR GARDEN PAGE decision|thought | ",
    "tinkery garden fetch DIR GARDEN PAGE [--yt-dlp PROGRAM] [--curl PROGRAM] | ",
    "tinkery garden fetchers [--yt-dlp PROGRAM] [--curl PROGRAM] | ",
    "tinkery garden research DIR GARDEN PAGE [--claude PROGRAM]"
);

/// Run one `garden` command. `words` is read only by `save`.
pub fn run(args: &[String], words: &mut dyn Read) -> Result<Value, String> {
    // Fetcher programs may follow `fetch` or `fetchers`; tests pass fakes.
    let mut fetchers = super::source::Fetchers {
        yt_dlp: "yt-dlp".into(),
        curl: "curl".into(),
    };
    let mut claude = "claude".to_owned();
    let mut rest = Vec::new();
    let mut given = args.iter();
    while let Some(arg) = given.next() {
        match arg.as_str() {
            "--yt-dlp" => fetchers.yt_dlp = given.next().ok_or(USAGE)?.clone(),
            "--curl" => fetchers.curl = given.next().ok_or(USAGE)?.clone(),
            "--claude" => claude = given.next().ok_or(USAGE)?.clone(),
            _ => rest.push(arg.clone()),
        }
    }
    let fetching = args.iter().any(|a| a == "--yt-dlp" || a == "--curl");
    let researching = args.iter().any(|a| a == "--claude");
    let first = rest.first().map(String::as_str);
    if fetching && !matches!(first, Some("fetch" | "fetchers"))
        || researching && first != Some("research")
    {
        return Err(USAGE.into());
    }
    let args = rest;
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
            let wiki = wiki(directory)?;
            let dated = wiki.dated(garden)?;
            let pages = dated
                .items
                .into_iter()
                .map(|(saved, entry)| {
                    let page = entry.filename();
                    let saved = saved.map(|at| {
                        format!("{}Z", crate::calendar::utc(std::time::SystemTime::from(at), ':').0)
                    });
                    match entry {
                        WikiEntry::Thought(words) => {
                            let source = super::source::Link::find(&words).map(|link| {
                                // An unreadable text shows as not fetched; the thought still reads.
                                let kept = wiki.source(garden, &link).ok().flatten();
                                json!({"from": link.from, "link": link.url, "kept": kept})
                            });
                            // Unreadable research shows as none; the thought still reads.
                            let research = wiki.research(garden, &page).ok().flatten();
                            json!({"kind": "thought", "page": page, "saved": saved, "words": words, "source": source, "research": research})
                        }
                        WikiEntry::Decision(words) => json!({"kind": "decision", "page": page, "saved": saved, "words": words}),
                        WikiEntry::Goal { session_id, goal } => {
                            json!({"kind": "goal", "page": page, "saved": saved, "goal": goal, "session_id": session_id})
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
        ["move", directory, from, page, to] => {
            wiki(directory)?.move_page(from, page, to)?;
            Ok(json!({"from": from, "to": to, "page": page}))
        }
        [
            "retype",
            directory,
            garden,
            page,
            kind @ ("decision" | "thought"),
        ] => {
            let page = wiki(directory)?.retype(garden, page, *kind == "decision")?;
            Ok(json!({"garden": garden, "page": page, "kind": kind}))
        }
        ["fetch", directory, garden, page] => {
            wiki(directory)?.fetch_source(garden, page, &fetchers)
        }
        ["fetchers"] => Ok(fetchers.ready()),
        ["research", directory, garden, page] => {
            wiki(directory)?.run_research(garden, page, &claude)
        }
        _ => Err(USAGE.into()),
    }
}
