//! The decision that holds, on a page that scrolls, over the rooms it was
//! asked from.

use std::cell::Cell;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, Wrap};

use super::next::Next;
use super::paint::Paint;
use super::rooms_view::{inside, page_of_rooms};
use super::tones::Role;
use super::{Mode, RoomsView};
use crate::core::text::printable_text;
use crate::ui::wrapped::marked;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionPage {
    /// The room it was asked of, which need not be the one that decided.
    room: String,
    /// Safe to print.
    text: String,
    /// The first line shown. Drawing brings it back to the last that leaves
    /// no empty line.
    top: Cell<usize>,
    /// Lines there was room for when it was last drawn.
    height: Cell<usize>,
    /// What one comes back to.
    pub(super) view: RoomsView,
}

impl DecisionPage {
    pub(super) fn new(room: &str, text: &str, view: RoomsView) -> Self {
        Self {
            room: room.into(),
            text: printable_text(text),
            top: Cell::new(0),
            height: Cell::new(1),
            view,
        }
    }

    pub(super) fn press(self, key: KeyCode) -> Next {
        let top = self.top.get();
        let page = self.height.get();
        self.top.set(match key {
            KeyCode::Char('q') => return Next::default(),
            KeyCode::Esc => return Next::to(Mode::Rooms(self.view)),
            KeyCode::Up => top.saturating_sub(1),
            KeyCode::Down => top.saturating_add(1),
            KeyCode::PageUp => top.saturating_sub(page),
            KeyCode::PageDown => top.saturating_add(page),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => top,
        });
        Next::to(Mode::Decision(self))
    }

    pub(super) fn draw(&self, paint: &Paint, frame: &mut Frame, body: Rect) {
        let area = inside(body);
        let shown = marked(&self.text, area.width.into());
        let lines = shown.lines().map(Line::raw);
        let text = Paragraph::new(Text::from_iter(lines)).wrap(Wrap { trim: false });
        let height = usize::from(area.height);
        // A place in the text is told to the screen in 16 bits.
        let most = text.line_count(area.width).min(u16::MAX.into());
        let last = most.saturating_sub(height);
        let top = self.top.get().min(last);
        self.top.set(top);
        self.height.set(height.max(1));
        let percent = (100 * top).checked_div(last).unwrap_or(100);
        let title = format!(" Rooms / {} · decision · {percent}% ", self.room);
        page_of_rooms(title, paint, frame, body);
        let text = text.fg(paint.role(Role::Text)).scroll((top as u16, 0));
        frame.render_widget(text, area);
    }
}
