//! Every colour of the dashboard, defined once and as plain data. No widget
//! names a colour: it asks `Paint` for a `Role` or for a profile's hue.

use super::colours::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Ground,
    /// The row under the selection.
    Selected,
    Text,
    Bright,
    /// Names of parts and what is secondary.
    Label,
    Amber,
    Red,
    Green,
    /// The unfilled part of a gauge.
    Track,
}

impl Role {
    /// In the order they are declared in.
    pub(super) const ALL: [Role; 9] = [
        Role::Ground,
        Role::Selected,
        Role::Text,
        Role::Bright,
        Role::Label,
        Role::Amber,
        Role::Red,
        Role::Green,
        Role::Track,
    ];
}

/// What each role is painted in, the hues of the profiles, and the shade
/// behind a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tones {
    pub ground: Rgb,
    pub selected: Rgb,
    pub text: Rgb,
    pub bright: Rgb,
    pub label: Rgb,
    pub amber: Rgb,
    pub red: Rgb,
    pub green: Rgb,
    pub track: Rgb,
    /// By a profile's place in the list; the ninth has the first again.
    pub hues: [Rgb; 8],
    /// What the screen behind a dialog sinks into: darker than the ground, so
    /// the dialog, drawn on the ground, stands lighter than all around it.
    pub shade: Rgb,
}

impl Tones {
    pub const CLASSIC: Tones = Tones {
        ground: (0x1a, 0x1d, 0x21),
        selected: (0x23, 0x27, 0x2c),
        text: (0xc5, 0xc8, 0xcc),
        bright: (0xec, 0xee, 0xf0),
        // Not darker: #6b7178 is 3.7 to 1.
        label: (0x8a, 0x90, 0x97),
        amber: (0xe5, 0xb0, 0x4a),
        red: (0xf0, 0x71, 0x6b),
        green: (0x86, 0xc9, 0x8a),
        track: (0x6b, 0x72, 0x7a),
        // Main, work, Codex and Antigravity first, as the issue names them;
        // the rest in order of how far apart they stand.
        hues: [
            (0x6c, 0xb6, 0xff),
            (0xf0, 0xa3, 0x5e),
            (0x7f, 0xd1, 0xa0),
            (0xe3, 0x9b, 0xd4),
            (0x8f, 0xd3, 0xd9),
            (0xe5, 0x8f, 0x95),
            (0xd9, 0xc9, 0x7a),
            (0xa9, 0x9b, 0xf0),
        ],
        shade: (0x0d, 0x0f, 0x11),
    };

    pub(super) fn of(&self, role: Role) -> Rgb {
        match role {
            Role::Ground => self.ground,
            Role::Selected => self.selected,
            Role::Text => self.text,
            Role::Bright => self.bright,
            Role::Label => self.label,
            Role::Amber => self.amber,
            Role::Red => self.red,
            Role::Green => self.green,
            Role::Track => self.track,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::colours::{Depth, contrast, shown};
    use super::*;

    /// The colour of `rgb` as a terminal of `depth` shows it.
    fn seen(rgb: Rgb, depth: Depth) -> Rgb {
        shown(depth.paint(rgb))
    }

    const READABLE: f64 = 4.5;
    const CLASSIC: Tones = Tones::CLASSIC;

    #[test]
    fn every_text_colour_reads_on_both_grounds_in_both_depths() {
        let Tones {
            text,
            bright,
            label,
            amber,
            red,
            green,
            hues,
            ..
        } = CLASSIC;
        let texts = [text, bright, label, amber, red, green].into_iter();
        let texts: Vec<Rgb> = texts.chain(hues).collect();
        for depth in [Depth::True, Depth::Indexed] {
            for ground in [CLASSIC.ground, CLASSIC.selected] {
                for text in &texts {
                    let seen = contrast(seen(*text, depth), seen(ground, depth));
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
            for ground in [CLASSIC.ground, CLASSIC.selected] {
                let seen = contrast(seen(CLASSIC.track, depth), seen(ground, depth));
                assert!(seen >= 3.0, "{ground:?} {depth:?}: {seen:.2}");
            }
        }
    }

    #[test]
    fn the_selection_is_a_step_lighter_than_the_ground() {
        for depth in [Depth::True, Depth::Indexed] {
            let (ground, selected) = (seen(CLASSIC.ground, depth), seen(CLASSIC.selected, depth));
            assert!(selected > ground, "{depth:?}");
        }
    }
}
