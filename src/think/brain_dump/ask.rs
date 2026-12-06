//! Ask this garden: one model request over a garden's thoughts, answered with no goal or one
//! goal guess and the exact thoughts that point to it.
//!
//! Promises: at most one request, and nothing is written. Every quote returned is an exact,
//! non-blank span of a thought in that garden, on the page it names.
//! Refuses: a garden with no thoughts (nothing is sent), a launch allowance already spent, a reply
//! that is not one JSON object with a `goal`, a goal that is not text or has no quote, and any quote that is not an exact span of the thought
//! on the page it names. A refused reply shows nothing of what the model said.

use crate::project_wiki::{ProjectWiki, WikiEntry};
use serde_json::{Value, json};

const PROMPT: &str = include_str!("prompts/garden_ask.txt");

/// Ask `host` once about `garden`'s thoughts; the answer as JSON, `goal` null or a guess.
pub(crate) fn run(
    wiki: &ProjectWiki,
    garden: &str,
    host: &super::ModelHost,
) -> Result<Value, String> {
    let thoughts = wiki
        .entries(garden)?
        .items
        .into_iter()
        .filter_map(|entry| match &entry {
            WikiEntry::Thought(words) => Some((entry.filename(), words.clone())),
            _ => None,
        })
        .collect::<Vec<_>>();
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
