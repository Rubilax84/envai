//! The name in lines a quarter of a cell thin: E is three bars, A has none.
//! It stands in a frame of its own and goes from white to blue.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Span;
use ratatui::widgets::Block;

use super::panel;
use crate::ui::dashboard::colours::{Depth, Rgb};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::tones::Role;

pub(super) const HEIGHT: u16 = 5;
pub(super) const WIDTH: u16 = 44;

const LINES: [&str; 3] = [
    "▔▔▔▔▔  ▊╲  ▎  ╲    ╱  ╱╲    ▎",
    "━━━━━  ▊ ╲ ▎   ╲  ╱  ╱  ╲   ▎",
    "▁▁▁▁▁  ▊  ╲▎    ╲╱  ╱    ╲  ▎",
];
/// In the frame.
const AT: (u16, u16) = (7, 1);
/// A line down the right quarter of its cell. There is no character for it:
/// it is the ground over the other three, on the colour of the line.
const RIGHT_QUARTER: char = '▊';
const LIGHT: Rgb = (0xe6, 0xfd, 0xff);
const DEEP: Rgb = (0x2f, 0xc4, 0xea);

pub(super) fn draw(paint: &Paint, frame: &mut Frame, area: Rect) {
    let area = Rect {
        width: WIDTH,
        height: HEIGHT,
        ..area
    }
    .intersection(area);
    let ground = Style::new().bg(paint.role(Role::Panel));
    frame.render_widget(Block::new().style(ground), area);
    panel::draw(paint, frame, area);
    for (line, y) in LINES.iter().zip(AT.1..) {
        for (stroke, n) in line.chars().zip(0..).filter(|(c, _)| *c != ' ') {
            frame.render_widget(drawn(stroke, n, paint), spot(area, AT.0 + n, y));
        }
    }
}

fn drawn(stroke: char, n: u16, paint: &Paint) -> Span<'static> {
    let colour = paint.depth().paint(between(n));
    let drawn = Span::raw(stroke.to_string());
    match (stroke, paint.depth()) {
        (RIGHT_QUARTER, Depth::None) => drawn.reversed(),
        (RIGHT_QUARTER, _) => drawn.fg(paint.role(Role::Panel)).bg(colour),
        _ => drawn.fg(colour),
    }
}

/// The colour of the column `n` of the name.
fn between(n: u16) -> Rgb {
    let last = LINES[0].chars().count() as u16 - 1;
    let mix = |light: u8, deep: u8| {
        let mixed = u16::from(light) * (last - n) + u16::from(deep) * n;
        ((mixed + last / 2) / last) as u8
    };
    (
        mix(LIGHT.0, DEEP.0),
        mix(LIGHT.1, DEEP.1),
        mix(LIGHT.2, DEEP.2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_lines_are_as_long_as_each_other_and_stand_in_the_frame() {
        let widths = LINES.map(|line| Span::raw(line).width());
        assert_eq!(widths, [29; 3]);
        assert!(AT.0 + 29 < WIDTH && AT.1 + 3 < HEIGHT);
    }

    #[test]
    fn it_goes_from_the_light_colour_to_the_deep_one() {
        assert_eq!((between(0), between(28)), (LIGHT, DEEP));
        assert!((0..28).all(|n| between(n).0 > between(n + 1).0));
    }

    #[test]
    fn a_line_with_no_character_of_its_own_is_drawn_by_what_is_beside_it() {
        let paint = Paint::new(&super::super::TONES, Depth::True);
        let quarter = drawn(RIGHT_QUARTER, 0, &paint);
        assert_eq!(quarter.style.fg, Some(paint.role(Role::Panel)));
        assert_eq!(quarter.style.bg, drawn('▎', 0, &paint).style.fg);
        let plain = drawn(RIGHT_QUARTER, 0, &Paint::PLAIN);
        assert_eq!(plain, Span::raw("▊").reversed());
    }
}
