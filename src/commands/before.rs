//! What a person at the terminal is told right before an agent starts, on
//! every path a start takes.

use std::ffi::OsString;

use super::app::App;
use super::exposure::Start;
use super::{autorun, exposure, watch};

/// `args` are what the agent is started with.
pub fn tell(app: &App, start: &Start, args: &[OsString]) {
    watch::tell_moved(app, start.profile, args);
    exposure::tell(app, start);
    autorun::tell(app, start.cwd);
}
