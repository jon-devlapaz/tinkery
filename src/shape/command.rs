//! Shape without a screen: one command saves a goal, and one command takes one explicit step.
//!
//! For an agent or a script, a key bar is friction, so the same ledger and step run from named
//! actions. Each call is one explicit action under the launch's declared authority and call
//! budget; nothing loops, retries or confirms on its own. Confirming names the SHA-256 of the
//! draft bytes the caller read, which is this interface's "read to the end". It adds no rule:
//! the ledger refuses what it refuses on screen.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use sha2::{Digest, Sha256};

use super::step::{Agent, Done, NO_AGENT, Steps, Why, Work};
use super::{
    answering,
    shaping::{self, Shaped},
};
use crate::confirmation::GoalConfirmation;
use crate::seed_me::{
    self,
    ledger::{self, AnswerAction},
};

const STALE: &str = "Another writer changed this session first; nothing more was saved.";

const REVISE_DRAFT: &str = "From the same project folder, reopen Tinkery with --home, the same --operator \
    and authorized drafting options. Set --seed-session-root to the parent of DIR. Choose 3 (Shape) and open the matching goal. \
    Press F1. Compare the Session: path with DIR (PgDn scrolls). If they match, choose Revise the draft. \
    Otherwise press Esc twice and try another goal.";

/// The one thing a `seed step` call does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Look into the next question, or draft the seed, when nothing is being asked.
    Look,
    /// Save these words as the answer to the current question, then look.
    Answer(String),
    /// Save the operator's relayed words as their own answer to the current question, then look.
    Relayed(answering::Relay),
    /// Accept the current question's recorded suggestion, then look.
    Delegate,
    /// Confirm the draft whose exact bytes have this SHA-256.
    Confirm(String),
}

/// Save `goal` as a new session's confirmed goal under `root`, attributed as `confirmation`
/// declares, and return the session. The words are kept exactly, as the goal and as its one
/// original; `origin` says where they came from. The record says a command saved the goal and
/// nobody was shown it. Calls no model and confirms no seed.
pub fn new_goal(
    root: PathBuf,
    goal: &str,
    origin: &str,
    confirmation: &GoalConfirmation,
) -> Result<PathBuf, String> {
    if goal.trim().is_empty() {
        return Err("The goal is empty; nothing was saved.".into());
    }
    // A goal that states its own check keeps it; the ledger reads the same `Done when:` lines.
    let outcome = goal
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Done when:"))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n");
    let actor = confirmation.actor()?;
    let declared = actor.session_operator();
    let receipt = seed_me::Config::new(Some(root)).confirm_as(
        seed_me::Affirmed {
            goal: goal.to_owned(),
            outcome,
            options: Vec::new(),
            originals: vec![seed_me::Original {
                id: 1,
                in_reply_to: None,
                text: goal.to_owned(),
            }],
            context: serde_json::json!({"origin": origin, "entry": "tinkery seed new"}).to_string(),
            source: format!(
                "Goal saved by the command `tinkery seed new` from {origin}, launched with \
                 --operator {declared} (a declaration, not verified identity). No goal was \
                 displayed and nobody typed confirm. Goal only, not seed or implementation approval."
            ),
        },
        actor,
    )?;
    Ok(receipt.session)
}

/// What Shape would show for `session`, as JSON for a caller without a screen: the goal exactly as
/// recorded, the ledger version, the open questions, the one current thing (question, draft with
/// the SHA-256 that `Action::Confirm` names, ready seed, or a plain other state), and
/// `decided_without_you`: every settled answer not in the operator's own words and every assumed
/// default, so the operator can overrule any of them, and `gray`, as [`ledger::gray`] defines
/// it. Read-only.
pub fn show(session: &Path) -> Result<serde_json::Value, String> {
    show_scoped(session, None)
}

