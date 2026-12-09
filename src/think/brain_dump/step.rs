//! Think without a screen: `tinkery think step`, one action per run on one kept thought, for a
//! page such as the phone's. Tinkery makes every model call and keeps every prompt.
//!
//! Promises: `look` and `shown` call no model. `read` and `answer` make at most one reading: the
//! shaping request and its decision review. The thought's words go first, exactly. An answer or
//! skip names the question it is for, and only the one in focus is accepted. Between runs the
//! thought's questions and guesses wait in one file beside the Think records, so the person can
//! leave and come back; `discard` deletes it, even when it no longer replays. A run rebuilds Think
//! by re-reading the recorded replies, so every turn keeps its own time and check. Each reading
//! keeps the harness and model that made it, so the model can change between readings and the
//! record names the one behind the goal. A goal is saved only by `confirm` with the typed word
//! `confirm` and the hash of the whole review the page showed (the goal and every guess saved
//! with it), after the page reported the guess shown. Confirming calls no model and needs none.
//! It files in the thought's own garden and writes no new thought.
//! Refuses: a page that is not a thought in that garden, a thought whose words changed, a
//! replay that no longer matches what was recorded, a second run on a thought while one runs,
//! and an action out of turn. A refusal changes nothing.

use super::{Conversation, checks, goal_view::Affirmation, read, reading::BoardRequest};
use crate::confirmation::GoalConfirmation;
use crate::project_wiki::{ProjectWiki, WikiEntry, validate_garden};
use crate::think::drafting::{REQUEST_LIMIT, Request};
use crate::think_record as record;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// One action on one thought.
pub(crate) enum Action {
    /// Show where Think is. Calls no model and writes nothing.
    Look,
    /// Read the thought's words, or read again after a failed reading.
    Read,
    /// Answer the question in focus, named by its id, with these words.
    Answer {
        /// The id of the question the person answered.
        question: String,
        /// The answer.
        words: String,
    },
    /// Skip the question in focus, named by its id.
    Skip(String),
    /// The page showed the guess with this revision.
    Shown(usize),
    /// Save the goal whose review the page showed, when the typed word is `confirm`.
    Confirm {
        /// SHA-256 of the review as the page showed it.
        review_sha256: String,
        /// What the person typed.
        typed: String,
    },
    /// Forget the waiting questions and guesses of this thought.
    Discard,
}

/// One model request: its kind, input and prompt in; the reply out.
pub(crate) type Call<'a> = Box<dyn FnMut(Request, Vec<u8>, String) -> Result<String, String> + 'a>;

/// The model one run may ask, as the person chose it.
pub(crate) struct Model<'a> {
    /// The model's name, for the button that names it.
    pub(crate) name: String,
    /// Who drafts, for the think record.
    pub(crate) origin: record::Origin,
    /// One request: its kind, input and prompt, and the reply.
    pub(crate) call: Call<'a>,
}

/// Where one run acts, resolved by the caller.
pub(crate) struct Place<'a> {
    /// The project's gardens.
    pub(crate) wiki: &'a ProjectWiki,
    /// The project checkout, recorded with a confirmed goal.
    pub(crate) repo: &'a crate::repo::Repo,
    /// The garden that keeps the thought.
    pub(crate) garden: &'a str,
    /// The thought's page name, exactly as `garden read` lists it.
    pub(crate) page: &'a str,
    /// Where waiting questions are kept between runs.
    pub(crate) waiting: PathBuf,
    /// Where confirmed goals are saved.
    pub(crate) sessions: Option<PathBuf>,
    /// Where think records are written.
    pub(crate) records: Option<PathBuf>,
    /// Who confirms: the launch declaration.
    pub(crate) confirmation: GoalConfirmation,
}

const VERSION: u8 = 1;
const CHANGED: &str = "Tinkery changed since this thought's questions were asked. Discard them and think again. Nothing changed.";

/// What waits between runs: the thought's identity and every step, in order.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Waiting {
    version: u8,
    garden: String,
    page: String,
    words_sha256: String,
    steps: Vec<Step>,
    saved: Option<Saved>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    /// One reading: the words sent (none for a retry) and the model's exact replies.
    Send {
        at: SystemTime,
        words: Option<String>,
        request_key: String,
        prompt_hash: Option<String>,
        /// Who made this reading; absent in files from before it was kept.
        #[serde(default)]
        by: Option<By>,
        replies: Vec<Reply>,
        elapsed_ms: u64,
    },
    Skip {
        at: SystemTime,
    },
    Shown {
        at: SystemTime,
        revision: usize,
    },
}

