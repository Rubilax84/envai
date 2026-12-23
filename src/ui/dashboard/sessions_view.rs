//! A profile's sessions as a table: state and age, title, folder, app, and
//! which one is this. A narrow place drops the app, then the folder.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Row, Table};

use super::Seen;
use super::paint::Paint;
use super::session_rows::SessionRow;
use super::talks::head;
use super::tones::Role;
use super::view::tail;
use crate::core::profile::Profile;

/// `● 4 min`, `○ 11 h`: a dot and the longest age.
const STATE: u16 = 8;
const FOLDER: u16 = 22;
const APP: u16 = 11;
const THIS: &str = "← this";
const THIS_WIDTH: u16 = 6;
/// The title keeps at least this much before a column is dropped for it.
const TITLE_MIN: u16 = 32;
/// A wider table only pulls the folder away from its title.
const WIDEST: u16 = 110;
const GAP: u16 = 1;

/// The columns a width can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns {
    pub folder: bool,
    pub app: bool,
}

impl Columns {
    pub(super) fn fitting(width: u16) -> Self {
        let with = |wanted: &[u16]| {
            let taken: u16 = wanted.iter().map(|w| w + GAP).sum();
            width.saturating_sub(taken + STATE + THIS_WIDTH + 2 * GAP) >= TITLE_MIN
        };
        Columns {
            folder: with(&[FOLDER]),
            app: with(&[FOLDER, APP]),
        }
    }

    fn widths(self, width: u16) -> Vec<Constraint> {
        let mut widths = vec![Constraint::Length(STATE), Constraint::Fill(1)];
        if self.folder {
            widths.push(Constraint::Length(FOLDER));
        }
        if self.app {
            widths.push(Constraint::Length(APP));
        }
        widths.push(Constraint::Length(THIS_WIDTH.min(width)));
        widths
    }
}

/// How a skin draws the sessions and what it says around them.
pub(super) trait SessionRows: Sync {
    /// A line to each, `colour` being the profile's own.
    fn draw(
        &self,
        rows: &[SessionRow],
        colour: Color,
        paint: &Paint,
        frame: &mut Frame,
        area: Rect,
    );

    /// At the right of their heading.
    fn note(&self, _seen: &Seen, _profile: &Profile, _paint: &Paint) -> Option<Line<'static>> {
        None
    }

    /// Under them, where the rest of the details keeps its place.
    fn under(&self, _profile: &Profile, _paint: &Paint) -> Option<Line<'static>> {
        None
    }
}

/// In columns, the age first.
pub(super) struct InColumns;

impl SessionRows for InColumns {
    fn draw(
        &self,
        rows: &[SessionRow],
        colour: Color,
        paint: &Paint,
        frame: &mut Frame,
        area: Rect,
    ) {
        draw(frame, area, rows, colour, paint);
    }
}

fn draw(frame: &mut Frame, area: Rect, rows: &[SessionRow], colour: Color, paint: &Paint) {
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let columns = Columns::fitting(area.width);
    let widths = columns.widths(area.width);
    let title_width = Layout::horizontal(&widths)
        .spacing(GAP)
        .split(area)
        .get(1)
        .map_or(0, |title| usize::from(title.width));
    let table_rows = rows.iter().map(|row| {
        let (dot, dot_colour) = match row.running {
            true => ("●", paint.role(Role::Green)),
            false => ("○", paint.label()),
        };
        let state = Line::from(vec![
            Span::raw(dot).fg(dot_colour),
            Span::raw(format!(" {}", row.age)).fg(paint.label()),
        ]);
        let title = match row.running || row.current {
            true => head(&row.title, title_width).fg(paint.role(Role::Bright)),
            false => head(&row.title, title_width).fg(paint.role(Role::Text)),
        };
        let mut cells = vec![Cell::from(state), Cell::from(title)];
        if columns.folder {
            let folder = tail(&row.folder, FOLDER.into());
            cells.push(Cell::from(folder.fg(paint.label())));
        }
        if columns.app {
            cells.push(Cell::from(row.app.fg(paint.label())));
        }
        let mark = if row.current { THIS } else { "" };
        cells.push(Cell::from(mark.fg(colour).bold()));
        Row::new(cells)
    });
    frame.render_widget(Table::new(table_rows, widths).column_spacing(GAP), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_place_drops_the_app_first_and_then_the_folder() {
        let at = Columns::fitting;
        assert_eq!(
            at(83),
            Columns {
                folder: true,
                app: true
            }
        );
        assert_eq!(
            at(82),
            Columns {
                folder: true,
                app: false
            }
        );
        assert_eq!(
            at(71),
            Columns {
                folder: true,
                app: false
            }
        );
        assert_eq!(
            at(70),
            Columns {
                folder: false,
                app: false
            }
        );
        assert_eq!(
            at(0),
            Columns {
                folder: false,
                app: false
            }
        );
    }
}
