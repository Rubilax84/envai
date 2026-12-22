//! The dashboard as the screen shows it. Drawing reads the state through
//! this type and cannot change it; a key changes it through `Dashboard`.

use std::path::Path;

use ratatui::Frame;

use super::paint::Paint;
use super::{Dashboard, Mode, Rows, Seen};

pub(super) struct Screen<'a> {
    pub rows: &'a Rows,
    pub seen: &'a Seen,
    pub mode: &'a Mode,
    pub message: &'a Option<Result<String, String>>,
    pub home: &'a Path,
    pub paint: &'a Paint,
}

impl<'a> Screen<'a> {
    fn of(dashboard: &'a Dashboard) -> Self {
        Self {
            rows: &dashboard.rows,
            seen: &dashboard.seen,
            mode: &dashboard.mode,
            message: &dashboard.message,
            home: &dashboard.home,
            paint: &dashboard.paint,
        }
    }
}

impl Dashboard {
    pub fn draw(&self, frame: &mut Frame) {
        Screen::of(self).draw(frame);
    }
}
