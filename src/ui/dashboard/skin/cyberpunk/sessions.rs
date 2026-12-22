//! The selected profile's sessions under the table: the ones at work, then
//! the newest it had.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::Block;

use super::ornament::BAR;
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::session_rows::SessionRow;
use crate::ui::dashboard::skin::sessions_said::{HISTORY, SessionsSaid, age};
use crate::ui::dashboard::skin::{Heading, noted};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::view::tail;

/// A wider line only pulls the folder away from its title.
const WIDEST: u16 = 110;
const AT_WORK: &str = "▪";
const STOPPED: &str = "▫";
const MARK_AT: u16 = 2;
const TITLE_AT: u16 = 4;
/// The folder and the age, from the right edge.
const FOLDER: u16 = 26;
/// Of the line of the heading, kept free after its words.
const AFTER_TITLE: u16 = 4;

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let Some(profile) = screen.rows.current() else {
        return details::draw(screen, frame, area);
    };
    let paint = &screen.look.paint;
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let said = SessionsSaid::of(screen, profile);
    let title = said.title(area.width.saturating_sub(AFTER_TITLE).into());
    let ornament = screen.look.skin.ornament;
    let mut lines = ornament.heading(Heading::Title(&title), area.width, paint);
    if let Some(working) = &said.working {
        lines = noted(lines, working, area.width, paint);
    }
    let mut left = area.rows().collect::<Vec<_>>().into_iter();
    for (line, row) in lines.into_iter().zip(left.by_ref()) {
        frame.render_widget(line, row);
    }

    let indented = |row: Rect| row.inner(ratatui::layout::Margin::new(TITLE_AT, 0));
    if said.rows.is_empty()
        && let Some(row) = left.next()
    {
        frame.render_widget(said.why_none.fg(paint.label()), indented(row));
    }
    let shown = said.fitting(left.len(), 1);
    for (session, row) in said.rows.iter().take(shown).zip(left.by_ref()) {
        draw_session(screen, session, frame, row);
    }
    for (restart, row) in said.restarts.into_iter().zip(left.by_ref()) {
        frame.render_widget(restart.fg(paint.straw()), indented(row));
    }
    if said.has_history
        && let Some(row) = left.nth(1)
    {
        let hint = [
            HISTORY.0.fg(paint.accent()).bold(),
            format!(" {}", HISTORY.1).fg(paint.label()),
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
    let told = match session.current {
        true => paint.moss(),
        false => quiet,
    };
    let age = Line::from(age(session).to_owned().fg(told));
    let room = usize::from(FOLDER).saturating_sub(age.width() + 3);
    let folder = tail(&session.folder, room).fg(paint.label());
    frame.render_widget(folder, at(folder_at, FOLDER));
    frame.render_widget(age.right_aligned(), at(folder_at, FOLDER - 1));
}
