//! `tinkery garden`: the project's gardens as JSON, for a surface other than the terminal.
//!
//! Promises: `list` and `read` write nothing. `save` files the exact bytes read from standard
//! input as one thought, through the same writer the terminal uses, so a repeated save keeps the
//! first page and the words are never changed. `move` and `retype` keep a page's words and
//! first-saved stamp byte for byte, and a repeat finishes an interrupted one.
//! Refuses: words that are not UTF-8, empty or over the thought limit, a bad garden name, a folder
//! that is not a checkout of a Git project, moving or turning a goal, a page not listed by that
//! exact name, a garden that does not exist yet, and a target that keeps the words from another save.
//! `forget` and `restore` move a thought or decision to and from its garden's `forgotten` folder, and
//! `forget-garden` moves a whole garden into `tink-wiki/forgotten`: none of them deletes anything.
//! `add` keeps the exact bytes read from standard input as an addendum beside a thought or decision,
//! which never changes the page; `read` lists each page's addenda, oldest first.
//! `read` attaches to each thought with an X or YouTube link its fetched text, if one is kept.
//! `fetch` is the only command that reaches the network, and only for the link in one thought; see
//! [`super::source`]. `fetchers` says which fetchers answer, and sends nothing. `research` sends
//! one thought and the operator's research prompt to Claude Code; see [`super::research`]. `read`
//! attaches to each thought its research, if one is kept or running. `summarize` sends one thought
//! and the text fetched from its link to Claude Code with no tools, and `read` attaches the summary
//! the same way. `related` sends a garden's pages only to an embedding model on this Mac's loopback
//! address and answers which are close in meaning; see [`super::related`]. It writes nothing.
//! `note` keeps the exact bytes read from standard input as a note an agent adds, named by its
//! writer and kind, in the garden's `notes` folder; see [`super::notes`]. `read` lists open notes
//! apart from the pages, and how many the operator adopted and dismissed by each writer. `adopt`
//! keeps a note's words as the operator's thought, and `dismiss` moves a note aside.
//! In a project that opts in, each command that writes to the garden then commits what changed
//! under `tink-wiki`, and only that, and starts a push it does not wait for; see
//! [`ProjectWiki::commit`]. A commit that fails leaves the change on disk and names why in
//! `commit_failed`.

use super::{ProjectWiki, WikiEntry};
use crate::repo::Repo;
use serde_json::{Value, json};
use std::{io::Read, path::Path};

/// The usage line for every `garden` command.
pub const USAGE: &str = concat!(
    "usage: tinkery garden list DIR | tinkery garden read DIR GARDEN | ",
    "tinkery garden save DIR GARDEN < WORDS | tinkery garden move DIR FROM PAGE TO | ",
    "tinkery garden retype DIR GARDEN PAGE decision|thought | ",
    "tinkery garden add DIR GARDEN PAGE < WORDS | tinkery garden forget DIR GARDEN PAGE | ",
    "tinkery garden restore DIR GARDEN PAGE | tinkery garden forget-garden DIR GARDEN | ",
    "tinkery garden fetch DIR GARDEN PAGE [--yt-dlp PROGRAM] [--curl PROGRAM] | ",
    "tinkery garden fetchers [--yt-dlp PROGRAM] [--curl PROGRAM] | ",
    "tinkery garden research DIR GARDEN PAGE [--claude PROGRAM] | ",
    "tinkery garden summarize DIR GARDEN PAGE [--claude PROGRAM] | ",
    "tinkery garden related DIR GARDEN [--ollama URL] [--curl PROGRAM] | ",
    "tinkery garden note DIR GARDEN --by AGENT --kind resource|finding|question|goal-guess [--about PAGE]... < WORDS | ",
    "tinkery garden adopt DIR GARDEN NOTE | tinkery garden dismiss DIR GARDEN NOTE"
);

