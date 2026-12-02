//! The screen as the dashboard hands it to another program.

use std::io::{self, Write};

use ratatui::crossterm::cursor::MoveTo;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{Clear, ClearType};

/// Leaves the screen empty with the cursor at its top. Claude moves the
/// cursor past a space instead of printing one, so whatever was on the screen
/// shows through its words; and a terminal such as macOS Terminal may keep
/// the dashboard on the screen it goes back to.
pub fn blank(out: &mut impl Write) -> io::Result<()> {
    execute!(out, Clear(ClearType::All), MoveTo(0, 0))
}
