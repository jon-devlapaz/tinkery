//! Dream over a garden: one model request reads the operator's thoughts and the open notes, and
//! proposes notes: findings, questions and goal guesses. Each kept note is written by `dream` in
//! the garden's notes, never as one of the operator's pages; see [`crate::project_wiki`].
//!
//! Promises: at most one request, and at most five notes kept. A note is kept only when every
//! quote it gives is an exact, non-blank span of one of the operator's thoughts on the page it
//! names; a note that fails is dropped and counted, and the others are still kept. The same note
//! again changes nothing. Pages are never changed.
//! Refuses: a garden with no thoughts (nothing is sent), a launch allowance already spent, and a
//! reply that is not one JSON object with a `notes` list.

use crate::project_wiki::{About, ProjectWiki, WikiEntry};
use serde_json::{Value, json};

const PROMPT: &str = include_str!("prompts/garden_dream.txt");
const KINDS: [&str; 3] = ["finding", "question", "goal-guess"];

/// Dream once over `garden` with `host`. Answers the notes kept and how many were dropped.
pub(crate) fn run(
    wiki: &ProjectWiki,
    garden: &str,
    host: &super::ModelHost,
) -> Result<Value, String> {
    let thoughts: Vec<(String, String)> = wiki
        .entries(garden)?
        .items
        .into_iter()
        .filter_map(|entry| match &entry {
            WikiEntry::Thought(words) => Some((entry.filename(), words.clone())),
            _ => None,
        })
        .collect();
    if thoughts.is_empty() {
        return Err("This garden has no thoughts to dream about. Nothing was sent.".into());
    }
    let open = wiki.agent_notes(garden)?;
    let input = json!({
        "kind": "garden-dream",
        "thoughts": thoughts.iter().map(|(page, words)| json!({"page": page, "words": words})).collect::<Vec<_>>(),
        "notes": open.iter().map(|n| json!({"by": n.about.by, "kind": n.about.kind, "words": n.words})).collect::<Vec<_>>(),
    });
    let raw = host.ask_once(input.to_string().into_bytes(), PROMPT.into())?;
    let reply = super::reading::read(&raw, &mut Vec::new())?;
    let proposed = reply
        .get("notes")
        .and_then(Value::as_array)
        .ok_or("The reply gave no notes list. Nothing was kept.")?;
    let mut kept = Vec::new();
    let mut dropped = 0;
    for note in proposed.iter().take(5) {
        let Some((about, words)) = grounded(note, &thoughts) else {
            dropped += 1;
            continue;
        };
        let (page, created) = wiki.add_agent_note(garden, &about, &words)?;
        if created {
            kept.push(json!({"page": page, "kind": about.kind, "words": words}));
        }
    }
    dropped += proposed.len().saturating_sub(5);
    if !kept.is_empty()
        && let Some(failed) = wiki.commit(&format!("Gardens: dream notes in {garden}"))
    {
        return Ok(
            json!({"garden": garden, "kept": kept, "dropped": dropped, "model": host.model(), "commit_failed": failed}),
        );
    }
    Ok(json!({"garden": garden, "kept": kept, "dropped": dropped, "model": host.model()}))
}

/// The note to keep, or none when its kind is unknown, its words are blank, or a quote is not an
/// exact span of the operator's thought on the page it names. Quotes follow the words.
fn grounded(note: &Value, thoughts: &[(String, String)]) -> Option<(About, String)> {
    let kind = note.get("kind")?.as_str().filter(|k| KINDS.contains(k))?;
    let words = note
        .get("words")?
        .as_str()
        .map(str::trim)
        .filter(|w| !w.is_empty())?;
    let quotes = note.get("quotes")?.as_array().filter(|q| !q.is_empty())?;
    let mut pages: Vec<String> = Vec::new();
    let mut text = words.to_owned();
    for quote in quotes {
        let page = quote.get("page")?.as_str()?;
        let said = quote
            .get("text")?
            .as_str()
            .filter(|t| !t.trim().is_empty())?;
        thoughts
            .iter()
            .find(|(name, words)| name == page && words.contains(said))?;
        if !pages.iter().any(|p| p == page) {
            pages.push(page.to_owned());
        }
        text.push_str(&format!("\n\n> {said}\n— {page}"));
    }
    Some((
        About {
            by: "dream".into(),
            kind: kind.into(),
            about: pages,
        },
        text,
    ))
}
