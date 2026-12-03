//! Changing a session as the operator works through the seed interview: their answer, the next
//! question an agent drafted with the defaults it assumed, what a step found, an objection to an
//! assumption, a seed draft, the operator's seed confirmation, and ending the session when the
//! operator says so. A recorded open decision is asked before any new one.
//!
//! Findings become evidence-authority facts, with receipts naming the folder examined. Questions
//! cite those facts; the ledger alone validates claims, support and contradictions. Seed evidence
//! includes those facts and legacy receipts. Only the operator can keep a flagged answer with a
//! reason; model replies never revalidate or settle decisions.
//!
//! Shape's ledger writes are Tinkery's own. A stale displayed version is refused as
//! [`Refusal::Stale`]; nothing here retries, merges or overwrites. Seed decisions, checks,
//! confirmation and ending belong to Tinkery's ledger; the host supplies unconfirmed prose.
//! The confirmed goal never changes. Calls block; run them off the paint path.

use crate::confirmation::Actor;
use crate::seed_me::ledger;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

mod citations;
mod probes;
mod seed_reply;

pub use probes::{PROBE, SAMPLE, UNOBSERVED, probe, related};

use citations::unfound;

use crate::seed_me::files::{SEED, Section};

/// Why a change wasn't completed. A later IO failure can leave unconfirmed check records;
/// only the ledger's verified confirmation permits handoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Another writer changed the session after the caller read it; the stale version
    /// was refused and nothing was written.
    Stale,
    /// Tinkery, or a check here, refused; the reason in plain words.
    Refused(String),
    /// A model reply was not in the shape Tinkery reads, so nothing from it was written. Unlike
    /// [`Refusal::Refused`], it never comes from storage, so it may be named back to the model.
    Rejected(String),
    /// What a model reply proposed broke a ledger rule before anything was written. Like
    /// [`Refusal::Rejected`], it may be named back to the model.
    Rule(Rule),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stale => f.write_str("Another writer changed this session first."),
            Self::Refused(reason) | Self::Rejected(reason) => f.write_str(reason),
            Self::Rule(rule) => rule.fmt(f),
        }
    }
}

/// A ledger rule a model reply broke, and the node that broke it when the ledger named one.
/// Its display is Tinkery's whole refusal, which a retry hears; the rule alone is the operator's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The node the ledger named, when it named one.
    pub node: Option<String>,
    /// The rule in the ledger's words, without the node.
    pub rule: String,
}

impl std::fmt::Display for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.node {
            Some(node) => write!(f, "Tinkery refused: node {node}: {}", self.rule),
            None => write!(f, "Tinkery refused: {}", self.rule),
        }
    }
}

/// Who settled a decision, decoded once from the ledger's authority word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Authority {
    /// The operator's own words.
    User,
    /// Settled for the operator by an agent it delegated to.
    Delegated,
    /// A practice session's simulated operator.
    Simulated,
    /// Any other word, or `unrecorded` when the ledger records none; kept as written.
    Other(String),
}

impl Authority {
    /// Decode the ledger's `word`; a missing word is `unrecorded`.
    pub fn of(word: Option<&str>) -> Self {
        match word {
            Some("user") => Self::User,
            Some("delegated") => Self::Delegated,
            Some("simulated") => Self::Simulated,
            other => Self::Other(other.unwrap_or("unrecorded").into()),
        }
    }

    /// The ledger's word for it.
    pub fn word(&self) -> &str {
        match self {
            Self::User => "user",
            Self::Delegated => "delegated",
            Self::Simulated => "simulated",
            Self::Other(word) => word,
        }
    }
}

/// A question an agent drafted, as the ledger records it. Its id is made unique when it's added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// A short id for the decision.
    pub id: String,
    /// The decision in a few words.
    pub label: String,
    /// The question for the operator.
    pub question: String,
    /// What deciding it settles.
    pub gate: String,
    /// Typed findings, validated only by the ledger.
    pub found: Vec<Found>,
    /// Optional unknown-to-answer links, validated only by the ledger.
    pub resolves: Option<Value>,
    /// Fact IDs grounding this decision, passed unchanged to the ledger.
    pub supported_by: Option<Value>,
    /// Earlier decision IDs this question waits for, passed unchanged to the ledger.
    pub prerequisites: Option<Value>,
    /// A suggested answer, recorded as the recorded recommendation.
    pub suggestion: Option<String>,
    /// Defaults the step chose instead of asking, added to the ledger's `assumed` list.
    pub assumed: Vec<Assumption>,
    /// The offered pair, with the cost of undoing each choice and any case against the suggestion.
    pub choices: Option<ledger::Choices>,
}

impl Ask {
    /// Whether the operator must see the question before its suggestion.
    pub(super) fn hard(&self) -> bool {
        self.choices.as_ref().is_some_and(ledger::Choices::hard)
    }

    /// The suggestion unchanged; blank suggestions are absent.
    pub fn recommendation(&self) -> Option<String> {
        self.suggestion
            .as_ref()
            .filter(|s| !s.trim().is_empty())
            .cloned()
    }
}

/// A default chosen without asking, and why it doesn't need the operator. Never an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assumption {
    /// What is assumed.
    pub text: String,
    /// Why both reasonable answers leave the work about the same.
    pub why: String,
}

/// A proposed fact with a receipt. Claim rules belong only to the ledger.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    /// A new fact ID, also usable by this reply's support references.
    pub id: String,
    /// The ledger's claim object, never inferred from prose.
    pub claim: Value,
    /// What was checked, such as a file and line.
    pub checked: String,
    /// The finding's answer: an observation, bounded inference or explicit unknown.
    pub observed: String,
    /// Observations supporting an inference, validated by the ledger.
    #[serde(default, deserialize_with = "present")]
    pub supported_by: Option<Value>,
    /// The existing node contradicted, validated by the ledger.
    #[serde(default, deserialize_with = "present")]
    pub contradicts: Option<Value>,
}

// Absence is optional; explicit null is still input for the ledger to validate, not a fallback.
fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// A settled pre-mortem answer that can name a risk.
#[derive(Debug, Clone, Copy)]
pub struct PreMortem<'a> {
    /// The answer exactly as typed.
    pub words: &'a str,
    /// Whether the operator typed it. Only the operator's own answer owes a risk list; a delegated
    /// agent's answer still bounds which words a draft may copy.
    pub operator: bool,
}

/// One session's editable state, at one version.
#[derive(Debug, Clone)]
pub struct Ledger {
    version: u64,
    state: Value,
}

