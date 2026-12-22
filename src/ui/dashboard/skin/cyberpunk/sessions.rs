//! The selected profile's sessions under the table: the ones at work, then
//! the newest it had.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::Block;

use super::ornament::BAR;
use crate::core::talks::has_history;
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::session_rows::{self, SessionRow};
use crate::ui::dashboard::skin::{Heading, noted};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::view::tail;

/// A wider line only pulls the folder away from its title.
const WIDEST: u16 = 110;
const AT_WORK: &str = "▪";
const STOPPED: &str = "▫";
const THIS: &str = "this session";
const MARK_AT: u16 = 2;
const TITLE_AT: u16 = 4;
/// The folder and the age, from the right edge.
const FOLDER: u16 = 26;
const HISTORY: &str = "all history";

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let Some(profile) = screen.rows.current() else {
        return details::draw(screen, frame, area);
    };
    let (seen, paint) = (screen.seen, &screen.look.paint);
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let of = "sessions of ";
    let name = head(
        &profile.name,
        usize::from(area.width).saturating_sub(of.len() + 4),
    );
    let ornament = screen.look.skin.ornament;
    let mut lines = ornament.heading(Heading::Title(&format!("{of}{name}")), area.width, paint);
    let at_work = seen.running(&profile.home).len();
    if at_work > 0 {
        lines = noted(lines, &format!("{at_work} working"), area.width, paint);
    }
    let mut left = area.rows().collect::<Vec<_>>().into_iter();
    for (line, row) in lines.into_iter().zip(left.by_ref()) {
        frame.render_widget(line, row);
    }

    let indented = |row: Rect| row.inner(ratatui::layout::Margin::new(TITLE_AT, 0));
    let sessions = session_rows::of(seen, profile, screen.home);
    let restarts = session_rows::restarts(seen, profile);
    if sessions.is_empty()
        && let Some(row) = left.next()
    {
        let why = session_rows::why_none(seen, profile).fg(paint.label());
        frame.render_widget(why, indented(row));
    }
    let shown = left.len().saturating_sub(restarts.len()).max(1);
    for (session, row) in sessions.iter().take(shown).zip(left.by_ref()) {
        draw_session(screen, session, frame, row);
    }
    for (restart, row) in restarts.into_iter().zip(left.by_ref()) {
        frame.render_widget(restart.fg(paint.straw()), indented(row));
    }
    if has_history(profile.agent)
        && let Some(row) = left.nth(1)
    {
        let hint = [
            "h".fg(paint.accent()).bold(),
            format!(" {HISTORY}").fg(paint.label()),
        ];
        frame.render_widget(Line::from_iter(hint), indented(row));
    }
}

fn draw_session(screen: &Screen, session: &SessionRow, frame: &mut Frame, row: Rect) {
    let paint = &screen.look.paint;
    let at = |x: u16, width: u16| Rect {
        x: row.x + x,
        width,
        ..row
    };
    if session.current {
        let ground = Style::new().bg(paint.role(Role::Selected));
        frame.render_widget(Block::new().style(ground), row);
        frame.render_widget(BAR.fg(paint.accent()), row);
    }
    let (mark, quiet) = match session.running {
        true => (AT_WORK, paint.moss()),
        false => (STOPPED, paint.label()),
    };
    frame.render_widget(mark.fg(quiet), at(MARK_AT, 1));
    let folder_at = row.width - FOLDER;
    let title = head(&session.title, usize::from(folder_at - TITLE_AT - 1));
    let title = match session.running || session.current {
        true => title.fg(paint.role(Role::Bright)).bold(),
        false => title.fg(paint.role(Role::Text)),
    };
    frame.render_widget(title, at(TITLE_AT, folder_at - TITLE_AT));
    let age = match session.current {
        true => THIS.fg(paint.moss()),
        false => session.age.clone().fg(quiet),
    };
    let age = Line::from(age);
    let room = usize::from(FOLDER).saturating_sub(age.width() + 3);
    let folder = tail(&session.folder, room).fg(paint.label());
    frame.render_widget(folder, at(folder_at, FOLDER));
    frame.render_widget(age.right_aligned(), at(folder_at, FOLDER - 1));
}
