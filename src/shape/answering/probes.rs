//! The fixed probes Shape puts to the operator itself, without a model call, before any seed:
//! a real sample of the input, then the pre-mortem. A "no sample" answer adds one more fixed
//! question, who needs this, since then nobody has observed the need (#952). Then each decision
//! the operator left open in Think is asked as it was offered, so no draft picks its answer. Each is asked once,
//! never displaces a current question, and is answered only in the operator's words; refuses a
//! stale version. Once every probe was asked, and before the first model call, Shape records the
//! open and merged PRs that reference the issues the goal names as a finding (#1054): facts only,
//! read with the operator's `gh` login, never a block, so no probe answer is shaped by them. A
//! goal that names no issue gets no search.

use super::{Refusal, nodes, publish, read};
use crate::{github, seed_me::ledger};
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::AtomicBool};

/// The finding's ledger id.
const RELATED: &str = "related-prs";

/// The ledger id prefix of a decision Think left open, numbered from 1 in Think's order.
const THINK_OPEN: &str = "think-open-";

/// The decisions Think's confirmed goal left open, as its saved answer/question context lists
/// them. A goal saved without that context leaves none.
fn think_open(state: &Value) -> Vec<Value> {
    nodes(state)
        .iter()
        .filter(|n| n["id"] == "goal")
        .flat_map(|n| n["evidence"].as_array().cloned().unwrap_or_default())
        .filter(|e| {
            e["checked"]
                .as_str()
                .is_some_and(|c| c.starts_with("Tinkery answer/question context"))
        })
        .filter_map(|e| serde_json::from_str::<Value>(e["observed"].as_str()?).ok())
        .flat_map(|c| c["decisions"].as_array().cloned().unwrap_or_default())
        .filter(|d| d["text"].as_str().is_some_and(|t| !t.trim().is_empty()))
        .collect()
}

/// The probe the interview requires the operator to answer before the seed: its ledger id and wording.
pub const PROBE: (&str, &str) = (
    ledger::PRE_MORTEM,
    "Imagine this shipped and turned out wrong. What is the most likely reason?",
);

/// The probe that asks for real input before any seed, so checks are drafted against what the
/// work will meet, not only invented fixtures (#740): its ledger id and wording.
pub const SAMPLE: (&str, &str) = (
    ledger::REAL_SAMPLE,
    "Paste one real example of what this will work on, or say where one lives. If there is none, type no sample and say why.",
);

/// The decision Shape records after a "no sample" answer, so a seed never treats an unobserved need
/// as a fact (#952): its ledger id and wording.
pub const UNOBSERVED: (&str, &str) = (
    ledger::UNOBSERVED_NEED,
    "You gave no sample, so nothing shows that anyone needs this. Who asked for it? If nobody did, say why to build it anyway.",
);

