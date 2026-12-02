//! Public worker transactions against a logging TEST SDLC process; no provider or operator data.

use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use std::process::Command;
use std::{fs, time::Instant};

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
    log: PathBuf,
    request: Start,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::Builder::new()
            .prefix("tinkery-TEST-worker-'")
            .tempdir()
            .unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("TEST-source");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("_system/scripts")).unwrap();
        let session = base.join("TEST-sessions/TEST-session");
        fs::create_dir_all(&session).unwrap();
        crate::seed_me::ledger::fixtures::confirmed(&session, "TEST exact goal  \nline two", "r1");
        let target = ready::read(&session, Some(&root))
            .unwrap()
            .unwrap()
            .target
            .unwrap();
        let records = base.join("TEST-records");
        fs::create_dir(&records).unwrap();
        let state = base.join("TEST-state.json");
        let log = base.join("TEST-commands.jsonl");
        fs::write(
            &state,
            json!({
                "source": root, "build": base.join("TEST-build"), "log": log,
                "id": "11111111-1111-4111-8111-111111111111", "exists": false,
                "verification": "not-run", "turn": "not-ended", "calls": 0
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join("_system/scripts/sdlc.py"),
            SCRIPT.replace("@STATE@", &serde_json::to_string(&state).unwrap()),
        )
        .unwrap();
        fs::write(
            root.join("_system/scripts/pi-durable-launcher"),
            "TEST adapter",
        )
        .unwrap();
        fs::write(root.join("context.txt"), "TEST committed context\n").unwrap();
        fs::write(root.join("AGENTS.md"), "TEST committed instructions\n").unwrap();
        fs::write(root.join(".gitignore"), "cache/\n").unwrap();
        git_test(&root, &["init", "-q"]);
        git_test(&root, &["config", "user.name", "TEST Worker"]);
        git_test(&root, &["config", "user.email", "test@localhost"]);
        git_test(&root, &["add", "."]);
        git_test(&root, &["commit", "-qm", "TEST baseline"]);
        let request = Start {
            target,
            root: root.clone(),
            record_root: Ok(records),
            authorization: Gate::new(false, Ok(None)),
            authority_note: String::new(),
            config: Config {
                verify_worker_commit: false,
                model: "test/exact:low".into(),
                responses: 3,
            },
        };
        Self {
            _temp: temp,
            root,
            state,
            log,
            request,
        }
    }

    fn edit(&self, change: impl FnOnce(&mut Value)) {
        let mut value: Value = serde_json::from_slice(&fs::read(&self.state).unwrap()).unwrap();
        change(&mut value);
        fs::write(&self.state, value.to_string()).unwrap();
    }

    fn commands(&self) -> Vec<Vec<String>> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn start(&self) -> Snapshot {
        wait(Job::start(self.request.clone())).unwrap()
    }
}