/// Run one `garden` command. `words` is read only by `save` and `add`.
pub fn run(args: &[String], words: &mut dyn Read) -> Result<Value, String> {
    // Fetcher programs may follow `fetch` or `fetchers`; tests pass fakes.
    let mut fetchers = super::source::Fetchers {
        yt_dlp: "yt-dlp".into(),
        curl: "curl".into(),
    };
    let mut claude = "claude".to_owned();
    let mut ollama = super::related::OLLAMA.to_owned();
    let mut note = super::About {
        by: String::new(),
        kind: String::new(),
        about: Vec::new(),
    };
    let mut rest = Vec::new();
    let mut given = args.iter();
    while let Some(arg) = given.next() {
        match arg.as_str() {
            "--yt-dlp" => fetchers.yt_dlp = given.next().ok_or(USAGE)?.clone(),
            "--curl" => fetchers.curl = given.next().ok_or(USAGE)?.clone(),
            "--claude" => claude = given.next().ok_or(USAGE)?.clone(),
            "--ollama" => ollama = given.next().ok_or(USAGE)?.clone(),
            "--by" => note.by = given.next().ok_or(USAGE)?.clone(),
            "--kind" => note.kind = given.next().ok_or(USAGE)?.clone(),
            "--about" => note.about.push(given.next().ok_or(USAGE)?.clone()),
            _ => rest.push(arg.clone()),
        }
    }
    let fetching = args.iter().any(|a| a == "--yt-dlp");
    let curling = args.iter().any(|a| a == "--curl");
    let local = args.iter().any(|a| a == "--ollama");
    let researching = args.iter().any(|a| a == "--claude");
    let first = rest.first().map(String::as_str);
    if fetching && !matches!(first, Some("fetch" | "fetchers"))
        || curling && !matches!(first, Some("fetch" | "fetchers" | "related"))
        || local && first != Some("related")
        || researching && !matches!(first, Some("research" | "summarize"))
        || (first == Some("note"))
            != (args.iter().any(|a| a == "--by") && args.iter().any(|a| a == "--kind"))
        || first != Some("note") && args.iter().any(|a| a == "--about")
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
    let asked: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = answer(&asked, words, &wiki, &fetchers, &claude, &ollama, &note)?;
    // Each command that writes to the garden commits it, so the checkout is left clean.
    let why = match asked.as_slice() {
        ["save", _, garden] => format!("Gardens: keep a thought in {garden}"),
        ["move", _, from, page, to] => format!("Gardens: move {page} from {from} to {to}"),
        ["retype", _, garden, page, kind] => format!("Gardens: {page} in {garden} is a {kind}"),
        ["add", _, garden, page] => format!("Gardens: an addendum to {page} in {garden}"),
        ["forget", _, garden, page] => format!("Gardens: forget {page} in {garden}"),
        ["restore", _, garden, page] => format!("Gardens: restore {page} in {garden}"),
        ["forget-garden", _, garden] => format!("Gardens: forget the garden {garden}"),
        ["fetch", _, garden, page] => format!("Gardens: fetched text for {page} in {garden}"),
        ["research", _, garden, page] => format!("Gardens: research on {page} in {garden}"),
        ["summarize", _, garden, page] => format!("Gardens: a summary of {page} in {garden}"),
        ["note", _, garden] => {
            format!("Gardens: a {} note from {} in {garden}", note.kind, note.by)
        }
        ["adopt", _, garden, page] => format!("Gardens: adopt {page} in {garden}"),
        ["dismiss", _, garden, page] => format!("Gardens: dismiss {page} in {garden}"),
        _ => return Ok(answer),
    };
    let mut answer = answer;
    if let (Some(failed), Some(fields)) = (wiki(asked[1])?.commit(&why), answer.as_object_mut()) {
        fields.insert("commit_failed".into(), json!(failed));
    }
    Ok(answer)
}

