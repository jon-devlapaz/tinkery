//! Explicit repo declarations and one cancellable exact-head preview. No command inference,
//! public URL, operator checkout, agent or durable preview record is supported.

use crate::github::{self, PrUrl};
use crate::process::{self, Task};
use crate::sdlc::{self, DEADLINE};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{Read as _, Write as _},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Exact-head 404: help explains how to add the absent declaration.
pub(super) const NO_DECLARATION: &str = "No preview for this project.";

/// A source-owned local result, bound to its run, checked commit, receipt and original goal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Local {
    root: PathBuf,
    checkout: PathBuf,
    slug: String,
    id: String,
    head: String,
    receipt: sdlc::Receipt,
    step: Option<String>,
    pr: Option<crate::github::PrUrl>,
    seed: Value,
    goal: crate::seed_me::runs::Goal,
}

impl Local {
    /// Require a fresh machine-checked commit; pending judgments never imply acceptance.
    pub(super) fn read(root: &Path, parsed: &sdlc::Run, stop: &AtomicBool) -> Result<Self, String> {
        let candidate = Self::candidate(parsed)?;
        Self::from_run(root, parsed, candidate.as_ref(), stop)
    }

    /// Read only the newest Tinkery step; prior worker results cannot stand in for it.
    pub(super) fn candidate(
        parsed: &sdlc::Run,
    ) -> Result<Option<sdlc::CandidateVerification>, String> {
        match parsed.steps.as_deref().and_then(crate::worker::latest_step) {
            Some((_, step)) => sdlc::CandidateVerification::read(step),
            None if parsed.steps_present && parsed.steps.is_none() => {
                Err("Unreadable worker steps.".into())
            }
            None => Ok(None),
        }
    }

    /// Ordinary Verify covers its checked working tree; worker verification covers an isolated commit.
    pub(super) fn from_run(
        root: &Path,
        parsed: &sdlc::Run,
        candidate: Option<&sdlc::CandidateVerification>,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        let run = &parsed.data;
        let pr = super::links::recorded(run).ok();
        if !parsed.local && !(candidate.is_some() && pr.is_some() && run["closure"].is_null()) {
            return Err("This run is not an open local result; press r.".into());
        }
        let (head, receipt, step) = if let Some(candidate) = candidate {
            let proof = candidate
                .proof
                .as_ref()
                .ok_or_else(|| candidate.summary())?;
            (
                proof.commit.as_str(),
                proof.receipt.clone(),
                Some(proof.step.clone()),
            )
        } else {
            if !parsed.receipt_current
                || !(parsed.receipt_result.is(sdlc::ReceiptResult::Passed)
                    || parsed
                        .verification
                        .is(sdlc::Verification::AwaitingAttestation)
                        && parsed.pending_attestations.is_ok())
            {
                return Err("Local preview needs a current passed verification. Commit and verify, then press r.".into());
            }
            let head = parsed
                .receipt_head
                .as_ref()
                .ok_or("Local result commit is unknown; commit and verify, then press r.")?;
            (head.as_str(), parsed.receipt.clone(), None)
        };
        let slug = run["slug"]
            .as_str()
            .ok_or("Local run locator is unknown.")?;
        let source = match &parsed.checkout {
            Ok(path) => path.as_deref().unwrap_or(root),
            Err(sdlc::CheckoutGap::NotText | sdlc::CheckoutGap::Nul) => {
                return Err(
                    "Local result checkout is invalid; inspect the run and press r.".into(),
                );
            }
            Err(sdlc::CheckoutGap::Relative) => {
                return Err(
                    "Local result checkout must be absolute; inspect the run and press r.".into(),
                );
            }
        };
        if !source.is_absolute() {
            return Err(
                "Local result checkout must be absolute; inspect the run and press r.".into(),
            );
        }
        let checkout = source
            .canonicalize()
            .map_err(|_| "Local result checkout is unavailable.")?;
        let actual = git(&checkout, &["rev-parse", "--show-toplevel"], false, stop)?;
        if Path::new(actual.trim()) != checkout {
            return Err(
                "Local result checkout is not its Git root; inspect the run and press r.".into(),
            );
        }
        if let Some(proof) = candidate.and_then(|c| c.proof.as_ref()) {
            if proof.log
                != format!(
                    "runs/{slug}/steps/{}-candidates/{}/test-log.md",
                    proof.step,
                    proof.commit.as_str()
                )
            {
                return Err("The verification log does not belong to this worker commit.".into());
            }
            if proof.checkout.canonicalize().ok().as_ref() != Some(&checkout) {
                return Err("Worker verification names a different build checkout.".into());
            }
            let resolved = git(
                &checkout,
                &["rev-parse", "--verify", &format!("{head}^{{commit}}")],
                false,
                stop,
            )?;
            if resolved.trim() != head {
                return Err("The checked worker commit is unavailable in this checkout.".into());
            }
        } else {
            sdlc::source::check(&checkout, head, |args| git(&checkout, args, false, stop))
                .map_err(|why| format!("{why} Commit and verify, then press r."))?;
        }
        Ok(Self {
            root: root.to_path_buf(),
            checkout,
            slug: slug.into(),
            id: run["run_id"]
                .as_str()
                .ok_or("Local run identity is unknown.")?
                .into(),
            head: head.into(),
            receipt,
            step,
            pr,
            seed: run["seed_contract"].clone(),
            goal: crate::seed_me::runs::goal(parsed),
        })
    }