fn git_test(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=TEST Worker",
            "-c",
            "user.email=test@localhost",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn wait(mut job: Job) -> Result<Snapshot, Failure> {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(result) = job.poll() {
            return result;
        }
        assert!(Instant::now() < end, "worker transaction timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

fn contract_worker_refusal(change: impl FnOnce(&mut Value), expected: &str) {
    let fixture = Fixture::new();
    let started = fixture.start();
    fixture.edit(change);
    let failure = wait(Job::act(
        fixture.request.authorization.clone(),
        started.run,
        Action::Refresh,
    ))
    .unwrap_err();
    assert_eq!(failure.message, expected);
}

#[test]
fn contract_refuses_worker_verification() {
    contract_worker_refusal(
        |value| value["verification"] = "TEST-unsupported".into(),
        "Verification state is unknown or missing.",
    );
}

#[test]
fn contract_refuses_worker_state() {
    contract_worker_refusal(
        |value| value["step"]["state"] = "TEST-unsupported".into(),
        "The worker state is not supported; inspect SDLC before continuing.",
    );
}

#[test]
fn contract_refuses_worker_turn() {
    contract_worker_refusal(
        |value| value["turn"] = "TEST-unsupported".into(),
        "The worker turn is not reported in a supported form.",
    );
}

#[test]
fn contract_refuses_worker_stop() {
    contract_worker_refusal(
        |value| {
            value["step"]["state"] = "stopped".into();
            value["step"]["stopped_by"] = "TEST-unsupported".into();
        },
        "The stopped worker has no known stop reason.",
    );
}

#[test]
fn no_allowance_or_invalid_pin_runs_no_commands() {
    for config in [
        Config::default(),
        Config {
            verify_worker_commit: false,
            model: "test/exact:low".into(),
            responses: 0,
        },
        Config {
            verify_worker_commit: false,
            model: "default".into(),
            responses: 3,
        },
        Config {
            verify_worker_commit: false,
            model: "test/*:low".into(),
            responses: 3,
        },
    ] {
        let fixture = Fixture::new();
        let mut request = fixture.request.clone();
        request.config = config;
        assert!(wait(Job::start(request)).is_err());
        assert!(fixture.commands().is_empty());
    }
}

#[test]
fn changed_selected_seed_refuses_before_any_command() {
    let fixture = Fixture::new();
    fs::write(
        ready::path(&fixture.request.target.session),
        "TEST replaced seed",
    )
    .unwrap();
    assert!(
        wait(Job::start(fixture.request.clone()))
            .unwrap_err()
            .message
            .contains("Tink")
    );
    assert!(fixture.commands().is_empty());
}

#[test]
fn stale_selected_version_refuses_even_when_seed_bytes_are_unchanged() {
    let fixture = Fixture::new();
    let mut request = fixture.request.clone();
    request.target.version += 1;
    assert!(
        wait(Job::start(request))
            .unwrap_err()
            .message
            .contains("Tink")
    );
    assert!(fixture.commands().is_empty());
}

#[test]
fn known_different_repository_refuses_before_any_command() {
    let fixture = Fixture::new();
    let other = fixture.root.parent().unwrap().join("TEST-other");
    fs::create_dir_all(other.join(".git")).unwrap();
    think_record::write(
        fixture.request.record_root.as_ref().unwrap(),
        &think_record::Session {
            origin: &think_record::Origin::simulated(),
            turns: &[],
            checks: vec![],
            goal: "TEST exact goal  \nline two",
            seed_me_session: &fixture.request.target.session,
            repo: Some(&other),
            confirmed: std::time::SystemTime::now(),
        },
    )
    .unwrap();
    assert!(
        wait(Job::start(fixture.request.clone()))
            .unwrap_err()
            .message
            .contains("different repository")
    );
    assert!(fixture.commands().is_empty());
}

#[test]
fn authored_source_changes_refuse_before_run_creation_or_admission() {
    for kind in ["tracked", "staged", "untracked"] {
        let fixture = Fixture::new();
        let path = fixture.root.join(if kind == "untracked" {
            "new-context.txt"
        } else {
            "context.txt"
        });
        fs::write(&path, "TEST uncommitted context\n").unwrap();
        if kind == "staged" {
            git_test(&fixture.root, &["add", "context.txt"]);
            // Staged and worktree changes can cancel in `git diff HEAD`; both still matter.
            fs::write(&path, "TEST committed context\n").unwrap();
        }
        let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
        assert!(failure.message.contains("Commit source changes first"));
        assert!(matches!(failure.recovery, Recovery::Retry));
        assert!(fixture.commands().is_empty());
        assert!(!fixture.root.join("runs").exists());
    }
}

#[test]
fn ignored_cache_run_records_and_runtime_generated_rules_do_not_block_start() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("cache")).unwrap();
    fs::write(fixture.root.join("cache/TEST-cache"), "TEST ignored cache").unwrap();
    fs::create_dir_all(fixture.root.join("runs/TEST-old")).unwrap();
    fs::write(
        fixture.root.join("runs/TEST-old/receipt.json"),
        "TEST existing receipt",
    )
    .unwrap();
    fixture.edit(|value| value["generated_rules"] = true.into());
    assert_eq!(
        fixture.start().state,
        State::Active {
            turn: Turn::Running
        }
    );
}

fn confirmed_retry(fixture: &Fixture) -> Start {
    use crate::seed_me::{ledger, retry};
    let old = &fixture.request.target.session;
    let checkout = fixture
        ._temp
        .path()
        .canonicalize()
        .unwrap()
        .join("TEST-retry");
    git_test(
        &fixture.root,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            checkout.to_str().unwrap(),
            "HEAD",
        ],
    );
    let base = retry::Base {
        checkout,
        head: source_head(&fixture.root).unwrap(),
    };
    let session = ledger::initialize(old.parent().unwrap(), "2026-11-06T00:00:00+00:00").unwrap();
    let previous = ledger::load(old).unwrap();
    retry::prior(&ready::path(old), previous["goal"].string().unwrap())
        .unwrap()
        .save(&session, &base, "TEST try with another sample", "TEST-run")
        .unwrap();
    ledger::set_checks(&session, &ledger::read_checks(old).unwrap()).unwrap();
    // Redraft the same TEST checks with the saved retry's own decisions and reviewed base.
    let new = ledger::load(&session).unwrap();
    let draft = fs::read_to_string(ready::path(old))
        .unwrap()
        .replace(
            &ledger::decisions_block(&previous).unwrap(),
            &ledger::decisions_block(&new).unwrap(),
        )
        .replace("status: confirmed for intake", "status: draft")
        .lines()
        .filter(|line| !line.starts_with("Confirmed by:"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(ready::path(&session), format!("{draft}\n")).unwrap();
    ledger::confirm_seed(
        &session,
        "r1",
        "TEST confirmed retry",
        "2026-11-06T00:00:00+00:00",
    )
    .unwrap();
    let seed = ready::read(&session, Some(&fixture.root)).unwrap().unwrap();
    Start {
        target: seed.target.unwrap(),
        ..fixture.request.clone()
    }
}

#[test]
fn agent_retry_with_matching_relay_refuses_before_creation() {
    let fixture = Fixture::new();
    let mut request = confirmed_retry(&fixture);
    let file = fixture._temp.path().join("TEST-relay.json");
    fs::write(
        &file,
        json!({
            "words": "TEST operator authorizes this exact retry",
            "seed_sha256": request.target.sha256,
            "model": request.config.model,
            "responses": request.config.responses,
        })
        .to_string(),
    )
    .unwrap();
    request.authorization = Gate::new(true, Relay::read(Some(&file)));
    let failure = wait(Job::start(request)).unwrap_err();
    assert!(
        failure.message.contains("alternate worktrees"),
        "{failure:?}"
    );
    assert!(
        fixture.commands().is_empty(),
        "unauthorized admission: retry created work"
    );
}

#[test]
fn retry_handoff_requires_the_reviewed_detached_commit_for_both_entry_points() {
    let fixture = Fixture::new();
    let request = confirmed_retry(&fixture);
    let base = request.target.retry.as_ref().unwrap();
    let ready = |root: &Path| {
        ready::read(&request.target.session, Some(root))
            .unwrap()
            .unwrap()
    };
    let copy = ready(&fixture.root).commands.unwrap();
    let other = fixture._temp.path().join("TEST-unrelated");
    fs::create_dir(&other).unwrap();
    git_test(&other, &["init", "-q"]);
    assert!(ready(&other).commands.is_none());
    for switch in [
        vec!["switch", "-q", "-c", "TEST-unexpected-branch"],
        vec![
            "commit",
            "--allow-empty",
            "-qm",
            "TEST other hash with identical tree",
        ],
    ] {
        git_test(&base.checkout, &switch);
        assert!(ready(&fixture.root).commands.is_none());
        let manual = Command::new("sh").arg("-c").arg(&copy).status().unwrap();
        assert!(!manual.success());
        let failure = wait(Job::start(request.clone())).unwrap_err();
        assert!(
            failure.message.contains("detached checkout"),
            "{}",
            failure.message
        );
        assert!(fixture.commands().is_empty());
        git_test(&base.checkout, &["switch", "-q", "--detach", &base.head]);
    }
    assert!(
        Command::new("sh")
            .arg("-c")
            .arg(&copy)
            .status()
            .unwrap()
            .success()
    );
    let commands = fixture.commands();
    assert_eq!(commands[0][0], "new");
    assert!(commands[0][1].starts_with("retry-"));
    assert_eq!(commands[1][1], commands[0][1]);
    assert_eq!(commands.len(), 2);
    assert!(!fixture.root.join("runs").exists());
}

#[test]
fn retry_worker_accepts_only_the_candidate_plus_its_new_sdlc_evidence() {
    for project_edit in [false, true] {
        let fixture = Fixture::new();
        let request = confirmed_retry(&fixture);
        let base = request.target.retry.as_ref().unwrap();
        fixture.edit(|state| {
            state["source"] = json!(base.checkout);
            state["retry_stage"] = json!(project_edit);
        });
        let job = wait(Job::start(request));
        if project_edit {
            assert!(
                job.unwrap_err()
                    .message
                    .contains("did not start at the confirmed candidate")
            );
            assert!(!fixture.commands().iter().any(|cmd| cmd[0] == "step"));
        } else {
            let built = job.unwrap();
            assert_eq!(
                built.state,
                State::Active {
                    turn: Turn::Running
                }
            );
            assert_ne!(built.run.root, fixture.root);
            assert_ne!(built.run.slug, "test");
            assert!(!fixture.root.join("runs").exists());
        }
    }
}

#[test]
fn retry_worker_refuses_project_edits_after_checkout_and_at_prepared_launch() {
    for edit_at in ["checkout", "prepare"] {
        let fixture = Fixture::new();
        let request = confirmed_retry(&fixture);
        let base = request.target.retry.as_ref().unwrap();
        fixture.edit(|s| {
            s["source"] = json!(base.checkout);
            s["retry_stage"] = false.into();
            s["edit_at"] = edit_at.into();
        });
        let failure = wait(Job::start(request)).unwrap_err();
        assert!(
            failure.message.contains("Local source"),
            "{}",
            failure.message
        );
        let attempted = |verb| {
            fixture
                .commands()
                .iter()
                .any(|c| c[0] == "step" && c[3] == verb)
        };
        assert_eq!(attempted("prepare"), edit_at == "prepare");
        assert!(!attempted("launch"));
        if edit_at == "checkout" {
            let Recovery::Run(run) = failure.recovery else {
                panic!("{failure:?}");
            };
            let gate = Gate::new(false, Ok(None));
            let read = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
            let recover = || {
                Job::act(
                    gate.clone(),
                    run.clone(),
                    Action::Next {
                        pin: read.pin(),
                        config: fixture.request.config.clone(),
                    },
                )
            };
            assert!(
                wait(recover())
                    .unwrap_err()
                    .message
                    .contains("Local source")
            );
            assert!(!attempted("prepare"));
            git_test(&run.root, &["restore", "context.txt"]);
            fixture.edit(|s| s["edit_at"] = "prepare".into());
            assert!(
                wait(recover())
                    .unwrap_err()
                    .message
                    .contains("Local source")
            );
            assert!(attempted("prepare"));
            assert!(!attempted("launch"));
        } else {
            let Recovery::Run(run) = failure.recovery else {
                panic!("{failure:?}");
            };
            let prepared = wait(Job::act(
                Gate::new(false, Ok(None)),
                run.clone(),
                Action::Refresh,
            ))
            .unwrap();
            let launch = || {
                Job::act(
                    Gate::new(false, Ok(None)),
                    run.clone(),
                    Action::Launch(prepared.pin()),
                )
            };
            // The separate "launch prepared worker" key must recheck the same source boundary.
            assert!(wait(launch()).unwrap_err().message.contains("Local source"));
            assert!(!attempted("launch"));
            fs::remove_file(run.root.join("extra-context.txt")).unwrap();
            assert_eq!(
                wait(launch()).unwrap().state,
                State::Active {
                    turn: Turn::Running
                }
            );
        }
    }
}

#[test]
fn source_commit_changed_during_intake_refuses_before_worktree_or_admission() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["advance_head"] = true.into());
    let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
    assert!(failure.message.contains("source commit changed"));
    assert!(matches!(failure.recovery, Recovery::Run(_)));
    assert!(
        !fixture
            .commands()
            .iter()
            .any(|args| args[0] == "step" || (args[0] == "stage" && args[2] == "3"))
    );
}