/// Answer one parsed `garden` command.
fn answer(
    asked: &[&str],
    words: &mut dyn Read,
    wiki: &dyn Fn(&str) -> Result<ProjectWiki, String>,
    fetchers: &super::source::Fetchers,
    claude: &str,
    ollama: &str,
    note: &super::About,
) -> Result<Value, String> {
    match asked {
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
            let stamp = |at: time::OffsetDateTime| {
                format!(
                    "{}Z",
                    crate::calendar::utc(std::time::SystemTime::from(at), ':').0
                )
            };
            let pages = dated
                .items
                .into_iter()
                .map(|(saved, entry)| {
                    let page = entry.filename();
                    let saved = saved.map(stamp);
                    // Unreadable addenda show as none; the page still reads.
                    let addenda: Vec<Value> = wiki
                        .addenda(garden, &page)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(at, words)| json!({"saved": at.map(stamp), "words": words}))
                        .collect();
                    match entry {
                        WikiEntry::Thought(words) => {
                            let source = super::source::Link::find(&words).map(|link| {
                                // An unreadable text shows as not fetched; the thought still reads.
                                let kept = wiki.source(garden, &link).ok().flatten();
                                json!({"from": link.from, "link": link.url, "kept": kept})
                            });
                            // Unreadable research shows as none; the thought still reads.
                            let research = wiki.research(super::Job::Research, garden, &page).ok().flatten();
                            let summary = wiki.research(super::Job::Summary, garden, &page).ok().flatten();
                            json!({"kind": "thought", "page": page, "saved": saved, "words": words, "source": source, "research": research, "summary": summary, "addenda": addenda})
                        }
                        WikiEntry::Decision(words) => json!({"kind": "decision", "page": page, "saved": saved, "words": words, "addenda": addenda}),
                        WikiEntry::Goal { session_id, goal } => {
                            json!({"kind": "goal", "page": page, "saved": saved, "goal": goal, "session_id": session_id})
                        }
                    }
                })
                .collect::<Vec<_>>();
            let notes: Vec<Value> = wiki
                .agent_notes(garden)?
                .into_iter()
                .map(|n| json!({"page": n.page, "saved": n.saved.map(stamp), "by": n.about.by, "kind": n.about.kind, "about": n.about.about, "words": n.words}))
                .collect();
            let verdicts: Vec<Value> = wiki
                .verdicts(garden)?
                .into_iter()
                .map(|(by, adopted, dismissed)| json!({"by": by, "adopted": adopted, "dismissed": dismissed}))
                .collect();
            Ok(
                json!({"garden": garden, "pages": pages, "unreadable": dated.unreadable, "notes": notes, "verdicts": verdicts}),
            )
        }
        ["save", directory, garden] => {
            let words = read_words(words)?;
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
        ["add", directory, garden, page] => {
            let words = read_words(words)?;
            wiki(directory)?.add_note(garden, page, &words)?;
            Ok(json!({"garden": garden, "page": page}))
        }
        ["forget", directory, garden, page] => {
            wiki(directory)?.forget(garden, page)?;
            Ok(json!({"garden": garden, "page": page}))
        }
        ["restore", directory, garden, page] => {
            wiki(directory)?.restore(garden, page)?;
            Ok(json!({"garden": garden, "page": page}))
        }
        ["forget-garden", directory, garden] => {
            let kept = wiki(directory)?.forget_garden(garden)?;
            Ok(json!({"garden": garden, "kept_as": kept}))
        }
        ["fetch", directory, garden, page] => wiki(directory)?.fetch_source(garden, page, fetchers),
        ["fetchers"] => Ok(fetchers.ready()),
        ["research", directory, garden, page] => {
            wiki(directory)?.run_research(super::Job::Research, garden, page, claude)
        }
        ["related", directory, garden] => wiki(directory)?.related(garden, &fetchers.curl, ollama),
        ["summarize", directory, garden, page] => {
            wiki(directory)?.run_research(super::Job::Summary, garden, page, claude)
        }
        ["note", directory, garden] => {
            let words = read_words(words)?;
            let (page, created) = wiki(directory)?.add_agent_note(garden, note, &words)?;
            Ok(json!({"garden": garden, "page": page, "created": created}))
        }
        ["adopt", directory, garden, page] => {
            let thought = wiki(directory)?.adopt(garden, page)?;
            Ok(json!({"garden": garden, "note": page, "page": thought}))
        }
        ["dismiss", directory, garden, page] => {
            wiki(directory)?.dismiss(garden, page)?;
            Ok(json!({"garden": garden, "note": page}))
        }
        _ => Err(USAGE.into()),
    }
}

/// The exact words on standard input. One byte past the thought limit is enough to refuse.
fn read_words(words: &mut dyn Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    words
        .take(128 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read the words: {e}. Nothing was saved."))?;
    String::from_utf8(bytes).map_err(|_| "The words are not UTF-8 text. Nothing was saved.".into())
}
