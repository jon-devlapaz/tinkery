//! The project's named gardens. Each filed Think is a readable Markdown page that states when it
//! was first saved, and a garden lists its pages in that order. A read creates nothing, and
//! repeated saves of the same page keep the first one and cannot overwrite a different original.
//! Pages are added, and a thought or decision can move to another existing garden or turn between
//! thought and decision. Neither changes its words or its first-saved stamp, and goals never move.
//! An interrupted move or turn can show a page twice until it is repeated; it never loses one.
//! The one other removal is Think undoing a page its own save just created.

use crate::{process, repo::Repo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::Duration,
};

pub mod command;
mod research;
pub(crate) mod source;
mod storage;
#[cfg(test)]
mod tests;

const GARDENS: [&str; 2] = ["tink-wiki", "gardens"];
const THOUGHT: &str = "# Thought\n\n";
const DECISION: &str = "# Decision\n\n";
const SAVED: &str = "<!-- tinkery-saved ";
const GOAL: &str = "# Confirmed goal\n\n";

/// One project's wiki, shared by its Git worktrees. Opening it creates no files.
#[derive(Clone, Debug)]
pub(crate) struct ProjectWiki {
    project: PathBuf,
}

/// Browsable items in a directory and how many other items could not be read.
#[derive(Debug)]
pub(crate) struct Listing<T> {
    pub(crate) items: Vec<T>,
    pub(crate) unreadable: usize,
}

impl<T> Listing<T> {
    fn empty() -> Self {
        Self {
            items: Vec::new(),
            unreadable: 0,
        }
    }
}

/// A page and when it was first saved, if it says.
type Dated = (Option<time::OffsetDateTime>, WikiEntry);

/// What Tend can open from a garden, even when the local private session is unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WikiEntry {
    /// The exact saved words of a thought.
    Thought(String),
    /// The exact saved words of something the operator settled.
    Decision(String),
    /// A confirmed goal and the identity of the session that holds its current status.
    Goal { session_id: String, goal: String },
}

