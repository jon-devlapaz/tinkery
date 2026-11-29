//! Relayed start words are caller-supplied, never authenticated consent. This boundary binds
//! them to one reviewed seed and allowance, or to a standing grant that covers only two-way, small
//! work and only a Tink with no gray item, and records attribution before worker admission.

use super::{Config, Run};
use crate::confirmation::{BlastRadius, ConfirmationClass, Door};
use crate::seed_me::ready::ReadySeed;
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    path::Path,
};

const LIMIT: u64 = 16 * 1024;
const REQUIRED: &str = "Agent worker admission requires --worker-authorization FILE with the operator's relayed authorization.";
const PROVENANCE: &str =
    "Provenance cannot be verified. These are relayed words, not verified operator identity.";

/// Verbatim caller-supplied words and their start binding; never inferred from a budget.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Relay {
    /// Words for one reviewed seed.
    Exact(Exact),
    /// Words given once, ahead of time, for any two-way, small Tink with no gray item.
    Standing(Standing),
}

/// The operator's words for exactly one seed, step, model and response cap. One file pays for
/// one step; a new step needs new words naming it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exact {
    words: String,
    seed_sha256: String,
    /// The step these words pay for; `build` when absent. Kept as given, so the record cites
    /// the operator's file unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step: Option<String>,
    /// Separate verbatim permission to run the approved checks on the submitted commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verification_words: Option<String>,
    model: String,
    responses: usize,
}

/// The operator's standing grant, its date, and the starting agent's own risk class for this Tink.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Standing {
    words: String,
    granted: String,
    class: ConfirmationClass,
    model: String,
    responses: usize,
}

impl Relay {
    /// Read a small explicit file without creating or repairing any authorization.
    pub(crate) fn read(path: Option<&Path>) -> Result<Option<Self>, String> {
        let Some(path) = path else { return Ok(None) };
        let read = || {
            let mut bytes = Vec::new();
            let file = crate::regular_file::open(
                OpenOptions::new().read(true),
                0,
                path,
                "Relayed authorization must be a regular file.",
            )
            .map_err(|e| e.to_string())?;
            file.take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > LIMIT as usize {
                return Err("Relayed authorization exceeds 16 KiB.".to_string());
            }
            let relay: Self = serde_json::from_slice(&bytes).map_err(|_| {
                "Relayed authorization needs words, seed_sha256, model and responses, with optional step and verification_words, \
                 or a standing grant: words, granted, class, model and responses."
                    .to_string()
            })?;
            if relay.words().trim().is_empty() {
                return Err("Relayed authorization needs the operator's verbatim words.".into());
            }
            if let Self::Standing(grant) = &relay {
                let class = &grant.class;
                let date = grant.granted.as_bytes();
                let iso = date.len() == 10
                    && date.iter().enumerate().all(|(i, b)| {
                        if i == 4 || i == 7 {
                            *b == b'-'
                        } else {
                            b.is_ascii_digit()
                        }
                    });
                if !iso
                    || class.door_reason.trim().is_empty()
                    || class.blast_radius_reason.trim().is_empty()
                {
                    return Err(
                        "A standing grant needs its date as YYYY-MM-DD and a reason for each risk axis.".into(),
                    );
                }
                if class.door != Door::TwoWay || class.blast_radius != BlastRadius::Small {
                    return Err("A standing grant covers only two-way, small work; ask the operator for this start.".into());
                }
            }
            Ok(Some(relay))
        };
        read().map_err(|e: String| format!("Cannot read relayed authorization: {e}"))
    }

    fn words(&self) -> &str {
        match self {
            Self::Exact(exact) => &exact.words,
            Self::Standing(grant) => &grant.words,
        }
    }
}

/// One authorization door for agent starts, launches and resumes; other operators pass directly.
#[derive(Clone, Debug)]
pub(crate) struct Gate {
    agent: bool,
    relay: Result<Option<Relay>, String>,
    driver: Option<String>,
}

impl Gate {
    /// Retain the launch-time declaration and relay snapshot without granting admission.
    pub(crate) fn new(agent: bool, relay: Result<Option<Relay>, String>) -> Self {
        Self {
            agent,
            relay,
            driver: None,
        }
    }

    /// Name the driving agent's own session, recorded with each agent admission as a link.
    /// Tinkery never reads or copies that session.
    pub(crate) fn driven_by(mut self, driver: Option<String>) -> Self {
        self.driver = driver;
        self
    }

    /// Whether an agent declared itself; it cannot reconcile an uncertain launch.
    pub(super) fn agent(&self) -> bool {
        self.agent
    }

