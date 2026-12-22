//! The dashboard as the screen shows it. Drawing reads the state through
//! this type and cannot change it; a key changes it through `Dashboard`.

use std::cell::Cell;
use std::path::Path;

use ratatui::Frame;

use super::skin::Look;
use super::{Dashboard, Mode, Rows, Seen};

pub(super) struct Screen<'a> {
    pub rows: &'a Rows,
    pub seen: &'a Seen,
    pub mode: &'a Mode,
    pub message: &'a Option<Result<String, String>>,
    pub home: &'a Path,
    pub look: &'a Look,
    /// How far the details are scrolled; drawing holds it to what there is.
    pub scroll: &'a Cell<u16>,
}

impl<'a> Screen<'a> {
    /// While the skins are open the selected one is what all is drawn in.
    fn of(dashboard: &'a Dashboard) -> Self {
        let (look, scroll) = match &dashboard.mode {
            Mode::Skins(open) => (&open.look, &open.scroll),
            _ => (&dashboard.look, &dashboard.rows.scroll),
        };
        Self {
            rows: &dashboard.rows,
            seen: &dashboard.seen,
            mode: &dashboard.mode,
            message: &dashboard.message,
            home: &dashboard.home,
            look,
            scroll,
        }
    }
}

impl Dashboard {
    pub fn draw(&self, frame: &mut Frame) {
        Screen::of(self).draw(frame);
    }
}
