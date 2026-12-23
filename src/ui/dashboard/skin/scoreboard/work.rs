//! What all the profiles work on, in one list by when each last wrote. It is
//! made of what the loop holds of every profile anyway.

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::Block;

use super::ornament::BAR;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::key_table;
use crate::ui::dashboard::next::Facts;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::session_rows::{self, SessionRow};
use crate::ui::dashboard::skin::sessions_said::age;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::skin::{Heading, noted};
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::{HUES, Role};
use crate::ui::dashboard::view::tail;

const TITLE: &str = "work";
const NOTE: &str = " all accounts, newest first";
const WORKING: &str = "working";
const BAR_WIDTH: u16 = 2;
/// The name of the profile, where its hue does not tell which one it is.
const NAME: u16 = 13;
/// `this session`.
const AGE: u16 = 12;
/// The part of the width the folder takes, and between what it is held.
const FOLDER_SHARE: u16 = 4;
const FOLDER: (u16, u16) = (18, 36);
const APART: u16 = 2;
/// With less than this for a title the folder is left out.
const LEAST_TITLE: u16 = 24;
/// The key of the history with the air over it, and with how many sessions it
/// has to leave room for.
const KEY: usize = 2;
const LEAST_WITH_KEY: usize = 3;
/// Lines the restarts take at the most.
const RESTARTS: usize = 2;

/// Where the parts of a line begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Columns {
    title: u16,
    title_width: u16,
    /// Where it begins and how wide it is.
    folder: Option<(u16, u16)>,
}

impl Columns {
    fn fitting(width: u16, named: bool) -> Self {
        let title = BAR_WIDTH + if named { NAME } else { 0 };
        let room = width.saturating_sub(title + AGE + APART);
        let folder = (width / FOLDER_SHARE).clamp(FOLDER.0, FOLDER.1);
        let beside = room.saturating_sub(folder + APART);
        match beside >= LEAST_TITLE {
            true => Self {
                title,
                title_width: beside,
                folder: Some((title + beside + APART, folder)),
            },
            false => Self {
                title,
                title_width: room,
                folder: None,
            },
        }
    }
}

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let look = screen.look;
    let paint = &look.paint;
    let heading = Heading::Title(TITLE);
    let heading = look.skin.ornament.heading(heading, area.width, paint);
    let heading = noted(heading, NOTE, area.width, paint);
    let mut left = area.rows().collect::<Vec<_>>().into_iter();
    for (line, row) in heading.into_iter().zip(left.by_ref()) {
        frame.render_widget(line, row);
    }

    let restarts = restarts(screen);
    let room = left.len().saturating_sub(restarts.len()).max(1);
    let key = history(screen, area.width).filter(|_| room >= KEY + LEAST_WITH_KEY);
    let room = room - key.as_ref().map_or(0, |_| KEY);
    let (seen, profiles) = (screen.seen, &screen.rows.profiles);
    let sessions = session_rows::of_all(seen, profiles, screen.home, room);
    if sessions.is_empty()
        && let Some(row) = left.next()
    {
        let why = session_rows::why_none_of_all(seen, profiles);
        frame.render_widget(why.fg(paint.label()), row);
    }
    let named = paint.depth() == Depth::None || profiles.len() > HUES;
    let columns = Columns::fitting(area.width, named);
    for ((n, session), row) in sessions.iter().zip(left.by_ref()) {
        draw_session(screen, (*n, session), named, columns, frame, row);
    }
    for (restart, row) in restarts.into_iter().zip(left.by_ref()) {
        let restart = head(&restart, spot(row, BAR_WIDTH, 0).width.into());
        frame.render_widget(restart.fg(paint.straw()), spot(row, BAR_WIDTH, 0));
    }
    if let (Some(key), Some(row)) = (key, left.nth(KEY - 1)) {
        frame.render_widget(key, spot(row, BAR_WIDTH, 0));
    }
}

/// `work: runs 2.1.100, restart for 2.1.132`, for every profile that has
/// one; where there are many, the first and how many more.
fn restarts(screen: &Screen) -> Vec<String> {
    let profiles = screen.rows.profiles.iter();
    let mut said: Vec<_> = profiles
        .flat_map(|profile| {
            let restarts = session_rows::restarts(screen.seen, profile).into_iter();
            restarts.map(|restart| format!("{}: {restart}", profile.name))
        })
        .collect();
    if said.len() > RESTARTS {
        let more = said.len() + 1 - RESTARTS;
        said.truncate(RESTARTS - 1);
        said.push(format!("and {more} more restarts are due"));
    }
    said
}

/// The key that opens older ones does so for the selected profile alone.
fn history(screen: &Screen, width: u16) -> Option<Line<'static>> {
    const OF: &str = " history of ";
    let paint = &screen.look.paint;
    let key = key_table::called("history", &Facts::shown_on(screen))?;
    let name = &screen.rows.current()?.name;
    let taken = usize::from(BAR_WIDTH) + key.len() + OF.len();
    let name = head(name, usize::from(width).saturating_sub(taken));
    Some(Line::from(vec![
        key.fg(paint.role(Role::Bright)).bold(),
        format!("{OF}{name}").fg(paint.label()),
    ]))
}

fn draw_session(
    screen: &Screen,
    (n, session): (usize, &SessionRow),
    named: bool,
    columns: Columns,
    frame: &mut Frame,
    row: Rect,
) {
    let paint = &screen.look.paint;
    if session.current {
        let ground = Style::new().bg(paint.role(Role::Selected));
        // A cell more at both ends, from what is free beside the list.
        let place = row.outer(Margin::new(1, 0)).intersection(frame.area());
        frame.render_widget(Block::new().style(ground), place);
    }
    // Without colour a bar would only look like the mark of the selection.
    if paint.depth() != Depth::None {
        frame.render_widget(BAR.fg(paint.hue(n)), row);
    }
    if named {
        let name = head(&screen.rows.profiles[n].name, (NAME - 1).into());
        frame.render_widget(name.fg(paint.label()), spot(row, BAR_WIDTH, 0));
    }
    let is_live = session.running || session.current;
    let title = head(&session.title, columns.title_width.into());
    let title = match is_live {
        true => title.fg(paint.role(Role::Bright)),
        false => title.fg(paint.role(Role::Text)),
    };
    let title = if session.current { title.bold() } else { title };
    frame.render_widget(title, spot(row, columns.title, 0));
    if let Some((x, width)) = columns.folder {
        let folder = tail(&session.folder, width.into());
        frame.render_widget(folder.fg(paint.label()), spot(row, x, 0));
    }
    let said = match session.running && !session.current {
        true => WORKING,
        false => age(session),
    };
    let colour = if is_live { paint.moss() } else { paint.label() };
    let said = Line::from(said.to_owned().fg(colour));
    frame.render_widget(said.right_aligned(), row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_goes_where_a_title_needs_its_room() {
        let of = |width, named| Columns::fitting(width, named);
        let columns = |title, title_width, folder| Columns {
            title,
            title_width,
            folder,
        };
        assert_eq!(of(74, false), columns(2, 38, Some((42, 18))));
        assert_eq!(of(60, false), columns(2, 24, Some((28, 18))));
        assert_eq!(of(59, false), columns(2, 43, None));
        assert_eq!(of(74, true), columns(15, 25, Some((42, 18))));
        assert_eq!(of(72, true), columns(15, 43, None));
        assert_eq!(of(108, false), columns(2, 63, Some((67, 27))));
        assert_eq!(of(172, false), columns(2, 118, Some((122, 36))));
        assert_eq!(of(3, true), columns(15, 0, None));
    }
}
