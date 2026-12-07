//! Ask this garden: one model request over a garden's thoughts, answered with no goal or one
//! goal guess and the exact thoughts that point to it.
//!
//! Promises: at most one request, and nothing is written to the garden. Every quote returned is
//! an exact, non-blank span of a thought in that garden, on the page it names. A mark on a shown
//! goal ("still" or "not") is one appended line in the Think records' `asks.jsonl`, and only when
//! its goal and quotes pass the same check against the garden as it is now.
//! Refuses: a garden with no thoughts (nothing is sent), a launch allowance already spent, a reply
//! that is not one JSON object with a `goal`, a goal that is not text or has no quote, and any quote that is not an exact span of the thought
//! on the page it names. A refused reply shows nothing of what the model said. A mark that is not
//! still or not, or whose goal or quotes fail the check, keeps nothing.

use crate::project_wiki::{ProjectWiki, WikiEntry};
use serde_json::{Value, json};
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::Path};

const PROMPT: &str = include_str!("prompts/garden_ask.txt");

/// Ask `host` once about `garden`'s thoughts; the answer as JSON, `goal` null or a guess.
pub(crate) fn run(
    wiki: &ProjectWiki,
    garden: &str,
    host: &super::ModelHost,
) -> Result<Value, String> {
    let thoughts = thoughts(wiki, garden)?;
    if thoughts.is_empty() {
        return Err("This garden has no thoughts to ask about. Nothing was sent.".into());
    }
    let input = json!({
        "kind": "garden-ask",
        "thoughts": thoughts.iter().map(|(page, words)| json!({"page": page, "words": words})).collect::<Vec<_>>(),
    });
    let raw = host.ask_once(input.to_string().into_bytes(), PROMPT.into())?;
    let mut answer = check(&super::reading::read(&raw, &mut Vec::new())?, &thoughts)?;
    answer["garden"] = json!(garden);
    answer["model"] = json!(host.model());
    Ok(answer)
}

/// Keep `mark` ("still" or "not") on a goal shown for `garden`: `shown` is the answer's JSON.
/// Appends one line to `records/asks.jsonl` and returns it.
pub(crate) fn mark(
    wiki: &ProjectWiki,
    project: &Path,
    garden: &str,
    mark: &str,
    shown: &str,
    records: &Path,
) -> Result<Value, String> {
    if mark != "still" && mark != "not" {
        return Err("A mark is still or not. Nothing was kept.".into());
    }
    let shown: Value = serde_json::from_str(shown)
        .map_err(|_| "The marked answer is not JSON. Nothing was kept.".to_owned())?;
    let checked = check(&shown, &thoughts(wiki, garden)?)
        .map_err(|why| why.replace("Nothing is shown.", "Nothing was kept."))?;
    if checked["goal"].is_null() {
        return Err("Only a goal can be marked. Nothing was kept.".into());
    }
    let now = time::OffsetDateTime::now_utc();
    let at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    let line = json!({
        "at": at,
        "project": project,
        "garden": garden,
        "mark": mark,
        "goal": checked["goal"],
        "quotes": checked["quotes"],
        "model": shown.get("model").and_then(Value::as_str),
    });
    let cannot = |e: std::io::Error| {
        format!(
            "Cannot keep the mark in {}: {e}. Nothing was kept.",
            records.display()
        )
    };
    std::fs::create_dir_all(records).map_err(cannot)?;
    crate::regular_file::open(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600),
        libc::O_NOFOLLOW,
        &records.join("asks.jsonl"),
        "asks.jsonl is not a regular file",
    )
    .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()))
    .map_err(cannot)?;
    Ok(line)
}

/// The garden's thought pages, as (page, words).
fn thoughts(wiki: &ProjectWiki, garden: &str) -> Result<Vec<(String, String)>, String> {
    Ok(wiki
        .entries(garden)?
        .items
        .into_iter()
        .filter_map(|entry| match &entry {
            WikiEntry::Thought(words) => Some((entry.filename(), words.clone())),
            _ => None,
        })
        .collect())
}

fn check(reply: &Value, thoughts: &[(String, String)]) -> Result<Value, String> {
    let goal = match reply.get("goal") {
        None => {
            return Err("The reply did not say whether a goal is here. Nothing is shown.".into());
        }
        Some(Value::Null) => return Ok(json!({"goal": null})),
        Some(Value::String(goal)) if !goal.trim().is_empty() => goal.trim(),
        Some(_) => return Err("The reply's goal is not text. Nothing is shown.".into()),
    };
    let refused =
        "The reply quoted words that are not in this garden's thoughts exactly. Nothing is shown.";
    let quotes = reply
        .get("quotes")
        .and_then(Value::as_array)
        .filter(|quotes| !quotes.is_empty())
        .ok_or("The reply named a goal without quoting your thoughts. Nothing is shown.")?
        .iter()
        .map(|quote| {
            let page = quote.get("page").and_then(Value::as_str).ok_or(refused)?;
            let text = quote.get("text").and_then(Value::as_str).ok_or(refused)?;
            thoughts
                .iter()
                .any(|(name, words)| {
                    name == page && !text.trim().is_empty() && words.contains(text)
                })
                .then(|| json!({"page": page, "text": text}))
                .ok_or(refused)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"goal": goal, "quotes": quotes}))
}
