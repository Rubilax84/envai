//! The rooms, the newest first: whose turn it is where one is open, and what
//! was decided where it is over.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::rooms::waits;
use crate::ui::dashboard::rooms_row::fitted;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::room_said::{Kind, RoomSaid, TITLE, whole_ones};
use crate::ui::dashboard::skin::{Heading, noted_at_right};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// Between a room's name and when it was last written in.
const APART: usize = 2;

pub(super) fn draw(screen: &Screen, rooms: &[RoomSummary], frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let ornament = screen.look.skin.ornament;
    let mut lines = ornament.heading(Heading::Title(TITLE), area.width, paint);
    let waiting = rooms.iter().filter(|room| waits(room)).count();
    if waiting > 0 {
        let note = Line::from(format!("{waiting} waiting").fg(paint.straw()));
        lines = noted_at_right(lines, note, area.width);
    }
    let left = usize::from(area.height).saturating_sub(lines.len());
    let of_room = |said: RoomSaid| of_room(screen, said, area.width);
    lines.extend(whole_ones(rooms, screen.seen.now, left, of_room));
    for (line, row) in lines.into_iter().zip(area.rows()) {
        frame.render_widget(line, row);
    }
}

fn of_room(screen: &Screen, said: RoomSaid, width: u16) -> Vec<Line<'static>> {
    let paint = &screen.look.paint;
    let quiet = match said.waits {
        true => paint.straw(),
        false => paint.label(),
    };
    let last = Line::from(said.last.fg(quiet));
    let room = usize::from(width).saturating_sub(last.width() + APART);
    let name = head(said.name, room).fg(paint.role(Role::Bright)).bold();
    let mut lines = noted_at_right(vec![Line::from(name)], last, width);
    lines.extend(said.lines.into_iter().map(|(kind, text)| {
        let colour = match kind {
            Kind::Waits => paint.straw(),
            Kind::Decision => paint.role(Role::Text),
            Kind::Quiet => paint.label(),
        };
        Line::from(fitted(&text, width.into()).fg(colour))
    }));
    lines
}
