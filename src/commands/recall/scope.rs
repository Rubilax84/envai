//! Which transcripts and homes one `envai recall` may read: the Claude
//! profiles and Codex homes in scope, each agent's account boundary being
//! its own scope module's in `core::recall`.

use std::path::{Path, PathBuf};

use crate::commands::app::App;
use crate::core::agent::AgentKind;
use crate::core::recall::{self, TranscriptRef};
use crate::core::registry::Registry;

/// The Claude profiles and Codex homes this call may read.
pub(super) struct Homes {
    pub(super) claude: Vec<PathBuf>,
    pub(super) codex: Vec<PathBuf>,
}

pub(super) fn homes_in_scope(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&Path>,
) -> Homes {
    let (paths, cwd) = (&app.paths, &app.cwd);
    let caller = recall::caller_profile_of(registry, paths, cwd, claude_config_dir);
    let codex_named = app.named_by(AgentKind::Codex);
    Homes {
        claude: recall::scoped_profiles(registry, paths, cwd, claude_config_dir),
        codex: recall::codex_homes_in_scope(registry, paths, cwd, &caller, codex_named.as_deref()),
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
    let (paths, cwd) = (&app.paths, &app.cwd);
    let Homes {
        claude: profiles,
        codex: codex_homes,
    } = homes_in_scope(app, registry, claude_config_dir);
    let cache_dir = paths.recall_cache_dir();
    let mut found = recall::transcripts_in_scope(&profiles, cwd, everywhere, &cache_dir);
    found.extend(recall::rollouts_in_scope(
        &codex_homes,
        cwd,
        everywhere,
        &cache_dir,
    ));
    found.sort_by_key(|t| (std::cmp::Reverse(t.modified), t.path.clone()));
    recall::make_unique(&mut found);
    found
}
