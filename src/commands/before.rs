//! What a person at the terminal is told right before an agent starts, on
//! every path a start takes.

use super::app::App;
use super::exposure::Start;
use super::{autorun, exposure};

pub fn tell(app: &App, start: &Start) {
    exposure::tell(app, start);
    autorun::tell(app, start.cwd);
}