    /// The checkout named at launch, whose runtime supplied the local reading.
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// The run whose result the operator reviewed.
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// The build step whose isolated commit was checked, if this is a worker result.
    pub(super) fn step(&self) -> Option<&str> {
        self.step.as_deref()
    }

    /// The exact checked commit, never a newer checkout HEAD or inferred branch.
    pub(super) fn head(&self) -> &str {
        &self.head
    }

    /// The source-owned checkout, shown as local result provenance.
    pub(super) fn checkout(&self) -> &Path {
        &self.checkout
    }

    /// Read the committed blob only; a working-tree edit or symlink cannot supply a command.
    pub(super) fn declaration(&self, stop: &AtomicBool) -> Result<Option<Spec>, String> {
        let found = git(
            &self.checkout,
            &[
                "ls-tree",
                "--name-only",
                &self.head,
                "--",
                "tinkery.preview",
            ],
            false,
            stop,
        )?;
        if found.trim().is_empty() {
            return Ok(None);
        }
        let blob = git(
            &self.checkout,
            &["show", &format!("{}:tinkery.preview", self.head)],
            false,
            stop,
        )?;
        Spec::parse(&blob).map(Some)
    }

    /// Recheck the source run and return the matching status for a preview or retry.
    pub(super) fn recheck(&self, stop: &AtomicBool) -> Result<sdlc::Run, String> {
        let parsed = sdlc::status(&self.root, &self.slug, stop, DEADLINE)?;
        if Self::read(&self.root, &parsed, stop)? != *self {
            return Err(
                "Local result changed since reading. Press r before using this result.".into(),
            );
        }
        if let Some(url) = &self.pr {
            let pr = crate::github::view(&self.root, url, stop)
                .ok_or("Cannot recheck the worker commit against its PR.")?;
            if !pr["url"].as_str().is_some_and(|actual| url.names(actual))
                || pr["headRefOid"].as_str() != Some(self.head.as_str())
            {
                return Err("The PR head differs from the checked worker commit. Press r.".into());
            }
        }
        Ok(parsed)
    }

    /// Display check statements from this exact commit. Missing older definitions leave their IDs visible.
    pub(super) fn seed_statements(
        &self,
        stop: &AtomicBool,
    ) -> std::collections::HashMap<String, String> {
        let mut statements = std::collections::HashMap::new();
        let blob = format!("{}:runs/{}/seed-checks.json", self.head, self.slug);
        if let Ok(text) = git(&self.checkout, &["show", &blob], false, stop)
            && let Ok(records) = serde_json::from_str::<Value>(&text)
            && let Some(items) = records["items"].as_array()
        {
            for item in items {
                if let (Some(id), Some(words)) = (item["id"].as_str(), item["statement"].as_str()) {
                    statements.insert(id.into(), crate::shown_line(words));
                }
            }
        }
        statements
    }
}

/// An explicit PR result or a fresh machine-checked local result; never a guessed repository.
#[derive(Clone, Debug)]
pub(super) enum Source {
    GitHub { url: PrUrl, head: String },
    Local(Local),
}

impl Source {
    fn head(&self) -> &str {
        match self {
            Self::GitHub { head, .. } => head,
            Self::Local(local) => local.head(),
        }
    }
}

/// A declared shell line and loopback-only HTTP address from the exact result commit.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    command: String,
    url: String,
}

impl Spec {
    fn parse(source: &str) -> Result<Self, String> {
        let spec: Self = serde_json::from_str(source).map_err(|_| {
            "Invalid tinkery.preview; declare one JSON object with command and url.".to_owned()
        })?;
        if spec.command.trim().is_empty()
            || spec.command.len() > 4096
            || spec.command.chars().any(char::is_control)
        {
            return Err("Invalid preview command; use one nonempty shell line.".into());
        }
        spec.address()?;
        Ok(spec)
    }

