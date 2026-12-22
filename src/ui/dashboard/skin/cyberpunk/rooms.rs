//! The newest rooms: whose turn it is where one is open, and what was
//! decided where it is over.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::ornament::capitalised;
use crate::core::room::list::{Phase, RoomSummary};
use crate::ui::ago;
use crate::ui::dashboard::rooms_row::fitted;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::{Heading, noted};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

const BAR: &str = "▌ ";
/// Kept free at the right edge.
const EDGE: usize = 2;
const UNREADABLE: &str = "cannot be read";

/// As many whole ones as there is room for, in the order of the rooms page.
pub(super) fn draw(screen: &Screen, rooms: &[RoomSummary], frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let heading = screen
        .look
        .skin
        .ornament
        .heading(Heading::Title("rooms"), area.width, paint);
    let heading = noted(heading, "what was decided", area.width, paint);
    let mut rows = area.rows().collect::<Vec<_>>().into_iter();
    for (line, row) in heading.into_iter().zip(rows.by_ref()) {
        frame.render_widget(line, row);
    }
    let mut newest: Vec<&RoomSummary> = rooms.iter().collect();
    newest.sort_by_key(|room| room.order());
    for room in newest {
        let lines = said(screen, room, area.width.into());
        if lines.len() > rows.len() {
            return;
        }
        for (line, row) in lines.into_iter().zip(rows.by_ref()) {
            frame.render_widget(line, row);
        }
        rows.next();
    }
}

fn said(screen: &Screen, room: &RoomSummary, width: usize) -> Vec<Line<'static>> {
    let paint = &screen.look.paint;
    let room_for = width.saturating_sub(Span::raw(BAR).width() + EDGE);
    let waits = matches!(room.phase(), Phase::Open | Phase::Awaiting);
    let bar = match waits {
        true => BAR.fg(paint.accent()),
        false => BAR.fg(paint.role(Role::Track)),
    };
    let line = |text: &str, colour: Color| {
        let text = fitted(text, room_for).fg(colour);
        Line::from(vec![bar.clone(), text])
    };
    let last = match &room.details {
        Ok(details) => ago::last_message(details.last_at, screen.seen.now),
        Err(_) => String::new(),
    };
    let last = Span::raw(last).fg(paint.label());
    let name = head(&room.name, room_for.saturating_sub(last.width() + 1));
    let name = name.fg(paint.role(Role::Bright)).bold();
    let air = " ".repeat(room_for.saturating_sub(name.width() + last.width()));
    let mut lines = vec![Line::from(vec![bar.clone(), name, air.into(), last])];
    match &room.details {
        Err(_) => lines.push(line(UNREADABLE, paint.label())),
        Ok(details) => {
            let status = capitalised(&details.status());
            match &details.decision {
                Some(decision) if !waits => {
                    lines.push(line(decision, paint.role(Role::Text)));
                    lines.push(line(&status, paint.label()));
                }
                _ if waits => lines.push(line(&status, paint.accent())),
                _ => lines.push(line(&status, paint.label())),
            }
        }
    }
    lines
}
