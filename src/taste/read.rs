//! Result snapshots from API 1 status and each run's recorded PR. No handoff prose, branch or
//! title supplies a PR; missing identities never borrow a goal or old success. No writes or decisions.

use super::{evidence, links};
use crate::github;
use crate::{
    sdlc::{self, DEADLINE},
    seed_me::runs::{self, Goal},
};
use serde_json::Value;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// An absent receipt set cannot establish checks or gate obligations at this root.
const MISSING_RECEIPTS: &str = "unknown: receipts not found here";

/// Where one condition stands. Decisions match on this; the words are only for display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Check {
    Pass,
    PassRecheck,
    Fail,
    Stale,
    /// A GitHub check that hasn't finished.
    Pending,
    NotSuccessful,
    /// An active human check reported pending for a known result.
    AwaitingHuman,
    MatchingEvidenceMissing,
    AttestationEvidenceMissing,
    InspectExternally,
    NotActivated,
    RevisionUnknown,
    FailureRevisionDiffers,
    EvidenceUnavailable,
    NoneReported,
    ReceiptsMissing,
}

impl Check {
    /// The exact words shown and copied for this state.
    fn word(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::PassRecheck => "pass (may need recheck)",
            Self::Fail => "fail",
            Self::Stale => "stale",
            Self::Pending => "pending",
            Self::NotSuccessful => "pending (not a successful check)",
            Self::AwaitingHuman | Self::MatchingEvidenceMissing => {
                "pending (matching evidence missing)"
            }
            Self::AttestationEvidenceMissing => "pending (attestation evidence missing)",
            Self::InspectExternally => "pending (inspect externally)",
            Self::NotActivated => "pending (not activated)",
            Self::RevisionUnknown => "pending (result revision unknown)",
            Self::FailureRevisionDiffers => "pending (failure revision unknown or different)",
            Self::EvidenceUnavailable => "pending (evidence unavailable)",
            Self::NoneReported => "unknown (none reported)",
            Self::ReceiptsMissing => MISSING_RECEIPTS,
        }
    }
}

impl std::fmt::Display for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.word())
    }
}

/// Who owns an item's evidence; never an acceptance claim. Decisions match on this; the words
/// are only for display and copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    /// A source completion condition checked by tink-sdlc's verification.
    Automated,
    /// A source completion condition not yet activated.
    Proposed,
    /// A source completion condition the operator attests.
    Human,
    /// A source completion condition checked by hand.
    Manual,
    /// One GitHub PR-head check.
    GitHubCheck,
    /// GitHub's report that it has no PR-head checks.
    GitHub,
    /// The independent review Taste cannot see.
    Review,
    /// Earlier operator verdicts that do not identify this result.
    Verdict,
}

impl std::fmt::Display for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Automated => "automated",
            Self::Proposed => "proposed check",
            Self::Human => "human attestation",
            Self::Manual => "manual check",
            Self::GitHubCheck => "GitHub check",
            Self::GitHub => "GitHub",
            Self::Review => "review, not acceptance",
            Self::Verdict => "operator verdict, not approval",
        })
    }
}

/// One action the operator still owes. Decisions match on this; the words are only for display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Gate {
    /// A stage decision the source reports as not approved.
    Stage {
        stage: sdlc::Stage,
        status: sdlc::GateStatus,
    },
    /// A human attestation still owed, or a given one that may need recheck.
    Attestation { label: String, recheck: bool },
}

impl std::fmt::Display for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stage { stage, status } => {
                let action = match stage {
                    sdlc::Stage::Problem => "review the problem",
                    sdlc::Stage::Specification => "review the specification",
                    sdlc::Stage::Plan => "approve the plan",
                    sdlc::Stage::Other(_) => "review the decision externally",
                };
                match status {
                    sdlc::GateStatus::Stale if *stage == sdlc::Stage::Plan => {
                        f.write_str("re-approve the plan")
                    }
                    sdlc::GateStatus::ChangesRequested => write!(f, "revise and {action}"),
                    _ => f.write_str(action),
                }
            }
            Self::Attestation {
                label,
                recheck: true,
            } => write!(f, "may need recheck: {label}"),
            Self::Attestation { label, .. } => f.write_str(label),
        }
    }
}

/// One condition or observation, never an aggregate verdict.
#[derive(Clone, Debug)]
pub(super) struct Item {
    /// Exact source expectation or check name.
    pub(super) label: String,
    /// Where the condition stands, with any honest gap.
    pub(super) state: Check,
    /// Evidence owner, not an acceptance claim.
    pub(super) owner: Owner,
    /// Original evidence, available by scrolling and in the external handoff.
    pub(super) evidence: String,
}

