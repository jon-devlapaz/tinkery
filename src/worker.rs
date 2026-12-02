//! Explicit, bounded worker actions through the named checkout's SDLC runtime. SDLC owns gates,
//! sessions, caps and detached workers. Recent launch evidence can inform the operator’s cap choice.
//! It records relayed start attribution, never SDLC approvals, and never retries or calls a provider.

mod authorization;
pub(crate) use authorization::{Gate, Relay};
mod orientation;
use orientation::cap_advice;
mod panel;
pub(crate) use panel::{Destination, Panel};
#[cfg(test)]
mod tests;

use crate::sdlc::git;
use crate::{
    repo::Repo,
    sdlc,
    seed_me::{ready, runs},
    think_record,
};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};

/// Tinkery's worker steps are `build`, then `build-2`, `build-3`… Other step names stay SDLC's.
const STEP: &str = "build";
// Official resolution may take 15 s, followed by admission taking 60 s.
const ADMISSION: Duration = Duration::from_secs(90);
const STAGE: Duration = Duration::from_secs(180);

/// A separate worker allowance; neither drafting settings nor seed confirmation supply it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Config {
    /// Exact Pi provider/model:thinking pin, never a saved default or alias.
    pub(crate) model: String,
    /// Maximum recorded responses across launch and resume; zero grants no allowance.
    pub(crate) responses: usize,
    /// Explicit permission for SDLC to verify this step's submitted commit outside Pi.
    pub(crate) verify_worker_commit: bool,
}

impl Config {
    /// Refuse missing allowance before any command or durable record is created.
    pub(crate) fn validate(&self) -> Result<(), String> {
        let valid = regex::Regex::new(
            r"^[a-zA-Z0-9][a-zA-Z0-9._-]*/[a-zA-Z0-9][a-zA-Z0-9._:/-]*:(off|minimal|low|medium|high|xhigh|max)$",
        )
        .expect("worker pin pattern");
        if self.responses == 0 || !valid.is_match(&self.model) {
            return Err("Starting a worker needs an exact provider/model:thinking and a positive response allowance.".into());
        }
        Ok(())
    }
}

/// A verified seed and its canonical checkout, handed over for a start review. It grants nothing.
pub(crate) struct Review {
    /// Only the verified seed selected in this visit.
    pub(crate) seed: ready::ReadySeed,
    /// The canonical checkout verified for this seed.
    pub(crate) root: PathBuf,
}

/// An exact seed and canonical checkout selected for an explicit Start worker action.
#[derive(Clone, Debug)]
struct Start {
    /// Verified identity selected in Approve; execution rechecks its bytes and confirmation.
    target: ready::SeedTarget,
    /// Canonical checkout shown before the action; a substituted path is refused.
    root: PathBuf,
    /// Where Think records live; a record naming a different repository origin refuses the start.
    record_root: Result<PathBuf, String>,
    /// The separately disclosed worker allowance.
    config: Config,
    /// The reviewed start authority; an absent or mismatched agent relay refuses before creation.
    authorization: Gate,
    /// Authority disclosed for this review, including any refusal at the selected revision.
    authority_note: String,
}

impl Start {
    /// What F2 does, in the order `start` does it, with the cap guidance shown beside the cap.
    fn disclosure(&self, cap_advice: &str) -> String {
        let target = &self.target;
        let checkout = target
            .retry
            .as_ref()
            .map_or(self.root.as_path(), |base| base.checkout.as_path());
        let retry = target.retry.as_ref().map(|base| format!("Required starting commit: {}. Use this checkout with --sdlc-root to find the new run.\n", base.head)).unwrap_or_default();
        format!(
            "Tink Contract SHA-256: {}\nPi model: {}\nResponse cap: {} (one response may already be in flight).\n{cap_advice}\n\
             Checkout: {}\n\
             {retry}F2 uses committed source, creates the run, imports this Tink Contract, prepares an isolated build checkout, \
             and launches its bounded worker through tink-sdlc.\n\
             Your goal, confirmed Tink Contract and relevant source files go to that provider. \
             The worker may edit, run commands and commit inside its build checkout.\n\
             Commit project changes first. Definition gates still apply; passing checks is not your acceptance.",
            target.sha256,
            self.config.model,
            self.config.responses,
            checkout.display(),
        ) + &self.authority_note
    }
}

const VERIFY_DISCLOSURE: &str = "Build and verify runs the approved machine checks in a clean copy of the worker’s submitted commit. Checks can finish after Pi stops. You judge the result in Taste.";

/// `seed start`: what F2 does for `review`, through the same authorization and checks, once and
/// in the foreground. The disclosure F2 shows goes to stderr first. Prints nothing else; returns
/// the started worker as JSON, or the refusal with its safe follow-up.
pub(crate) fn start_command(
    review: Review,
    record_root: Result<PathBuf, String>,
    config: Option<Config>,
    authorization: Gate,
) -> Result<serde_json::Value, String> {
    let config = config.ok_or(
        "No worker allowance. Pass --worker-model provider/model:thinking and --worker-responses N. Nothing was started.",
    )?;
    let target = review
        .seed
        .target
        .clone()
        .ok_or("This Tink has no verified start target. Nothing was started.")?;
    let advice = cap_advice(&review.root, config.responses, &AtomicBool::new(false));
    let request = Start {
        target,
        authority_note: authorization.disclosure(Some((&review.seed, &config))),
        root: review.root,
        record_root,
        config,
        authorization,
    };
    eprintln!("{}", request.disclosure(&advice));
    if request.config.verify_worker_commit {
        eprintln!("{VERIFY_DISCLOSURE}");
    }
    let snapshot =
        start(request, "run seed start again").map_err(|failure| match failure.recovery {
            Recovery::Retry | Recovery::Inspect => failure.message,
            Recovery::Run(run) => format!(
                "{} Run {} exists; read it with the worker screen (--sdlc-root {}).",
                failure.message,
                run.slug,
                run.root.display()
            ),
        })?;
    Ok(started(&snapshot))
}