    fn address(&self) -> Result<(SocketAddr, &str), String> {
        let invalid = || "Preview URL must be http://127.0.0.1:PORT/path (local only).".to_owned();
        let rest = self
            .url
            .strip_prefix("http://127.0.0.1:")
            .ok_or_else(invalid)?;
        if self
            .url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
            || rest.contains(['#', '?', '@'])
        {
            return Err(invalid());
        }
        let (port, path) = rest
            .split_once('/')
            .map_or((rest, "/"), |(port, _)| (port, &rest[port.len()..]));
        let port: u16 = port.parse().map_err(|_| invalid())?;
        if port == 0 {
            return Err(invalid());
        }
        Ok((SocketAddr::from(([127, 0, 0, 1], port)), path))
    }

    /// Exact command and full commit disclosure, shown before v can execute it.
    pub(super) fn disclosure(&self, head: &str) -> String {
        format!(
            "v run {:?} at {head}\nLocal preview: {}",
            self.command, self.url
        )
    }

    /// The exact command and address on the review, before v can execute it; the commit is
    /// checked at launch and shown in details.
    pub(super) fn offer(&self) -> String {
        format!("v runs {:?}, then opens {}", self.command, self.url)
    }
}

/// Read only the declared file at this snapshot's commit; absence is not inferred from scripts.
pub(super) fn declaration(
    root: &Path,
    url: &PrUrl,
    head: &str,
    stop: &AtomicBool,
) -> Result<Option<Spec>, String> {
    match github::file(root, url, "tinkery.preview", head, stop) {
        Ok(Some(source)) => Spec::parse(&source).map(Some),
        Ok(None) => Ok(None),
        Err(()) => {
            Err("Couldn't read tinkery.preview at this commit. Check gh access and press r.".into())
        }
    }
}

/// Own the preview through readiness and browser navigation; dropping stops and reaps it.
pub(super) struct Preview {
    _worker: Task<()>,
    status: Arc<Mutex<String>>,
}

impl Preview {
    /// Start only after the explicit v action, using the already-disclosed declaration.
    pub(super) fn start(source: Source, spec: Spec) -> Self {
        let status = Arc::new(Mutex::new(
            "Preparing temporary exact-commit checkout… Esc stops.".into(),
        ));
        let progress = status.clone();
        let worker = Task::start(move |stop| {
            if let Err(why) = run(&source, &spec, stop, &progress) {
                *progress.lock().unwrap() =
                    format!("Preview stopped: {why} Press Esc, then v to retry.");
            }
            Ok(())
        });
        Self {
            _worker: worker,
            status,
        }
    }

    /// Current lifecycle state only; never claims the app was accepted or inspected.
    pub(super) fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        process::stop(&mut self.0);
    }
}

pub(super) fn git(
    root: &Path,
    args: &[&str],
    github: bool,
    stop: &AtomicBool,
) -> Result<String, String> {
    let mut command = Command::new("git");
    command.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fileMode=true",
        "-c",
        "credential.helper=",
    ]);
    if github {
        command.args(["-c", "credential.helper=!gh auth git-credential"]);
    }
    command
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0");
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_CONFIG_COUNT",
    ] {
        command.env_remove(key);
    }
    process::text(root, command, "git", stop, DEADLINE)
}

