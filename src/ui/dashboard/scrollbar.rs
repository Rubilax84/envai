//! The bar beside a list that has more entries than are in sight.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};

use super::paint::Paint;

/// What stands at the selected one's place.
pub(super) const THUMB: &str = "█";

/// In the last column of `area`, over what is there: where among `count`
/// entries the selected one is.
pub(super) fn draw(count: usize, selected: usize, paint: &Paint, frame: &mut Frame, area: Rect) {
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(Some("↑"))
        .end_symbol(Some("↓"))
        .thumb_symbol(THUMB)
        .style(Style::new().fg(paint.label()));
    let mut state = ScrollbarState::new(count).position(selected);
    frame.render_stateful_widget(bar, area, &mut state);
}
