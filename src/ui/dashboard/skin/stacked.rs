//! The frame that fits everywhere: header, body, message and keys one under
//! another, and in the body the list over the details. A skin with a shape of
//! its own goes back to it on a screen too small for that shape.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use super::Zones;
use crate::ui::dashboard::screen::Screen;

const LEAST_BODY: u16 = 6;
/// The list takes at most this part of the body.
const LIST_SHARE: u16 = 3;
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
        footer,
    }
}

pub(super) fn draw_body(screen: &Screen, frame: &mut Frame, area: Rect) {
    let most = (area.height / LIST_SHARE).max(1);
    let each = screen.lines_each(most);
    let wanted = (screen.rows.count() as u16 * each).min(most);
    let parts = [Constraint::Length(wanted), Constraint::Min(LEAST_BODY)];
    let [list, details] = Layout::vertical(parts).spacing(GAP).areas(area);
    screen.draw_list(frame, list, each);
    screen.draw_details(frame, details);
}
