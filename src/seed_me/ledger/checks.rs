//! Acceptance records own their rendered section; commands remain inert data, never executions.

use super::{
    Result, Value, require,
    text::{text, whitespace},
};
use regex::Regex;
use std::path::Path;

use crate::seed_me::files::{CHECKS as FILE, Section};

/// Refuse unknown fields, blank values and non-relative working directories without coercion.
/// One refusal names the first fault of every faulty check, so a repair can fix them all.
pub fn validate_checks(records: &Value) -> Result<()> {
    require(
        records.array().is_some() && records.truth(),
        "checks must be a non-empty JSON array",
    )?;
    let faults: Vec<String> = records
        .items()
        .iter()
        .enumerate()
        .filter_map(|(index, record)| validate_check(index, record).err())
        .collect();
    require(faults.is_empty(), faults.join(" "))
}

fn validate_check(index: usize, record: &Value) -> Result<()> {
    let prefix = format!("check {}", index + 1);
    require(
        record.object().is_some(),
        format!("{prefix} must be an object"),
    )?;
    let (required, optional): (&[&str], &[&str]) = match record["kind"].string() {
        Some("cmd") => (
            &["statement", "kind", "source", "cmd", "expect", "cwd"],
            &["failure_case"],
        ),
        Some("provisional") => (
            &["statement", "kind", "source", "expect", "cwd", "missing"],
            &["cmd", "failure_case"],
        ),
        Some("judge") => (
            &["statement", "kind", "source"],
            &["how_to_judge", "failure_case"],
        ),
        _ => return Err(format!("{prefix} has unknown kind")),
    };
    let mut missing: Vec<_> = required
        .iter()
        .filter(|k| !record.has(k))
        .copied()
        .collect();
    missing.sort();
    require(
        missing.is_empty(),
        format!(
            "{prefix} missing fields: {}.{}",
            missing.join(", "),
            if missing.contains(&"source") {
                " Source must name the confirmed goal, a settled answer or examined repository paths and lines; never invent evidence."
            } else {
                " Supply the missing check details before drafting."
            }
        ),
    )?;
    let mut extra: Vec<_> = record
        .fields()
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !required.contains(k) && !optional.contains(k))
        .collect();
    extra.sort();
    require(
        extra.is_empty(),
        format!("{prefix} has unknown fields: {}", extra.join(", ")),
    )?;
    for (field, value) in record.fields() {
        require(
            text(value) && !value.string().unwrap_or("").contains('\0'),
            format!("{prefix}.{field} must be a non-empty string without NUL"),
        )?;
    }
    if let Some(cwd) = record.get("cwd").and_then(Value::string) {
        let drive = cwd.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && cwd.as_bytes().get(1) == Some(&b':');
        require(
            !cwd.starts_with('/')
                && !cwd.split('/').any(|s| s == "..")
                && !cwd.contains(['\\', '\n', '\r'])
                && !drive,
            format!(
                "{prefix}.cwd must be repo-relative, without '..', absolute paths or backslashes"
            ),
        )?;
    }
    Ok(())
}

/// The method a draft check needs before confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckMethod {
    Command,
    Manual,
}

impl CheckMethod {
    /// The plain-language warning shared by review and confirmation.
    pub(crate) fn missing(self) -> &'static str {
        match self {
            Self::Command => "Missing command",
            Self::Manual => "Missing manual steps",
        }
    }

    fn field(self) -> &'static str {
        match self {
            Self::Command => "cmd",
            Self::Manual => "how_to_judge",
        }
    }
}

/// One displayed check and the original record it must still match when edited.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DraftCheck {
    /// Position in the reviewed record list.
    pub(crate) index: usize,
    record: Value,
}

impl DraftCheck {
    /// The operator-facing acceptance statement, unchanged.
    pub(crate) fn statement(&self) -> &str {
        self.record["statement"].string().unwrap()
    }

    /// The kind of verification this record calls for.
    pub(crate) fn method(&self) -> CheckMethod {
        if self.record["kind"].is("judge") {
            CheckMethod::Manual
        } else {
            CheckMethod::Command
        }
    }

