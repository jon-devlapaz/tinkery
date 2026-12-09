//! The phone’s Shape command accepts a filed goal, never a private session path.

use crate::shape::command::{self, Action};

/// Shape a filed goal in the launch project. Resolve its ledger identity anew for each
/// action. Showing never calls a model or changes the session; no action starts work.
pub fn garden(
    launch: &crate::launch::Launch,
    args: &[String],
    input: impl std::io::Read,
) -> Result<serde_json::Value, String> {
    use crate::project_wiki::ProjectWiki;
    use std::io::Read;
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let [garden, page, action @ ..] = args.as_slice() else {
        return Err(crate::launch::SEED_USAGE.into());
    };
    let repo = launch
        .repo
        .as_ref()
        .ok_or("Open Shape in the goal's Git project.")?;
    let wiki = ProjectWiki::from_repo(repo)?;
    let Some(entry @ crate::project_wiki::WikiEntry::Goal { .. }) = wiki
        .entries(garden)?
        .items
        .into_iter()
        .find(|entry| entry.filename() == *page)
    else {
        return Err("This page is not a saved goal.".into());
    };
    let ids =
        crate::tend::scan(launch.roots.sessions.as_ref().map_err(Clone::clone)?)?.identities();
    let session = &crate::tend::filed_session(&entry, &ids)
        .ok_or("No unique private session matches this goal.")?
        .path;
    let agent = launch.shape_agent.as_deref();
    if action != ["show"] {
        if !launch.declared {
            return Err("A Shape step needs --operator human|agent.".into());
        }
        let (step, token) = match action {
            ["look", token] => (Action::Look, *token),
            ["delegate", token] => (Action::Delegate, *token),
            ["answer", token] => {
                let mut words = String::new();
                input
                    .take(131073)
                    .read_to_string(&mut words)
                    .map_err(|_| "Cannot read your answer.")?;
                if words.len() > 131072 {
                    return Err("The answer is too long. Nothing was sent.".into());
                }
                (Action::Answer(words), *token)
            }
            ["confirm", sha] => (Action::Confirm((*sha).into()), *sha),
            _ => return Err(crate::launch::SEED_USAGE.into()),
        };
        command::step_seen(session, agent, &launch.confirmation, step, Some(token))?;
    }
    command::show_scoped(session, agent.map(|a| (a, &launch.confirmation)))
}