/// Disclose the read scope and budget for this exact session version, without starting a step.
pub(crate) fn show_scoped(
    session: &Path,
    setup: Option<(&Agent, &GoalConfirmation)>,
) -> Result<serde_json::Value, String> {
    let mut standing = seed_me::ready::standing(session)?;
    let contract = matches!(standing.stand, seed_me::ready::Stand::Ready { .. })
        .then(|| {
            standing
                .seed_bytes
                .take()
                .and_then(|b| String::from_utf8(b).ok())
        })
        .flatten();
    let gray = ledger::gray(&standing.json);
    let assumed = standing.json["assumed"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| serde_json::json!({"what": a["text"], "why": a["why"], "authority": "assumed"}))
        .collect::<Vec<_>>();
    let base = standing.retry.take();
    let shaping = shaping::from_standing(standing);
    // A distilled Tink is a spec beside the ledger; once drafted, it is what Shape shows.
    let spec = crate::regular_file::read_text(
        &session.join(super::step::distill::SPEC),
        "not a regular file",
    )
    .ok();
    let confirmed = spec
        .as_deref()
        .is_some_and(|text| spec_confirmed(session) == Some(sha256(text)));
    let contract = if confirmed { spec.clone() } else { contract };
    let scope = if let Some((agent, confirmation)) = setup
        && spec.is_none()
        && matches!(shaping.stage, Shaped::Waiting | Shaped::Question { .. })
    {
        let reads = Steps::new(Some(agent), confirmation)
            .reads(session, shaping.goal.as_deref(), base.map(|b| b.checkout))?
            .ok_or(NO_AGENT)?;
        Some(scope(
            agent,
            &reads.folder,
            shaping.version.ok_or(STALE)?,
            session,
        ))
    } else {
        None
    };
    let now = match (&spec, &shaping.stage) {
        (Some(_), _) if confirmed => {
            serde_json::json!({"stage": "ready", "revision": "spec", "ended": false})
        }
        (Some(text), _) => serde_json::json!({
            "stage": "draft", "revision": "spec", "revise": null, "sha256": sha256(text), "text": text,
            "needs_check": null, "signoff": null, "risks": [],
        }),
        (None, stage) => match stage {
            Shaped::Question {
                id,
                title,
                question,
                found,
                suggestion,
                ..
            } => serde_json::json!({
                "stage": "question", "id": id, "label": title, "question": question.ask, "found": found,
                "suggestion": suggestion, "options": question.options.iter().map(|(line, _)| line).collect::<Vec<_>>(),
                "against": question.against, "hard_to_undo": question.hard(),
            }),
            Shaped::Review {
                id,
                title,
                answer,
                found,
                ..
            } => serde_json::json!({
                "stage": "review", "id": id, "label": title, "answer": answer, "found": found,
                "next": "A flagged answer needs the operator's reason; open Shape's screen.",
            }),
            Shaped::Waiting => {
                serde_json::json!({"stage": "waiting", "next": "seed step DIR look"})
            }
            Shaped::Drafted { revision, text } => serde_json::json!({
                "stage": "draft", "revision": revision,
                "revise": shaping.editable_draft().map(|_| REVISE_DRAFT),
                "sha256": text.as_deref().map(sha256),
                "text": text, "needs_check": shaping.checks.iter().find(|check| check.gap().is_some()).map(|check| check.statement()), "signoff": shaping.signoff,
                "risks": shaping.review_lines(false).collect::<Vec<_>>(),
            }),
            Shaped::Ready { revision, ended } => {
                serde_json::json!({"stage": "ready", "revision": revision, "ended": ended})
            }
            other => serde_json::json!({"stage": "other", "what": format!("{other:?}")}),
        },
    };
    let decided_without_you = shaping
        .decided
        .iter()
        .filter(|d| d.authority != super::answering::Authority::User)
        .map(
            |d| serde_json::json!({"what": d.title, "decided": d.answer, "authority": d.authority.word()}),
        )
        .chain(assumed)
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "goal": shaping.goal, "version": shaping.version, "open": shaping.open, "now": now,
        "decided_without_you": decided_without_you, "gray": gray, "contract": contract, "scope": scope,
        "answers": shaping.decided.iter().filter(|d| d.authority == super::answering::Authority::User)
            .map(|d| serde_json::json!({"label":d.title,"words":d.answer})).collect::<Vec<_>>(),
    }))
}

/// Take one action through the same step as the screen. Report the model's read scope and
/// assumed defaults. A withheld suggestion expires with the command. Confirmation needs no
/// agent. An action that does not fit the current state changes nothing.
pub fn step(
    session: &Path,
    agent: Option<&Agent>,
    confirmation: &GoalConfirmation,
    action: Action,
) -> Result<Vec<String>, String> {
    step_seen(session, agent, confirmation, action, None)
}