fn started(snapshot: &Snapshot) -> serde_json::Value {
    serde_json::json!({
        "run": snapshot.run.slug,
        "run_id": snapshot.run.id,
        "checkout": snapshot.run.root,
        "step": snapshot.step,
        "state": snapshot.state.words(),
        "model": snapshot.model,
        "response_cap": snapshot.responses,
        "verify_worker_commit": snapshot.verify_worker_commit,
        "verification": snapshot.verification.as_str(),
        "next": snapshot.next,
    })
}

/// `seed start` again for a Tink whose run exists but whose worker never launched, as after a
/// refused stage 3: it opens the build and launches the step through the same authorization as a
/// first start. `None` when no run records this Tink. A launched worker is refused; Watch owns it.
/// The Think-record origin was checked by the start that created the run; it is not read again.
pub(crate) fn resume_command(
    root: &Path,
    seed: &Path,
    config: Option<Config>,
    authorization: Gate,
) -> Result<Option<serde_json::Value>, String> {
    // An unreadable runs list or seed record leaves Approve's own refusal standing.
    let Some((run, report)) = recorded_run(root, seed).ok().flatten() else {
        return Ok(None);
    };
    let observed = snapshot_from(&run, &report)?;
    // Only the first step can be unlaunched in a run that never launched; a prepared later step
    // follows a worker that ran, and Watch owns that run.
    let never_launched = observed.state == State::NotStarted
        || (observed.state == State::Prepared && observed.step == "build");
    if !never_launched {
        return Err(format!(
            "This Tink has already started: its {} step is {}. Open Watch to inspect run {}.",
            observed.step,
            observed.state.words(),
            run.slug
        ));
    }
    let config = config.ok_or(
        "No worker allowance. Pass --worker-model provider/model:thinking and --worker-responses N. Nothing was launched.",
    )?;
    let seed = recheck_run_seed(observed.seed.clone(), observed.pin().target.as_ref())?;
    // F2's disclosure, with the run that already exists in place of the one F2 would create.
    eprintln!(
        "Run {} exists, but its worker never launched. seed start continues it.\n\
         Tink Contract SHA-256: {}\nPi model: {}\nResponse cap: {} (one response may already be in flight).\n{}\n\
         Checkout: {}\n\
         Your goal, confirmed Tink Contract and relevant source files go to that provider. \
         The worker may edit, run commands and commit inside its build checkout.\n\
         Commit project changes first. Definition gates still apply; passing checks is not your acceptance.{}",
        run.slug,
        seed.target
            .as_ref()
            .map_or("", |target| target.sha256.as_str()),
        config.model,
        config.responses,
        cap_advice(&run.root, config.responses, &AtomicBool::new(false)),
        run.root.display(),
        authorization.disclosure(Some((&seed, &config)))
    );
    if config.verify_worker_commit {
        eprintln!("{VERIFY_DISCLOSURE}");
    }
    let snapshot = if observed.state == State::Prepared {
        if observed.model != config.model
            || observed.responses != config.responses
            || observed.verify_worker_commit != config.verify_worker_commit
        {
            return Err("The prepared worker differs from this model, allowance or verification grant. Nothing was launched.".into());
        }
        admit(&authorization, &run, observed.clone(), observed.pin(), true)?;
        snapshot(&run)?
    } else {
        next_step(&authorization, &run, &report, observed.pin(), &config)?
    };
    Ok(Some(started(&snapshot)))
}

/// The run SDLC lists for `seed`'s current bytes, and its report. If several runs record it, the
/// last one SDLC lists. A run whose seed record is unreadable refuses, because it could be this Tink's.
fn recorded_run(root: &Path, seed: &Path) -> Result<Option<(Run, sdlc::Run)>, String> {
    canonical_root(root)?;
    let runs = sdlc::list(root, &AtomicBool::new(false), sdlc::DEADLINE)?
        .ok_or("The checkout reported no runs list.")?;
    let mut found = None;
    for summary in &runs {
        if let Some(recorded) = summary.seed.clone()?
            && runs::matches(&recorded, seed)?
        {
            found = Some(summary);
        }
    }
    let Some(summary) = found else {
        return Ok(None);
    };
    let slug = summary.data["slug"]
        .as_str()
        .ok_or("The run has no name.")?;
    let report = status(root, slug)?;
    Ok(Some((identity(root, slug, &report)?, report)))
}

/// One read of the run whose recorded Tink is `seed`'s current bytes, for `seed wait`; `None`
/// before any run records it. If several runs record it, the last one SDLC lists is read. Reads only. A run whose seed record is unreadable refuses, as
/// Approve refuses, because it could be this Tink's.
pub(crate) fn observe(root: &Path, seed: &Path) -> Result<Option<Observed>, String> {
    let Some((run, report)) = recorded_run(root, seed)? else {
        return Ok(None);
    };
    let observed = snapshot_from(&run, &report)?;
    Ok(Some(Observed {
        run: observed.run.slug,
        state: observed.state,
        verification: observed.verification,
        candidate: observed.candidate,
        next: observed.next,
    }))
}

