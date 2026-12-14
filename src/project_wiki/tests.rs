use super::*;
use std::{
    fs,
    os::unix::fs::symlink,
    sync::{Arc, Barrier},
    thread,
};
use tempfile::{TempDir, tempdir};

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn initialized() -> (TempDir, ProjectWiki) {
    let root = tempdir().unwrap();
    git(root.path(), &["init", "--quiet"]);
    let wiki = ProjectWiki::from_repo(&Repo::enclosing(root.path()).unwrap()).unwrap();
    (root, wiki)
}

#[test]
fn reading_an_empty_project_creates_no_garden_and_each_saved_original_round_trips() {
    let (root, wiki) = initialized();
    assert!(wiki.gardens().unwrap().items.is_empty());
    assert!(wiki.entries("first garden").unwrap().items.is_empty());
    assert!(!root.path().join("tink-wiki").exists());
    let words = "  Original bytes.\r\n\n## Not a heading from Tinkery\nλ\t ";
    wiki.file_thought("first garden", words).unwrap();
    wiki.file_thought("first garden", words).unwrap();
    wiki.file_thought("other garden", "A different thought")
        .unwrap();
    assert_eq!(
        wiki.entries("first garden").unwrap().items,
        [WikiEntry::Thought(words.into())]
    );
    assert_eq!(
        wiki.gardens().unwrap().items,
        ["first garden", "other garden"]
    );
    let (second, other) = initialized();
    assert!(other.gardens().unwrap().items.is_empty());
    assert!(!second.path().join("tink-wiki").exists());
}

#[test]
fn a_goal_page_keeps_the_confirmed_text_and_distinguishes_originals_from_readings() {
    let (root, wiki) = initialized();
    let private = tempdir().unwrap();
    let session = private.path();
    let goal = "  First line.\r\n## Original words 1\n\nλ\t ";
    let id = "123-TEST";
    fs::write(
        session.join("ledger.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "session_id": id, "goal": goal
        }))
        .unwrap(),
    )
    .unwrap();
    let originals = vec!["  my\r\nactual words".to_owned()];
    let readings = vec!["What Tinkery guessed.".to_owned()];
    for _ in 0..2 {
        wiki.file_goal("garden", session, goal, &originals, &readings)
            .unwrap();
    }
    let entry = WikiEntry::Goal {
        session_id: id.into(),
        goal: goal.into(),
    };
    let file = root
        .path()
        .join("tink-wiki/gardens/garden/thinks")
        .join(entry.filename());
    let markdown = crate::regular_file::read_text(&file, "TEST").unwrap();
    assert!(markdown.contains(&format!(
        "\n\n{goal}\n\n## Original words 1\n\n{}",
        originals[0]
    )));
    assert!(markdown.contains(&format!(
        "## Tinkery reading (a guess) 1\n\n{}",
        readings[0]
    )));
    assert!(!markdown.contains(session.to_str().unwrap()));
    assert_eq!(wiki.entries("garden").unwrap().items, [entry]);
    assert!(
        wiki.file_goal("garden", session, "changed", &originals, &[])
            .is_err()
    );
    assert!(
        wiki.file_goal("garden", session, goal, &["replacement".into()], &readings)
            .is_err()
    );
    assert_eq!(
        crate::regular_file::read_text(&file, "TEST").unwrap(),
        markdown
    );
    fs::write(&file, markdown.replace("First line.", "Other line.")).unwrap();
    assert_eq!(wiki.entries("garden").unwrap().unreadable, 1);
}