/// One run/result relationship, frozen at a deliberate read.
#[derive(Clone, Debug)]
pub(super) struct ResultRow {
    /// Source-owned run instance, not its display slug.
    pub(super) id: String,
    /// Safe run locator inside the named checkout.
    pub(super) slug: String,
    /// Exact saved goal, only from the shared seed join.
    pub(super) goal: Goal,
    /// Canonical explicit PR URL; never inferred from a branch.
    pub(super) url: Result<github::PrUrl, links::PrGap>,
    /// The PR's title from GitHub, shown as what was built; absent means unknown.
    pub(super) title: Option<String>,
    /// Current PR head or the local receipt's exact checked commit; absent means unknown.
    pub(super) head: Option<String>,
    /// GitHub explicitly reported a merged PR; never an acceptance claim.
    pub(super) merged: bool,
    /// A checked local result, a refusal of that local claim, or a PR-only result.
    pub(super) local: Result<Option<super::preview::Local>, String>,
    /// Exact-head declaration, or an honest absence/read refusal.
    pub(super) preview: Result<Option<super::preview::Spec>, String>,
    /// This open run expects a checked worker commit before asking for a verdict.
    pub(super) worker_result: bool,
    /// Source-reported judgments still pending for this unaccepted candidate.
    pub(super) pending_attestations: Vec<String>,
    /// Snapshot identity of the imported seed, not approval.
    pub(super) seed: String,
    /// Imported conditions and source observations, separately labelled.
    pub(super) items: Vec<Item>,
    /// No verification, decisions or checklist marks were reported at the read root.
    pub(super) receipts_missing: bool,
    /// Plain actions still owed, including human attestations.
    pub(super) gates: Vec<Gate>,
    /// Unresolved source problems, not concealed by other successes.
    pub(super) gaps: Vec<String>,
    /// The source reported failed verification, so no verdict is awaited yet.
    pub(super) verification_failed: bool,
    /// Whether a verdict covers this exact head; unavailable records stay unknown.
    pub(super) labelled: Option<bool>,
    /// Words of the latest rejection only when it identifies this local candidate.
    pub(super) rejection: Option<super::label::Verdict>,
}

impl ResultRow {
    /// A checked local result, independently of whether it declares a preview.
    pub(super) fn local(&self) -> Option<&super::preview::Local> {
        self.local.as_ref().ok().and_then(Option::as_ref)
    }

    /// Freeze the known source for an explicit preview; a PR gap never becomes a guessed URL.
    pub(super) fn preview_source(&self) -> Option<super::preview::Source> {
        if let Some(local) = self.local() {
            return Some(super::preview::Source::Local(Box::new(local.clone())));
        }
        Some(super::preview::Source::GitHub {
            url: self.url.as_ref().ok()?.clone(),
            head: self.head.clone()?,
        })
    }

    /// The owed actions in source order, joined for copies.
    pub(super) fn gates_owed(&self) -> String {
        let words: Vec<_> = self.gates.iter().map(Gate::to_string).collect();
        words.join("; ")
    }

    /// Only a checked worker result is eligible for a human judgment.
    pub(super) fn worker_blocked(&self) -> bool {
        self.worker_result && self.head.is_none()
    }

    /// Only a known PR or checked local result can supply a preview declaration.
    pub(super) fn preview(&self) -> Result<Option<&super::preview::Spec>, &str> {
        if self.local.as_ref().map_err(String::as_str)?.is_none() {
            self.url.as_ref().map_err(|gap| gap.next)?;
        }
        self.preview
            .as_ref()
            .map(Option::as_ref)
            .map_err(String::as_str)
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("Run report missing {key}; read again after repairing the source."))
}

