//! The folder's earlier sessions for a Claude with walls, before it starts:
//! the copies it may read where the person said so, and none otherwise.

use std::path::Path;

use anyhow::Result;

use super::app::App;
use crate::core::nest::Nest;
use crate::core::recall::{self, earlier};

/// A Claude starts either way: without the copies it only knows less.
pub fn keep_current(app: &App, nest: &Nest) {
    if let Err(error) = try_keep(app, nest) {
        eprintln!("envai: the earlier sessions were not copied for this one: {error:#}");
    }
}

fn try_keep(app: &App, nest: &Nest) -> Result<()> {
    let profile = nest.profile();
    let place = earlier::place(&app.paths, nest.root(), &profile);
    if !app.record(nest)?.config.gives_earlier() {
        earlier::forget(&place);
        return Ok(());
    }
    let sessions = sessions_of(app, nest.root(), &profile)?;
    earlier::keep(&app.paths, &place, &sessions)
}

/// Those a recall from this profile reads, and of them the ones held in the
/// folder itself: it may name worktrees elsewhere, and what it names there a
/// session inside the walls could have written.
fn sessions_of(app: &App, root: &Path, profile: &Path) -> Result<Vec<recall::TranscriptRef>> {
    let registry = app.store.load()?;
    let profiles = recall::scoped_profiles(&registry, &app.paths, root, Some(profile));
    let cache_dir = app.paths.recall_cache_dir();
    let mut sessions = recall::transcripts_inside(&profiles, root, &cache_dir);
    recall::make_unique(&mut sessions);
    Ok(sessions)
}