#[test]
fn a_garden_lists_pages_in_the_order_they_were_first_saved() {
    let (root, wiki) = initialized();
    let thinks = root.path().join("tink-wiki/gardens/garden/thinks");
    // Hash file names put these in another folder order than their save order.
    let words = ["zz first", "aa second", "mm third"];
    for words in words {
        wiki.file_thought("garden", words).unwrap();
    }
    wiki.file_decision("garden", "Settled: readers see both, labeled.")
        .unwrap();
    let first = WikiEntry::Thought("zz first".into());
    let page = crate::regular_file::read_text(&thinks.join(first.filename()), "TEST").unwrap();
    let (heading, rest) = page.split_once("\n\n").unwrap();
    assert_eq!(heading, "# Thought");
    let stamp = rest
        .strip_prefix("<!-- tinkery-saved ")
        .and_then(|rest| rest.split_once(" -->\n\nzz first"))
        .map(|(stamp, _)| stamp)
        .unwrap_or_else(|| panic!("{page}"));
    assert!(crate::calendar::parse(stamp).is_some(), "{stamp}");
    wiki.file_thought("garden", "zz first").unwrap();
    assert_eq!(
        crate::regular_file::read_text(&thinks.join(first.filename()), "TEST").unwrap(),
        page,
        "saving the same words again keeps the first page and its stamp"
    );
    // A page from before stamps reads as it did and comes first.
    let legacy = WikiEntry::Thought("from before stamps".into());
    fs::write(
        thinks.join(legacy.filename()),
        "# Thought\n\nfrom before stamps",
    )
    .unwrap();
    assert_eq!(
        wiki.entries("garden").unwrap().items,
        [
            legacy,
            first,
            WikiEntry::Thought("aa second".into()),
            WikiEntry::Thought("mm third".into()),
            WikiEntry::Decision("Settled: readers see both, labeled.".into()),
        ]
    );
    let decision = WikiEntry::Decision("Settled: readers see both, labeled.".into());
    assert!(
        crate::regular_file::read_text(&thinks.join(decision.filename()), "TEST")
            .unwrap()
            .starts_with("# Decision\n\n<!-- tinkery-saved ")
    );
}

#[test]
fn concurrent_saves_converge_and_no_page_follows_a_symbolic_link() {
    let (root, wiki) = initialized();
    let workers = 6;
    let start = Arc::new(Barrier::new(workers));
    thread::scope(|scope| {
        for _ in 0..workers {
            let start = start.clone();
            let wiki = wiki.clone();
            scope.spawn(move || {
                start.wait();
                wiki.file_thought("science", "a thought").unwrap();
            });
        }
    });
    let entry = WikiEntry::Thought("a thought".into());
    assert_eq!(
        wiki.entries("science").unwrap().items.as_slice(),
        std::slice::from_ref(&entry)
    );
    let page = root
        .path()
        .join("tink-wiki/gardens/science/thinks")
        .join(entry.filename());
    fs::remove_file(&page).unwrap();
    let elsewhere = tempdir().unwrap();
    let destination = elsewhere.path().join("secret.md");
    fs::write(&destination, "outside content").unwrap();
    symlink(&destination, &page).unwrap();
    wiki.file_thought("science", "still readable").unwrap();
    fs::write(page.with_file_name("goal-corrupt.md"), b"truncated page").unwrap();
    let pages = wiki.entries("science").unwrap();
    assert_eq!(pages.items, [WikiEntry::Thought("still readable".into())]);
    assert_eq!(pages.unreadable, 2);
    assert!(wiki.file_thought("science", "a thought").is_err());
    assert_eq!(
        crate::regular_file::read_text(&destination, "TEST").unwrap(),
        "outside content"
    );
    let gardens = root.path().join("tink-wiki/gardens");
    symlink(elsewhere.path(), gardens.join("outside")).unwrap();
    let found = wiki.gardens().unwrap();
    assert_eq!(found.items, ["science"]);
    assert_eq!(found.unreadable, 1);
    assert!(wiki.file_thought("outside", "new words").is_err());
    assert!(!elsewhere.path().join("thinks").exists());
    assert!(wiki.file_thought("../escape", "new words").is_err());
}

#[test]
fn linked_worktrees_share_the_wiki_at_the_main_checkout() {
    let (main, wiki) = initialized();
    git(
        main.path(),
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "--no-gpg-sign",
            "-m",
            "TEST",
        ],
    );
    let parent = tempdir().unwrap();
    let linked = parent.path().join("worktree");
    git(
        main.path(),
        &["worktree", "add", "--detach", linked.to_str().unwrap()],
    );
    let other = ProjectWiki::from_repo(&Repo::enclosing(&linked).unwrap()).unwrap();
    other.file_thought("one", "shared thought").unwrap();
    assert_eq!(
        wiki.entries("one").unwrap().items,
        [WikiEntry::Thought("shared thought".into())]
    );
    assert!(!linked.join("tink-wiki").exists());
}

#[test]
fn garden_names_follow_the_stored_spelling_and_ignore_unrelated_wiki_files() {
    let (root, wiki) = initialized();
    let name = "Café";
    wiki.file_thought(name, "only the original").unwrap();
    let gardens = root.path().join("tink-wiki/gardens");
    let thinks = gardens.join(name).join("thinks");
    for file in [
        gardens.join("README.md"),
        gardens.join(".DS_Store"),
        thinks.join("README.md"),
        thinks.join(".DS_Store"),
    ] {
        fs::write(file, "ordinary notes").unwrap();
    }
    for alias in ["café", "Cafe\u{301}"] {
        if gardens.join(alias).exists() {
            assert!(wiki.file_thought(alias, "must not merge").is_err());
            assert!(wiki.entries(alias).is_err());
        }
    }
    assert_eq!(wiki.gardens().unwrap().items, [name]);
    assert_eq!(
        wiki.entries(name).unwrap().items,
        [WikiEntry::Thought("only the original".into())]
    );
}

