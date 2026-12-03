//! Typed findings and review actions through the real session boundary, with no provider.

use super::*;
use std::fs;

fn fact(id: &str, kind: &str) -> Found {
    Found {
        id: id.into(),
        claim: json!({"type":kind,"scope":"TEST README"}),
        checked: "README.md:1".into(),
        observed: format!("TEST {kind}"),
        supported_by: None,
        contradicts: None,
    }
}

fn question(found: Vec<Found>, supported_by: Option<Value>) -> Ask {
    Ask {
        id: "choice".into(),
        label: "TEST choice".into(),
        question: "TEST choose?".into(),
        gate: "TEST gate".into(),
        found,
        resolves: None,
        supported_by,
        prerequisites: None,
        suggestion: None,
        assumed: vec![],
        choices: None,
    }
}

#[test]
fn typed_facts_ground_questions_and_inferences_without_settling_a_decision() {
    let root = tempfile::Builder::new()
        .prefix("TEST-typed-shape-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    fs::write(root.path().join("README.md"), "TEST local\n").unwrap();
    let observation = fact("read", "observation");
    let mut inference = fact("inferred", "inference");
    inference.claim["limits"] = "TEST not runtime proof".into();
    inference.supported_by = Some(json!(["read"]));
    let unknown = fact("gap", "unknown");
    let ask = question(
        vec![observation, inference, unknown],
        Some(json!(["read", "inferred"])),
    );
    ask_step(&session, &ask, root.path());
    let state = read(&session).unwrap().state;
    let all = nodes(&state);
    for node in &all[1..4] {
        assert_eq!(node["kind"], "fact");
        assert_eq!(node["authority"], "evidence");
        assert_eq!(node["evidence"].as_array().unwrap().len(), 1);
    }
    assert_eq!(all[2]["supported_by"], json!(["read"]));
    assert_eq!(all[4]["supported_by"], json!(["read", "inferred"]));
    assert_eq!(all[4]["status"], "unresolved");
    assert!(all[4].get("answer").is_none());
    let text = today(&receipts(&state, true));
    for expected in [
        "observation; scope:",
        "inference; scope:",
        "limits: TEST not runtime proof",
        "unknown; scope:",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn a_saved_finding_sent_again_unchanged_is_cited_not_refused() {
    // Round 24 dogfood: a step re-sent read-parse-6 word for word and the reply was refused.
    let root = tempfile::Builder::new()
        .prefix("TEST-resent-finding-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    fs::write(root.path().join("README.md"), "TEST local\n").unwrap();
    ask_step(
        &session,
        &question(vec![fact("read", "observation")], Some(json!(["read"]))),
        root.path(),
    );
    let mut again = question(vec![fact("read", "observation")], Some(json!(["read"])));
    again.id = "next".into();
    ask_step(&session, &again, root.path());
    let state = read(&session).unwrap().state;
    let reads: Vec<_> = nodes(&state)
        .into_iter()
        .filter(|n| n["id"] == "read")
        .collect();
    assert_eq!(reads.len(), 1, "the re-sent finding was saved twice");
    // An observation may restate its scope; that is still the saved finding.
    let mut restated = fact("read", "observation");
    restated.claim["scope"] = "TEST README, re-read".into();
    let mut again = question(vec![restated], Some(json!(["read"])));
    again.id = "fourth".into();
    ask_step(&session, &again, root.path());
    // Review of #1172: anything else new under a used id is never dropped. It is saved as an
    // unknown that keeps its words and the rule, and the rest of the reply stands.
    let mut changed = fact("read", "observation");
    changed.observed = "TEST a different reading".into();
    let mut limited = fact("read", "observation");
    limited.claim["limits"] = "TEST only the first line".into();
    let mut contradicting = fact("read", "observation");
    contradicting.contradicts = Some(json!("choice"));
    let mut saved_inference = fact("inferred", "inference");
    saved_inference.claim["limits"] = "TEST bounded".into();
    saved_inference.supported_by = Some(json!(["read"]));
    let mut seed = question(vec![saved_inference.clone()], Some(json!(["read"])));
    seed.id = "fifth".into();
    ask_step(&session, &seed, root.path());
    let mut rescoped = saved_inference;
    rescoped.claim["scope"] = "TEST wider".into();
    for (i, finding) in [changed, limited, contradicting, rescoped]
        .into_iter()
        .enumerate()
    {
        let (id, observed) = (finding.id.clone(), finding.observed.clone());
        let mut clash = question(vec![finding], Some(json!(["read"])));
        clash.id = format!("clash-{i}");
        ask_step(&session, &clash, root.path());
        let state = read(&session).unwrap().state;
        let kept = nodes(&state);
        let left = kept
            .iter()
            .rev()
            .find(|n| {
                n["id"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{id}-left-out"))
            })
            .expect("the clashing finding was dropped unseen");
        assert_eq!(left["claim"]["type"], "unknown");
        let answer = left["answer"].as_str().unwrap();
        assert!(
            answer.contains(&format!("duplicate node id {id}")),
            "{answer}"
        );
        assert!(answer.contains(&observed), "{answer}");
        assert!(
            kept.iter().any(|n| n["id"] == format!("clash-{i}")),
            "the question was not saved"
        );
    }
}

fn ask_step(session: &Path, question: &Ask, folder: &Path) {
    let version = read(session).unwrap().version();
    ask(session, version, question, folder).unwrap();
}

#[test]
fn a_refused_finding_becomes_an_unknown_and_other_ledger_rules_refuse_the_reply() {
    let root = tempfile::Builder::new()
        .prefix("TEST-fact-refusal-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    let mut unsupported = fact("inferred", "inference");
    unsupported.claim["limits"] = "TEST bounded".into();
    let mut no_limits = fact("inferred", "inference");
    no_limits.supported_by = Some(json!(["read"]));
    let mut bad_target = fact("read", "observation");
    bad_target.contradicts = Some(json!("missing"));
    let null_support: Found = serde_json::from_value(json!({"id":"read",
        "claim":{"type":"observation","scope":"TEST"},"checked":"README.md:1",
        "observed":"TEST read","supported_by":null}))
    .unwrap();
    let mut unknown_support = fact("inferred", "inference");
    unknown_support.claim["limits"] = "TEST bounded".into();
    unknown_support.supported_by = Some(json!(["gap"]));
    // A finding the ledger refuses by name is saved as an unknown with its words and the rule;
    // its valid siblings and the question stand.
    for (found, left, rule) in [
        (vec![null_support], "read", "invalid supported_by"),
        (
            vec![fact("gap", "unknown"), unknown_support],
            "inferred",
            // Round 24 dogfood: the refusal names the citing node and what it cites.
            "not a decision or an unknown: inferred cites gap, which is an unknown",
        ),
        (
            vec![fact("read", "observation"), unsupported],
            "inferred",
            "an inference must cite the observations",
        ),
        (
            vec![fact("read", "observation"), no_limits],
            "inferred",
            "an inference must state its limits",
        ),
    ] {
        let root = tempfile::Builder::new()
            .prefix("TEST-fact-left-out-")
            .tempdir()
            .unwrap();
        let session = publication_tests::session(root.path());
        let siblings: Vec<String> = found
            .iter()
            .filter(|f| f.id != left)
            .map(|f| f.id.clone())
            .collect();
        ask(&session, 1, &question(found, None), root.path()).unwrap();
        let state = read(&session).unwrap().state;
        let saved = nodes(&state);
        let unknown = saved
            .iter()
            .find(|n| n["id"] == format!("{left}-left-out"))
            .expect("the refused finding was dropped unseen");
        assert_eq!(unknown["claim"]["type"], "unknown");
        assert!(
            unknown["answer"].as_str().unwrap().contains(rule),
            "{unknown}"
        );
        assert!(
            !saved.iter().any(|n| n["id"] == left),
            "the refused finding was saved as evidence"
        );
        for id in siblings {
            assert!(
                saved.iter().any(|n| n["id"] == id.as_str()),
                "{id} was not saved"
            );
        }
    }
    // A rule that names no new finding still refuses the whole reply.
    for (question, reason) in [
        (
            question(vec![fact("gap", "unknown")], Some(json!(["gap"]))),
            "cites gap, which is an unknown",
        ),
        (
            question(vec![bad_target], None),
            "contradicts must name another node and is only allowed on a fact: read names missing",
        ),
        // Round 17 dogfood: the refusal names the id that is not in the ledger.
        (
            question(
                vec![fact("read", "observation")],
                Some(json!(["inference-read"])),
            ),
            "supported_by must name another node: inference-read is not another node's id",
        ),
    ] {
        let before = fs::read(session.join("ledger.json")).unwrap();
        let error = ask(&session, 1, &question, root.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
        assert_eq!(fs::read(session.join("ledger.json")).unwrap(), before);
        let checks = json!([{"statement":"TEST","kind":"judge","source":"TEST","how_to_judge":"TEST inspect"}]);
        if question.supported_by.is_none() {
            assert!(
                draft_seed(
                    &session,
                    1,
                    &ledger::fixtures::prose_reply(include_str!(
                        "../../../tests/fixtures/shape-seed-reply.txt"
                    )),
                    &checks,
                    Reported {
                        found: &question.found,
                        assumed: &[],
                        resolves: None
                    },
                    root.path()
                )
                .is_err()
            );
            assert_eq!(fs::read(session.join("ledger.json")).unwrap(), before);
            assert!(!session.join("seed-checks.json").exists());
            assert!(!session.join("seed-contract.md").exists());
        }
    }
    let mut state = read(&session).unwrap().state;
    facts(&mut state, &[fact("read", "observation")], root.path());
    state["nodes"][0]["contradicts"] = "read".into();
    let error = publish(&session, 1, "TEST invalid decision contradiction", &state)
        .unwrap_err()
        .to_string();
    assert!(error.contains("only allowed on a fact"), "{error}");
}

#[test]
fn contradicting_a_fact_flags_it_and_its_settled_support_dependents() {
    let root = tempfile::Builder::new()
        .prefix("TEST-review-chain-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    let mut inferred = fact("inferred", "inference");
    inferred.claim["limits"] = "TEST no runtime proof".into();
    inferred.supported_by = Some(json!(["read"]));
    ask_step(
        &session,
        &question(
            vec![fact("read", "observation"), inferred],
            Some(json!(["inferred"])),
        ),
        root.path(),
    );
    let version = read(&session).unwrap().version();
    let version = answer(
        &session,
        version,
        "choice",
        "TEST unchanged choice",
        Actor::OPERATOR,
    )
    .unwrap();
    let mut conflict = fact("conflict", "observation");
    conflict.contradicts = Some(json!("read"));
    ask(
        &session,
        version,
        &question(vec![conflict], None),
        root.path(),
    )
    .unwrap();
    for expected in ["read", "inferred", "choice"] {
        let saved = ledger::load(&session).unwrap();
        let flags = ledger::review_flags(&saved["nodes"]);
        assert!(flags.get(expected).is_some(), "{}", flags.pretty().unwrap());
        let shaping = super::super::shaping::read(&session).unwrap();
        assert!(
            matches!(shaping.stage, super::super::shaping::Shaped::Review { ref id, revisable, .. } if id == expected && revisable == (expected == "choice"))
        );
        keep(
            &session,
            read(&session).unwrap().version(),
            expected,
            "TEST checked the conflict",
            Actor::OPERATOR,
        )
        .unwrap();
    }
    assert!(
        matches!(super::super::shaping::read( &session).unwrap().stage,
        super::super::shaping::Shaped::Question { ref id, .. } if id == "choice-2")
    );
}

#[test]
fn a_contradicted_session_cannot_confirm_until_the_operator_keeps_it_with_a_reason() {
    let root = tempfile::Builder::new()
        .prefix("TEST-contradicted-confirm-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    let mut conflict = fact("conflict", "observation");
    conflict.contradicts = Some(json!("goal"));
    let checks =
        json!([{"statement":"TEST","kind":"judge","source":"TEST","how_to_judge":"TEST inspect"}]);
    let revision = draft_seed(
        &session,
        1,
        &ledger::fixtures::prose_reply(include_str!(
            "../../../tests/fixtures/shape-seed-reply.txt"
        )),
        &checks,
        Reported {
            found: &[conflict],
            assumed: &[],
            resolves: None,
        },
        root.path(),
    )
    .unwrap();
    let before = fs::read(session.join("ledger.json")).unwrap();
    let error = confirm_seed(
        &session,
        crate::shape::answering::read(&session).unwrap().version(),
        &revision,
        &std::fs::read_to_string(session.join("seed-contract.md")).unwrap(),
        "TEST confirm",
        Actor::OPERATOR,
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("nodes flagged for review remain: goal"),
        "{error}"
    );
    assert!(!session.join("seed-confirmation.json").exists());
    assert_eq!(fs::read(session.join("ledger.json")).unwrap(), before);
    let version = read(&session).unwrap().version();
    assert!(keep(&session, version, "goal", " ", Actor::OPERATOR).is_err());
    assert!(
        keep(
            &session,
            version - 1,
            "goal",
            "TEST reason",
            Actor::OPERATOR
        )
        .is_err()
    );
    assert_eq!(fs::read(session.join("ledger.json")).unwrap(), before);
    keep(
        &session,
        version,
        "goal",
        "TEST retain the goal despite this finding",
        Actor::OPERATOR,
    )
    .unwrap();
    let saved = ledger::load(&session).unwrap();
    assert_eq!(
        saved["nodes"].array().unwrap()[0]["answer"].string(),
        Some("TEST goal")
    );
    assert!(
        saved["nodes"].array().unwrap()[0]["history"]
            .pretty()
            .unwrap()
            .contains("TEST retain the goal")
    );
    assert!(
        ledger::review_flags(&saved["nodes"])
            .object()
            .unwrap()
            .is_empty()
    );
    confirm_seed(
        &session,
        crate::shape::answering::read(&session).unwrap().version(),
        &revision,
        &std::fs::read_to_string(session.join("seed-contract.md")).unwrap(),
        "TEST confirm",
        Actor::OPERATOR,
    )
    .unwrap();
    end(&session, Ending::Completed, Actor::OPERATOR).unwrap();
}

#[test]
fn an_inference_citing_an_inference_rests_on_the_observations_under_it() {
    // Round 8 dogfood: inference-ci-env cited inference-env-location and the whole draft was refused.
    let root = tempfile::Builder::new()
        .prefix("TEST-chained-inference-")
        .tempdir()
        .unwrap();
    let session = publication_tests::session(root.path());
    fs::write(root.path().join("README.md"), "TEST local\n").unwrap();
    let bounded = |id: &str, support: Value| {
        let mut inference = fact(id, "inference");
        inference.claim["limits"] = "TEST bounded".into();
        inference.supported_by = Some(support);
        inference
    };
    let ask = question(
        vec![
            fact("read-a", "observation"),
            fact("read-b", "observation"),
            bounded("first", json!(["read-a"])),
            bounded("second", json!(["read-b", "first", "read-a"])),
            // A diamond: third reaches first directly and through second.
            bounded("third", json!(["second", "first"])),
        ],
        Some(json!(["third"])),
    );
    ask_step(&session, &ask, root.path());
    let state = read(&session).unwrap().state;
    let support = |id: &str| {
        nodes(&state).into_iter().find(|n| n["id"] == id).unwrap()["supported_by"].clone()
    };
    assert_eq!(support("second"), json!(["read-b", "read-a"]));
    assert_eq!(support("third"), json!(["read-b", "read-a"]));
}
