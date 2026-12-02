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