impl Ledger {
    /// The version this state was read at; a change made from it must name this version.
    pub fn version(&self) -> u64 {
        self.version
    }
    /// The state as the ledger's JSON, for an agent to read as context.
    pub fn context(&self) -> String {
        serde_json::to_string_pretty(&self.state).unwrap_or_default()
    }
    /// Model-only context paired with `findings()`: omit their fact nodes and copied evidence,
    /// retaining goal provenance and superseded nodes. Never use this view for publication.
    pub fn context_without_findings(&self) -> Value {
        let mut context = self.state.clone();
        context["nodes"] = nodes(&self.state)
            .into_iter()
            .filter_map(|mut node| {
                if node["id"] == self.state["origin"] || node["status"] == "superseded" {
                    return Some(node);
                }
                if node["kind"] == "fact" {
                    return None;
                }
                node["evidence"] = json!([]);
                Some(node)
            })
            .collect();
        context
    }
    /// The confirmed goal exactly as recorded, if any.
    pub fn goal(&self) -> Option<&str> {
        self.state["goal"].as_str()
    }
    /// Active typed facts and legacy receipts, excluding provenance, history and resolved unknowns.
    pub fn findings(&self) -> Vec<Value> {
        let mut found: Vec<_> = nodes(&self.state)
            .into_iter()
            .filter(|n| n["kind"] == "fact" && n["status"] != "superseded" && !resolved_unknown(n))
            .collect();
        found.extend(
            receipts(&self.state, false)
                .into_iter()
                .map(|r| json!({"checked": r.checked, "observed": r.observed})),
        );
        found
    }
    /// The settled pre-mortem answer, exactly as typed, when it can name a risk: the operator's
    /// own or a delegated agent's, never "skip", "not sure" or a similar non-answer (#1010).
    pub fn pre_mortem(&self) -> Option<PreMortem<'_>> {
        let node = self.state["nodes"]
            .as_array()?
            .iter()
            .find(|n| n["id"] == ledger::PRE_MORTEM && n["status"] == "settled")?;
        let operator = node["authority"] == "user";
        let answer = node["answer"]
            .as_str()
            .filter(|_| operator || node["authority"] == "delegated")?;
        let plain = answer
            .trim()
            .trim_end_matches(['.', '!'])
            .to_lowercase()
            .replace('\u{2019}', "'");
        let empty = [
            "",
            "skip",
            "skipped",
            "not sure",
            "unsure",
            "none",
            "nothing",
            "n/a",
            "no idea",
            "don't know",
            "i don't know",
            "idk",
            "no",
            "nope",
            "nothing comes to mind",
        ];
        (!empty.contains(&plain.as_str())).then_some(PreMortem {
            words: answer,
            operator,
        })
    }
    /// Whether the ledger already has a current question; looking must not replace it.
    pub fn has_current_question(&self) -> bool {
        !self.state["current_question"].is_null()
    }
    /// The ids of decisions still open.
    pub fn open(&self) -> Vec<String> {
        nodes(&self.state)
            .iter()
            .filter(|n| n["status"] == "unresolved")
            .filter_map(|n| n["id"].as_str().map(str::to_owned))
            .collect()
    }
}

fn resolved_unknown(node: &Value) -> bool {
    ledger::resolved_unknown(&ledger::Value::from(node.clone()))
}

fn nodes(state: &Value) -> Vec<Value> {
    state["nodes"].as_array().cloned().unwrap_or_default()
}

/// One saved finding: a receipt's fields, or a plain evidence line as `observed`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Receipt {
    checked: String,
    observed: String,
    at: String,
    check: String,
}

/// Every finding in the ledger, in ledger order, without repeats. The confirmed goal's own
/// evidence records where the operator's words came from, not the repository, and superseded nodes
/// are history, so neither counts.
fn receipts(state: &Value, include_facts: bool) -> Vec<Receipt> {
    let mut found: Vec<Receipt> = Vec::new();
    let all = nodes(state);
    let counts = |n: &&Value| n["status"] != "superseded" && n["id"] != state["origin"];
    for node in all.iter().filter(counts) {
        for entry in node["evidence"].as_array().into_iter().flatten() {
            // Delegation copies receipts, not new findings. Format each through its fact owner.
            let fact = if node["kind"] == "fact" {
                Some(node)
            } else {
                all.iter().filter(counts).find(|n| {
                    n["kind"] == "fact"
                        && n["evidence"]
                            .as_array()
                            .is_some_and(|entries| entries.contains(entry))
                })
            };
            if fact.is_some_and(resolved_unknown) || (!include_facts && fact.is_some()) {
                continue;
            }
            let field = |key: &str| entry[key].as_str().unwrap_or("").to_owned();
            let mut receipt = match entry {
                Value::String(line) => Receipt {
                    checked: String::new(),
                    observed: line.clone(),
                    at: String::new(),
                    check: String::new(),
                },
                _ => Receipt {
                    checked: field("checked"),
                    observed: field("observed"),
                    at: field("at"),
                    check: field("check"),
                },
            };
            if let Some(fact) = fact.filter(|n| !n["claim"].is_null()) {
                receipt
                    .observed
                    .push_str(&claim_suffix(&fact["claim"], fact.get("supported_by")));
            }
            add(&mut found, receipt);
        }
    }
    found
}

