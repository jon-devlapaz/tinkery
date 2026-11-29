//! The source-owned verdict for one explicitly authorized worker commit. An unfinished or
//! unsuccessful attempt carries no preview authority.

use super::{Commit, Receipt, Sha256, Step};
use serde_json::Value;
use std::path::PathBuf;

/// The latest reading for one worker step. Only matching, successful receipts expose a candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CandidateVerification {
    summary: String,
    state: String,
    commit: Option<Commit>,
    event: Option<&'static str>,
    /// The worker commit and its evidence after all machine checks passed.
    pub(crate) proof: Option<CandidateProof>,
}

/// A verified worker commit and its immutable receipt, independent of later checkout edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CandidateProof {
    /// The exact step that submitted this commit.
    pub(crate) step: String,
    /// The commit named by both the step and Verify.
    pub(crate) commit: Commit,
    /// The build checkout containing this commit and the run.
    pub(crate) checkout: PathBuf,
    /// Exact receipt identity for rereads before running a preview or writing a verdict.
    pub(crate) receipt: Receipt,
    /// Relative path to this candidate's own verification log.
    pub(crate) log: String,
    /// SHA-256 of that log.
    pub(crate) digest: Sha256,
    /// Judgment IDs still owed at this commit.
    pub(crate) pending: Vec<String>,
}

/// What the worker receipt establishes about one condition at the checked commit.
pub(crate) enum CandidateCheck {
    /// An executable check passed.
    Proven,
    /// The approved input includes the required attestation.
    Attested,
    /// This condition still has no proof.
    Pending,
    /// The source does not supply a recognized outcome.
    Unknown,
}

impl CandidateProof {
    /// Per-condition outcomes from the checked commit, including unactivated checks.
    pub(crate) fn checks(&self) -> impl Iterator<Item = (&str, CandidateCheck)> {
        ["seed_checks", "checklist_items"]
            .into_iter()
            .filter_map(|field| self.receipt.0[field].as_object())
            .flatten()
            .map(|(id, status)| {
                let check = match status.as_str() {
                    Some("proven") => CandidateCheck::Proven,
                    Some("attested") => CandidateCheck::Attested,
                    Some("pending") => CandidateCheck::Pending,
                    _ => CandidateCheck::Unknown,
                };
                (id.as_str(), check)
            })
    }
}