#[test]
fn starts_once_through_exact_argv_and_source_owned_isolated_checkout() {
    let fixture = Fixture::new();
    let snapshot = fixture.start();
    assert_eq!(snapshot.model, "test/exact:low");
    assert_eq!(snapshot.responses, 3);
    assert_eq!(
        snapshot.state,
        State::Active {
            turn: Turn::Running
        }
    );
    assert_ne!(snapshot.run.root, fixture.root);
    let commands = fixture.commands();
    let writes: Vec<_> = commands
        .iter()
        .filter(|args| {
            !matches!(args[0].as_str(), "status") && args.last().is_none_or(|s| s != "show")
        })
        .collect();
    assert_eq!(
        writes
            .iter()
            .map(|args| args[0].as_str())
            .collect::<Vec<_>>(),
        ["new", "stage", "stage", "step", "step"]
    );
    assert_eq!(writes[1][2], "1");
    assert_eq!(
        writes[2],
        &vec!["stage".to_owned(), "test".into(), "3".into()]
    );
    let prepared = writes[3];
    assert_eq!(&prepared[..4], ["step", "test", "build", "prepare"]);
    assert_eq!(
        prepared[5],
        snapshot
            .run
            .root
            .join("runs/test/worker-report.md")
            .to_str()
            .unwrap()
    );
    assert_eq!(prepared[7], "test/exact:low");
    assert_eq!(
        prepared[9],
        snapshot
            .run
            .root
            .join("_system/scripts/pi-durable-launcher")
            .to_str()
            .unwrap()
    );
    assert_eq!(prepared[11], "3");
    assert!(
        wait(Job::start(fixture.request.clone()))
            .unwrap_err()
            .message
            .contains("already has a run")
    );
    assert_eq!(
        fixture
            .commands()
            .iter()
            .filter(|args| args.last().is_some_and(|arg| arg == "launch"))
            .count(),
        1
    );
}

#[test]
fn source_change_after_intake_stops_before_stage_three_or_provider() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["change_seed"] = true.into());
    let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
    assert!(matches!(failure.recovery, Recovery::Run(_)));
    assert!(
        !fixture
            .commands()
            .iter()
            .any(|args| args[0] == "step" || (args[0] == "stage" && args[2] == "3"))
    );
}

#[test]
fn refused_admission_keeps_known_run_and_never_retries() {
    for refusal in ["gate", "uncertain"] {
        let fixture = Fixture::new();
        fixture.edit(|value| value["refusal"] = refusal.into());
        let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
        let Recovery::Run(run) = failure.recovery else {
            panic!("{failure:?}");
        };
        let refreshed = wait(Job::act(Gate::new(false, Ok(None)), run, Action::Refresh)).unwrap();
        assert_eq!(
            refreshed.state,
            if refusal == "uncertain" {
                State::Uncertain
            } else {
                State::Prepared
            }
        );
        assert_eq!(
            fixture
                .commands()
                .iter()
                .filter(|args| args.last().is_some_and(|arg| arg == "launch"))
                .count(),
            1
        );
    }
}

#[test]
fn prepared_worker_needs_its_build_checkout_for_launch_and_replacement() {
    let fixture = Fixture::new();
    let mut request = fixture.request.clone();
    request.authorization = relay(&fixture, Some("build"), 3);
    fixture.edit(|value| value["refusal"] = "gate".into());
    let Recovery::Run(run) = wait(Job::start(request)).unwrap_err().recovery else {
        panic!("refused launch keeps its prepared step");
    };
    let admissions = run
        .root
        .join("runs")
        .join(&run.slug)
        .join("worker-authorization.jsonl");
    let before = fs::read(&admissions).unwrap();
    fixture.edit(|value| value["withhold_build_checkout"] = true.into());
    let reviewed = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    assert_eq!(reviewed.state, State::Prepared);

    let launch = wait(Job::act(
        relay(&fixture, Some("build"), 3),
        run.clone(),
        Action::Launch(reviewed.pin()),
    ));
    let replace = wait(Job::act(
        relay(&fixture, Some("build-2"), 3),
        run,
        Action::Next {
            pin: reviewed.pin(),
            config: allowance(3),
        },
    ));
    assert_eq!(
        (
            steps_named(&fixture, "prepare"),
            steps_named(&fixture, "launch")
        ),
        (vec![STEP.to_string()], vec![STEP.to_string()]),
        "only the original prepare and refused launch can reach SDLC"
    );
    assert_eq!(fs::read(admissions).unwrap(), before);
    for result in [launch, replace] {
        let refusal = result.unwrap_err();
        assert!(refusal.message.contains("checkout"), "{}", refusal.message);
    }
}

#[test]
fn explicit_launch_recovers_prepared_step_but_never_uncertain_or_changed_contract() {
    for refusal in ["gate", "uncertain"] {
        let fixture = Fixture::new();
        fixture.edit(|value| value["refusal"] = refusal.into());
        let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
        let Recovery::Run(run) = failure.recovery else {
            panic!("{failure:?}");
        };
        let observed = wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Refresh,
        ))
        .unwrap();
        fixture.edit(|value| {
            value.as_object_mut().unwrap().remove("refusal");
        });
        fixture.edit(|value| value["step"]["max_responses"] = 99.into());
        assert!(
            wait(Job::act(
                Gate::new(false, Ok(None)),
                run.clone(),
                Action::Launch(observed.pin())
            ))
            .unwrap_err()
            .message
            .contains("changed")
        );
        fixture.edit(|value| value["step"]["max_responses"] = 3.into());
        let result = wait(Job::act(
            Gate::new(false, Ok(None)),
            run,
            Action::Launch(observed.pin()),
        ));
        if refusal == "gate" {
            assert_eq!(
                result.unwrap().state,
                State::Active {
                    turn: Turn::Running
                }
            );
        } else {
            assert!(result.unwrap_err().message.contains("prepared"));
            assert_eq!(
                fixture
                    .commands()
                    .iter()
                    .filter(|args| args.last().is_some_and(|arg| arg == "launch"))
                    .count(),
                1
            );
        }
    }
}

#[test]
fn run_ids_preserve_canonical_uuid_v4_contract() {
    let fixture = Fixture::new();
    for id in [
        "01234567-89ab-4cde-8fab-0123456789ab",
        "01234567-89ab-4cde-9fab-0123456789ab",
        "01234567-89ab-4cde-afab-0123456789ab",
        "01234567-89ab-4cde-bfab-0123456789ab",
    ] {
        fixture.edit(|value| value["id"] = id.into());
        let run = Run {
            root: fixture.root.clone(),
            slug: "test".into(),
            id: id.into(),
        };
        let snapshot = wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Refresh,
        ))
        .unwrap();
        assert_eq!(snapshot.run, run);
        assert_eq!(snapshot.state, State::NotStarted);
    }
    for id in [
        "",
        "01234567-89AB-4CDE-8FAB-0123456789AB",
        "01234567-89ab-1cde-8fab-0123456789ab",
        "01234567-89ab-7cde-8fab-0123456789ab",
        "01234567-89ab-4cde-7fab-0123456789ab",
        "01234567-89ab-4cde-cfab-0123456789ab",
        "01234567-89ab-4cde-8fab-0123456789a",
        "01234567-89ab-4cde-8fab-0123456789abc",
        "0123456789ab4cde8fab0123456789ab",
        "0123456-789ab-4cde-8fab-0123456789ab",
        "01234567_89ab-4cde-8fab-0123456789ab",
        "01234567-89ab-4cde-8fab-0123456789ag",
        "01234567-89ab-4cde-8fab-0123456789ab\n",
        "01234567-89ab-4cde-8fab-0123456789é",
    ] {
        fixture.edit(|value| value["id"] = id.into());
        let failure = wait(Job::act(
            Gate::new(false, Ok(None)),
            Run {
                root: fixture.root.clone(),
                slug: "test".into(),
                id: id.into(),
            },
            Action::Refresh,
        ))
        .unwrap_err();
        assert_eq!(failure.message, "The run has no stable identity.", "{id:?}");
    }
    assert_eq!(fixture.commands().len(), 22);
    assert!(
        fixture
            .commands()
            .iter()
            .all(|args| args == &["status", "test", "--json"])
    );
}

