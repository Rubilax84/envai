//! Which list of profiles the watch on this computer was set up for. There
//! is one watch, and `ENVAI_DIR` gives a person more than one list: the one
//! it was set up for changes it and turns it off, another leaves it as it is.

use std::path::PathBuf;

use anyhow::{Result, bail};

use super::setup::service;
use crate::commands::app::App;
use crate::ui::watch as said;

/// The variable that moves the list, as the watch's unit keeps it.
pub(super) const LIST: &str = "ENVAI_DIR";

/// A list the watch was set up for that is not this one.
pub(super) struct Another {
    /// Where it was moved to; none for the person's usual one.
    moved: Option<PathBuf>,
}

/// None where the watch is this list's, or there is none, or the folder of
/// the list it was set up for is gone, so nobody can turn it off there.
pub(super) fn another(app: &App) -> Option<Another> {
    let service = service(app);
    service.installed_binary()?;
    let moved = service.installed_env(LIST).map(PathBuf::from);
    let gone = moved.as_ref().is_some_and(|dir| !dir.is_dir());
    (!gone && !app.paths.is_list_in(moved.as_deref())).then_some(Another { moved })
}

/// Fails, saying where to turn it off, where the watch is another list's.
pub(super) fn refuse_anothers(app: &App) -> Result<()> {
    match another(app) {
        Some(another) => bail!(said::anothers(another.moved.as_deref())),
        None => Ok(()),
    }
}

/// The envai this list's watch starts; none where it has none.
pub(super) fn installed(app: &App) -> Option<PathBuf> {
    match another(app) {
        Some(_) => None,
        None => service(app).installed_binary(),
    }
}
