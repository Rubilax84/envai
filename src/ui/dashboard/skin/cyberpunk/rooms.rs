//! The newest rooms: whose turn it is where one is open, and what was
//! decided where it is over.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::rooms_row::fitted;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::room_said::{Kind, RoomSaid, TITLE, newest_first};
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
    let heading = noted(heading, "what was decided", area.width, paint);
    let mut rows = area.rows().collect::<Vec<_>>().into_iter();
    for (line, row) in heading.into_iter().zip(rows.by_ref()) {
        frame.render_widget(line, row);
    }
    for room in newest_first(rooms) {
        let said = RoomSaid::of(room, screen.seen.now);
        let lines = lines(screen, said, area.width.into());
        if lines.len() > rows.len() {
            return;
        }
        for (line, row) in lines.into_iter().zip(rows.by_ref()) {
            frame.render_widget(line, row);
        }
        rows.next();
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