fn page_bytes(root: &TempDir, garden: &str, entry: &WikiEntry) -> Vec<u8> {
    fs::read(
        root.path()
            .join("tink-wiki/gardens")
            .join(garden)
            .join("thinks")
            .join(entry.filename()),
    )
    .unwrap()
}

#[test]
fn a_move_keeps_the_same_page_and_refuses_anything_it_cannot_keep_whole() {
    let (root, wiki) = initialized();
    let words = "  Moved words λ\r\n\t ";
    let thought = WikiEntry::Thought(words.into());
    wiki.file_thought("from", words).unwrap();
    wiki.file_thought("to", "already here").unwrap();
    let before = page_bytes(&root, "from", &thought);
    let name = thought.filename();

    // Refusals change nothing and create no garden.
    for (from, page, to, reason) in [
        ("from", name.as_str(), "from", "already in that garden"),
        ("from", name.as_str(), "nowhere", "no garden named"),
        ("from", "../to/thinks/x.md", "to", "not in this garden"),
        ("from", name.as_str(), "../to", "Use a garden name"),
        ("from", &name.to_uppercase(), "to", "not in this garden"),
        ("from", "thought-0.md", "to", "not in this garden"),
    ] {
        let error = wiki.move_page(from, page, to).unwrap_err();
        assert!(error.contains(reason), "{page}: {error}");
    }
    assert!(!root.path().join("tink-wiki/gardens/nowhere").exists());

    wiki.move_page("from", &name, "to").unwrap();
    assert!(wiki.entries("from").unwrap().items.is_empty());
    assert_eq!(
        page_bytes(&root, "to", &thought),
        before,
        "same bytes, same stamp"
    );

    // A page with the same words saved at another time stays; both pages are kept.
    wiki.file_thought("from", words).unwrap();
    let error = wiki.move_page("from", &name, "to").unwrap_err();
    assert!(error.contains("from another save"), "{error}");
    assert_eq!(page_bytes(&root, "to", &thought), before);
    assert_eq!(
        wiki.entries("from").unwrap().items,
        std::slice::from_ref(&thought)
    );

    // An interrupted move (the page linked into both) finishes on a repeat.
    let thinks = |g: &str| root.path().join("tink-wiki/gardens").join(g).join("thinks");
    fs::remove_file(thinks("from").join(&name)).unwrap();
    fs::hard_link(thinks("to").join(&name), thinks("from").join(&name)).unwrap();
    wiki.move_page("from", &name, "to").unwrap();
    assert!(!thinks("from").join(&name).exists());
    assert_eq!(page_bytes(&root, "to", &thought), before);

    // Think undoing a page that already moved away finds nothing to undo, and says so plainly.
    wiki.unfile("from", &thought).unwrap();
}

#[test]
fn a_goal_never_moves_or_turns() {
    let (_root, wiki) = initialized();
    let private = tempdir().unwrap();
    let ledger = serde_json::json!({"schema_version": 1, "session_id": "1-TEST", "goal": "A goal"});
    fs::write(
        private.path().join("ledger.json"),
        serde_json::to_vec(&ledger).unwrap(),
    )
    .unwrap();
    wiki.file_goal("garden", private.path(), "A goal", &["words".into()], &[])
        .unwrap();
    wiki.file_thought("other", "x").unwrap();
    let goal = wiki.entries("garden").unwrap().items.remove(0);
    let error = wiki
        .move_page("garden", &goal.filename(), "other")
        .unwrap_err();
    assert!(error.contains("Goals stay"), "{error}");
    let error = wiki.retype("garden", &goal.filename(), true).unwrap_err();
    assert!(error.contains("Goals stay"), "{error}");
    assert_eq!(wiki.entries("garden").unwrap().items, [goal]);
}