#[test]
fn current_run_identity_is_required_before_resume_or_verify() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let run = initial.run.clone();
    fixture.edit(|value| value["id"] = "22222222-2222-4222-8222-222222222222".into());
    let before = fixture.commands().len();
    for action in [Action::Resume(initial.pin()), Action::Verify, Action::Stop] {
        assert!(
            wait(Job::act(Gate::new(false, Ok(None)), run.clone(), action))
                .unwrap_err()
                .message
                .contains("changed")
        );
    }
    assert!(
        fixture.commands()[before..]
            .iter()
            .all(|args| args[0] == "status")
    );
}

#[test]
fn resume_uses_recorded_contract_and_preserves_cumulative_cap() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let run = initial.run.clone();
    fixture.edit(|value| value["turn"] = "ended".into());
    for _ in 0..2 {
        let snapshot = wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Resume(initial.pin()),
        ))
        .unwrap();
        assert_eq!(snapshot.model, "test/exact:low");
        assert_eq!(snapshot.responses, 3);
    }
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run,
            Action::Resume(initial.pin())
        ))
        .unwrap_err()
        .message
        .contains("cap")
    );
    for args in fixture
        .commands()
        .iter()
        .filter(|args| args.last().is_some_and(|arg| arg == "resume"))
    {
        assert_eq!(
            args,
            &vec![
                "step".to_owned(),
                "test".into(),
                "build".into(),
                "resume".into()
            ]
        );
    }
}

#[test]
fn running_turn_and_changed_disclosed_contract_cannot_resume() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            initial.run.clone(),
            Action::Resume(initial.pin())
        ))
        .unwrap_err()
        .message
        .contains("ended turn")
    );
    fixture.edit(|value| value["turn"] = "ended".into());
    let fields = [
        ("model", json!("test/other:low")),
        ("max_responses", json!(99)),
        ("session", json!("TEST-substituted-session")),
        ("report", json!("/TEST/other-report.md")),
        ("launcher_sha256", json!("b".repeat(64))),
    ];
    for (field, replacement) in fields {
        let original = serde_json::from_slice::<Value>(&fs::read(&fixture.state).unwrap()).unwrap()
            ["step"][field]
            .clone();
        fixture.edit(|value| value["step"][field] = replacement);
        assert!(
            wait(Job::act(
                Gate::new(false, Ok(None)),
                initial.run.clone(),
                Action::Resume(initial.pin())
            ))
            .unwrap_err()
            .message
            .contains("changed")
        );
        fixture.edit(|value| value["step"][field] = original);
    }
    assert!(
        !fixture
            .commands()
            .iter()
            .any(|args| args.last().is_some_and(|arg| arg == "resume"))
    );
}

#[test]
fn explicit_refresh_follows_only_the_same_run_to_its_reported_build_checkout() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let source = Run {
        root: fixture.root.clone(),
        ..initial.run.clone()
    };
    let refreshed = wait(Job::act(
        Gate::new(false, Ok(None)),
        source.clone(),
        Action::Refresh,
    ))
    .unwrap();
    assert_eq!(refreshed.run, initial.run);
    assert!(
        wait(Job::act(Gate::new(false, Ok(None)), source, Action::Verify))
            .unwrap_err()
            .message
            .contains("changed")
    );
}

#[test]
fn finish_requires_current_passing_checks_and_a_finished_report() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let run = initial.run.clone();
    fixture.edit(|value| value["turn"] = "ended".into());
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Finish
        ))
        .unwrap_err()
        .message
        .contains("Verify first")
    );
    let verified = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Verify,
    ))
    .unwrap();
    assert!(verified.verification.is(sdlc::Verification::Current));
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Finish
        ))
        .unwrap_err()
        .message
        .contains("report")
    );
    fs::write(
        run.root.join("runs/test/worker-report.md"),
        "TEST real fixture report",
    )
    .unwrap();
    for (state, passed) in [("current", false), ("stale", true)] {
        fixture.edit(|value| {
            value["verification"] = state.into();
            value["passed"] = passed.into();
        });
        assert!(
            wait(Job::act(
                Gate::new(false, Ok(None)),
                run.clone(),
                Action::Finish
            ))
            .unwrap_err()
            .message
            .contains("Verify first")
        );
    }
    fixture.edit(|value| {
        value["verification"] = "current".into();
        value["passed"] = true.into();
    });
    let done = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Finish,
    ))
    .unwrap();
    assert_eq!(done.state, State::Completed);
    assert!(done.verification.is(sdlc::Verification::Current));
}

#[test]
fn failed_verification_keeps_ended_worker_available_for_same_session_repair() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let run = initial.run.clone();
    fs::write(
        run.root.join("runs/test/worker-report.md"),
        "TEST finished report",
    )
    .unwrap();
    fixture.edit(|value| {
        value["turn"] = "ended".into();
        value["fail_verify"] = true.into();
    });
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Verify
        ))
        .unwrap_err()
        .message
        .contains("verification failed")
    );
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Finish
        ))
        .unwrap_err()
        .message
        .contains("Verify first")
    );
    let observed = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    assert_eq!(observed.state, State::Active { turn: Turn::Ended });
    assert!(observed.verification.is(sdlc::Verification::Failed));
    assert_eq!(observed.pin(), initial.pin());
    let resumed = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Resume(observed.pin()),
    ))
    .unwrap();
    assert_eq!(resumed.model, initial.model);
    assert_eq!(resumed.responses, initial.responses);
    assert!(
        !fixture
            .commands()
            .iter()
            .any(|args| args.last().is_some_and(|arg| arg == "complete"))
    );
    fixture.edit(|value| {
        value["fail_verify"] = false.into();
    });
    wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Verify,
    ))
    .unwrap();
    assert_eq!(
        wait(Job::act(Gate::new(false, Ok(None)), run, Action::Finish))
            .unwrap()
            .state,
        State::Completed
    );
}

#[test]
fn a_readable_legacy_tink_without_an_identity_can_be_stopped_but_cannot_resume() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|state| state["turn"] = "ended".into());
    // The old ledger accepts this session ID. Its matching receipt still verifies the bytes.
    for name in ["ledger.json", "seed-confirmation.json"] {
        let file = fixture.request.target.session.join(name);
        let mut document: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        document["session_id"] = "TEST legacy\nid".into();
        fs::write(file, document.to_string()).unwrap();
    }
    let value = current(&run).unwrap();
    assert_eq!(
        runs::goal(&value),
        runs::Goal::Matched("TEST exact goal  \nline two".into())
    );
    let gate = Gate::new(false, Ok(None));
    let reviewed = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    let error = wait(Job::act(
        gate.clone(),
        run.clone(),
        Action::Resume(reviewed.pin()),
    ))
    .unwrap_err();
    assert!(error.message.contains("no verified identity"), "{error:?}");
    assert!(steps_named(&fixture, "resume").is_empty());
    assert_eq!(
        wait(Job::act(gate, run, Action::Stop)).unwrap().state,
        State::Stopped { cap: false }
    );
}

