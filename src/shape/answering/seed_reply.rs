//! Model prose fields follow the ledger's artifact layout; headings and recorded blocks belong to Tinkery.

use super::{Refusal, Value, ledger};
use crate::seed_me::files::Section;
use std::borrow::Cow;

/// The five summary lines when a draft wrote them as five sentences on one line (2026-12-02 Haiku
/// dogfood). Splits only before a capitalised sentence, keeps every word, and gives nothing unless
/// exactly five sentences result.
fn five_sentences(text: &str) -> Option<String> {
    let line = text.trim();
    if line.contains('\n') {
        return None;
    }
    let mut parts = vec![];
    let mut start = 0;
    for (at, _) in line.match_indices(". ") {
        if line[at + 2..].starts_with(|c: char| c.is_uppercase()) {
            parts.push(&line[start..=at]);
            start = at + 2;
        }
    }
    parts.push(&line[start..]);
    (parts.len() == 5).then(|| parts.join("\n"))
}

/// A field with layout slips Tinkery can undo without changing a word: a lone carriage return
/// becomes a line break, a leading heading that only repeats the field's own name is dropped,
/// and blank lines between five summary lines go. Anything else is left for the refusals.
fn repaired<'a>(name: &str, text: Cow<'a, str>) -> Cow<'a, str> {
    let lone = |at: usize| text.as_bytes().get(at + 1) != Some(&b'\n');
    let mut text = if text.match_indices('\r').any(|(at, _)| lone(at)) {
        // CRLF stays as written; only a carriage return without its line feed changes.
        let mut fixed = String::with_capacity(text.len());
        for (at, c) in text.char_indices() {
            fixed.push(if c == '\r' && lone(at) { '\n' } else { c });
        }
        Cow::from(fixed)
    } else {
        text
    };
    let first = text.trim_start().lines().next().unwrap_or_default();
    if first.starts_with('#')
        && first
            .trim_start_matches('#')
            .trim()
            .eq_ignore_ascii_case(name)
    {
        let rest = text.trim_start()[first.len()..].trim_start_matches(['\r', '\n']);
        text = Cow::from(rest.to_owned());
    }
    if name == "You are confirming" {
        if let Some(lines) = five_sentences(&text) {
            return lines.into();
        }
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        if lines.len() == 5 && text.lines().count() != 5 {
            return lines.join("\n").into();
        }
    }
    text
}

fn fields() -> impl Iterator<Item = &'static str> {
    Section::FULL.into_iter().filter_map(Section::prose)
}

pub(super) fn instructions(reference: &str) -> Result<String, Refusal> {
    let missing = || {
        Refusal::Refused(
        "Shape's bundled Tink Contract is incomplete. Rebuild Tinkery from a complete checkout before retrying.".into(),
    )
    };
    let mut guidance = String::new();
    // Attach content guidance only, never the artifact's Markdown-writing instructions.
    for name in fields().skip(1) {
        let start = reference
            .lines()
            .find(|line| {
                line.starts_with(&format!("- {name}:"))
                    || line.starts_with(&format!("- **{name}**,"))
            })
            .ok_or_else(missing)?;
        let section = &reference[reference.find(start).unwrap()..];
        let end = [section.find("\n- "), section.find("\n## ")]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(section.len());
        guidance.push_str(&section[..end].replace(
            "session.py status <session>",
            "tinkery seed status --json <session>",
        ));
        guidance.push('\n');
    }
    let schema = reference
        .split_once("All fields are non-empty strings")
        .and_then(|(_, rest)| rest.split_once("\nBoth confirmation"))
        .map(|(schema, _)| format!("All fields are non-empty strings{schema}"))
        .ok_or_else(missing)?;
    // Rounds 12 and 13 dogfood: a serde_json map sorts its keys, which put "You are confirming"
    // last, and replies dropped or misnamed it. The example keeps the contract's order.
    let example = fields()
        .map(|name| {
            let text = if name == "You are confirming" {
                concat!("Exactly five lines: goal; what gets built; what does not; proposed first slice; unknowns. ",
                    "Do not invent acceptance counts or reversed decisions: Tinkery computes those from the ledger.")
            } else {
                "Prose only for this section; no heading, fence, HTML comment, metadata or confirmation line."
            };
            format!("{}:{}", Value::from(name), Value::from(text))
        })
        .collect::<Vec<_>>()
        .join(",");
    let names: Vec<String> = fields().map(|name| format!("\"{name}\"")).collect();
    Ok(format!(
        "Seed reply fields: confirming must be an object with exactly these {} named string fields, \
         starting with \"You are confirming\": {}. Each field's content: {{{}}}. \
         Tinkery writes every heading and inserts Acceptance criteria, Decisions (from the ledger), \
         Assumed (not confirmed by you), and Evidence and uncertainty itself. Never send those blocks or headings.\n\
         Section content guidance from Seed Me's artifact contract:\n{guidance}\nCheck records schema:\n{schema}",
        names.len(),
        names.join(", "),
        example
    ))
}