/// Accept a visible single folder name. Preserve spaces inside it and its original spelling.
pub(crate) fn validate_garden(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name != name.trim()
        || name.starts_with('.')
        || name.len() > 255
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err("Use a garden name of 1 to 255 bytes, without a leading dot, outer spaces, slashes or control characters.".into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalHeader {
    session_id: String,
    goal_bytes: usize,
    goal_sha256: String,
}

impl WikiEntry {
    pub(crate) fn filename(&self) -> String {
        let (kind, key) = match self {
            Self::Thought(words) => ("thought", words),
            Self::Decision(words) => ("decision", words),
            Self::Goal { session_id, .. } => ("goal", session_id),
        };
        format!("{kind}-{:x}.md", Sha256::digest(key.as_bytes()))
    }

    fn read(filename: &str, page: &str) -> Result<Self, String> {
        let page = undated(page).1;
        let entry = if let Some(words) = page.strip_prefix(THOUGHT) {
            crate::thought::validate_words(words)?;
            Self::Thought(words.into())
        } else if let Some(words) = page.strip_prefix(DECISION) {
            crate::thought::validate_words(words)?;
            Self::Decision(words.into())
        } else {
            let (header, body) = page
                .strip_prefix(GOAL)
                .and_then(|page| page.strip_prefix("<!-- tinkery-goal-v1 "))
                .and_then(|page| page.split_once(" -->\n\n"))
                .ok_or("The Think page has no recognized heading or goal identity.")?;
            let header: GoalHeader = serde_json::from_str(header).map_err(|e| e.to_string())?;
            let goal = body
                .get(..header.goal_bytes)
                .ok_or("The confirmed goal is incomplete.")?;
            if format!("{:x}", Sha256::digest(goal.as_bytes())) != header.goal_sha256 {
                return Err("The saved goal text changed in this Think page.".into());
            }
            if goal.trim().is_empty() || header.session_id.trim().is_empty() {
                return Err("The Think page has no confirmed goal or session identity.".into());
            }
            Self::Goal {
                session_id: header.session_id,
                goal: goal.into(),
            }
        };
        if entry.filename() != filename {
            return Err("The Think page does not match its saved identity.".into());
        }
        Ok(entry)
    }
}

/// A page's saved stamp, if any, and the page without it: the part that is its identity.
fn undated(page: &str) -> (Option<&str>, std::borrow::Cow<'_, str>) {
    if let Some((heading, rest)) = page.split_once("\n\n")
        && let Some((stamp, body)) = rest
            .strip_prefix(SAVED)
            .and_then(|rest| rest.split_once(" -->\n\n"))
    {
        return (Some(stamp), format!("{heading}\n\n{body}").into());
    }
    (None, page.into())
}

impl ProjectWiki {
    /// Resolve the main checkout of this Git project, including when opened in a linked worktree.
    /// An invalid Git marker or a bare main repository cannot select a wiki destination.
    pub(crate) fn from_repo(repo: &Repo) -> Result<Self, String> {
        let mut git = Command::new("git");
        git.args([
            "--no-optional-locks",
            "worktree",
            "list",
            "--porcelain",
            "-z",
        ])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR");
        let listed = process::text(
            repo.root(),
            git,
            "git worktree list",
            &AtomicBool::new(false),
            Duration::from_secs(5),
        )?;
        let mut worktrees = listed.split("\0\0").filter_map(|row| {
            row.split('\0')
                .next()?
                .strip_prefix("worktree ")
                .map(|path| (row, Path::new(path)))
        });
        let (main, project) = worktrees
            .next()
            .ok_or("Git did not identify a main checkout.")?;
        let current = repo.root().canonicalize().map_err(|e| e.to_string())?;
        if main.split('\0').any(|field| field == "bare")
            || (project != current && !worktrees.any(|(_, path)| path == current))
        {
            return Err("Git did not identify this folder as a checkout of a project with a main working tree.".into());
        }
        Ok(Self {
            project: project.to_owned(),
        })
    }

    /// Whether the project has a `tink-wiki` folder. Asking writes nothing.
    pub(crate) fn exists(&self) -> Result<bool, String> {
        storage::descend(&self.open_project()?, &GARDENS[..1], false)
            .map(|folder| folder.is_some())
            .map_err(|e| e.to_string())
    }

    /// Make the empty wiki on the operator's own keystroke. An existing wiki stays as it is.
    pub(crate) fn create(&self) -> Result<(), String> {
        storage::descend(&self.open_project()?, &GARDENS, true)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// List readable gardens and count broken entries. A missing wiki is empty.
    pub(crate) fn gardens(&self) -> Result<Listing<String>, String> {
        let Some(directory) =
            storage::descend(&self.open_project()?, &GARDENS, false).map_err(|e| e.to_string())?
        else {
            return Ok(Listing::empty());
        };
        let mut names = storage::names(&directory, true).map_err(|e| e.to_string())?;
        names.items.retain(|name| {
            let folder = validate_garden(name).and_then(|()| {
                storage::descend(&directory, &[name, "thinks"], false).map_err(|e| e.to_string())
            });
            match folder {
                Ok(Some(_)) => true,
                Ok(None) => false,
                Err(_) => {
                    names.unreadable += 1;
                    false
                }
            }
        });
        Ok(names)
    }

    /// List readable Think pages and count unreadable siblings. A failed directory scan refuses.
    pub(crate) fn entries(&self, garden: &str) -> Result<Listing<WikiEntry>, String> {
        let dated = self.dated(garden)?;
        Ok(Listing {
            items: dated.items.into_iter().map(|(_, entry)| entry).collect(),
            unreadable: dated.unreadable,
        })
    }

    /// The garden that holds the most recently saved page, if any page carries a save time.
    /// Gardens that cannot be read are skipped, so the answer may name a less recent garden.
    pub(crate) fn last_garden(&self) -> Result<Option<String>, String> {
        let mut last = None;
        for garden in self.gardens()?.items {
            let Ok(dated) = self.dated(&garden) else {
                continue;
            };
            if let Some((Some(saved), _)) = dated.items.last()
                && last.as_ref().is_none_or(|(newest, _)| saved > newest)
            {
                last = Some((*saved, garden));
            }
        }
        Ok(last.map(|(_, garden)| garden))
    }

    fn dated(&self, garden: &str) -> Result<Listing<Dated>, String> {
        let Some(directory) = self.thinks(garden, false)? else {
            return Ok(Listing::empty());
        };
        let names = storage::names(&directory, false).map_err(|e| e.to_string())?;
        let mut unreadable = names.unreadable;
        let mut dated = Vec::new();
        for name in names.items {
            let entry = storage::read_page(&directory, &name)
                .map_err(|e| e.to_string())
                .and_then(|page| {
                    let saved = undated(&page).0.and_then(crate::calendar::parse);
                    Ok((saved, WikiEntry::read(&name, &page)?))
                });
            match entry {
                Ok(entry) => dated.push(entry),
                Err(_) => unreadable += 1,
            }
        }
        // Oldest first; a page from before stamps comes first. Equal stamps keep folder order.
        dated.sort_by_key(|(saved, _)| *saved);
        Ok(Listing {
            items: dated,
            unreadable,
        })
    }

    /// File the exact thought in the named garden. Equal words in that garden keep one page.
    /// The answer says whether this call created the page.
    pub(crate) fn file_thought(&self, garden: &str, words: &str) -> Result<bool, String> {
        crate::thought::validate_words(words)?;
        self.file(
            garden,
            &WikiEntry::Thought(words.into()),
            &format!("{THOUGHT}{words}"),
        )
    }

    /// File the exact words of a decision in the named garden. Equal words keep one page.
    /// The answer says whether this call created the page.
    pub(crate) fn file_decision(&self, garden: &str, words: &str) -> Result<bool, String> {
        crate::thought::validate_words(words)?;
        self.file(
            garden,
            &WikiEntry::Decision(words.into()),
            &format!("{DECISION}{words}"),
        )
    }

    /// File one confirmed session. Keep its exact goal, submitted words and any readings actually
    /// shown. Record only the session identifier so the project does not disclose a private path.
    pub(crate) fn file_goal(
        &self,
        garden: &str,
        session: &Path,
        goal: &str,
        originals: &[String],
        readings: &[String],
    ) -> Result<(), String> {
        validate_garden(garden)?;
        let session_id = crate::seed_me::session_id(session, goal)?;
        let header = GoalHeader {
            session_id: session_id.clone(),
            goal_bytes: goal.len(),
            goal_sha256: format!("{:x}", Sha256::digest(goal.as_bytes())),
        };
        let header = serde_json::to_string(&header)
            .map_err(|e| e.to_string())?
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        let mut page = format!("{GOAL}<!-- tinkery-goal-v1 {header} -->\n\n{goal}");
        for (title, items) in [
            ("Original words", originals),
            ("Tinkery reading (a guess)", readings),
        ] {
            for (index, item) in items.iter().enumerate() {
                page.push_str(&format!("\n\n## {title} {}\n\n{item}", index + 1));
            }
        }
        self.file(
            garden,
            &WikiEntry::Goal {
                session_id,
                goal: goal.into(),
            },
            &page,
        )
        .map(|_| ())
    }

    /// Remove a thought or decision page that the caller's own save just created. Think uses it
    /// only to move or reclassify its fresh save before new words arrive. Goals are never removed.
    pub(crate) fn unfile(&self, garden: &str, entry: &WikiEntry) -> Result<(), String> {
        assert!(!matches!(entry, WikiEntry::Goal { .. }), "goals stay");
        let directory = self
            .thinks(garden, false)?
            .ok_or("The garden is unavailable.")?;
        // A page already moved or turned elsewhere is already gone from here.
        match storage::withdraw(&directory, &entry.filename()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Cannot remove the page from {garden}: {e}"))
            }
            _ => Ok(()),
        }
    }

    /// Move a thought or decision page to another existing garden. The same file moves, so its
    /// words and first-saved stamp stay. Refuses goals, a page not listed by that exact name, and
    /// a target that already keeps these words from another save.
    /// A thought's fetched text moves with it: the target gets a copy, and the source garden keeps
    /// its own for any other thought with the same link. Its research moves with it too.
    pub(crate) fn move_page(&self, from: &str, page: &str, to: &str) -> Result<(), String> {
        if from == to {
            return Err("The page is already in that garden. Nothing moved.".into());
        }
        let source = self.existing(from)?;
        let (_, entry) = self.movable(&source, page)?;
        let target = self.existing(to)?;
        if let WikiEntry::Thought(words) = &entry
            && let Some(link) = source::Link::find(words)
        {
            match storage::read_page(&source, &link.filename()) {
                Ok(text) => match storage::publish(&target, &link.filename(), &text) {
                    // A text the target already keeps for this link is enough.
                    Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                        return Err(format!("Cannot move the fetched text: {e}. Nothing moved."));
                    }
                    _ => {}
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot read the fetched text: {e}. Nothing moved.")),
            }
        }
        // A run still going would keep its answer in the garden the thought left.
        if storage::read_page(&source, &research::marker(page))
            .is_ok_and(|m| research::live(&m).is_some())
        {
            return Err(
                "This thought is being researched. Move it when the research ends. Nothing moved."
                    .into(),
            );
        }
        // A thought's research goes with it: copied first, so a failed move loses nothing.
        let research = research::filename(page);
        let carried = match storage::read_page(&source, &research) {
            Ok(text) => match storage::publish(&target, &research, &text) {
                Ok(_) => true,
                // The target keeps other research for these words; the source keeps its own.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
                Err(e) => return Err(format!("Cannot move the research: {e}. Nothing moved.")),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("Cannot read the research: {e}. Nothing moved.")),
        };
        storage::relink(&source, &target, page).map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "{} already keeps these words from another save. Nothing moved.",
                crate::shown_line(to)
            ),
            _ => format!("Cannot move the page: {e}"),
        })?;
        if carried && matches!(entry, WikiEntry::Thought(_)) {
            // The target keeps its copy; the source copy only names a page that left.
            let _ = storage::withdraw(&source, &research);
        }
        Ok(())
    }

    /// The fetched text for `link` in `garden`, if a fetch has kept one. Reading writes nothing.
    pub(crate) fn source(
        &self,
        garden: &str,
        link: &source::Link,
    ) -> Result<Option<serde_json::Value>, String> {
        let Some(directory) = self.thinks(garden, false)? else {
            return Ok(None);
        };
        match storage::read_page(&directory, &link.filename()) {
            Ok(text) => Ok(Some(source::read(&text))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Cannot read the fetched text: {e}")),
        }
    }

    /// Fetch the X or YouTube link in the thought `page` and keep its text beside it. A text already
    /// kept for that video or post is answered as it is; a failed one is fetched once more.
    pub(crate) fn fetch_source(
        &self,
        garden: &str,
        page: &str,
        fetchers: &source::Fetchers,
    ) -> Result<serde_json::Value, String> {
        let directory = self.existing(garden)?;
        let words = match self.movable(&directory, page)? {
            (_, WikiEntry::Thought(words)) => words,
            _ => return Err("Only a thought's link is fetched. Nothing was fetched.".into()),
        };
        let link = source::Link::find(&words)
            .ok_or("This thought has no X or YouTube link. Nothing was fetched.")?;
        if let Some(kept) = self.source(garden, &link)? {
            if kept["failed"].is_null() {
                return Ok(kept);
            }
            storage::withdraw(&directory, &link.filename())
                .map_err(|e| format!("Cannot replace the failed fetch: {e}"))?;
        }
        let at = format!(
            "{}Z",
            crate::calendar::utc(std::time::SystemTime::now(), ':').0
        );
        let text = fetchers.fetch(&link, &at);
        match storage::publish(&directory, &link.filename(), &text) {
            // A fetch of the same link that finished first is kept, and answered.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self
                .source(garden, &link)?
                .ok_or_else(|| "The fetched text vanished.".into()),
            Err(e) => Err(format!("Cannot keep the fetched text: {e}")),
            Ok(_) => Ok(source::read(&text)),
        }
    }

    /// The research kept for the thought `page`, if any, and whether a run is going. Reading writes
    /// nothing.
    pub(crate) fn research(
        &self,
        garden: &str,
        page: &str,
    ) -> Result<Option<serde_json::Value>, String> {
        let Some(directory) = self.thinks(garden, false)? else {
            return Ok(None);
        };
        let optional = |name: &str| match storage::read_page(&directory, name) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Cannot read the research: {e}")),
        };
        let kept = optional(&research::filename(page))?.map(|text| research::read(&text));
        let running = optional(&research::marker(page))?.and_then(|m| research::live(&m));
        Ok(match (kept, running) {
            (Some(mut kept), Some(_)) => {
                kept["running"] = true.into();
                Some(kept)
            }
            (None, Some(started)) => Some(serde_json::json!({"running": true, "started": started})),
            (kept, None) => kept,
        })
    }

    /// Run the operator's research prompt on the thought `page` through `claude`, and keep the
    /// answer beside the thought, replacing an earlier one. A failed run keeps its reason.
    pub(crate) fn run_research(
        &self,
        garden: &str,
        page: &str,
        claude: &str,
    ) -> Result<serde_json::Value, String> {
        let directory = self.existing(garden)?;
        let words = match self.movable(&directory, page)? {
            (_, WikiEntry::Thought(words)) => words,
            _ => return Err("Only a thought is researched. Nothing was sent.".into()),
        };
        let started = format!(
            "{}Z",
            crate::calendar::utc(std::time::SystemTime::now(), ':').0
        );
        let marker = research::marker(page);
        let busy = "This thought is already being researched. Nothing was sent.";
        match storage::publish(&directory, &marker, &research::marking(&started)) {
            Ok(true) => {}
            Ok(false) => return Err(busy.into()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let old = storage::read_page(&directory, &marker).unwrap_or_default();
                if research::live(&old).is_some() {
                    return Err(busy.into());
                }
                // A run that died left its marker. It no longer holds the thought, unless another
                // start has already replaced it.
                if storage::read_page(&directory, &marker).ok().as_deref() != Some(old.as_str()) {
                    return Err(busy.into());
                }
                storage::withdraw(&directory, &marker)
                    .and_then(|()| {
                        storage::publish(&directory, &marker, &research::marking(&started))
                    })
                    .map_err(|e| format!("Cannot start the research: {e}. Nothing was sent."))
                    .and_then(|created| {
                        if created {
                            Ok(())
                        } else {
                            Err(busy.to_owned())
                        }
                    })?;
            }
            Err(e) => return Err(format!("Cannot start the research: {e}. Nothing was sent.")),
        }
        let mut text = research::run(claude, &words, &started);
        let name = research::filename(page);
        // A failed run never replaces an answer already kept; it is noted beside it.
        if research::read(&text)["failed"].is_string()
            && let Ok(old) = storage::read_page(&directory, &name)
            && research::read(&old)["failed"].is_null()
        {
            text = research::after_failure(&old, &text);
        }
        let kept = match storage::withdraw(&directory, &name) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => storage::publish(&directory, &name, &text),
        }
        .map_err(|e| format!("Cannot keep the research: {e}"));
        let _ = storage::withdraw(&directory, &marker);
        kept.map(|_| research::read(&text))
    }

    /// Turn a thought into a decision, or a decision back into a thought. Only the heading changes:
    /// the words and the first-saved stamp stay byte for byte. Answers the page's new name.
    pub(crate) fn retype(
        &self,
        garden: &str,
        page: &str,
        decision: bool,
    ) -> Result<String, String> {
        let directory = self.existing(garden)?;
        let (text, entry) = self.movable(&directory, page)?;
        let (from, to, turned) = match (entry, decision) {
            (WikiEntry::Thought(words), true) => (THOUGHT, DECISION, WikiEntry::Decision(words)),
            (WikiEntry::Decision(words), false) => (DECISION, THOUGHT, WikiEntry::Thought(words)),
            (_, true) => return Err("The page is already a decision. Nothing changed.".into()),
            (_, false) => return Err("The page is already a thought. Nothing changed.".into()),
        };
        let turned_page = format!(
            "{to}{}",
            text.strip_prefix(from).expect("read checked the heading")
        );
        let name = turned.filename();
        let created = storage::publish(&directory, &name, &turned_page)
            .map_err(|e| format!("Cannot change the page: {e}"))?;
        // An equal page is an interrupted earlier turn. The same words saved at another time stay.
        if !created
            && storage::read_page(&directory, &name).map_err(|e| e.to_string())? != turned_page
        {
            return Err(format!(
                "{} already keeps these words as a {} from another save. Nothing changed.",
                crate::shown_line(garden),
                if decision { "decision" } else { "thought" }
            ));
        }
        match storage::withdraw(&directory, page) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Cannot change the page: {e}"))
            }
            _ => Ok(name),
        }
    }

    /// A garden that already exists. Opening it creates nothing.
    fn existing(&self, garden: &str) -> Result<File, String> {
        self.thinks(garden, false)?
            .ok_or_else(|| format!("There is no garden named {}.", crate::shown_line(garden)))
    }

    /// A thought or decision listed in `directory` under exactly `page`, with its whole text.
    fn movable(&self, directory: &File, page: &str) -> Result<(String, WikiEntry), String> {
        let listed = storage::names(directory, false).map_err(|e| e.to_string())?;
        if !listed.items.iter().any(|name| name == page) {
            return Err("That page is not in this garden. Nothing changed.".into());
        }
        let text = storage::read_page(directory, page).map_err(|e| e.to_string())?;
        match WikiEntry::read(page, &text)? {
            WikiEntry::Goal { .. } => {
                Err("Goals stay in the garden they were confirmed in. Nothing changed.".into())
            }
            entry => Ok((text, entry)),
        }
    }

    fn open_project(&self) -> Result<File, String> {
        storage::open_project(&self.project).map_err(|e| e.to_string())
    }

    fn thinks(&self, garden: &str, create: bool) -> Result<Option<File>, String> {
        validate_garden(garden)?;
        let open = |directory: &File, components: &[&str]| {
            storage::descend(directory, components, create)
                .map_err(|e| format!("Cannot open garden {garden}: {e}"))
        };
        let Some(gardens) = open(&self.open_project()?, &GARDENS)? else {
            return Ok(None);
        };
        let Some(selected) = open(&gardens, &[garden])? else {
            return Ok(None);
        };
        if !storage::listed_spelling(&gardens, garden).map_err(|e| e.to_string())? {
            return Err(
                "This garden exists under another spelling. Select its name from the garden list."
                    .into(),
            );
        }
        open(&selected, &["thinks"])
    }

    fn file(&self, garden: &str, entry: &WikiEntry, page: &str) -> Result<bool, String> {
        let directory = self
            .thinks(garden, true)?
            .ok_or("The garden is unavailable.")?;
        let (heading, body) = page.split_once("\n\n").expect("every page has a heading");
        let (stamp, nanos) = crate::calendar::utc(std::time::SystemTime::now(), ':');
        let page = format!("{heading}\n\n{SAVED}{stamp}.{nanos:09}+00:00 -->\n\n{body}");
        storage::publish(&directory, &entry.filename(), &page)
            .map_err(|e| format!("Cannot file this Think in {garden}: {e}"))
    }
}