/// A run as `seed wait` reads it: its name, worker state, verification and SDLC's next action.
#[derive(Clone, Debug)]
pub(crate) struct Observed {
    /// The SDLC run name.
    pub(crate) run: String,
    /// The newest Tinkery step's state.
    pub(crate) state: State,
    /// SDLC's verification word, which `snapshot_from` has already refused when unknown.
    pub(crate) verification: sdlc::Word<sdlc::Verification>,
    /// The submitted commit and independent proof, separate from the checkout verification.
    pub(crate) candidate: Option<sdlc::CandidateVerification>,
    /// SDLC's next action in its own words.
    pub(crate) next: String,
}

/// Source-owned run identity pinned across later actions, not a new workflow store.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    /// The exact canonical checkout where the build lives.
    root: PathBuf,
    /// SDLC run name, never interpreted as shell text.
    slug: String,
    /// SDLC's stable run identity; a reused name cannot substitute a run.
    id: String,
}

/// The current turn as reported by SDLC's offline source read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// The adapter observed the latest turn end normally; this proves no checks.
    Ended,
    /// The latest turn has not ended normally, including an interrupted turn.
    Running,
    /// The adapter could not establish the turn state.
    Unknown,
    /// The launcher reached the response cap; the turn has not ended and only a stop is owed.
    AtCap,
    /// The turn has not ended and its worker process has exited; resume or a stop is owed.
    Gone,
}

/// One step's state, without converting stopped or uncertain work into completion. Watch and
/// the worker screen read and word it the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Intake exists but no worker step has been prepared.
    NotStarted,
    /// The immutable step exists and has not been admitted.
    Prepared,
    /// A session is recorded; its current turn is independently observed.
    Active { turn: Turn },
    /// Admission was interrupted or failed; no automatic retry is safe.
    Uncertain,
    /// SDLC recorded a finished turn and a report, not passing verification.
    Completed,
    /// The worker was stopped explicitly or at the recorded response cap.
    Stopped { cap: bool },
    /// SDLC could not read the step record; no action may rely on it.
    Unreadable,
}

impl State {
    /// The one mapping from SDLC's step words. Without a step there is `NotStarted`. The state
    /// and stop reason come from the caller, the turn and cap flag from the step's status. A
    /// word, turn or stop reason this reader does not know is refused with the field that
    /// failed, and so is a cap or gone flag on a step that is not active, running and unstopped.
    /// A reached cap wins over a gone worker.
    pub(crate) fn read(
        state: &sdlc::Word<sdlc::StepState>,
        stopped_by: &sdlc::Word<sdlc::StopReason>,
        step: &sdlc::Step,
    ) -> Result<Self, &'static str> {
        use sdlc::{StepState as S, StopReason as R, TurnStatus as T};
        let turn = &step.turn;
        if step.cap_reached? {
            if !state.is(S::Active) || !turn.is(T::Running) || stopped_by.present() {
                return Err("The worker reports its response cap in an unsupported state.");
            }
            return Ok(Self::Active { turn: Turn::AtCap });
        }
        if step.gone? {
            if !state.is(S::Active) || !turn.is(T::Running) || stopped_by.present() {
                return Err("The worker reports its process gone in an unsupported state.");
            }
            return Ok(Self::Active { turn: Turn::Gone });
        }
        Ok(match state.known() {
            Some(S::Prepared) => Self::Prepared,
            Some(S::Active) => Self::Active {
                turn: match turn.known() {
                    Some(T::Ended) => Turn::Ended,
                    Some(T::Running) => Turn::Running,
                    Some(T::Unknown) => Turn::Unknown,
                    None => return Err("The worker turn is not reported in a supported form."),
                },
            },
            Some(S::Uncertain) => Self::Uncertain,
            Some(S::Completed) => Self::Completed,
            Some(S::Stopped) => Self::Stopped {
                cap: match stopped_by.known() {
                    Some(R::Cap) => true,
                    Some(R::Operator) => false,
                    None => return Err("The stopped worker has no known stop reason."),
                },
            },
            Some(S::Unreadable) => Self::Unreadable,
            None => return Err(UNSUPPORTED),
        })
    }

    /// States where a new step is a way forward: a started run with no step, a prepared step
    /// that may never launch (a new step abandons it), an uncertain launch, a completed or a
    /// stopped step.
    pub(crate) fn needs_new_step(self) -> bool {
        matches!(
            self,
            Self::NotStarted
                | Self::Prepared
                | Self::Uncertain
                | Self::Completed
                | Self::Stopped { .. }
        )
    }

    /// The one wording for a step state, never a completion or acceptance claim.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::NotStarted => "not started",
            Self::Prepared => "prepared, not launched",
            Self::Active { turn: Turn::Ended } => "turn ended; completion still unrecorded",
            Self::Active {
                turn: Turn::Running,
            } => "running",
            Self::Active {
                turn: Turn::Unknown,
            } => "turn state unknown; inspect before resuming",
            Self::Active { turn: Turn::AtCap } => "reached its response cap",
            Self::Active { turn: Turn::Gone } => "not running; its turn did not end",
            Self::Uncertain => "launch uncertain; inspect before starting another",
            Self::Completed => "turn completed; verification is separate",
            Self::Stopped { cap: true } => "stopped by response cap",
            Self::Stopped { cap: false } => "stopped by operator",
            Self::Unreadable => "unreadable",
        }
    }
}

const UNSUPPORTED: &str = "The worker state is not supported; inspect SDLC before continuing.";

