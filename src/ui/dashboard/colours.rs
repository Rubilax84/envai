//! Every colour of the dashboard, defined once. A terminal that says it has
//! 24-bit colour gets the exact value; any other gets the nearest of the
//! 256-colour palette (never the first sixteen, which each theme repaints).
//! No widget picks a colour: it asks for a `Role` or a profile's hue.

use std::sync::OnceLock;

use ratatui::style::Color;

use crate::ui::palette::wants_colours;

type Rgb = (u8, u8, u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Ground,
    /// The row under the selection.
    Selected,
    Text,
    Bright,
    /// Names of parts and what is secondary. Not darker: #6b7178 is 3.7 to 1.
    Label,
    Amber,
    Red,
    Green,
    /// The unfilled part of a gauge.
    Track,
}

impl Role {
    fn rgb(self) -> Rgb {
        match self {
            Role::Ground => (0x1a, 0x1d, 0x21),
            Role::Selected => (0x23, 0x27, 0x2c),
            Role::Text => (0xc5, 0xc8, 0xcc),
            Role::Bright => (0xec, 0xee, 0xf0),
            Role::Label => (0x8a, 0x90, 0x97),
            Role::Amber => (0xe5, 0xb0, 0x4a),
            Role::Red => (0xf0, 0x71, 0x6b),
            Role::Green => (0x86, 0xc9, 0x8a),
            Role::Track => (0x6b, 0x72, 0x7a),
        }
    }
}

/// Main, work, Codex and Antigravity first, as the issue names them; the
/// rest in order of how far apart they stand.
const HUES: [Rgb; 8] = [
    (0x6c, 0xb6, 0xff),
    (0xf0, 0xa3, 0x5e),
    (0x7f, 0xd1, 0xa0),
    (0xe3, 0x9b, 0xd4),
    (0x8f, 0xd3, 0xd9),
    (0xe5, 0x8f, 0x95),
    (0xd9, 0xc9, 0x7a),
    (0xa9, 0x9b, 0xf0),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    True,
    Indexed,
}

impl Depth {
    /// `COLORTERM` is `truecolor` or `24bit` where the terminal can do it.
    pub fn of(colorterm: Option<&str>) -> Self {
        match colorterm {
            Some("truecolor" | "24bit") => Depth::True,
            _ => Depth::Indexed,
        }
    }

    /// Read once: the terminal does not change while the dashboard runs.
    fn here() -> Self {
        static HERE: OnceLock<Depth> = OnceLock::new();
        *HERE.get_or_init(|| Depth::of(std::env::var("COLORTERM").ok().as_deref()))
    }

    fn paint(self, (r, g, b): Rgb) -> Color {
        match self {
            Depth::True => Color::Rgb(r, g, b),
            Depth::Indexed => Color::Indexed(nearest_256((r, g, b))),
        }
    }
}

/// `NO_COLOR` leaves every colour to the terminal.
pub fn role(role: Role) -> Color {
    if !wants_colours() {
        return Color::Reset;
    }
    role_at(role, Depth::here())
}

/// A profile's own colour, by its place in the list.
pub fn hue(index: usize) -> Color {
    if !wants_colours() {
        return Color::Reset;
    }
    hue_at(index, Depth::here())
}

pub fn role_at(role: Role, depth: Depth) -> Color {
    depth.paint(role.rgb())
}

pub fn hue_at(index: usize, depth: Depth) -> Color {
    depth.paint(HUES[index % HUES.len()])
}

/// How much of a colour is left under a dialog; the rest is the shade.
const SHADED_KEEPS: u16 = 25;
/// What the screen behind a dialog sinks into: darker than the ground, so the
/// dialog, drawn on the ground, stands lighter than all around it.
const SHADE: Rgb = (0x0d, 0x0f, 0x11);

/// A colour pushed most of the way into the shade, in the same depth it was
/// painted in. `None` for one the terminal chooses (the first sixteen, or
/// `NO_COLOR`): only the terminal can dim that.
pub fn shaded(colour: Color) -> Option<Color> {
    let (r, g, b) = SHADE;
    let mix = |v: u8, shade: u8| {
        let mixed = (u16::from(v) * SHADED_KEEPS + u16::from(shade) * (100 - SHADED_KEEPS)) / 100;
        mixed as u8
    };
    let towards = |(cr, cg, cb): Rgb| (mix(cr, r), mix(cg, g), mix(cb, b));
    match colour {
        Color::Rgb(cr, cg, cb) => Some(Depth::True.paint(towards((cr, cg, cb)))),
        Color::Indexed(n) if n >= 16 => Some(Depth::Indexed.paint(towards(rgb_of(n)))),
        _ => None,
    }
}

