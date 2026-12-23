//! The sessions in the details: a line to each with its age at the right end,
//! and this one on a ground of its own.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::Block;

use crate::core::profile::Profile;
use crate::core::talks::has_history;
use crate::ui::dashboard::Seen;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::session_rows::SessionRow;
use crate::ui::dashboard::sessions_view::SessionRows;
use crate::ui::dashboard::skin::sessions_said::{HISTORY, age, working};
use crate::ui::dashboard::skin::shapes::after;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::view::tail;

const AT_WORK: &str = "●";
const STOPPED: &str = "○";
const TITLE_AT: u16 = 2;
/// `this session`.
const AGE: u16 = 12;
const FOLDER: u16 = 20;
const APART: u16 = 2;
/// The title keeps at least this much before the folder is dropped for it.
const LEAST_TITLE: u16 = 32;

pub(super) struct OneUnderAnother;

impl SessionRows for OneUnderAnother {
    fn draw(&self, rows: &[SessionRow], _: Color, paint: &Paint, frame: &mut Frame, area: Rect) {
        for (session, row) in rows.iter().zip(area.rows()) {
            draw_session(session, paint, frame, row);
        }
    }

    fn note(&self, seen: &Seen, profile: &Profile, paint: &Paint) -> Option<Line<'static>> {
        Some(Line::from(working(seen, profile)?.fg(paint.label())))
    }

    fn under(&self, profile: &Profile, paint: &Paint) -> Option<Line<'static>> {
        let (key, what) = HISTORY;
        has_history(profile.agent).then(|| {
            Line::from(vec![
                " ".repeat(TITLE_AT.into()).into(),
                key.fg(paint.role(Role::Bright)).bold(),
                format!(" {what}").fg(paint.label()),
            ])
        })
    }
}

/// The cells its title and its folder have in a line so wide; no folder where
/// the title needs its place.
fn columns(width: u16) -> (u16, Option<u16>) {
    let title = width.saturating_sub(TITLE_AT + APART + AGE);
    match title.checked_sub(FOLDER + APART) {
        Some(left) if left >= LEAST_TITLE => (left, Some(FOLDER)),
        _ => (title, None),
    }
}

fn draw_session(session: &SessionRow, paint: &Paint, frame: &mut Frame, row: Rect) {
    if session.current {
        let ground = Style::new().bg(paint.role(Role::Panel));
        frame.render_widget(Block::new().style(ground), row);
    }
    let (mark, quiet) = match session.running {
        true => (AT_WORK, paint.moss()),
        false => (STOPPED, paint.label()),
    };
    frame.render_widget(mark.fg(quiet), row);
    let (width, folder) = columns(row.width);
    let title = head(&session.title, width.into());
    let title = match (session.current, session.running) {
        (true, _) => title.fg(paint.role(Role::Bright)).bold(),
        (false, true) => title.fg(paint.role(Role::Bright)),
        (false, false) => title.fg(paint.role(Role::Text)),
    };
    frame.render_widget(title, after(row, TITLE_AT));
    if let Some(folder) = folder {
        let said = tail(&session.folder, folder.into()).fg(paint.label());
        frame.render_widget(said, after(row, TITLE_AT + width + APART));
    }
    let told = match session.current {
        true => paint.moss(),
        false => quiet,
    };
    let age = Line::from(age(session).to_owned().fg(told)).right_aligned();
    frame.render_widget(age, after(row, row.width.saturating_sub(AGE)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_gives_way_to_the_title() {
        assert_eq!(columns(86), (48, Some(20)));
        assert_eq!(columns(70), (32, Some(20)));
        assert_eq!(columns(69), (53, None));
        assert_eq!(columns(16), (0, None));
        assert_eq!(columns(3), (0, None));
    }
}