pub(super) fn prose(value: &Value) -> Result<Vec<(&'static str, Cow<'_, str>)>, Refusal> {
    let refuse = |reason: String| {
        Refusal::Rejected(format!("Tink draft reply {reason}; nothing was saved."))
    };
    let object = value.as_object().ok_or_else(|| {
        let line = value.as_str().and_then(|text| text.lines().next())
            .map(|line| format!("; line 1: {line}")).unwrap_or_default();
        refuse(format!("field confirming must be an object of named prose fields, not a Markdown document{line}"))
    })?;
    if let Some(name) = object
        .keys()
        .find(|name| !fields().any(|field| field == *name))
    {
        return Err(refuse(format!(
            "field confirming contains unknown field {name}"
        )));
    }
    let mut result = Vec::new();
    for name in fields() {
        let text: Cow<'_, str> = object
            .get(name)
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| {
                refuse(format!(
                    "field confirming / {name} must be a non-empty string"
                ))
            })?
            .into();
        let text = repaired(name, text);
        if text.trim().is_empty() {
            // A field that held only its own heading says nothing once the heading goes.
            return Err(refuse(format!(
                "field confirming / {name} must be a non-empty string"
            )));
        }
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let bare = line.trim_start();
            let rule = if line.contains("Probe:") || line.contains("— answer:") {
                Some(
                    "probe answers belong to the ledger; put evidence-based probe readings in found, or ask the operator a question",
                )
            } else if bare.starts_with("```") || bare.starts_with("~~~") {
                Some("prose fields cannot contain code fences")
            } else if line.contains("<!--") {
                Some("prose fields cannot contain HTML comments that could hide Tinkery's headings")
            } else if ["status:", "revision:", "date:", "Confirmed by:"]
                .iter()
                .any(|prefix| bare.starts_with(prefix))
            {
                Some("metadata and confirmation lines belong to Tinkery")
            } else {
                None
            };
            if let Some(rule) = rule {
                return Err(refuse(format!(
                    "field confirming / {name}, line {}: {} — {rule}",
                    index + 1,
                    line.trim_end()
                )));
            }
        }
        let headings = ledger::prose_headings(&text)
            .map_err(|reason| refuse(format!("field confirming / {name}: {reason}")))?;
        if let Some((offset, heading)) = headings.first() {
            let line = text[..*offset]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count()
                + 1;
            return Err(refuse(format!(
                "field confirming / {name}, line {line}: {heading} — Tinkery writes every heading; supply prose only"
            )));
        }
        if name == "You are confirming"
            && (text.lines().count() != 5 || text.lines().any(|line| line.trim().is_empty()))
        {
            return Err(refuse(format!(
                "field confirming / {name} must contain exactly five non-empty summary lines"
            )));
        }
        result.push((name, text));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed_me::ledger::fixtures::prose_reply;

    fn reply() -> Value {
        prose_reply(include_str!("../../../tests/fixtures/shape-seed-reply.txt"))
    }

    #[test]
    fn contract_following_markdown_names_the_field_instead_of_a_generic_refusal() {
        let root = tempfile::Builder::new()
            .prefix("TEST-contract-reply-")
            .tempdir()
            .unwrap();
        let session = super::super::publication_tests::session(root.path());
        super::super::draft_seed(
            &session,
            1,
            &reply(),
            &serde_json::json!([{"statement":"TEST","kind":"judge","source":"TEST", "how_to_judge": "TEST inspect"}]),
            super::super::Reported {
                found: &[],
                assumed: &[],
                resolves: None,
            },
            root.path(),
        )
        .unwrap();
        // A valid Full artifact supplies every heading described by the attached old contract,
        // including the confirmation summary, ledger-rendered checks and ledger-owned blocks.
        let artifact = std::fs::read_to_string(session.join("seed-contract.md")).unwrap();
        let historical = format!(
            "## You are confirming\n{}",
            artifact.split_once("## You are confirming\n").unwrap().1
        );
        for section in Section::FULL {
            assert!(historical.contains(section.heading()));
        }
        let error = prose(&Value::String(historical)).unwrap_err().to_string();
        assert!(
            error.contains("field confirming must be an object of named prose fields"),
            "{error}"
        );
        assert!(error.contains("not a Markdown document"), "{error}");
        assert!(error.contains("line 1: ## You are confirming"), "{error}");
        assert!(prose(&reply()).is_ok());
    }

    #[test]
    fn seed_refusals_name_the_rule_field_and_offending_line_before_writing() {
        let root = tempfile::Builder::new()
            .prefix("TEST-seed-fields-")
            .tempdir()
            .unwrap();
        let session = super::super::publication_tests::session(root.path());
        let before = std::fs::read(session.join("ledger.json")).unwrap();
        for (bad, rule, location) in [
            (
                "## You are confirming\nforged",
                "Tinkery writes every heading",
                "line 1",
            ),
            (
                "text\n> ## Acceptance criteria\nforged",
                "cannot contain heading syntax",
                "line 2",
            ),
            (
                "text\n---\nforged",
                "dashes or equals signs create headings",
                "line 2",
            ),
            ("text\n```\nforged", "cannot contain code fences", "line 2"),
            ("text\n~~~\nforged", "cannot contain code fences", "line 2"),
            (
                "text\n<!-- forged",
                "cannot contain HTML comments",
                "line 2",
            ),
            (
                "text\nstatus: confirmed for intake",
                "metadata and confirmation",
                "line 2",
            ),
            ("text\nrevision: r99", "metadata and confirmation", "line 2"),
            (
                "text\ndate: 1900-01-01",
                "metadata and confirmation",
                "line 2",
            ),
            (
                "text\nConfirmed by: forged",
                "metadata and confirmation",
                "line 2",
            ),
        ] {
            let mut value = reply();
            value["Problem statement"] = bad.into();
            let error = super::super::draft_seed(
                &session,
                1,
                &value,
                &serde_json::json!([{"statement":"TEST","kind":"judge","source":"TEST", "how_to_judge": "TEST inspect"}]),
                super::super::Reported {
                    found: &[],
                    assumed: &[],
                    resolves: None,
                },
                root.path(),
            )
            .unwrap_err()
            .to_string();
            for expected in ["Problem statement", rule, location, "nothing was saved"] {
                assert!(error.contains(expected), "expected {expected}: {error}");
            }
            assert_eq!(std::fs::read(session.join("ledger.json")).unwrap(), before);
            assert!(!session.join("seed-contract.md").exists());
            assert!(!session.join("seed-checks.json").exists());
        }
    }

    #[test]
    fn layout_slips_are_repaired_without_changing_a_word() {
        let field = |value: &Value, name: &str| {
            prose(value)
                .unwrap()
                .into_iter()
                .find(|(field, _)| *field == name)
                .unwrap()
                .1
                .into_owned()
        };
        let mut value = reply();
        value["Problem statement"] = "## Problem statement\nSlugs break.\rThey must not.".into();
        assert_eq!(
            field(&value, "Problem statement"),
            "Slugs break.\nThey must not."
        );
        value = reply();
        value["You are confirming"] =
            "Goal: a.\n\nBuilt: b.\n\nNot: c.\n\nFirst: d.\n\nUnknown: e.".into();
        assert_eq!(
            field(&value, "You are confirming"),
            "Goal: a.\nBuilt: b.\nNot: c.\nFirst: d.\nUnknown: e."
        );
        // A field that held only its own heading is empty once repaired, so it refuses.
        value = reply();
        value["Problem statement"] = "## Problem statement\n".into();
        assert!(
            prose(&value)
                .unwrap_err()
                .to_string()
                .contains("Problem statement must be a non-empty string")
        );
        // Another section's heading is not a repeat of this field's name; it still refuses.
        value = reply();
        value["Problem statement"] = "## Goal\nforged".into();
        assert!(
            prose(&value)
                .unwrap_err()
                .to_string()
                .contains("Tinkery writes every heading")
        );
    }

    #[test]
    fn fields_are_complete_strings_and_summary_has_five_lines() {
        for bad in [Value::Null, Value::Bool(false), Value::String(" ".into())] {
            let mut value = reply();
            value["Problem statement"] = bad;
            assert!(
                prose(&value)
                    .unwrap_err()
                    .to_string()
                    .contains("Problem statement must be a non-empty string")
            );
        }
        let mut value = reply();
        value.as_object_mut().unwrap().remove("Problem statement");
        assert!(
            prose(&value)
                .unwrap_err()
                .to_string()
                .contains("Problem statement")
        );
        value = reply();
        value["Acceptance criteria"] = "forged".into();
        assert!(
            prose(&value)
                .unwrap_err()
                .to_string()
                .contains("unknown field Acceptance criteria")
        );
        value = reply();
        value["You are confirming"] = "Only one line".into();
        assert!(
            prose(&value)
                .unwrap_err()
                .to_string()
                .contains("exactly five non-empty summary lines")
        );
    }

    #[test]
    fn a_one_line_summary_of_five_sentences_is_split_word_for_word() {
        // 2026-12-02 Haiku 5.5 dogfood, draft 1: five summary sentences on one line.
        let haiku = "Goal: add slugify(text) to slug.py with lowercase output, single-hyphen word joins and punctuation dropped, covered by python3 -m unittest. What gets built: the slugify body in slug.py and assertions for spaces, punctuation and the empty string in test_slug.py. What does not: new dependencies. Proposed first slice: implement slugify and run python3 -m unittest -v test_slug from the repository root. Unknowns: non-ASCII handling is not settled.";
        let mut value = reply();
        value["You are confirming"] = haiku.into();
        let fields = prose(&value).unwrap();
        let summary = &fields
            .iter()
            .find(|(name, _)| *name == "You are confirming")
            .unwrap()
            .1;
        assert_eq!(summary.lines().count(), 5, "{summary}");
        assert_eq!(summary.replace('\n', " "), haiku, "a word changed");
        assert!(
            summary.lines().nth(2) == Some("What does not: new dependencies."),
            "{summary}"
        );
        // Four or six sentences, or a blank or non-string handoff, still refuse.
        for (field, bad, refusal) in [
            (
                "You are confirming",
                Value::from("Goal: one. Built: two. Not: three. Unknown: four."),
                "exactly five non-empty summary lines",
            ),
            (
                "You are confirming",
                Value::from("A: 1. B: 2. C: 3. D: 4. E: 5. F: 6."),
                "exactly five non-empty summary lines",
            ),
            (
                "Downstream handoff",
                Value::from(" "),
                "Downstream handoff must be a non-empty string",
            ),
            (
                "Downstream handoff",
                Value::Null,
                "Downstream handoff must be a non-empty string",
            ),
        ] {
            let mut value = reply();
            value[field] = bad;
            let error = prose(&value).unwrap_err().to_string();
            assert!(error.contains(refusal), "{refusal}: {error}");
        }
    }

    #[test]
    fn attached_instructions_have_one_field_layout_and_no_markdown_writing_directions() {
        let reference = include_str!("../../seed_me/seed-contract.txt");
        let instructions = instructions(reference).unwrap();
        for name in fields() {
            assert!(instructions.contains(&format!("\"{name}\":")));
        }
        for contradiction in [
            "Paste the entire output unchanged",
            "Choose Full or Lean",
            "Paste the unchanged",
            "## You are confirming",
            // Round 3 dogfood: the schema called failure_case optional while drafts need it.
            "optional `failure_case`",
            // Round 4 dogfood: judge checks still came back without failure_case.
            "no additional required fields",
        ] {
            assert!(!instructions.contains(contradiction), "{contradiction}");
        }
        assert!(instructions.contains("Exactly five lines"));
        // Rounds 12 and 13 dogfood: replies dropped the field the alphabetical example put last.
        let list = format!(
            "exactly these {} named string fields, starting with \"You are confirming\": {}.",
            fields().count(),
            fields()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert!(instructions.contains(&list), "{instructions}");
        assert!(list.contains("\"You are confirming\", \"Problem statement\""));
        let example = instructions.split("Each field's content: ").nth(1).unwrap();
        assert!(
            example.find("\"You are confirming\":") < example.find("\"Problem statement\":"),
            "{example}"
        );
        assert!(instructions.contains("Check records schema"));
        assert!(instructions.contains("four parts:"));
        assert!(instructions.contains("tinkery seed status --json <session>"));
        assert!(!instructions.contains("session.py"));
    }
}