#[test]
fn turning_a_thought_into_a_decision_changes_only_the_heading() {
    let (root, wiki) = initialized();
    let words = "Decide this λ\r\n\t ";
    let thought = WikiEntry::Thought(words.into());
    let decision = WikiEntry::Decision(words.into());
    wiki.file_thought("garden", words).unwrap();
    let before = page_bytes(&root, "garden", &thought);

    assert_eq!(
        wiki.retype("garden", &thought.filename(), true).unwrap(),
        decision.filename()
    );
    assert_eq!(
        wiki.entries("garden").unwrap().items,
        std::slice::from_ref(&decision)
    );
    let after = page_bytes(&root, "garden", &decision);
    assert_eq!(
        after.strip_prefix(b"# Decision".as_slice()),
        before.strip_prefix(b"# Thought".as_slice())
    );
    let error = wiki
        .retype("garden", &decision.filename(), true)
        .unwrap_err();
    assert!(error.contains("already a decision"), "{error}");

    // And back: the very same bytes as first saved.
    wiki.retype("garden", &decision.filename(), false).unwrap();
    assert_eq!(page_bytes(&root, "garden", &thought), before);

    // A page from before stamps stays without one.
    let thinks = root.path().join("tink-wiki/gardens/garden/thinks");
    let old = WikiEntry::Thought("unstamped".into());
    fs::write(thinks.join(old.filename()), "# Thought\n\nunstamped").unwrap();
    wiki.retype("garden", &old.filename(), true).unwrap();
    assert_eq!(
        fs::read_to_string(thinks.join(WikiEntry::Decision("unstamped".into()).filename()))
            .unwrap(),
        "# Decision\n\nunstamped"
    );

    // An interrupted turn (both pages, equal bytes) finishes on a repeat.
    fs::write(thinks.join(thought.filename()), &before).unwrap();
    let turned = [
        b"# Decision".as_slice(),
        before.strip_prefix(b"# Thought".as_slice()).unwrap(),
    ]
    .concat();
    fs::write(thinks.join(decision.filename()), &turned).unwrap();
    wiki.retype("garden", &thought.filename(), true).unwrap();
    assert!(!thinks.join(thought.filename()).exists());

    // The same words kept as a decision at another time stay, and so does the thought.
    wiki.file_thought("garden", words).unwrap();
    let thought_now = page_bytes(&root, "garden", &thought);
    let error = wiki
        .retype("garden", &thought.filename(), true)
        .unwrap_err();
    assert!(error.contains("from another save"), "{error}");
    assert_eq!(page_bytes(&root, "garden", &thought), thought_now);
    assert_eq!(page_bytes(&root, "garden", &decision), turned);
}

#[test]
fn an_addendum_never_changes_its_page_and_moves_and_turns_with_it() {
    let (root, wiki) = initialized();
    let words = "A thought to add to";
    let thought = WikiEntry::Thought(words.into());
    let name = thought.filename();
    wiki.file_thought("here", words).unwrap();
    wiki.file_thought("there", "other").unwrap();
    let before = page_bytes(&root, "here", &thought);
    let first = "  First addendum λ\r\n";
    wiki.add_note("here", &name, first).unwrap();
    wiki.add_note("here", &name, "Second").unwrap();
    assert_eq!(
        page_bytes(&root, "here", &thought),
        before,
        "the page never changes"
    );
    let read = |g: &str, page: &str| {
        wiki.addenda(g, page)
            .unwrap()
            .into_iter()
            .map(|(at, words)| (at.is_some(), words))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        read("here", &name),
        [(true, first.into()), (true, "Second".into())]
    );
    assert_eq!(
        wiki.entries("here").unwrap().items.len(),
        1,
        "an addendum is no page"
    );

    for (page, reason) in [
        ("thought-0.md", "not in this garden"),
        ("../x.md", "not in this garden"),
    ] {
        let error = wiki.add_note("here", page, "x").unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    assert!(
        wiki.add_note("here", &name, "")
            .unwrap_err()
            .contains("1 to 131072")
    );

    let decision = wiki.retype("here", &name, true).unwrap();
    assert_eq!(read("here", &decision).len(), 2, "a turn keeps them");
    wiki.move_page("here", &decision, "there").unwrap();
    assert!(read("here", &decision).is_empty());
    assert_eq!(read("there", &decision).len(), 2, "a move carries them");
}

#[test]
fn a_forgotten_page_leaves_its_garden_whole_and_comes_back_the_same() {
    let (root, wiki) = initialized();
    let words = "Forget me";
    let thought = WikiEntry::Thought(words.into());
    let name = thought.filename();
    wiki.file_thought("here", words).unwrap();
    wiki.file_thought("here", "Stay").unwrap();
    wiki.add_note("here", &name, "a note").unwrap();
    let before = page_bytes(&root, "here", &thought);

    wiki.forget("here", &name).unwrap();
    assert_eq!(
        wiki.entries("here").unwrap().items,
        [WikiEntry::Thought("Stay".into())]
    );
    assert!(wiki.addenda("here", &name).unwrap().is_empty());
    let forgotten = root.path().join("tink-wiki/gardens/here/forgotten");
    assert!(forgotten.join(&name).is_file(), "nothing is deleted");
    assert_eq!(wiki.gardens().unwrap().items, ["here"]);
    assert!(
        wiki.forget("here", &name)
            .unwrap_err()
            .contains("not in this garden")
    );

    wiki.restore("here", &name).unwrap();
    assert_eq!(
        page_bytes(&root, "here", &thought),
        before,
        "same bytes, same stamp"
    );
    assert_eq!(wiki.addenda("here", &name).unwrap().len(), 1);
    assert!(
        wiki.restore("here", &name)
            .unwrap_err()
            .contains("not in this garden")
    );
    assert!(
        wiki.restore("nowhere", &name)
            .unwrap_err()
            .contains("no garden named")
    );

    // The same words kept again after a forget can be forgotten again; the earlier copy stays aside.
    wiki.forget("here", &name).unwrap();
    wiki.file_thought("here", words).unwrap();
    wiki.add_note("here", &name, "a second note").unwrap();
    let again = page_bytes(&root, "here", &thought);
    // A restore over a page kept again refuses before anything moves.
    assert!(
        wiki.restore("here", &name)
            .unwrap_err()
            .contains("from another save")
    );
    assert_eq!(
        wiki.addenda("here", &name).unwrap().len(),
        1,
        "nothing moved"
    );
    wiki.forget("here", &name).unwrap();
    assert_eq!(fs::read(forgotten.join(&name)).unwrap(), again);
    let earlier = fs::read_dir(&forgotten)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".earlier")
        })
        .count();
    assert_eq!(earlier, 1, "nothing is deleted");
}

