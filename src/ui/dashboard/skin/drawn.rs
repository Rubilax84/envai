//! For the tests: the screens `tests/goldens` keeps, drawn in any skin.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

use super::{Look, SKINS, Skin, ribbon};
use crate::ui::dashboard::{Dashboard, Depth};

/// The name the screens call the library by.
mod envai {
    pub use crate::{core, ui};
}
#[path = "../../../../tests/goldens/boards.rs"]
#[allow(dead_code, reason = "the sizes they are kept at are the goldens' own")]
pub(super) mod boards;

/// A list one can choose from: the first skin and the one of another shape.
pub(crate) static BOTH: &[&Skin] = &[SKINS[0], &ribbon::SKIN];

/// The skins a contract binds.
pub(in crate::ui::dashboard) fn every_skin() -> impl Iterator<Item = &'static Skin> {
    SKINS.iter().copied().chain([&ribbon::SKIN])
}

/// The board of this name in `skin`, with another to choose beside it.
pub(in crate::ui::dashboard) fn board(name: &str, skin: &'static Skin, depth: Depth) -> Dashboard {
    let board = boards::ALL.iter().find(|board| board.name == name);
    let mut dashboard = (board.unwrap().make)(&boards::Place::new());
    dashboard.wear(Look::new(BOTH, skin, depth));
    dashboard
}

pub(in crate::ui::dashboard) fn draw(dashboard: &Dashboard, (width, height): (u16, u16)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| dashboard.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

/// Its rows as text.
pub(in crate::ui::dashboard) fn rows(buffer: &Buffer) -> Vec<String> {
    let rows = buffer.content.chunks(buffer.area.width.into());
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}
