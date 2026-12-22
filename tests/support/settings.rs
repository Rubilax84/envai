//! The settings page of the dashboard, walked by the names on its rows.

use envai::ui::dashboard::{Dashboard, Mode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{Char, Down, Enter};

/// Wide and high enough for all of it.
const SIZE: (u16, u16) = (140, 60);
const ROWS: usize = 24;

pub fn shown(board: &Dashboard) -> String {
    let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let rows = terminal.backend().buffer().content.chunks(SIZE.0.into());
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
        .collect()
}

/// The row the person is on: its name, its value and what it does.
pub fn row(board: &Dashboard) -> String {
    let page = shown(board);
    let row = page.lines().find_map(|line| line.split_once("│▌ "));
    row.unwrap_or_else(|| panic!("{page}")).1.to_owned()
}

/// Opens the settings and stands on the row of this name; false where there
/// is none.
pub fn goes_to(board: &mut Dashboard, name: &str) -> bool {
    assert_eq!(board.mode, Mode::Browse);
    assert_eq!(board.press(Char(',')), None);
    for _ in 0..ROWS {
        if row(board).starts_with(&format!("{name}  ")) {
            return true;
        }
        board.press(Down);
    }
    false
}

/// Enter on the row of this name.
pub fn change(board: &mut Dashboard, name: &str) -> Option<envai::ui::dashboard::Action> {
    assert!(goes_to(board, name), "{name}\n{}", shown(board));
    board.press(Enter)
}
