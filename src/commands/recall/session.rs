//! `envai recall --session <id>`: the session's latest entries, or with
//! words a search of that session alone. Only its own files are read; one
//! outside the scope is not found, the same as one that never was.

use anyhow::{Result, bail};

use super::scope::Homes;
use crate::commands::app::App;
use crate::core::recall::antigravity_scope::CONVERSATIONS_WALKED;
use crate::core::recall::codex_scope::ROLLOUTS_WALKED;
use crate::core::recall::session::{self, Lookup, Session};
use crate::core::recall::{self, Narrow};

pub(super) fn run(app: &App, homes: &Homes, id: &str, query: &str, limit: usize) -> Result<()> {
    let session = named(homes, id)?;
    if !query.trim().is_empty() {
        return super::search(app, &session.transcripts, query, limit, &Narrow::default());
    }
    let (entries, total) = session::last_entries(&session, limit)?;
    println!("{}", recall::render::listed(&session, &entries, total));
    Ok(())
}

/// The one session `id` names among `homes`; none, or several, fails
/// saying so.
pub(super) fn named(homes: &Homes, id: &str) -> Result<Session> {
    match session::find(homes.sessions(), id)? {
        Lookup::Found(session) => Ok(session),
        Lookup::Ambiguous(sessions) => bail!("{}", recall::render::candidates(id, &sessions)),
        Lookup::Missing => bail!("{}", missing(id)),
    }
}

/// Codex keeps its sessions by day and Antigravity in one folder each, so
/// only the newest of either are walked.
fn missing(id: &str) -> String {
    format!(
        "no session {id} in this account's transcripts (of Codex, only the newest {ROLLOUTS_WALKED} sessions are searched; of Antigravity, the newest {CONVERSATIONS_WALKED})"
    )
}
