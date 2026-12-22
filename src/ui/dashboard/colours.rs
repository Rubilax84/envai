//! How a colour reaches a terminal. One that says it has 24-bit colour gets
//! the exact value; any other gets the nearest of the 256-colour palette
//! (never the first sixteen, which each theme repaints); `NO_COLOR` leaves
//! every colour to the terminal.

use ratatui::style::Color;

use crate::ui::palette::wants_colours;

pub(super) type Rgb = (u8, u8, u8);

/// How many colours the terminal is painted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// The terminal's own, everywhere.
    None,
    Indexed,
    True,
}

impl Depth {
    /// `COLORTERM` is `truecolor` or `24bit` where the terminal can do it.
    pub fn of(wants_colours: bool, colorterm: Option<&str>) -> Self {
        match (wants_colours, colorterm) {
            (false, _) => Depth::None,
            (true, Some("truecolor" | "24bit")) => Depth::True,
            (true, _) => Depth::Indexed,
        }
    }

    /// The terminal envai runs in, by its environment. It does not change
    /// while the dashboard runs, so it is asked once, before the first draw.
    pub fn here() -> Self {
        let colorterm = std::env::var("COLORTERM").ok();
        Depth::of(wants_colours(), colorterm.as_deref())
    }

    pub(super) fn paint(self, (r, g, b): Rgb) -> Color {
        match self {
            Depth::None => Color::Reset,
            Depth::Indexed => Color::Indexed(nearest_256((r, g, b))),
            Depth::True => Color::Rgb(r, g, b),
        }
    }
}

/// The 6 x 6 x 6 cube (16..=231) and the greys (232..=255).
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn nearest_256((r, g, b): Rgb) -> u8 {
    let level = |v: u8| {
        (0..6u8)
            .min_by_key(|&n| i32::from(CUBE[usize::from(n)]).abs_diff(i32::from(v)))
            .unwrap_or(0)
    };
    let (cr, cg, cb) = (level(r), level(g), level(b));
    let cube = 16 + 36 * cr + 6 * cg + cb;
    let grey = (0..24u8)
        .min_by_key(|&n| distance(grey_rgb(232 + n), (r, g, b)))
        .map_or(232, |n| 232 + n);
    match distance(rgb_of(cube), (r, g, b)) <= distance(rgb_of(grey), (r, g, b)) {
        true => cube,
        false => grey,
    }
}

fn grey_rgb(index: u8) -> Rgb {
    let v = 8 + 10 * (index - 232);
    (v, v, v)
}

/// What an index of the 256 palette is, from 16 on.
pub(super) fn rgb_of(index: u8) -> Rgb {
    match index {
        232.. => grey_rgb(index),
        _ => {
            let n = usize::from(index - 16);
            (CUBE[n / 36], CUBE[n / 6 % 6], CUBE[n % 6])
        }
    }
}

fn distance(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| u32::from(x.abs_diff(y)).pow(2);
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

/// WCAG contrast of two colours, 1 to 21.
#[cfg(test)]
pub(super) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |(r, g, b): Rgb| {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            match v <= 0.03928 {
                true => v / 12.92,
                false => ((v + 0.055) / 1.055).powf(2.4),
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    };
    let (hi, lo) = (light(a).max(light(b)), light(a).min(light(b)));
    (hi + 0.05) / (lo + 0.05)
}

/// The colour a terminal shows for what was painted.
#[cfg(test)]
pub(super) fn shown(colour: Color) -> Rgb {
    match colour {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(n) => rgb_of(n),
        other => panic!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_terminal_that_says_so_gets_24_bit_colour() {
        assert_eq!(Depth::of(true, Some("truecolor")), Depth::True);
        assert_eq!(Depth::of(true, Some("24bit")), Depth::True);
        assert_eq!(Depth::of(true, Some("256color")), Depth::Indexed);
        assert_eq!(Depth::of(true, Some("")), Depth::Indexed);
        assert_eq!(Depth::of(true, None), Depth::Indexed);
    }

    #[test]
    fn who_wants_no_colours_gets_none_whatever_the_terminal_can_do() {
        assert_eq!(Depth::of(false, Some("truecolor")), Depth::None);
        assert_eq!(Depth::of(false, None), Depth::None);
    }

    #[test]
    fn a_colour_is_exact_in_24_bit_the_nearest_in_256_and_the_terminals_in_none() {
        let orange = (0xf0, 0xa3, 0x5e);
        assert_eq!(Depth::True.paint(orange), Color::Rgb(0xf0, 0xa3, 0x5e));
        assert_eq!(Depth::Indexed.paint(orange), Color::Indexed(215));
        assert_eq!(Depth::None.paint(orange), Color::Reset);
        assert_eq!(nearest_256((0, 0, 0)), 16);
        assert_eq!(nearest_256((255, 255, 255)), 231);
        assert_eq!(nearest_256((0x80, 0x80, 0x80)), 244);
        assert_eq!(nearest_256((255, 0, 0)), 196);
    }
}