    /// The current method words, exactly as recorded.
    pub(crate) fn words(&self) -> Option<&str> {
        self.record
            .get(self.method().field())
            .and_then(Value::string)
    }

    /// The missing method that prevents confirmation, if any.
    pub(crate) fn gap(&self) -> Option<CheckMethod> {
        self.words().is_none().then(|| self.method())
    }

    /// What a passing automated check demonstrates.
    pub(crate) fn expected(&self) -> Option<&str> {
        self.record.get("expect").and_then(Value::string)
    }

    /// What must exist before a provisional check can run.
    pub(crate) fn prerequisite(&self) -> Option<&str> {
        self.record.get("missing").and_then(Value::string)
    }

    /// The repository-relative folder for the command.
    pub(crate) fn cwd(&self) -> Option<&str> {
        self.record.get("cwd").and_then(Value::string)
    }

    pub(super) fn edit(&self, record: &mut Value, method: CheckMethod, words: &str) -> Result<()> {
        require(
            *record == self.record,
            "The selected check changed. Read it again before editing.",
        )?;
        if method == self.method() {
            record.set(method.field(), words.into());
        } else {
            require(
                method == CheckMethod::Manual && self.gap() == Some(CheckMethod::Command),
                "Only a provisional without a command can become a human judgment here.",
            )?;
            let mut judged = super::value::object(&[
                ("statement", record["statement"].clone()),
                ("kind", "judge".into()),
                ("source", record["source"].clone()),
                (method.field(), words.into()),
            ]);
            if let Some(case) = record.get("failure_case") {
                judged.set("failure_case", case.clone());
            }
            *record = judged;
        }
        Ok(())
    }
}

/// The editable cards in ledger order, from validated records.
pub(crate) fn draft_checks(records: &Value) -> impl Iterator<Item = DraftCheck> + '_ {
    records
        .items()
        .iter()
        .enumerate()
        .map(|(index, record)| DraftCheck {
            index,
            record: record.clone(),
        })
}

/// The human sign-off a seed's judged checks require, whatever their how-to-judge words say;
/// none when no check is judged. Agent evidence never records it.
pub(crate) fn human_signoff(records: &Value) -> Option<String> {
    let judged = records
        .items()
        .iter()
        .filter(|r| r["kind"].is("judge"))
        .count();
    let (checks, it) = if judged == 1 {
        ("check", "it")
    } else {
        ("checks", "each")
    };
    (judged > 0).then(|| {
        format!(
            "{judged} judged {checks}: a person signs {it} off after seeing the built result; agent evidence can't."
        )
    })
}

/// The confirmed goal's explicit Done when lines, in order. Unstructured goals have none.
pub(crate) fn goal_criteria(goal: &str) -> Vec<&str> {
    let mut in_done_when = false;
    goal.lines()
        .filter_map(|line| {
            if let Some(value) = line.strip_prefix("Done when:") {
                in_done_when = true;
                Some(value.trim())
            } else if in_done_when {
                let value = line.strip_prefix("- ").map(str::trim);
                in_done_when = value.is_some();
                value
            } else {
                None
            }
        })
        .filter(|value| !value.is_empty())
        .collect()
}

/// The confirmed goal's Must not items, without their label.
fn goal_must_not(goal: &str) -> Vec<&str> {
    goal_items(goal, "Must not:")
}

/// The confirmed goal's items under `label`, such as "Must:", without the label.
pub(crate) fn goal_items<'a>(goal: &'a str, label: &str) -> Vec<&'a str> {
    let mut in_list = false;
    goal.lines()
        .filter_map(|line| {
            if let Some(value) = line.strip_prefix(label) {
                in_list = true;
                Some(value.trim())
            } else if in_list {
                let value = line.strip_prefix("- ").map(str::trim);
                in_list = value.is_some();
                value
            } else {
                None
            }
        })
        .filter(|value| !value.is_empty())
        .collect()
}