    fn bind(
        &self,
        seed: &ReadySeed,
        config: &Config,
        step: &str,
    ) -> Result<Option<&Relay>, String> {
        if !self.agent {
            return Ok(None);
        }
        let relay = self
            .relay
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref()
            .ok_or(REQUIRED)?;
        let target = seed
            .target
            .as_ref()
            .ok_or("Agent worker admission requires a readable confirmed Tink Contract.")?;
        if config.verify_worker_commit
            && !matches!(relay, Relay::Exact(exact) if exact.verification_words.as_deref().is_some_and(|words| !words.trim().is_empty()))
        {
            return Err("Build and verify needs verification_words in the exact worker authorization for this step.".into());
        }
        let (digest, model, responses) = match relay {
            Relay::Exact(exact) => (Some(&exact.seed_sha256), &exact.model, exact.responses),
            Relay::Standing(grant) => (None, &grant.model, grant.responses),
        };
        if digest.is_some_and(|digest| *digest != target.sha256)
            || *model != config.model
            || responses != config.responses
        {
            return Err("Relayed authorization does not exactly match the reviewed Tink, model and response cap.".into());
        }
        if let Relay::Exact(exact) = relay {
            let paid = exact.step.as_deref().unwrap_or("build");
            if paid != step {
                return Err(format!(
                    "Relayed authorization pays for step {paid}, not {step}. A new step needs new words naming it (\"step\": \"{step}\")."
                ));
            }
        }
        if matches!(relay, Relay::Standing(_)) && !seed.gray.is_empty() {
            return Err(format!(
                "A standing grant starts only a Tink with no gray item; ask the operator about: {}.",
                seed.gray.join("; ")
            ));
        }
        if target.retry.is_some() {
            return Err("Relayed authorization requires the Tink's checkout; alternate worktrees are outside this flow.".into());
        }
        Ok(Some(relay))
    }

    /// Refuse agent work without an exact non-retry seed, model and allowance binding.
    pub(super) fn check(
        &self,
        seed: &ReadySeed,
        config: &Config,
        step: &str,
    ) -> Result<(), String> {
        self.bind(seed, config, step).map(|_| ())
    }

    /// Disclose verbatim relay words and attribution limits, including any known refusal.
    pub(crate) fn disclosure(&self, binding: Option<(&ReadySeed, &Config)>) -> String {
        if !self.agent {
            return String::new();
        }
        let bound = binding.is_some();
        let input = match binding {
            Some((seed, config)) => self.bind(seed, config, "build"),
            None => self
                .relay
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|relay| relay.as_ref().map(Some).ok_or_else(|| REQUIRED.into())),
        };
        match input {
            Ok(Some(Relay::Exact(exact))) => {
                format!(
                    "\nAuthority: operator, relayed\nOperator declaration: agent\n{PROVENANCE}\n\
                 Relayed words (verbatim):\n{}\n\
                 Confirm the goal, confirm the Tink and approve the worker start separately.\n",
                    exact.words
                ) + &exact
                    .verification_words
                    .as_ref()
                    .map_or_else(String::new, |words| {
                        format!("Verification permission (verbatim):\n{words}\n")
                    })
            }
            Ok(Some(Relay::Standing(grant))) => format!(
                "\nAuthority: operator, standing grant, relayed\nOperator declaration: agent\n\
                 {PROVENANCE}\nGranted: {}\nAgent's class: {}\nGray items: {}\n\
                 Relayed words (verbatim):\n{}\n\
                 The operator can stop this worker at any time.\n",
                grant.granted.escape_debug(),
                grant.class.summary(),
                // Only a bound reading has read the ledger; claims stop where evidence stops.
                if bound {
                    "none"
                } else {
                    "checked at each start, launch and resume"
                },
                grant.words
            ),
            Ok(None) => String::new(),
            Err(error) => format!("\nWorker authorization refused: {error}\n"),
        }
    }

    /// Bind and append each agent admission before work; recording failures refuse the action.
    pub(super) fn record(
        &self,
        run: &Run,
        seed: &ReadySeed,
        config: &Config,
        action: &str,
        step: &str,
    ) -> Result<(), String> {
        let Some(relay) = self.bind(seed, config, step)? else {
            return Ok(());
        };
        let mut value = serde_json::json!({
            "schema": 1, "operator": "agent", "authority": match relay {
                Relay::Exact(_) => "operator, relayed",
                Relay::Standing(_) => "operator, standing grant, relayed",
            },
            "provenance": PROVENANCE, "authorization": relay, "action": action,
            "run_id": run.id, "step": step, "checkout": run.root,
        });
        if config.verify_worker_commit {
            value["verify_worker_commit"] = true.into();
        }
        if let Some(driver) = &self.driver {
            value["driver_session"] = driver.as_str().into();
        }
        let path = run
            .root
            .join("runs")
            .join(&run.slug)
            .join("worker-authorization.jsonl");
        let write = || -> Result<(), Box<dyn std::error::Error>> {
            let mut bytes = serde_json::to_vec(&value)?;
            bytes.push(b'\n');
            let mut file = crate::regular_file::open(
                OpenOptions::new().append(true).create(true),
                0,
                &path,
                "The authorization record is not a regular file.",
            )?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            Ok(())
        };
        write().map_err(|e| {
            format!("Cannot record relayed worker authorization; no worker was launched: {e}")
        })
    }
}