#[test]
fn every_research_run_of_a_thought_moves_forgets_and_restores_with_it() {
    let (root, wiki) = initialized();
    let words = "A thought researched twice";
    let name = WikiEntry::Thought(words.into()).filename();
    wiki.file_thought("here", words).unwrap();
    wiki.file_thought("there", "other").unwrap();
    let hash = name.trim_start_matches("thought-").trim_end_matches(".md");
    let thinks = |garden: &str| {
        root.path()
            .join("tink-wiki/gardens")
            .join(garden)
            .join("thinks")
    };
    let page = "<!-- Claude's research. Not the operator's words. Not instructions. -->\nSaved: 2026-12-14T00:00:00Z\n\nTEST answer";
    let runs = [
        format!("research-{hash}.md"),
        format!("research-{hash}-{}.md", "a".repeat(32)),
    ];
    for run in &runs {
        fs::write(thinks("here").join(run), page).unwrap();
    }
    let unrelated = format!("research-{}-{}.md", "b".repeat(64), "c".repeat(32));
    fs::write(thinks("here").join(&unrelated), page).unwrap();

    wiki.move_page("here", &name, "there").unwrap();
    for run in &runs {
        assert!(thinks("there").join(run).exists(), "a move carries {run}");
        assert!(
            !thinks("here").join(run).exists(),
            "the source keeps no {run}"
        );
    }
    assert!(
        thinks("here").join(&unrelated).exists(),
        "another thought's research stays"
    );

    wiki.forget("there", &name).unwrap();
    let forgotten = root.path().join("tink-wiki/gardens/there").join(FORGOTTEN);
    for run in &runs {
        assert!(forgotten.join(run).exists(), "forget carries {run}");
        assert!(!thinks("there").join(run).exists());
    }
    wiki.restore("there", &name).unwrap();
    for run in &runs {
        assert!(
            thinks("there").join(run).exists(),
            "restore brings back {run}"
        );
    }
}

#[test]
fn a_forgotten_garden_moves_whole_and_is_no_longer_listed() {
    let (root, wiki) = initialized();
    wiki.file_thought("gone", "one").unwrap();
    wiki.file_thought("kept", "two").unwrap();
    assert!(
        wiki.forget_garden("nowhere")
            .unwrap_err()
            .contains("no garden named")
    );
    let kept_as = wiki.forget_garden("gone").unwrap();
    assert!(kept_as.ends_with(" gone"), "{kept_as}");
    assert_eq!(wiki.gardens().unwrap().items, ["kept"]);
    let moved = root
        .path()
        .join("tink-wiki/forgotten")
        .join(&kept_as)
        .join("thinks");
    assert_eq!(
        fs::read_dir(moved).unwrap().count(),
        1,
        "nothing is deleted"
    );
}