/// The displayed claim type, scope and limits, with support IDs when requested.
pub(super) fn claim_suffix(claim: &Value, supported_by: Option<&Value>) -> String {
    let mut text = format!(
        " ({}; scope: {}",
        claim["type"].as_str().unwrap_or(""),
        claim["scope"].as_str().unwrap_or("")
    );
    if let Some(limits) = claim["limits"].as_str() {
        text.push_str(&format!("; limits: {limits}"));
    }
    if let Some(support) = supported_by.and_then(Value::as_array) {
        text.push_str(&format!(
            "; supported by: {}",
            support
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    text.push(')');
    text
}

/// Adds `receipt` unless it says nothing or repeats one already in `found`.
fn add(found: &mut Vec<Receipt>, receipt: Receipt) {
    let seen = found
        .iter()
        .any(|r| (&r.checked, &r.observed) == (&receipt.checked, &receipt.observed));
    if !receipt.observed.trim().is_empty() && !seen {
        found.push(receipt);
    }
}

/// The receipt for one finding from a step that read `folder`.
fn receipt(found: &Found, at: &str, folder: &Path) -> Value {
    json!({
        "checked": found.checked, "at": at, "observed": found.observed,
        "check": checked_in(found, folder),
    })
}

/// How a step that read `folder` checked `found`, flagging a cited `path:line` that isn't there.
fn checked_in(found: &Found, folder: &Path) -> String {
    let how = format!("read-only file tools in {}", folder.display());
    match unfound(&found.checked, folder) {
        Some(why) => format!("{how}{UNFOUND}{why}"),
        None => how,
    }
}

/// Separates how a finding was checked from why its citation wasn't found in the folder.
pub const UNFOUND: &str = "; citation not found: ";

/// Append proposed facts without guessing types or duplicating ledger rules. A finding the ledger
/// refuses by name, and any finding that leans on one, is saved instead as an unknown that keeps its
/// words and the rule, so the rest of the reply stands and nothing is dropped unseen. A rule that
/// names no new finding is left for the ledger to refuse the whole reply.
fn facts(state: &mut Value, found: &[Found], folder: &Path) {
    let mut kept = found.to_vec();
    let mut left_out = vec![];
    loop {
        let mut trial = state.clone();
        append_facts(&mut trial, &kept, folder);
        let Err(why) = ledger::validate(&ledger::Value::from(trial.clone())) else {
            *state = trial;
            break;
        };
        let named = why
            .strip_prefix("node ")
            .or_else(|| why.strip_prefix("duplicate node id "))
            .and_then(|rest| rest.split_once(':'))
            .map(|(id, _)| id);
        let Some(at) = named.and_then(|id| kept.iter().rposition(|f| f.id == id)) else {
            *state = trial;
            break;
        };
        left_out.push((kept.remove(at), why));
    }
    let at = crate::calendar::now();
    for (f, why) in left_out {
        let taken: Vec<String> = nodes(state)
            .iter()
            .filter_map(|n| n["id"].as_str().map(str::to_owned))
            .collect();
        let scope = f.claim["scope"].as_str().unwrap_or(&f.checked);
        state["nodes"].as_array_mut().unwrap().push(json!({
            "id": unique_id(&format!("{}-left-out", f.id), &taken), "kind": "fact",
            "status": "settled", "prerequisites": [],
            "claim": {"type": "unknown", "scope": scope},
            "answer": format!(
                "This investigation has not established {}: the ledger refused it ({why}). Its words: {}",
                f.id, f.observed
            ),
            "authority": "evidence",
            "authority_source": "read-only investigation in Tinkery Shape",
            "evidence": [receipt(&f, &at, folder)],
        }));
    }
}

/// The one repair: an inference that cites another inference cites the observations under it
/// instead, each once, since support is transitive (round 8 dogfood: one such citation refused a
/// whole draft). Support with no inference in it is saved as written.
/// A finding re-sent under a saved fact's id, with the same check, answer, support and contradiction
/// (and the same claim, though an observation may restate its scope), cites that fact and is not
/// appended again; it never feeds the support repair.
fn append_facts(state: &mut Value, found: &[Found], folder: &Path) {
    let at = crate::calendar::now();
    let ids = |support: Option<&Value>| -> Vec<String> {
        support
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let mut cited: BTreeMap<String, (bool, Vec<String>)> = BTreeMap::new();
    for node in state["nodes"].as_array().into_iter().flatten() {
        let id = node["id"].as_str().unwrap_or_default().to_owned();
        let inference = node["claim"]["type"] == "inference";
        cited.insert(id, (inference, ids(node.get("supported_by"))));
    }
    // Round 24 dogfood: a step re-sent two saved findings word for word under their ids.
    let repeat = |f: &Found| {
        state["nodes"].as_array().into_iter().flatten().any(|n| {
            let unscoped = |claim: &Value| {
                let mut claim = claim.clone();
                claim.as_object_mut().map(|c| c.remove("scope"));
                claim
            };
            let same_claim = n["claim"] == f.claim
                || (f.claim["type"] == "observation"
                    && unscoped(&n["claim"]) == unscoped(&f.claim));
            n["id"] == f.id.as_str()
                && n["kind"] == "fact"
                && same_claim
                && n["answer"] == f.observed.as_str()
                && n.get("supported_by") == f.supported_by.as_ref()
                && n.get("contradicts") == f.contradicts.as_ref()
                && n["evidence"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|e| e["checked"] == f.checked.as_str())
        })
    };
    let found: Vec<&Found> = found.iter().filter(|f| !repeat(f)).collect();
    for f in &found {
        let inference = f.claim["type"] == "inference";
        cited.insert(f.id.clone(), (inference, ids(f.supported_by.as_ref())));
    }
    /// Pushes the observations under `id` onto `out`, once each. An inference on the current
    /// `path` (a cycle or a self-cite) is pushed as written, for the ledger to refuse.
    fn under(
        id: &str,
        cited: &BTreeMap<String, (bool, Vec<String>)>,
        out: &mut Vec<String>,
        path: &mut Vec<String>,
        done: &mut Vec<String>,
    ) {
        match cited.get(id) {
            Some((true, support)) if !path.iter().any(|p| p == id) => {
                if done.iter().any(|d| d == id) {
                    return;
                }
                path.push(id.to_owned());
                for s in support {
                    under(s, cited, out, path, done);
                }
                path.pop();
                done.push(id.to_owned());
            }
            _ if !out.iter().any(|o| o == id) => out.push(id.to_owned()),
            _ => {}
        }
    }
    for f in found {
        let mut node = json!({
            "id": f.id, "kind": "fact", "status": "settled", "prerequisites": [],
            "claim": f.claim, "answer": f.observed, "authority": "evidence",
            "authority_source": "read-only investigation in Tinkery Shape",
            "evidence": [receipt(f, &at, folder)],
        });
        if let Some(support) = &f.supported_by {
            let listed = ids(Some(support));
            let chained = f.claim["type"] == "inference"
                && listed.len() == support.as_array().map_or(0, Vec::len)
                && listed
                    .iter()
                    .any(|id| cited.get(id).is_some_and(|(inf, _)| *inf));
            node["supported_by"] = if chained {
                let (mut out, mut path, mut done) = (vec![], vec![f.id.clone()], vec![]);
                for id in &listed {
                    under(id, &cited, &mut out, &mut path, &mut done);
                }
                json!(out)
            } else {
                support.clone()
            };
        }
        if let Some(target) = &f.contradicts {
            node["contradicts"] = target.clone();
        }
        state["nodes"].as_array_mut().unwrap().push(node);
    }
}

/// The seed's `## Evidence and uncertainty` section: `found`, grouped by how it was checked, each on one
/// line with its words unchanged and its whitespace collapsed, so nothing in a finding can start a
/// heading. Lists attributable reported read paths, not inferred or independently verified origins;
/// missing methods, missing citations and failed citation checks remain explicit gaps.
fn today(found: &[Receipt]) -> String {
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = String::from("## Evidence and uncertainty\n");
    let mut paths = std::collections::BTreeSet::new();
    let mut unattributed = false;
    for receipt in found {
        let reads = receipt.check.starts_with("read-only file tools in ")
            && !receipt.check.contains(UNFOUND);
        if reads && let Some(cited) = citations::paths(&receipt.checked) {
            paths.extend(cited);
        } else {
            unattributed = true;
        }
    }
    text.push_str("Grounded in:\n");
    if paths.is_empty() {
        text.push_str("- No attributable read paths are known.\n");
    } else {
        for path in paths {
            text.push_str(&format!("- {path}\n"));
        }
    }
    text.push_str("\nProvenance unavailable: reported reads do not verify filesystem origins or unrecorded reads.");
    if unattributed {
        text.push_str(" Some recorded findings have no attributable read path.");
    }
    text.push_str("\n\n");
    if found.is_empty() {
        text.push_str(NOTHING_FOUND);
        text.push('\n');
        return text;
    }
    let mut group: Option<&str> = None;
    for r in found {
        if group != Some(r.check.as_str()) {
            group = Some(r.check.as_str());
            text.push_str(&if r.check.trim().is_empty() {
                "Checked:\n".to_owned()
            } else {
                format!("Checked by {}:\n", one_line(&r.check))
            });
        }
        let date =
            r.at.get(..10)
                .map(|d| format!(" (observed {d})"))
                .unwrap_or_default();
        text.push_str(&match r.checked.trim() {
            "" => format!("- {}{date}\n", one_line(&r.observed)),
            checked => format!("- {}: {}{date}\n", one_line(checked), one_line(&r.observed)),
        });
    }
    text
}

/// What the seed's evidence section says when no step recorded a finding.
pub const NOTHING_FOUND: &str = "- Nothing was recorded: no step said what it checked, so this seed isn't grounded in a repository.";

/// Prose-field instructions and bundled section guidance, without conflicting artifact directions.
/// The reference is verbatim from Seed Me c9d766760dbeac0c05c92108165f9e968bec0a66.
/// No installed skill or helper is read.
pub fn contract() -> Result<String, Refusal> {
    seed_reply::instructions(include_str!("../seed_me/seed-contract.txt"))
}

/// A ledger rule the reply's own proposal broke; see [`Refusal::Rule`]. The ledger's
/// `node ID: ` naming is decoded here, once.
fn rejected(reason: String) -> Refusal {
    Refusal::Rule(
        match reason
            .strip_prefix("node ")
            .and_then(|named| named.split_once(": "))
        {
            Some((node, rule)) => Rule {
                node: Some(node.into()),
                rule: rule.into(),
            },
            None => Rule {
                node: None,
                rule: reason,
            },
        },
    )
}

/// Check a reply-built `state` against the ledger's rules before any write, so a broken rule is
/// the reply's and never a storage failure.
fn reply_fits(state: &Value) -> Result<(), Refusal> {
    ledger::validate(&ledger::Value::from(state.clone()))
        .map(drop)
        .map_err(rejected)
}

/// Repair one check of the exact displayed draft `seed` with the operator's `words`, without a
/// model. Every refusal, a stale version included, is Tinkery's reason in plain words.
pub(crate) fn repair_check(
    session: &Path,
    expected: u64,
    seed: &str,
    edit: (&ledger::DraftCheck, ledger::CheckMethod, &str),
    actor: Actor<'_>,
) -> Result<(), Refusal> {
    ledger::repair_check(session, expected, seed, edit, actor).map_err(Refusal::Refused)
}

fn not_saved(reason: String) -> Refusal {
    published(ledger::PublishError::from(reason))
}

/// A refusal from Tinkery's own ledger, which saved nothing; it never credits Seed Me. An
/// unknown save is no refusal: it asks the operator to look before trying again.
fn published(error: ledger::PublishError) -> Refusal {
    let reason = error.to_string();
    let first = |text: &str| text.lines().next().unwrap_or("").to_owned();
    match error.save_state {
        ledger::SaveState::NotSaved if error.stale() => Refusal::Stale,
        ledger::SaveState::NotSaved => {
            Refusal::Refused(format!("Tinkery refused: {}", first(&reason)))
        }
        ledger::SaveState::Unknown => Refusal::Refused(format!(
            "This may or may not have saved ({}). Reopen this session to see what it holds before trying again.",
            match &error.kind {
                ledger::PublishKind::Unverified(cause) => first(cause),
                _ => first(&reason),
            }
        )),
    }
}

/// Read `session`'s editable ledger at one version, without writing.
pub fn read(session: &Path) -> Result<Ledger, Refusal> {
    let unreadable =
        |reason: String| Refusal::Refused(format!("Cannot read this session: {reason}"));
    let saved = ledger::load(session).map_err(unreadable)?;
    let state = ledger::editable(&saved).map_err(unreadable)?;
    let version = saved["version"]
        .counter()
        .ok_or_else(|| unreadable("the ledger has no usable version".into()))?;
    Ok(Ledger {
        version,
        state: state.to_json().map_err(unreadable)?,
    })
}

/// Publish `state` as the change from `expected`; returns the new version.
fn publish(session: &Path, expected: u64, reason: &str, state: &Value) -> Result<u64, Refusal> {
    publish_at(
        session,
        expected,
        reason,
        state,
        &publication_time(SystemTime::now())?,
    )
}

fn publish_at(
    session: &Path,
    expected: u64,
    reason: &str,
    state: &Value,
    at: &str,
) -> Result<u64, Refusal> {
    // Shape edits sorted serde_json maps, just as the former helper input did.
    let state = ledger::Value::from(state.clone());
    let saved = ledger::publish(
        session,
        &state,
        &ledger::Value::Int(expected.into()),
        &reason.into(),
        None,
        at,
    )
    .map_err(published)?;
    // The ledger is saved by now, so an unusable version must not read as "not saved".
    let unknown = |reason: String| {
        published(ledger::PublishError::said(
            reason,
            ledger::SaveState::Unknown,
        ))
    };
    saved["version"]
        .counter()
        .ok_or_else(|| unknown("the saved ledger has no usable version".into()))
}

fn publication_time(time: SystemTime) -> Result<String, Refusal> {
    time.duration_since(UNIX_EPOCH)
        .map_err(|e| not_saved(e.to_string()))?;
    let (stamp, nanos) = crate::calendar::utc(time, ':');
    let micros = nanos / 1000;
    let fraction = if micros == 0 {
        String::new()
    } else {
        format!(".{micros:06}")
    };
    Ok(format!("{stamp}{fraction}+00:00"))
}

#[cfg(test)]
mod answer_actions_tests;
#[cfg(test)]
mod citation_tests;
#[cfg(test)]
mod prerequisite_tests;
#[cfg(test)]
mod publication_tests;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod resolution_tests;
#[cfg(test)]
mod sequence_tests;
#[cfg(test)]
mod typed_tests;

/// The operator's own words, as an agent relays them, and where the operator typed them. The origin
/// is a caller's claim, never verified; the file's SHA-256 is kept so the record names its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relay {
    words: String,
    place: String,
    sha256: String,
}

impl Relay {
    /// The operator's exact words.
    pub fn words(&self) -> &str {
        &self.words
    }

    /// Read a small JSON file `{"words", "where"}` with both fields non-blank, as tink-sdlc's
    /// `--relayed FILE` does. Creates and repairs nothing.
    pub fn read(path: &Path) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            words: String,
            #[serde(rename = "where")]
            place: String,
        }
        let bad = || {
            "--relayed must name a JSON file {\"words\": the operator's exact words, \"where\": \
             where they typed them}, at most 16 KiB; nothing was saved."
                .to_string()
        };
        // The caller names this file on the command line; reading it blocks only that command.
        #[allow(clippy::disallowed_methods)]
        let bytes = std::fs::read(path).map_err(|_| bad())?;
        if bytes.len() > 16 * 1024 {
            return Err(bad());
        }
        let file: File = serde_json::from_slice(&bytes).map_err(|_| bad())?;
        if file.words.trim().is_empty() || file.place.trim().is_empty() {
            return Err(bad());
        }
        use sha2::Digest;
        Ok(Self {
            words: file.words,
            place: file.place,
            sha256: format!("{:x}", sha2::Sha256::digest(&bytes)),
        })
    }
}

/// Settle the open question `id` with the operator's `words`, exactly as typed, from the version
/// the operator saw (`expected`). Clears the current question. Returns the new version.
/// Refuses a question that isn't open or a stale version.
pub fn answer(
    session: &Path,
    expected: u64,
    id: &str,
    words: &str,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    settle(session, expected, id, words, actor, None)
}

/// Settle the open question `id` with the operator's relayed words, as the operator's own
/// answer: authority `user`, with a source that says an agent relayed them from where the
/// operator typed them and that the origin is unverified. Only a declared agent can relay.
pub fn answer_relayed(
    session: &Path,
    expected: u64,
    id: &str,
    relay: &Relay,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    settle(session, expected, id, &relay.words, actor, Some(relay))
}

fn settle(
    session: &Path,
    expected: u64,
    id: &str,
    words: &str,
    actor: Actor<'_>,
    relay: Option<&Relay>,
) -> Result<u64, Refusal> {
    if relay.is_some() && actor.authority() != "delegated" {
        return Err(Refusal::Refused(
            "--relayed is for an agent relaying the operator's words; launch with --operator agent. Nothing was saved.".into(),
        ));
    }
    if ledger::leaves_open(id, words) {
        return Err(Refusal::Refused(ledger::LEAVES_OPEN.into()));
    }
    let mut ledger = read(session)?;
    let node = ledger.state["nodes"]
        .as_array_mut()
        .and_then(|nodes| nodes.iter_mut().find(|n| n["id"] == id))
        .filter(|n| n["status"] == "unresolved")
        .ok_or_else(|| Refusal::Refused(format!("The question {id} is no longer open.")))?;
    node["status"] = "settled".into();
    node["answer"] = words.into();
    // The operator decided (2026-11-20, #914) that their relayed words are their own answer.
    node["authority"] = relay.map_or(actor.authority(), |_| "user").into();
    node["authority_source"] = match relay {
        Some(relay) => format!(
            "The operator's own words, relayed by the agent from {}; origin unverified.",
            relay.place.escape_debug()
        ),
        None => actor.reason("answered with these words in Tinkery Shape."),
    }
    .into();
    if let Some(context) = actor.context() {
        let evidence = node["evidence"]
            .as_array_mut()
            .ok_or_else(|| Refusal::Refused("Invalid answer evidence.".into()))?;
        let at = publication_time(SystemTime::now())?;
        evidence.push(match relay {
            Some(relay) => json!({"checked":ATTRIBUTION[1],
                "at":at, "observed":format!("relay file sha256 {}; typed at {}; relayed by {}", relay.sha256, relay.place, context.details())}),
            None => json!({"checked":ATTRIBUTION[0],
                "at":at, "observed":context.details()}),
        });
    }
    ledger.state["current_question"] = Value::Null;
    let reason = match relay {
        Some(_) => actor.reason(&format!(
            "relayed the operator's answer to {id} in Tinkery Shape."
        )),
        None => actor.reason(&format!("answered {id} in Tinkery Shape.")),
    };
    publish(session, expected, &reason, &ledger.state)
}

/// Publish an explicit deferral, delegation or replacement answer. Eligibility, required fields
/// and dependent reopening belong only to the ledger; a refusal preserves the displayed words.
pub fn respond(
    session: &Path,
    expected: u64,
    id: &str,
    action: &ledger::AnswerAction,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    let saved = ledger::respond(
        session,
        expected,
        id,
        action,
        &publication_time(SystemTime::now())?,
        actor,
    )
    .map_err(published)?;
    saved["version"].counter().ok_or_else(|| {
        Refusal::Refused(
            "The answer may have saved. Reopen the session before trying again.".into(),
        )
    })
}

/// Record `ask` and its findings checked in `folder`, from `expected`. The ledger refuses invalid
/// facts or prerequisites atomically and selects the ready question; a held question stays recorded.
/// Returns the new version.
pub fn ask(session: &Path, expected: u64, ask: &Ask, folder: &Path) -> Result<u64, Refusal> {
    let mut ledger = read(session)?;
    let taken: Vec<String> = nodes(&ledger.state)
        .iter()
        .filter_map(|n| n["id"].as_str().map(str::to_owned))
        .collect();
    let id = unique_id(&ask.id, &taken);
    resolutions(&mut ledger.state, ask.resolves.as_ref())?;
    facts(&mut ledger.state, &ask.found, folder);
    let mut node = json!({
        "id": id, "kind": "decision", "status": "unresolved",
        "prerequisites": ask.prerequisites.clone().unwrap_or_else(|| json!([])),
        "evidence": [], "owner": "User", "gate": ask.gate, "label": ask.label,
        "question": ask.question, "choices": ask.choices,
    });
    if let Some(support) = &ask.supported_by {
        node["supported_by"] = support.clone();
    }
    // Seed Me: a hard-to-undo question is published without its recommendation until the
    // operator answers or asks to see it, so the suggestion can't anchor their instinct.
    if let Some(recommendation) = ask.recommendation().filter(|_| !ask.hard()) {
        node["recommendation"] = recommendation.into();
    }
    let mut state = ledger::Value::from(ledger.state);
    ledger::queue_question(&mut state, ledger::Value::from(node)).map_err(rejected)?;
    ledger.state = state.to_json().map_err(not_saved)?;
    assume(&mut ledger.state, &ask.assumed);
    reply_fits(&ledger.state)?;
    publish(
        session,
        expected,
        &format!("Tinkery Shape's agent step drafted the next question, {id}."),
        &ledger.state,
    )
}

fn resolutions(state: &mut Value, links: Option<&Value>) -> Result<(), Refusal> {
    if let Some(links) = links {
        let mut proposed = ledger::Value::from(state.clone());
        ledger::resolve_unknowns(&mut proposed, &ledger::Value::from(links.clone()))
            .map_err(rejected)?;
        *state = proposed.to_json().map_err(not_saved)?;
    }
    Ok(())
}

/// Keep a flagged node's answer unchanged, publishing only the operator's review reason.
/// The ledger alone validates the target, reason and displayed version; no model runs.
pub fn keep(
    session: &Path,
    expected: u64,
    id: &str,
    reason: &str,
    actor: Actor<'_>,
) -> Result<(), Refusal> {
    ledger::revalidate(
        session,
        expected,
        id,
        reason,
        &publication_time(SystemTime::now())?,
        actor,
    )
    .map_err(published)
}

/// Record `recommendation` on open question `id`, from `expected`, once the operator asks to see
/// what a hard-to-undo question withheld. Returns the new version.
pub fn recommend(
    session: &Path,
    expected: u64,
    id: &str,
    recommendation: &str,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    let mut ledger = read(session)?;
    let node = ledger.state["nodes"]
        .as_array_mut()
        .and_then(|nodes| nodes.iter_mut().find(|n| n["id"] == id))
        .filter(|n| n["status"] == "unresolved")
        .ok_or_else(|| Refusal::Refused(format!("The question {id} is no longer open.")))?;
    node["recommendation"] = recommendation.into();
    publish(
        session,
        expected,
        &actor.reason(&format!(
            "asked to see the suggestion for {id} in Tinkery Shape."
        )),
        &ledger.state,
    )
}

/// What a drafting step reported beside the Tink's words: typed findings, defaults it chose
/// instead of asking, and unknowns its evidence resolves. None of it is an operator answer.
pub struct Reported<'a> {
    /// Typed findings, saved with their receipts.
    pub found: &'a [Found],
    /// Defaults chosen instead of asking, listed in the Tink as not confirmed by the operator.
    pub assumed: &'a [Assumption],
    /// Links from open unknowns to the settled nodes that cover them.
    pub resolves: Option<&'a Value>,
}

