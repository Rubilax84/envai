//! The header: from the logo a line to the folder and one to each thing there
//! is to look at, the time and the version at the right; on a small screen
//! the same in one line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::logo;
use super::ornament::{OFF, ON};
use crate::core::release::Version;
use crate::ui::dashboard::header;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// The line of the folder; three things to look at under it need one more.
const FOLDER: u16 = 2;
/// The lines of the time and, under it, the version.
const TIME: u16 = 2;
const VERSION: u16 = 3;
/// Kept free at the right edge.
const EDGE: u16 = 2;
/// Between what stands at the left of a line and at the right.
const APART: u16 = 2;
/// The line to the folder between its two nodes, on a narrow screen and on a
/// wide one.
const LINE: (u16, u16) = (2, 14);
/// On a screen so wide it is at its shortest.
const NARROW: u16 = 100;

pub(super) fn draw_logo(screen: &Screen, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    logo::draw(paint, frame, area);
    let beside = Rect {
        width: area.width.saturating_sub(EDGE),
        ..area
    };
    let time = header::time(screen.seen).unwrap_or_default();
    let version = format!("envai {}", Version::of_envai());
    let at_right = [
        (TIME, Line::from(time.fg(paint.role(Role::Text)))),
        (VERSION, Line::from(version.fg(paint.label()))),
    ];
    let line = (LINE.0 + area.width.saturating_sub(NARROW) / 2).min(LINE.1);
    let begins = logo::WIDTH + 1;
    let words_at = begins + line + 3;
    let room_on = |y: u16| {
        let taken = at_right.iter().find(|(at, _)| *at == y);
        let taken = taken.map_or(0, |(_, said)| said.width() as u16 + APART);
        usize::from(beside.width.saturating_sub(words_at + taken))
    };

    let notices = header::notices(screen.seen);
    let last = logo::HEIGHT - 1;
    let folder_at = FOLDER.min(last.saturating_sub(notices.len() as u16));
    frame.render_widget(to_folder(line, paint), spot(beside, begins, folder_at));
    let folder = header::folder(screen, room_on(folder_at));
    let folder = folder.fg(paint.role(Role::Bright)).bold();
    frame.render_widget(folder, spot(beside, words_at, folder_at));

    let count = notices.len();
    for ((n, (notice, _)), y) in notices.into_iter().enumerate().zip(folder_at + 1..) {
        let to_notice = to_notice(line, n + 1 == count, paint);
        frame.render_widget(to_notice, spot(beside, begins, y));
        let notice = head(&notice, room_on(y)).fg(paint.straw());
        frame.render_widget(notice, spot(beside, words_at, y));
    }
    for (y, said) in at_right {
        frame.render_widget(said.right_aligned(), spot(beside, begins, y));
    }
}

/// From the logo's node to the folder's, brighter where it begins.
fn to_folder(length: u16, paint: &Paint) -> Line<'static> {
    let bright = (length * 4 / 7).max(1);
    let quiet = usize::from(length - bright);
    Line::from(vec![
        ON.fg(paint.accent()),
        "━".repeat(bright.into()).fg(paint.accent()),
        "─".repeat(quiet).fg(paint.role(Role::Track)),
        "●".fg(paint.accent()),
    ])
}

/// From the line over it to the node of something to look at.
fn to_notice(length: u16, is_last: bool, paint: &Paint) -> Line<'static> {
    let corner = if is_last { "└" } else { "├" };
    let line = format!("{corner}{}", "─".repeat(length.into()));
    Line::from(vec![
        line.fg(paint.role(Role::Track)),
        OFF.fg(paint.straw()),
    ])
}

pub(super) fn draw_line(screen: &Screen, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let mut said = Line::from(vec![
        format!(" {ON} ").fg(paint.accent()),
        "envai".fg(paint.role(Role::Bright)).bold(),
    ]);
    for (notice, _) in header::notices(screen.seen) {
        said.push_span(format!("  {notice}").fg(paint.straw()));
    }
    header::draw_after(said, screen, frame, area);
}