/// The position of a Tinkery step name: `build` is 1, `build-N` is N; other names are not ours.
fn step_number(name: &str) -> Option<u32> {
    if name == STEP {
        return Some(1);
    }
    let n = name.strip_prefix("build-")?;
    (!n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
        .then(|| n.parse().ok())
        .flatten()
        .filter(|n| *n > 1)
}

/// The newest Tinkery step SDLC reports, the one every worker action addresses.
/// The newest build step takes precedence over every earlier worker's submission.
pub(crate) fn latest_step(steps: &[sdlc::Step]) -> Option<(u32, &sdlc::Step)> {
    steps
        .iter()
        .filter_map(|step| Some((step_number(step.data["name"].as_str()?)?, step)))
        .max_by_key(|(n, _)| *n)
}

/// The name a new step takes after `number`, or `build` when there is none.
fn step_name(number: u32) -> String {
    if number == 1 {
        STEP.into()
    } else {
        format!("{STEP}-{number}")
    }
}

/// One current SDLC observation for presentation and explicitly requested follow-up actions.
#[derive(Clone, Debug)]
struct Snapshot {
    /// Stable source identity used to recheck the next action.
    run: Run,
    /// The step every action addresses: the newest Tinkery step, or `build` before any exists.
    step: String,
    /// The name a new step would take.
    next_step: String,
    /// Effective immutable step pin, empty when there is no step.
    model: String,
    /// Effective cumulative response cap, zero when there is no step.
    responses: usize,
    /// The prepared step's independent verification grant, rechecked before launch or resume.
    verify_worker_commit: bool,
    /// The source-owned outcome of checking this worker's submitted commit.
    candidate: Option<sdlc::CandidateVerification>,
    /// The reviewed step's immutable fingerprint, absent before preparation.
    fingerprint: Option<String>,
    /// The verified Tink at this observation; an unreadable original still allows Stop.
    seed: Result<ready::ReadySeed, String>,
    /// Current source-owned worker state.
    state: State,
    /// SDLC verification state; a completed worker does not imply current verification.
    verification: sdlc::Word<sdlc::Verification>,
    /// Validated source-reported judgment IDs, not a completion or acceptance claim.
    pending_attestations: Vec<String>,
    /// SDLC's next action in its own words.
    next: String,
}

impl Snapshot {
    fn pin(&self) -> Pin {
        Pin {
            step: self.fingerprint.clone(),
            target: self.seed.as_ref().ok().and_then(|seed| seed.target.clone()),
        }
    }
}

/// The reviewed Tink and the fingerprint of the step's fixed session, model, allowance and paths.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pin {
    step: Option<String>,
    target: Option<ready::SeedTarget>,
}

/// Each variant needs its own explicit interface action; none runs after a refresh.
#[derive(Clone, Debug)]
enum Action {
    /// Read current source records without admitting work or writing anything.
    Refresh,
    /// Explicitly retry a prepared step after inspecting its unchanged contract.
    Launch(Pin),
    /// Resume the recorded session under its original cumulative cap.
    Resume(Pin),
    /// Record a finished turn only after current passing checks and SDLC's report/session check.
    Finish,
    /// Run the checkout's verification commands, separately from worker completion.
    Verify,
    /// Prepare and launch a new uniquely named step under this launch's separate allowance,
    /// first opening the build checkout if a refused start left none. Only for a state where
    /// no other action moves the work on, and only while the observed step is unchanged.
    Next { pin: Pin, config: Config },
    /// Stop the known step, never as normal completion. The reason is cap only if the step's
    /// Pi logs show the launcher's cap marker after at least cap responses; otherwise operator.
    Stop,
}

/// The safe follow-up established by the transaction, never inferred from a missing identity.
#[derive(Clone, Debug)]
enum Recovery {
    /// No creation was attempted; the operator may fix the cause and explicitly retry.
    Retry,
    /// Creation may have happened; read SDLC in Watch before any further start.
    Inspect,
    /// A source-owned identity is available for explicit follow-up actions.
    Run(Run),
}

/// A refusal with its transaction-owned explanation and safe follow-up.
#[derive(Clone, Debug)]
struct Failure {
    /// The actual failed boundary and any next step, without an invented success.
    message: String,
    /// Whether retry is safe, inspection is needed, or a pinned run is available.
    recovery: Recovery,
}

/// One finite action owned by the menu across visits. Dropping waits for its bounded command
/// sequence rather than killing admission between its uncertain and active receipts.
struct Job {
    result: mpsc::Receiver<Result<Snapshot, Failure>>,
    worker: Option<JoinHandle<()>>,
}

impl Job {
    /// Start only after the interface explicitly grants the displayed worker action.
    fn start(request: Start) -> Self {
        Self::spawn(move || start(request, "F2 tries again"))
    }

    /// Perform exactly one requested action, rechecking the pinned run before any write.
    fn act(gate: Gate, run: Run, action: Action) -> Self {
        Self::spawn(move || {
            act(&gate, &run, action).map_err(|message| Failure {
                message,
                recovery: Recovery::Run(run),
            })
        })
    }

    fn spawn(work: impl FnOnce() -> Result<Snapshot, Failure> + Send + 'static) -> Self {
        let (send, result) = mpsc::channel();
        let owner = thread::current();
        let worker = thread::spawn(move || {
            let _ = send.send(work());
            owner.unpark();
        });
        Self {
            result,
            worker: Some(worker),
        }
    }