/// Add each new non-blank default to the ledger's `assumed` list, once by its text. Returns
/// whether the list changed. A default is never an answer and never the operator's, and a default
/// the operator objected to never comes back: their decision replaces it.
fn assume(state: &mut Value, defaults: &[Assumption]) -> bool {
    let objected: Vec<String> = nodes(state)
        .iter()
        .filter(|n| n["label"] == OBJECTION)
        .filter_map(|n| {
            n["gate"]
                .as_str()?
                .strip_prefix(OBJECTED)
                .map(str::to_owned)
        })
        .collect();
    let mut assumed = state["assumed"].as_array().cloned().unwrap_or_default();
    let before = assumed.len();
    for a in defaults.iter().filter(|a| {
        !a.text.trim().is_empty() && !a.why.trim().is_empty() && !objected.contains(&a.text)
    }) {
        if !assumed.iter().any(|known| known["text"] == a.text.as_str()) {
            assumed.push(json!({"text": a.text, "why": a.why}));
        }
    }
    let changed = assumed.len() != before;
    if changed {
        state["assumed"] = Value::Array(assumed);
    }
    changed
}

/// The operator objects to assuming `text`, from `expected`: it leaves the ledger's `assumed` list
/// and becomes an open decision, which blocks drafting until it's answered. Returns the new version.
/// Refuses an assumption that isn't recorded.
pub fn object(session: &Path, expected: u64, text: &str, actor: Actor<'_>) -> Result<u64, Refusal> {
    let mut ledger = read(session)?;
    let mut assumed = ledger.state["assumed"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let before = assumed.len();
    assumed.retain(|a| a["text"] != text);
    if assumed.len() == before {
        return Err(Refusal::Refused(
            "That assumption is no longer recorded.".into(),
        ));
    }
    ledger.state["assumed"] = Value::Array(assumed);
    let taken: Vec<String> = nodes(&ledger.state)
        .iter()
        .filter_map(|n| n["id"].as_str().map(str::to_owned))
        .collect();
    let id = unique_id(&format!("instead-of-{text}"), &taken);
    let node = json!({
        "id": id, "kind": "decision", "status": "unresolved", "prerequisites": [],
        "evidence": [], "owner": "User", "gate": format!("{OBJECTED}{text}"),
        "label": OBJECTION, "choices": null, "question": format!("You objected to assuming: {}. What should it be instead?", text.trim_end_matches('.')),
    });
    ledger.state["nodes"]
        .as_array_mut()
        .ok_or_else(|| Refusal::Refused("The session has no decisions list.".into()))?
        .push(node);
    publish(
        session,
        expected,
        &actor.reason(&format!(
            "objected to an assumption in Tinkery Shape; it is now {id}."
        )),
        &ledger.state,
    )
}

/// The operator asks for a change to seed draft `revision`, from `expected`: their `words`, exactly
/// as typed, become a settled decision with their authority, so the next drafting step redrafts
/// with it. Never confirms. Refuses words that leave the change open. Returns the new version.
pub fn change_draft(
    session: &Path,
    expected: u64,
    revision: &str,
    words: &str,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    let mut ledger = read(session)?;
    let taken: Vec<String> = nodes(&ledger.state)
        .iter()
        .filter_map(|n| n["id"].as_str().map(str::to_owned))
        .collect();
    let id = unique_id(&format!("change-to-{revision}"), &taken);
    if ledger::leaves_open(&id, words) {
        return Err(Refusal::Refused(
            "These words don't say what to change; nothing was saved.".into(),
        ));
    }
    let mut node = json!({
        "id": id, "kind": "decision", "status": "settled", "prerequisites": [],
        "evidence": [], "owner": "User", "gate": format!("Your change to Tink Contract draft {revision}"),
        "label": format!("{CHANGE} {revision}"),
        "choices": null, "question": format!("What do you want to change in Tink Contract draft {revision}?"),
        "answer": words, "authority": actor.authority(),
        "authority_source": actor.reason("asked for this change to the draft in Tinkery Shape."),
    });
    if let Some(context) = actor.context() {
        node["evidence"] = json!([{"checked":ATTRIBUTION[0],
            "at":publication_time(SystemTime::now())?, "observed":context.details()}]);
    }
    ledger.state["nodes"]
        .as_array_mut()
        .ok_or_else(|| Refusal::Refused("The session has no decisions list.".into()))?
        .push(node);
    publish(
        session,
        expected,
        &actor.reason(&format!(
            "asked for a change to seed draft {revision} in Tinkery Shape; it is {id}."
        )),
        &ledger.state,
    )
}

/// What an attribution receipt checked: who typed an answer, never something found in the work.
pub(super) const ATTRIBUTION: [&str; 2] = [
    "Caller-declared authorization, not authenticated identity",
    "Relayed operator words, origin unverified",
];

/// The label of a decision recorded from a change the operator asked for in a seed draft.
pub const CHANGE: &str = crate::seed_me::ready::CHANGE;

/// The label of a decision recorded from an objection to an assumption.
pub const OBJECTION: &str = "Instead of assuming";

/// The gate of an objection decision, followed by the assumption's exact text.
const OBJECTED: &str = "Choose instead of assuming: ";

/// With no current question, make the first open decision whose prerequisites are settled
/// current, from `expected`, so a decision already recorded is asked before any new one.
/// Returns the new version, or `None` when there's a current question or nothing is ready.
pub fn promote(session: &Path, expected: u64) -> Result<Option<u64>, Refusal> {
    let ledger = read(session)?;
    if ledger.version != expected {
        return Err(Refusal::Stale);
    }
    if !ledger.state["current_question"].is_null() {
        return Ok(None);
    }
    let Some(id) =
        ledger::next_question(&ledger::Value::from(ledger.state.clone())).map_err(not_saved)?
    else {
        return Ok(None);
    };
    let mut state = ledger.state;
    state["current_question"] = id.clone().into();
    publish(
        session,
        expected,
        &format!("Tinkery Shape asks the open decision {id} before any new one."),
        &state,
    )
    .map(Some)
}

/// Save a seed draft: `confirming` supplies named summary and prose fields, never headings or criteria. `checks`
/// are validated, stored and rendered only by Tinkery's ledger; no check is executed. Evidence
/// comes from saved findings and what this step `found` in `folder`, and accepted decisions from
/// `seed decisions` unchanged, in the canonical Full sequence with no wrapper headings.
/// Optional `resolves` links retire covered unknowns atomically with this step's findings.
/// Returns the revision label, from version `expected`.
/// Refuses a stale version, open decisions, a confirmed seed (never replaced), text that would
/// change the seed's structure, invalid records, missing complete success statements and secret-like findings.
/// IO failures after storing records can leave unconfirmed records, never a ready seed.
pub fn draft_seed(
    session: &Path,
    expected: u64,
    confirming: &Value,
    checks: &Value,
    reported: Reported,
    folder: &Path,
) -> Result<String, Refusal> {
    let Reported {
        found,
        assumed,
        resolves,
    } = reported;
    let mut ledger = read(session)?;
    if ledger.version != expected {
        return Err(Refusal::Stale);
    }
    let open = ledger.open();
    if !open.is_empty() {
        return Err(Refusal::Refused(format!(
            "Decisions are still open ({}), so no Tink was drafted.",
            open.join(", ")
        )));
    }
    let prose = seed_reply::prose(confirming)?;
    resolutions(&mut ledger.state, resolves)?;
    facts(&mut ledger.state, found, folder);
    let defaults = assume(&mut ledger.state, assumed);
    reply_fits(&ledger.state)?;
    let grounding = receipts(&ledger.state, true);
    let path = session.join(SEED);
    let previous =
        match crate::regular_file::read_text(&path, "seed-contract.md is not a regular file.") {
            Ok(existing) => Some(existing),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(Refusal::Refused(
                "Cannot read seed-contract.md. Check its text and read permission before retrying."
                    .into(),
            )),
        };
    let revision = match previous.as_deref() {
        Some(existing)
            if crate::seed_me::files::status(existing)
                == Some(crate::seed_me::files::Status::Draft) =>
        {
            let last = crate::seed_me::files::revision(existing)
                .and_then(|r| r.strip_prefix('r')?.parse::<u64>().ok())
                .unwrap_or(0);
            last + 1
        }
        Some(_) => {
            return Err(Refusal::Refused(
                "A Tink Contract already exists. Open it in Shape.".into(),
            ));
        }
        None => 1,
    };
    let records = ledger::Value::from(checks.clone());
    ledger::validate_new_draft_checks(ledger.goal().unwrap_or(""), &records).map_err(rejected)?;
    let rendered = ledger::checks_block(&records).map_err(not_saved)?;
    let version = if found.is_empty() && resolves.is_none() && !defaults {
        expected
    } else {
        publish(
            session,
            expected,
            "Shape recorded the seed step's typed findings.",
            &ledger.state,
        )?
    };
    let decisions =
        ledger::decisions_block(&ledger::load(session).map_err(not_saved)?).map_err(not_saved)?;
    let today = today(&grounding);
    let mut body = String::new();
    for section in Section::FULL {
        match section {
            Section::Acceptance => body.push_str(&rendered),
            Section::Decisions => {
                body.push_str(&decisions);
                body.push('\n');
            }
            Section::Assumed => {}
            Section::Evidence => {
                body.push_str(&today);
                body.push('\n');
            }
            section => {
                let name = section.prose().unwrap();
                let text = &prose.iter().find(|(field, _)| *field == name).unwrap().1;
                body.push_str(section.heading());
                body.push('\n');
                body.push_str(text);
                if !text.ends_with('\n') {
                    body.push('\n');
                }
                body.push('\n');
            }
        }
    }
    let title = ledger.state["goal"]
        .as_str()
        .and_then(|g| g.lines().next())
        .unwrap_or("");
    let date = crate::calendar::local_date();
    let text = format!(
        "{}\n# Seed: {title}\nrevision: r{revision}\ndate: {date}\n\n{body}",
        crate::seed_me::files::DRAFT
    );
    ledger::save_draft(session, version, previous.as_deref(), &records, &text)
        .map_err(not_saved)?;
    Ok(format!("r{revision}"))
}

/// Record a drafting review or teach-back against the displayed version and draft bytes.
/// The ledger preserves words unchanged; this never confirms or blocks a seed.
pub fn teach_back(
    session: &Path,
    expected: u64,
    revision: &str,
    seed: &str,
    record: &ledger::TeachBackRecord<'_>,
    actor: Actor<'_>,
) -> Result<u64, Refusal> {
    ledger::record_teach_back(
        session,
        expected,
        revision,
        seed,
        record,
        &publication_time(SystemTime::now())?,
        actor,
    )
    .map_err(published)
}

/// Confirm only the displayed seed bytes and ledger version, with the operator's words as source.
/// Stale inputs, practice sessions, open decisions and mismatched decisions refuse before saving.
pub fn confirm_seed(
    session: &Path,
    expected: u64,
    revision: &str,
    seed: &str,
    words: &str,
    actor: Actor<'_>,
) -> Result<(), Refusal> {
    if words.trim().is_empty() || words.contains(['\n', '\r']) {
        return Err(Refusal::Refused(
            "Tinkery needs your words on one line.".into(),
        ));
    }
    ledger::confirm_displayed_as(
        session,
        expected,
        revision,
        seed,
        words,
        &publication_time(SystemTime::now())?,
        actor,
    )
    .map(|_| ())
    .map_err(not_saved)
}

/// How the operator ends a session: the ledger's two end statuses. Either is for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The seed is confirmed and verified; the interview is finished.
    Completed,
    /// The operator stopped the interview; open questions stay recorded.
    Stopped,
}

