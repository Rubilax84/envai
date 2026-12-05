//! Whether a newer codeglance is out, for the dashboard to offer: asked of
//! crates.io once a day beside the screen, as envai asks about itself.

use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

use super::app::App;
use super::codeglance;
use crate::core::codeglance::{crates::CratesIo, known as known_newest};
use crate::core::newest::is_silenced;
use crate::core::release::Version;

/// What was learnt before. Nobody waits for a network to see their profiles.
pub fn known(app: &App) -> Option<Version> {
    let newest = || known_newest(&app.paths).newest();
    (!is_silenced()).then(newest).flatten()
}

/// Asks beside the dashboard, once a day, and answers when it knows; only
/// where codeglance is installed, since nothing is offered for one that is not.
pub fn watch(app: &App) -> Receiver<Version> {
    if is_silenced() || codeglance::program(app).is_none() {
        return channel().1;
    }
    known_newest(&app.paths).watch(CratesIo::default(), SystemTime::now(), |_| true)
}