#[test]
fn stopped_turn_is_never_completed_and_changed_seed_does_not_block_stop() {
    let fixture = Fixture::new();
    let initial = fixture.start();
    let run = initial.run.clone();
    fs::write(
        ready::path(&fixture.request.target.session),
        "TEST replaced seed",
    )
    .unwrap();
    assert!(
        wait(Job::act(
            Gate::new(false, Ok(None)),
            run.clone(),
            Action::Resume(initial.pin())
        ))
        .is_err()
    );
    let snapshot = wait(Job::act(Gate::new(false, Ok(None)), run, Action::Stop)).unwrap();
    assert_eq!(snapshot.state, State::Stopped { cap: false });
    assert!(!snapshot.verification.is(sdlc::Verification::Current));
}

#[test]
fn stop_records_cap_only_for_a_bound_log_with_the_marker_after_the_cap() {
    for (marker, answers, cap) in [(true, 3, true), (true, 2, false), (false, 3, false)] {
        let fixture = Fixture::new();
        let run = fixture.start().run;
        let steps = run.root.join("runs").join(&run.slug).join("steps");
        fs::create_dir_all(&steps).unwrap();
        fs::write(
            steps.join("build.json"),
            json!({"schema": 1, "run_id": run.id, "checkout": run.root,
                   "session": "TEST-exact-session", "max_responses": 3})
            .to_string(),
        )
        .unwrap();
        let sessions = run.root.join("TEST-pi-sessions");
        fs::create_dir_all(&sessions).unwrap();
        let mut transcript = format!(
            "{}\n",
            json!({"type": "session", "version": 3, "id": "TEST-exact-session", "cwd": run.root})
        );
        for _ in 0..answers {
            transcript.push_str(&format!(
                "{}\n",
                json!({"type": "message", "timestamp": "1970-01-01T00:02:00Z",
                       "message": {"role": "assistant"}})
            ));
        }
        fs::write(sessions.join("TEST-exact-session.jsonl"), transcript).unwrap();
        fs::write(steps.join("build.session-dir"), sessions.to_str().unwrap()).unwrap();
        let mut log =
            "Warning: No project session found with id 'TEST-exact-session'.\n".to_owned();
        if marker {
            log.push_str("pi-launcher: response cap 3 reached; stopped process group 1.\n");
        }
        fs::write(steps.join("build.launch-100.pi.log"), log).unwrap();
        let root = run.root.clone();
        let snapshot = wait(Job::act(Gate::new(false, Ok(None)), run, Action::Stop)).unwrap();
        assert_eq!(snapshot.state, State::Stopped { cap }, "{marker} {answers}");
        if cap {
            let advice = cap_advice(&root, 3, &AtomicBool::new(false));
            assert!(
                advice.contains("no edit/write through response 3"),
                "{advice}"
            );
        }
    }
}

#[test]
fn drop_waits_for_admission_receipt_without_killing_or_retrying_it() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["slow_launch"] = true.into());
    let job = Job::start(fixture.request.clone());
    drop(job);
    let value: Value = serde_json::from_slice(&fs::read(&fixture.state).unwrap()).unwrap();
    assert_eq!(value["step"]["state"], "active");
    assert_eq!(value["calls"], 1);
}

fn allowance(responses: usize) -> Config {
    Config {
        verify_worker_commit: false,
        model: "test/exact:low".into(),
        responses,
    }
}

fn steps_named(fixture: &Fixture, verb: &str) -> Vec<String> {
    fixture
        .commands()
        .into_iter()
        .filter(|c| c[0] == "step" && c[3] == verb)
        .map(|c| c[2].clone())
        .collect()
}

#[test]
fn missing_git_identity_refuses_start_before_anything_is_created() {
    let fixture = Fixture::new();
    git_test(&fixture.root, &["config", "user.name", ""]);
    let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
    assert!(failure.message.contains("user.name"), "{}", failure.message);
    assert!(matches!(failure.recovery, Recovery::Retry));
    assert!(
        !fixture.commands().iter().any(|c| c[0] != "status"),
        "{:?}",
        fixture.commands()
    );
}

#[test]
fn start_refused_after_run_creation_continues_with_a_new_step() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["fail_stage3"] = 1.into());
    let failure = wait(Job::start(fixture.request.clone())).unwrap_err();
    let Recovery::Run(run) = failure.recovery else {
        panic!("{failure:?}");
    };
    let gate = Gate::new(false, Ok(None));
    let read = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    assert_eq!(
        (read.state, read.next_step.as_str()),
        (State::NotStarted, "build")
    );
    let next = wait(Job::act(
        gate,
        run.clone(),
        Action::Next {
            pin: read.pin(),
            config: allowance(4),
        },
    ))
    .unwrap();
    assert_eq!(
        next.state,
        State::Active {
            turn: Turn::Running
        }
    );
    assert_eq!((next.step.as_str(), next.responses), ("build", 4));
    assert_ne!(
        next.run.root, run.root,
        "stage 3 opened the separate build checkout"
    );
    let stages = fixture
        .commands()
        .iter()
        .filter(|c| c[0] == "stage" && c[2] == "3")
        .count();
    assert_eq!(stages, 2);
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
    assert_eq!(steps_named(&fixture, "launch"), ["build"]);
}

#[test]
fn a_standing_grant_refuses_a_stale_tink_before_creating_the_build_checkout() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["fail_stage3"] = 1.into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("the intake run was not created")
    };
    let gate = Gate::new(
        true,
        Ok(Some(
            serde_json::from_value(json!({
                "words": "TEST start small two-way work", "granted": "2026-11-19",
                "class": {"door":"two_way", "door_reason":"TEST reversible", "blast_radius":"small",
                          "blast_radius_reason":"TEST fixture"},
                "model": "test/exact:low", "responses": 3
            }))
            .unwrap(),
        )),
    );
    let review = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    crate::seed_me::ledger::end(
        &fixture.request.target.session,
        "completed",
        "TEST completed after review",
        "2026-11-27T00:00:00+00:00",
    )
    .unwrap();
    let before = fixture.commands().len();
    let reason = wait(Job::act(
        gate,
        run,
        Action::Next {
            pin: review.pin(),
            config: allowance(3),
        },
    ))
    .unwrap_err();
    assert!(reason.message.contains("changed"), "{reason:?}");
    assert!(
        fixture.commands()[before..]
            .iter()
            .all(|args| args[0] == "status")
    );
}

/// A new step after `done`: it gets its own name, report and cap, and later actions address it.
fn assert_new_step(fixture: &Fixture, done: Snapshot) {
    let gate = Gate::new(false, Ok(None));
    assert!(done.state.needs_new_step(), "{:?}", done.state);
    assert_eq!(done.next_step, "build-2");
    let next = wait(Job::act(
        gate.clone(),
        done.run.clone(),
        Action::Next {
            pin: done.pin(),
            config: allowance(5),
        },
    ))
    .unwrap();
    assert_eq!((next.step.as_str(), next.responses), ("build-2", 5));
    assert_eq!(
        next.state,
        State::Active {
            turn: Turn::Running
        }
    );
    let prepare = fixture
        .commands()
        .into_iter()
        .find(|c| c[0] == "step" && c[2] == "build-2" && c[3] == "prepare")
        .unwrap();
    assert!(
        prepare
            .iter()
            .any(|a| a.ends_with("runs/test/worker-report-2.md"))
    );
    assert!(prepare.windows(2).any(|w| w == ["--max-responses", "5"]));
    wait(Job::act(gate, next.run, Action::Stop)).unwrap();
    assert_eq!(steps_named(fixture, "complete").last().unwrap(), "build-2");
}

