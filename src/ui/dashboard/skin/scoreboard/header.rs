//! The header: envai and the folder, what is new, and at the right the date
//! with the time. The date goes first where they do not all fit, then the
//! time, then the beginning of the folder.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::cards::Row;
use super::within_edges;
use crate::ui::dashboard::header::{self, folder};
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::tones::Role;

/// The words with a line of air on both sides.
pub(super) const HEIGHT: u16 = 3;
/// Between what stands at the left and the date.
const APART: usize = 3;
/// The folder's name is still told by so much of it.
const LEAST_FOLDER: usize = 12;

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    if area.height < HEIGHT {
        return header::draw_after(header::news(screen), screen, frame, area);
    }
    let line = spot(within_edges(area), 0, 1);
    let width = usize::from(line.width);
    let after = after_folder(screen, line.width);
    let before = before_folder(screen);
    let taken = before.width() + after.width();
    let whole = folder(screen, usize::MAX);
    let room = width.saturating_sub(taken + whole.chars().count() + APART);
    let clock = [header::date_and_time, header::time].map(|clock| clock(screen.seen));
    let clock = clock.into_iter().flatten().find(|said| said.len() <= room);
    let folder = folder(screen, width.saturating_sub(taken).max(LEAST_FOLDER));

    let paint = &screen.look.paint;
    let mut said = before;
    said.push_span(folder.fg(paint.role(Role::Bright)));
    said.extend(after);
    frame.render_widget(said, line);
    if let Some(clock) = clock {
        let clock = Line::from(clock.fg(paint.label()));
        frame.render_widget(clock.right_aligned(), line);
    }
}

fn before_folder(screen: &Screen) -> Line<'static> {
    let paint = &screen.look.paint;
    let envai = "envai".fg(paint.role(Role::Bright)).bold();
    Line::from(vec![envai, "   in ".fg(paint.label())])
}

/// What there is to look at. A card says whether its profile starts here; for
/// one that may be out of sight it is said here.
fn after_folder(screen: &Screen, width: u16) -> Line<'static> {
    let rows = screen.rows;
    let mut said = match Row::fitting(width, rows.count(), rows.selected).hides_some() {
        true => header::uses(screen),
        false => Vec::new(),
    };
    for (notice, role) in header::notices(screen.seen) {
        let notice = format!("   {notice}").fg(screen.look.paint.role(role));
        said.push(notice);
    }
    Line::from_iter::<Vec<Span>>(said)
}
