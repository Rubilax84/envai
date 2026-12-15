//! `envai recall --stats`: each Claude profile in this call's scope, with
//! the lookups its sessions made in the window. The profiles and folders are
//! a search's (the account boundary holds); only counts are printed.

use std::time::SystemTime;

use anyhow::Result;

use super::scope;
use crate::commands::RecallArgs;
use crate::commands::app::App;
use crate::core::fsutil::tilde;
use crate::core::recall::usage::{self, Usage};
use crate::core::recall::{self, Since};

/// The window when no `--since` is given.
const WEEK: &str = "7d";

pub(super) fn run(app: &App, args: &RecallArgs) -> Result<()> {
    let since = Since::parse(args.since.as_deref().unwrap_or(WEEK), SystemTime::now())?;
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let homes = scope::homes_in_scope(app, &registry, claude_config_dir.as_deref());
    let transcripts = recall::transcripts_in_scope(
        &homes.claude,
        &app.cwd,
        args.everywhere,
        &app.paths.recall_cache_dir(),
    );
    let profiles = app.profiles()?;
    let place = match args.everywhere {
        true => "every folder",
        false => "this folder",
    };
    println!("recall lookups since {} UTC, {place}:", since.minute());
    for (home, usage) in usage::tally(&homes.claude, &transcripts, &since) {
        let name = match profiles.at(&home) {
            Some(profile) => profile.name.clone(),
            None => tilde(&home, app.home()),
        };
        println!("  {}", line(&name, &usage));
    }
    if homes.claude.is_empty() {
        println!("  no Claude profile in scope");
    }
    Ok(())
}

/// `main: 12 in 3 of 40 sessions, 1 of 9 subagents (search 8, show 3, commit 0, handoff 1)`.
fn line(name: &str, usage: &Usage) -> String {
    match usage.calls() {
        0 => format!(
            "{name}: none in {} sessions, {} subagents",
            usage.sessions, usage.subagents
        ),
        calls => format!(
            "{name}: {calls} in {} of {} sessions, {} of {} subagents \
             (search {}, show {}, commit {}, handoff {})",
            usage.sessions_calling,
            usage.sessions,
            usage.subagents_calling,
            usage.subagents,
            usage.search,
            usage.show,
            usage.commit,
            usage.handoff
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_with_lookups_names_each_kind() {
        let usage = Usage {
            search: 8,
            show: 3,
            handoff: 1,
            sessions: 40,
            sessions_calling: 3,
            subagents: 9,
            subagents_calling: 1,
            ..Usage::default()
        };
        assert_eq!(
            line("main", &usage),
            "main: 12 in 3 of 40 sessions, 1 of 9 subagents \
             (search 8, show 3, commit 0, handoff 1)"
        );
    }

    #[test]
    fn a_profile_without_lookups_says_none() {
        let usage = Usage {
            sessions: 13,
            subagents: 56,
            ..Usage::default()
        };
        assert_eq!(
            line("work", &usage),
            "work: none in 13 sessions, 56 subagents"
        );
    }
}
