//! The newest rooms side by side: whose turn it is where one is open, and
//! what was decided where it is over.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::ornament::OFF;
use super::panel;
use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::rooms_row::fitted;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::room_said::{Kind, RoomSaid, TITLE};
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// With a line of air over the names, and without.
pub(super) const HEIGHT: u16 = LOW + 1;
pub(super) const LOW: u16 = panel::BORDERS + LINES;
/// A name, a decision and how it ended.
const LINES: u16 = 3;
const MOST: usize = 3;
const OVER: &str = "●";
const NODE_AT: u16 = 3;
const WORDS_AT: u16 = 5;

/// As many as have a column, in the order they are given.
pub(super) fn draw(screen: &Screen, rooms: &[&RoomSummary], frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    panel::draw(paint, frame, area);
    panel::draw_title(TITLE, None, paint, frame, area);
    let columns = rooms.len().min(MOST) as u16;
    // Each ends on the line before the next one, the last on the frame.
    let end = |n: u16| area.width * n / columns - 1;
    for (n, room) in (0..columns).zip(rooms) {
        let x = if n == 0 { 0 } else { end(n) };
        let column = Rect {
            width: end(n + 1) - x,
            ..spot(area, x, 0)
        };
        let column = Rect {
            height: area.height,
            ..column
        };
        if n > 0 {
            for y in 0..area.height {
                let shape = match y {
                    0 => "┬",
                    _ if y == area.height - 1 => "┴",
                    _ => "│",
                };
                let line = shape.fg(paint.role(Role::Track));
                frame.render_widget(line, spot(column, 0, y));
            }
        }
        let said = RoomSaid::of(room, screen.seen.now);
        draw_room(screen, said, frame, column);
    }
}

fn draw_room(screen: &Screen, said: RoomSaid, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let first = area.height - 1 - LINES;
    let node = match said.waits {
        true => OFF.fg(paint.straw()),
        false => OVER.fg(paint.accent()),
    };
    frame.render_widget(node, spot(area, NODE_AT, first));
    let row = spot(area, WORDS_AT, first);
    let room = usize::from(row.width.saturating_sub(1));
    let last = Span::raw(said.last).fg(paint.label());
    let name = head(said.name, room.saturating_sub(last.width() + 1));
    let name = name.fg(paint.role(Role::Bright)).bold();
    frame.render_widget(Line::from(vec![name, " ".into(), last]), row);
    for ((kind, text), y) in said.lines.into_iter().zip(first + 1..) {
        let colour = match kind {
            Kind::Waits => paint.straw(),
            Kind::Decision => paint.role(Role::Text),
            Kind::Quiet => paint.label(),
        };
        let text = fitted(&text, room).fg(colour);
        frame.render_widget(text, spot(area, WORDS_AT, y));
    }
}