fn local(root: &Path, parsed: &sdlc::Run, row: &mut ResultRow) -> Result<(), String> {
    use sdlc::{CheckStatus as C, GateStatus as G, MethodGap as M, Verification as V};
    let run = &parsed.data;
    let verification = run
        .get("verification")
        .ok_or("Verification report missing.")?;
    let gates = parsed.gates.as_ref().ok_or("Run report missing gates.")?;
    let checklist = parsed
        .checklist
        .as_ref()
        .ok_or("Run report missing completion conditions.")?;
    let no_decisions = parsed
        .decisions
        .as_ref()
        .ok_or("Run decisions unreadable.")?
        .is_empty();
    row.receipts_missing = verification.is_null()
        && no_decisions
        && checklist
            .iter()
            .all(|item| matches!(item.mark, Ok(None) | Err(sdlc::MarkGap::Missing)))
        && gates.iter().all(|gate| gate.status.is(G::Pending));
    if row.receipts_missing {
        row.gaps.push(format!("{MISSING_RECEIPTS}; name the checkout holding this run's receipts with --sdlc-root and read again. No other checkout was searched."));
    }
    let exact = parsed
        .receipt_head
        .as_ref()
        .is_some_and(|head| Some(head.as_str()) == row.head.as_deref());
    let current = parsed.receipt_current;
    let mut all_gates = Vec::new();
    for gate in gates {
        let status = gate
            .status
            .as_str()
            .ok_or("Run report missing status; read again after repairing the source.")?;
        let known = gate.status.known().ok_or("Unknown gate status.")?;
        let owed = Gate::Stage {
            stage: gate.stage.ok_or("Gate stage missing.")?,
            status: known,
        };
        if row.receipts_missing {
            row.gaps.push(format!(
                "Gate source reported {status}: {owed}. Obligation {MISSING_RECEIPTS}."
            ));
        } else if known != G::Approved {
            all_gates.push(owed);
        }
    }
    row.gates = all_gates;
    match parsed.verification.known() {
        Some(V::Failed) => {
            row.verification_failed = true;
            row.gaps.push(
                "Verification failed; inspect the run log externally before reviewing again."
                    .into(),
            );
        }
        Some(V::Interrupted) => row.gaps.push(
            "Verification interrupted; inspect the log and finish verification externally.".into(),
        ),
        Some(V::Running) => row
            .gaps
            .push("Verification is still running; no settled local pass is claimed.".into()),
        _ => {}
    }
    if checklist.is_empty() {
        row.gaps
            .push("Completion evidence missing: no conditions reported by this run.".into());
    }
    for record in checklist {
        let item = &record.data;
        if record.method == Err(M::NoAutomatic) {
            return Err("Check method missing.".into());
        }
        let attestation = sdlc::Attestation::read(record)?;
        let human = matches!(attestation, sdlc::Attestation::Operator { .. });
        let automatic = match record.method {
            Err(M::NoProof { .. } | M::NoAutomatic) => {
                return Err(
                    "Run report missing proof; read again after repairing the source.".into(),
                );
            }
            Ok(proof) => proof == sdlc::Proof::Automated,
            Err(M::Disagrees { automatic }) => automatic,
        };
        if automatic && item["operator_attestation"] == true {
            return Err("Automated check also claims to require operator attestation.".into());
        }
        if record.method.is_err() {
            return Err("Check method conflicts with proof.".into());
        }
        let label = text(item, "verify")?.to_owned();
        let status = record
            .status
            .as_str()
            .ok_or("Run report missing status; read again after repairing the source.")?;
        let known = record
            .status
            .known()
            .ok_or("Unknown completion condition status.")?;
        let recheck = record.needs_recheck?;
        let mark = match &record.mark {
            Ok(mark) => mark.as_ref().unwrap_or(&Value::Null),
            Err(sdlc::MarkGap::Missing) => return Err("Check evidence missing.".into()),
            Err(sdlc::MarkGap::Unreadable) => return Err("Check evidence unreadable.".into()),
        };
        let pending = record.pending?;
        let automatic_evidence =
            automatic.then(|| evidence::automated(root, &row.slug, parsed, record));
        let old_pass = known == C::Passed
            || (automatic && parsed.receipt_result.is(sdlc::ReceiptResult::Passed));
        let state = match known {
            _ if row.receipts_missing => Check::ReceiptsMissing,
            _ if pending => Check::NotActivated,
            C::Passed if !automatic && mark["evidence"].as_str().is_none() => {
                Check::AttestationEvidenceMissing
            }
            _ if row.head.is_none() => Check::RevisionUnknown,
            _ if old_pass && (!exact || !current) => Check::Stale,
            C::Passed if automatic_evidence.as_ref().is_some_and(Result::is_err) => {
                Check::EvidenceUnavailable
            }
            C::Passed if !automatic && recheck => Check::PassRecheck,
            C::Passed => Check::Pass,
            C::Failed if exact => Check::Fail,
            C::Failed => Check::FailureRevisionDiffers,
            C::Pending if human => Check::AwaitingHuman,
            C::Pending | C::Unknown => Check::MatchingEvidenceMissing,
        };
        if let sdlc::Attestation::Operator { owed, recheck } = attestation
            && !row.receipts_missing
            && (owed || recheck)
        {
            row.gates.push(Gate::Attestation {
                label: label.clone(),
                recheck,
            });
        }
        let evidence = if pending {
            item["prerequisite"].as_str().map_or_else(
                || "No run recorded".into(),
                |why| format!("Needed before running: {why}"),
            )
        } else if let Some(evidence) = automatic_evidence {
            match evidence {
                Ok(pointer) if old_pass && (!exact || !current) => {
                    format!("Earlier verification (history): {pointer}")
                }
                Ok(pointer) => pointer,
                Err(why) => format!("Evidence unresolved: {why}"),
            }
        } else {
            mark["evidence"]
                .as_str()
                .unwrap_or(if human {
                    "No operator evidence recorded"
                } else {
                    "No manual evidence recorded"
                })
                .to_owned()
        };
        let evidence = if human && item.get("operator_attestation").is_none() && mark.is_null() {
            format!("older record, no sign-off recorded; {evidence}")
        } else {
            evidence
        };
        row.items.push(Item {
            label,
            state,
            owner: if automatic {
                Owner::Automated
            } else if pending {
                Owner::Proposed
            } else if human {
                Owner::Human
            } else {
                Owner::Manual
            },
            evidence: if row.receipts_missing {
                format!("Source reported {status}; {evidence}")
            } else {
                evidence
            },
        });
    }
    for error in run["errors"].as_array().ok_or("Run errors missing.")? {
        row.gaps
            .push(error.as_str().ok_or("Run error unreadable.")?.to_owned());
    }
    Ok(())
}

fn same_pr(pr: &Value, row: &ResultRow) -> bool {
    matches!((pr["url"].as_str(), &row.url), (Some(a), Ok(b)) if b.names(a))
}

