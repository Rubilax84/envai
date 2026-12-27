//! The board the agents working in the folder the person is in share, as
//! codeglance shows it: who is there, which files each claimed, what they
//! noted. Read again while it is open, and scrolled where it is long.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::next::Next;
use super::paint::Paint;
use super::screen::Screen;
use super::scroll::Scroll;
use super::sheet::Sheet;
use super::{Dashboard, Mode};
use crate::core::fsutil::tilde;

/// The headings codeglance starts its parts with.
const HEADINGS: [&str; 3] = ["At the board now", "Claimed:", "New:"];
/// As wide as a board line usually is, where the screen allows.
const WIDTH: u16 = 90;
/// The last line, said with what others wrote.
const ORIENTATION: &str = "What other agents wrote here";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub dir: PathBuf,
    /// What codeglance said, or why it could not; nothing before it is asked.
    pub said: Option<Result<String, String>>,
    scroll: Scroll,
}

impl Board {
    pub fn of(dir: PathBuf) -> Self {
        Self {
            dir,
            said: None,
            scroll: Scroll::default(),
        }
    }

    pub(super) fn press(self, key: KeyCode) -> Next {
        if matches!(key, KeyCode::Esc | KeyCode::Char('q')) {
            return Next::default();
        }
        self.scroll.press(key);
        Next::to(Mode::Board(self))
    }
}

impl Dashboard {
    /// The folder whose board is to be read: once when it opens, and again
    /// when `stale`.
    pub fn board_due(&self, stale: bool) -> Option<PathBuf> {
        match &self.mode {
            Mode::Board(board) if stale || board.said.is_none() => Some(board.dir.clone()),
            _ => None,
        }
    }

    /// The board of `dir`, where it is the one still open.
    pub fn show_board(&mut self, dir: &Path, said: Result<String, String>) {
        if let Mode::Board(board) = &mut self.mode
            && board.dir == dir
        {
            board.said = Some(said);
        }
    }
}

pub(super) fn draw(board: &Board, screen: &Screen, frame: &mut Frame, body: Rect) {
    let lines: Vec<Line<'static>> = match &board.said {
        None => vec![Line::raw("Reading the board…").fg(screen.look.paint.label())],
        Some(Err(why)) => vec![Line::raw(why.clone()).fg(screen.look.paint.clay())],
        Some(Ok(said)) => said
            .lines()
            .map(|line| styled(line, &screen.look.paint))
            .collect(),
    };
    let sheet = Sheet {
        title: Line::from(format!(" Board of {} ", tilde(&board.dir, screen.home))).bold(),
        colour: screen.look.paint.accent(),
        paint: &screen.look.paint,
        width: WIDTH,
    };
    sheet.draw(lines, &board.scroll, frame, body);
}

fn styled(line: &str, paint: &Paint) -> Line<'static> {
    let line = Line::raw(line.to_owned());
    if HEADINGS
        .iter()
        .any(|heading| line.to_string().starts_with(heading))
    {
        line.bold()
    } else if line.to_string().starts_with(ORIENTATION) {
        line.fg(paint.label())
    } else {
        line
    }
}
