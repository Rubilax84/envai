//! The frame that fits everywhere: header, body, message and keys one under
//! another, and in the body the list over the details. A skin with a shape of
//! its own goes back to it on a screen too small for that shape.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use super::Zones;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::{details, glimpse, list};

const LEAST_BODY: u16 = 6;
/// The list takes at most this part of the body.
const LIST_SHARE: u16 = 3;
/// A list of one entry of several says nothing of the others: a line does.
const LEAST_ENTRIES: usize = 2;
/// A blank line between the list and the title under it, so the title does
/// not read as one more profile.
const GAP: u16 = 1;

pub(super) fn zones(area: Rect, header: u16, message: u16, keys: u16) -> Zones {
    let [header, body, said, footer] = Layout::vertical([
        Constraint::Length(header),
        Constraint::Min(LEAST_BODY),
        Constraint::Length(message),
        Constraint::Length(keys),
    ])
    .areas(area);
    Zones {
        header,
        body,
        said,
        rule: Rect {
            height: 0,
            ..footer
        },
        footer,
    }
}

pub(super) fn draw_body(screen: &Screen, frame: &mut Frame, area: Rect) {
    let most = (area.height / LIST_SHARE).max(1);
    let each = list::lines_each(screen.rows, most);
    let count = screen.rows.count();
    let wanted = (count as u16 * each).min(most);
    let in_sight = wanted.min(area.height.saturating_sub(LEAST_BODY + GAP)) / each;
    if usize::from(in_sight) < count.min(LEAST_ENTRIES) {
        return draw_without_list(screen, frame, area);
    }
    let parts = [Constraint::Length(wanted), Constraint::Min(LEAST_BODY)];
    let [list, details] = Layout::vertical(parts).spacing(GAP).areas(area);
    list::draw(screen, frame, list, each);
    details::draw(screen, frame, details);
}

/// Where there is no room for the list: the details, and in the last line
/// what the list would have told.
fn draw_without_list(screen: &Screen, frame: &mut Frame, area: Rect) {
    let parts = [Constraint::Min(0), Constraint::Length(1)];
    let [details, last] = Layout::vertical(parts).areas(area);
    details::draw(screen, frame, details);
    glimpse::draw(screen, frame, last);
}
