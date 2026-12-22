//! The board the agents working in the folder the person is in share, as
//! codeglance shows it: who is there, which files each claimed, what they
//! noted. Read again while it is open; Esc closes it.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::next::Next;
use super::paint::Paint;
use super::panel::centred;
use super::screen::Screen;
use super::{Dashboard, Mode};
use crate::core::fsutil::tilde;

/// The headings codeglance starts its parts with.
const HEADINGS: [&str; 3] = ["At the board now", "Claimed:", "New:"];
/// As wide as a board line usually is, where the screen allows.
const WIDTH: u16 = 90;
/// The borders and the padding beside the text.
const AROUND: u16 = 4;
const BORDERS: u16 = 2;
/// The last line, said with what others wrote.
const ORIENTATION: &str = "What other agents wrote here";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub dir: PathBuf,
    /// What codeglance said, or why it could not; nothing before it is asked.
    pub said: Option<Result<String, String>>,
}

impl Board {
    pub fn of(dir: PathBuf) -> Self {
        Self { dir, said: None }
    }

    /// Esc closes it; every other key leaves it open.
    pub(super) fn press(self, key: KeyCode) -> Next {
        match key {
            KeyCode::Esc => Next::default(),
            _ => Next::to(Mode::Board(self)),
        }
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

impl Screen<'_> {
    pub(super) fn draw_board(&self, board: &Board, frame: &mut Frame, body: Rect) {
        let lines: Vec<Line<'static>> = match &board.said {
            None => vec![Line::raw("Reading the board…").fg(self.look.paint.label())],
            Some(Err(why)) => vec![Line::raw(why.clone()).fg(self.look.paint.clay())],
            Some(Ok(said)) => said
                .lines()
                .map(|line| styled(line, &self.look.paint))
                .collect(),
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(self.look.paint.accent()))
            .padding(Padding::horizontal(1))
            .title(Line::from(format!(" Board of {} ", tilde(&board.dir, self.home))).bold());
        let text = Paragraph::new(lines).wrap(Wrap { trim: false });
        let width = WIDTH.min(body.width.saturating_sub(2));
        let inside = width.saturating_sub(AROUND);
        let height = (text.line_count(inside) as u16).saturating_add(BORDERS);
        let area = centred(body, width, height.min(body.height));
        super::view::clear(frame, area, &self.look.paint);
        frame.render_widget(text.block(block), area);
    }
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