#[test]
fn a_running_step_refuses_a_new_step() {
    let fixture = Fixture::new();
    let running = fixture.start();
    let refused = wait(Job::act(
        Gate::new(false, Ok(None)),
        running.run.clone(),
        Action::Next {
            pin: running.pin(),
            config: allowance(5),
        },
    ))
    .unwrap_err();
    assert!(
        refused.message.contains("use its own keys"),
        "{}",
        refused.message
    );
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
}

#[test]
fn a_completed_step_continues_as_a_new_step_under_its_own_cap() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["step"]["state"] = "completed".into());
    let done = wait(Job::act(Gate::new(false, Ok(None)), run, Action::Refresh)).unwrap();
    assert_new_step(&fixture, done);
}

#[test]
fn a_stopped_step_continues_as_a_new_step_under_its_own_cap() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    let done = wait(Job::act(Gate::new(false, Ok(None)), run, Action::Stop)).unwrap();
    assert_new_step(&fixture, done);
}

#[test]
fn uncertain_launch_continues_only_as_a_new_step() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["refusal"] = "uncertain".into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("uncertain launch keeps its run");
    };
    fixture.edit(|value| {
        value.as_object_mut().unwrap().remove("refusal");
    });
    let gate = Gate::new(false, Ok(None));
    let read = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    assert_eq!(read.state, State::Uncertain);
    let next = wait(Job::act(
        gate,
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(2),
        },
    ))
    .unwrap();
    assert_eq!(next.step, "build-2");
    assert_eq!(steps_named(&fixture, "launch"), ["build", "build-2"]);
}

#[test]
fn agent_new_step_needs_relayed_words_for_its_own_cap() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["step"]["state"] = "completed".into());
    let read = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    let refused = wait(Job::act(
        Gate::new(true, Ok(None)),
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(5),
        },
    ))
    .unwrap_err();
    assert!(
        refused.message.contains("--worker-authorization"),
        "{}",
        refused.message
    );
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
}

/// The screen once the read and any cap guidance have landed.
fn screen(panel: &mut Panel) -> Vec<String> {
    screen_rows(panel, 60)
}

fn screen_rows(panel: &mut Panel, height: u16) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        panel.poll();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, height)).unwrap();
        terminal
            .draw(|f| panel.render(f, f.area(), crate::Palette::new(true)))
            .unwrap();
        let rows: Vec<String> = terminal
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .trim_end()
                    .into()
            })
            .collect();
        if !panel.busy() && !rows.iter().any(|row| row.contains("Reading recent Pi")) {
            return rows;
        }
        assert!(Instant::now() < until, "worker read timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn worker_screen_names_the_new_step_and_its_cap_or_the_missing_allowance() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["step"]["state"] = "completed".into());
    let gate = Gate::new(false, Ok(None));
    let open = |allowance| {
        Panel::existing(
            run.root.clone(),
            run.slug.clone(),
            run.id.clone(),
            gate.clone(),
            allowance,
        )
    };
    let mut panel = open(Some(allowance(6)));
    let rows = screen(&mut panel).join("\n");
    assert!(rows.contains("n prepares step build-2"), "{rows}");
    assert!(rows.contains("a new cap of 6 responses"), "{rows}");
    // 2026-12-02 Mac dogfood: the screen sent a repair note to brief.md, which a seed-bound step never reads.
    let words = rows.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("if the last verify failed, why"), "{rows}");
    assert!(!words.contains("brief.md"), "{rows}");
    let press = |panel: &mut Panel, code| {
        panel.key(KeyEvent::new(code, KeyModifiers::NONE));
    };
    let mut without = open(None);
    let rows = screen(&mut without).join("\n");
    assert!(rows.contains("needs this launch's allowance"), "{rows}");
    let footer = rows.lines().last().unwrap();
    assert!(!footer.contains("n new"), "{footer}");
    press(&mut panel, KeyCode::End);
    let footer = screen(&mut panel).last().unwrap().clone();
    assert!(footer.starts_with("n new worker step"), "{footer}");
    press(&mut panel, KeyCode::Char('n'));
    let rows = screen(&mut panel).join("\n");
    assert!(rows.contains("step: build-2"), "{rows}");
    let prepare = fixture
        .commands()
        .into_iter()
        .find(|c| c[0] == "step" && c[2] == "build-2" && c[3] == "prepare")
        .unwrap();
    assert!(prepare.windows(2).any(|w| w == ["--max-responses", "6"]));
}

fn relay(fixture: &Fixture, step: Option<&str>, responses: usize) -> Gate {
    let mut words = json!({
        "words": "TEST operator words", "seed_sha256": fixture.request.target.sha256,
        "model": "test/exact:low", "responses": responses,
    });
    if let Some(step) = step {
        words["step"] = step.into();
    }
    Gate::new(true, Ok(Some(serde_json::from_value(words).unwrap())))
}

#[test]
fn one_relay_pays_for_one_step_and_a_new_step_needs_words_naming_it() {
    let fixture = Fixture::new();
    let mut request = fixture.request.clone();
    request.authorization = relay(&fixture, None, 3);
    let run = wait(Job::start(request)).unwrap().run;
    fixture.edit(|value| value["step"]["state"] = "completed".into());
    let read = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    let next = |gate| {
        Job::act(
            gate,
            run.clone(),
            Action::Next {
                pin: read.pin(),
                config: allowance(3),
            },
        )
    };
    let refused = wait(next(relay(&fixture, None, 3))).unwrap_err();
    assert!(
        refused.message.contains("pays for step build, not build-2"),
        "{}",
        refused.message
    );
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
    assert_eq!(
        wait(next(relay(&fixture, Some("build-2"), 3)))
            .unwrap()
            .step,
        "build-2"
    );
}

#[test]
fn an_agent_cannot_start_a_new_step_over_an_uncertain_launch() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["refusal"] = "uncertain".into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("uncertain launch keeps its run");
    };
    let read = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    let refused = wait(Job::act(
        relay(&fixture, Some("build-2"), 2),
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(2),
        },
    ))
    .unwrap_err();
    assert!(
        refused.message.contains("may still be running"),
        "{}",
        refused.message
    );
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
}

#[test]
fn an_unfinished_step_with_another_name_blocks_a_new_step() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| {
        value["step"]["state"] = "completed".into();
        value["more"] = json!({"fix": {"state": "active"}});
    });
    let read = wait(Job::act(
        Gate::new(false, Ok(None)),
        run.clone(),
        Action::Refresh,
    ))
    .unwrap();
    let refused = wait(Job::act(
        Gate::new(false, Ok(None)),
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(2),
        },
    ))
    .unwrap_err();
    assert!(
        refused.message.contains("Step fix is active"),
        "{}",
        refused.message
    );
    assert_eq!(steps_named(&fixture, "prepare"), ["build"]);
}

#[test]
fn a_prepared_step_that_never_launches_is_replaced_by_a_new_step() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["refusal"] = "gate".into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("refused launch keeps its run");
    };
    let gate = Gate::new(false, Ok(None));
    let read = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    assert_eq!(read.state, State::Prepared);
    fixture.edit(|value| {
        value.as_object_mut().unwrap().remove("refusal");
    });
    let next = wait(Job::act(
        gate.clone(),
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(2),
        },
    ))
    .unwrap();
    assert_eq!(
        (next.step.as_str(), next.state),
        (
            "build-2",
            State::Active {
                turn: Turn::Running
            }
        )
    );
    // The abandoned prepared step can never be completed, so it must not block the next one.
    let stopped = wait(Job::act(gate.clone(), next.run.clone(), Action::Stop)).unwrap();
    let third = wait(Job::act(
        gate,
        next.run,
        Action::Next {
            pin: stopped.pin(),
            config: allowance(2),
        },
    ))
    .unwrap();
    assert_eq!(third.step, "build-3");
}