/// With no current question, put the first probe never asked to the operator, from `expected`:
/// the real sample, the unobserved need after a "no sample" answer, then the pre-mortem. Each must
/// be answered in the operator's words before any seed. The pre-mortem says so plainly when
/// findings were already shown, since the answer is then not independent of them. Returns the new
/// version, or `None` when all were asked or a question is current.
pub fn probe(session: &Path, expected: u64) -> Result<Option<u64>, Refusal> {
    let mut ledger = read(session)?;
    if ledger.version != expected {
        return Err(Refusal::Stale);
    }
    if !ledger.state["current_question"].is_null() {
        return Ok(None);
    }
    let asked = |id: &str| nodes(&ledger.state).iter().any(|n| n["id"] == id);
    let (node, reason) = if !asked(SAMPLE.0) {
        let (id, question) = SAMPLE;
        let node = json!({
            "id": id, "kind": "decision", "status": "unresolved", "prerequisites": [],
            "evidence": [], "owner": "User",
            "gate": "A real example to check against, or your word that there is none",
            "label": "Probe: real sample", "question": question, "choices": null,
        });
        (node, "Shape asks the operator for a real sample.")
    } else if !asked(UNOBSERVED.0)
        && nodes(&ledger.state).iter().any(|n| {
            n["id"] == SAMPLE.0
                && n["answer"]
                    .as_str()
                    .is_some_and(|a| a.to_lowercase().contains("no sample"))
        })
    {
        let (id, question) = UNOBSERVED;
        let node = json!({
            "id": id, "kind": "decision", "status": "unresolved", "prerequisites": [],
            "evidence": [], "owner": "User",
            "gate": "Who needs this, or your choice to build it with no observed need",
            "label": "Unobserved need", "question": question, "choices": null,
        });
        (
            node,
            "Shape asks the operator who needs this, since no sample was given.",
        )
    } else if !asked(PROBE.0) {
        let (id, question) = PROBE;
        // Round 3 dogfood: an agent launch's attribution receipt on the sample answer marked
        // every pre-mortem NOT independent, though no finding had been shown.
        let shown = ledger
            .findings()
            .iter()
            .any(|f| !super::ATTRIBUTION.contains(&f["checked"].as_str().unwrap_or_default()));
        let question = if !shown {
            question.to_owned()
        } else {
            format!("{question}\nNOT independent: asked after findings were shown.")
        };
        let node = json!({
            "id": id, "kind": "decision", "status": "unresolved", "prerequisites": [],
            "evidence": [], "owner": "User", "gate": "Your own answer to the pre-mortem, or skip it",
            "label": "Probe: pre-mortem", "question": question, "choices": null,
        });
        (node, "Shape puts the pre-mortem probe to the operator.")
    } else if let Some((n, open)) = think_open(&ledger.state)
        .into_iter()
        .enumerate()
        .find(|(n, _)| !asked(&format!("{THINK_OPEN}{}", n + 1)))
    {
        // Round 5 dogfood: Think's open decision reached Shape only as context, and the draft
        // picked one of its answers without asking.
        let text = open["text"].as_str().unwrap_or_default();
        let answers: Vec<&str> = open["answers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let question = open["question"]
            .as_str()
            .filter(|q| !q.trim().is_empty())
            .unwrap_or(text);
        let node = json!({
            "id": format!("{THINK_OPEN}{}", n + 1), "kind": "decision", "status": "unresolved",
            "prerequisites": [], "evidence": [], "owner": "User",
            "gate": format!("Your choice on what you left open in Think: {text}"),
            "label": "Left open in Think",
            "question": format!("{question}\nAnswers Think offered: {}", answers.join(" / ")),
            "choices": null,
        });
        (
            node,
            "Shape asks a decision the operator left open in Think.",
        )
    } else {
        return Ok(None);
    };
    let id = node["id"].clone();
    ledger.state["nodes"]
        .as_array_mut()
        .ok_or_else(|| Refusal::Refused("The session has no decisions list.".into()))?
        .push(node);
    ledger.state["current_question"] = id;
    publish(session, expected, reason, &ledger.state).map(Some)
}

/// Once every probe was asked, record the PRs that reference the issues the goal names, at most
/// once, and return the version to draft against. Returns `expected` unchanged when the goal names
/// no issue or the finding exists. A cancelled read is recorded as unknown. Refuses a stale version.
pub fn related(
    session: &Path,
    expected: u64,
    folder: &Path,
    cancelled: &AtomicBool,
) -> Result<u64, Refusal> {
    let mut ledger = read(session)?;
    if ledger.version != expected {
        return Err(Refusal::Stale);
    }
    if nodes(&ledger.state).iter().any(|n| n["id"] == RELATED) {
        return Ok(expected);
    }
    let Some(fact) = finding(
        ledger.state["goal"].as_str().unwrap_or(""),
        folder,
        cancelled,
    ) else {
        return Ok(expected);
    };
    ledger.state["nodes"]
        .as_array_mut()
        .ok_or_else(|| Refusal::Refused("The session has no decisions list.".into()))?
        .push(fact);
    publish(
        session,
        expected,
        "Shape records the PRs that reference the goal's issues.",
        &ledger.state,
    )
}

/// The finding for the issues `goal` names, as `#N` or a GitHub issue URL, at most three; `None`
/// when it names none. A failed read is recorded as failed, never as "no PRs". PR titles are other
/// people's text, so each is quoted as data.
fn finding(goal: &str, folder: &Path, cancelled: &AtomicBool) -> Option<Value> {
    let issue = regex::Regex::new(
        r"(?:https://github\.com/([A-Za-z0-9-]+/[A-Za-z0-9_.-]+)/issues/|(?:^|[\s(])#)([1-9][0-9]{0,6})\b",
    )
    .expect("issue pattern");
    let mut named: Vec<(String, u64)> = issue
        .captures_iter(goal)
        .map(|c| {
            let repo = c.get(1).map_or("{owner}/{repo}", |m| m.as_str());
            (repo.to_owned(), c[2].parse().expect("digits"))
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    named.retain(|issue| seen.insert(issue.clone()));
    named.truncate(3);
    if named.is_empty() {
        return None;
    }
    let lines: Vec<String> = named
        .iter()
        .map(|(repo, number)| {
            let issue = if repo.starts_with('{') {
                format!("#{number}")
            } else {
                format!("{repo}#{number}")
            };
            match github::referencing(folder, repo, *number, cancelled) {
                Err(()) => {
                    format!("{issue}: gh could not read its pull requests, so they are unknown.")
                }
                Ok(prs) if prs.is_empty() => {
                    format!("{issue}: no open or merged pull request references it.")
                }
                Ok(prs) => format!(
                    "{issue}: {}.",
                    prs.iter()
                        .map(|(state, n, title, url)| format!("{state} PR #{n} \"{title}\" {url}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
            }
        })
        .collect();
    let observed = lines.join(" ");
    Some(json!({
        "id": RELATED, "kind": "fact", "status": "settled", "prerequisites": [],
        "claim": {"type": "observation", "scope": "GitHub's cross-references to the issues the goal names"},
        "answer": observed, "authority": "evidence",
        "authority_source": "read-only gh read in Tinkery Shape",
        "evidence": [{
            "checked": "gh api repos/OWNER/REPO/issues/N/timeline for each named issue",
            "at": crate::calendar::now(), "observed": observed,
            "check": format!("read-only gh in {}", folder.display()),
        }],
    }))
}
