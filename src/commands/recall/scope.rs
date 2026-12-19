//! Which transcripts and homes one `envai recall` may read: the Claude
//! profiles, Codex homes and Antigravity home in scope, each agent's account boundary being
//! its own scope module's in `core::recall`.

use std::path::{Path, PathBuf};

use crate::commands::app::App;
use crate::core::agent::AgentKind;
use crate::core::recall::searched::Searched;
use crate::core::recall::session;
use crate::core::recall::{self, CallerWhy, TranscriptRef};
use crate::core::registry::Registry;

/// What a lookup that found nothing adds when it kept to this folder. It is
/// said whether or not another folder holds the session, so it tells nothing
/// of one.
pub(super) fn only_here(everywhere: bool) -> &'static str {
    match everywhere {
        true => "",
        false => {
            "; only this folder's sessions were read, --everywhere reads this account's other folders too"
        }
    }
}

/// The Claude profiles, Codex homes and Antigravity home this call may
/// read, and the profile it speaks for.
pub(super) struct Homes {
    pub(super) caller: PathBuf,
    pub(super) why: CallerWhy,
    pub(super) claude: Vec<PathBuf>,
    pub(super) codex: Vec<PathBuf>,
    pub(super) antigravity: Vec<PathBuf>,
}

impl Homes {
    /// The line that says what this call searched.
    pub(super) fn searched(&self, home: &Path) -> String {
        Searched {
            caller: &self.caller,
            why: self.why,
            claude: &self.claude,
            codex: &self.codex,
            antigravity: &self.antigravity,
        }
        .line(home)
    }

    /// The homes a lookup of one session by its id may read: all of them.
    pub(super) fn sessions(&self) -> session::Homes<'_> {
        session::Homes {
            claude: &self.claude,
            codex: &self.codex,
            antigravity: &self.antigravity,
        }
    }
}

pub(super) fn homes_in_scope(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&Path>,
) -> Homes {
    let (paths, cwd) = (&app.paths, &app.cwd);
    let (caller, why) = recall::caller_of(registry, paths, cwd, claude_config_dir);
    let codex_named = app.named_by(AgentKind::Codex);
    Homes {
        claude: recall::scoped_profiles(registry, paths, cwd, claude_config_dir),
        codex: recall::codex_homes_in_scope(registry, paths, cwd, &caller, codex_named.as_deref()),
        antigravity: recall::antigravity_homes_in_scope(&paths.home, &caller),
        caller,
        why,
    }
}

/// Claude transcripts and Codex rollouts this call may read, newest first,
/// each under an address no other of them has.
pub(crate) fn in_scope(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&Path>,
    everywhere: bool,
) -> Vec<TranscriptRef> {
    let homes = homes_in_scope(app, registry, claude_config_dir);
    transcripts_of(app, &homes, everywhere)
}

/// The transcripts and rollouts of `homes` (see `in_scope`).
pub(super) fn transcripts_of(app: &App, homes: &Homes, everywhere: bool) -> Vec<TranscriptRef> {
    let (paths, cwd) = (&app.paths, &app.cwd);
    let cache_dir = paths.recall_cache_dir();
    let mut found = recall::transcripts_in_scope(&homes.claude, cwd, everywhere, &cache_dir);
    found.extend(recall::rollouts_in_scope(
        &homes.codex,
        cwd,
        everywhere,
        &cache_dir,
    ));
    found.extend(recall::conversations_in_scope(
        &homes.antigravity,
        cwd,
        everywhere,
        &cache_dir,
    ));
    found.sort_by_key(|t| (std::cmp::Reverse(t.modified), t.path.clone()));
    recall::make_unique(&mut found);
    found
}