#[test]
fn a_completed_step_with_current_checks_points_to_taste_first() {
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| {
        value["step"]["state"] = "completed".into();
        value["verification"] = "current".into();
    });
    let mut panel = Panel::existing(
        run.root,
        run.slug,
        run.id,
        Gate::new(false, Ok(None)),
        Some(allowance(2)),
    );
    let rows = screen(&mut panel).join("\n");
    assert!(
        rows.contains("Next: t opens Taste. Press n only for a Taste finding."),
        "{rows}"
    );
}

#[test]
fn uncommitted_source_refuses_the_new_step_before_stage_three() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["fail_stage3"] = 1.into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("refused stage 3 keeps its run");
    };
    fs::write(fixture.root.join("context.txt"), "TEST uncommitted fix").unwrap();
    let gate = Gate::new(false, Ok(None));
    let read = wait(Job::act(gate.clone(), run.clone(), Action::Refresh)).unwrap();
    let refused = wait(Job::act(
        gate,
        run,
        Action::Next {
            pin: read.pin(),
            config: allowance(2),
        },
    ))
    .unwrap_err();
    assert!(
        refused.message.contains("Commit source changes first"),
        "{}",
        refused.message
    );
    let stages = fixture
        .commands()
        .iter()
        .filter(|c| c[0] == "stage" && c[2] == "3")
        .count();
    assert_eq!(stages, 1);
}

#[test]
fn a_prepared_step_offers_n_only_after_its_launch_is_refused() {
    let fixture = Fixture::new();
    fixture.edit(|value| value["refusal"] = "gate".into());
    let Recovery::Run(run) = wait(Job::start(fixture.request.clone()))
        .unwrap_err()
        .recovery
    else {
        panic!("refused launch keeps its run");
    };
    let mut panel = Panel::existing(
        run.root,
        run.slug,
        run.id,
        Gate::new(false, Ok(None)),
        Some(allowance(2)),
    );
    let press = |panel: &mut Panel, code| {
        panel.key(KeyEvent::new(code, KeyModifiers::NONE));
    };
    screen(&mut panel);
    press(&mut panel, KeyCode::End);
    let footer = screen(&mut panel).last().unwrap().clone();
    assert!(
        footer.starts_with("l launch prepared") && !footer.contains("n new"),
        "{footer}"
    );
    press(&mut panel, KeyCode::Char('l'));
    screen(&mut panel);
    press(&mut panel, KeyCode::Char('r'));
    screen(&mut panel);
    press(&mut panel, KeyCode::End);
    let rows = screen(&mut panel);
    assert!(
        rows.join("\n").contains("SDLC refused to launch this step"),
        "{rows:#?}"
    );
    assert!(
        rows.last().unwrap().contains("n new worker step"),
        "{rows:#?}"
    );
}

const SCRIPT: &str = r#"import hashlib,json,pathlib,shutil,subprocess,sys,time
state=pathlib.Path(@STATE@)
data=json.loads(state.read_text())
args=sys.argv[1:]
with pathlib.Path(data['log']).open('a') as log: log.write(json.dumps(args)+'\n')
root=pathlib.Path.cwd().resolve()
def save(): state.write_text(json.dumps(data))
def restore():
 if 'step_saved' in data:
  cur=data.pop('cur'); data['more'][cur]=data['step']; data['step']=data.pop('step_saved')
def fail(text):
 restore();print(text,file=sys.stderr);save();sys.exit(1)
def view():
 run={'slug':data.get('slug','test'),'run_id':data['id'],'seed_contract':data.get('seed'),'steps':[],
      'verification_status':data['verification'],
      'verification':{'passed':data.get('passed',data['verification']=='current')},'next_action':'TEST next action',
      'actions':{'verify':{'allowed':True,'reason':'','timeout_seconds':5}}}
 if data.get('built') and root==pathlib.Path(data['source']): run['checkout']=data['build']
 run['build_checkout']={'run_id':data['id'],'path':data['build']} if data.get('built') and not data.get('withhold_build_checkout') else None
 records=({'build':data['step']} if data.get('step') else {})|data.get('more',{})
 for name,record in sorted(records.items()):
  step={'name':name,'state':record['state']}
  if step['state']=='active': step['turn']=data['turn']
  if step['state']=='active' and data.get('cap_reached'): step['response_cap_reached']=True
  if step['state']=='active' and data.get('worker_gone'): step['worker_gone']=True
  if step['state']=='stopped': step['stopped_by']=record['stopped_by']
  run['steps'].append(step)
 return run
if args[0]=='status':
 out={'protocol':'tink-sdlc','api_version':1}
 out.update({'runs':[view()] if data['exists'] else []} if args==['status','--json'] else {'run':view()})
 print(json.dumps(out));sys.exit()
if args[0]=='new':
 if data['exists']:fail('TEST duplicate run')
 data['slug']=args[1];data['exists']=True;(root/'runs'/args[1]).mkdir(parents=True)
elif args[0]=='stage' and args[2]=='1':
 seed=pathlib.Path(args[args.index('--seed-contract')+1]);content=seed.read_bytes()
 data['seed']={'path':'runs/test/seed-contract.md','source':str(seed),'sha256':hashlib.sha256(content).hexdigest()}
 if data.get('change_seed'): seed.write_text('TEST changed source')
 if data.get('generated_rules'): (root/'AGENTS.md').write_text('TEST generated stage rules\n')
 if data.get('advance_head'):
  subprocess.run(['git','-c','user.name=TEST Worker','-c','user.email=test@localhost','-c','commit.gpgsign=false',
                  '-c','core.hooksPath=/dev/null','commit','--allow-empty','-qm','TEST concurrent commit'],check=True)
elif args[0]=='stage' and args[2]=='3':
 if data.get('fail_stage3'): data['fail_stage3']-=1; fail('TEST stage 3 refused: no committer identity')
 build=pathlib.Path(data['build'])
 if 'retry_stage' in data:
  # SDLC commits the run's evidence before forking its build. A project edit in that commit is outside the pin.
  git=['git','-c','user.name=TEST Worker','-c','user.email=test@localhost','-c','commit.gpgsign=false','-c','core.hooksPath=/dev/null']
  (root/'runs'/args[1]/'TEST-evidence').write_text('TEST only')
  if data['retry_stage']: (root/'TEST-other-source').write_text('TEST concurrent change')
  subprocess.run([*git,'add','-A'],check=True)
  subprocess.run([*git,'commit','-qm','TEST stage 3'],check=True)
  subprocess.run([*git,'worktree','add','-q','--detach',str(build),'HEAD'],check=True)
  # Stage 3 compiles its rules after checkout and can leave run evidence outside the commit.
  with (build/'AGENTS.md').open('a') as out: out.write('\n<!-- tink:rules begin -->\nTEST rules\n<!-- tink:rules end -->\n')
  (build/'runs'/args[1]/'TEST-stage-log').write_text('TEST runtime evidence')
  if data.get('edit_at') == 'checkout': (build/'context.txt').write_text('TEST post-checkout change')
 else:
  # Like SDLC, the build checkout is a Git worktree on the run's own branch.
  subprocess.run(['git','worktree','add','-q','-b',args[1],str(build),'HEAD'],check=True)
  (build/'runs/test').mkdir(parents=True,exist_ok=True)
 (build/'_system/scripts/pi-durable-launcher').write_text('TEST adapter')
 data['built']=True
