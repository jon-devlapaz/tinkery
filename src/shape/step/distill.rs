//! Distilled Shape: a short prompt, and a Tink that is a spec a builder agent acts on.
//!
//! Promises: the model sees about 300 words. A question goes through today's decoder and ledger.
//! A finished reply becomes `tink.md`: the operator's goal, answers and goal lines word for word,
//! then the model's findings, plan and open questions. Refuses a reply that is not one JSON
//! object, and a spec with no plan. Writes no checks, and never runs anything.

use crate::seed_me::ledger;
use serde_json::{Value, json};

/// The distilled step's instructions.
pub(super) const PROMPT: &str = include_str!("distill_prompt.txt");

/// The spec's file in the session folder.
pub(crate) const SPEC: &str = "tink.md";
/// The operator's confirmation of one spec's bytes.
pub(crate) const CONFIRMED: &str = "tink-confirmation.json";

/// Each goal line with its id: D for Done when, M for Must, N for Must not.
pub(super) fn lines(goal: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for (n, line) in ledger::goal_criteria(goal).into_iter().enumerate() {
        out.push((format!("D{}", n + 1), line.to_owned()));
    }
    for (n, item) in ledger::goal_items(goal, "Must:").into_iter().enumerate() {
        out.push((format!("M{}", n + 1), format!("Must: {item}")));
    }
    for (n, item) in ledger::goal_items(goal, "Must not:")
        .into_iter()
        .enumerate()
    {
        out.push((format!("N{}", n + 1), format!("Must not: {item}")));
    }
    out
}

/// What the model's reply asks for next.
pub(super) enum Reply {
    /// Today's question reply, for [`super::decode`].
    Question(String),
    /// The finished spec's text.
    Spec(String),
}