    /// Deliver the action result once; a pending job performs no additional actions.
    fn poll(&mut self) -> Option<Result<Snapshot, Failure>> {
        self.worker.as_ref()?;
        let result = match self.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(Failure {
                message: "The worker request stopped unexpectedly. Inspect SDLC before retrying."
                    .into(),
                recovery: Recovery::Inspect,
            }),
        };
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        Some(result)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn command(root: &Path, args: &[String], deadline: Duration) -> Result<String, String> {
    sdlc::command(root, args, &AtomicBool::new(false), deadline)
}

/// A checkout that cannot be the exact repository root it claims; never a guessed folder.
const MOVED: &str = "The selected checkout moved or is not a canonical repository root. Reopen it.";

fn canonical_root(root: &Path) -> Result<(), String> {
    if !root.is_absolute()
        || root.canonicalize().ok().as_deref() != Some(root)
        || Repo::enclosing(root).as_ref().map(Repo::root) != Some(root)
    {
        return Err(MOVED.into());
    }
    if !sdlc::installed(root) {
        return Err("The named checkout has no SDLC runtime.".into());
    }
    Ok(())
}

fn status(root: &Path, slug: &str) -> Result<sdlc::Run, String> {
    read_status(root, slug, &AtomicBool::new(false), sdlc::DEADLINE)
}

fn read_status(
    root: &Path,
    slug: &str,
    cancel: &AtomicBool,
    deadline: Duration,
) -> Result<sdlc::Run, String> {
    canonical_root(root)?;
    if slug.is_empty()
        || slug.len() > 80
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || slug.starts_with('-')
    {
        return Err("The run name is not supported; no worker action was taken.".into());
    }
    let run = sdlc::status(root, slug, cancel, deadline)?;
    if run.data["slug"].as_str() != Some(slug) {
        return Err("The checkout reported a different run; no worker action was taken.".into());
    }
    Ok(run)
}

fn identity(root: &Path, slug: &str, report: &sdlc::Run) -> Result<Run, String> {
    let value = &report.data;
    let id = value["run_id"]
        .as_str()
        .filter(|id| sdlc::canonical_run_id(id))
        .ok_or("The run has no stable identity.")?;
    let root = match &report.checkout {
        Ok(path) => path.clone().unwrap_or_else(|| root.to_path_buf()),
        Err(sdlc::CheckoutGap::NotText) => return Err("The build checkout is unreadable.".into()),
        Err(sdlc::CheckoutGap::Nul | sdlc::CheckoutGap::Relative) => {
            return Err(MOVED.into());
        }
    };
    canonical_root(&root)?;
    Ok(Run {
        root,
        slug: slug.into(),
        id: id.into(),
    })
}

fn current(run: &Run) -> Result<sdlc::Run, String> {
    let value = status(&run.root, &run.slug)?;
    if identity(&run.root, &run.slug, &value)? != *run {
        return Err("This run or its build checkout changed. No worker action was taken.".into());
    }
    Ok(value)
}

fn require_seed(value: &sdlc::Run) -> Result<ready::ReadySeed, String> {
    runs::confirmed(value).map_err(|_| "The run's original confirmed Tink Contract is unavailable or changed. Recheck it before running work.".into())
}

// A worker action still belongs to the confirmed Tink reviewed with this run.
fn recheck_run_seed(
    seed: Result<ready::ReadySeed, String>,
    target: Option<&ready::SeedTarget>,
) -> Result<ready::ReadySeed, String> {
    let seed = seed?;
    let target = target.ok_or(
        "The reviewed Tink has no verified identity. Read the worker again before running work.",
    )?;
    if seed.target.as_ref() != Some(target) {
        return Err(
            "The run's confirmed Tink changed. Read the worker again before running work.".into(),
        );
    }
    Ok(seed)
}

// Check both the recorded ancestry and the files a newly launched worker will actually read.
fn check_retry_source(run: &Run, target: Option<&ready::SeedTarget>) -> Result<(), String> {
    if let Some(base) = target.and_then(|t| t.retry.as_ref()) {
        base.check_build(&run.root, &run.slug, &source_head(&run.root)?)
            .map_err(|_| "The new build did not start at the confirmed candidate. No worker was launched.")?;
        sdlc::source::check(&run.root, &base.head, |args| git(&run.root, args)).map_err(|why| {
            format!("{why} Inspect the build checkout before launching a worker.")
        })?;
    }
    Ok(())
}

fn source_head(root: &Path) -> Result<String, String> {
    Ok(git(root, &["rev-parse", "--verify", "HEAD"])?.trim().into())
}

fn committed_source(root: &Path) -> Result<String, String> {
    let head = source_head(root)?;
    let changes = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
            ":(exclude)runs",
        ],
    )?;
    if !changes.is_empty() {
        return Err("Commit source changes first. The worker receives the committed checkout; uncommitted source outside runs/ would be omitted.".into());
    }
    Ok(head)
}

/// SDLC's stage 3 commits the run's records, so it refuses without a Git identity. Check the
/// same names it reads (environment, then repository config) before anything is created.
fn committer_identity(root: &Path) -> Result<(), String> {
    for who in ["COMMITTER", "AUTHOR"] {
        for (field, key) in [("NAME", "user.name"), ("EMAIL", "user.email")] {
            let set = std::env::var(format!("GIT_{who}_{field}")).is_ok_and(|v| !v.is_empty())
                || git(root, &["config", key]).is_ok_and(|v| !v.trim().is_empty());
            if !set {
                return Err("Git has no user.name and user.email here, and stage 3 must commit the run's records. Set them (git config user.name …; git config user.email …).".into());
            }
        }
    }
    Ok(())
}

