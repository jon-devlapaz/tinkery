//! Persistence fault outcomes and Python/Rust writer exclusion in TEST sessions.

use super::*;
use std::fs;

const STAMP: &str = "2026-10-19T00:00:00+00:00";

fn fixture() -> (tempfile::TempDir, Value, Value) {
    let root = tempfile::Builder::new()
        .prefix("TEST-ledger-storage-")
        .tempdir()
        .unwrap();
    let ledger = Value::parse(r#"{"schema_version":1,"session_id":"TEST-session","version":0,"revision":0,
        "created_at":"2026-10-19T00:00:00+00:00","updated_at":"2026-10-19T00:00:00+00:00",
        "status":"active","draft":{"goal":"","outcome":"","options":[]},"goal":null,
        "origin":null,"current_question":null,"frontier":[],"nodes":[],"assumed":[],"operator":"human"}"#).unwrap();
    atomic_write(root.path(), &ledger.pretty().unwrap()).unwrap();
    let mut state = super::super::editable(&ledger).unwrap();
    state["draft"].set("goal", "TEST changed".into());
    (root, ledger, state)
}

#[test]
fn reviews_check_the_displayed_version_under_the_writer_lock() {
    let (root, ledger, state) = fixture();
    let writer = Writer::acquire(root.path()).unwrap();
    assert_eq!(
        revalidate(
            root.path(),
            0,
            "TEST",
            "TEST reason",
            STAMP,
            Actor::OPERATOR
        )
        .unwrap_err()
        .to_string(),
        "session already has a writer"
    );
    drop(writer);
    publish(
        root.path(),
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap();
    let before = fs::read(root.path().join("ledger.json")).unwrap();
    assert_eq!(
        revalidate(
            root.path(),
            0,
            "TEST",
            "TEST reason",
            STAMP,
            Actor::OPERATOR
        )
        .unwrap_err()
        .to_string(),
        "stale publication version"
    );
    assert_eq!(fs::read(root.path().join("ledger.json")).unwrap(), before);
}

#[test]
fn one_writer_blocks_another_and_releases_after_drop() {
    let (root, ledger, state) = fixture();
    let writer = Writer::acquire(root.path()).unwrap();
    assert_eq!(
        publish(
            root.path(),
            &state,
            &ledger["version"],
            &"TEST update".into(),
            None,
            STAMP
        )
        .unwrap_err()
        .to_string(),
        "session already has a writer"
    );
    assert_eq!(load(root.path()).unwrap(), ledger);
    drop(writer);
    publish(
        root.path(),
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap();
    drop(Writer::acquire(root.path()).unwrap());
}

#[test]
fn draft_saves_share_the_lock_and_refuse_stale_or_replaced_inputs_before_writes() {
    let (root, _, _) = fixture();
    let records = Value::parse(r#"[{"statement":"TEST","kind":"judge","source":"TEST"}]"#).unwrap();
    let draft = "status: draft\nTEST unconfirmed draft\n";
    let writer = Writer::acquire(root.path()).unwrap();
    assert_eq!(
        save_draft(root.path(), 0, None, &records, draft).unwrap_err(),
        "session already has a writer"
    );
    drop(writer);
    assert!(!root.path().join(super::files::CHECKS).exists());
    assert_eq!(
        save_draft(root.path(), 1, None, &records, draft).unwrap_err(),
        "stale publication version"
    );
    assert!(!root.path().join(super::files::CHECKS).exists());
    save_draft(root.path(), 0, None, &records, draft).unwrap();
    let checks = fs::read(root.path().join(super::files::CHECKS)).unwrap();
    assert!(
        save_draft(root.path(), 0, None, &records, draft)
            .unwrap_err()
            .contains("Tink Contract changed")
    );
    fs::write(
        root.path().join(crate::seed_me::files::SEED),
        "status: confirmed for intake\nTEST",
    )
    .unwrap();
    assert!(
        save_draft(
            root.path(),
            0,
            Some("status: confirmed for intake\nTEST"),
            &records,
            draft
        )
        .unwrap_err()
        .contains("never replace")
    );
    assert_eq!(
        fs::read(root.path().join(super::files::CHECKS)).unwrap(),
        checks
    );
}

#[test]
fn load_and_transition_refusals_release_the_writer() {
    let (root, ledger, state) = fixture();
    assert!(
        publish(
            root.path(),
            &state,
            &Value::Int(99),
            &"TEST update".into(),
            None,
            STAMP
        )
        .is_err()
    );
    drop(Writer::acquire(root.path()).unwrap());
    fs::write(root.path().join("ledger.json"), "TEST invalid JSON").unwrap();
    assert!(
        publish(
            root.path(),
            &state,
            &ledger["version"],
            &"TEST update".into(),
            None,
            STAMP
        )
        .is_err()
    );
    drop(Writer::acquire(root.path()).unwrap());
}

#[test]
fn failed_writes_report_not_saved_or_unknown_from_read_back() {
    let (root, ledger, state) = fixture();
    let result = transition(
        &ledger,
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap();
    let failed = commit(
        root.path(),
        &ledger,
        result.clone(),
        |_, _| Err(io::Error::from_raw_os_error(libc::EACCES)),
        load,
    )
    .unwrap_err();
    assert_eq!(failed.save_state, SaveState::NotSaved);
    assert_eq!(load(root.path()).unwrap(), ledger);
    for current in [
        Ok(ledger.clone()),
        Ok(state.clone()),
        Err("TEST unreadable".into()),
    ] {
        let unchanged = current.as_ref().is_ok_and(|v| *v == ledger);
        let failed = commit(
            root.path(),
            &ledger,
            result.clone(),
            |_, _| Err(io::Error::from_raw_os_error(libc::EACCES)),
            |_| current,
        )
        .unwrap_err();
        assert_eq!(
            failed.save_state,
            if unchanged {
                SaveState::NotSaved
            } else {
                SaveState::Unknown
            }
        );
        assert_eq!(
            failed.to_string(),
            format!(
                "could not save the ledger: {}",
                io::Error::from_raw_os_error(libc::EACCES)
            )
        );
    }
    // A rename can have succeeded before an error was reported; trust only the read-back.
    let saved = commit(
        root.path(),
        &ledger,
        result.clone(),
        |_, _| Err(io::Error::other("TEST after rename")),
        |_| Ok(result.clone()),
    )
    .unwrap();
    assert_eq!(saved, result);
}

#[test]
fn successful_write_with_unreadable_read_back_never_claims_saved() {
    let (root, ledger, state) = fixture();
    let result = transition(
        &ledger,
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap();
    let failed = commit(
        root.path(),
        &ledger,
        result,
        |directory, result| atomic_write(directory, &result.pretty().unwrap()),
        |_| Err("TEST unreadable after rename".into()),
    )
    .unwrap_err();
    assert_eq!(failed.save_state, SaveState::Unknown);
    assert_eq!(
        failed.to_string(),
        "could not save the ledger: TEST unreadable after rename"
    );
}

#[test]
fn serialization_refusal_precedes_io_without_a_save_failure_prefix() {
    let (root, _, state) = fixture();
    let path = root.path().join("ledger.json");
    let raw = fs::read_to_string(&path).unwrap().replace(
        "\"created_at\": \"2026-10-19T00:00:00+00:00\"",
        "\"created_at\": NaN",
    );
    fs::write(&path, &raw).unwrap();
    let failed = publish(
        root.path(),
        &state,
        &Value::Int(0),
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap_err();
    assert!(!failed.to_string().is_empty());
    assert!(
        !failed.to_string().starts_with("could not save the ledger:"),
        "{}",
        failed.to_string()
    );
    assert_eq!(failed.save_state, SaveState::NotSaved);
    assert_eq!(fs::read_to_string(path).unwrap(), raw);
    drop(Writer::acquire(root.path()).unwrap());
}

#[test]
fn atomic_replace_is_private_and_leaves_no_temporary_file_and_noop_keeps_bytes() {
    use std::os::unix::fs::PermissionsExt;
    let (root, ledger, state) = fixture();
    let path = root.path().join("ledger.json");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    publish(
        root.path(),
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    )
    .unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(
        !fs::read_dir(root.path()).unwrap().any(|p| p
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".tmp"))
    );
    let ledger = load(root.path()).unwrap();
    let bytes = fs::read(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    publish(
        root.path(),
        &state,
        &ledger["version"],
        &"".into(),
        None,
        STAMP,
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn an_answer_action_names_a_busy_writer_instead_of_folder_permissions() {
    let (root, _, _) = fixture();
    let _writer = Writer::acquire(root.path()).unwrap();
    let error = respond(
        root.path(),
        0,
        "TEST",
        &super::super::AnswerAction::Delegate,
        STAMP,
        Actor::OPERATOR,
    )
    .unwrap_err();
    assert_eq!(error.kind, PublishKind::Busy);
    assert_eq!(error.to_string(), "session already has a writer");
}

#[test]
fn a_finished_read_releases_its_lock_while_a_forked_child_still_shares_it() {
    let (root, ledger, state) = fixture();
    // The lock file exists, so the read below takes the shared lock.
    drop(Writer::acquire(root.path()).unwrap());
    let mut child = 0;
    read_consistent(root.path(), || {
        // Any thread that forks mid-read gives its child a copy of the read's lock descriptor.
        // SAFETY: the child only sleeps and exits, touching nothing the fork could have broken.
        child = unsafe { libc::fork() };
        if child == 0 {
            unsafe {
                libc::sleep(30);
                libc::_exit(0);
            }
        }
        Ok(())
    })
    .unwrap();
    assert!(child > 0, "fork failed");
    let saved = publish(
        root.path(),
        &state,
        &ledger["version"],
        &"TEST update".into(),
        None,
        STAMP,
    );
    // SAFETY: `child` is this test's own child process; it is killed and reaped exactly once.
    unsafe {
        libc::kill(child, libc::SIGKILL);
        libc::waitpid(child, std::ptr::null_mut(), 0);
    }
    saved.unwrap();
}
