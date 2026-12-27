//! How the conversations of a profile are drawn: the selected one's place
//! above, a row for each under it.

use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::fit::{cells, head, padded, tail};
use super::panel::{Panel, bar, inner_width};
use super::skin::Look;
use super::talks::{Known, State, Talks};
use crate::core::fsutil::tilde;
use crate::core::text::printable;
use crate::ui::ago::{short, since};

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub look: &'a Look,
    pub home: &'a Path,
    pub now: SystemTime,
}

impl Talks {
    pub(super) fn draw(&self, around: &Around, frame: &mut Frame, body: Rect) {
        let found = self.found(around.home);
        let at = found.iter().position(|n| *n == self.selected);
        let width = inner_width(body, WIDTH);
        let head = self.heading(around, at, found.len(), width);
        // By all of them, so that nothing moves while one types.
        let room = usize::from(body.height).saturating_sub(BORDERS + head.len());
        let each = if self.list.len() * APART <= room {
            APART
        } else {
            1
        };
        self.page.set((room / each).max(1));
        let panel = Panel {
            title: format!(" Conversations of {} ", around.name),
            colour: around.colour,
            paint: &around.look.paint,
            width: WIDTH,
            head,
            rows: found.len(),
            keeps: (self.list.len() * each) as u16,
            selected: at.unwrap_or(0),
        };
        let tagged = self.list.iter().any(|known| known.state != State::Closed);
        let names = self
            .list
            .iter()
            .map(|known| name(&known.talk.folder, around.home));
        let widest = names.map(|name| cells(&name)).max().unwrap_or(0);
        panel.draw(frame, body, |n, width| {
            let place = widest.min(PLACE).min(width / 3);
            let row = self.row(found[n], around, width, Columns { place, tagged });
            // With air between them where all have room for it.
            let mut lines = vec![row];
            lines.resize(each, Line::default());
            lines
        });
    }

    /// Where the selected one was, when, and whether it can be gone on with:
    /// said once, above the list, and not on every row. Under that, what is
    /// typed to find one.
    fn heading(
        &self,
        around: &Around,
        at: Option<usize>,
        found: usize,
        width: usize,
    ) -> Vec<Line<'static>> {
        let paint = &around.look.paint;
        let typed = self.finding.as_ref().map_or_else(Line::default, |finding| {
            let room = width.saturating_sub(FIND.len() + 1);
            Line::from(vec![
                FIND.fg(paint.label()),
                tail(&printable(finding.text()), room).bold(),
                "▏".fg(around.colour),
            ])
        });
        let Some(at) = at else {
            let none = format!(" None of the newest {} has all of that", self.list.len());
            return vec![Line::from(none.fg(paint.straw())), typed];
        };
        let Known { talk, state } = &self.list[self.selected];
        let place = tilde(&talk.folder, around.home);
        let state = match state {
            State::Closed => Span::raw(""),
            State::Open => "  open now, in another window".fg(paint.moss()),
            State::Stranded => "  the folder is gone".fg(paint.straw()),
        };
        let at = format!(" {} of {found}  ", at + 1);
        let when = format!("  {} ago", since(talk.when, around.now));
        let taken = cells(&at) + cells(&when) + state.width();
        let place = tail(&place, width.saturating_sub(taken));
        vec![
            Line::from(vec![
                at.fg(paint.label()),
                place.into(),
                when.fg(paint.label()),
                state,
            ]),
            typed,
        ]
    }

    /// One line: how long ago, the title, and the folder's name at the right.
    fn row(&self, n: usize, around: &Around, width: usize, columns: Columns) -> Line<'static> {
        let paint = &around.look.paint;
        let Known { talk, state } = &self.list[n];
        let selected = n == self.selected;
        let age = format!(" {:>AGE$}  ", short(talk.when, around.now));
        let tag = match (columns.tagged, state) {
            (false, _) => Span::raw(""),
            (true, State::Closed) => Span::raw(" ".repeat(TAG)),
            (true, State::Open) => format!("{:>TAG$}", "open").fg(paint.moss()),
            (true, State::Stranded) => format!("{:>TAG$}", "gone").fg(paint.straw()),
        };
        let place = tail(&name(&talk.folder, around.home), columns.place);
        let place = padded(&place, columns.place);
        let bar = bar(selected, around.colour, around.look);
        let taken = bar.width() + age.chars().count() + GAP + columns.place + tag.width();
        let room = width.saturating_sub(taken + SCROLLBAR);
        let title = padded(&head(&talk.title, room), room);
        let title = match selected {
            true => title.bold(),
            false => title.into(),
        };
        let gap = " ".repeat(GAP);
        Line::from(vec![
            bar,
            age.fg(paint.label()),
            title,
            gap.into(),
            place.fg(paint.label()),
            tag,
        ])
    }
}

/// How wide the history panel may grow: a title says more than a folder.
const WIDTH: u16 = 100;
/// The panel's left and right border.
const BORDERS: usize = 2;
/// `59 min`, the widest age.
const AGE: usize = 6;
/// The most a folder's name takes of a row.
const PLACE: usize = 24;
/// `  open`, `  gone`.
const TAG: usize = 6;
const GAP: usize = 2;
/// The last column, where a scrollbar may stand, and the air before it.
const SCROLLBAR: usize = 2;
/// From one row to the next where there is room for air between them.
const APART: usize = 2;
const FIND: &str = " find: ";

/// What every row is drawn to, so the columns stand one under another.
#[derive(Clone, Copy)]
struct Columns {
    /// The folders' column.
    place: usize,
    /// Some row is open or stranded, so all keep room for its word.
    tagged: bool,
}

/// The last part of a folder: the whole of it stands in the heading.
fn name(folder: &Path, home: &Path) -> String {
    let shown = tilde(folder, home);
    match shown.rsplit_once('/') {
        Some((_, last)) if !last.is_empty() => last.into(),
        _ => shown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_named_by_its_last_part() {
        let home = Path::new("/Users/a");
        assert_eq!(name(Path::new("/Users/a/work/app"), home), "app");
        assert_eq!(name(Path::new("/srv/data"), home), "data");
        assert_eq!(name(home, home), "~", "the home stays itself");
        assert_eq!(name(Path::new("/"), home), "/", "and so does the root");
    }
}