impl CandidateVerification {
    /// Read one versioned step result. Omission denotes build only; malformed evidence refuses.
    pub(crate) fn read(step: &Step) -> Result<Option<Self>, String> {
        if step.state.known().is_none() || step.state.is(super::StepState::Unreadable) {
            return Err(
                "The newest worker step is unreadable. Its verification is unknown.".into(),
            );
        }
        let granted = match step.data.get("verify_worker_commit") {
            None => false,
            Some(flag) => flag
                .as_bool()
                .ok_or("Invalid worker verification authorization.")?,
        };
        let record = match (granted, step.data.get("candidate_verification")) {
            (false, None) => return Ok(None),
            (true, Some(record)) => record,
            (true, None) => {
                return Err("Authorized worker verification is missing from this step.".into());
            }
            (false, Some(_)) => {
                return Err("This step has no worker verification authorization.".into());
            }
        };
        let state = record["state"]
            .as_str()
            .ok_or("Unknown worker verification state.")?;
        let (event, headline) = match state {
            "waiting" => (None, "Waiting for a worker commit."),
            "submitted" => (None, "Worker commit submitted for verification."),
            "running" => (None, "Checking the worker commit."),
            "passed" => (Some("passed"), "Machine checks passed."),
            "awaiting-attestation" => (
                Some("awaiting-attestation"),
                "Machine checks passed. Human judgment is pending.",
            ),
            "failed" => (Some("failed"), "Worker verification failed."),
            "interrupted" => (Some("interrupted"), "Worker verification was interrupted."),
            "no-candidate" => (
                Some("no-candidate"),
                "The worker submitted no commit for verification.",
            ),
            "cancelled" => (Some("cancelled"), "Worker verification was cancelled."),
            _ => return Err("Unknown worker verification state.".into()),
        };
        let commit = record
            .get("commit")
            .map(|v| {
                v.as_str()
                    .and_then(Commit::parse)
                    .ok_or("Invalid worker verification commit.")
            })
            .transpose()?;
        let mut summary = headline.to_owned();
        if let Some(head) = &commit {
            summary.push_str(&format!(" Commit {}.", head.as_str()));
        }
        if let Some(reason) = record["reason"].as_str().filter(|s| !s.trim().is_empty()) {
            summary.push(' ');
            summary.push_str(&crate::shown_line(reason));
        }
        let proof = if matches!(event, Some("passed" | "awaiting-attestation")) {
            let commit = commit
                .clone()
                .ok_or("The worker verification receipt has no commit.")?;
            let receipt = &record["receipt"];
            if receipt["result"].as_str() != event
                || receipt["candidate"]["head"].as_str() != Some(commit.as_str())
            {
                return Err(
                    "The worker verification receipt differs from its result or commit.".into(),
                );
            }
            let checkout = record["checkout"]
                .as_str()
                .map(PathBuf::from)
                .filter(|path| {
                    path.is_absolute()
                        && !path
                            .as_os_str()
                            .to_string_lossy()
                            .chars()
                            .any(crate::steers_terminal)
                })
                .ok_or("The verified worker checkout must be an absolute path.")?;
            let log = record["log"]
                .as_str()
                .ok_or("Worker verification log path missing.")?
                .to_owned();
            let digest = receipt["log"]
                .as_str()
                .and_then(Sha256::parse)
                .ok_or("Worker verification log digest missing or invalid.")?;
            let pending = pending_attestations(receipt, event == Some("awaiting-attestation"))?;
            if event == Some("passed") && !pending.is_empty() {
                return Err("The passed worker receipt still names pending judgments.".into());
            }
            Some(CandidateProof {
                step: step.data["name"]
                    .as_str()
                    .ok_or("Worker step name missing.")?
                    .into(),
                commit,
                checkout,
                receipt: Receipt(receipt.clone()),
                log,
                digest,
                pending,
            })
        } else {
            None
        };
        Ok(Some(Self {
            summary,
            state: state.to_owned(),
            commit,
            event,
            proof,
        }))
    }

    /// The worker's verification state, with its commit and reported failure when available.
    pub(crate) fn summary(&self) -> String {
        self.summary.clone()
    }

    /// Machine-readable state and commit for an agent waiting on the same verification.
    pub(crate) fn to_json(&self) -> Value {
        serde_json::json!({"state": self.state, "commit": self.commit.as_ref().map(Commit::as_str), "summary": self.summary})
    }

    /// Whether machine verification failed on this candidate.
    pub(crate) fn failed(&self) -> bool {
        self.event == Some("failed")
    }

    /// The source's final state, or none while the check can still make progress.
    pub(crate) fn event(&self) -> Option<&'static str> {
        self.event
    }
}

/// Read judgment IDs for an ordinary or step-specific receipt.
pub(super) fn pending_attestations(
    receipt: &Value,
    awaiting: bool,
) -> Result<Vec<String>, &'static str> {
    let invalid = "The run has no readable pending_attestations list.";
    let Some(ids) = receipt.get("pending_attestations") else {
        return if awaiting {
            Err(invalid)
        } else {
            Ok(Vec::new())
        };
    };
    let ids = ids
        .as_array()
        .filter(|ids| !ids.is_empty())
        .ok_or(invalid)?;
    let mut pending = Vec::new();
    for id in ids {
        let id = id
            .as_str()
            .filter(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            })
            .ok_or(invalid)?;
        if pending.iter().any(|other| other == id) {
            return Err(invalid);
        }
        pending.push(id.to_owned());
    }
    Ok(pending)
}