/// Whether `statement` keeps `criterion` whole: the same words, or the clause form the goal block
/// joined. `ignore_case` widens only letter case, never words or order.
pub(crate) fn keeps_criterion(statement: &str, criterion: &str, ignore_case: bool) -> bool {
    let same = |a: &str| {
        if ignore_case {
            a.to_lowercase() == criterion.to_lowercase()
        } else {
            a == criterion
        }
    };
    same(statement) || crate::goal::same_clauses(statement, criterion, ignore_case)
}

/// Keep each explicit confirmed success line in one whole statement; never infer semantic coverage.
/// A statement may keep the line's words in the clause form the goal block joined.
/// Unstructured goals and missing criteria add no requirements. This does not prove a check works.
/// A new draft's provisional never proposes a command another check runs in the same `cwd`
/// (#469); stored seeds keep reading.
pub(crate) fn validate_goal_checks(goal: &str, records: &Value) -> Result<()> {
    validate_checks(records)?;
    let missing: Vec<_> = goal_criteria(goal)
        .into_iter()
        .filter(|criterion| {
            !records.items().iter().any(|record| {
                record["statement"]
                    .string()
                    .is_some_and(|statement| keeps_criterion(statement, criterion, false))
            })
        })
        .collect();
    match missing[..] {
        [] => {}
        [criterion] => {
            return Err(format!(
                "No Tink was drafted: keep this complete Done when line unchanged in one check statement: {criterion} Separate checks may supplement it, not replace its sequence or qualifiers."
            ));
        }
        _ => {
            return Err(format!(
                "No Tink was drafted: keep these complete Done when lines unchanged, each in its own check \
                 statement: {} Separate checks may supplement them, not replace their sequence or qualifiers.",
                missing
                    .iter()
                    .map(|c| format!("({c})"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
    }
    let commands: Vec<_> = records
        .items()
        .iter()
        .map(|record| {
            let field = |key| record.get(key).and_then(Value::string);
            field("cmd").map(|cmd| (cmd, field("cwd")))
        })
        .collect();
    for (index, record) in records.items().iter().enumerate() {
        let Some((cmd, cwd)) =
            commands[index].filter(|_| record["kind"].string() == Some("provisional"))
        else {
            continue;
        };
        if let Some(other) =
            (0..commands.len()).find(|&i| i != index && commands[i] == Some((cmd, cwd)))
        {
            return Err(format!(
                "No Tink was drafted: check {} proposes `{cmd}`, which check {} also uses in cwd `{}`. \
                 A provisional's proposed command must select its missing regression by name; otherwise make it a judge check.",
                index + 1,
                other + 1,
                cwd.unwrap_or(".")
            ));
        }
    }
    Ok(())
}

/// A new model draft also has no check that confirmation would refuse as missing its command
/// or manual steps (#936), and no reversion that edits source text or reads git history (#1012).
/// An operator repairing a stored draft is not held to this.
pub(crate) fn validate_new_draft_checks(goal: &str, records: &Value) -> Result<()> {
    validate_goal_checks(goal, records)?;
    // Every gap at once, so a retry cannot fix one and drop another (2026-12-03 Haiku pilot).
    let gaps: Vec<_> = draft_checks(records)
        .filter_map(|check| {
            let gap = check.gap()?;
            Some(format!("check {}: {}", check.index + 1, gap.missing()))
        })
        .collect();
    // Round 2 dogfood: "Must not: include the provenance footer" became the check "include the
    // provenance footer", which asks for what the goal forbids.
    let forbidden = goal_must_not(goal);
    let reversed: Vec<_> = draft_checks(records)
        .filter_map(|check| {
            let statement = check.record["statement"].string()?;
            let bare = |s: &str| s.trim().trim_end_matches('.').trim().to_lowercase();
            let item = forbidden.iter().find(|item| bare(item) == bare(statement))?;
            Some(format!(
                "check {} states the Must not line \"{item}\" without its \"must not\", so it asks for what the goal forbids; write it as \"Must not: {item}\"",
                check.index + 1
            ))
        })
        .collect();
    if !gaps.is_empty() || !reversed.is_empty() {
        let mut problems = Vec::new();
        if !gaps.is_empty() {
            problems.push(format!(
                "{}, so it could never be confirmed. \
                 A judge check needs how_to_judge and every other check needs cmd; \
                 with no command known to fail, make it a judge check.",
                gaps.join("; ")
            ));
        }
        if !reversed.is_empty() {
            problems.push(format!("{}.", reversed.join("; ")));
        }
        return Err(format!("No Tink was drafted: {}", problems.join(" Also: ")));
    }
    // #1012: pilot reversion probes edited source text with a regex, then read
    // `git show origin/main`, which failed on CI's shallow clone. Commands are matched by their
    // command forms; prose only by naming a source-text edit or git history.
    let command = Regex::new(
        r"(?i)\bgit +(show|log|stash|revert|reset|fetch)\b|\bgit +checkout +--|\borigin/|\bHEAD[~^]|(^|[\s;&|(])(sed|perl) +-p?i\b",
    )
    .unwrap();
    let prose = Regex::new(r"(?i)\bsource[ -]text\b|\bgit +(show|log)\b|\bgit history\b").unwrap();
    for check in draft_checks(records) {
        for (field, pattern) in [("cmd", &command), ("expect", &prose), ("missing", &prose)] {
            let text = check
                .record
                .get(field)
                .and_then(Value::string)
                .unwrap_or("");
            if let Some(found) = pattern.find(text) {
                return Err(format!(
                    "No Tink was drafted: check {}'s {field} names `{}`, a reversion that edits \
                     source text or reads git history. Prove reversion through behaviour against a \
                     baseline built in the test or the base commit's files, with no network or git \
                     history, since CI clones are shallow.",
                    check.index + 1,
                    found.as_str().trim()
                ));
            }
        }
    }
    Ok(())
}

/// Read strict check records from an opened regular file without writing or running any of them.
pub fn read_checks(directory: &Path) -> Result<Value> {
    let path = directory.join(FILE);
    require(
        path.is_file(),
        "checks are missing: use `seed checks set <session> <input.json>`",
    )?;
    let bytes = super::super::read_regular(&path, "checks file").map_err(|e| e.to_string())?;
    let input =
        std::str::from_utf8(&bytes).map_err(|_| "stream did not contain valid UTF-8".to_owned())?;
    let records = Value::parse(input)?;
    validate_checks(&records)?;
    Ok(records)
}

pub(super) fn digest(records: &Value) -> Result<String> {
    Ok(super::seed::sha256(records.canonical(false)?.as_bytes()))
}

fn prose(value: &str) -> String {
    let leading = value.bytes().take_while(|c| *c == b' ').count();
    let mut out = "&#32;".repeat(leading);
    let numeric = Regex::new(r"^\d+[.)]")
        .unwrap()
        .find(value)
        .map(|m| m.end() - 1);
    for (i, c) in value.char_indices().skip_while(|(i, _)| *i < leading) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if whitespace(c) && c != ' ' => out.push_str(&format!("&#{};", c as u32)),
            c => {
                if "\\`*_[]#~".contains(c) || (i == 0 && "+-=".contains(c)) || numeric == Some(i) {
                    out.push('\\');
                }
                out.push(c);
            }
        }
    }
    out
}
fn command(value: &str) -> String {
    if value.contains("<!--")
        || value
            .chars()
            .any(|c| c < ' ' || (whitespace(c) && c != ' '))
    {
        return prose(value);
    }
    let longest = value.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if value.starts_with(['`', ' ']) || value.ends_with(['`', ' ']) {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{value}{pad}{fence}")
}

/// An acceptance section as its checks were written, for display only: undoes the Markdown
/// escapes and entities `checks_block` adds to prose (#670). Commands, which are code spans, and
/// legacy JSON sections stay as stored; control characters stay as entities.
pub fn readable_acceptance(section: &str) -> String {
    if section.lines().any(|line| line.starts_with("```")) {
        return section.to_owned();
    }
    section
        .split('\n')
        .map(|line| match line.strip_prefix("check: ") {
            Some(code) if code.starts_with('`') => line.to_owned(),
            _ => unprose(line),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn unprose(line: &str) -> String {
    let entity = Regex::new(r"^&(?:amp|lt|gt|#(\d+));").unwrap();
    let mut out = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if c == '\\'
            && let Some(next) = rest[1..]
                .chars()
                .next()
                .filter(|n| "\\`*_[]#~+-=.)".contains(*n))
        {
            out.push(next);
            rest = &rest[1 + next.len_utf8()..];
            continue;
        }
        if let Some(m) = entity.captures(rest) {
            let decoded = match (&m[0], m.get(1)) {
                ("&amp;", _) => Some('&'),
                ("&lt;", _) => Some('<'),
                ("&gt;", _) => Some('>'),
                (_, Some(n)) => n.as_str().parse().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(d) = decoded.filter(|d| !d.is_control()) {
                out.push(d);
                rest = &rest[m[0].len()..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Render literal, one-line acceptance cards from records, never from model Markdown.
pub fn checks_block(records: &Value) -> Result<String> {
    validate_checks(records)?;
    let blocks: Vec<_> = records
        .items()
        .iter()
        .map(|r| {
            let statement = r["statement"].string().unwrap();
            let (label, detail) = match r["kind"].string().unwrap() {
                "cmd" => ("check", command(r["cmd"].string().unwrap())),
                "judge" => (
                    "you judge",
                    prose(
                        r.get("how_to_judge")
                            .and_then(Value::string)
                            .unwrap_or(statement),
                    ),
                ),
                _ => ("not yet runnable", prose(r["missing"].string().unwrap())),
            };
            format!("{}\n{label}: {detail}", prose(statement))
        })
        .collect();
    Ok(format!(
        "## Acceptance criteria\n\n{}\n\n",
        blocks.join("\n\n")
    ))
}

pub(super) fn legacy_block(records: &Value) -> Result<String> {
    validate_checks(records)?;
    Ok(format!(
        "## Acceptance criteria\n\n```json\n{}```\n\n",
        records.sorted().pretty()?
    ))
}

pub(super) const LEAN: &[&str] = &[
    "## You are confirming",
    "## Now  (the agent keeps these current)",
    "## Goal",
    "## Decisions (from the ledger)",
    "## Assumed (not confirmed by you)",
    "## Constraints and exclusions",
    "## Acceptance criteria",
    "## Open questions",
    "## Knowledge map",
    "## Evidence",
];
fn without_comments(raw: &str, inside: &mut bool) -> String {
    let (mut out, mut rest) = (String::new(), raw);
    while !rest.is_empty() {
        if *inside {
            let Some(end) = rest.find("-->") else { break };
            rest = &rest[end + 3..];
            *inside = false;
        } else if let Some(start) = rest.find("<!--") {
            out.push_str(&rest[..start]);
            rest = &rest[start + 4..];
            *inside = true;
        } else {
            out.push_str(rest);
            break;
        }
    }
    out
}

struct HeadingError {
    rule: &'static str,
    prose_rule: &'static str,
    line: usize,
    text: String,
}

/// The same structural parser with offending lines for model prose-field refusals.
pub(crate) fn prose_headings(body: &str) -> Result<Vec<(usize, String)>> {
    headings(body, &[]).map_err(|error| {
        format!(
            "{} at line {}: {}",
            error.prose_rule,
            error.line,
            super::seed::repr(&error.text)
        )
    })
}

fn headings(
    body: &str,
    goal_lines: &[String],
) -> std::result::Result<Vec<(usize, String)>, HeadingError> {
    let opening = Regex::new(r"^ {0,3}(`{3,}|~{3,})(.*)$").unwrap();
    let setext = Regex::new(r"^(?:=+|-+)[ \t]*$").unwrap();
    let container = Regex::new(r"^(?:>[ \t]*|(?:[-+*]|\d+[.)])[ \t]+)").unwrap();
    let heading = Regex::new(r"^#{1,6}(?:[ \t]+|$)").unwrap();
    let (mut headings, mut fence, mut comment, mut offset) = (vec![], None::<Regex>, false, 0);
    for (index, line) in body.split_inclusive('\n').enumerate() {
        let raw = super::seed::split_terminator(line).0;
        let refusal = |rule, prose_rule| HeadingError {
            rule,
            prose_rule,
            line: index + 1,
            text: raw.into(),
        };
        let start = offset;
        offset += line.len();
        if let Some(ref close) = fence {
            if close.is_match(raw) {
                fence = None;
            }
            continue;
        }
        if !comment
            && let Some(c) = opening.captures(raw)
            && (c[1].starts_with('~') || !c[2].contains('`'))
        {
            let f = &c[1];
            let close = format!(r"^ {{0,3}}{}{{{},}}[ \t]*$", &f[..1], f.len());
            fence = Some(Regex::new(&close).unwrap());
            continue;
        }
        let visible = if !comment && goal_lines.iter().any(|line| line == raw) {
            raw.into()
        } else {
            without_comments(raw, &mut comment)
        };
        let mut candidate = visible.trim_start_matches(whitespace);
        loop {
            if setext.is_match(candidate) {
                return Err(refusal(
                    "checks refuse injected Setext heading syntax; body prose cannot contain headings",
                    "Lines of dashes or equals signs create headings; Tinkery writes every heading",
                ));
            }
            let Some(m) = container.find(candidate) else {
                break;
            };
            candidate = candidate[m.end()..].trim_start_matches(whitespace);
        }
        if heading.is_match(candidate) {
            if raw != candidate || visible != raw || line != format!("{raw}\n") {
                return Err(refusal(
                    "checks refuse injected, indented, commented or non-literal heading lines",
                    "Prose fields cannot contain heading syntax; Tinkery writes every heading",
                ));
            }
            headings.push((start, raw.into()));
        }
    }
    Ok(headings)
}

pub(super) fn require_seed_checks(
    directory: &Path,
    ledger: &Value,
    allow_legacy: bool,
) -> Result<Value> {
    let records = read_checks(directory)?;
    let body = super::seed::seed_lines(directory)?.concat();
    require_match(&body, ledger, &records, allow_legacy)?;
    Ok(records)
}

/// Require the actual Acceptance section to render these records, including its exact boundaries.
pub(super) fn require_match(
    body: &str,
    ledger: &Value,
    records: &Value,
    allow_legacy: bool,
) -> Result<std::ops::Range<usize>> {
    require(
        !body
            .as_bytes()
            .iter()
            .enumerate()
            .any(|(i, c)| *c == b'\r' && body.as_bytes().get(i + 1) != Some(&b'\n')),
        "checks refuse lone CR: seed line endings must be LF or CRLF",
    )?;
    let headings = headings(body, &super::seed::goal_lines(ledger)?)
        .map_err(|error| error.rule.to_string())?;
    require(
        headings.first().is_some_and(|(_, s)| {
            s.strip_prefix("# ").is_some_and(|title| {
                !title.contains(['\r', '\n'])
                    && title.chars().next_back().is_some_and(|c| !whitespace(c))
            })
        }),
        "checks need one leading H1 title and canonical Full or Lean section headings",
    )?;
    let titles: Vec<_> = headings.iter().skip(1).map(|(_, s)| s.as_str()).collect();
    require(
        titles
            .iter()
            .copied()
            .eq(Section::FULL.map(Section::heading))
            || titles == LEAN,
        "checks refuse injected, missing, reordered or non-canonical headings; use the Full or Lean template",
    )?;
    let index = headings
        .iter()
        .position(|(_, s)| s == Section::Acceptance.heading())
        .unwrap();
    let range = headings[index].0..headings.get(index + 1).map_or(body.len(), |h| h.0);
    let section = &body[range.clone()];
    require(
        section == checks_block(records)? || (allow_legacy && section == legacy_block(records)?),
        "checks do not match the rendered Acceptance criteria section; use `seed checks render`",
    )?;
    Ok(range)
}
