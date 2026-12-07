//! Ask this garden: one model request over a garden's thoughts, answered with no goal or one
//! goal guess and the exact thoughts that point to it.
//!
//! Promises: at most one request, and nothing is written to the garden. Every quote returned is
//! an exact, non-blank span of a thought in that garden, on the page it names. A mark on a shown
//! goal ("still", "not", "wrong", or "aim" with the aim picked) is one appended line in the Think records' `asks.jsonl`, and only when
//! its goal and quotes pass the same check against the garden as it is now.
//! Aim higher is one more request on a goal Ask showed, checked again first: up to three higher
//! aims, each kept only with a "shows it worked" check. The shown goal and its quotes never change.
//!
//! The last kept answer for a garden is read back from those lines with no request, and shown
//! only while its quotes still pass the check.
//!
//! Refuses: a garden with no thoughts (nothing is sent), a launch allowance already spent, a reply
//! that is not one JSON object with a `goal`, a goal that is not text or has no quote, and any quote that is not an exact span of the thought
//! on the page it names. A refused reply shows nothing of what the model said. A mark that is not
//! still, not, wrong or aim (an aim mark must name what was picked), or whose goal or quotes fail the check, keeps nothing.

use crate::project_wiki::{ProjectWiki, WikiEntry};
use serde_json::{Value, json};
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::Path};

const PROMPT: &str = include_str!("prompts/garden_ask.txt");
const AIM: &str = include_str!("prompts/aim_higher.txt");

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

/// Aim higher on a goal shown for `garden` (`shown` is the answer's JSON): one request, answered
/// with up to three rungs, each with a check. A rung without one is dropped; none left is no rung.
pub(crate) fn aim(
    wiki: &ProjectWiki,
    garden: &str,
    shown: &str,
    host: &super::ModelHost,
) -> Result<Value, String> {
    let shown: Value = serde_json::from_str(shown)
        .map_err(|_| "The goal to aim higher is not JSON. Nothing was sent.".to_owned())?;
    let checked = check(&shown, &thoughts(wiki, garden)?)
        .map_err(|why| why.replace("Nothing is shown.", "Nothing was sent."))?;
    if checked["goal"].is_null() {
        return Err("Only a goal can aim higher. Nothing was sent.".into());
    }
    let input = json!({
        "kind": "aim-higher",
        "goal": checked["goal"],
        "quotes": checked["quotes"].as_array().into_iter().flatten().map(|q| q["text"].clone()).collect::<Vec<_>>(),
    });
    let raw = host.ask_once(input.to_string().into_bytes(), AIM.into())?;
    let reply = super::reading::read(&raw, &mut Vec::new())?;
    let rungs = reply
        .get("rungs")
        .and_then(Value::as_array)
        .ok_or("The reply gave no rungs. Nothing is shown.")?;
    let text = |rung: &Value, key: &str| {
        rung.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let kept = rungs
        .iter()
        .take(3)
        .enumerate()
        .filter_map(|(i, rung)| {
            Some(json!({"rung": i + 1, "aim": text(rung, "aim")?, "check": text(rung, "check")?}))
        })
        .collect::<Vec<_>>();
    Ok(json!({"garden": garden, "goal": checked["goal"], "rungs": kept, "model": host.model()}))
}

/// Keep `mark` on a goal shown for `garden`: "still", "not" or "wrong", or "aim" with the `picked`
/// text (the goal itself or a rung) and, if given, its `check`. `shown` is the answer's JSON. Appends one line to
/// `records/asks.jsonl` and returns it.
pub(crate) fn mark(
    wiki: &ProjectWiki,
    project: &Path,
    garden: &str,
    mark: &str,
    shown: &str,
    records: &Path,
) -> Result<Value, String> {
    if !["still", "not", "wrong", "aim"].contains(&mark) {
        return Err("A mark is still, not, wrong or aim. Nothing was kept.".into());
    }
    let shown: Value = serde_json::from_str(shown)
        .map_err(|_| "The marked answer is not JSON. Nothing was kept.".to_owned())?;
    let checked = check(&shown, &thoughts(wiki, garden)?)
        .map_err(|why| why.replace("Nothing is shown.", "Nothing was kept."))?;
    if checked["goal"].is_null() {
        return Err("Only a goal can be marked. Nothing was kept.".into());
    }
    let picked = match shown.get("picked").and_then(Value::as_str).map(str::trim) {
        _ if mark != "aim" => None,
        Some(picked) if !picked.is_empty() && picked.len() <= 2000 => Some(picked),
        _ => return Err("An aim mark names the aim picked. Nothing was kept.".into()),
    };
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
    let mut line = json!({
        "at": at,
        "project": project,
        "garden": garden,
        "mark": mark,
        "goal": checked["goal"],
        "quotes": checked["quotes"],
        "model": shown.get("model").and_then(Value::as_str),
    });
    if let Some(picked) = picked {
        line["picked"] = json!(picked);
        let check = shown.get("check").and_then(Value::as_str).map(str::trim);
        if let Some(check) = check.filter(|c| !c.is_empty() && c.len() <= 2000) {
            line["check"] = json!(check);
        }
    }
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

/// The last answer kept for `garden` in `project`: its goal, quotes and mark ("still", "not" or
/// "wrong"), and the aim picked on it since, if any. `{"goal": null}` when none is kept, or when its
/// quotes are no longer exact spans of the garden's thoughts. Sends nothing and writes nothing.
pub(crate) fn last(
    wiki: &ProjectWiki,
    project: &Path,
    garden: &str,
    records: &Path,
) -> Result<Value, String> {
    let path = records.join("asks.jsonl");
    let bytes = match crate::regular_file::read_bounded(
        &path,
        16 * 1024 * 1024,
        "asks.jsonl is not a regular file",
    ) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({"goal": null})),
        read => read
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?
            .bytes
            .ok_or("The kept marks are too large to read.")?,
    };
    let project = json!(project);
    let mut kept: Option<Value> = None;
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if line["project"] != project || line["garden"] != garden {
            continue;
        }
        match line["mark"].as_str() {
            Some("still" | "not" | "wrong") => {
                kept = Some(
                    json!({"goal": line["goal"], "quotes": line["quotes"], "mark": line["mark"], "model": line["model"], "pick": null}),
                );
            }
            Some("aim") => {
                if let Some(kept) = kept
                    .as_mut()
                    .filter(|k| k["mark"] == "still" && k["goal"] == line["goal"])
                {
                    kept["pick"] = json!({"aim": line["picked"], "check": line["check"]});
                }
            }
            _ => {}
        }
    }
    let Some(kept) = kept else {
        return Ok(json!({"goal": null}));
    };
    if check(&kept, &thoughts(wiki, garden)?).is_err() {
        return Ok(json!({"goal": null}));
    }
    Ok(kept)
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
