//! The dashboard as the screen shows it. Drawing reads the state through
//! this type and cannot change it; a key changes it through `Dashboard`.

use std::path::Path;

use ratatui::Frame;

use super::page::Page;
use super::skin::Look;
use super::{Dashboard, Mode, Rows, Seen, switch};

pub(super) struct Screen<'a> {
    pub rows: &'a Rows,
    pub seen: &'a Seen,
    pub mode: &'a Mode,
    pub message: &'a Option<Result<String, String>>,
    pub home: &'a Path,
    pub look: &'a Look,
}

impl<'a> Screen<'a> {
    /// While the skins are open the selected one is what all is drawn in.
    pub(super) fn of(dashboard: &'a Dashboard) -> Self {
        let look = match dashboard.mode.front() {
            Mode::Skins(open) => &open.look,
            _ => &dashboard.look,
        };
        Self {
            rows: &dashboard.rows,
            seen: &dashboard.seen,
            mode: &dashboard.mode,
            message: &dashboard.message,
            home: &dashboard.home,
            look,
        }
    }

    pub(super) fn page(&self) -> Option<Page> {
        Page::of(self.mode)
    }

    /// Whether the keys of the other pages work where one is.
    pub(super) fn switches(&self) -> bool {
        switch::works_in(self.mode)
    }
}

impl Dashboard {
    pub fn draw(&self, frame: &mut Frame) {
        Screen::of(self).draw(frame);
    }
}
