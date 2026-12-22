//! The selected profile's sessions beside it, two lines to each, on a line
//! that the one from the profile joins.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::ornament::{OFF, ON};
use super::panel;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::session_rows::SessionRow;
use crate::ui::dashboard::skin::sessions_said::{HISTORY, SessionsSaid, age};
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::view::tail;

/// Where the line with the sessions' nodes stands.
pub(super) const SPINE_AT: u16 = 4;
const TITLE_AT: u16 = 7;
/// Free cells before the edge, the frame with them.
const EDGE: u16 = 3;
/// Between a title and its age.
const APART: u16 = 2;
/// Lines of a session.
const LINES: u16 = 2;
/// Over the first session where the panel has all of its air.
const TOP: u16 = 3;

/// The lines of the sessions, of the restarts and of the key of the history,
/// with air under each session and under the restarts.
fn airy(said: &SessionsSaid) -> u16 {
    let restarts = match said.restarts.len() as u16 {
        0 => 0,
        some => some + 1,
    };
    said.rows.len().max(1) as u16 * (LINES + 1) + restarts + u16::from(said.has_history)
}

/// The height at which the panel has all of its sessions and all of its air.
pub(super) fn wanted(said: &SessionsSaid) -> u16 {
    airy(said) + TOP + panel::BORDERS
}

/// The first session begins on the line `first` of the panel, beside the first
/// profile; the line from the selected one comes in on `joined`.
pub(super) fn draw(
    paint: &Paint,
    said: &SessionsSaid,
    (first, joined): (u16, u16),
    frame: &mut Frame,
    area: Rect,
) {
    panel::draw(paint, frame, area);
    let working = said.working.as_deref();
    let title = said.title(panel::title_room(area.width, working));
    panel::draw_title(&title, working, paint, frame, area);

    let inside = Rect {
        width: area.width - 1,
        height: area.height - 1,
        ..area
    };
    let lines = inside.height.saturating_sub(first);
    let air = u16::from(airy(said) <= lines);
    let each = LINES + air;
    let shown = said.fitting(lines.into(), each.into());
    for (session, y) in said.rows[..shown]
        .iter()
        .zip((first..).step_by(each.into()))
    {
        draw_session(paint, session, frame, inside, y);
    }
    let mut next = first + shown as u16 * each;
    if said.rows.is_empty() {
        let why = said.why_none.fg(paint.label());
        frame.render_widget(why, spot(inside, TITLE_AT, first));
        frame.render_widget(OFF.fg(paint.label()), spot(inside, SPINE_AT, first));
        next = first + each;
    }
    for restart in &said.restarts {
        let restart = restart.clone().fg(paint.straw());
        frame.render_widget(restart, spot(inside, TITLE_AT, next));
        next += 1;
    }
    let last = inside.height - 1;
    // Without air it stands only where a line is free over it.
    if said.has_history && (air > 0 || next < last) {
        let hint = [
            HISTORY.0.fg(paint.accent()).bold(),
            format!(" {}", HISTORY.1).fg(paint.label()),
        ];
        frame.render_widget(Line::from_iter(hint), spot(inside, TITLE_AT, last));
    }
    let nodes = (first, shown.max(1) as u16, each);
    draw_spine(paint, nodes, joined, frame, inside);
}

/// From the first node to the last, and on to where the line comes in if that
/// is under it.
fn draw_spine(
    paint: &Paint,
    (first, count, each): (u16, u16, u16),
    joined: u16,
    frame: &mut Frame,
    area: Rect,
) {
    let last = first + (count - 1) * each;
    for y in first..=last.max(joined) {
        let is_node = y <= last && (y - first) % each == 0;
        let shape = match y == joined {
            _ if is_node => continue,
            true if y < last => "┥".fg(paint.accent()),
            true => "┙".fg(paint.accent()),
            false => "│".fg(paint.role(Role::Track)),
        };
        frame.render_widget(shape, spot(area, SPINE_AT, y));
    }
}

fn draw_session(paint: &Paint, session: &SessionRow, frame: &mut Frame, area: Rect, y: u16) {
    let (node, quiet) = match session.running {
        true => (ON, paint.accent()),
        false => (OFF, paint.label()),
    };
    frame.render_widget(node.fg(quiet), spot(area, SPINE_AT, y));
    let words = Rect {
        width: area.width - (EDGE - 1),
        ..area
    };
    let told = match session.current {
        true => paint.accent(),
        false => quiet,
    };
    let age = Line::from(age(session).to_owned().fg(told)).right_aligned();
    let row = spot(words, TITLE_AT, y);
    let room = usize::from(row.width.saturating_sub(APART)).saturating_sub(age.width());
    let title = head(&session.title, room);
    let title = match session.running || session.current {
        true => title.fg(paint.role(Role::Bright)).bold(),
        false => title.fg(paint.role(Role::Text)),
    };
    frame.render_widget(age, row);
    frame.render_widget(title, row);
    let folder = tail(&session.folder, row.width.into()).fg(paint.label());
    frame.render_widget(folder, spot(words, TITLE_AT, y + 1));
}
