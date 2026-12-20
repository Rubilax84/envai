//! `envai recall --session <id>`: the session's latest entries, or with
//! words a search of that session alone. Only its own files are read; one
//! outside the scope is not found, the same as one that never was.

use anyhow::{Result, bail};

use super::scope::{Homes, only_here};
use crate::commands::app::App;
use crate::core::recall::antigravity_scope::CONVERSATIONS_WALKED;
use crate::core::recall::codex_scope::ROLLOUTS_WALKED;
use crate::core::recall::folder::ThisFolder;
use crate::core::recall::session::{self, Lookup, Session};
use crate::core::recall::{self, Narrow};

pub(super) fn run(
    app: &App,
    homes: &Homes,
    id: &str,
    query: &str,
    limit: usize,
    everywhere: bool,
    compact: bool,
) -> Result<()> {
    let has_words = !query.trim().is_empty();
    if compact && !has_words {
        bail!("--compact --session requires search words");
    }
    let session = named(app, homes, id, everywhere)?;
    if has_words {
        return super::search_mode(
            app,
            &session.transcripts,
            query,
            limit,
            &Narrow::default(),
            compact,
        );
    }
    let (entries, total) = session::last_entries(&session, limit)?;
    println!("{}", recall::render::listed(&session, &entries, total));
    Ok(())
}

/// The one session `id` names among `homes`, of this folder unless asked
/// for `everywhere`; none, or several, fails saying so.
pub(super) fn named(app: &App, homes: &Homes, id: &str, everywhere: bool) -> Result<Session> {
    let folder = (!everywhere).then(|| ThisFolder::new(&app.cwd));
    match session::find(homes.sessions(), id, folder.as_ref())? {
        Lookup::Found(session) => Ok(session),
        Lookup::Ambiguous(sessions) => bail!("{}", recall::render::candidates(id, &sessions)),
        Lookup::Missing => bail!("{}{}", missing(id), only_here(everywhere)),
    }
}

/// Codex keeps its sessions by day and Antigravity in one folder each, so
/// only the newest of either are walked.
fn missing(id: &str) -> String {
    format!(
        "no session {id} in this account's transcripts (of Codex, only the newest {ROLLOUTS_WALKED} sessions are searched; of Antigravity, the newest {CONVERSATIONS_WALKED})"
    )
}