/// The harness, model and thinking level that made one reading.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct By {
    harness: crate::pi::Harness,
    model: String,
    thinking: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    request: Request,
    reply: Result<String, String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    goal: String,
    session: PathBuf,
    /// Why filing in the garden failed; `confirm` again retries only the filing.
    filing_failed: Option<String>,
    record_failed: Option<String>,
}

/// Run one action and say where Think is now, as JSON.
pub(crate) fn run(
    place: &Place,
    action: Action,
    mut model: Option<Model>,
) -> Result<Value, String> {
    validate_garden(place.garden)?;
    let words = place
        .wiki
        .entries(place.garden)?
        .items
        .into_iter()
        .find(|entry| entry.filename() == place.page)
        .and_then(|entry| match entry {
            WikiEntry::Thought(words) => Some(words),
            _ => None,
        })
        .ok_or_else(|| {
            format!(
                "{} keeps no thought named {}. Nothing changed.",
                crate::shown_line(place.garden),
                crate::shown_line(place.page)
            )
        })?;
    let id = sha(&format!("{}\0{}", place.garden, place.page));
    let path = place.waiting.join(format!("{}.json", &id[..32]));
    // The lock is the operating system's, so a killed run never leaves the thought locked.
    let thinking;
    let _lock = match action {
        Action::Look => {
            thinking = locked(&place.waiting, &id)?;
            None
        }
        _ => {
            thinking = false;
            Some(lock(&place.waiting, &id)?)
        }
    };
    if matches!(action, Action::Discard) {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("Cannot discard: {e}"));
            }
            _ => {}
        }
        return Ok(view(
            place,
            &words,
            &Conversation::default(),
            None,
            model.as_ref(),
            false,
        ));
    }
    let mut waiting = match crate::regular_file::read_text(&path, "not a regular file") {
        Ok(text) => serde_json::from_str::<Waiting>(&text)
            .ok()
            .filter(|w| w.version == VERSION)
            .ok_or(CHANGED)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Waiting {
            version: VERSION,
            garden: place.garden.into(),
            page: place.page.into(),
            words_sha256: sha(&words),
            steps: vec![],
            saved: None,
        },
        Err(e) => return Err(format!("Cannot read this thought's questions: {e}")),
    };
    if waiting.words_sha256 != sha(&words) {
        return Err("This thought's words changed after Think began. Discard and think again. Nothing changed.".into());
    }
    let (mut conversation, mut decisions) = replay(&waiting.steps)?;
    let now = SystemTime::now();
    conversation.at(Some(now));
    let refuse_saved = |w: &Waiting| match &w.saved {
        Some(_) => Err("This thought already has a goal. Nothing changed.".to_owned()),
        None => Ok(()),
    };
    match action {
        Action::Look | Action::Discard => {}
        Action::Read | Action::Answer { .. } => {
            refuse_saved(&waiting)?;
            let sent = match action {
                Action::Answer { question, words } => {
                    if words.trim().is_empty() {
                        return Err("Write an answer first. Nothing was sent.".into());
                    }
                    asked(&conversation, &question)?;
                    Some(words)
                }
                _ if conversation.sources().is_empty() => Some(words.clone()),
                _ if conversation.caught_up() => {
                    return Err("Tinkery already has a guess. Answer its question or confirm the goal. Nothing was sent.".into());
                }
                _ => None,
            };
            let model = model.as_mut().ok_or(
                "No model is set up for Think. Choose one in Tinkery first. Nothing was sent.",
            )?;
            let mut replies = vec![];
            let started = std::time::Instant::now();
            let (request_key, decision) = send(
                &mut conversation,
                sent.as_deref(),
                |request| {
                    if serde_json::to_vec(request).map_or(true, |b| b.len() > REQUEST_LIMIT) {
                        return Err("This is too much to send at once. Nothing was sent.".into());
                    }
                    Ok(())
                },
                |kind, input, prompt| {
                    let reply = (model.call)(kind, input, prompt);
                    replies.push(Reply {
                        request: kind,
                        reply: reply.clone(),
                    });
                    reply
                },
            )?;
            decisions.push(decision);
            waiting.steps.push(Step::Send {
                at: now,
                words: sent,
                request_key,
                prompt_hash: model.origin.prompt_hash.clone(),
                by: model.origin.harness.map(|harness| By {
                    harness,
                    model: model.name.clone(),
                    thinking: model.origin.thinking.clone(),
                }),
                replies,
                elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            });
            save(&path, &waiting)?;
        }
        Action::Skip(question) => {
            refuse_saved(&waiting)?;
            asked(&conversation, &question)?;
            if !conversation.skip_focused() {
                return Err("There is no question to skip. Nothing changed.".into());
            }
            waiting.steps.push(Step::Skip { at: now });
            save(&path, &waiting)?;
        }
        Action::Shown(revision) => match conversation.presentation() {
            Some(p) if p.revision() == revision => {
                conversation.presented(p);
                waiting.steps.push(Step::Shown { at: now, revision });
                save(&path, &waiting)?;
            }
            // The page reports each guess once; a repeat of the latest changes nothing.
            None if revision == conversation.revision() && revision > 0 => {}
            _ => return Err("That is not the guess Tinkery has now. Nothing changed.".into()),
        },
        Action::Confirm {
            review_sha256,
            typed,
        } => {
            if let Some(saved) = waiting.saved.clone() {
                if saved.filing_failed.is_some() {
                    waiting.saved = Some(Saved {
                        filing_failed: file(place, &conversation, &saved.session, &saved.goal),
                        ..saved
                    });
                    save(&path, &waiting)?;
                }
            } else {
                // One line ending, as `echo confirm` sends, is not part of the word.
                let typed = typed.strip_suffix('\n').unwrap_or(&typed);
                if typed.strip_suffix('\r').unwrap_or(typed) != "confirm" {
                    return Err("Type confirm to save the goal. Nothing saved.".into());
                }
                let current = Some(super::ModelHost::prompt_hash());
                if waiting
                    .steps
                    .iter()
                    .any(|s| matches!(s, Step::Send { prompt_hash, .. } if *prompt_hash != current))
                {
                    return Err(CHANGED.into());
                }
                let origin = waiting
                    .steps
                    .iter()
                    .rev()
                    .find_map(|s| match s {
                        Step::Send { by: Some(by), .. } => Some(record::Origin {
                            origin: "live".into(),
                            harness: Some(by.harness),
                            model: Some(by.model.clone()),
                            thinking: by.thinking.clone(),
                            prompt_hash: current.clone(),
                            transcripts: None,
                        }),
                        _ => None,
                    })
                    .or_else(|| model.as_ref().map(|m| m.origin.clone()))
                    .ok_or(
                        "No model made this goal's guess. Discard and think again. Nothing saved.",
                    )?;
                let board = conversation
                    .board()
                    .filter(|_| conversation.caught_up())
                    .ok_or("There is no goal to confirm yet. Nothing saved.")?;
                let goal = board
                    .goal()
                    .ok_or("There is no goal to confirm yet. Nothing saved.")?;
                if review(&conversation).map(|r| sha(&r.to_string())) != Some(review_sha256) {
                    return Err("The goal changed since the page showed it. Nothing saved.".into());
                }
                if conversation.presentation().is_some() {
                    return Err("The page has not shown this goal yet. Nothing saved.".into());
                }
                let sessions = place
                    .sessions
                    .clone()
                    .ok_or("There is no folder to save goals in. Nothing saved.")?;
                let affirmation = Affirmation::of(
                    &conversation,
                    board,
                    goal,
                    place.confirmation.clone().phone(),
                );
                let receipt = affirmation.confirmation.actor().and_then(|actor| {
                    crate::seed_me::Config::new(Some(sessions))
                        .confirm_as(affirmation.affirmed(), actor)
                })?;
                // Kept at once, so a run stopped from here on cannot save the goal twice: a
                // later confirm only finishes the filing.
                waiting.saved = Some(Saved {
                    goal: receipt.goal.clone(),
                    session: receipt.session.clone(),
                    filing_failed: Some("Tinkery stopped before filing the goal.".into()),
                    record_failed: Some("Tinkery stopped before writing the Think record.".into()),
                });
                save(&path, &waiting)?;
                let record_failed = place.records.as_ref().and_then(|root| {
                    super::goal_view::write_record(
                        root,
                        &origin,
                        &conversation,
                        &decisions,
                        &affirmation,
                        &receipt,
                        Some(place.repo),
                    )
                    .err()
                });
                waiting.saved = Some(Saved {
                    filing_failed: file(place, &conversation, &receipt.session, &receipt.goal),
                    goal: receipt.goal,
                    session: receipt.session,
                    record_failed,
                });
                save(&path, &waiting)?;
            }
        }
    }
    Ok(view(
        place,
        &words,
        &conversation,
        waiting.saved.as_ref(),
        model.as_ref(),
        thinking,
    ))
}

