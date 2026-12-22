//! The name in block letters on a slab five lines high, and the stroke
//! beside it.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::ornament::{SLANT, on_slab};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::tones::Role;

pub(super) const HEIGHT: u16 = 5;
/// From here on the header has the rest of the line.
pub(super) const WIDTH: u16 = 56;

/// Two halves of a letter's height to a line, cut out of the slab.
const LETTERS: [&str; 3] = [
    "██▀▀▀▀ ██▄▄  ██ ██  ██  ▄▄▀▀▄▄ ██",
    "██▀▀   ██  ▀▀██ ██  ██  ██▀▀██ ██",
    "▀▀▀▀▀▀ ▀▀    ▀▀   ▀▀    ▀▀  ▀▀ ▀▀",
];
const LETTERS_AT: usize = 3;
/// The slab in its lowest line; each line over it is one cell longer.
const SLAB: usize = 42;
/// Between the slab's end and the stroke.
const APART: &str = "  ";
const STROKE: &str = "◢◤";
/// The place of its colour among the hues.
const STROKE_HUE: usize = 3;

pub(super) fn draw(paint: &Paint, frame: &mut Frame, area: Rect) {
    for (n, row) in area.rows().take(HEIGHT.into()).enumerate() {
        frame.render_widget(line(n, paint), row);
    }
}

fn line(n: usize, paint: &Paint) -> Line<'static> {
    let width = SLAB + usize::from(HEIGHT) - 1 - n;
    let letters = n.checked_sub(1).and_then(|n| LETTERS.get(n));
    let letters = letters.copied().unwrap_or_default();
    let slab = format!(
        "{:LETTERS_AT$}{letters:<rest$}",
        "",
        rest = width - LETTERS_AT
    );
    Line::from(vec![
        Span::styled(slab, on_slab(paint)),
        SLANT.fg(paint.role(Role::Cap)),
        APART.into(),
        STROKE.fg(paint.hue(STROKE_HUE)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_a_cell_shorter_than_the_one_over_it_and_ends_before_the_rest() {
        let widths: Vec<_> = (0..HEIGHT.into())
            .map(|n| line(n, &Paint::PLAIN).width())
            .collect();
        assert_eq!(widths, [51, 50, 49, 48, 47]);
        assert!(widths[0] < WIDTH.into());
    }
}