fn run(
    source: &Source,
    spec: &Spec,
    stop: &AtomicBool,
    progress: &Mutex<String>,
) -> Result<(), String> {
    if let Source::Local(local) = source {
        local.recheck(stop)?;
    }
    let temp = tempfile::Builder::new()
        .prefix("tinkery-TEST-preview-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let root = temp.path();
    let (repository, github) = match source {
        Source::GitHub { url, .. } => (format!("https://github.com/{}.git", url.repo()), true),
        Source::Local(local) => (local.checkout.to_string_lossy().into_owned(), false),
    };
    let head = source.head();
    git(root, &["init", "--quiet"], github, stop)?;
    git(
        root,
        &["fetch", "--quiet", "--depth=1", &repository, head],
        github,
        stop,
    )?;
    git(
        root,
        &["checkout", "--quiet", "--detach", "FETCH_HEAD"],
        github,
        stop,
    )?;
    if git(root, &["rev-parse", "HEAD"], github, stop)?.trim() != head {
        return Err("Checkout commit disagrees with the displayed result.".into());
    }
    // Read the blob, not a working-tree symlink or checkout-filter output.
    let checked = Spec::parse(&git(root, &["show", "HEAD:tinkery.preview"], github, stop)?)?;
    if &checked != spec {
        return Err("Preview declaration changed; press r before running.".into());
    }
    if let Source::Local(local) = source {
        local.recheck(stop)?;
    }
    let (address, path) = spec.address()?;
    if TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_ok() {
        return Err("Preview port is already in use; stop that server before retrying.".into());
    }
    let home = root.join("TEST-home");
    std::fs::create_dir(&home).map_err(|e| e.to_string())?;
    if stop.load(Ordering::SeqCst) {
        return Err("Cancelled.".into());
    }
    let child = process::spawn(
        Command::new("sh")
            .args(["-c", &spec.command])
            .current_dir(root)
            .env("HOME", &home)
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .map_err(|e| format!("Couldn't start declared command: {e}"))?;
    let mut process = Process(child);
    *progress.lock().unwrap() = format!("Waiting for {}… Esc stops.", spec.url);
    let until = Instant::now() + DEADLINE;
    while !stop.load(Ordering::SeqCst) {
        if let Some(status) = process.0.try_wait().map_err(|e| e.to_string())? {
            return Err(format!(
                "Declared command exited ({status}); check it externally."
            ));
        }
        if answers(address, path, stop, until) {
            break;
        }
        if Instant::now() >= until {
            return Err(format!(
                "{} did not answer within 30 seconds. The command must listen on 127.0.0.1; a server on localhost may listen only on ::1.",
                spec.url
            ));
        }
        thread::sleep(Duration::from_millis(50));
    }
    if stop.load(Ordering::SeqCst) {
        return Ok(());
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut opener = Command::new(program);
    opener.arg(&spec.url);
    process::text(root, opener, program, stop, DEADLINE)
        .map_err(|_| "Couldn't open browser; check the default opener.".to_owned())?;
    *progress.lock().unwrap() = format!("Local URL answered; sent {} to browser.", spec.url);
    while !stop.load(Ordering::SeqCst) {
        if let Some(status) = process.0.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("Declared command exited ({status})."));
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

// Keep one slow response alive across short cancellation polls instead of abandoning it.
fn answers(address: SocketAddr, path: &str, stop: &AtomicBool, deadline: Instant) -> bool {
    let until = deadline.min(Instant::now() + Duration::from_secs(2));
    let Some(left) = until.checked_duration_since(Instant::now()) else {
        return false;
    };
    if stop.load(Ordering::SeqCst) || left.is_zero() {
        return false;
    }
    let Ok(mut stream) = TcpStream::connect_timeout(&address, left.min(Duration::from_millis(500)))
    else {
        return false;
    };
    let poll = Duration::from_millis(100);
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() || stream.set_write_timeout(Some(left.min(poll))).is_err() {
        return false;
    }
    if write!(stream, "GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n").is_err() {
        return false;
    }
    let mut response = Vec::new();
    let mut bytes = [0; 128];
    while !stop.load(Ordering::SeqCst) && response.len() < 1024 {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left.min(poll))).is_err() {
            return false;
        }
        let capacity = bytes.len().min(1024 - response.len());
        match stream.read(&mut bytes[..capacity]) {
            Ok(0) => return false,
            Ok(n) => {
                response.extend_from_slice(&bytes[..n]);
                if let Some(end) = response.iter().position(|b| *b == b'\n') {
                    return Instant::now() < until
                        && !stop.load(Ordering::SeqCst)
                        && successful_status(&response[..=end]);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return false,
        }
    }
    false
}

fn successful_status(line: &[u8]) -> bool {
    let Some(line) = line.strip_suffix(b"\r\n") else {
        return false;
    };
    let Ok(line) = std::str::from_utf8(line) else {
        return false;
    };
    let mut words = line.split_ascii_whitespace();
    matches!(words.next(), Some("HTTP/1.0" | "HTTP/1.1"))
        && words.next().is_some_and(|status| {
            status.len() == 3
                && status.starts_with('2')
                && status.bytes().all(|b| b.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn contract_refuses_receipt_result() {
        let run = sdlc::Run::parse(&serde_json::json!({
            "pr":null, "closure":null, "verification_status":"current",
            "verification":{"passed":true, "result":"TEST-unsupported"}
        }));
        assert_eq!(
            Local::read(Path::new("/TEST/unopened"), &run, &AtomicBool::new(false)).unwrap_err(),
            "Local preview needs a current passed verification. Commit and verify, then press r."
        );
    }

    #[test]
    fn a_closed_run_is_never_an_open_local_result() {
        let run = sdlc::Run::parse(&serde_json::json!({
            "pr":null, "closure":{"outcome":"abandoned"}, "verification_status":"current",
            "verification":{"passed":true, "result":"passed"}
        }));
        assert_eq!(
            Local::read(Path::new("/TEST/unopened"), &run, &AtomicBool::new(false)).unwrap_err(),
            "This run is not an open local result; press r."
        );
    }

    fn probe(address: SocketAddr) -> bool {
        answers(
            address,
            "/",
            &AtomicBool::new(false),
            Instant::now() + DEADLINE,
        )
    }

    fn receive_request(listener: TcpListener) -> Option<TcpStream> {
        listener.set_nonblocking(true).unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= until {
                        return None;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("test server couldn't accept: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let _ = stream.read(&mut [0; 2048]);
        Some(stream)
    }

    fn response(chunks: Vec<(u64, &'static [u8])>) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let Some(mut stream) = receive_request(listener) else {
                return;
            };
            for (delay, bytes) in chunks {
                thread::sleep(Duration::from_millis(delay));
                if stream.write_all(bytes).is_err() {
                    break;
                }
            }
        });
        (address, worker)
    }

    #[test]
    fn readiness_accepts_a_loaded_servers_delayed_status() {
        let (address, server) = response(vec![(250, b"HTTP/1.0 200 OK\r\n\r\n")]);
        let answered = probe(address);
        server.join().unwrap();
        assert!(answered, "a healthy server taking 250 ms was abandoned");
    }

    #[test]
    fn readiness_accepts_a_status_line_fragmented_across_read_timeouts() {
        let (address, server) = response(vec![
            (0, b"H"),
            (125, b"TTP/1.1 "),
            (125, b"20"),
            (125, b"0 OK\r\n\r\n"),
        ]);
        let answered = probe(address);
        server.join().unwrap();
        assert!(
            answered,
            "a partial TCP read was mistaken for a complete HTTP status"
        );
    }

    #[test]
    fn readiness_never_accepts_a_success_after_the_overall_deadline() {
        let (address, server) = response(vec![(250, b"HTTP/1.0 200 OK\r\n\r\n")]);
        let answered = answers(
            address,
            "/",
            &AtomicBool::new(false),
            Instant::now() + Duration::from_millis(50),
        );
        server.join().unwrap();
        assert!(
            !answered,
            "the overall deadline was replaced by a fresh attempt budget"
        );
    }

    #[test]
    fn readiness_cancels_an_inflight_silent_response_without_waiting_for_the_attempt_budget() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (request, requested) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        let server = thread::spawn(move || {
            let Some(_stream) = receive_request(listener) else {
                return;
            };
            request.send(()).unwrap();
            let _ = released.recv_timeout(Duration::from_secs(3));
        });
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (send, result) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            send.send(answers(address, "/", &cancelled, Instant::now() + DEADLINE))
                .unwrap();
        });
        requested.recv_timeout(Duration::from_secs(3)).unwrap();
        stop.store(true, Ordering::SeqCst);
        let outcome = result.recv_timeout(Duration::from_secs(1));
        let _ = release.send(());
        worker.join().unwrap();
        server.join().unwrap();
        assert!(!outcome.expect("cancellation waited for the two-second attempt budget"));
    }

    #[test]
    fn readiness_requires_a_complete_valid_success_status() {
        for line in [b"HTTP/1.0 200 OK\r\n".as_slice(), b"HTTP/1.1 299 Ready\r\n"] {
            assert!(successful_status(line));
        }
        for line in [
            b"HTTP/1.1 200".as_slice(),
            b"HTTP/1.1 2000 Bad\r\n",
            b"HTTP/1.1 503 Unavailable\r\n",
            b"HTTP/1.9 200 Bad\r\n",
            b"not HTTP 200\r\n",
        ] {
            assert!(!successful_status(line), "{line:?}");
        }
    }

    #[test]
    fn declarations_refuse_public_or_ambiguous_urls_and_empty_commands() {
        for url in [
            "https://example.com",
            "http://localhost:5173",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:12@evil/",
            "http://127.0.0.1:80/\r\nx",
        ] {
            assert!(
                Spec::parse(&serde_json::json!({"command":"TEST preview", "url":url}).to_string())
                    .is_err(),
                "{url}"
            );
        }
        assert!(Spec::parse(r#"{"command":" ","url":"http://127.0.0.1:5173/"}"#).is_err());
        let spec =
            Spec::parse(r#"{"command":"TEST preview","url":"http://127.0.0.1:5173/"}"#).unwrap();
        assert!(spec.disclosure(&"a".repeat(40)).contains("TEST preview"));
    }
}