/// Rebuild Think from its recorded steps, calling no model.
fn replay(steps: &[Step]) -> Result<(Conversation, Vec<checks::Decision>), String> {
    let mut conversation = Conversation::default();
    let mut decisions = vec![];
    for step in steps {
        match step {
            Step::Send {
                at,
                words,
                request_key,
                replies,
                elapsed_ms,
                ..
            } => {
                conversation.at(Some(*at));
                let mut recorded = replies.iter();
                let (key, mut decision) = send(
                    &mut conversation,
                    words.as_deref(),
                    |_| Ok(()),
                    |kind, _, _| match recorded.next() {
                        Some(r) if r.request == kind => r.reply.clone(),
                        _ => Err(CHANGED.into()),
                    },
                )?;
                if key != *request_key || recorded.next().is_some() {
                    return Err(CHANGED.into());
                }
                decision.elapsed_ms = *elapsed_ms;
                decisions.push(decision);
            }
            Step::Skip { at } => {
                conversation.at(Some(*at));
                if !conversation.skip_focused() {
                    return Err(CHANGED.into());
                }
            }
            Step::Shown { at, revision } => {
                conversation.at(Some(*at));
                match conversation.presentation() {
                    Some(p) if p.revision() == *revision => conversation.presented(p),
                    _ => return Err(CHANGED.into()),
                }
            }
        }
    }
    Ok((conversation, decisions))
}