/// Read the model's small reply. `answers` are the operator's settled answers, each a label and
/// the words exactly as typed.
pub(super) fn read(reply: &str, goal: &str, answers: &[(String, String)]) -> Result<Reply, String> {
    let start = reply
        .find('{')
        .ok_or("The reply contains no JSON object.")?;
    let end = reply.rfind('}').map_or(reply.len(), |i| i + 1);
    let value: Value = serde_json::from_str(&reply[start..end])
        .map_err(|e| format!("The reply is not one JSON object: {e}."))?;
    let text = |v: &Value, key: &str| {
        v[key]
            .as_str()
            .map(str::trim)
            .unwrap_or_default()
            .to_owned()
    };
    let found: Vec<(String, String)> = value["found"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| match f.as_str() {
            Some(fact) => (fact.trim().to_owned(), String::new()),
            None => (text(f, "fact"), text(f, "where")),
        })
        .filter(|(fact, _)| !fact.is_empty())
        .collect();
    let question = text(&value, "question");
    if !question.is_empty() {
        let records: Vec<Value> = found
            .iter()
            .enumerate()
            .map(|(n, (fact, place))| {
                let place = Some(place.clone()).filter(|w| !w.is_empty()).unwrap_or("the repository".into());
                json!({"id": format!("distill-{}", n + 1), "claim": {"type": "observation", "scope": place},
                       "checked": place, "observed": fact})
            })
            .collect();
        let slug: String = question
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .take(4)
            .collect::<Vec<_>>()
            .join("-")
            .to_lowercase();
        let why = Some(text(&value, "why"))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| question.clone());
        let mut ask = json!({"next": "question", "id": format!("ask-{slug}"), "label": why, "gate": why,
            "question": question, "suggestion": Some(text(&value, "suggestion")).filter(|s| !s.is_empty()),
            "supported_by": records.iter().map(|f| f["id"].clone()).collect::<Vec<_>>(), "found": records,
            "options": value.get("options").filter(|o| o.as_array().is_some_and(|o| o.len() == 2)),
            "against": Some(text(&value, "against")).filter(|a| !a.is_empty())});
        // Today's decoder reads a missing field as absent, but null as a wrong type.
        ask.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        return Ok(Reply::Question(ask.to_string()));
    }
    let plan = text(&value, "plan");
    if plan.is_empty() {
        return Err("A finished reply needs a plan: where to work and in what order.".into());
    }
    let ids = lines(goal);
    let listed = |prefix: char| {
        ids.iter()
            .filter(|(id, _)| id.starts_with(prefix))
            .map(|(_, line)| format!("- {line}\n"))
            .collect::<String>()
    };
    let title = goal
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Tink");
    let mut spec = format!("# Tink: {title}\n\n## Goal\n\n{}\n", goal.trim_end());
    let settled: String = answers
        .iter()
        .filter(|(_, words)| !words.trim().eq_ignore_ascii_case("skip"))
        .map(|(label, words)| format!("- {label}: {}\n", words.trim()))
        .collect();
    if !settled.is_empty() {
        spec += &format!("\n## The operator's answers\n\n{settled}");
    }
    if !found.is_empty() {
        spec += "\n## What Shape found\n\n";
        for (fact, place) in &found {
            spec += &if place.is_empty() {
                format!("- {fact}\n")
            } else {
                format!("- {fact} ({place})\n")
            };
        }
    }
    spec += &format!("\n## Plan\n\n{plan}\n");
    let done = listed('D');
    let how = text(&value, "done_how");
    if !done.is_empty() || !how.is_empty() {
        spec += &format!("\n## Done when\n\n{done}");
        if !how.is_empty() {
            spec += &format!("\nHow to tell: {how}\n");
        }
    }
    let limits = listed('M') + &listed('N');
    if !limits.is_empty() {
        spec += &format!("\n## Limits\n\n{limits}");
    }
    let assumed: String = value["assumed"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| match a.as_str() {
            Some(said) => said.trim().to_owned(),
            None => match text(a, "why") {
                why if why.is_empty() => text(a, "text"),
                why => format!("{} ({why})", text(a, "text")),
            },
        })
        .filter(|a| !a.is_empty())
        .map(|a| format!("- {a}\n"))
        .collect();
    if !assumed.is_empty() {
        spec += &format!("\n## Defaults Shape chose\n\n{assumed}");
    }
    let open = text(&value, "open");
    if !open.is_empty() {
        spec += &format!("\n## Open questions\n\n{open}\n");
    }
    Ok(Reply::Spec(spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOAL: &str = "I clean leftovers.\nWhy: they pile up.\nDone when: clean says how many it removed.\nMust not: touch other folders.";

    #[test]
    fn a_spec_keeps_the_operators_words_and_adds_the_plan() {
        let reply = r#"{"found":[{"fact":"folders are made here","where":"artifacts.ts:7"}],
            "plan":"Add clean() to artifacts.ts, then wire /skim clean.","done_how":"run it on two old folders",
            "assumed":["a default"],"open":""}"#;
        let answers = [
            (
                "Probe: pre-mortem".to_owned(),
                "It deletes the wrong folder.".to_owned(),
            ),
            ("Probe: real sample".to_owned(), "skip".to_owned()),
        ];
        let Reply::Spec(spec) = read(reply, GOAL, &answers).unwrap() else {
            panic!("no spec")
        };
        assert!(spec.contains(&format!("## Goal\n\n{GOAL}\n")), "{spec}");
        assert!(
            spec.contains("- Probe: pre-mortem: It deletes the wrong folder.\n"),
            "{spec}"
        );
        assert!(!spec.contains("skip"), "{spec}");
        assert!(
            spec.contains("- clean says how many it removed.\n"),
            "{spec}"
        );
        assert!(
            spec.contains("- Must not: touch other folders.\n"),
            "{spec}"
        );
        assert!(
            spec.contains("- folders are made here (artifacts.ts:7)\n"),
            "{spec}"
        );
    }

    #[test]
    fn a_finished_reply_without_a_plan_is_refused() {
        let Err(refusal) = read(r#"{"found":[],"plan":" "}"#, GOAL, &[]) else {
            panic!("a spec with no plan was accepted")
        };
        assert!(refusal.contains("needs a plan"));
    }
}
