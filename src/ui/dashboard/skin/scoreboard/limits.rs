//! The limits in the details and on their page: a line to each, its gauge in
//! the profile's own hue until the limit is near.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::ui::dashboard::level::Level;
use crate::ui::dashboard::limit_rows::{LimitRow, LimitRows, draw_in_a_line};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::Look;

pub(super) struct InTheHue;

impl LimitRows for InTheHue {
    fn draw(&self, rows: &[LimitRow], _: bool, look: &Look, frame: &mut Frame, area: Rect) {
        let paint = &look.paint;
        for (row, place) in rows.iter().zip(area.rows()) {
            let level = Level::of(row.share);
            let colours = (level.colour_from(row.hue, paint), level.of_number(paint));
            draw_in_a_line(row, colours, look, frame, place);
        }
    }

    fn name_colour(&self, hue: Color, _: &Paint) -> Color {
        hue
    }
}