fn start(request: Start, again: &str) -> Result<Snapshot, Failure> {
    let (intake, source_commit) = (|| {
        request.config.validate()?;
        canonical_root(&request.root)?;
        let (intake, seed) = ready::execution(&request.target, &request.root)?;
        request.authorization.check(&seed, &request.config, STEP)?;
        if request.config.verify_worker_commit
            && !sdlc::verifies_worker_commit(&intake.root, &AtomicBool::new(false))?
        {
            return Err("This SDLC runtime does not support Build and verify. Update tink-sdlc before starting.".into());
        }
        if let Some(base) = &request.target.retry {
            base.check_checkout(&request.root)?;
            canonical_root(&intake.root)?;
        }
        let origins = request.record_root.as_ref().ok().and_then(|root| {
            crate::seed_me::connection::origins(
                root,
                &[(&request.target.session, seed.goal.as_str())],
            )
            .ok()
        });
        if let Some(think_record::MadeIn::Repo(origin)) = origins.as_ref().and_then(|o| o.first())
            && origin != &intake.root
        {
            return Err(
                "The selected Tink belongs to a different repository. No worker was started."
                    .into(),
            );
        }
        let source_commit = committed_source(&intake.root)?;
        committer_identity(&intake.root)?;
        if request
            .target
            .retry
            .as_ref()
            .is_some_and(|base| source_commit != base.head)
        {
            return Err("The retry checkout moved off its confirmed starting commit.".into());
        }
        let seeds = runs::seeds(&intake.root, &AtomicBool::new(false))?;
        if runs::started(&seeds, &intake.seed)? {
            return Err(
                "This Tink already has a run. Inspect that run instead of starting another worker."
                    .into(),
            );
        }
        let (_, seed) = ready::execution(&request.target, &intake.root)?;
        request.authorization.check(&seed, &request.config, STEP)?;
        Ok((intake, source_commit))
    })()
    .map_err(|message: String| Failure {
        message: format!("{message} Nothing was started; fix that, then {again}."),
        recovery: Recovery::Retry,
    })?;
    let mut known = None;
    let result = (|| {
        command(
            &intake.root,
            &["new".into(), intake.slug.clone()],
            sdlc::DEADLINE,
        )?;
        let value = status(&intake.root, &intake.slug)?;
        let run = identity(&intake.root, &intake.slug, &value)?;
        known = Some(run.clone());
        ready::execution(&request.target, &intake.root)?;
        command(
            &intake.root,
            &[
                "stage".into(),
                intake.slug.clone(),
                "1".into(),
                "--seed-contract".into(),
                intake.seed.to_string_lossy().into_owned(),
                "--tinkery".into(),
                intake.executable.to_string_lossy().into_owned(),
            ],
            STAGE,
        )?;
        recheck_run_seed(require_seed(&current(&run)?), Some(&request.target))?;
        if let Some(base) = &request.target.retry {
            base.check_checkout(&request.root)?;
        }
        if source_head(&intake.root)? != source_commit {
            return Err("The selected source commit changed during intake. Inspect the run before starting a worker.".into());
        }
        let build = open_build(&intake.root, &run)?;
        known = Some(build.clone());
        check_retry_source(&build, Some(&request.target))?;
        let seed = recheck_run_seed(require_seed(&current(&build)?), Some(&request.target))?;
        request
            .authorization
            .record(&build, &seed, &request.config, "start", STEP)?;
        let prepared = prepare(&build, STEP, &request.config)?;
        let seed = recheck_run_seed(prepared.seed, Some(&request.target))?;
        request.authorization.check(&seed, &request.config, STEP)?;
        check_retry_source(&build, Some(&request.target))?;
        command(&build.root, &step_args(&build, STEP, "launch"), ADMISSION)?;
        snapshot(&build)
    })();
    result.map_err(|message| match known {
        Some(run) => Failure {
            message,
            recovery: Recovery::Run(run),
        },
        None => Failure {
            message: format!(
                "{message} Run {} may have been created. Read it in Watch with --sdlc-root {} before starting more work.",
                intake.slug,
                intake.root.display()
            ),
            recovery: Recovery::Inspect,
        },
    })
}

/// Open stage 3 and require SDLC to move the same run to a different canonical checkout.
fn open_build(intake: &Path, run: &Run) -> Result<Run, String> {
    command(
        intake,
        &["stage".into(), run.slug.clone(), "3".into()],
        STAGE,
    )?;
    let report = status(intake, &run.slug)?;
    let build = identity(intake, &run.slug, &report)?;
    if build.id != run.id || build.root == intake || build.root == run.root {
        return Err(
            "Stage 3 did not report this run's separate build checkout; no worker was started."
                .into(),
        );
    }
    Ok(build)
}

fn step_args(run: &Run, step: &str, action: &str) -> Vec<String> {
    vec!["step".into(), run.slug.clone(), step.into(), action.into()]
}

/// Prepare one pinned step with a fresh report path, and confirm SDLC recorded the displayed
/// model and cap before anything can launch it.
fn prepare(run: &Run, step: &str, config: &Config) -> Result<Snapshot, String> {
    let report = if step == STEP {
        "worker-report.md".to_string()
    } else {
        format!("worker-report-{}.md", &step[STEP.len() + 1..])
    };
    let mut args = step_args(run, step, "prepare");
    args.extend([
        "--report".into(),
        run.root
            .join("runs")
            .join(&run.slug)
            .join(report)
            .to_string_lossy()
            .into_owned(),
        "--model".into(),
        config.model.clone(),
        "--launcher".into(),
        run.root
            .join("_system/scripts/pi-durable-launcher")
            .to_string_lossy()
            .into_owned(),
        "--max-responses".into(),
        config.responses.to_string(),
    ]);
    if config.verify_worker_commit {
        args.push("--verify-worker-commit".into());
    }
    command(&run.root, &args, sdlc::DEADLINE)?;
    let prepared = snapshot(run)?;
    if prepared.step != step
        || prepared.state != State::Prepared
        || prepared.model != config.model
        || prepared.responses != config.responses
        || prepared.verify_worker_commit != config.verify_worker_commit
    {
        return Err("The prepared worker differs from the displayed model, allowance or verification grant. No worker was launched.".into());
    }
    Ok(prepared)
}