fn remote(pr: &Value, row: &mut ResultRow) -> Result<(), String> {
    row.head = Some(
        pr["headRefOid"]
            .as_str()
            .and_then(sdlc::Commit::parse)
            .ok_or("PR revision unavailable.")?
            .as_str()
            .to_owned(),
    );
    if !same_pr(pr, row) {
        return Err("PR identity disagrees with the run's record.".into());
    }
    row.title = pr["title"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .map(Into::into);
    let checks = github::checks(&pr["statusCheckRollup"]).ok_or("PR checks unavailable.")?;
    for check in &checks {
        let state = match check.verdict {
            Ok(github::Verdict::Pass) => Check::Pass,
            Ok(github::Verdict::Fail) => Check::Fail,
            Ok(github::Verdict::NotSuccessful) => Check::NotSuccessful,
            Ok(github::Verdict::Pending) => Check::Pending,
            Err(github::Unread::Missing(key)) => {
                return Err(format!(
                    "Run report missing {key}; read again after repairing the source."
                ));
            }
            Err(github::Unread::Kind) => return Err("Unsupported GitHub check type.".into()),
        };
        let name = check.name.as_deref().unwrap_or_default();
        row.items.push(Item {
            label: name.into(),
            state,
            owner: Owner::GitHubCheck,
            evidence: "GitHub PR-head check, not merge-commit evidence".into(),
        });
    }
    if checks.is_empty() {
        row.items.push(Item {
            label: "PR checks".into(),
            state: Check::NoneReported,
            owner: Owner::GitHub,
            evidence: "No PR-head checks reported".into(),
        });
    }
    Ok(())
}

fn listed(pr: &Value, row: &mut ResultRow) -> Result<bool, String> {
    match pr["state"].as_str() {
        Some("OPEN" | "MERGED") => {
            row.merged = pr["state"] == "MERGED";
            Ok(true)
        }
        Some("CLOSED") => Ok(false),
        _ => Err("Unknown PR state.".into()),
    }
}

/// Read API 1 plus each run's recorded PR, serially; cancellation never publishes a late row.
/// Entries whose name is not a safe run locator are skipped and counted, never read or used.
pub(super) fn collect(root: &Path, stop: &AtomicBool) -> Result<(Vec<ResultRow>, usize), String> {
    if !sdlc::installed(root) {
        return Err("Named checkout has no tink-sdlc status reader.".into());
    }
    let root = root
        .canonicalize()
        .map_err(|_| "Named checkout unavailable.".to_owned())?;
    let summaries = sdlc::list(&root, stop, DEADLINE)?.ok_or("Run list unavailable.")?;
    let mut rows = Vec::new();
    let mut skipped = 0;
    for entry in &summaries {
        let summary = &entry.data;
        if stop.load(Ordering::SeqCst) {
            return Err("Stopped.".into());
        }
        let slug = text(summary, "slug")?;
        if slug.is_empty()
            || slug.len() > 80
            || !slug
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            skipped += 1;
            continue;
        }
        let mut row = ResultRow {
            id: summary["run_id"].as_str().unwrap_or("").into(),
            slug: slug.into(),
            goal: Goal::Unknown,
            url: Err(links::UNKNOWN_RUN),
            title: None,
            head: None,
            merged: false,
            local: Ok(None),
            preview: Err("Preview identity unknown; press r.".into()),
            worker_result: false,
            pending_attestations: Vec::new(),
            seed: String::new(),
            items: Vec::new(),
            receipts_missing: false,
            gates: Vec::new(),
            gaps: Vec::new(),
            verification_failed: false,
            labelled: None,
            rejection: None,
        };
        if entry.verification.is(sdlc::Verification::Invalid) || !sdlc::canonical_run_id(&row.id) {
            rows.push(row);
            continue;
        }
        let parsed = sdlc::status(&root, slug, stop, DEADLINE)?;
        let run = &parsed.data;
        if text(run, "run_id")? != row.id || text(run, "slug")? != slug {
            return Err("Run identity changed while reading.".into());
        }
        parsed.verification.as_str().ok_or(
            "Run report missing verification_status; read again after repairing the source.",
        )?;
        if parsed.verification.known().is_none()
            || parsed.verification.is(sdlc::Verification::Invalid)
        {
            return Err("Unknown run verification state.".into());
        }
        row.goal = runs::goal(&parsed);
        let candidate = if run["closure"].is_null() {
            match super::preview::Local::candidate(&parsed) {
                Ok(candidate) => candidate,
                Err(why) => {
                    row.worker_result = true;
                    row.gaps.push(why.clone());
                    row.local = Err(why);
                    rows.push(row);
                    continue;
                }
            }
        } else {
            None
        };
        row.worker_result = candidate.is_some();
        if candidate.is_none() {
            row.pending_attestations = parsed.pending_attestations.clone()?;
        }
        row.seed = run["seed_contract"]["sha256"]
            .as_str()
            .unwrap_or("unknown")
            .into();
        row.url = links::recorded(run);
        if let Ok(url) = &row.url {
            match github::view(&root, url, stop) {
                Some(pr) if same_pr(&pr, &row) => {
                    if !listed(&pr, &mut row)? {
                        continue;
                    }
                    if let Err(why) = remote(&pr, &mut row) {
                        row.head = None;
                        row.title = None;
                        row.items.clear();
                        row.gaps.push(why);
                    }
                }
                Some(_) => row.gaps.push(
                    "GitHub names a different PR than the run recorded (renamed or moved?); result revision unknown.".into(),
                ),
                None => row.gaps.push(
                    "Couldn't read GitHub. Check gh authentication/access, then press r; result revision unknown.".into(),
                ),
            }
        }
        if !parsed.local
            && let Some(candidate) = &candidate
        {
            let mismatch = match &candidate.proof {
                None => Some(candidate.summary()),
                Some(proof)
                    if row.head.as_deref() != Some(proof.commit.as_str()) || row.url.is_err() =>
                {
                    Some(format!(
                        "The PR head does not match the checked worker commit {}. Inspect the PR and press r.",
                        proof.commit.as_str()
                    ))
                }
                _ => None,
            };
            if let Some(why) = mismatch {
                row.head = None;
                row.items.clear();
                row.local = Err(why.clone());
                row.gaps.push(why);
                rows.push(row);
                continue;
            }
        }
        if parsed.local || candidate.is_some() {
            row.local =
                super::preview::Local::from_run(&root, &parsed, candidate.as_ref(), stop).map(Some);
            if let Some(local) = row.local() {
                let head = local.head().to_owned();
                let declaration = local.declaration(stop);
                row.head = Some(head);
                row.preview = declaration;
            } else {
                row.head = None;
                row.items.clear();
            }
        } else if let (Ok(url), Some(head)) = (&row.url, &row.head) {
            row.preview = super::preview::declaration(&root, url, head, stop);
        }
        // A known result, from GitHub or a checked local candidate, has a review Taste cannot see.
        if row.head.is_some() {
            row.items.push(Item {
                label: "Independent review".into(),
                state: Check::InspectExternally,
                owner: Owner::Review,
                evidence: "No revision-bound independent review receipt is supplied by the run API"
                    .into(),
            });
        }
        let supporting_checks = std::mem::take(&mut row.items);
        let source = row
            .local()
            .map_or(root.as_path(), |local| local.checkout())
            .to_path_buf();
        if let Some(candidate) = candidate {
            if let Some(proof) = candidate.proof.as_ref().filter(|_| row.local().is_some()) {
                let approved = parsed.gates.as_ref().is_some_and(|gates| {
                    gates.iter().any(|gate| {
                        gate.stage == Some(sdlc::Stage::Plan)
                            && gate.status.is(sdlc::GateStatus::Approved)
                    })
                });
                let label = |id: &str| {
                    let words = parsed
                        .checklist
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .find(|item| item.data["id"] == id)
                        .and_then(|item| item.data["verify"].as_str())
                        .filter(|words| approved && !words.trim().is_empty());
                    words.map_or_else(
                        || id.into(),
                        |words| format!("{id}: {}", crate::shown_line(words)),
                    )
                };
                row.pending_attestations.clone_from(&proof.pending);
                let pointer = format!(
                    "Log: {}; receipt log SHA-256: {}",
                    source.join(&proof.log).display(),
                    proof.digest.as_str()
                );
                row.items.push(Item {
                    label: "Project checks".into(),
                    state: Check::Pass,
                    owner: Owner::Automated,
                    evidence: pointer.clone(),
                });
                for (id, result) in proof.checks() {
                    let (state, owner) = match result {
                        sdlc::CandidateCheck::Proven => (Check::Pass, Owner::Automated),
                        sdlc::CandidateCheck::Attested => (Check::Pass, Owner::Manual),
                        sdlc::CandidateCheck::Pending
                            if proof.pending.iter().any(|owed| owed == id) =>
                        {
                            continue;
                        }
                        sdlc::CandidateCheck::Pending => (Check::NotActivated, Owner::Proposed),
                        sdlc::CandidateCheck::Unknown => {
                            (Check::EvidenceUnavailable, Owner::Manual)
                        }
                    };
                    row.items.push(Item {
                        label: label(id),
                        state,
                        owner,
                        evidence: pointer.clone(),
                    });
                }
                for id in &proof.pending {
                    row.items.push(Item {
                        label: label(id),
                        state: Check::AwaitingHuman,
                        owner: Owner::Human,
                        evidence: "Pending in the worker commit’s receipt.".into(),
                    });
                    row.gates.push(Gate::Attestation {
                        label: label(id),
                        recheck: false,
                    });
                }
            } else {
                row.verification_failed = candidate.failed();
                row.gaps.push(
                    row.local
                        .as_ref()
                        .err()
                        .cloned()
                        .unwrap_or_else(|| candidate.summary()),
                );
            }
        } else {
            local(&source, &parsed, &mut row)?;
        }
        match super::label::read(&source, &parsed, row.head.as_deref()) {
            Ok((status, rejection)) => {
                row.labelled = status.map(|state| matches!(state, Check::Pass | Check::Fail));
                if row.local().is_some() && matches!(row.goal, Goal::Matched(_)) {
                    row.rejection = rejection;
                }
                if status == Some(Check::Stale) {
                    row.items.push(Item {
                        label: "Human verdict".into(),
                        state: Check::Stale,
                        owner: Owner::Verdict,
                        evidence: "Earlier verdicts do not identify this exact result head; they satisfy nothing for it.".into(),
                    });
                }
            }
            Err(why) => row.gaps.push(why),
        }
        row.items.extend(supporting_checks);
        if runs::goal(&parsed) != row.goal {
            return Err("Original goal changed while reading; press r.".into());
        }
        rows.push(row);
    }
    Ok((rows, skipped))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_check_keeps_its_exact_shown_and_copied_words() {
        use super::Check::*;
        for (check, words) in [
            (Pass, "pass"),
            (PassRecheck, "pass (may need recheck)"),
            (Fail, "fail"),
            (Stale, "stale"),
            (Pending, "pending"),
            (NotSuccessful, "pending (not a successful check)"),
            (AwaitingHuman, "pending (matching evidence missing)"),
            (
                MatchingEvidenceMissing,
                "pending (matching evidence missing)",
            ),
            (
                AttestationEvidenceMissing,
                "pending (attestation evidence missing)",
            ),
            (InspectExternally, "pending (inspect externally)"),
            (NotActivated, "pending (not activated)"),
            (RevisionUnknown, "pending (result revision unknown)"),
            (
                FailureRevisionDiffers,
                "pending (failure revision unknown or different)",
            ),
            (EvidenceUnavailable, "pending (evidence unavailable)"),
            (NoneReported, "unknown (none reported)"),
            (ReceiptsMissing, super::MISSING_RECEIPTS),
        ] {
            assert_eq!(check.to_string(), words);
        }
    }

    use super::*;
    use serde_json::json;

    fn local(root: &Path, run: &Value, row: &mut ResultRow) -> Result<(), String> {
        super::local(root, &sdlc::Run::parse(run), row)
    }

    fn contract_read(mut source: Value) -> Result<(Vec<ResultRow>, usize), String> {
        let directory = tempfile::Builder::new()
            .prefix("tinkery-TEST-contract-")
            .tempdir()
            .unwrap();
        let root = directory.path();
        std::fs::create_dir_all(root.join("_system/scripts")).unwrap();
        let id = "11111111-1111-4111-8111-111111111111";
        let summary = json!({"protocol":"tink-sdlc", "api_version":1, "runs":[{
            "slug":"test", "run_id":id, "verification_status":"current"
        }]})
        .to_string();
        source["slug"] = "test".into();
        source["run_id"] = id.into();
        source["seed_contract"] = Value::Null;
        source.as_object_mut().unwrap().remove("pr");
        let detail = json!({"protocol":"tink-sdlc", "api_version":1, "run":source}).to_string();
        std::fs::write(
            root.join(sdlc::SCRIPT),
            format!("import sys\nprint({summary:?} if len(sys.argv)==3 else {detail:?})\n"),
        )
        .unwrap();
        collect(root, &AtomicBool::new(false))
    }

    #[test]
    fn contract_refuses_verification() {
        let mut source = run();
        source["verification_status"] = "TEST-unsupported".into();
        assert_eq!(
            contract_read(source).unwrap_err(),
            "Unknown run verification state."
        );
    }

    #[test]
    fn contract_refuses_gate() {
        let mut source = run();
        source["gates"][0]["status"] = "TEST-unsupported".into();
        assert_eq!(contract_read(source).unwrap_err(), "Unknown gate status.");
    }

    #[test]
    fn contract_refuses_check_status() {
        let mut source = run();
        source["checklist"][0]["status"] = "TEST-unsupported".into();
        assert_eq!(
            contract_read(source).unwrap_err(),
            "A checklist item has no readable status."
        );
    }

    #[test]
    fn contract_refuses_proof() {
        let mut source = run();
        source["checklist"][0]["proof"] = "TEST-unsupported".into();
        assert_eq!(
            contract_read(source).unwrap_err(),
            "Check method conflicts with proof."
        );
    }

    #[test]
    fn contract_refuses_pending() {
        for value in [Value::Null, json!("false"), json!(0)] {
            let mut source = run();
            source["checklist"][0]["pending"] = value;
            assert_eq!(
                contract_read(source).unwrap_err(),
                "A checklist item has an invalid pending flag."
            );
        }
    }

    #[test]
    fn contract_refuses_needs_recheck() {
        for value in [
            None,
            Some(Value::Null),
            Some(json!("false")),
            Some(json!(0)),
        ] {
            let mut source = run();
            let item = source["checklist"][0].as_object_mut().unwrap();
            if let Some(value) = value {
                item.insert("needs_recheck".into(), value);
            } else {
                item.remove("needs_recheck");
            }
            assert_eq!(
                contract_read(source).unwrap_err(),
                "A checklist item has no readable needs_recheck flag."
            );
        }
    }

    fn row() -> ResultRow {
        ResultRow {
            id: "00000000-0000-4000-8000-000000000114".into(),
            slug: "TEST-result".into(),
            goal: Goal::Unknown,
            url: Ok("https://github.com/TEST/example/pull/1".into()),
            title: None,
            head: Some("a".repeat(40)),
            merged: false,
            local: Ok(None),
            preview: Err("No preview declared".into()),
            worker_result: false,
            pending_attestations: Vec::new(),
            seed: "TEST".into(),
            items: vec![],
            receipts_missing: false,
            gates: vec![],
            gaps: vec![],
            verification_failed: false,
            labelled: None,
            rejection: None,
        }
    }

    fn run() -> Value {
        serde_json::from_str::<Value>(include_str!("../../tests/fixtures/taste-api1.json")).unwrap()
            ["detail"]["run"]
            .clone()
    }

    fn without_receipts() -> Value {
        let mut source = run();
        source["verification"] = Value::Null;
        source["verification_status"] = json!("blocked");
        source["decisions"] = json!([]);
        source["gates"][0]["status"] = json!("pending");
        for item in source["checklist"].as_array_mut().unwrap() {
            item["status"] = json!("pending");
            item["mark"] = Value::Null;
        }
        source
    }

    #[test]
    fn missing_receipts_are_unknown_never_owed_or_pending() {
        let mut target = row();
        target.goal = Goal::Matched("TEST unchanged goal".into());
        local(Path::new("/TEST/intake"), &without_receipts(), &mut target).unwrap();
        assert!(target.gates.is_empty());
        assert!(target.receipts_missing);
        assert!(
            target
                .items
                .iter()
                .all(|item| item.state == Check::ReceiptsMissing)
        );
        for color in [false, true] {
            let detail = super::super::view::details(&target, None, 96, crate::Palette::new(color))
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            let (owed_and_checks, _) = detail.split_once("\nGoal\n").unwrap();
            assert_eq!(
                owed_and_checks.matches(MISSING_RECEIPTS).count(),
                3,
                "{detail}"
            );
            assert!(!detail.contains("waiting") && !detail.contains("No source gate owed"));
        }
        for action in [super::super::Ask::Acceptance, super::super::Ask::Correction] {
            let copy = super::super::handoff(&target, action).unwrap();
            assert!(copy.contains(&format!("Gates owed: {MISSING_RECEIPTS}")));
            assert!(!copy.contains("pending (matching evidence missing)"));
            assert!(copy.contains("TEST unchanged goal"));
        }
        let pause = super::super::next::suggest(&target);
        assert!(pause.lines.join(" ").contains("Decision: proceed"));
    }

    #[test]
    fn pending_seed_check_shows_its_prerequisite_without_asking_for_judgment() {
        let mut source = run();
        source["checklist"] = json!([{
            "id": "seed-1", "verify": "Check draft clearing", "automatic": false,
            "operator_attestation": false, "proof": "attested", "status": "pending",
            "pending": true, "prerequisite": "Browser regression is missing",
            "needs_recheck": false, "mark": null,
        }]);
        source["gates"] = json!([]);
        let mut target = row();
        local(Path::new("/TEST"), &source, &mut target).unwrap();
        assert!(target.gates.is_empty());
        let detail = super::super::view::details(&target, None, 100, crate::Palette::new(true))
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(detail.contains("waiting: not activated"), "{detail}");
        assert!(
            detail.contains("Needed before running: Browser regression is missing"),
            "{detail}"
        );
    }

    #[test]
    fn manual_checks_owe_the_operator_unless_explicitly_worker_owned() {
        for flag in [None, Some(false)] {
            let mut source = run();
            let mut worker = json!({
                "id": "smoke", "verify": "worker output", "automatic": false, "proof": "attested",
                "status": "pending", "needs_recheck": false, "mark": null,
            });
            if let Some(flag) = flag {
                worker["operator_attestation"] = json!(flag);
            }
            let mut recorded = worker.clone();
            recorded["id"] = json!("fixture");
            recorded["verify"] = json!("Check the fixture");
            recorded["status"] = json!("passed");
            recorded["needs_recheck"] = json!(true);
            recorded["mark"] = json!({"actor": {"by": "agent"}, "evidence": "TEST fixture opened"});
            source["checklist"] = json!([worker, recorded]);
            source["gates"] = json!([]);
            let mut target = row();
            target.goal = Goal::Matched("TEST saved goal".into());
            local(Path::new("/TEST"), &source, &mut target).unwrap();
            let review = super::super::view::review(
                &target,
                None,
                None,
                80,
                crate::Palette::new(true),
                true,
            )
            .into_iter()
            .map(|line| line.to_string())
            .collect::<String>();
            if flag.is_none() {
                assert!(review.contains("What to judge") && review.contains("worker output"));
                assert_eq!(target.items[0].state, Check::AwaitingHuman);
                assert_eq!(
                    target.gates_owed(),
                    "worker output; may need recheck: Check the fixture"
                );
                for action in [super::super::Ask::Acceptance, super::super::Ask::Correction] {
                    let copy = super::super::handoff(&target, action).unwrap();
                    assert!(
                        copy.contains("older record, no sign-off recorded"),
                        "{copy}"
                    );
                    assert!(copy.contains("human attestation"), "{copy}");
                }
                continue;
            }
            assert!(
                review.contains("Is this good?") && !review.contains("What to judge"),
                "{review}"
            );
            assert!(target.gates.is_empty());
            for action in [super::super::Ask::Acceptance, super::super::Ask::Correction] {
                let copy = super::super::handoff(&target, action).unwrap();
                assert!(copy.contains("worker output: pending (matching evidence missing) (manual check, No manual evidence recorded)"), "{copy}");
                assert!(copy.contains("Check the fixture: pass (may need recheck) (manual check, TEST fixture opened)"), "{copy}");
                assert!(!copy.contains("human attestation"), "{copy}");
            }
            let next = super::super::next::suggest(&target);
            assert!(next.next.contains("Check worker output"), "{}", next.next);
        }
    }

    #[test]
    fn existing_receipts_keep_source_gate_and_check_derivation() {
        for evidence in ["verification", "decision", "mark", "gate"] {
            let mut source = without_receipts();
            match evidence {
                "verification" => source["verification"] = run()["verification"].clone(),
                "decision" => source["decisions"] = json!([{"stage": 3, "decision": "approved"}]),
                "mark" => source["checklist"][1]["mark"] = json!({"evidence": "TEST observation"}),
                "gate" => source["gates"][0]["status"] = json!("stale"),
                _ => unreachable!(),
            }
            let mut target = row();
            local(Path::new("/TEST"), &source, &mut target).unwrap();
            assert!(!target.receipts_missing, "{evidence}");
            assert!(!target.gates.is_empty(), "{evidence}");
        }
    }

    #[test]
    fn a_new_result_commit_stales_earlier_pass_claims_even_if_source_says_current() {
        let mut current = row();
        local(Path::new("/TEST"), &run(), &mut current).unwrap();
        assert_eq!(current.items[0].state, Check::Pass);
        let mut changed = row();
        changed.head = Some("b".repeat(40));
        local(Path::new("/TEST"), &run(), &mut changed).unwrap();
        assert_eq!(changed.items[0].state, Check::Stale);
        assert!(changed.items[0].evidence.contains("history"));
        let owed = changed.gates_owed();
        assert!(owed.contains("re-approve the plan"), "{owed}");
        assert!(owed.contains("confirm no clinical claims"), "{owed}");
        assert!(!changed.items.iter().any(|i| i.state == Check::Pass));
    }

    #[test]
    fn absent_identity_is_unknown_not_stale_and_source_staleness_removes_green() {
        let mut unknown = row();
        unknown.head = None;
        local(Path::new("/TEST"), &run(), &mut unknown).unwrap();
        assert!(unknown.items[0].state.word().starts_with("pending"));
        let mut source = run();
        source["verification_status"] = json!("stale");
        source["verification"]["passed"] = json!(false);
        let mut old = row();
        local(Path::new("/TEST"), &source, &mut old).unwrap();
        assert_eq!(old.items[0].state, Check::Stale);
    }

    #[test]
    fn pending_failed_provisional_and_unknown_source_fields_stay_honest() {
        let mut source = run();
        source["checklist"][0]["status"] = json!("failed");
        source["verification"]["result"] = json!("failed");
        let mut failed = row();
        local(Path::new("/TEST"), &source, &mut failed).unwrap();
        assert_eq!(failed.items[0].state, Check::Fail);
        source["checklist"][0]["pending"] = json!(true);
        let mut provisional = row();
        local(Path::new("/TEST"), &source, &mut provisional).unwrap();
        assert!(provisional.items[0].state.word().starts_with("pending"));
        for head in [Some("a".repeat(40)), None] {
            let mut unknown = run();
            unknown["checklist"][0]["status"] = json!("finished");
            unknown["checklist"][0]["pending"] = json!(true);
            let mut target = row();
            target.head = head;
            assert!(local(Path::new("/TEST"), &unknown, &mut target).is_err());
        }
        for (index, flag) in [(1, json!("true")), (1, Value::Null), (0, json!(true))] {
            let mut broken = run();
            broken["checklist"][index]["operator_attestation"] = flag;
            assert!(local(Path::new("/TEST"), &broken, &mut row()).is_err());
        }
        for field in [
            "status",
            "verify",
            "automatic",
            "proof",
            "mark",
            "needs_recheck",
        ] {
            let mut broken = run();
            broken["checklist"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(
                local(Path::new("/TEST"), &broken, &mut row()).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn api1_passing_condition_carries_usable_evidence_into_tail_and_both_handoffs() {
        let mut target = row();
        target.goal = Goal::Matched(" TEST original goal  \nDone when: Allocation works.".into());
        local(Path::new("/TEST/checkout"), &run(), &mut target).unwrap();
        assert_eq!(target.items[0].state, Check::Pass);
        let pointer = "/TEST/checkout/runs/TEST-result/04-test/output/test-log.md";
        let tail = super::super::result_lines(&target).join("\n");
        assert!(
            tail.contains(pointer) && tail.contains("TEST-allocation-check.py"),
            "{tail}"
        );
        for action in [super::super::Ask::Acceptance, super::super::Ask::Correction] {
            let copy = super::super::handoff(&target, action).unwrap();
            assert!(copy.contains(pointer), "{copy}");
            assert!(copy.contains(r#"argv: ["python3","TEST-allocation-check.py"]"#));
            assert!(copy.contains(r#"cwd: ".""#));
            assert!(
                copy.contains("12b88a9685e1e46a893e9a3e59434d88c663774964346f41ccb1289aa3834d4b")
            );
            assert!(!copy.contains("TEST-checked-allocation-success"));
        }
    }

    #[test]
    fn source_cwd_spellings_keep_matching_passes_and_survive_both_copied_handoffs() {
        for (cwd, resolved) in [
            ("./", "/TEST"),
            ("./src", "/TEST/src"),
            ("src/", "/TEST/src"),
            ("./src//checks/./", "/TEST/src/checks"),
        ] {
            let mut source = run();
            source["checklist"][0]["check"]["cwd"] = json!(cwd);
            let mut target = row();
            target.goal = Goal::Matched("TEST unchanged goal".into());
            local(Path::new("/TEST"), &source, &mut target).unwrap();
            assert_eq!(
                target.items[0].state,
                Check::Pass,
                "{cwd}: {}",
                target.items[0].evidence
            );
            for action in [super::super::Ask::Acceptance, super::super::Ask::Correction] {
                let copy = super::super::handoff(&target, action).unwrap();
                let method = format!(
                    "cwd: {} (resolved {resolved})",
                    serde_json::to_string(cwd).unwrap()
                );
                assert!(copy.contains(&method), "{copy}");
            }
        }
    }

    #[test]
    fn current_matching_pass_without_safe_actionable_evidence_stays_pending() {
        for path in [
            json!(null),
            json!("/outside/log"),
            json!("runs/other/04-test/output/test-log.md"),
        ] {
            let mut source = run();
            source["log"]["path"] = path;
            let mut target = row();
            local(Path::new("/TEST"), &source, &mut target).unwrap();
            assert_eq!(target.items[0].state, Check::EvidenceUnavailable);
            assert!(target.items[0].evidence.contains("unresolved"));
        }
        let mut source = run();
        source["checklist"][0]
            .as_object_mut()
            .unwrap()
            .remove("check");
        let mut target = row();
        local(Path::new("/TEST"), &source, &mut target).unwrap();
        assert_eq!(target.items[0].state, Check::EvidenceUnavailable);
    }

    #[test]
    fn explicitly_mapped_merged_results_stay_listed_but_closed_results_do_not() {
        for (state, visible, merged) in [
            ("OPEN", true, false),
            ("MERGED", true, true),
            ("CLOSED", false, false),
        ] {
            let mut target = row();
            assert_eq!(
                listed(&json!({"state": state}), &mut target).unwrap(),
                visible
            );
            assert_eq!(target.merged, merged);
        }
        assert!(listed(&json!({"state": "ACCEPTED"}), &mut row()).is_err());
    }

    #[test]
    fn remote_checks_are_separate_and_neutral_is_not_pass() {
        let mut row = row();
        let pr = json!({"url":row.url.as_deref().unwrap(),"headRefOid":"a".repeat(40),"statusCheckRollup":[
            {"__typename":"CheckRun","name":"TEST CI","status":"COMPLETED","conclusion":"NEUTRAL"}]});
        remote(&pr, &mut row).unwrap();
        assert!(row.items[0].state.word().starts_with("pending"));
        let mut absent = pr.clone();
        absent["statusCheckRollup"] = json!([]);
        let mut no_checks = row.clone();
        no_checks.items.clear();
        remote(&absent, &mut no_checks).unwrap();
        assert_eq!(no_checks.items[0].state, Check::NoneReported);
        let mut conflict = pr;
        conflict["url"] = json!("https://github.com/TEST/example/pull/2");
        assert!(remote(&conflict, &mut row).is_err());
    }
}