/// Bind a phone press to the ledger version and drafting scope that page displayed.
pub(crate) fn step_seen(
    session: &Path,
    agent: Option<&Agent>,
    confirmation: &GoalConfirmation,
    action: Action,
    seen: Option<&str>,
) -> Result<Vec<String>, String> {
    if let Ok(spec) = crate::regular_file::read_text(
        &session.join(super::step::distill::SPEC),
        "not a regular file",
    ) {
        let Action::Confirm(sha) = &action else {
            return Err(
                "This Tink is drafted; read it and confirm it. Nothing was changed.".into(),
            );
        };
        if spec_confirmed(session).is_some() {
            return Err("This Tink is already confirmed. Nothing was changed.".into());
        }
        if sha256(&spec) != *sha {
            return Err(
                "That SHA-256 is not the current draft's; read the draft again. Nothing was confirmed."
                    .into(),
            );
        }
        let source = format!(
            "tinkery seed {} confirm {sha}",
            if seen.is_some() { "garden" } else { "step" }
        );
        let record = serde_json::json!({"sha256": sha, "source": source,
            "confirmed_at": format!("{}+00:00", crate::calendar::utc(std::time::SystemTime::now(), ':').0)});
        std::fs::write(
            session.join(super::step::distill::CONFIRMED),
            format!("{record:#}\n"),
        )
        .map_err(|_| "The confirmation could not be saved. Nothing was confirmed.".to_owned())?;
        return Ok(vec![format!("Confirmed the Tink with SHA-256 {sha}.")]);
    }
    let (shaping, base) = shaping::read_with_base(session)?;
    let mut notes = Vec::new();
    let expected = shaping
        .version
        .ok_or("This session's ledger version is unknown; nothing was changed.")?;
    if matches!(action, Action::Answer(_) | Action::Relayed(_))
        && shaping.editable_draft().is_some()
    {
        return Err(format!(
            "An answer cannot revise this draft. Nothing was changed. {REVISE_DRAFT}"
        ));
    }
    // Every step is a command: none claims typing at a terminal.
    let headless = confirmation
        .clone()
        .headless(matches!(action, Action::Confirm(_)), seen.is_some());
    let steps = Steps::new(agent, &headless);
    let work = if let Action::Confirm(sha) = &action {
        let Shaped::Drafted {
            revision: Some(revision),
            text: Some(seed),
        } = shaping.stage
        else {
            return Err("There is no draft to confirm; read `tinkery seed show DIR`. Nothing was confirmed.".into());
        };
        if sha256(&seed) != *sha {
            return Err(
                "That SHA-256 is not the current draft's; read the draft again. Nothing was confirmed."
                    .into(),
            );
        }
        Work::Confirm {
            revision,
            // The source names the real act: a command, not typed words.
            words: format!(
                "tinkery seed {} confirm {sha}",
                if seen.is_some() { "garden" } else { "step" }
            ),
            expected,
            seed,
        }
    } else {
        let agent = agent.ok_or(NO_AGENT)?;
        let goal = shaping.goal.as_deref().unwrap_or_default();
        let reads = steps
            .reads(session, Some(goal), base.map(|base| base.checkout))?
            .unwrap_or_else(|| PathBuf::new().into());
        if let Some(seen) = seen
            && Some(seen) != scope(agent, &reads.folder, expected, session)["token"].as_str()
        {
            return Err(
                "The question or drafting setup changed. Read it again before answering.".into(),
            );
        }
        notes.push(format!(
            "A model step reads only this folder: {}",
            reads.folder.display()
        ));
        notes.extend(reads.unread());
        match (action, shaping.stage) {
            (Action::Look, Shaped::Waiting) => Work::Look {
                expected,
                reads,
                feedback: None,
            },
            (Action::Answer(words), Shaped::Question { id, .. }) if !words.trim().is_empty() => {
                Work::Answer {
                    id,
                    words,
                    relay: None,
                    expected,
                    reads,
                }
            }
            (Action::Relayed(relay), Shaped::Question { id, .. }) => Work::Answer {
                id,
                words: relay.words().to_owned(),
                relay: Some(relay),
                expected,
                reads,
            },
            (Action::Delegate, Shaped::Question { id, .. }) => Work::Respond {
                id,
                action: AnswerAction::Delegate,
                expected,
                reads,
            },
            (Action::Answer(_), Shaped::Question { .. }) => {
                return Err("The answer is empty; nothing was saved.".into());
            }
            _ => {
                return Err(
                    "That action does not fit the status of this Tink; read `tinkery seed show DIR`. Nothing was changed."
                        .into(),
                );
            }
        }
    };
    let (stopped, saved) = (AtomicBool::new(false), AtomicBool::new(false));
    match steps.run(&work, session, &stopped, &saved) {
        Ok(Done::Asked(asked)) => Ok(notes
            .into_iter()
            .chain(
                asked
                    .assumed
                    .into_iter()
                    .map(|a| format!("Assumed: {} ({})", a.text, a.why)),
            )
            .collect()),
        Ok(_) => Ok(notes),
        Err(failure) => Err(format!(
            "{}{}",
            if failure.answer_saved {
                "Your answer is saved. "
            } else {
                ""
            },
            match failure.why {
                Why::Stale => STALE.into(),
                Why::Budget(limit) => format!(
                    "No drafting responses are left: this launch's allowance is {limit}. Relaunch with --shape-budget."
                ),
                Why::Model(reason) => format!("The model step failed: {reason}"),
                Why::Refused(reason) => reason,
                Why::Rule(rule) => rule.to_string(),
                Why::Stopped => "The step was stopped.".into(),
            }
        )),
    }
}

/// The SHA-256 that names a draft's exact bytes, as `show` prints it and `Action::Confirm` names it.
/// The SHA-256 the operator confirmed for this session's spec, if any.
fn spec_confirmed(session: &Path) -> Option<String> {
    let record = crate::regular_file::read(
        &session.join(super::step::distill::CONFIRMED),
        "not a regular file",
    )
    .ok()?;
    serde_json::from_slice::<serde_json::Value>(&record).ok()?["sha256"]
        .as_str()
        .map(str::to_owned)
}

fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn scope(agent: &Agent, folder: &Path, version: u64, session: &Path) -> serde_json::Value {
    let call = &agent.drafting.call;
    let mut scope = serde_json::json!({"folder": folder, "model":call.model, "harness":call.harness.label(), "budget":agent.limit(), "version":version});
    scope["token"] = sha256(&serde_json::json!([session, scope]).to_string()).into();
    scope
}