#[cfg(test)]
pub fn hues() -> usize {
    HUES.len()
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
pub fn rgb_of(index: u8) -> Rgb {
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
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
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

#[cfg(test)]
mod tests {
    use super::*;

    const READABLE: f64 = 4.5;
    const TEXT_ROLES: [Role; 6] = [
        Role::Text,
        Role::Bright,
        Role::Label,
        Role::Amber,
        Role::Red,
        Role::Green,
    ];

    /// The colour a terminal shows for what was painted.
    fn shown(colour: Color) -> Rgb {
        match colour {
            Color::Rgb(r, g, b) => (r, g, b),
            Color::Indexed(n) => rgb_of(n),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_shaded_colour_keeps_its_depth_and_sinks_below_the_ground() {
        let ground = Role::Ground.rgb();
        for depth in [Depth::True, Depth::Indexed] {
            for role in TEXT_ROLES {
                let colour = role_at(role, depth);
                let faded = shaded(colour).unwrap();
                assert_eq!(
                    matches!(faded, Color::Rgb(..)),
                    depth == Depth::True,
                    "{role:?}"
                );
                assert!(
                    contrast(shown(faded), ground) < contrast(shown(colour), ground),
                    "{role:?} in {depth:?}"
                );
            }
        }
        assert_eq!(
            shaded(Color::Rgb(0xc5, 0xc8, 0xcc)),
            Some(Color::Rgb(0x3b, 0x3d, 0x3f))
        );
        // The ground itself goes darker, so the dialog is the lightest place.
        assert_eq!(
            shaded(role_at(Role::Ground, Depth::True)),
            Some(Color::Rgb(0x10, 0x12, 0x15))
        );
        for depth in [Depth::True, Depth::Indexed] {
            let ground = shown(role_at(Role::Ground, depth));
            let sunk = shown(shaded(role_at(Role::Ground, depth)).unwrap());
            assert!(
                contrast(sunk, (0, 0, 0)) < contrast(ground, (0, 0, 0)),
                "{depth:?}"
            );
        }
    }

    #[test]
    fn a_colour_the_terminal_chooses_is_not_shaded() {
        for colour in [
            Color::Reset,
            Color::Red,
            Color::Indexed(0),
            Color::Indexed(15),
        ] {
            assert_eq!(shaded(colour), None, "{colour:?}");
        }
        assert!(shaded(Color::Indexed(16)).is_some());
    }

    #[test]
    fn only_a_terminal_that_says_so_gets_24_bit_colour() {
        assert_eq!(Depth::of(Some("truecolor")), Depth::True);
        assert_eq!(Depth::of(Some("24bit")), Depth::True);
        assert_eq!(Depth::of(Some("256color")), Depth::Indexed);
        assert_eq!(Depth::of(Some("")), Depth::Indexed);
        assert_eq!(Depth::of(None), Depth::Indexed);
    }

    #[test]
    fn the_issue_colours_are_exact_in_24_bit_and_indexed_in_256() {
        assert_eq!(
            role_at(Role::Ground, Depth::True),
            Color::Rgb(0x1a, 0x1d, 0x21)
        );
        assert_eq!(hue_at(1, Depth::True), Color::Rgb(0xf0, 0xa3, 0x5e));
        for role in TEXT_ROLES {
            assert!(matches!(
                role_at(role, Depth::Indexed),
                Color::Indexed(16..)
            ));
        }
        assert_eq!(nearest_256((0, 0, 0)), 16);
        assert_eq!(nearest_256((255, 255, 255)), 231);
        assert_eq!(nearest_256((0x80, 0x80, 0x80)), 244);
        assert_eq!(nearest_256((255, 0, 0)), 196);
    }

    #[test]
    fn every_text_colour_reads_on_both_grounds_in_both_depths() {
        for depth in [Depth::True, Depth::Indexed] {
            for ground in [Role::Ground, Role::Selected] {
                let behind = shown(role_at(ground, depth));
                let mut texts: Vec<Color> = TEXT_ROLES.map(|r| role_at(r, depth)).to_vec();
                texts.extend((0..hues()).map(|n| hue_at(n, depth)));
                for text in texts {
                    let seen = contrast(shown(text), behind);
                    assert!(
                        seen >= READABLE,
                        "{text:?} on {ground:?} {depth:?}: {seen:.2}"
                    );
                }
            }
        }
    }

    /// The empty part of a gauge is a graphic, not text: 3:1 (WCAG 1.4.11).
    #[test]
    fn the_empty_part_of_a_gauge_stands_out_of_the_ground() {
        for depth in [Depth::True, Depth::Indexed] {
            let track = shown(role_at(Role::Track, depth));
            for ground in [Role::Ground, Role::Selected] {
                let seen = contrast(track, shown(role_at(ground, depth)));
                assert!(seen >= 3.0, "{ground:?} {depth:?}: {seen:.2}");
            }
        }
    }

    #[test]
    fn the_selection_is_a_step_lighter_than_the_ground() {
        for depth in [Depth::True, Depth::Indexed] {
            let (ground, selected) = (role_at(Role::Ground, depth), role_at(Role::Selected, depth));
            assert_ne!(ground, selected, "{depth:?}");
        }
    }

    #[test]
    fn profiles_wrap_around_the_hues() {
        assert_eq!(hue_at(0, Depth::True), hue_at(hues(), Depth::True));
        assert_ne!(hue_at(0, Depth::True), hue_at(1, Depth::True));
    }
}