elif args[0]=='step':
 op=args[3]
 if args[2]!='build':
  data['step_saved']=data.get('step'); data['cur']=args[2]; data['step']=data.setdefault('more',{}).get(args[2])
 if op=='prepare':
  if data.get('step'):fail('TEST step exists')
  if args[2]!='build': data['turn']='not-ended'; data['calls']=0
  if data.get('edit_at') == 'prepare': (root/'extra-context.txt').write_text('TEST file created after prepare')
  data['step']={'schema':1,'run_id':data['id'],'checkout':str(root),'state':'prepared',
   'model':args[args.index('--model')+1],'max_responses':int(args[args.index('--max-responses')+1]),
   'report':args[args.index('--report')+1],'launcher':args[args.index('--launcher')+1],
   'launcher_sha256':'a'*64,'session':None}
 elif op in ('launch','resume'):
  if data.get('refusal')=='gate':fail('TEST current gate refuses admission')
  if data.get('refusal')=='uncertain':data['step']['state']='uncertain';fail('TEST uncertain admission')
  if data['calls']>=data['step']['max_responses']:fail('TEST response cap reached')
  if data.get('slow_launch'):time.sleep(.15)
  data['step'].update(state='active',session='TEST-exact-session');data['calls']+=1
 elif op=='complete':
  if '--stopped-by' in args:
   data['step'].update(state='stopped',stopped_by=args[-1])
  elif data['turn']!='ended' or not pathlib.Path(data['step']['report']).is_file():fail('TEST missing finished report')
  else:data['step']['state']='completed'
 elif op!='show':fail('TEST unknown step operation')
 print(json.dumps(data['step']))
 restore()
elif args[0]=='verify':
 if data.get('fail_verify'):data['verification']='failed';fail('TEST verification failed')
 data['verification']='current'
else:fail('TEST unexpected command')
save()
"#;

#[test]
fn f2_waits_until_the_cap_guidance_it_discloses_is_shown() {
    // Untangle 18c: the guidance is read here, off the terminal thread, not in Approve's reader.
    let dir = tempfile::tempdir().unwrap();
    let seed = ready::ReadySeed {
        gray: vec![],
        run_name: None,
        target: Some(ready::SeedTarget {
            session: PathBuf::from("/TEST/session"),
            session_id: "TEST".into(),
            retry: None,
            version: 1,
            sha256: "TEST-sha".into(),
        }),
        goal: "TEST goal".into(),
        revision: "r1".into(),
        acceptance: String::new(),
        commands: None,
        retry_started: Ok(false),
        confirmation_note: None,
    };
    let mut panel = Panel::review(
        Review {
            seed,
            root: dir.path().into(),
        },
        Err("TEST no records".into()),
        Some(Config {
            verify_worker_commit: false,
            model: "test/model:off".into(),
            responses: 3,
        }),
        Gate::new(false, Ok(None)),
    );
    let shown = |panel: &mut Panel| {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();
        terminal
            .draw(|f| panel.render(f, f.area(), crate::Palette::new(true)))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        text
    };
    let reading = shown(&mut panel);
    assert!(
        reading.contains("Reading recent Pi launch logs…"),
        "{reading}"
    );
    assert!(
        !reading.contains("F2 start worker") && !reading.contains("End to start"),
        "{reading}"
    );
    let until = Instant::now() + Duration::from_secs(10);
    let landed = loop {
        panel.poll();
        let text = shown(&mut panel);
        if text.contains("Suggested minimum unknown") {
            break text;
        }
        assert!(Instant::now() < until, "guidance never landed:\n{text}");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(landed.contains("F2 start worker"), "{landed}");
    assert!(!panel.busy(), "showing guidance started nothing");
}

#[test]
fn worker_screen_names_the_response_cap_and_offers_only_stop_read_and_verify() {
    // Sweep 1 fix 2: SDLC reports the cap on an active step whose turn has not ended.
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["cap_reached"] = true.into());
    let mut panel = Panel::existing(run.root, run.slug, run.id, Gate::new(false, Ok(None)), None);
    let until = Instant::now() + Duration::from_secs(15);
    while panel.busy() {
        assert!(Instant::now() < until, "worker read timed out");
        thread::sleep(Duration::from_millis(5));
        panel.poll();
    }
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();
    terminal
        .draw(|f| panel.render(f, f.area(), crate::Palette::new(true)))
        .unwrap();
    let rows: Vec<String> = terminal
        .backend()
        .buffer()
        .content
        .chunks(100)
        .map(|row| {
            row.iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .trim_end()
                .into()
        })
        .collect();
    assert!(
        rows.iter()
            .any(|row| row == "Worker: reached its response cap"),
        "{rows:#?}"
    );
    assert_eq!(
        rows.last().unwrap(),
        "r read  v verify  s stop  t taste  ? help  esc back"
    );
}

#[test]
fn worker_screen_reads_a_step_whose_process_is_gone_as_not_running_and_names_s() {
    // tinkery#1013: build-2 at 21 of 20 had no Pi process but read "running" until s.
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["worker_gone"] = true.into());
    let mut panel = Panel::existing(run.root, run.slug, run.id, Gate::new(false, Ok(None)), None);
    let rows = screen(&mut panel);
    assert!(
        rows.iter()
            .any(|row| row == "Worker: not running; its turn did not end"),
        "{rows:#?}"
    );
    assert!(
        !rows.iter().any(|row| row == "Worker: running"),
        "{rows:#?}"
    );
    let text = rows.join(" ");
    assert!(
        text.contains("Next: u resumes the saved session within its remaining cap."),
        "{rows:#?}"
    );
    assert!(!text.contains("f records"), "{rows:#?}");
    let footer = rows.last().unwrap();
    assert!(
        footer.starts_with("u resume") && footer.contains("s stop") && !footer.contains("f finish"),
        "{rows:#?}"
    );
}

#[test]
fn a_gone_worker_resumes_its_same_session_but_a_live_or_capped_one_does_not() {
    // The Pi Durable crash test: an unended turn whose process exited continues its session.
    let fixture = Fixture::new();
    let initial = fixture.start();
    let pin = initial.pin();
    let resume = |fixture: &Fixture| {
        let before = fixture.commands().len();
        let result = wait(Job::act(
            Gate::new(false, Ok(None)),
            initial.run.clone(),
            Action::Resume(pin.clone()),
        ));
        let resumed = fixture.commands()[before..]
            .iter()
            .filter(|args| args.last().is_some_and(|arg| arg == "resume"))
            .count();
        (result, resumed)
    };
    let (live, resumed) = resume(&fixture);
    assert!(live.unwrap_err().message.contains("gone worker"));
    assert_eq!(resumed, 0, "a live worker was resumed");
    fixture.edit(|value| {
        value["worker_gone"] = true.into();
        value["cap_reached"] = true.into();
    });
    let (capped, resumed) = resume(&fixture);
    assert!(capped.unwrap_err().message.contains("reached cap"));
    assert_eq!(resumed, 0, "an exhausted budget was resumed");
    fixture.edit(|value| value["cap_reached"] = false.into());
    let (gone, resumed) = resume(&fixture);
    let snapshot = gone.unwrap();
    assert_eq!(resumed, 1);
    assert_eq!(snapshot.pin(), pin, "resume changed the session or cap");
    assert_eq!(snapshot.responses, initial.responses);
}

#[test]
fn a_gated_key_before_its_disclosure_end_shows_that_end_and_only_a_second_press_acts() {
    // Dogfood batch 1: drivers pressed u, saw nothing, then needed End and u again.
    let fixture = Fixture::new();
    let run = fixture.start().run;
    fixture.edit(|value| value["worker_gone"] = true.into());
    let mut panel = Panel::existing(run.root, run.slug, run.id, Gate::new(false, Ok(None)), None);
    let resumes = |fixture: &Fixture| {
        fixture
            .commands()
            .iter()
            .filter(|args| args.last().is_some_and(|arg| arg == "resume"))
            .count()
    };
    let rows = screen_rows(&mut panel, 12);
    assert!(
        rows.last().unwrap().starts_with("End to resume"),
        "{rows:#?}"
    );
    panel.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
    let rows = screen_rows(&mut panel, 12);
    assert!(
        rows.join(" ").contains("Press u again to resume."),
        "{rows:#?}"
    );
    assert!(rows.last().unwrap().starts_with("u resume"), "{rows:#?}");
    assert_eq!(
        resumes(&fixture),
        0,
        "the first press resumed before the end was shown"
    );
    panel.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
    screen_rows(&mut panel, 12);
    assert_eq!(resumes(&fixture), 1);
}