/// Read the current run in the separate checkout stage 3 recorded before admitting a worker.
fn build_status(run: &Run) -> Result<sdlc::Run, String> {
    let report = current(run)?;
    if !report.has_build_at(&run.root)? {
        return Err("SDLC has no record that stage 3 opened this checkout for this run. No worker action was taken.".into());
    }
    Ok(report)
}

/// A new worker step needs a verified build checkout and the unchanged step the operator read.
fn next_step(
    gate: &Gate,
    run: &Run,
    value: &sdlc::Run,
    pin: Pin,
    config: &Config,
) -> Result<Snapshot, String> {
    let observed = snapshot_from(run, value)?;
    if observed.fingerprint != pin.step {
        return Err(
            "The worker changed since it was read. Nothing was prepared; read it again.".into(),
        );
    }
    if !observed.state.needs_new_step() {
        return Err(format!(
            "The {} step is {}; use its own keys. n is only for a step that can do nothing more.",
            observed.step,
            observed.state.words()
        ));
    }
    if observed.state == State::Uncertain && gate.agent() {
        return Err("The launch is uncertain, so a worker may still be running. Only the operator can reconcile it before a new step.".into());
    }
    config.validate()?;
    // An active or unreadable step, whatever its name, may still write to this checkout. A
    // prepared step has no session, and an uncertain one was accounted for by the `n` that
    // replaced it; SDLC cannot complete either, so they never block.
    let busy: Vec<&str> = value
        .steps
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|step| {
            step.state.is(sdlc::StepState::Active) || step.state.is(sdlc::StepState::Unreadable)
        })
        .filter_map(|step| step.data["name"].as_str())
        .filter(|name| *name != observed.step)
        .collect();
    if !busy.is_empty() {
        return Err(format!(
            "Step {} is active or unreadable and may still write here. Finish or stop it in SDLC first.",
            busy.join(", ")
        ));
    }
    let target = pin.target.as_ref();
    let seed = recheck_run_seed(observed.seed, target)?;
    gate.check(&seed, config, &observed.next_step)?;
    let mut run = run.clone();
    let first_worker = observed.state == State::NotStarted;
    if first_worker && !value.has_build_at(&run.root)? {
        if target.is_some_and(|t| t.retry.is_some()) {
            return Err("This retry run has no build checkout. Inspect it in Watch; a retry is restarted from Taste.".into());
        }
        if seed.run_name.is_none() {
            return Err("The selected Tink has no usable run name.".into());
        }
        committed_source(&run.root)?;
        committer_identity(&run.root)?;
        run = open_build(&run.root, &run)?;
    }
    let seed = recheck_run_seed(require_seed(&build_status(&run)?), target)?;
    if first_worker {
        check_retry_source(&run, target)?;
    }
    gate.record(&run, &seed, config, "new step", &observed.next_step)?;
    let prepared = prepare(&run, &observed.next_step, config)?;
    let seed = recheck_run_seed(prepared.seed, target)?;
    gate.check(&seed, config, &observed.next_step)?;
    build_status(&run)?;
    if first_worker {
        check_retry_source(&run, target)?;
    }
    command(
        &run.root,
        &step_args(&run, &observed.next_step, "launch"),
        ADMISSION,
    )?;
    snapshot(&run)
}

fn act(gate: &Gate, run: &Run, action: Action) -> Result<Snapshot, String> {
    if matches!(action, Action::Refresh) {
        let value = status(&run.root, &run.slug)?;
        let observed = identity(&run.root, &run.slug, &value)?;
        if observed.id != run.id {
            return Err("This run changed. No worker action was taken.".into());
        }
        return snapshot(&observed);
    }
    let value = current(run)?;
    if matches!(action, Action::Verify) {
        require_seed(&value)?;
    }
    if let Action::Next { pin, config } = action {
        return next_step(gate, run, &value, pin, &config);
    }
    let name = value
        .steps
        .as_deref()
        .and_then(latest_step)
        .and_then(|(_, step)| step.data["name"].as_str())
        .unwrap_or(STEP)
        .to_owned();
    let step = |action: &str| step_args(run, &name, action);
    match action {
        Action::Refresh | Action::Next { .. } => {}
        Action::Launch(pin) => {
            admit(gate, run, snapshot_from(run, &value)?, pin, true)?;
        }
        Action::Resume(pin) => {
            admit(gate, run, snapshot_from(run, &value)?, pin, false)?;
        }
        Action::Finish => {
            // Only a machine-checked pass finishes; pending judgments are not passing checks.
            if !(value.verification.is(sdlc::Verification::Current) && value.receipt_current) {
                return Err("Verify first. Finish needs current passing checks; keep this worker available to repair failures.".into());
            }
            command(&run.root, &step("complete"), sdlc::DEADLINE)?;
        }
        Action::Stop => {
            let mut args = step("complete");
            args.extend([
                "--stopped-by".into(),
                if orientation::stopped_at_cap(run, &name) {
                    "cap"
                } else {
                    "operator"
                }
                .into(),
            ]);
            command(&run.root, &args, sdlc::DEADLINE)?;
        }
        Action::Verify => {
            let verify = &value.data["actions"]["verify"];
            if verify["allowed"].as_bool() != Some(true) {
                return Err(verify["reason"]
                    .as_str()
                    .unwrap_or("This runtime does not permit verification.")
                    .into());
            }
            let timeout = verify["timeout_seconds"]
                .as_u64()
                .filter(|seconds| *seconds > 0)
                .ok_or("The runtime supplied no bounded verification timeout.")?;
            command(
                &run.root,
                &["verify".into(), run.slug.clone()],
                Duration::from_secs(timeout),
            )?;
        }
    }
    snapshot(run)
}

