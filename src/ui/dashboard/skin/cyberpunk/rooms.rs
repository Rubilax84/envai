//! The newest rooms: whose turn it is where one is open, and what was
//! decided where it is over.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::rooms_row::fitted;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::room_said::{Kind, RoomSaid, TITLE, whole_ones};
use crate::ui::dashboard::skin::{Heading, noted};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

const BAR: &str = "▌ ";
/// Kept free at the right edge.
const EDGE: usize = 2;

/// As many whole ones as there is room for, in the order of the rooms page.
pub(super) fn draw(screen: &Screen, rooms: &[RoomSummary], frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let heading = screen
        .look
        .skin
        .ornament
        .heading(Heading::Title(TITLE), area.width, paint);
    let mut all = noted(heading, "what was decided", area.width, paint);
    let left = usize::from(area.height).saturating_sub(all.len());
    let of_room = |said: RoomSaid| lines(screen, said, area.width.into());
    all.extend(whole_ones(rooms, screen.seen.now, left, of_room));
    for (line, row) in all.into_iter().zip(area.rows()) {
        frame.render_widget(line, row);
    }
}

fn lines(screen: &Screen, said: RoomSaid, width: usize) -> Vec<Line<'static>> {
    let paint = &screen.look.paint;
    let room_for = width.saturating_sub(Span::raw(BAR).width() + EDGE);
    let bar = match said.waits {
        true => BAR.fg(paint.accent()),
        false => BAR.fg(paint.role(Role::Track)),
    };
    let last = Span::raw(said.last).fg(paint.label());
    let name = head(said.name, room_for.saturating_sub(last.width() + 1));
    let name = name.fg(paint.role(Role::Bright)).bold();
    let air = " ".repeat(room_for.saturating_sub(name.width() + last.width()));
    let mut lines = vec![Line::from(vec![bar.clone(), name, air.into(), last])];
    lines.extend(said.lines.into_iter().map(|(kind, text)| {
        let colour = match kind {
            Kind::Waits => paint.accent(),
            Kind::Decision => paint.role(Role::Text),
            Kind::Quiet => paint.label(),
        };
        Line::from(vec![bar.clone(), fitted(&text, room_for).fg(colour)])
    }));
    lines
}
