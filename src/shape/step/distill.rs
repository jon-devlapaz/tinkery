//! Distilled Shape: a short prompt, and code that owns every word Tinkery already holds.
//!
//! Promises: the model sees about 300 words and cites goal lines by id; Tinkery writes the
//! operator's goal lines, the pre-mortem risk words, the schema and every prose field, then
//! hands the result to the same decoder, gates, ledger and confirmation as today's Shape.
//! Refuses: a reply that is not one JSON object, and a check that names no goal line.
//! Never runs a check.

use crate::seed_me::ledger;
use serde_json::{Value, json};

/// The distilled step's instructions.
pub(super) const PROMPT: &str = include_str!("distill_prompt.txt");

/// Each goal line the checks must cover, with its id and the statement a check keeps.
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

/// The model's small reply as today's full reply, for [`super::decode`]. `pre_mortem` is the
/// settled pre-mortem answer exactly as typed; its clauses go, word for word, on the check the
/// model marked, or out of scope when none was marked.
pub(super) fn translate(
    reply: &str,
    goal: &str,
    pre_mortem: Option<&str>,
    folder: &std::path::Path,
) -> Result<String, String> {
    // 2026-12-08 live runs: every check on two Node repositories left out the install step, so a
    // command failed with "Cannot find package" once its test existed. The lockfile says which.
    let install = [
        ("package-lock.json", "npm ci"),
        ("pnpm-lock.yaml", "pnpm install --frozen-lockfile"),
        ("yarn.lock", "yarn install --frozen-lockfile"),
    ]
    .into_iter()
    .find(|(lock, _)| folder.join(lock).is_file())
    .map(|(_, install)| install);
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
    let found: Vec<Value> = value["found"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| match f.as_str() {
            Some(fact) => (fact.trim().to_owned(), String::new()),
            None => (text(f, "fact"), text(f, "where")),
        })
        .filter(|(fact, _)| !fact.is_empty())
        .enumerate()
        .map(|(n, (fact, place))| {
            let place = Some(place).filter(|w| !w.is_empty()).unwrap_or("the repository".into());
            json!({"id": format!("distill-{}", n + 1), "claim": {"type": "observation", "scope": place},
                   "checked": place, "observed": fact})
        })
        .collect();
    let question = text(&value, "question");
    if !question.is_empty() {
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
        let suggestion = Some(text(&value, "suggestion")).filter(|s| !s.is_empty());
        let mut ask = json!({"next": "question", "id": format!("ask-{slug}"), "label": why, "gate": why,
                             "question": question, "suggestion": suggestion,
                             "supported_by": found.iter().map(|f| f["id"].clone()).collect::<Vec<_>>(), "found": found,
                             "options": value.get("options").filter(|o| o.as_array().is_some_and(|o| o.len() == 2)),
                             "against": Some(text(&value, "against")).filter(|a| !a.is_empty())});
        // Today's decoder reads a missing field as absent, but null as a wrong type.
        ask.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        return Ok(ask.to_string());
    }
    let ids = lines(goal);
    let mut checks = vec![];
    let mut marked = None;
    for c in value["checks"].as_array().into_iter().flatten() {
        let covers = text(c, "covers");
        let Some((_, statement)) = ids.iter().find(|(id, _)| *id == covers) else {
            return Err(format!(
                "Check covers \"{covers}\", which is not a goal line id; use one of {}.",
                ids.iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        let (mut cmd, proves, adds) = (text(c, "cmd"), text(c, "proves"), text(c, "adds_test"));
        if let Some(install) =
            install.filter(|_| !cmd.is_empty() && !cmd.contains(" install") && !cmd.contains(" ci"))
        {
            cmd = format!("{install} && {cmd}");
        }
        let source =
            format!("confirmed goal line {covers}; command proposed by Shape's investigation");
        let mut check = match (text(c, "kind").as_str(), cmd.is_empty(), adds.is_empty()) {
            ("judge", _, _) | (_, true, _) => json!({"statement": statement, "kind": "judge",
                "source": "confirmed goal line ".to_owned() + &covers, "how_to_judge": proves}),
            (_, false, false) => {
                json!({"statement": statement, "kind": "provisional", "source": source,
                "cmd": cmd, "expect": proves, "cwd": ".",
                "missing": format!("{adds} does not exist yet; the builder adds it so that {proves}")})
            }
            _ => json!({"statement": statement, "kind": "cmd", "source": source, "cmd": cmd,
                "expect": proves, "cwd": "."}),
        };
        check["failure_case"] = text(c, "failure_case").into();
        if marked.is_none() && c["catches_risk"].as_bool() == Some(true) {
            marked = Some(checks.len());
        }
        checks.push(check);
    }
    let clauses = pre_mortem
        .map(crate::goal::clause_texts)
        .unwrap_or_default();
    let mut risks = vec![];
    match marked {
        Some(at) if !clauses.is_empty() => checks[at]["risks"] = clauses.into(),
        _ => {
            for clause in clauses {
                risks.push(json!({"risk": clause,
                    "out_of_scope": "No check in this Tink was marked as catching it; the builder must add one or the operator must accept the gap."}));
            }
        }
    }
    let summary = &value["summary"];
    let field = |key: &str, fallback: &str| {
        Some(text(summary, key))
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback.into())
    };
    let outcome = goal.lines().next().unwrap_or_default().trim();
    let why = goal
        .lines()
        .find_map(|l| l.strip_prefix("Why:"))
        .map(str::trim)
        .unwrap_or(outcome);
    let bounds: Vec<&str> = goal.lines().filter(|l| l.starts_with("Must")).collect();
    let unknowns = field("unknowns", "None found.");
    let facts: Vec<String> = found
        .iter()
        .map(|f| format!("- {} ({})", text(f, "observed"), text(f, "checked")))
        .collect();
    let summary_lines = [
        outcome.to_owned(),
        format!("Builds: {}", field("builds", outcome)),
        format!(
            "Does not build: {}",
            field("not_built", "anything the goal does not state")
        ),
        format!(
            "First slice: {}",
            field("first_slice", "the first check's test")
        ),
        format!("Unknowns: {unknowns}"),
    ]
    .join("\n");
    let confirming = json!({
        "You are confirming": summary_lines,
        "Problem statement": why,
        "Proposed outcome": field("builds", outcome),
        "Affected users and systems": field("affects", "The repository this Tink reads."),
        "Constraints and boundaries": if bounds.is_empty() { "The confirmed goal states no Must or Must not lines.".to_owned() } else { bounds.join("\n") },
        "Knowledge map": if facts.is_empty() { "Nothing was recorded from the repository.".to_owned() } else { facts.join("\n") },
        "Suggested first slice": field("first_slice", "Add the first check's test, then make it pass."),
        "Risks and verification": format!("Each check names the case that must make it fail.\nWhere we did not look: {unknowns}"),
        "Open questions and deferrals": unknowns,
        "Owners and next steps": "The operator confirms this Tink. The builder adds each named test and makes every check pass.",
        "Downstream handoff": "Approve starts the build from this Tink and its locked checks.",
    });
    Ok(json!({
        "next": "seed", "readings": [], "risks": risks, "found": found, "checks": checks,
        "assumed": value["assumed"].as_array().into_iter().flatten().filter_map(|a| {
            let (said, why) = match a.as_str() {
                Some(said) => (said.trim().to_owned(), String::new()),
                None => (text(a, "text"), text(a, "why")),
            };
            let why = Some(why).filter(|w| !w.is_empty()).unwrap_or("A routine choice: the goal and answers leave the work about the same either way.".into());
            (!said.is_empty()).then(|| json!({"text": said, "why": why}))
        }).take(5).collect::<Vec<_>>(),
        "confirming": confirming,
        "review": {"contradictions": [], "decided": ["The confirmed goal and the operator's settled answers."], "done": []},
    })
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const GOAL: &str = "I clean leftovers.\nWhy: they pile up.\nDone when: clean says how many it removed.\nMust not: touch other folders.";

    #[test]
    fn checks_keep_the_operators_lines_and_the_pre_mortem_words() {
        let reply = r#"{"found":[{"fact":"tests run with node --test","where":"package.json:3"}],
            "checks":[{"covers":"D1","kind":"cmd","cmd":"node --test a.test.ts","adds_test":"a.test.ts","proves":"the count is shown","failure_case":"no count","catches_risk":true},
                      {"covers":"N1","kind":"cmd","cmd":"node --test b.test.ts","adds_test":"b.test.ts","proves":"others stay","failure_case":"a decoy is deleted"}],
            "assumed":["a default"],"summary":{"builds":"a clean command"}}"#;
        let words = translate(
            reply,
            GOAL,
            Some("It deletes the wrong folder."),
            Path::new("/nonexistent"),
        );
        let full: Value = serde_json::from_str(&words.unwrap()).unwrap();
        assert_eq!(
            full["checks"][0]["statement"],
            "clean says how many it removed."
        );
        assert_eq!(
            full["checks"][1]["statement"],
            "Must not: touch other folders."
        );
        assert_eq!(full["checks"][0]["kind"], "provisional");
        assert_eq!(full["checks"][0]["risks"][0], "It deletes the wrong folder");
        assert_eq!(full["assumed"][0]["text"], "a default");
        let summary = full["confirming"]["You are confirming"].as_str().unwrap();
        assert_eq!(summary.lines().count(), 5);
    }

    #[test]
    fn a_check_that_names_no_goal_line_is_refused() {
        let reply =
            r#"{"checks":[{"covers":"D9","kind":"judge","proves":"look","failure_case":"x"}]}"#;
        let refusal = translate(reply, GOAL, None, Path::new("/nonexistent")).unwrap_err();
        assert!(refusal.contains("not a goal line id"));
    }

    #[test]
    fn a_lockfile_adds_its_install_step() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join("package-lock.json"), "{}").unwrap();
        let reply = r#"{"checks":[{"covers":"D1","kind":"cmd","cmd":"node --test a.test.ts","adds_test":"a.test.ts","proves":"p","failure_case":"f"},
            {"covers":"N1","kind":"judge","proves":"look","failure_case":"f"}]}"#;
        let full: Value =
            serde_json::from_str(&translate(reply, GOAL, None, repo.path()).unwrap()).unwrap();
        assert_eq!(full["checks"][0]["cmd"], "npm ci && node --test a.test.ts");
    }
}