fn admit(gate: &Gate, run: &Run, observed: Snapshot, pin: Pin, launch: bool) -> Result<(), String> {
    let step = &observed.step;
    if observed.fingerprint != pin.step {
        return Err("The worker's model, allowance, session or contract changed. Admission refused; inspect it again.".into());
    }
    if launch && observed.state != State::Prepared {
        return Err(
            "Launch needs a prepared step. An uncertain or active step cannot be launched again."
                .into(),
        );
    }
    if !launch
        && !matches!(
            observed.state,
            State::Active {
                turn: Turn::Ended | Turn::Gone
            }
        )
    {
        return Err("Resume needs an ended turn or a gone worker. A running or unknown turn may still own this session, and a reached cap allows no more responses.".into());
    }
    let target = pin.target.as_ref();
    if launch {
        build_status(run)?;
        check_retry_source(run, target)?;
    }
    let seed = recheck_run_seed(observed.seed, target)?;
    gate.record(
        run,
        &seed,
        &Config {
            model: observed.model,
            responses: observed.responses,
            verify_worker_commit: observed.verify_worker_commit,
        },
        if launch { "launch" } else { "resume" },
        step,
    )?;
    command(
        &run.root,
        &step_args(run, step, if launch { "launch" } else { "resume" }),
        ADMISSION,
    )?;
    Ok(())
}

fn snapshot(run: &Run) -> Result<Snapshot, String> {
    snapshot_from(run, &current(run)?)
}

fn snapshot_from(run: &Run, value: &sdlc::Run) -> Result<Snapshot, String> {
    let steps = value
        .steps
        .as_ref()
        .ok_or("This runtime does not report worker steps.")?;
    let latest = latest_step(steps);
    let name = latest
        .and_then(|(_, step)| step.data["name"].as_str())
        .unwrap_or(STEP)
        .to_owned();
    let next_step = step_name(latest.map_or(1, |(n, _)| n + 1));
    let (state, model, responses, verify_worker_commit, fingerprint) = if let Some((_, step)) =
        latest
    {
        let output = command(&run.root, &step_args(run, &name, "show"), sdlc::DEADLINE)?;
        let contract = sdlc::StepContract::read(
            serde_json::from_str(&output).map_err(|error| error.to_string())?,
            &run.id,
            &run.root,
        )
        .ok_or("The worker contract does not belong to this exact run and checkout.")?;
        let record = &contract.record;
        let model = record["model"]
            .as_str()
            .ok_or("The worker model pin is unavailable.")?
            .to_owned();
        let responses = contract
            .max_responses
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("The worker has no response cap; this interface cannot resume it.")?;
        let verify_worker_commit = match record.get("verify_worker_commit") {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or("The worker verification grant is malformed.")?,
        };
        if step
            .data
            .get("verify_worker_commit")
            .map_or(Some(false), serde_json::Value::as_bool)
            != Some(verify_worker_commit)
        {
            return Err(
                "The worker verification grant differs between its step and run status.".into(),
            );
        }
        Config {
            verify_worker_commit,
            model: model.clone(),
            responses,
        }
        .validate()?;
        for field in ["report", "launcher"] {
            if record[field].as_str().is_none_or(|value| {
                !Path::new(value).is_absolute() || value.chars().any(char::is_control)
            }) {
                return Err(format!(
                    "The worker's {field} path is unavailable or malformed."
                ));
            }
        }
        if record["launcher_sha256"].as_str().is_none_or(|value| {
            value.len() != 64
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        }) {
            return Err("The worker launcher fingerprint is unavailable or malformed.".into());
        }
        if matches!(
            contract.state.known(),
            Some(sdlc::StepState::Active | sdlc::StepState::Completed | sdlc::StepState::Stopped)
        ) && contract
            .session
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err("The worker has no recorded session identity.".into());
        }
        let fixed = serde_json::json!({
            "schema": record["schema"], "run_id": record["run_id"], "checkout": record["checkout"],
            "model": record["model"], "max_responses": record["max_responses"], "session": record["session"],
            "report": record["report"], "launcher": record["launcher"], "launcher_sha256": record["launcher_sha256"],
            "prepared_ns": record["prepared_ns"], "verify_worker_commit": verify_worker_commit,
        });
        let pin = format!("{:x}", Sha256::digest(fixed.to_string().as_bytes()));
        let state = match State::read(&contract.state, &contract.stopped_by, step)? {
            State::Unreadable => return Err(UNSUPPORTED.into()),
            state => state,
        };
        (state, model, responses, verify_worker_commit, Some(pin))
    } else {
        (State::NotStarted, String::new(), 0, false, None)
    };
    Ok(Snapshot {
        run: run.clone(),
        step: name,
        next_step,
        model,
        responses,
        fingerprint,
        verify_worker_commit,
        candidate: latest
            .map(|(_, step)| sdlc::CandidateVerification::read(step))
            .transpose()?
            .flatten(),
        seed: require_seed(value),
        state,
        pending_attestations: value.pending_attestations.clone()?,
        verification: {
            value
                .verification
                .known()
                .ok_or("Verification state is unknown or missing.")?;
            value.verification.clone()
        },
        next: value.data["next_action"]
            .as_str()
            .ok_or("The run's next action is missing.")?
            .into(),
    })
}