/// One reading of `words` (or a retry with none), as the screen's send makes it: stage, commit,
/// read, apply. A failed reading keeps the earlier guess and is recorded, not refused.
fn send(
    conversation: &mut Conversation,
    words: Option<&str>,
    check: impl FnOnce(&BoardRequest) -> Result<(), String>,
    call: impl FnMut(Request, Vec<u8>, String) -> Result<String, String>,
) -> Result<(String, checks::Decision), String> {
    let staged = conversation
        .stage(words.unwrap_or(""), false, false, vec![])
        .map_err(|()| CHANGED.to_owned())?;
    check(&staged.request)?;
    if staged.adds_words(conversation) {
        conversation.commit(&staged);
    }
    conversation.forget_changes();
    let key = checks::request_key(&staged.request);
    let (result, decision) = read(&staged.request, call);
    let _ = conversation.apply(staged.request, result);
    Ok((key, decision))
}

/// Refuse an answer or skip meant for a question that is no longer the one asked.
fn asked(conversation: &Conversation, question: &str) -> Result<(), String> {
    match conversation.focused_question() {
        Some(q) if q.id == question && conversation.caught_up() => Ok(()),
        _ => Err("That question is no longer the one asked. Nothing was sent.".into()),
    }
}

/// Everything a confirmed goal saves besides the person's own words, as the page must show it
/// before `confirm`: the goal, its parts, the other goals and later ideas, the open questions and
/// notes, the open choices and the other approaches. `None` until there is a goal to confirm.
fn review(conversation: &Conversation) -> Option<Value> {
    let board = conversation.board().filter(|_| conversation.caught_up())?;
    let goal = board.goal()?;
    let (unresolved, notes) = conversation.review_context();
    Some(json!({
        "goal": goal,
        "parts": board.parts,
        "other_goals": board.other_goals,
        "deferred": board.deferred,
        "open": unresolved.iter().map(|q| q.text.clone()).chain(notes).collect::<Vec<_>>(),
        "choices": board.decisions.iter().map(|d| json!({"text": d.text, "answers": d.answers})).collect::<Vec<_>>(),
        "approaches": board.alternatives.iter().map(super::board::Candidate::text).collect::<Vec<_>>(),
    }))
}

/// File the confirmed goal in the thought's own garden, with the words and the guesses shown.
fn file(place: &Place, conversation: &Conversation, session: &Path, goal: &str) -> Option<String> {
    let originals = conversation
        .sources()
        .iter()
        .map(|s| s.text.clone())
        .collect::<Vec<_>>();
    let readings = conversation.reading_context().presented_texts();
    place
        .wiki
        .file_goal(place.garden, session, goal, &originals, &readings)
        .err()
        .or_else(|| {
            // The goal is kept either way; a failed commit leaves it uncommitted on disk.
            place
                .wiki
                .commit(&format!("Gardens: a confirmed goal in {}", place.garden));
            None
        })
}

