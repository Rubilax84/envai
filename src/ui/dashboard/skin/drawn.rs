//! For the tests: the screens `tests/goldens` keeps, drawn in any skin.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

use super::{Look, SKINS, Skin, ribbon};
use crate::core::profile::Profile;
use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::tones::Role;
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

/// The board in all colours, without the message that ends by itself.
pub(super) fn on(name: &str, skin: &'static Skin) -> Dashboard {
    let mut board = board(name, skin, Depth::True);
    board.message = None;
    board
}

pub(super) fn text(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    lines(&draw(board, size))
}

/// Its rows, the blanks that hold words together made plain.
pub(super) fn lines(buffer: &Buffer) -> Vec<String> {
    let rows = rows(buffer).into_iter();
    rows.map(|row| row.replace('\u{a0}', " ")).collect()
}

/// The row that has `words`, and where in it they begin.
pub(super) fn find(buffer: &Buffer, words: &str) -> Option<(u16, u16)> {
    lines(buffer).iter().zip(0..).find_map(|(row, y)| {
        let at = row.find(words)?;
        Some((row[..at].chars().count() as u16, y))
    })
}

pub(in crate::ui::dashboard) fn colour_of(buffer: &Buffer, words: &str) -> Color {
    let at = find(buffer, words);
    buffer[at.unwrap_or_else(|| panic!("no {words}"))].fg
}

pub(super) fn role(board: &Dashboard, role: Role) -> Color {
    board.look.paint.role(role)
}

/// `board` with this many profiles and none of its own.
pub(in crate::ui::dashboard) fn with_profiles(
    mut board: Dashboard,
    count: usize,
    selected: usize,
) -> Dashboard {
    let like = board.rows.profiles[0].clone();
    board.rows.profiles = (0..count)
        .map(|n| Profile {
            name: format!("client-{n:02}"),
            home: format!("/made/up/{n}").into(),
            ..like.clone()
        })
        .collect();
    board.rows.offered.clear();
    board.rows.selected = selected;
    board
}

/// The rows the profiles' names stand on.
pub(super) fn named(shown: &[String]) -> Vec<usize> {
    let has = |row: &String| row.contains("client-") && !row.contains("essions of");
    (0..shown.len()).filter(|n| has(&shown[*n])).collect()
}

pub(super) fn rooms_of(board: &mut Dashboard) -> &mut Vec<RoomSummary> {
    board.seen.rooms.rows.as_mut().unwrap()
}

/// Words that carry codes of the terminal, in every place others write in.
pub(super) mod foul_words {
    use super::*;
    use crate::core::text::printable;

    const RAW: &str = "a\u{1b}[31mb\u{7}c";

    /// As they are, but what turns the text round, which reading takes out.
    pub(in crate::ui::dashboard::skin) fn put_in(board: &mut Dashboard) {
        let read = printable("d\u{202e}e");
        for room in rooms_of(board) {
            room.name = RAW.into();
            if let Ok(details) = &mut room.details {
                details.decision = Some(format!("{RAW} {read}"));
            }
        }
        let home = board.rows.current().unwrap().home.clone();
        for talk in board.seen.recent.get_mut(&home).unwrap() {
            talk.title = format!("title {RAW} {read}");
            talk.folder = format!("/made/{RAW}\u{202e}").into();
        }
    }

    pub(in crate::ui::dashboard::skin) fn assert_harmless(drawn: &Buffer) {
        let bad = |c: char| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c);
        for words in ["a[31mbc", "title a[31mbc", "/made/a�[31mb�c�"] {
            assert!(find(drawn, words).is_some(), "{words} is drawn");
        }
        let mut cells = drawn.content.iter();
        assert!(!cells.any(|cell| cell.symbol().contains(bad)));
    }
}
