//! The screen behind a dialog, shaded so that the dialog is what one reads.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::paint::Paint;

/// Every cell drawn so far in `area` fades towards the ground. A colour the
/// terminal chooses cannot be mixed here, so that cell is asked to be dim
/// instead.
pub(super) fn behind(buffer: &mut Buffer, area: Rect, paint: &Paint) {
    for position in area.intersection(buffer.area).positions() {
        let cell = &mut buffer[position];
        let (fg, bg) = (paint.shaded(cell.fg), paint.shaded(cell.bg));
        match fg {
            Some(fg) => cell.fg = fg,
            None => cell.modifier.insert(Modifier::DIM),
        }
        if let Some(bg) = bg {
            cell.bg = bg;
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Cell;
    use ratatui::style::Color;

    use super::super::colours::Depth;
    use super::super::tones::Tones;
    use super::*;

    fn paint() -> Paint {
        Paint::new(&Tones::CLASSIC, Depth::True)
    }

    fn one(fg: Color, bg: Color) -> Cell {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 1, 1));
        buffer[(0, 0)].set_fg(fg).set_bg(bg);
        let area = buffer.area;
        behind(&mut buffer, area, &paint());
        buffer[(0, 0)].clone()
    }

    #[test]
    fn a_painted_cell_fades_in_both_colours_and_is_not_asked_to_dim() {
        let cell = one(Color::Rgb(0xc5, 0xc8, 0xcc), Color::Rgb(0x23, 0x27, 0x2c));
        assert_eq!(
            cell.fg,
            paint().shaded(Color::Rgb(0xc5, 0xc8, 0xcc)).unwrap()
        );
        assert_eq!(
            cell.bg,
            paint().shaded(Color::Rgb(0x23, 0x27, 0x2c)).unwrap()
        );
        assert!(!cell.modifier.contains(Modifier::DIM));
    }

    #[test]
    fn a_cell_the_terminal_colours_is_asked_to_dim_and_keeps_its_colours() {
        let cell = one(Color::Reset, Color::Reset);
        assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset));
        assert!(cell.modifier.contains(Modifier::DIM));
    }

    #[test]
    fn a_painted_text_on_the_terminals_ground_fades_only_the_text() {
        let cell = one(Color::Indexed(250), Color::Reset);
        assert_eq!(cell.fg, paint().shaded(Color::Indexed(250)).unwrap());
        assert_eq!(cell.bg, Color::Reset);
        assert!(!cell.modifier.contains(Modifier::DIM));
    }

    #[test]
    fn only_the_given_area_fades_and_one_past_the_screen_is_cut_to_it() {
        let painted = Color::Rgb(0xc5, 0xc8, 0xcc);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 2));
        for cell in &mut buffer.content {
            cell.set_fg(painted);
        }
        behind(&mut buffer, Rect::new(0, 0, 2, 9), &paint());
        behind(&mut buffer, Rect::new(5, 5, 3, 3), &paint());
        let faded = paint().shaded(painted).unwrap();
        assert_eq!(buffer[(0, 0)].fg, faded);
        assert_eq!(buffer[(1, 1)].fg, faded);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 2));
        for cell in &mut buffer.content {
            cell.set_fg(painted);
        }
        behind(&mut buffer, Rect::new(0, 0, 2, 1), &paint());
        assert_eq!(buffer[(1, 0)].fg, faded);
        assert_eq!(
            buffer[(0, 1)].fg,
            painted,
            "the row below is left as it was"
        );
    }
}