fn view(
    place: &Place,
    words: &str,
    conversation: &Conversation,
    saved: Option<&Saved>,
    model: Option<&Model>,
    thinking: bool,
) -> Value {
    let board = conversation.board();
    let answers = conversation
        .settled()
        .iter()
        .filter_map(|s| {
            let source = conversation.sources().iter().find(|x| x.id == s.source)?;
            Some(json!({"question": s.question.text, "words": source.text}))
        })
        .collect::<Vec<_>>();
    let review = review(conversation);
    json!({
        "garden": place.garden,
        "page": place.page,
        "words": words,
        "model": model.map(|m| &m.name),
        "harness": model.and_then(|m| m.origin.harness).map(crate::pi::Harness::label),
        "thinking": thinking,
        "answers": answers,
        "guess": board.map(|b| json!({
            "goal": b.goal(),
            "parts": b.parts,
            "other_goals": b.other_goals,
            "deferred": b.deferred,
        })),
        "show": conversation.presentation().map(|p| p.revision()),
        "question": conversation.focused_question().filter(|_| conversation.caught_up()).map(|q| json!({
            "id": q.id,
            "text": q.text,
            "suggestion": q.suggestion.as_ref().map(|s| json!({"answer": s.answer, "why": s.reason})),
        })),
        "failed": (!conversation.caught_up()).then(|| conversation.last_failure()).flatten(),
        "review_sha256": review.as_ref().map(|r| sha(&r.to_string())),
        "review": review,
        "saved": saved.map(|s| json!({
            "goal": s.goal,
            "garden": place.garden,
            "page": s.filing_failed.is_none().then(|| crate::seed_me::session_id(&s.session, &s.goal).ok().map(|session_id|
                WikiEntry::Goal { session_id, goal: s.goal.clone() }.filename())).flatten(),
            "filing_failed": s.filing_failed,
            "record_failed": s.record_failed,
        })),
    })
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn open_lock(waiting: &Path, id: &str) -> Result<File, String> {
    std::fs::create_dir_all(waiting)
        .map_err(|e| format!("Cannot keep this thought's questions: {e}"))?;
    // The lock file holds nothing; only the operating system's lock on it matters.
    #[allow(clippy::disallowed_methods)]
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(waiting.join(format!("{}.lock", &id[..32])))
        .map_err(|e| format!("Cannot keep this thought's questions: {e}"))
}

fn lock(waiting: &Path, id: &str) -> Result<File, String> {
    let file = open_lock(waiting, id)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err("Tinkery is already thinking about this thought. Nothing changed.".into())
        }
        Err(std::fs::TryLockError::Error(e)) => Err(format!("Cannot lock this thought: {e}")),
    }
}

/// Whether another run holds the thought now. Looking never waits for it.
fn locked(waiting: &Path, id: &str) -> Result<bool, String> {
    // Looking creates nothing: no lock file means no run holds the thought.
    #[allow(clippy::disallowed_methods)]
    let file = match File::open(waiting.join(format!("{}.lock", &id[..32]))) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("Cannot read this thought's questions: {e}")),
    };
    Ok(matches!(
        file.try_lock_shared(),
        Err(std::fs::TryLockError::WouldBlock)
    ))
}

/// Replace the waiting file whole, so a reader sees the old steps or the new ones.
fn save(path: &Path, waiting: &Waiting) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(waiting).map_err(|e| e.to_string())?;
    let dir = path
        .parent()
        .ok_or("No folder for this thought's questions")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .map_err(|e| format!("Cannot keep this thought's questions: {e}"))?;
    temp.write_all(&text)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| format!("Cannot keep this thought's questions: {e}"))?;
    temp.persist(path)
        .map_err(|e| format!("Cannot keep this thought's questions: {e}"))?;
    Ok(())
}

/// The model a step may ask: `host` with an allowance of its own, so a visit has no cap.
pub(crate) fn model(host: &super::ModelHost) -> Model<'static> {
    use super::BoardHost;
    let host = host.allowing(16);
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    Model {
        name: host.model().to_owned(),
        origin: host.origin(),
        call: Box::new(move |kind, input, prompt| host.complete(kind, input, prompt, &cancelled)),
    }
}