/// End `session` through the ledger, after which it is read-only. Refuse completing a seed
/// Tinkery can't verify or a conflicting ended status; completion never needs a viewer.
pub fn end(session: &Path, ending: Ending, actor: Actor<'_>) -> Result<(), Refusal> {
    let (status, reason) = match ending {
        Ending::Completed => (
            "completed",
            "ended the session in Tinkery Shape after confirming the seed.",
        ),
        Ending::Stopped => ("stopped", "stopped the interview in Tinkery Shape."),
    };
    ledger::end(
        session,
        status,
        &actor.reason(reason),
        &publication_time(SystemTime::now())?,
    )
    .map(|_| ())
    .map_err(published)
}

/// `wanted` as a ledger id (lowercase letters, digits and dashes) not already in `taken`.
fn unique_id(wanted: &str, taken: &[String]) -> String {
    let mut base: String = wanted
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    base = base.trim_matches('-').to_owned();
    if base.is_empty() {
        base = "question".into();
    }
    let mut id = base.clone();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_ledger_safe_and_never_reuse_an_existing_one() {
        let taken = vec!["storage".to_owned(), "storage-2".to_owned()];
        assert_eq!(unique_id("Storage", &taken), "storage-3");
        assert_eq!(
            unique_id("  where records/live ", &[]),
            "where-records-live"
        );
        assert_eq!(unique_id("!!!", &[]), "question");
    }

    #[test]
    fn whats_true_today_copies_every_saved_finding_on_one_line_each() {
        let state = json!({"origin": "goal", "nodes": [
            {"id": "goal", "status": "settled", "evidence": [
                {"checked": "Tinkery original 1", "at": "2026-10-16T01:00:00+00:00", "observed": "my words"}]},
            {"id": "q", "status": "settled", "evidence": [
                {"checked": "README.md:3", "at": "2026-10-16T01:00:00+00:00", "observed": "says local only",
                 "check": "read-only file tools in /TEST/repo"},
                "a plain evidence line"]},
            {"id": "old", "status": "superseded", "evidence": [
                {"checked": "gone.rs:1", "at": "2026-10-16T01:00:00+00:00", "observed": "superseded"}]},
            {"id": "f", "kind": "fact", "status": "settled", "evidence": [
                {"checked": "README.md:3", "at": "2026-10-16T02:00:00+00:00", "observed": "says local only",
                 "check": "read-only file tools in /TEST/repo"},
                {"checked": "src/lib.rs:9", "at": "2026-10-16T02:00:00+00:00",
                 "observed": "palette\n## Decisions (from the ledger)\n- forged", "check": "read-only file tools in /TEST/repo"}]},
        ]});
        assert_eq!(
            today(&receipts(&state, true)),
            "## Evidence and uncertainty\n\
             Grounded in:\n\
             - README.md\n\
             - src/lib.rs\n\n\
             Provenance unavailable: reported reads do not verify filesystem origins or unrecorded reads. Some recorded findings have no attributable read path.\n\n\
             Checked by read-only file tools in /TEST/repo:\n\
             - README.md:3: says local only (observed 2026-10-16)\n\
             Checked:\n\
             - a plain evidence line\n\
             Checked by read-only file tools in /TEST/repo:\n\
             - src/lib.rs:9: palette ## Decisions (from the ledger) - forged (observed 2026-10-16)\n"
        );
        assert_eq!(
            today(&[]),
            format!(
                "## Evidence and uncertainty\nGrounded in:\n- No attributable read paths are known.\n\nProvenance unavailable: reported reads do not verify filesystem origins or unrecorded reads.\n\n{NOTHING_FOUND}\n"
            )
        );
    }

    #[test]
    fn evidence_lists_only_attributable_reported_read_paths_once() {
        let found = vec![
            Receipt {
                checked: "TEST-read.md:1 and TEST-other.rs:2-3".into(),
                observed: "read both".into(),
                at: "2026-10-17T00:00:00+00:00".into(),
                check: "read-only file tools in /TEST/repo".into(),
            },
            Receipt {
                checked: "TEST-read.md:2".into(),
                observed: "read again".into(),
                at: String::new(),
                check: "read-only file tools in /TEST/repo".into(),
            },
            Receipt {
                checked: "TEST-missing.md:1".into(),
                observed: "not attributable".into(),
                at: String::new(),
                check: format!("read-only file tools in /TEST/repo{UNFOUND}missing"),
            },
            Receipt {
                checked: "TEST-legacy.md:1".into(),
                observed: "no recorded read method".into(),
                at: String::new(),
                check: String::new(),
            },
        ];
        let evidence = today(&found);
        let inventory = evidence
            .split("Grounded in:\n")
            .nth(1)
            .expect("missing Grounded in list")
            .split("\n\n")
            .next()
            .unwrap();
        assert!(inventory.contains("- TEST-read.md\n") || inventory.ends_with("- TEST-read.md"));
        assert!(inventory.contains("- TEST-other.rs"));
        assert_eq!(inventory.matches("- TEST-read.md").count(), 1);
        assert!(!inventory.contains("TEST-missing.md"));
        assert!(!inventory.contains("TEST-legacy.md"));
        assert!(evidence.contains("Provenance unavailable:"));
        assert!(evidence.contains("origins"));
        assert!(evidence.contains("no attributable read path"));
    }

    #[test]
    fn evidence_names_unknown_grounding_instead_of_inventing_paths() {
        for found in [
            vec![],
            vec![Receipt {
                checked: "by eye".into(),
                observed: "TEST claim".into(),
                at: String::new(),
                check: String::new(),
            }],
        ] {
            let evidence = today(&found);
            assert!(
                evidence.contains("Grounded in:\n- No attributable read paths are known.\n"),
                "{evidence}"
            );
            assert!(evidence.contains("Provenance unavailable:"), "{evidence}");
        }
    }

    #[test]
    fn a_cited_line_that_is_not_in_the_folder_is_flagged() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("src")).unwrap();
        std::fs::write(folder.path().join("src/lib.rs"), "one\ntwo\nthree\n").unwrap();
        let outside = folder
            .path()
            .parent()
            .unwrap()
            .join("tinkery-TEST-outside.rs");
        std::fs::write(&outside, "one\n").unwrap();
        let why = |checked: &str| unfound(checked, folder.path());
        assert_eq!(why("src/lib.rs:3"), None);
        assert_eq!(why("read src/lib.rs:2-3 and grep"), None);
        assert_eq!(
            why("the README, by eye"),
            None,
            "not a citation, so not judged"
        );
        assert_eq!(
            why("src/lib.rs:2-4").as_deref(),
            Some("src/lib.rs has 3 lines, not 4")
        );
        assert_eq!(
            why("src/lib.rs:9").as_deref(),
            Some("src/lib.rs has 3 lines, not 9")
        );
        assert_eq!(
            why("src/gone.rs:1").as_deref(),
            Some("src/gone.rs isn't in the folder")
        );
        assert_eq!(
            why("../tinkery-TEST-outside.rs:1").as_deref(),
            Some("../tinkery-TEST-outside.rs is outside the folder")
        );
        let found = |checked: &str| Found {
            id: "TEST-fact".into(),
            claim: serde_json::json!({"type":"observation","scope":"TEST file"}),
            supported_by: None,
            contradicts: None,
            checked: checked.into(),
            observed: "seen".into(),
        };
        let how = format!("read-only file tools in {}", folder.path().display());
        assert_eq!(checked_in(&found("src/lib.rs:1"), folder.path()), how);
        assert_eq!(
            checked_in(&found("src/lib.rs:9"), folder.path()),
            format!("{how}{UNFOUND}src/lib.rs has 3 lines, not 9")
        );
        std::fs::remove_file(outside).unwrap();
    }
}
